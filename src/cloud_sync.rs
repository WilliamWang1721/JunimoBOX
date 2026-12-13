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

// Pulls are overlays, not mirror deletions: files not present upstream remain
// local. Stage the complete input first, then prepare each replacement on its
// destination volume. An I/O error during activation rolls back in reverse order.
struct PullFile {
    incoming: PathBuf,
    destination: PathBuf,
    private: bool,
    fingerprint: ring::digest::Digest,
}

// Hash only the bytes we actually staged. This is also used lazily during an
// error rollback, to avoid discarding edits made by another process meanwhile.
struct PullHashReader<R> {
    reader: R,
    hash: ring::digest::Context,
}

impl<R> PullHashReader<R> {
    fn new(reader: R) -> Self {
        Self { reader, hash: ring::digest::Context::new(&ring::digest::SHA256) }
    }
}

impl<R: std::io::Read> std::io::Read for PullHashReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let read = self.reader.read(buf)?;
        self.hash.update(&buf[..read]);
        Ok(read)
    }
}

fn pull_file_fingerprint(path: &Path) -> std::io::Result<ring::digest::Digest> {
    let mut reader = PullHashReader::new(fs::File::open(path)?);
    std::io::copy(&mut reader, &mut std::io::sink())?;
    Ok(reader.hash.finish())
}

struct PullPlan {
    staging: crate::util::TempPathGuard,
    files: Vec<PullFile>,
    destinations: std::collections::HashSet<PathBuf>,
}

fn transaction_dir(parent: &Path, prefix: &str) -> Result<crate::util::TempPathGuard, String> {
    let path = parent.join(format!(
        ".junimobox-{prefix}-{}-{}",
        std::process::id(),
        crate::util::next_unique_seq(),
    ));
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(&path)
        .map_err(|e| format!("无法建立同步暂存目录 {}: {e}", path.display()))?;
    Ok(crate::util::TempPathGuard::new(path))
}

fn local_metadata(path: &Path) -> Result<Option<fs::Metadata>, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if crate::util::is_symlink_or_reparse_point(&meta) => {
            Err(format!("同步路径不能包含链接或重解析点: {}", path.display()))
        }
        Ok(meta) => Ok(Some(meta)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("无法检查同步路径 {}: {e}", path.display())),
    }
}

// Canonicalize only the caller's chosen root or its existing ancestor. Paths
// below that root are not followed through symlinks/reparse points.
fn canonical_pull_root(root: &Path) -> Result<PathBuf, String> {
    let absolute = std::path::absolute(root)
        .map_err(|e| format!("同步目标目录无效 {}: {e}", root.display()))?;
    let mut existing = absolute.as_path();
    let mut suffix = Vec::new();
    loop {
        match fs::symlink_metadata(existing) {
            Ok(_) => {
                let mut base = existing.canonicalize()
                    .map_err(|e| format!("无法访问同步目标 {}: {e}", existing.display()))?;
                if !base.is_dir() {
                    return Err(format!("同步目标不是目录: {}", base.display()));
                }
                while let Some(name) = suffix.pop() {
                    base.push(name);
                }
                return Ok(base);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                suffix.push(existing.file_name()
                    .ok_or_else(|| format!("同步目标目录无效: {}", absolute.display()))?);
                existing = existing.parent()
                    .ok_or_else(|| format!("同步目标目录无效: {}", absolute.display()))?;
            }
            Err(e) => return Err(format!("无法访问同步目标 {}: {e}", existing.display())),
        }
    }
}

fn private_stage_file(path: &Path) -> std::io::Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path)
}

fn check_target_parent(parent: &Path) -> Result<Vec<PathBuf>, String> {
    let mut missing = Vec::new();
    // Walk top-down. In particular do not examine a path through a junction
    // before checking the junction itself.
    let dirs: Vec<_> = parent.ancestors().filter(|p| p.has_root()).collect();
    for path in dirs.into_iter().rev() {
        match local_metadata(path)? {
            Some(meta) if meta.is_dir() => {}
            Some(_) => return Err(format!("同步目标的上级路径不是目录: {}", path.display())),
            None => missing.push(path.to_path_buf()),
        }
    }
    Ok(missing)
}

