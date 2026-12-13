use crate::github_http::{self, Failure};
use crate::config::AppConfig;
use crate::mods::install_managed_archive;
use serde::Deserialize;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NxmLink {
    pub game_domain: String,
    pub mod_id: u64,
    pub file_id: u64,
    pub key: Option<String>,
    pub expires: Option<String>,
}

#[derive(Debug, Clone)]
pub enum NexusEvent {
    Progress { label: String, ratio: f32 },
    Installed { mod_name: String },
    AlreadyCurrent { mod_name: String, version: String },
    OpenBrowserFallback { url: String, reason: String },
    Failed(Failure),
}

#[derive(Debug, Clone)]
pub struct NexusUser {
    pub name: String,
    pub is_premium: bool,
    pub is_supporter: bool,
}

#[derive(Deserialize)]
struct ApiUser {
    name: String,
    #[serde(default)]
    is_premium: bool,
    #[serde(default)]
    is_supporter: bool,
}

#[derive(Deserialize)]
struct ApiModInfo {
    name: Option<String>,
}

#[derive(Deserialize)]
struct ApiFilesResp {
    files: Vec<ApiFileEntry>,
}

#[derive(Deserialize)]
struct ApiFileEntry {
    file_id: u64,
    category_name: Option<String>,
    // Only the selected file's version counts. A project-wide mod_version may
    // describe a different release; tolerate unversioned/non-string entries.
    version: Option<serde_json::Value>,
    is_primary: Option<bool>,
    uploaded_timestamp: Option<u64>,
}

#[derive(Deserialize)]
struct ApiDownloadLink {
    #[serde(rename = "URI")]
    uri: String,
}

pub fn parse_nxm_url(url: &str) -> Option<NxmLink> {
    let trimmed = url.trim();
    let rest = trimmed.strip_prefix("nxm://")?;
    let (path_part, query_part) = match rest.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (rest, None),
    };

    let segs: Vec<&str> = path_part.split('/').filter(|s| !s.is_empty()).collect();
    // Expected: <game>/mods/<mod_id>/files/<file_id>
    if segs.len() < 5 || segs[1] != "mods" || segs[3] != "files" {
        return None;
    }

    let game_domain = segs[0].to_lowercase();
    let mod_id = segs[2].parse::<u64>().ok()?;
    let file_id = segs[4].parse::<u64>().ok()?;

    let mut key = None;
    let mut expires = None;
    if let Some(q) = query_part {
        for pair in q.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                match k {
                    "key" if !v.is_empty() => key = Some(v.to_string()),
                    "expires" if !v.is_empty() => expires = Some(v.to_string()),
                    _ => {}
                }
            }
        }
    }

    Some(NxmLink {
        game_domain,
        mod_id,
        file_id,
        key,
        expires,
    })
}

pub fn enqueue_nxm_url(url: &str) {
    if let Some(qpath) = AppConfig::nxm_queue_path() {
        if let Some(parent) = qpath.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(qpath) {
            let _ = writeln!(f, "{}", url.trim());
        }
    }
}

pub fn drain_nxm_queue() -> Vec<String> {
    let mut paths = Vec::new();
    if let Some(p) = AppConfig::nxm_queue_path() {
        paths.push(p);
    }
    if let Some(p) = AppConfig::app_support_dir().map(|d| d.join("nxm_queue.txt")) {
        if !paths.contains(&p) {
            paths.push(p);
        }
    }
    let mut out = Vec::new();
    for qpath in paths {
        if !qpath.is_file() {
            continue;
        }
        let draining = qpath.with_extension(format!(
            "draining.{}.{}",
            std::process::id(),
            crate::util::next_unique_seq()
        ));
        let content = if fs::rename(&qpath, &draining).is_ok() {
            let c = fs::read_to_string(&draining).unwrap_or_default();
            let _ = fs::remove_file(&draining);
            c
        } else if let Ok(c) = fs::read_to_string(&qpath) {
            if !c.trim().is_empty() {
                let _ = fs::write(&qpath, "");
            }
            c
        } else {
            continue;
        };
        if !content.trim().is_empty() {
            out.extend(
                content
                    .lines()
                    .map(str::trim)
                    .filter(|l| l.starts_with("nxm://"))
                    .map(ToString::to_string),
            );
        }
    }
    out
}

fn nexus_agent(read_secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout_read(std::time::Duration::from_secs(read_secs))
        .build()
}

pub fn validate_api_key(api_key: &str) -> Result<NexusUser, String> {
    let resp = nexus_agent(15).get("https://api.nexusmods.com/v1/users/validate.json")
        .set("apikey", api_key.trim())
        .set("User-Agent", crate::util::APP_USER_AGENT)
        .call()
        .map_err(|e| format!("Nexus API Key 验证失败: {e}"))?;
    let user: ApiUser = resp
        .into_json()
        .map_err(|e| format!("解析 Nexus 用户信息失败: {e}"))?;
    Ok(NexusUser {
        name: user.name,
        is_premium: user.is_premium,
        is_supporter: user.is_supporter,
    })
}

pub fn nexus_mod_files_url(mod_id: u64) -> String {
    format!("https://www.nexusmods.com/stardewvalley/mods/{mod_id}?tab=files")
}

pub fn nexus_mod_file_download_page(game_domain: &str, mod_id: u64, file_id: u64) -> String {
    let domain = if game_domain.trim().is_empty() {
        "stardewvalley"
    } else {
        game_domain.trim()
    };
    format!("https://www.nexusmods.com/{domain}/mods/{mod_id}?tab=files&file_id={file_id}&nmm=1")
}

