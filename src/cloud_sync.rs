use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyncProtocol {
    ICloud,
    OneDrive,
    GoogleDrive,
    SmbFolder,
    WebDav,
    Ftp,
}

impl SyncProtocol {
    pub fn label(self) -> &'static str {
        match self {
            Self::ICloud => "iCloud Drive",
            Self::OneDrive => "OneDrive",
            Self::GoogleDrive => "Google Drive",
            Self::SmbFolder => "SMB / 共享目录",
            Self::WebDav => "WebDAV (坚果云/NAS)",
            Self::Ftp => "FTP / FTPS",
        }
    }

    pub fn all() -> [Self; 6] {
        [
            Self::ICloud,
            Self::OneDrive,
            Self::GoogleDrive,
            Self::SmbFolder,
            Self::WebDav,
            Self::Ftp,
        ]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudSyncConfig {
    pub protocol: SyncProtocol,
    pub target_path_or_url: String,
    pub username: String,
    pub password: String,
    pub sync_saves: bool,
    pub sync_mods: bool,
    pub sync_config: bool,
}

impl Default for CloudSyncConfig {
    fn default() -> Self {
        Self {
            protocol: SyncProtocol::ICloud,
            target_path_or_url: detect_default_cloud_dir(SyncProtocol::ICloud)
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            username: String::new(),
            password: String::new(),
            sync_saves: true,
            sync_mods: true,
            sync_config: true,
        }
    }
}

pub fn detect_default_cloud_dir(proto: SyncProtocol) -> Option<PathBuf> {
    let home = crate::config::user_home_dir()?;
    match proto {
        SyncProtocol::ICloud => {
            let p = home.join("Library/Mobile Documents/com~apple~CloudDocs/JunimoBoxSync");
            Some(p)
        }
        SyncProtocol::OneDrive => {
            let mac = home.join("Library/CloudStorage");
            if let Ok(rd) = fs::read_dir(&mac) {
                for e in rd.flatten() {
                    if e.file_name().to_string_lossy().starts_with("OneDrive") {
                        return Some(e.path().join("JunimoBoxSync"));
                    }
                }
            }
            Some(home.join("OneDrive/JunimoBoxSync"))
        }
        SyncProtocol::GoogleDrive => {
            let mac = home.join("Library/CloudStorage");
            if let Ok(rd) = fs::read_dir(&mac) {
                for e in rd.flatten() {
                    if e.file_name().to_string_lossy().starts_with("GoogleDrive") {
                        return Some(e.path().join("My Drive/JunimoBoxSync"));
                    }
                }
            }
            Some(home.join("Google Drive/JunimoBoxSync"))
        }
        SyncProtocol::SmbFolder => Some(PathBuf::from("/Volumes/NAS/JunimoBoxSync")),
        SyncProtocol::WebDav => Some(PathBuf::from("https://dav.jianguoyun.com/dav/JunimoBoxSync")),
        SyncProtocol::Ftp => Some(PathBuf::from("ftp://192.168.1.2/JunimoBoxSync")),
    }
}

#[derive(Debug, Clone)]
pub enum SyncDirection {
    Upload,
    Download,
}

fn copy_tree_recursive(src: &Path, dst: &Path) -> Result<usize, String> {
    copy_tree_recursive_depth(src, dst, 0)
}

fn copy_tree_recursive_depth(src: &Path, dst: &Path, depth: usize) -> Result<usize, String> {
    if depth > 64 || !src.exists() {
        return Ok(0);
    }
    fs::create_dir_all(dst).map_err(|e| format!("创建目标目录失败: {e}"))?;
    let mut copied = 0usize;
    let entries = fs::read_dir(src).map_err(|e| format!("读取目录失败: {e}"))?;
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let p = entry.path();
        let name = entry.file_name();
        let ns = name.to_string_lossy();
        if ns == ".DS_Store" || ns == "__MACOSX" {
            continue;
        }
        let target = dst.join(&name);
        if ft.is_dir() {
            copied += copy_tree_recursive_depth(&p, &target, depth + 1)?;
        } else if ft.is_file() {
            // Skip identical mtime & size for fast incremental sync
            let skip = match (fs::metadata(&p), fs::metadata(&target)) {
                (Ok(ms), Ok(mt)) => {
                    ms.len() == mt.len()
                        && match (ms.modified().ok(), mt.modified().ok()) {
                            (Some(s), Some(t)) => t >= s,
                            _ => false,
                        }
                }
                _ => false,
            };
            if !skip {
                fs::copy(&p, &target).map_err(|e| format!("复制文件失败: {e}"))?;
                copied += 1;
            }
        }
    }
    Ok(copied)
}