fn target_file_metadata(path: &Path) -> Result<Option<fs::Metadata>, String> {
    check_target_parent(path.parent().ok_or_else(|| format!("同步目标无效: {}", path.display()))?)?;
    let meta = local_metadata(path)?;
    if meta.as_ref().is_some_and(|m| !m.is_file()) {
        return Err(format!("同步目标不是普通文件: {}", path.display()));
    }
    Ok(meta)
}

fn destination_key(path: &Path) -> PathBuf {
    // Windows and default macOS volumes are case-insensitive. Reject alternate
    // spellings rather than installing an ambiguous bundle.
    #[cfg(any(windows, target_os = "macos"))]
    { PathBuf::from(path.to_string_lossy().to_lowercase()) }
    #[cfg(not(any(windows, target_os = "macos")))]
    { path.to_path_buf() }
}

impl PullPlan {
    fn new() -> Result<Self, String> {
        Ok(Self {
            staging: transaction_dir(&std::env::temp_dir(), "cloud-input")?,
            files: Vec::new(),
            destinations: std::collections::HashSet::new(),
        })
    }

    fn stage_file(
        &mut self,
        base: &Path,
        relative: &Path,
        private: bool,
        reader: impl std::io::Read,
    ) -> Result<(), String> {
        use std::io::Read;
        use std::path::Component;
        let mut reader = PullHashReader::new(reader);
        let components: Vec<_> = relative.components().collect();
        if components.is_empty() || components.len() > 65
            || !components.iter().all(|c| matches!(c, Component::Normal(_)))
        {
            return Err(format!("无效的同步文件路径: {}", relative.display()));
        }
        #[cfg(windows)]
        for component in &components {
            let value = component.as_os_str().to_string_lossy();
            if value.contains(':') || value.ends_with('.') || value.ends_with(' ') {
                return Err(format!("无效的 Windows 同步路径: {}", relative.display()));
            }
        }
        let destination = base.join(relative);
        if !self.destinations.insert(destination_key(&destination)) {
            return Err(format!("同步包中有重复的目标文件: {}", destination.display()));
        }
        let incoming = self.staging.path().join(self.files.len().to_string());
        let mut f = private_stage_file(&incoming)
            .map_err(|e| format!("无法暂存同步文件 {}: {e}", relative.display()))?;
        let config = if private {
            matches!(relative.to_str(), Some("config.json" | "profiles.json"))
        } else {
            false
        };
        if config {
            const MAX_CONFIG_BYTES: u64 = 32 * 1024 * 1024;
            let bytes = std::io::copy(&mut (&mut reader).take(MAX_CONFIG_BYTES + 1), &mut f)
                .map_err(|e| format!("无法完整读取同步配置 {}: {e}", relative.display()))?;
            drop(f);
            if bytes > MAX_CONFIG_BYTES {
                return Err(format!("同步配置 {} 超出大小限制", relative.display()));
            }
            let bytes = fs::read(&incoming)
                .map_err(|e| format!("读入同步配置 {} 失败: {e}", relative.display()))?;
            validate_sync_config(relative.to_str().unwrap(), &bytes)?;
        } else {
            std::io::copy(&mut reader, &mut f)
                .map_err(|e| format!("无法完整读取同步文件 {}: {e}", relative.display()))?;
        }
        self.files.push(PullFile {
            incoming, destination, private, fingerprint: reader.hash.finish(),
        });
        Ok(())
    }

    fn apply(self, before_commit: impl FnOnce() -> Result<(), String>) -> Result<usize, String> {
        for file in &self.files {
            if file.destination.ancestors().skip(1)
                .any(|p| self.destinations.contains(&destination_key(p)))
            {
                return Err(format!("同步包的目录与文件发生冲突: {}", file.destination.display()));
            }
        }
        apply_pull_files(&self.files, before_commit, |_, _| Ok(()))
    }
}