/// Official Nexus Mods v1 download link endpoint (ToS-compliant: no scraping).
/// Premium accounts can call without `key`/`expires`; free accounts supply `key` and `expires` from `nxm://`.
pub fn fetch_official_nexus_download_url(
    game_domain: &str,
    mod_id: u64,
    file_id: u64,
    api_key: &str,
    key: Option<&str>,
    expires: Option<&str>,
) -> Result<String, String> {
    let api_key = api_key.trim();
    if api_key.is_empty() {
        return Err("请先配置 Nexus API Key".into());
    }
    let domain = if game_domain.trim().is_empty() {
        "stardewvalley"
    } else {
        game_domain.trim()
    };
    let mut url = format!(
        "https://api.nexusmods.com/v1/games/{domain}/mods/{mod_id}/files/{file_id}/download_link.json"
    );
    if let (Some(k), Some(e)) = (key, expires) {
        if !k.is_empty() && !e.is_empty() {
            url.push_str(&format!("?key={k}&expires={e}"));
        }
    }
    let resp = nexus_agent(20)
        .get(&url)
        .set("apikey", api_key)
        .set("User-Agent", crate::util::APP_USER_AGENT)
        .call()
        .map_err(|e| format!("Nexus 官方下载接口请求失败: {e}"))?;
    let links: Vec<ApiDownloadLink> = resp
        .into_json()
        .map_err(|e| format!("解析 Nexus 下载镜像失败: {e}"))?;
    links
        .into_iter()
        .next()
        .map(|l| l.uri)
        .ok_or_else(|| "Nexus 未返回可用下载镜像".to_string())
}

pub fn lookup_known_prereq_nexus_id(name_or_id: &str) -> Option<u64> {
    let low = name_or_id.to_lowercase();
    let table: &[(&str, u64)] = &[
        ("content patcher", 1915),
        ("contentpatcher", 1915),
        ("spacecore", 1348),
        ("generic mod config menu", 5098),
        ("gmcm", 5098),
        ("farm type manager", 3231),
        ("farmtypemanager", 3231),
        ("json assets", 1720),
        ("jsonassets", 1720),
        ("alternative textures", 9246),
        ("fashion sense", 9969),
        ("expanded preconditions utility", 6529),
        ("custom npc exclusions", 7089),
        ("extra map layers", 9633),
        ("shop tile framework", 5005),
        ("mail framework mod", 1536),
        ("producer framework mod", 4970),
        ("custom companions", 8626),
        ("customcompanions", 8626),
        ("mapping extensions", 14493),
        ("meep", 14493),
        ("stardew valley expanded", 3753),
        ("smapi", 2400),
    ];
    table
        .iter()
        .find(|(k, _)| low.contains(k))
        .map(|(_, id)| *id)
}


pub fn spawn_nxm_download_with_cookie(
    link: NxmLink,
    api_key: String,
    session_cookie: String,
    mods_dir: PathBuf,
    keep_old_version: bool,
) -> Receiver<NexusEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        if let Err(err) = download_nxm_inner(&link, &api_key, &session_cookie, &mods_dir, (keep_old_version, false), &tx) {
            let _ = tx.send(NexusEvent::Failed(err.into()));
        }
    });
    rx
}