fn unique_temp_zip_path(prefix: &str) -> PathBuf {
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    std::env::temp_dir().join(format!("{prefix}_{}_{ts}.zip", std::process::id()))
}

fn format_curl_user_config(username: &str, password: &str) -> String {
    let sanitize = |s: &str| -> String {
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            match c {
                '\r' | '\n' | '\0' => {}
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                other => out.push(other),
            }
        }
        out
    };
    format!("user = \"{}:{}\"\n", sanitize(username.trim()), sanitize(password))
}

fn run_curl(args: &[&str], username: &str, password: &str) -> Result<std::process::Output, String> {
    use std::process::Stdio;
    let mut cmd = Command::new("curl");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.args(args);
    let has_auth = !username.trim().is_empty();
    if has_auth {
        cmd.args(["-K", "-"]).stdin(Stdio::piped());
    }
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("调用传输组件失败: {e}"))?;
    if has_auth {
        if let Some(mut stdin) = child.stdin.take() {
            let cfg_line = format_curl_user_config(username, password);
            let _ = stdin.write_all(cfg_line.as_bytes());
        }
    }
    child.wait_with_output().map_err(|e| format!("调用传输组件失败: {e}"))
}

fn pack_sync_bundle_zip(
    saves_dir: Option<&Path>,
    library_dir: &Path,
    data_root: &Path,
    cfg: &CloudSyncConfig,
) -> Result<PathBuf, String> {
    let out_zip = unique_temp_zip_path("junimobox_cloud_bundle");
    let mut guard = crate::util::TempPathGuard::new(out_zip.clone());
    let file = fs::File::create(&out_zip).map_err(|e| format!("创建同步包失败: {e}"))?;
    let mut zw = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);

    if cfg.sync_config {
        let cfg_file = data_root.join("config.json");
        if cfg_file.is_file() {
            add_file_to_zip(&mut zw, &cfg_file, "config/config.json", opts)?;
        }
        let prof_file = data_root.join("profiles.json");
        if prof_file.is_file() {
            add_file_to_zip(&mut zw, &prof_file, "config/profiles.json", opts)?;
        }
    }
    if cfg.sync_saves {
        if let Some(sd) = saves_dir {
            if sd.is_dir() {
                add_dir_to_zip(&mut zw, sd, "saves", opts)?;
            }
        }
    }
    if cfg.sync_mods && library_dir.is_dir() {
        add_dir_to_zip(&mut zw, library_dir, "mods", opts)?;
    }
    zw.finish().map_err(|e| format!("打包同步文件失败: {e}"))?;
    guard.disarm();
    Ok(out_zip)
}

fn add_file_to_zip<W: Write + std::io::Seek>(
    zw: &mut zip::ZipWriter<W>,
    path: &Path,
    name: &str,
    opts: zip::write::SimpleFileOptions,
) -> Result<(), String> {
    zw.start_file(name, opts).map_err(|e| format!("{e}"))?;
    let mut f = fs::File::open(path).map_err(|e| format!("{e}"))?;
    std::io::copy(&mut f, zw).map_err(|e| format!("{e}"))?;
    Ok(())
}

fn add_dir_to_zip<W: Write + std::io::Seek>(
    zw: &mut zip::ZipWriter<W>,
    dir: &Path,
    prefix: &str,
    opts: zip::write::SimpleFileOptions,
) -> Result<(), String> {
    add_dir_to_zip_depth(zw, dir, prefix, opts, 0)
}