fn prepare_pull_tree(
    plan: &mut PullPlan,
    source: &Path,
    destination: &Path,
    relative: &Path,
    depth: usize,
) -> Result<(), String> {
    if depth > 64 {
        return Err(format!("同步目录层级超过限制: {}", source.display()));
    }
    let Some(meta) = local_metadata(source)? else { return Ok(()) };
    if !meta.is_dir() {
        return Err(format!("同步来源不是目录: {}", source.display()));
    }
    let entries = fs::read_dir(source).map_err(|e| format!("读取同步目录 {} 失败: {e}", source.display()))?;
    for entry in entries {
        let item = entry.map_err(|e| format!("读取同步目录项失败: {e}"))?;
        if item.file_name() == ".DS_Store" || item.file_name() == "__MACOSX" {
            continue;
        }
        let path = item.path();
        let Some(meta) = local_metadata(&path)? else {
            return Err(format!("同步来源在读取时消失: {}", path.display()));
        };
        let name = relative.join(item.file_name());
        if meta.is_dir() {
            prepare_pull_tree(plan, &path, destination, &name, depth + 1)?;
        } else if meta.is_file() {
            let f = fs::File::open(&path).map_err(|e| format!("读取同步文件 {} 失败: {e}", path.display()))?;
            plan.stage_file(destination, &name, false, f)?;
        } else {
            return Err(format!("同步来源不是普通文件: {}", path.display()));
        }
    }
    Ok(())
}

fn prepare_folder_pull(
    remote: &Path,
    saves_dir: Option<&Path>,
    library_dir: &Path,
    data_root: &Path,
    cfg: &CloudSyncConfig,
) -> Result<PullPlan, String> {
    let mut plan = PullPlan::new()?;
    if cfg.sync_config {
        let src = remote.join("config");
        if let Some(meta) = local_metadata(&src)? {
            if !meta.is_dir() {
                return Err(format!("同步配置来源不是目录: {}", src.display()));
            }
            let destination = canonical_pull_root(data_root)?;
            for name in ["config.json", "profiles.json"] {
                let path = src.join(name);
                if let Some(meta) = local_metadata(&path)? {
                    if !meta.is_file() {
                        return Err(format!("同步配置不是普通文件: {}", path.display()));
                    }
                    let f = fs::File::open(&path).map_err(|e| format!("读取同步配置 {name} 失败: {e}"))?;
                    plan.stage_file(&destination, Path::new(name), true, f)?;
                }
            }
        }
    }
    if let Some(saves) = saves_dir.filter(|_| cfg.sync_saves) {
        prepare_pull_tree(&mut plan, &remote.join("saves"), &canonical_pull_root(saves)?, Path::new(""), 0)?;
    }
    if cfg.sync_mods {
        prepare_pull_tree(&mut plan, &remote.join("mods"), &canonical_pull_root(library_dir)?, Path::new(""), 0)?;
    }
    Ok(plan)
}

struct PreparedPullFile {
    destination: PathBuf,
    staging: crate::util::TempPathGuard,
    existed: bool,
    fingerprint: ring::digest::Digest,
    saved_original: bool,
    activated: bool,
}