/// Tier-2 Zero-Click Nexus Direct CDN Resolver via saved browser session cookie (no manual browser click).
fn resolve_free_cdn_url_via_cookie(file_id: u64, session_cookie: &str) -> Option<String> {
    let cookie = session_cookie.trim();
    if cookie.is_empty() {
        return None;
    }
    let body = format!("fid={file_id}&game_id=1303");
    let resp = nexus_agent(20)
        .post("https://www.nexusmods.com/Core/Libs/Common/Managers/Downloads?GenerateDownloadUrl")
        .set("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8")
        .set("X-Requested-With", "XMLHttpRequest")
        .set("Origin", "https://www.nexusmods.com")
        .set("Referer", "https://www.nexusmods.com/stardewvalley")
        .set("User-Agent", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .set("Cookie", cookie)
        .send_string(&body)
        .ok()?;
    let val: serde_json::Value = resp.into_json().ok()?;
    val.get("url")
        .and_then(|v| v.as_str())
        .filter(|u| u.starts_with("http"))
        .map(ToString::to_string)
}

/// Resolves the latest main file_id directly from the Nexus mod files page using saved login cookies.
fn resolve_latest_file_id_via_cookie(mod_id: u64, session_cookie: &str) -> Option<u64> {
    let cookie = session_cookie.trim();
    if cookie.is_empty() {
        return None;
    }
    let url = format!("https://www.nexusmods.com/stardewvalley/mods/{mod_id}?tab=files");
    let html = nexus_agent(20)
        .get(&url)
        .set("Cookie", cookie)
        .set("User-Agent", "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .call()
        .ok()?
        .into_string()
        .ok()?;
    for needle in [r#"data-id=""#, "file_id="] {
        let mut rest = html.as_str();
        while let Some(pos) = rest.find(needle) {
            rest = &rest[pos + needle.len()..];
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if digits.len() >= 4 {
                if let Ok(fid) = digits.parse::<u64>() {
                    return Some(fid);
                }
            }
        }
    }
    None
}


fn main_file_is_current(files: &[ApiFileEntry], installed: &str) -> bool {
    let [file] = files else { return false };
    if !file.category_name.as_deref().is_some_and(|s| s.eq_ignore_ascii_case("MAIN")) {
        return false;
    }
    let Some(latest) = file.version.as_ref().and_then(|v| v.as_str()) else { return false };
    crate::updates::compare_mod_versions(latest, installed).is_some_and(|ord| !ord.is_gt())
}

pub fn spawn_mod_update_by_id_with_cookie(
    mod_id: u64,
    mod_name: String,
    installed_version: Option<String>,
    api_key: String,
    session_cookie: String,
    mods_dir: PathBuf,
    keep_old_version: bool,
) -> Receiver<NexusEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        if api_key.trim().is_empty() {
            if !session_cookie.trim().is_empty() {
                let _ = tx.send(NexusEvent::Progress {
                    label: format!("正在通过 Nexus 会话自动解析「{mod_name}」直链…"),
                    ratio: 0.12,
                });
                if let Some(fid) = resolve_latest_file_id_via_cookie(mod_id, &session_cookie) {
                    let link = NxmLink {
                        game_domain: "stardewvalley".into(),
                        mod_id,
                        file_id: fid,
                        key: None,
                        expires: None,
                    };
                    if let Err(err) = download_nxm_inner(&link, "", &session_cookie, &mods_dir, (keep_old_version, true), &tx) {
                        let _ = tx.send(NexusEvent::Failed(err.into()));
                    }
                    return;
                }
            }
            let _ = tx.send(NexusEvent::OpenBrowserFallback {
                url: nexus_mod_files_url(mod_id),
                reason: "未配置 Nexus API Key 或登录态 Cookie，已打开下载页。".into(),
            });
            return;
        }

        let _ = tx.send(NexusEvent::Progress {
            label: format!("正在查询「{mod_name}」最新版本…"),
            ratio: 0.1,
        });

        let files_url =
            format!("https://api.nexusmods.com/v1/games/stardewvalley/mods/{mod_id}/files.json?category=main");
        let resp = match nexus_agent(20).get(&files_url)
            .set("apikey", api_key.trim())
            .set("User-Agent", crate::util::APP_USER_AGENT)
            .call()
        {
            Ok(r) => r,
            Err(_) => {
                let _ = tx.send(NexusEvent::OpenBrowserFallback {
                    url: nexus_mod_files_url(mod_id),
                    reason: "无法直接获取文件列表，已打开 Nexus 下载页，点「Mod Manager Download」即可安装。".into(),
                });
                return;
            }
        };

        let Ok(files_resp) = resp.into_json::<ApiFilesResp>() else {
            let _ = tx.send(NexusEvent::OpenBrowserFallback {
                url: nexus_mod_files_url(mod_id),
                reason: "解析文件列表失败，已打开 Nexus 下载页。".into(),
            });
            return;
        };

        // Stop before requesting a download link (or opening a browser for it).
        // A specific nxm:// file or GitHub/ZIP import never takes this path.
        if let Some(version) = installed_version.filter(|v| main_file_is_current(&files_resp.files, v)) {
            let _ = tx.send(NexusEvent::AlreadyCurrent { mod_name, version });
            return;
        }

        let latest_file = files_resp
            .files
            .into_iter()
            .max_by_key(|f| {
                (
                    f.is_primary.unwrap_or(false),
                    f.category_name.as_deref() == Some("MAIN"),
                    f.uploaded_timestamp.unwrap_or(0),
                )
            });

        let Some(file) = latest_file else {
            let _ = tx.send(NexusEvent::OpenBrowserFallback {
                url: nexus_mod_files_url(mod_id),
                reason: "未找到主文件，已为你打开 Nexus 页面。".into(),
            });
            return;
        };

        let link = NxmLink {
            game_domain: "stardewvalley".into(),
            mod_id,
            file_id: file.file_id,
            key: None,
            expires: None,
        };

        if let Err(err) = download_nxm_inner(&link, &api_key, &session_cookie, &mods_dir, (keep_old_version, true), &tx) {
            if err.contains("403") || err.contains("Premium") {
                let _ = tx.send(NexusEvent::OpenBrowserFallback {
                    url: nexus_mod_files_url(mod_id),
                    reason: "免费账号需在网页点击「Mod Manager Download」触发授权下载，已为你打开页面！".into(),
                });
            } else {
                let _ = tx.send(NexusEvent::Failed(err.into()));
            }
        }
    });
    rx
}

