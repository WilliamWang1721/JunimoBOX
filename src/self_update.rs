//! GitHub Release auto-updater (Stable & Preview channels) + safe data-preserving overwrite installer.

use crate::config::UpdateChannel;
use serde::Deserialize;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

pub const GITHUB_REPO: &str = "WilliamWang1721/JunimoBox";

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub version: String,
    pub body: String,
    pub html_url: String,
    pub prerelease: bool,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    /// Lower-case hex SHA-256 that GitHub reports for the asset (`digest` field), when present.
    pub asset_sha256: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UpdateCheckEvent {
    UpToDate {
        current: String,
        channel: UpdateChannel,
    },
    UpdateAvailable(ReleaseInfo),
    CheckFailed(String),
    DownloadProgress {
        downloaded: u64,
        total: u64,
    },
    DownloadReady {
        path: PathBuf,
        release: ReleaseInfo,
    },
    DownloadFailed(String),
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    /// GitHub's own checksum for the uploaded file, e.g. `sha256:<hex>`.
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

fn parse_ver_tuple(raw: &str) -> ((u32, u32, u32), Option<String>) {
    let cleaned = raw.trim().trim_start_matches(['v', 'V']);
    let (core, pre) = match cleaned.split_once('-') {
        Some((c, p)) => (c, Some(p.to_lowercase())),
        None => (cleaned, None),
    };
    let mut parts = core.split('.').map(|s| s.parse::<u32>().unwrap_or(0));
    let major = parts.next().unwrap_or(0);
    let minor = parts.next().unwrap_or(0);
    let patch = parts.next().unwrap_or(0);
    ((major, minor, patch), pre)
}

/// Compares two pre-release suffixes the SemVer way: dot-separated, numeric parts compared as numbers
/// (so `preview.10` > `preview.9`), numeric parts sort before text parts, and a longer list wins a tie.
fn cmp_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let mut ai = a.split('.');
    let mut bi = b.split('.');
    loop {
        match (ai.next(), bi.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) => {
                let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
                    (Ok(nx), Ok(ny)) => nx.cmp(&ny),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => x.cmp(y),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
        }
    }
}

/// Returns true if `remote_tag` is newer than `current_ver`.
pub fn is_remote_release_newer(current_ver: &str, remote_tag: &str, remote_prerelease: bool) -> bool {
    let (cur_nums, cur_pre) = parse_ver_tuple(current_ver);
    let (rem_nums, rem_pre) = parse_ver_tuple(remote_tag);
    if rem_nums != cur_nums {
        return rem_nums > cur_nums;
    }
    match (cur_pre, rem_pre) {
        (Some(_), None) => !remote_prerelease,
        (None, Some(_)) => false,
        (Some(cp), Some(rp)) => cmp_prerelease(&rp, &cp) == std::cmp::Ordering::Greater,
        (None, None) => false,
    }
}

fn select_platform_asset(assets: &[GhAsset]) -> Option<&GhAsset> {
    #[cfg(target_os = "macos")]
    {
        // Only take a DMG built for this Mac's CPU (or a universal one): an Apple Silicon build
        // cannot run on an Intel Mac, so falling back to "any .dmg" would install a broken app.
        let want_arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" };
        assets.iter().find(|a| {
            let low = a.name.to_lowercase();
            low.ends_with(".dmg") && (low.contains(want_arch) || low.contains("universal"))
        })
    }
    #[cfg(target_os = "windows")]
    {
        assets
            .iter()
            .find(|a| {
                let low = a.name.to_lowercase();
                low.ends_with(".zip") && low.contains("windows")
            })
            .or_else(|| assets.iter().find(|a| a.name.to_lowercase().ends_with(".exe")))
            .or_else(|| assets.iter().find(|a| a.name.to_lowercase().ends_with(".zip")))
    }
    #[cfg(target_os = "linux")]
    {
        let want_arch = if cfg!(target_arch = "aarch64") {
            "aarch64"
        } else {
            "x86_64"
        };
        let alt_arch = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "amd64"
        };
        let is_appimage = std::env::var_os("APPIMAGE").is_some_and(|v| !v.is_empty());
        let arch_match = |low: &str| low.contains(want_arch) || low.contains(alt_arch);
        if is_appimage {
            if let Some(a) = assets
                .iter()
                .find(|a| {
                    let low = a.name.to_lowercase();
                    low.ends_with(".appimage") && arch_match(&low)
                })
            {
                return Some(a);
            }
        }
        assets
            .iter()
            .find(|a| {
                let low = a.name.to_lowercase();
                low.ends_with(".tar.gz") && low.contains("linux") && arch_match(&low)
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let low = a.name.to_lowercase();
                    low.ends_with(".appimage") && arch_match(&low)
                })
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let low = a.name.to_lowercase();
                    low.ends_with(".tar.gz") && low.contains("linux")
                })
            })
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        assets.first()
    }
}