impl PreparedPullFile {
    fn stage(file: &PullFile, created_dirs: &mut Vec<PathBuf>) -> Result<Option<Self>, String> {
        let prior = target_file_metadata(&file.destination)?;
        if !file.private
            && prior.as_ref().is_some_and(|m| fs::metadata(&file.incoming).is_ok_and(|s| s.len() == m.len()))
            && file_content_matches(&file.incoming, &file.destination)?
        {
            return Ok(None);
        }
        let parent = file.destination.parent().unwrap();
        for path in check_target_parent(parent)? {
            fs::create_dir(&path)
                .map_err(|e| format!("无法创建同步目标目录 {}: {e}", path.display()))?;
            created_dirs.push(path);
        }
        let staging = transaction_dir(parent, "cloud-swap")?;
        let incoming = staging.path().join("incoming");
        let prepare = (|| -> std::io::Result<()> {
            // Moving the spool is cheap when both are on the same volume.
            // Otherwise copy once; the complete source already passed validation.
            let out = match fs::rename(&file.incoming, &incoming) {
                Ok(()) => fs::OpenOptions::new().write(true).open(&incoming)?,
                Err(_) => {
                    let mut out = private_stage_file(&incoming)?;
                    let mut input = fs::File::open(&file.incoming)?;
                    std::io::copy(&mut input, &mut out)?;
                    out
                }
            };
            if !file.private {
                if let Some(meta) = &prior {
                    // Preserve ordinary permissions on existing Mods/saves.
                    // Clear privilege bits rather than reapply them to incoming content.
                    let permissions = meta.permissions();
                    #[cfg(unix)]
                    let permissions = {
                        use std::os::unix::fs::PermissionsExt;
                        fs::Permissions::from_mode(permissions.mode() & 0o777)
                    };
                    out.set_permissions(permissions)?;
                }
            }
            out.sync_all()
        })();
        prepare.map_err(|e| format!("无法完整写入同步暂存文件 {}: {e}", file.destination.display()))?;
        Ok(Some(Self {
            destination: file.destination.clone(),
            staging,
            existed: prior.is_some(),
            fingerprint: file.fingerprint,
            saved_original: false,
            activated: false,
        }))
    }