fn download_nxm_inner(
    link: &NxmLink,
    api_key: &str,
    session_cookie: &str,
    mods_dir: &Path,
    (keep_old_version, is_update): (bool, bool),
    tx: &Sender<NexusEvent>,
) -> Result<(), String> {
    if api_key.trim().is_empty() && session_cookie.trim().is_empty() {
        return Err("请先在「设置与向导」填入 Nexus API Key（免费账号可用）或保存 Nexus 登录态 Cookie".into());
    }

    let _ = tx.send(NexusEvent::Progress {
        label: format!("正在向 Nexus 请求 Mod #{} 下载直链…", link.mod_id),
        ratio: 0.12,
    });

    let mod_title = if api_key.trim().is_empty() {
        format!("NexusMod-{}", link.mod_id)
    } else {
        nexus_agent(15)
            .get(&format!(
                "https://api.nexusmods.com/v1/games/{}/mods/{}.json",
                link.game_domain, link.mod_id
            ))
            .set("apikey", api_key.trim())
            .set("User-Agent", crate::util::APP_USER_AGENT)
            .call()
            .ok()
            .and_then(|r| r.into_json::<ApiModInfo>().ok())
            .and_then(|m| m.name)
            .unwrap_or_else(|| format!("NexusMod-{}", link.mod_id))
    };

    let mut dl_api = format!(
        "https://api.nexusmods.com/v1/games/{}/mods/{}/files/{}/download_link.json",
        link.game_domain, link.mod_id, link.file_id
    );
    if let (Some(k), Some(e)) = (&link.key, &link.expires) {
        dl_api.push_str(&format!("?key={k}&expires={e}"));
    }

    let cdn_url = if api_key.trim().is_empty() {
        resolve_free_cdn_url_via_cookie(link.file_id, session_cookie)
            .ok_or_else(|| "未配置 Nexus API Key 且 Cookie 自动解析下载直链失败，请重新保存 Nexus 登录态 Cookie".to_string())?
    } else {
        match nexus_agent(20)
            .get(&dl_api)
            .set("apikey", api_key.trim())
            .set("User-Agent", crate::util::APP_USER_AGENT)
            .call()
        {
        Ok(resp) => {
            let links: Vec<ApiDownloadLink> = resp
                .into_json()
                .map_err(|e| format!("解析下载链接失败: {e}"))?;
            links
                .into_iter()
                .next()
                .map(|l| l.uri)
                .ok_or_else(|| "Nexus 未返回可用镜像地址".to_string())?
        }
        Err(api_err) => {
            if let Some(cookie_url) = resolve_free_cdn_url_via_cookie(link.file_id, session_cookie) {
                let _ = tx.send(NexusEvent::Progress {
                    label: format!("已通过免点击会话直链通道获取「{mod_title}」…"),
                    ratio: 0.22,
                });
                cookie_url
            } else {
                return Err(format!("获取 Nexus 下载链接失败: {api_err}"));
            }
        }
    }
    };

    let _ = tx.send(NexusEvent::Progress {
        label: format!("正在下载「{mod_title}」…"),
        ratio: 0.25,
    });

    let dl_resp = nexus_agent(60).get(&cdn_url)
        .set("User-Agent", crate::util::APP_USER_AGENT)
        .call()
        .map_err(|e| format!("下载压缩包失败: {e}"))?;

    let total: u64 = dl_resp
        .header("Content-Length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);

    let url_path = cdn_url.split('?').next().unwrap_or("");
    let ext = if url_path.to_lowercase().ends_with(".7z") {
        "7z"
    } else if url_path.to_lowercase().ends_with(".rar") {
        "rar"
    } else if url_path.to_lowercase().ends_with(".tar.gz") {
        "tar.gz"
    } else {
        "zip"
    };
    let tmp_guard = crate::util::TempPathGuard::new(crate::util::unique_temp_path(
        &format!("junimobox_nxm_{}_{}", link.mod_id, link.file_id),
        ext,
    ));
    let tmp_zip = tmp_guard.path().to_path_buf();
    let mut reader = dl_resp.into_reader();
    let mut out = File::create(&tmp_zip).map_err(|e| format!("创建临时文件失败: {e}"))?;
    let mut buf = [0u8; 32 * 1024];
    let mut got: u64 = 0;

    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("下载中断: {e}"))?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])
            .map_err(|e| format!("写入失败: {e}"))?;
        got += n as u64;
        if total > 0 {
            let r = (got as f32 / total as f32).clamp(0.0, 1.0);
            let _ = tx.send(NexusEvent::Progress {
                label: format!(
                    "正在下载「{mod_title}」({:.1} / {:.1} MB)…",
                    got as f64 / 1_048_576.0,
                    total as f64 / 1_048_576.0
                ),
                ratio: 0.25 + r * 0.60,
            });
        }
    }
    drop(out);

    let _ = tx.send(NexusEvent::Progress {
        label: format!("正在自动解压安装「{mod_title}」…"),
        ratio: 0.90,
    });

    let installed = install_managed_archive(&tmp_zip, mods_dir, Some(link.mod_id), keep_old_version, is_update)?;
    let _ = fs::remove_file(&tmp_zip);

    let _ = tx.send(NexusEvent::Installed {
        mod_name: installed,
    });
    Ok(())
}