/// Spawns a non-blocking GitHub Release check for the selected channel (Stable or Preview).
pub fn spawn_check_github_release(channel: UpdateChannel) -> Receiver<UpdateCheckEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases?per_page=15");
        let resp = ureq::get(&url)
            .set("User-Agent", concat!("JunimoBox/", env!("CARGO_PKG_VERSION")))
            .set("Accept", "application/vnd.github+json")
            .timeout(std::time::Duration::from_secs(12))
            .call();

        let releases: Vec<GhRelease> = match resp {
            Ok(r) => match r.into_json() {
                Ok(list) => list,
                Err(e) => {
                    let _ = tx.send(UpdateCheckEvent::CheckFailed(format!("解析 GitHub Release 失败: {e}")));
                    return;
                }
            },
            Err(e) => {
                let _ = tx.send(UpdateCheckEvent::CheckFailed(format!("无法连接 GitHub 检查更新: {e}")));
                return;
            }
        };

        let candidate = releases.into_iter().find(|r| {
            if r.draft {
                return false;
            }
            match channel {
                UpdateChannel::Stable => !r.prerelease,
                UpdateChannel::Preview => true,
            }
        });

        let Some(rel) = candidate else {
            let _ = tx.send(UpdateCheckEvent::UpToDate {
                current: env!("CARGO_PKG_VERSION").to_string(),
                channel,
            });
            return;
        };

        let current = env!("CARGO_PKG_VERSION");
        let is_preview_tag = rel.prerelease || parse_ver_tuple(&rel.tag_name).1.is_some();

        // Only offer a strictly newer version. (Offering any preview whose tag merely differs from the
        // running version would downgrade a stable build to its own preview, and loop forever when a
        // preview build's Cargo.toml version doesn't carry the `-preview.N` suffix.)
        let newer = is_remote_release_newer(current, &rel.tag_name, is_preview_tag);

        if !newer {
            let _ = tx.send(UpdateCheckEvent::UpToDate {
                current: current.to_string(),
                channel,
            });
            return;
        }

        let (asset_name, asset_url, asset_size, asset_sha256) = match select_platform_asset(&rel.assets) {
            Some(a) => (
                a.name.clone(),
                a.browser_download_url.clone(),
                a.size,
                a.digest
                    .as_deref()
                    .and_then(|d| d.strip_prefix("sha256:"))
                    .map(|h| h.trim().to_ascii_lowercase()),
            ),
            None => (String::new(), String::new(), 0, None),
        };

        let version = rel.tag_name.trim_start_matches(['v', 'V']).to_string();
        let info = ReleaseInfo {
            version,
                body: rel.body.unwrap_or_default(),
            html_url: rel.html_url,
            prerelease: is_preview_tag,
                asset_name,
            asset_url,
            asset_size,
            asset_sha256,
        };
        let _ = tx.send(UpdateCheckEvent::UpdateAvailable(info));
    });
    rx
}