    fn activate(
        &mut self,
        inject: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<(), String> {
        let exists = target_file_metadata(&self.destination)?.is_some();
        if self.existed != exists {
            return Err(format!("同步目标在提交前已变化: {}", self.destination.display()));
        }
        if exists {
            let previous = self.staging.path().join("previous");
            fs::rename(&self.destination, &previous)
                .map_err(|e| format!("无法保留同步目标原件 {}: {e}", self.destination.display()))?;
            self.saved_original = true;
        }
        inject(&self.destination)?;
        fs::rename(self.staging.path().join("incoming"), &self.destination)
            .map_err(|e| format!("无法启用同步文件 {}: {e}", self.destination.display()))?;
        self.activated = true;
        Ok(())
    }

    fn rollback(&mut self) -> Result<(), String> {
        if !self.activated && !self.saved_original {
            return Ok(());
        }
        let outcome: Result<(), String> = (|| {
            let current = target_file_metadata(&self.destination)?;
            if self.activated && current.is_some() {
                let installed = pull_file_fingerprint(&self.destination)
                    .map_err(|e| format!("无法核对正在回滚的文件内容: {e}"))?;
                if installed.as_ref() != self.fingerprint.as_ref() {
                    return Err("同步文件在回滚前已被其他程序修改，未覆盖".into());
                }
                // Move the just-activated file aside rather than deleting the
                // destination before we know we can restore an original.
                fs::rename(&self.destination, self.staging.path().join("failed-incoming"))
                    .map_err(|e| e.to_string())?;
            } else if !self.activated && current.is_some() {
                return Err("同步目标在回滚时被其他程序占用，未覆盖".into());
            }
            if self.saved_original {
                let original = self.staging.path().join("previous");
                fs::rename(&original, &self.destination).map_err(|e| e.to_string())?;
            }
            Ok(())
        })();
        if let Err(e) = outcome {
            if self.saved_original {
                self.staging.disarm(); // do not clean up the only retained copy
                return Err(format!(
                    "无法完整回滚 {}: {e}。恢复文件保留在 {}",
                    self.destination.display(), self.staging.path().display(),
                ));
            }
            return Err(format!("无法完整回滚 {}: {e}", self.destination.display()));
        }
        Ok(())
    }
}

fn file_content_matches(a: &Path, b: &Path) -> Result<bool, String> {
    use std::io::{BufRead, BufReader};
    let compare = (|| -> std::io::Result<bool> {
        let mut a = BufReader::new(fs::File::open(a)?);
        let mut b = BufReader::new(fs::File::open(b)?);
        loop {
            let left = a.fill_buf()?;
            let right = b.fill_buf()?;
            if left.is_empty() || right.is_empty() {
                return Ok(left.is_empty() && right.is_empty());
            }
            let len = left.len().min(right.len());
            if left[..len] != right[..len] {
                return Ok(false);
            }
            a.consume(len);
            b.consume(len);
        }
    })();
    compare.map_err(|e| format!("无法比较本地同步文件 {}: {e}", b.display()))
}

fn apply_pull_files(
    files: &[PullFile],
    before_commit: impl FnOnce() -> Result<(), String>,
    before_activate: impl Fn(usize, &Path) -> Result<(), String>,
) -> Result<usize, String> {
    let mut created_dirs = Vec::new();
    let mut prepared = Vec::new();
    let result: Result<usize, String> = (|| {
        for file in files {
            if let Some(prepared_file) = PreparedPullFile::stage(file, &mut created_dirs)? {
                prepared.push(prepared_file);
            }
        }
        before_commit()?;
        for (index, file) in prepared.iter_mut().enumerate() {
            file.activate(|path| before_activate(index, path))?;
        }
        Ok(prepared.len())
    })();
    match result {
        Ok(count) => Ok(count),
        Err(mut error) => {
            for file in prepared.iter_mut().rev() {
                if let Err(recovery) = file.rollback() {
                    error.push_str(&format!("\n{recovery}"));
                }
            }
            drop(prepared);
            for path in created_dirs.iter().rev() {
                let _ = fs::remove_dir(path); // leave any new content created by someone else
            }
            Err(error)
        }
    }
}

fn prepare_zip_pull(
    zip_path: &Path,
    saves_dir: Option<&Path>,
    library_dir: &Path,
    data_root: &Path,
    cfg: &CloudSyncConfig,
) -> Result<PullPlan, String> {
    let f = fs::File::open(zip_path).map_err(|e| format!("打开同步包失败: {e}"))?;
    let mut za = zip::ZipArchive::new(f).map_err(|e| format!("解析同步包失败: {e}"))?;
    let mut plan = PullPlan::new()?;
    let config_root = cfg.sync_config.then(|| canonical_pull_root(data_root)).transpose()?;
    let saves_root = saves_dir.filter(|_| cfg.sync_saves).map(canonical_pull_root).transpose()?;
    let mods_root = cfg.sync_mods.then(|| canonical_pull_root(library_dir)).transpose()?;
    for i in 0..za.len() {
        let mut entry = za.by_index(i).map_err(|e| format!("读取同步包失败: {e}"))?;
        let Some(enclosed) = entry.enclosed_name() else { continue; };
        let (base, relative, private) = if let Ok(r) = enclosed.strip_prefix("config") {
            (config_root.as_deref(), r, true)
        } else if let Ok(r) = enclosed.strip_prefix("saves") {
            (saves_root.as_deref(), r, false)
        } else if let Ok(r) = enclosed.strip_prefix("mods") {
            (mods_root.as_deref(), r, false)
        } else {
            continue;
        };
        let Some(base) = base else { continue; };
        if entry.is_dir() || relative.as_os_str().is_empty() {
            continue;
        }
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err(format!("同步包不能包含链接: {}", relative.display()));
        }
        plan.stage_file(base, relative, private, &mut entry)?;
    }
    Ok(plan)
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
        let res = run_sync_blocking(&cfg, direction, saves_dir.as_deref(), &library_dir, &data_root, || {
            // The UI prevents internal starts while a pull is active. Recheck a
            // game launched elsewhere after the potentially long download/stage.
            if crate::process_ctrl::is_stardew_process_running() {
                Err("云端拉取提交前检测到游戏正在运行，未修改本地文件。请退出游戏后重试。".into())
            } else {
                Ok(())
            }
        });
        let _ = tx.send(res);
    });
    rx
}