pub fn register_nxm_protocol() -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe().map_err(|e| format!("无法获取应用路径: {e}"))?;
        // Walk up to *.app bundle if running inside JunimoBox.app
        let app_bundle = exe
            .ancestors()
            .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
            .map(Path::to_path_buf);

        let lsregister = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";
        if let Some(bundle) = app_bundle {
            let helper = bundle.join("Contents/Helpers/JunimoBoxNxmHandler.app");
            let target = if helper.is_dir() { &helper } else { &bundle };
            let status = Command::new(lsregister)
                .args(["-f", "-R"])
                .arg(target)
                .status()
                .map_err(|e| format!("调用 LaunchServices 失败: {e}"))?;
            if status.success() {
                return Ok("已注册 nxm:// 协议！现在在 Nexus 网页点击「Mod Manager Download」即可一键跳转 JunimoBox 自动下载。".into());
            }
            return Err("LaunchServices 注册返回非零状态".into());
        }
        Err("请先运行打包脚本生成并打开 JunimoBox.app 后再注册 nxm:// 协议".into())
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let exe = std::env::current_exe().map_err(|e| format!("无法获取应用路径: {e}"))?;
        let exe_str = exe.display().to_string();
        let open_cmd = format!("\"{exe_str}\" \"%1\"");
        let cmds: &[&[&str]] = &[
            &["add", r"HKCU\Software\Classes\nxm", "/ve", "/d", "URL:Nexus Mods Protocol", "/f"],
            &["add", r"HKCU\Software\Classes\nxm", "/v", "URL Protocol", "/d", "", "/f"],
            &["add", r"HKCU\Software\Classes\nxm\DefaultIcon", "/ve", "/d", &exe_str, "/f"],
            &["add", r"HKCU\Software\Classes\nxm\shell\open\command", "/ve", "/d", &open_cmd, "/f"],
        ];
        for args in cmds {
            let st = Command::new("reg")
                .args(*args)
                .creation_flags(CREATE_NO_WINDOW)
                .status()
                .map_err(|e| format!("写入 Windows 注册表失败: {e}"))?;
            if !st.success() {
                return Err(r"写入 HKCU\Software\Classes\nxm 失败".into());
            }
        }
        Ok(r"已写入 Windows 注册表（HKCU\Software\Classes\nxm）！现在在 Nexus 点击「Mod Manager Download」即可直连 JunimoBox。".into())
    }
    #[cfg(target_os = "linux")]
    {
        let exec_path = std::env::var_os("APPIMAGE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or(
                std::env::current_exe().map_err(|e| format!("无法获取应用路径: {e}"))?,
            );
        let data_home = std::env::var_os("XDG_DATA_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| crate::config::user_home_dir().map(|h| h.join(".local/share")))
            .ok_or_else(|| "无法定位 XDG_DATA_HOME 目录".to_string())?;
        let apps_dir = data_home.join("applications");
        fs::create_dir_all(&apps_dir).map_err(|e| format!("创建桌面应用目录失败: {e}"))?;

        let desktop_file = apps_dir.join("junimobox-nxm.desktop");
        let exec_escaped = exec_path.display().to_string().replace('"', "\\\"");
        let desktop_body = format!(
            "[Desktop Entry]\nType=Application\nName=JunimoBOX\nComment=Stardew Valley Mod Manager (NXM Handler)\nExec=\"{exec_escaped}\" %u\nMimeType=x-scheme-handler/nxm;\nCategories=Game;Utility;\nNoDisplay=true\nTerminal=false\n"
        );
        fs::write(&desktop_file, desktop_body)
            .map_err(|e| format!("写入 junimobox-nxm.desktop 失败: {e}"))?;

        let st = Command::new("xdg-mime")
            .args(["default", "junimobox-nxm.desktop", "x-scheme-handler/nxm"])
            .status()
            .map_err(|e| format!("调用 xdg-mime 失败（请确认已安装 xdg-utils）: {e}"))?;
        if !st.success() {
            return Err("xdg-mime 注册 x-scheme-handler/nxm 返回非零状态".into());
        }
        let _ = Command::new("update-desktop-database").arg(&apps_dir).status();
        Ok("已通过 XDG 桌面规范注册 nxm:// 协议！现在在 Nexus 点击「Mod Manager Download」即可直连 JunimoBOX。".into())
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = Command::new("true");
        Ok("当前环境已支持命令行与队列接入 nxm://".into())
    }
}

/// Whether `nxm://` links currently open JunimoBox (or its dedicated nxm handler helper).
#[cfg(target_os = "macos")]
pub fn is_nxm_protocol_registered() -> bool {
    use std::ffi::{c_char, c_void, CStr};
    type CFStringRef = *const c_void;
    const UTF8: u32 = 0x0800_0100;
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFStringCreateWithCString(alloc: *const c_void, c: *const c_char, enc: u32) -> CFStringRef;
        fn CFStringGetCString(s: CFStringRef, buf: *mut c_char, size: isize, enc: u32) -> u8;
        fn CFRelease(cf: *mut c_void);
    }
    #[link(name = "CoreServices", kind = "framework")]
    extern "C" {
        fn LSCopyDefaultHandlerForURLScheme(scheme: CFStringRef) -> CFStringRef;
    }
    // SAFETY: CF objects created here are released before returning; the buffer outlives the call.
    unsafe {
        let scheme = CFStringCreateWithCString(std::ptr::null(), c"nxm".as_ptr(), UTF8);
        if scheme.is_null() {
            return false;
        }
        let handler = LSCopyDefaultHandlerForURLScheme(scheme);
        CFRelease(scheme as *mut c_void);
        if handler.is_null() {
            return false;
        }
        let mut buf = [0 as c_char; 256];
        let ok = CFStringGetCString(handler, buf.as_mut_ptr(), buf.len() as isize, UTF8) != 0;
        CFRelease(handler as *mut c_void);
        ok && CStr::from_ptr(buf.as_ptr())
            .to_string_lossy()
            .to_ascii_lowercase()
            .contains("junimobox")
    }
}

#[cfg(target_os = "windows")]
pub fn is_nxm_protocol_registered() -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    Command::new("reg")
        .args(["query", r"HKCU\Software\Classes\nxm\shell\open\command", "/ve"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| {
            o.status.success()
                && String::from_utf8_lossy(&o.stdout)
                    .to_ascii_lowercase()
                    .contains(&exe.display().to_string().to_ascii_lowercase())
        })
        .unwrap_or(false)
}