/// Downloads the GitHub Release installer asset to a temp directory with streaming progress.
pub fn spawn_download_release_asset(release: ReleaseInfo) -> Receiver<UpdateCheckEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        if release.asset_url.is_empty() {
            let _ = tx.send(UpdateCheckEvent::DownloadFailed(
                "该 Release 未包含适配当前系统的安装包资产，请前往 GitHub 页面查看".into(),
            ));
            return;
        }

        // Only download from GitHub over HTTPS.
        if !release.asset_url.starts_with("https://github.com/") {
            let _ = tx.send(UpdateCheckEvent::DownloadFailed("更新包地址不是 GitHub 官方下载地址，已拒绝下载".into()));
            return;
        }

        // Per-read timeout instead of a whole-request deadline: a large DMG on a slow connection to
        // GitHub can legitimately take longer than a few minutes, but a stalled connection still fails.
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(20))
            .timeout_read(std::time::Duration::from_secs(60))
            .build();
        let resp = match agent
            .get(&release.asset_url)
            .set("User-Agent", concat!("JunimoBox/", env!("CARGO_PKG_VERSION")))
            .call()
        {
            Ok(r) => r,
            Err(e) => {
                let _ = tx.send(UpdateCheckEvent::DownloadFailed(format!("下载更新包失败: {e}")));
                return;
            }
        };

        let total = resp
            .header("Content-Length")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(release.asset_size);

        let dl_dir = std::env::temp_dir().join("junimobox_auto_update");
        let _ = fs::create_dir_all(&dl_dir);
        let safe_name = Path::new(&release.asset_name)
            .file_name()
            .map(|n| n.to_owned())
            .unwrap_or_else(|| "junimobox_update.bin".into());
        let target_path = dl_dir.join(safe_name);

        let mut file = match fs::File::create(&target_path) {
            Ok(f) => f,
            Err(e) => {
                let _ = tx.send(UpdateCheckEvent::DownloadFailed(format!("创建临时文件失败: {e}")));
                return;
            }
        };

        let mut reader = resp.into_reader();
        let mut hasher = ring::digest::Context::new(&ring::digest::SHA256);
        let mut buf = [0u8; 32 * 1024];
        let mut partial_guard = crate::util::TempPathGuard::new(target_path.clone());
        let mut downloaded: u64 = 0;
        let mut last_emit: u64 = 0;

        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if let Err(e) = file.write_all(&buf[..n]) {
                        drop(file);
                        let _ = tx.send(UpdateCheckEvent::DownloadFailed(format!("写入更新包失败: {e}")));
                        return;
                    }
                    hasher.update(&buf[..n]);
                    downloaded += n as u64;
                    if downloaded - last_emit >= 128 * 1024 || (total > 0 && downloaded >= total) {
                        last_emit = downloaded;
                        let _ = tx.send(UpdateCheckEvent::DownloadProgress { downloaded, total });
                    }
                }
                Err(e) => {
                    drop(file);
                    let _ = tx.send(UpdateCheckEvent::DownloadFailed(format!("网络中断，下载失败: {e}")));
                    return;
                }
            }
        }

        if downloaded == 0 {
            drop(file);
            let _ = tx.send(UpdateCheckEvent::DownloadFailed("下载到的更新包为空".into()));
            return;
        }
        if let Err(e) = file.flush().and_then(|_| file.sync_all()) {
            drop(file);
            let _ = tx.send(UpdateCheckEvent::DownloadFailed(format!("写入更新包失败: {e}")));
            return;
        }
        drop(file);
        partial_guard.disarm();

        // Integrity: the file must be exactly the size GitHub reports, and match GitHub's SHA-256 when given.
        // A connection that closes early without an error would otherwise leave a truncated installer
        // (fatal for the Windows .exe path, which copies the file straight over the running program).
        if release.asset_size > 0 && downloaded != release.asset_size {
            let _ = fs::remove_file(&target_path);
            let _ = tx.send(UpdateCheckEvent::DownloadFailed(format!(
                "更新包大小不对（收到 {downloaded} 字节，应为 {} 字节），可能下载不完整，已删除，请重试",
                release.asset_size
            )));
            return;
        }
        if let Some(expected) = &release.asset_sha256 {
            let actual: String = hasher
                .finish()
                .as_ref()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            if &actual != expected {
                let _ = fs::remove_file(&target_path);
                let _ = tx.send(UpdateCheckEvent::DownloadFailed(
                    "更新包校验失败（SHA-256 与 GitHub 记录不一致），已删除，请重试".into(),
                ));
                return;
            }
        }
        let _ = tx.send(UpdateCheckEvent::DownloadReady {
            path: target_path,
            release,
        });
    });
    rx
}

/// Detects the currently running `.app` bundle path on macOS, falling back to `/Applications/JunimoBox.app`.
#[cfg(target_os = "macos")]
pub fn current_app_bundle_path() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(app) = exe
            .ancestors()
            .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
        {
            return Some(app.to_path_buf());
        }
    }
    let default_app = if PathBuf::from("/Applications/JunimoBOX.app").exists() { PathBuf::from("/Applications/JunimoBOX.app") } else { PathBuf::from("/Applications/JunimoBox.app") };
    default_app.is_dir().then_some(default_app)
}