fn add_dir_to_zip_depth<W: Write + std::io::Seek>(
    zw: &mut zip::ZipWriter<W>,
    dir: &Path,
    prefix: &str,
    opts: zip::write::SimpleFileOptions,
    depth: usize,
) -> Result<(), String> {
    if depth > 32 {
        return Ok(());
    }
    let Ok(entries) = fs::read_dir(dir) else { return Ok(()) };
    for e in entries.flatten() {
        let p = e.path();
        let n = e.file_name().to_string_lossy().into_owned();
        if n == ".DS_Store" || n == "__MACOSX" { continue; }
        let Ok(meta) = fs::symlink_metadata(&p) else { continue };
        if crate::util::is_symlink_or_reparse_point(&meta) { continue; }
        let rel = format!("{prefix}/{n}");
        if meta.is_dir() {
            add_dir_to_zip_depth(zw, &p, &rel, opts, depth + 1)?;
        } else if meta.is_file() {
            add_file_to_zip(zw, &p, &rel, opts)?;
        }
    }
    Ok(())
}

fn validate_sync_config(name: &str, bytes: &[u8]) -> Result<(), String> {
    let result = match name {
        "config.json" => serde_json::from_slice::<crate::config::AppConfig>(bytes).map(|_| ()),
        "profiles.json" => serde_json::from_slice::<crate::profiles::ProfileStore>(bytes).map(|_| ()),
        _ => return Ok(()),
    };
    result.map_err(|e| format!("同步配置 {name} 无效: {e}"))
}

fn unpack_sync_bundle_zip(
    zip_path: &Path,
    saves_dir: Option<&Path>,
    library_dir: &Path,
    data_root: &Path,
    cfg: &CloudSyncConfig,
) -> Result<usize, String> {
    let f = fs::File::open(zip_path).map_err(|e| format!("打开同步包失败: {e}"))?;
    let mut za = zip::ZipArchive::new(f).map_err(|e| format!("解析同步包失败: {e}"))?;
    let mut count = 0usize;
    for i in 0..za.len() {
        let mut entry = za.by_index(i).map_err(|e| format!("{e}"))?;
        let Some(enclosed) = entry.enclosed_name() else {
            continue;
        };
        let (base, rel) = if let Ok(r) = enclosed.strip_prefix("config") {
            if !cfg.sync_config { continue; }
            (data_root, r)
        } else if let Ok(r) = enclosed.strip_prefix("saves") {
            if !cfg.sync_saves { continue; }
            let Some(sd) = saves_dir else { continue };
            (sd, r)
        } else if let Ok(r) = enclosed.strip_prefix("mods") {
            if !cfg.sync_mods { continue; }
            (library_dir, r)
        } else {
            continue;
        };
        let dst = base.join(rel);
        if entry.is_dir() || rel.as_os_str().is_empty() {
            let _ = fs::create_dir_all(&dst);
            continue;
        }
        if let Some(parent) = dst.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if base == data_root {
            use std::io::Read;
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes).map_err(|e| format!("{e}"))?;
            if let Some(name) = rel.to_str() {
                validate_sync_config(name, &bytes)?;
            }
            crate::config::atomic_write_private(&dst, bytes).map_err(|e| format!("{e}"))?;
        } else {
            let mut out = fs::File::create(&dst).map_err(|e| format!("{e}"))?;
            std::io::copy(&mut entry, &mut out).map_err(|e| format!("{e}"))?;
        }
        count += 1;
    }
    Ok(count)
}

pub fn spawn_cloud_sync(
    cfg: CloudSyncConfig,
    direction: SyncDirection,
    saves_dir: Option<PathBuf>,
    library_dir: PathBuf,
    data_root: PathBuf,
) -> Receiver<Result<String, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = run_sync_blocking(&cfg, direction, saves_dir.as_deref(), &library_dir, &data_root);
        let _ = tx.send(res);
    });
    rx
}