#[cfg(target_os = "linux")]
pub fn is_nxm_protocol_registered() -> bool {
    let mut mimeapps_paths = Vec::new();
    if let Some(xdg_cfg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
        mimeapps_paths.push(PathBuf::from(xdg_cfg).join("mimeapps.list"));
    }
    if let Some(home) = crate::config::user_home_dir() {
        mimeapps_paths.push(home.join(".config/mimeapps.list"));
        mimeapps_paths.push(home.join(".local/share/applications/mimeapps.list"));
    }
    for p in mimeapps_paths {
        if let Ok(raw) = fs::read_to_string(&p) {
            for line in raw.lines() {
                let l = line.trim();
                if let Some(val) = l.strip_prefix("x-scheme-handler/nxm=") {
                    if val.to_ascii_lowercase().contains("junimobox") {
                        return true;
                    }
                }
            }
        }
    }
    Command::new("xdg-mime")
        .args(["query", "default", "x-scheme-handler/nxm"])
        .output()
        .map(|o| {
            o.status.success()
                && String::from_utf8_lossy(&o.stdout)
                    .to_ascii_lowercase()
                    .contains("junimobox")
        })
        .unwrap_or(false)
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn is_nxm_protocol_registered() -> bool {
    false
}

pub fn is_safe_browser_url(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control()) {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://")
}

pub fn open_url_in_browser(url: &str) {
    let trimmed = url.trim();
    if !is_safe_browser_url(trimmed) {
        return;
    }
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(trimmed).spawn();
    #[cfg(target_os = "windows")]
    {
        // Call native Win32 ShellExecuteW directly: zero shell parsing (`&` safe) and
        // zero `rundll32.exe` LOLBin subprocess that triggers EDR/AV heuristics.
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }
        let op_w: Vec<u16> = "open\0".encode_utf16().collect();
        let url_w: Vec<u16> = trimmed.encode_utf16().chain(std::iter::once(0)).collect();
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op_w.as_ptr(),
                url_w.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1, // SW_SHOWNORMAL
            );
        }
    }
    #[cfg(target_os = "linux")]
    let _ = Command::new("xdg-open").arg(trimmed).spawn();
}


pub fn parse_nexus_web_url(url: &str) -> Option<u64> {
    let lower = url.trim().to_lowercase();
    let marker = "nexusmods.com/stardewvalley/mods/";
    let idx = lower.find(marker)?;
    let rest = &lower[idx + marker.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok()
}

pub fn spawn_direct_zip_download(url: String, mods_dir: PathBuf, keep_old: bool) -> Receiver<NexusEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        if let Err(err) = download_direct_zip_inner(&url, &mods_dir, keep_old, &tx) {
            let _ = tx.send(NexusEvent::Failed(err));
        }
    });
    rx
}

fn download_direct_zip_inner(
    url: &str,
    mods_dir: &Path,
    keep_old: bool,
    tx: &Sender<NexusEvent>,
) -> Result<(), Failure> {
    let _ = tx.send(NexusEvent::Progress {
        label: "正在连接链接下载 Mod 压缩包…".into(),
        ratio: 0.1,
    });

    let github = github_http::is_official_download(url);
    let resp = nexus_agent(60).get(url.trim())
        .set("User-Agent", crate::util::APP_USER_AGENT)
        .call()
        .map_err(|e| if github {
            github_http::request_error("Mod archive request", "下载链接请求失败", e)
        } else {
            format!("下载链接请求失败: {e}").into()
        })?;

    let total: u64 = resp
        .header("Content-Length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);

    let file_stem = url
        .split('?')
        .next()
        .and_then(|u| u.rsplit('/').next())
        .filter(|s| !s.is_empty())
        .unwrap_or("DirectMod.zip");
    let safe_name: String = file_stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let tmp_guard = crate::util::TempPathGuard::new(crate::util::unique_temp_path(
        "junimobox_url",
        &safe_name,
    ));
    let tmp_zip = tmp_guard.path().to_path_buf();

    let mut reader = resp.into_reader();
    let mut out = File::create(&tmp_zip).map_err(|e| format!("创建临时文件失败: {e}"))?;
    let mut buf = [0u8; 32 * 1024];
    let mut got: u64 = 0;

    loop {
        let n = reader.read(&mut buf).map_err(|e| if github {
            github_http::response_error("Mod archive response", "下载中断", e)
        } else {
            format!("下载中断: {e}").into()
        })?;
        if n == 0 {
            break;
        }
        out.write_all(&buf[..n])
            .map_err(|e| format!("写入失败: {e}"))?;
        got += n as u64;
        if total > 0 {
            let r = (got as f32 / total as f32).clamp(0.0, 1.0);
            let _ = tx.send(NexusEvent::Progress {
                label: format!(
                    "正在下载 Mod ({:.1} / {:.1} MB)…",
                    got as f64 / 1_048_576.0,
                    total as f64 / 1_048_576.0
                ),
                ratio: 0.15 + r * 0.70,
            });
        }
    }
    drop(out);

    let _ = tx.send(NexusEvent::Progress {
        label: "正在自动解压安装…".into(),
        ratio: 0.90,
    });
    let installed = install_managed_archive(&tmp_zip, mods_dir, None, keep_old, false)?;
    let _ = fs::remove_file(&tmp_zip);
    let _ = tx.send(NexusEvent::Installed {
        mod_name: installed,
    });
    Ok(())
}


pub fn parse_nexus_id_input(input: &str) -> Option<u64> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(id) = parse_nexus_web_url(trimmed) {
        return Some(id);
    }
    let stripped = trimmed
        .trim_start_matches('#')
        .strip_prefix("nexus:")
        .or_else(|| trimmed.strip_prefix("Nexus:"))
        .or_else(|| trimmed.strip_prefix("NEXUS:"))
        .unwrap_or(trimmed.trim_start_matches('#'))
        .trim();
    if !stripped.is_empty() && stripped.chars().all(|c| c.is_ascii_digit()) {
        return stripped.parse::<u64>().ok();
    }
    None
}

pub fn parse_github_repo(input: &str) -> Option<(String, String)> {
    let trimmed = input.trim().trim_end_matches('/');
    let rest = if let Some(idx) = trimmed.to_lowercase().find("github.com/") {
        &trimmed[idx + "github.com/".len()..]
    } else if !trimmed.contains("://") && trimmed.matches('/').count() == 1 {
        trimmed
    } else {
        return None;
    };

    let mut parts = rest.split('/').filter(|s| !s.is_empty());
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim().trim_end_matches(".git");
    if owner.is_empty()
        || repo.is_empty()
        || owner.contains(' ')
        || repo.contains(' ')
    {
        return None;
    }
    Some((owner.to_string(), repo.to_string()))
}