fn run_sync_blocking(
    cfg: &CloudSyncConfig,
    direction: SyncDirection,
    saves_dir: Option<&Path>,
    library_dir: &Path,
    data_root: &Path,
    before_commit: impl FnOnce() -> Result<(), String>,
) -> Result<String, String> {
    let target = cfg.target_path_or_url.trim();
    if target.is_empty() {
        return Err("请先填写同步目标路径或服务器地址".into());
    }

    match cfg.protocol {
        SyncProtocol::ICloud | SyncProtocol::OneDrive | SyncProtocol::GoogleDrive | SyncProtocol::SmbFolder => {
            let remote_root = PathBuf::from(target);
            let mut total_files = 0usize;
            match direction {
                SyncDirection::Upload => {
                    fs::create_dir_all(&remote_root)
                        .map_err(|e| format!("无法访问同步目录 {}: {e}", remote_root.display()))?;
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
                    if !remote_root.is_dir() {
                        return Err(format!("无法访问同步目录: {}", remote_root.display()));
                    }
                    let count = prepare_folder_pull(&remote_root, saves_dir, library_dir, data_root, cfg)?
                        .apply(before_commit)?;
                    Ok(format!("✓ 已从 {} 增量拉取 {count} 个文件", cfg.protocol.label()))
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
                    let res = prepare_zip_pull(&dl_zip, saves_dir, library_dir, data_root, cfg)
                        .and_then(|plan| plan.apply(before_commit));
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
        assert!(run_sync_blocking(&cfg, SyncDirection::Upload, None, &data, &data, || Ok(())).is_err());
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
        let up = run_sync_blocking(&cfg, SyncDirection::Upload, Some(&saves), &lib, &data, || Ok(())).unwrap();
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
        let n = prepare_zip_pull(&zip_path, None, &lib_dir, &data_root, &cfg).unwrap()
            .apply(|| Ok(())).unwrap();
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

#[cfg(test)]
mod pull_transaction_tests {
    use super::*;

    fn fixture() -> crate::util::TempPathGuard {
        transaction_dir(&std::env::temp_dir(), "cloud-test").unwrap()
    }

    fn config_bytes(player: &str) -> Vec<u8> {
        let mut c = crate::config::AppConfig::default();
        c.nexus_username = player.into();
        serde_json::to_vec(&c).unwrap()
    }

    fn smb_cfg(target: &Path) -> CloudSyncConfig {
        CloudSyncConfig {
            protocol: SyncProtocol::SmbFolder,
            target_path_or_url: target.display().to_string(),
            sync_saves: true, sync_mods: true, sync_config: true,
            ..Default::default()
        }
    }

    #[test]
    fn smb_invalid_late_profile_leaves_existing_config_and_data_untouched() {
        let root = fixture();
        let data = root.path().join("local-config");
        let library = root.path().join("local-mods");
        let saves = root.path().join("local-saves");
        let remote = root.path().join("SMB");
        for dir in [&data, &library, &saves, &remote.join("config"), &remote.join("saves"), &remote.join("mods")] {
            fs::create_dir_all(dir).unwrap();
        }
        let old_config = config_bytes("local");
        fs::write(data.join("config.json"), &old_config).unwrap();
        fs::write(saves.join("Farm"), b"old-save").unwrap();
        fs::write(library.join("asset"), b"old-mod").unwrap();
        fs::write(remote.join("config/config.json"), config_bytes("remote")).unwrap();
        fs::write(remote.join("config/profiles.json"), b"}").unwrap();
        fs::write(remote.join("saves/Farm"), b"new-save").unwrap();
        fs::write(remote.join("mods/asset"), b"new-mod").unwrap();
        let result = run_sync_blocking(
            &smb_cfg(&remote), SyncDirection::Download, Some(&saves), &library, &data, || Ok(()),
        );
        assert!(result.unwrap_err().contains("profiles.json"));
        assert_eq!(fs::read(data.join("config.json")).unwrap(), old_config);
        assert_eq!(fs::read(saves.join("Farm")).unwrap(), b"old-save");
        assert_eq!(fs::read(library.join("asset")).unwrap(), b"old-mod");
    }

    fn build_zip(path: &Path, items: &[(&str, &[u8])]) {
        let out = fs::File::create(path).unwrap();
        let mut zip = zip::ZipWriter::new(out);
        for &(name, bytes) in items {
            zip.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(bytes).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn zip_invalid_late_profile_leaves_earlier_save_and_mod_untouched() {
        let root = fixture();
        let data = root.path().join("data");
        let library = root.path().join("library");
        let saves = root.path().join("saves");
        for dir in [&data, &library, &saves] {
            fs::create_dir(dir).unwrap();
        }
        let old = config_bytes("local");
        fs::write(data.join("config.json"), &old).unwrap();
        fs::write(saves.join("Farm"), b"old-save").unwrap();
        let zip = root.path().join("bundle.zip");
        let new = config_bytes("remote");
        build_zip(&zip, &[
            ("saves/Farm", b"new-save"),
            ("mods/new", b"new-mod"),
            ("config/config.json", &new),
            ("config/profiles.json", b"{"),
        ]);
        let res = prepare_zip_pull(&zip, Some(&saves), &library, &data, &smb_cfg(root.path()));
        assert!(res.err().unwrap().contains("profiles.json"));
        assert_eq!(fs::read(data.join("config.json")).unwrap(), old);
        assert_eq!(fs::read(saves.join("Farm")).unwrap(), b"old-save");
        assert!(!library.join("new").exists());
    }

    #[test]
    fn zip_late_activation_failure_restores_originals_and_removes_new_files() {
        let root = fixture();
        let data = root.path().join("data");
        let library = root.path().join("library");
        let saves = root.path().join("saves");
        for dir in [&data, &library, &saves] {
            fs::create_dir(dir).unwrap();
        }
        let old = config_bytes("local");
        fs::write(data.join("config.json"), &old).unwrap();
        fs::write(saves.join("Farm"), b"old").unwrap();
        let zip = root.path().join("bundle.zip");
        let new = config_bytes("remote");
        build_zip(&zip, &[
            ("config/config.json", &new),
            ("mods/new/assets/example", b"created"),
            ("saves/Farm", b"NEW"),
        ]);
        let plan = prepare_zip_pull(&zip, Some(&saves), &library, &data, &smb_cfg(root.path())).unwrap();
        let err = apply_pull_files(&plan.files, || Ok(()), |i, dest| {
            if i == 2 {
                // The original has already been moved aside. Rollback must
                // include this failing entry, not only earlier successful ones.
                assert!(!dest.exists());
                Err("simulated activation failure".into())
            } else {
                Ok(())
            }
        }).unwrap_err();
        assert_eq!(err, "simulated activation failure");
        assert_eq!(fs::read(data.join("config.json")).unwrap(), old);
        assert_eq!(fs::read(saves.join("Farm")).unwrap(), b"old");
        assert!(fs::read_dir(&library).unwrap().next().is_none());
        assert!(!fs::read_dir(&data).unwrap().any(|x| x.unwrap().file_name().to_string_lossy().starts_with(".junimobox-")));
        assert!(!fs::read_dir(&saves).unwrap().any(|x| x.unwrap().file_name().to_string_lossy().starts_with(".junimobox-")));
    }

    #[test]
    fn rollback_failure_keeps_the_original_and_reports_the_recovery_path() {
        let root = fixture();
        let data = root.path().join("data");
        let library = root.path().join("library");
        fs::create_dir(&data).unwrap();
        fs::create_dir(&library).unwrap();
        let destination = library.join("asset");
        fs::write(&destination, b"old").unwrap();
        let zip = root.path().join("bundle.zip");
        build_zip(&zip, &[("mods/asset", b"NEW")]);
        let plan = prepare_zip_pull(&zip, None, &library, &data, &smb_cfg(root.path())).unwrap();
        let err = apply_pull_files(&plan.files, || Ok(()), |_, dest| {
            fs::write(dest, b"other writer").unwrap();
            Err("simulated late activation failure".into())
        }).unwrap_err();
        assert_eq!(fs::read(&destination).unwrap(), b"other writer");
        let recovery = fs::read_dir(&library).unwrap()
            .map(|x| x.unwrap().path())
            .find(|p| p.is_dir()).unwrap();
        // The pull plan uses canonical absolute paths (Windows can add its
        // extended-length prefix), while read_dir preserves the input spelling.
        let reported_path = recovery.canonicalize().unwrap();
        assert!(err.contains(&reported_path.display().to_string()), "{err}");
        assert_eq!(fs::read(recovery.join("previous")).unwrap(), b"old");
    }

    #[test]
    fn earlier_target_edited_after_activation_is_not_clobbered_by_rollback() {
        let root = fixture();
        let data = root.path().join("data");
        let library = root.path().join("library");
        fs::create_dir(&data).unwrap();
        fs::create_dir(&library).unwrap();
        let destination = library.join("first");
        fs::write(&destination, b"old").unwrap();
        let zip = root.path().join("bundle.zip");
        build_zip(&zip, &[("mods/first", b"NEW"), ("mods/second", b"error")]);
        let plan = prepare_zip_pull(&zip, None, &library, &data, &smb_cfg(root.path())).unwrap();
        let err = apply_pull_files(&plan.files, || Ok(()), |i, _| {
            if i == 1 {
                // Same length as the incoming update. An in-place write may
                // also have the same timestamp on lower-resolution volumes.
                fs::write(&destination, b"EXT").unwrap();
                Err("simulated later activation failure".into())
            } else {
                Ok(())
            }
        }).unwrap_err();
        assert_eq!(fs::read(&destination).unwrap(), b"EXT");
        let recovery = fs::read_dir(&library).unwrap()
            .map(|x| x.unwrap().path())
            .find(|p| p.is_dir()).unwrap();
        // The pull plan uses canonical absolute paths (Windows can add its
        // extended-length prefix), while read_dir preserves the input spelling.
        let reported_path = recovery.canonicalize().unwrap();
        assert!(err.contains(&reported_path.display().to_string()), "{err}");
        assert_eq!(fs::read(recovery.join("previous")).unwrap(), b"old");
        assert!(!library.join("second").exists());
    }

    #[test]
    fn precommit_guard_leaves_changes_unapplied_then_successful_pull_applies_them() {
        let root = fixture();
        let data = root.path().join("data");
        let library = root.path().join("library");
        let remote = root.path().join("remote");
        fs::create_dir(&data).unwrap();
        fs::create_dir_all(remote.join("mods")).unwrap();
        fs::write(remote.join("mods/asset"), b"NEW").unwrap();
        fs::create_dir_all(&library).unwrap();
        fs::write(library.join("asset"), b"old").unwrap();
        fs::write(library.join("not-in-remote"), b"retain").unwrap();
        let cfg = smb_cfg(&remote);
        let err = run_sync_blocking(&cfg, SyncDirection::Download, None, &library, &data, || {
            Err("game started during staging".into())
        }).unwrap_err();
        assert_eq!(err, "game started during staging");
        assert_eq!(fs::read(library.join("asset")).unwrap(), b"old");
        run_sync_blocking(&cfg, SyncDirection::Download, None, &library, &data, || Ok(())).unwrap();
        assert_eq!(fs::read(library.join("asset")).unwrap(), b"NEW");
        assert_eq!(fs::read(library.join("not-in-remote")).unwrap(), b"retain");
        let res = run_sync_blocking(&cfg, SyncDirection::Download, None, &library, &data, || Ok(())).unwrap();
        assert!(res.contains("0 个文件"));
    }

    #[cfg(unix)]
    #[test]
    fn zip_does_not_write_through_a_destination_directory_symlink() {
        use std::os::unix::fs::symlink;
        let root = fixture();
        let library = root.path().join("library");
        let data = root.path().join("data");
        let unrelated = root.path().join("unrelated");
        for dir in [&library, &data, &unrelated] {
            fs::create_dir(dir).unwrap();
        }
        symlink(&unrelated, library.join("Mod")).unwrap();
        fs::write(unrelated.join("asset"), b"original").unwrap();
        let zip = root.path().join("bundle.zip");
        build_zip(&zip, &[("mods/Mod/asset", b"updated")]);
        let res = prepare_zip_pull(&zip, None, &library, &data, &smb_cfg(root.path())).unwrap().apply(|| Ok(()));
        assert!(res.is_err());
        assert_eq!(fs::read(unrelated.join("asset")).unwrap(), b"original");
    }
}