/// Applies an overwrite self-update while preserving all user data (including macOS Portable `JunimoBoxData`):
/// - macOS: `.dmg` disk image or `.app` bundle
/// - Windows: `.exe` executable or `.zip` portable package (pure-Rust in-place rename + restart, zero batch/PowerShell)
pub fn apply_overwrite_update(source_path: &Path) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let target_app = current_app_bundle_path()
            .ok_or_else(|| "请先将 JunimoBox.app 放入 /Applications 或从 .app 包启动后再执行覆盖更新".to_string())?;

        let ext = source_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        let (src_app, mount_point): (PathBuf, Option<PathBuf>) = if ext == "app" && source_path.is_dir() {
            (source_path.to_path_buf(), None)
        } else if ext == "dmg" && source_path.is_file() {
            let mnt = std::env::temp_dir().join(format!("junimobox_dmg_mnt_{}", std::process::id()));
            let _ = fs::remove_dir_all(&mnt);
            fs::create_dir_all(&mnt).map_err(|e| format!("创建临时挂载点失败: {e}"))?;
            let st = Command::new("hdiutil")
                .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
                .arg(&mnt)
                .arg(source_path)
                .status()
                .map_err(|e| format!("挂载 DMG 失败: {e}"))?;
            if !st.success() {
                return Err("挂载 DMG 镜像失败，请确认文件完整".into());
            }
            let found_app = fs::read_dir(&mnt)
                .ok()
                .and_then(|entries| {
                    entries
                        .flatten()
                        .map(|e| e.path())
                        .find(|p| p.is_dir() && p.extension().and_then(|e| e.to_str()) == Some("app"))
                })
                .ok_or_else(|| {
                    let _ = Command::new("hdiutil").args(["detach", "-quiet"]).arg(&mnt).status();
                    "DMG 镜像中未找到 .app 应用包".to_string()
                })?;
            (found_app, Some(mnt))
        } else {
            return Err("请选择有效的 .dmg 安装镜像或 .app 应用包".into());
        };

        let pid = std::process::id();
        let script_path = std::env::temp_dir().join(format!("junimobox_self_update_{pid}.sh"));
        let unmount_cmd = match &mount_point {
            Some(m) => format!("hdiutil detach -quiet {} || true", shell_quote(m)),
            None => "true".to_string(),
        };

        // Copy the new app next to the old one first, and only then swap. If the copy fails (no write
        // permission, disk full) the old app and its portable JunimoBoxData stay untouched and are
        // reopened. The portable data is moved with a same-volume rename, never through /tmp.
        let script = format!(
            r#"#!/bin/sh
sleep 1
while kill -0 {pid} 2>/dev/null; do sleep 0.2; done
TARGET={target}
SRC={src}
STAGE="$TARGET.updating"
fail() {{ rm -rf "$STAGE"; {unmount_cmd}; open -a "$TARGET"; rm -f {script_self}; exit 1; }}
rm -rf "$STAGE"
cp -R "$SRC" "$STAGE" || fail
{unmount_cmd}
if [ -d "$TARGET/Contents/MacOS/JunimoBoxData" ]; then
  mkdir -p "$STAGE/Contents/MacOS" || fail
  rm -rf "$STAGE/Contents/MacOS/JunimoBoxData"
  mv "$TARGET/Contents/MacOS/JunimoBoxData" "$STAGE/Contents/MacOS/JunimoBoxData" || fail
fi
OLD="$TARGET.old"
rm -rf "$OLD"
if mv "$TARGET" "$OLD" && mv "$STAGE" "$TARGET"; then
  rm -rf "$OLD"
else
  [ -d "$OLD" ] && [ ! -d "$TARGET" ] && mv "$OLD" "$TARGET"
  if [ -d "$STAGE/Contents/MacOS/JunimoBoxData" ] && [ ! -d "$TARGET/Contents/MacOS/JunimoBoxData" ]; then
    mv "$STAGE/Contents/MacOS/JunimoBoxData" "$TARGET/Contents/MacOS/JunimoBoxData"
  fi
  fail
fi
xattr -dr com.apple.quarantine "$TARGET" 2>/dev/null || true
LSREG="/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister"
if [ -x "$LSREG" ] && [ -d "$TARGET/Contents/Helpers/JunimoBoxNxmHandler.app" ]; then "$LSREG" -f "$TARGET/Contents/Helpers/JunimoBoxNxmHandler.app" || true; fi
open -a "$TARGET"
rm -f {script_self}
"#,
            pid = pid,
            target = shell_quote(&target_app),
            src = shell_quote(&src_app),
            unmount_cmd = unmount_cmd,
            script_self = shell_quote(&script_path),
        );

        fs::write(&script_path, script).map_err(|e| format!("写入更新脚本失败: {e}"))?;
        let _ = Command::new("chmod").arg("+x").arg(&script_path).status();
        Command::new("/bin/sh")
            .arg(&script_path)
            .spawn()
            .map_err(|e| format!("启动更新守护脚本失败: {e}"))?;

        std::process::exit(0);
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::time::Duration;

        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const DETACHED_PROCESS: u32 = 0x0000_0008;

        let raw_exe = std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {e}"))?;
        let current_exe = strip_windows_verbatim_prefix(&raw_exe);
        let app_dir = current_exe
            .parent()
            .ok_or_else(|| "无法定位 JunimoBox.exe 所在目录".to_string())?;
        let ext = source_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        if ext != "exe" && ext != "zip" {
            return Err("请选择新版 JunimoBox 的 .exe 可执行文件或 .zip 便携更新包".into());
        }

        // Pure-Rust in-place update: stage inside `app_dir` first, then swap atomically on the
        // same NTFS volume. Avoids .bat / PowerShell scripts that trigger AV heuristics and
        // ensures `current_exe` is never moved until the new binary is flushed & verified.
        let pid = std::process::id();
        let stage_dir = std::env::temp_dir().join(format!("junimobox_update_stage_{pid}"));
        let new_exe_src: PathBuf = if ext == "exe" {
            source_path.to_path_buf()
        } else {
            let _ = fs::remove_dir_all(&stage_dir);
            fs::create_dir_all(&stage_dir).map_err(|e| format!("创建临时解压目录失败: {e}"))?;
            if let Err(e) = extract_zip_safely(source_path, &stage_dir) {
                let _ = fs::remove_dir_all(&stage_dir);
                return Err(e);
            }
            let found = find_file_case_insensitive(&stage_dir, "junimobox.exe")
                .or_else(|| find_any_exe(&stage_dir))
                .ok_or_else(|| {
                    let _ = fs::remove_dir_all(&stage_dir);
                    "更新压缩包中未找到 JunimoBox.exe".to_string()
                })?;
            if let Err(e) = copy_companion_entries(found.parent().unwrap_or(&stage_dir), app_dir, &found) {
                let _ = fs::remove_dir_all(&stage_dir);
                return Err(e);
            }
            found
        };

        let expected_len = fs::metadata(&new_exe_src)
            .map(|m| m.len())
            .map_err(|e| {
                let _ = fs::remove_dir_all(&stage_dir);
                format!("读取新版程序文件信息失败: {e}")
            })?;
        if expected_len == 0 {
            let _ = fs::remove_dir_all(&stage_dir);
            return Err("新版 JunimoBox.exe 文件大小为 0，更新包可能已损坏".into());
        }

        let (staged_new, old_exe) = windows_update_stage_paths(&current_exe, pid);
        let _ = fs::remove_file(&staged_new);
        let _ = fs::remove_file(&old_exe);

        // Stage the new binary inside `app_dir` BEFORE touching `current_exe`.
        // This validates directory writability and guarantees the subsequent rename is same-volume.
        if let Err(e) = copy_and_sync_file(&new_exe_src, &staged_new) {
            let _ = fs::remove_file(&staged_new);
            let _ = fs::remove_dir_all(&stage_dir);
            return Err(format!(
                "暂存新版程序到安装目录失败（请确认目录可写或未被安全软件拦截）: {e}"
            ));
        }

        // Clear NTFS Mark-of-the-Web alternate data stream on the staged file before swap.
        let staged_motw = PathBuf::from(format!("{}:Zone.Identifier", staged_new.display()));
        let _ = fs::remove_file(&staged_motw);
        let _ = fs::remove_dir_all(&stage_dir);

        let staged_len = fs::metadata(&staged_new).map(|m| m.len()).unwrap_or(0);
        if staged_len != expected_len {
            let _ = fs::remove_file(&staged_new);
            return Err(format!(
                "新版程序校验失败（预期 {expected_len} 字节，实际 {staged_len} 字节），可能被安全软件拦截，请将安装目录加入白名单后重试"
            ));
        }

        // Step 1: Move running exe to PID-unique backup name (with retries for transient AV/OneDrive locks).
        if let Err(e) = rename_with_retry(&current_exe, &old_exe, 10, Duration::from_millis(150)) {
            let _ = fs::remove_file(&staged_new);
            return Err(format!(
                "暂存当前程序失败（请确认目录可写且未被同步盘/安全软件占用）: {e}"
            ));
        }

        // Step 2: Atomically rename staged new binary into `current_exe`.
        if let Err(e) = rename_with_retry(&staged_new, &current_exe, 10, Duration::from_millis(150)) {
            let _ = rename_with_retry(&old_exe, &current_exe, 10, Duration::from_millis(150));
            let _ = fs::remove_file(&staged_new);
            return Err(format!("替换新版 JunimoBox.exe 失败（已回滚旧版本）: {e}"));
        }

        let current_motw = PathBuf::from(format!("{}:Zone.Identifier", current_exe.display()));
        let _ = fs::remove_file(&current_motw);

        // Verify the swapped executable is actually present & intact before launching.
        let swapped_len = fs::metadata(&current_exe).map(|m| m.len()).unwrap_or(0);
        if !current_exe.is_file() || swapped_len != expected_len {
            let _ = fs::remove_file(&current_exe);
            let _ = rename_with_retry(&old_exe, &current_exe, 10, Duration::from_millis(150));
            return Err(
                "新版 JunimoBox.exe 在写入后消失或被截断（通常由 Windows Defender / 杀毒软件误报隔离引起），已自动回滚旧版本。请将程序目录加入安全软件白名单后重试。"
                    .into(),
            );
        }

        // Step 3: Spawn detached new process with retry (Defender real-time scan may hold a brief lock).
        let mut spawn_result = None;
        let mut last_err = None;
        for attempt in 0..6 {
            match Command::new(&current_exe)
                .current_dir(app_dir)
                .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
                .spawn()
            {
                Ok(child) => {
                    spawn_result = Some(child);
                    break;
                }
                Err(e) => {
                    last_err = Some(e);
                    if attempt < 5 {
                        thread::sleep(Duration::from_millis(200));
                    }
                }
            }
        }

        let Some(mut child) = spawn_result else {
            let err_msg = last_err
                .map(|e| e.to_string())
                .unwrap_or_else(|| "未知错误".to_string());
            let _ = fs::remove_file(&current_exe);
            let _ = rename_with_retry(&old_exe, &current_exe, 10, Duration::from_millis(150));
            return Err(format!(
                "启动新版 JunimoBox 失败（已自动回滚旧版本）: {err_msg}"
            ));
        };

        // Brief liveness & file-existence check before exiting so we can still roll back if
        // AV immediately kills or quarantines the newly spawned binary.
        thread::sleep(Duration::from_millis(250));
        let vanished = !current_exe.is_file();
        let immediate_crash = matches!(child.try_wait(), Ok(Some(status)) if !status.success());
        if vanished || immediate_crash {
            let _ = fs::remove_file(&current_exe);
            let _ = rename_with_retry(&old_exe, &current_exe, 10, Duration::from_millis(150));
            return Err(
                "新版 JunimoBox 启动后立即退出或文件被移除（可能被安全软件拦截），已自动回滚旧版本。请将安装目录加入白名单或手动解压更新。"
                    .into(),
            );
        }

        std::process::exit(0);
    }

    #[cfg(target_os = "linux")]
    {
        let low = source_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_appimage_src = low.ends_with(".appimage");
        let is_targz_src = low.ends_with(".tar.gz") || low.ends_with(".tgz");
        if !is_appimage_src && !is_targz_src {
            return Err("请选择新版 JunimoBOX 的 .AppImage 或 .tar.gz 更新包".into());
        }

        let target_exe = std::env::var_os("APPIMAGE")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or(
                std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {e}"))?,
            );
        let pid = std::process::id();
        let script_path = std::env::temp_dir().join(format!("junimobox_self_update_{pid}.sh"));

        let script = if is_appimage_src {
            format!(
                r#"#!/bin/sh
sleep 1
while kill -0 {pid} 2>/dev/null; do sleep 0.2; done
TARGET={target}
SRC={src}
STAGE="$TARGET.updating"
cp -f "$SRC" "$STAGE" && chmod +x "$STAGE" && mv -f "$STAGE" "$TARGET"
nohup "$TARGET" >/dev/null 2>&1 &
rm -f {script_self}
"#,
                pid = pid,
                target = shell_quote(&target_exe),
                src = shell_quote(source_path),
                script_self = shell_quote(&script_path),
            )
        } else {
            let stage_dir = std::env::temp_dir().join(format!("junimobox_update_stage_{pid}"));
            format!(
                r#"#!/bin/sh
sleep 1
while kill -0 {pid} 2>/dev/null; do sleep 0.2; done
TARGET={target}
SRC={src}
STAGE={stage}
rm -rf "$STAGE" && mkdir -p "$STAGE"
if tar -xzf "$SRC" -C "$STAGE"; then
  NEW_BIN=$(find "$STAGE" -maxdepth 3 -type f \( -name "JunimoBOX" -o -name "junimobox" \) | head -n 1)
  if [ -n "$NEW_BIN" ]; then
    cp -f "$NEW_BIN" "$TARGET.updating" && chmod +x "$TARGET.updating" && mv -f "$TARGET.updating" "$TARGET"
  fi
fi
rm -rf "$STAGE"
nohup "$TARGET" >/dev/null 2>&1 &
rm -f {script_self}
"#,
                pid = pid,
                target = shell_quote(&target_exe),
                src = shell_quote(source_path),
                stage = shell_quote(&stage_dir),
                script_self = shell_quote(&script_path),
            )
        };

        fs::write(&script_path, script).map_err(|e| format!("写入 Linux 更新脚本失败: {e}"))?;
        let _ = Command::new("chmod").arg("+x").arg(&script_path).status();
        Command::new("/bin/sh")
            .arg(&script_path)
            .spawn()
            .map_err(|e| format!("启动更新守护脚本失败: {e}"))?;

        std::process::exit(0);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = source_path;
        Err("当前系统暂不支持自动覆盖更新".into())
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn shell_quote(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\'', "'\\''");
    format!("'{s}'")
}