#[derive(Deserialize)]
struct GhRepoRelease {
    tag_name: Option<String>,
    zipball_url: Option<String>,
    #[serde(default)]
    assets: Vec<GhRepoAsset>,
}

#[derive(Deserialize)]
struct GhRepoAsset {
    name: String,
    browser_download_url: String,
}

pub fn spawn_github_release_download(
    owner: String,
    repo: String,
    target_dir: PathBuf,
    keep_old: bool,
) -> Receiver<NexusEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        if let Err(err) = download_github_inner(&owner, &repo, &target_dir, keep_old, &tx) {
            let _ = tx.send(NexusEvent::Failed(err));
        }
    });
    rx
}

fn download_github_inner(
    owner: &str,
    repo: &str,
    target_dir: &Path,
    keep_old: bool,
    tx: &Sender<NexusEvent>,
) -> Result<(), Failure> {
    let _ = tx.send(NexusEvent::Progress {
        label: format!("正在解析 GitHub 仓库 {owner}/{repo} 最新发布…"),
        ratio: 0.08,
    });

    let latest_url = format!("https://api.github.com/repos/{owner}/{repo}/releases/latest");
    let release: GhRepoRelease = match nexus_agent(15).get(&latest_url)
        .set("User-Agent", crate::util::APP_USER_AGENT)
        .set("Accept", "application/vnd.github+json")
        .call()
    {
        Ok(resp) => resp
            .into_json()
            .map_err(|e| github_http::response_error("Mod release response", "解析 GitHub Release 失败", e))?,
        Err(error) if github_http::use_release_list_fallback(&error) => {
            // Fallback to first release in /releases if latest is prerelease-only
            let list_url = format!("https://api.github.com/repos/{owner}/{repo}/releases?per_page=1");
            let resp = nexus_agent(15).get(&list_url)
                .set("User-Agent", crate::util::APP_USER_AGENT)
                .set("Accept", "application/vnd.github+json")
                .call()
                .map_err(|e| github_http::request_error("Mod release list request", format!("无法获取 GitHub 仓库 {owner}/{repo} 发布信息"), e))?;
            let list: Vec<GhRepoRelease> = resp
                .into_json()
                .map_err(|e| github_http::response_error("Mod release list response", "解析 GitHub 发布列表失败", e))?;
            list.into_iter()
                .next()
                .ok_or_else(|| format!("仓库 {owner}/{repo} 暂无可用的 Release 发布包"))?
        }
        Err(error) => return Err(github_http::request_error("Mod release request",
            format!("无法获取 GitHub 仓库 {owner}/{repo} 发布信息"), error)),
    };

    let chosen_url = release
        .assets
        .iter()
        .find(|a| {
            let n = a.name.to_lowercase();
            n.ends_with(".zip")
                && !n.contains("source")
                && !n.contains("double-zipped")
                && !n.contains("for-developers")
        })
        .or_else(|| {
            release
                .assets
                .iter()
                .find(|a| a.name.to_lowercase().ends_with(".zip"))
        })
        .map(|a| a.browser_download_url.clone())
        .or(release.zipball_url)
        .ok_or_else(|| format!("仓库 {owner}/{repo} 未找到 .zip 格式模组包"))?;

    let ver = release.tag_name.as_deref().unwrap_or("latest");
    let _ = tx.send(NexusEvent::Progress {
        label: format!("已解析 {repo} ({ver})，开始下载…"),
        ratio: 0.15,
    });
    download_direct_zip_inner(&chosen_url, target_dir, keep_old, tx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nexus_update_requires_a_unique_main_file_to_skip_download() {
        let file = |v: &str, category: &str| serde_json::from_value(serde_json::json!({
            "file_id": 123, "version": v, "category_name": category, "mod_version":"2.6.1"
        })).unwrap();
        let installed = "2.6.1";
        assert!(main_file_is_current(&[file("v2.6.1+build", "MAIN")], installed));
        assert!(main_file_is_current(&[file("2.6.0", "MAIN")], installed));
        assert!(!main_file_is_current(&[file("2.6.2", "MAIN")], installed));
        assert!(!main_file_is_current(&[file("2.6.1", "OPTIONAL")], installed));
        assert!(!main_file_is_current(&[file("unknown", "MAIN")], installed));
        assert!(!main_file_is_current(&[file("2.6.1", "MAIN")], "unknown"));
        assert!(!main_file_is_current(&[file("2.6.1", "MAIN"), file("2.6.2", "MAIN")], installed));
        let project_only = serde_json::from_value(serde_json::json!({
            "file_id": 123, "mod_version":"2.6.1", "category_name":"MAIN"
        })).unwrap();
        assert!(!main_file_is_current(&[project_only], installed));
    }

    #[test]
    fn parses_nexus_nxm_url_with_key_and_expires() {
        let url = "nxm://stardewvalley/mods/1915/files/98765?key=abcDEF123&expires=1799999999&user_id=42";
        let parsed = parse_nxm_url(url).expect("should parse nxm url");
        assert_eq!(parsed.game_domain, "stardewvalley");
        assert_eq!(parsed.mod_id, 1915);
        assert_eq!(parsed.file_id, 98765);
        assert_eq!(parsed.key.as_deref(), Some("abcDEF123"));
        assert_eq!(parsed.expires.as_deref(), Some("1799999999"));
    }

    #[test]
    fn maps_common_prerequisites_to_nexus_id() {
        assert_eq!(lookup_known_prereq_nexus_id("Pathoschild.ContentPatcher"), Some(1915));
        assert_eq!(lookup_known_prereq_nexus_id("SpaceCore"), Some(1348));
    }

    #[test]
    fn parses_nexus_web_page_url() {
        assert_eq!(
            parse_nexus_web_url("https://www.nexusmods.com/stardewvalley/mods/3753?tab=files"),
            Some(3753)
        );
        assert_eq!(parse_nexus_web_url("https://example.com/mod.zip"), None);
    }

    #[test]
    fn parses_nexus_ids_and_github_repos() {
        assert_eq!(parse_nexus_id_input("1915"), Some(1915));
        assert_eq!(parse_nexus_id_input("Nexus:3753"), Some(3753));
        assert_eq!(parse_nexus_id_input("#5098"), Some(5098));
        assert_eq!(
            parse_github_repo("https://github.com/Pathoschild/LookupAnything/releases/latest"),
            Some(("Pathoschild".into(), "LookupAnything".into()))
        );
        assert_eq!(
            parse_github_repo("Pathoschild/ContentPatcher"),
            Some(("Pathoschild".into(), "ContentPatcher".into()))
        );
    }
}
#[derive(Debug, Clone, Copy)]
pub struct EssentialModDef {
    pub name: &'static str,
    pub unique_id: &'static str,
    pub nexus_id: u64,
    pub role_zh: &'static str,
    pub role_en: &'static str,
    pub default_checked: bool,
}

impl EssentialModDef {
    pub fn role_localized(&self) -> &'static str {
        if crate::i18n::active_lang().is_chinese() {
            self.role_zh
        } else {
            self.role_en
        }
    }
}