pub fn run_sync_blocking(
    cfg: &CloudSyncConfig,
    direction: SyncDirection,
    saves_dir: Option<&Path>,
    library_dir: &Path,
    data_root: &Path,
) -> Result<String, String> {
    let target = cfg.target_path_or_url.trim();
    if target.is_empty() {
        return Err("请先填写同步目标路径或服务器地址".into());
    }

    match cfg.protocol {
        SyncProtocol::ICloud | SyncProtocol::OneDrive | SyncProtocol::GoogleDrive | SyncProtocol::SmbFolder => {
            let remote_root = PathBuf::from(target);
            fs::create_dir_all(&remote_root).map_err(|e| format!("无法访问同步目录 {}: {e}", remote_root.display()))?;
            let mut total_files = 0usize;
            match direction {
                SyncDirection::Upload => {
                    if cfg.sync_config {
                        let dst_cfg = remote_root.join("config");
                        fs::create_dir_all(&dst_cfg).map_err(|e| format!("创建配置同步目录失败: {e}"))?;
                        for fname in ["config.json", "profiles.json"] {
                            let src = data_root.join(fname);
                            if src.is_file() {
                                let bytes = fs::read(&src).map_err(|e| format!("读取 {fname} 失败: {e}"))?;
                                crate::config::atomic_write_private(&dst_cfg.join(fname), bytes)
                                    .map_err(|e| format!("上传 {fname} 失败: {e}"))?;
                                total_files += 1;
                            }
                        }
                    }
                    if cfg.sync_saves {
                        if let Some(sd) = saves_dir {
                            total_files += copy_tree_recursive(sd, &remote_root.join("saves"))?;
                        }
                    }
                    if cfg.sync_mods {
                        total_files += copy_tree_recursive(library_dir, &remote_root.join("mods"))?;
                    }
                    Ok(format!("✓ 已通过 {} 增量上传 {total_files} 个变更文件", cfg.protocol.label()))
                }
                SyncDirection::Download => {
                    if cfg.sync_config {
                        let src_cfg = remote_root.join("config");
                        for fname in ["config.json", "profiles.json"] {
                            let s = src_cfg.join(fname);
                            if s.is_file() {
                                let bytes = fs::read(&s).map_err(|e| format!("读取同步配置 {fname} 失败: {e}"))?;
                                validate_sync_config(fname, &bytes)?;
                                crate::config::atomic_write_private(&data_root.join(fname), bytes)
                                    .map_err(|e| format!("下载 {fname} 失败: {e}"))?;
                                total_files += 1;
                            }
                        }
                    }
                    if cfg.sync_saves {
                        if let Some(sd) = saves_dir {
                            total_files += copy_tree_recursive(&remote_root.join("saves"), sd)?;
                        }
                    }
                    if cfg.sync_mods {
                        total_files += copy_tree_recursive(&remote_root.join("mods"), library_dir)?;
                    }
                    Ok(format!("✓ 已从 {} 增量拉取 {total_files} 个文件", cfg.protocol.label()))
                }
            }
        }
        SyncProtocol::WebDav | SyncProtocol::Ftp => {
            let base = target.trim_end_matches('/');
            let remote_file = format!("{base}/junimobox_sync_bundle.zip");
            match direction {
                SyncDirection::Upload => {
                    let zip_path = pack_sync_bundle_zip(saves_dir, library_dir, data_root, cfg)?;
                    let zip_str = zip_path.to_string_lossy().into_owned();
                    let mut args = vec!["-fsSL", "--max-time", "120"];
                    if matches!(cfg.protocol, SyncProtocol::Ftp) {
                        args.push("--ftp-create-dirs");
                    }
                    args.extend(["-T", zip_str.as_str(), remote_file.as_str()]);
                    let out = run_curl(&args, &cfg.username, &cfg.password);
                    let _ = fs::remove_file(&zip_path);
                    let out = out?;
                    if out.status.success() {
                        Ok(format!("✓ 已通过 {} 上传完整同步包至 {remote_file}", cfg.protocol.label()))
                    } else {
                        Err(format!("{} 上传失败: {}", cfg.protocol.label(), String::from_utf8_lossy(&out.stderr).trim()))
                    }
                }
                SyncDirection::Download => {
                    let dl_zip = unique_temp_zip_path("junimobox_cloud_dl");
                    let dl_str = dl_zip.to_string_lossy().into_owned();
                    let args = ["-fsSL", "--max-time", "120", "-o", dl_str.as_str(), remote_file.as_str()];
                    let out = run_curl(&args, &cfg.username, &cfg.password);
                    let out = match out {
                        Ok(o) => o,
                        Err(e) => {
                            let _ = fs::remove_file(&dl_zip);
                            return Err(e);
                        }
                    };
                    if !out.status.success() {
                        let _ = fs::remove_file(&dl_zip);
                        return Err(format!("{} 拉取失败: {}", cfg.protocol.label(), String::from_utf8_lossy(&out.stderr).trim()));
                    }
                    let res = unpack_sync_bundle_zip(&dl_zip, saves_dir, library_dir, data_root, cfg);
                    let _ = fs::remove_file(&dl_zip);
                    let cnt = res?;
                    Ok(format!("✓ 已从 {} 拉取并恢复 {cnt} 个文件", cfg.protocol.label()))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_upload_reports_config_write_failure() {
        let root = crate::util::unique_temp_path("junimobox-cloud-test", "");
        let _guard = crate::util::TempPathGuard::new(root.clone());
        let data = root.join("Data");
        let remote = root.join("Remote");
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(remote.join("config/config.json")).unwrap();
        fs::write(data.join("config.json"), "{}").unwrap();
        let cfg = CloudSyncConfig {
            protocol: SyncProtocol::SmbFolder,
            target_path_or_url: remote.display().to_string(),
            sync_saves: false,
            sync_mods: false,
            ..Default::default()
        };
        assert!(run_sync_blocking(&cfg, SyncDirection::Upload, None, &data, &data).is_err());
    }

    #[test]
    fn syncs_saves_mods_and_config_incrementally_via_folder_backend() {
        let base = std::env::temp_dir().join(format!("junimobox_sync_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let saves = base.join("Saves");
        let lib = base.join("Library");
        let data = base.join("Data");
        let remote = base.join("CloudRemote");
        fs::create_dir_all(saves.join("Farm_1")).unwrap();
        fs::create_dir_all(lib.join("TestMod")).unwrap();
        fs::create_dir_all(&data).unwrap();
        fs::write(saves.join("Farm_1/Farm_1"), "<SaveGame/>").unwrap();
        fs::write(lib.join("TestMod/config.json"), "{}").unwrap();
        fs::write(data.join("config.json"), "{}").unwrap();

        let cfg = CloudSyncConfig {
            protocol: SyncProtocol::SmbFolder,
            target_path_or_url: remote.display().to_string(),
            ..Default::default()
        };
        let up = run_sync_blocking(&cfg, SyncDirection::Upload, Some(&saves), &lib, &data).unwrap();
        assert!(up.contains("上传"));
        assert!(remote.join("mods/TestMod/config.json").is_file());
        assert!(remote.join("saves/Farm_1/Farm_1").is_file());

        let _ = fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod review_tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn unpack_rejects_zip_slip_and_handles_dirs() {
        let base = std::env::temp_dir().join(format!("junimobox_cs_zip_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let data_root = base.join("data");
        let lib_dir = base.join("mods");
        fs::create_dir_all(&data_root).unwrap();
        fs::create_dir_all(&lib_dir).unwrap();

        let zip_path = base.join("bundle.zip");
        {
            let f = fs::File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = SimpleFileOptions::default();
            zw.add_directory("config/", opts).unwrap();
            zw.start_file("config/app.json", opts).unwrap();
            zw.write_all(br#"{"ok":true}"#).unwrap();
            zw.start_file("config/../../evil.txt", opts).unwrap();
            zw.write_all(b"pwned").unwrap();
            zw.start_file("/etc/evil_abs.txt", opts).unwrap();
            zw.write_all(b"abs").unwrap();
            zw.finish().unwrap();
        }

        let cfg = CloudSyncConfig {
            sync_config: true,
            sync_saves: false,
            sync_mods: false,
            ..Default::default()
        };
        let n = unpack_sync_bundle_zip(&zip_path, None, &lib_dir, &data_root, &cfg).unwrap();
        assert_eq!(n, 1);
        assert_eq!(fs::read_to_string(data_root.join("app.json")).unwrap(), r#"{"ok":true}"#);
        assert!(!base.join("evil.txt").exists());
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn curl_auth_config_escapes_special_chars_and_strips_newlines() {
        let cfg = format_curl_user_config(" alice ", "p@\"ss\\word\nurl = evil");
        assert_eq!(cfg, "user = \"alice:p@\\\"ss\\\\wordurl = evil\"\n");
    }
}