/// Removes previous `.exe.old`, `.old.<pid>.exe`, and `.new.<pid>.exe` leftovers from
/// in-place Windows self-updates.
pub fn cleanup_old_exe_backup() {
    #[cfg(target_os = "windows")]
    {
        if let Ok(raw) = std::env::current_exe() {
            let cur = strip_windows_verbatim_prefix(&raw);
            let legacy_old = cur.with_extension("exe.old");
            if legacy_old.is_file() {
                let _ = fs::remove_file(&legacy_old);
            }
            if let (Some(dir), Some(stem)) = (
                cur.parent(),
                cur.file_stem().and_then(|s| s.to_str()),
            ) {
                let old_prefix = format!("{}.old.", stem.to_ascii_lowercase());
                let new_prefix = format!("{}.new.", stem.to_ascii_lowercase());
                if let Ok(rd) = fs::read_dir(dir) {
                    for ent in rd.flatten() {
                        let path = ent.path();
                        if !path.is_file() || path == cur {
                            continue;
                        }
                        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                            let low = name.to_ascii_lowercase();
                            if (low.starts_with(&old_prefix) || low.starts_with(&new_prefix))
                                && low.ends_with(".exe")
                            {
                                let _ = fs::remove_file(&path);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(any(target_os = "windows", test))]
fn strip_windows_verbatim_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        if !rest.is_empty() {
            return PathBuf::from(format!(r"\\{rest}"));
        }
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        if !rest.is_empty() {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

#[cfg(any(target_os = "windows", test))]
fn windows_update_stage_paths(current_exe: &Path, pid: u32) -> (PathBuf, PathBuf) {
    let parent = current_exe.parent().unwrap_or_else(|| Path::new("."));
    let stem = current_exe
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("JunimoBox");
    (
        parent.join(format!("{stem}.new.{pid}.exe")),
        parent.join(format!("{stem}.old.{pid}.exe")),
    )
}

#[cfg(target_os = "windows")]
fn copy_and_sync_file(src: &Path, dst: &Path) -> Result<(), String> {
    let mut reader = fs::File::open(src).map_err(|e| format!("打开源文件失败: {e}"))?;
    let mut writer = fs::File::create(dst).map_err(|e| format!("创建目标文件失败: {e}"))?;
    std::io::copy(&mut reader, &mut writer).map_err(|e| format!("复制文件失败: {e}"))?;
    writer.sync_all().map_err(|e| format!("刷新磁盘缓存失败: {e}"))?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn rename_with_retry(
    from: &Path,
    to: &Path,
    attempts: usize,
    delay: std::time::Duration,
) -> Result<(), String> {
    let mut last_err = None;
    for i in 0..attempts.max(1) {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if i + 1 < attempts {
                    thread::sleep(delay);
                }
            }
        }
    }
    Err(last_err
        .map(|e| e.to_string())
        .unwrap_or_else(|| "重命名失败".to_string()))
}

#[cfg(target_os = "windows")]
fn find_any_exe(dir: &Path) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    for ent in rd.flatten() {
        let path = ent.path();
        if path.is_dir() {
            if let Some(found) = find_any_exe(&path) {
                return Some(found);
            }
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("exe"))
        {
            return Some(path);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn extract_zip_safely(zip_path: &Path, dst_dir: &Path) -> Result<(), String> {
    let file = fs::File::open(zip_path).map_err(|e| format!("打开更新压缩包失败: {e}"))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("解析更新压缩包失败: {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("读取压缩条目失败: {e}"))?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            continue;
        };
        let out_path = dst_dir.join(rel);
        if entry.is_dir() {
            let _ = fs::create_dir_all(&out_path);
        } else {
            if let Some(parent) = out_path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let mut out_file = fs::File::create(&out_path)
                .map_err(|e| format!("写出更新文件失败: {e}"))?;
            std::io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("解压更新文件失败: {e}"))?;
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn find_file_case_insensitive(dir: &Path, target_lower: &str) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    for ent in rd.flatten() {
        let path = ent.path();
        if path.is_dir() {
            if let Some(found) = find_file_case_insensitive(&path, target_lower) {
                return Some(found);
            }
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(target_lower))
        {
            return Some(path);
        }
    }
    None
}

#[cfg(target_os = "windows")]
fn copy_companion_entries(src_root: &Path, dst_root: &Path, skip_exe: &Path) -> Result<(), String> {
    let rd = fs::read_dir(src_root).map_err(|e| format!("读取解压目录失败: {e}"))?;
    for ent in rd.flatten() {
        let path = ent.path();
        if path == skip_exe {
            continue;
        }
        let dst = dst_root.join(ent.file_name());
        if path.is_dir() {
            let _ = fs::create_dir_all(&dst);
            copy_companion_entries(&path, &dst, skip_exe)?;
        } else if path.is_file() {
            let _ = fs::copy(&path, &dst);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_stable_and_preview_versions() {
        assert!(is_remote_release_newer("4.1.0", "v4.1.1", false));
        assert!(is_remote_release_newer("4.1.0", "v4.2.0-preview.1", true));
        assert!(is_remote_release_newer("4.2.0-preview.1", "v4.2.0-preview.2", true));
        assert!(is_remote_release_newer("4.2.0-preview.2", "v4.2.0", false));
        assert!(!is_remote_release_newer("4.1.0", "v4.1.0", false));
        assert!(!is_remote_release_newer("4.2.0", "v4.1.9", false));
        assert!(is_remote_release_newer("4.2.0-preview.9", "v4.2.0-preview.10", true));
        assert!(!is_remote_release_newer("4.2.0-preview.10", "v4.2.0-preview.9", true));
        assert!(!is_remote_release_newer("4.2.0", "v4.2.0-preview.1", true));
    }

    #[test]
    fn strips_windows_verbatim_prefixes_and_builds_unique_stage_paths() {
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\C:\Users\Test\JunimoBox.exe")),
            PathBuf::from(r"C:\Users\Test\JunimoBox.exe")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\UNC\server\share\JunimoBox.exe")),
            PathBuf::from(r"\\server\share\JunimoBox.exe")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"C:\Apps\JunimoBox.exe")),
            PathBuf::from(r"C:\Apps\JunimoBox.exe")
        );

        let (staged_new, old_backup) =
            windows_update_stage_paths(Path::new("/apps/JunimoBox.exe"), 4242);
        assert_eq!(staged_new, PathBuf::from("/apps/JunimoBox.new.4242.exe"));
        assert_eq!(old_backup, PathBuf::from("/apps/JunimoBox.old.4242.exe"));
    }
}