/// Curated list of foundational Stardew Valley framework mods users can optionally install during setup or anytime later.
pub const ESSENTIAL_BASE_MODS: &[EssentialModDef] = &[
    EssentialModDef {
        name: "Content Patcher",
        unique_id: "Pathoschild.ContentPatcher",
        nexus_id: 1915,
        role_zh: "核心贴图与内容加载框架，绝大多数美化、角色立绘与扩展 Mod 必备",
        role_en: "Core texture & content loader required by almost all visual, portrait, and expansion mods.",
        default_checked: true,
    },
    EssentialModDef {
        name: "SpaceCore",
        unique_id: "spacechase0.SpaceCore",
        nexus_id: 1348,
        role_zh: "大型扩展、新技能、自定义物品与事件的核心引擎",
        role_en: "Framework engine for big expansions, custom skills, items, and game events.",
        default_checked: true,
    },
    EssentialModDef {
        name: "Farm Type Manager (FTM)",
        unique_id: "Esca.FarmTypeManager",
        nexus_id: 3231,
        role_zh: "控制地图刷怪、野外采集物与矿石生成（SVE 等大型扩展必备）",
        role_en: "Controls custom forage, ore, and monster spawns (required by SVE & major expansions).",
        default_checked: true,
    },
    EssentialModDef {
        name: "Alternative Textures",
        unique_id: "PeacefulEnd.AlternativeTextures",
        nexus_id: 9246,
        role_zh: "给家具、建筑、农具与动物自由切换多套外观皮肤，互不覆盖",
        role_en: "Switch multiple skins for furniture, buildings, tools, and animals without conflicts.",
        default_checked: false,
    },
    EssentialModDef {
        name: "Fashion Sense",
        unique_id: "PeacefulEnd.FashionSense",
        nexus_id: 9969,
        role_zh: "角色发型、服饰、饰品、配饰与动画外观扩展框架",
        role_en: "Framework for custom hairstyles, outfits, accessories, and animated farmer looks.",
        default_checked: false,
    },
    EssentialModDef {
        name: "Mail Framework Mod (MFM)",
        unique_id: "DIGUS.MailFrameworkMod",
        nexus_id: 1536,
        role_zh: "允许 Mod 向玩家邮箱发送自定义信件、配方与任务引导",
        role_en: "Lets mods send custom letters, crafting recipes, and quest clues to your mailbox.",
        default_checked: false,
    },
    EssentialModDef {
        name: "Custom Companions",
        unique_id: "PeacefulEnd.CustomCompanions",
        nexus_id: 8626,
        role_zh: "添加跟随小宠物、地图野生生物与自定义伙伴实体",
        role_en: "Adds custom pets, map critters, and animated companion entities.",
        default_checked: false,
    },
    EssentialModDef {
        name: "Mapping Extensions & Extra Properties (MEEP)",
        unique_id: "DecidedlyHuman.MappingExtensionsAndExtraProperties",
        nexus_id: 14493,
        role_zh: "地图扩展与额外图块属性，支持自定义特写交互、NPC 与场景触发",
        role_en: "Extra map tile properties for custom interactions, NPC actions, and scene triggers.",
        default_checked: false,
    },
];

#[cfg(test)]
mod nxm_registration_tests {
    #[test]
    fn safe_browser_url_blocks_non_http_and_control_chars() {
        assert!(super::is_safe_browser_url("https://www.nexusmods.com/stardewvalley/mods/56529?tab=files&file_id=1"));
        assert!(super::is_safe_browser_url("http://127.0.0.1:8080/"));
        assert!(!super::is_safe_browser_url("file:///etc/passwd"));
        assert!(!super::is_safe_browser_url("javascript:alert(1)"));
        assert!(!super::is_safe_browser_url("https://example.com\ncalc.exe"));
    }

    #[test]
    fn nxm_registration_check_does_not_crash() {
        // Value depends on the machine; this only guards the native lookup itself.
        let _ = super::is_nxm_protocol_registered();
    }
}
