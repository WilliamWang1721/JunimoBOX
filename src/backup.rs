use crate::config::BackupSettings;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Debug, Clone)]
pub struct BackupSnapshot {
    pub file_name: String,
    pub path: PathBuf,
    pub reason: String,
    pub size_bytes: u64,
    pub created_unix: u64,
}

const SAVE_ARCHIVE_COMMENT: &str = "JunimoBOX:save-snapshot:v1:";

fn save_root_fingerprint(path: &Path) -> io::Result<String> {
    let canonical = match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() && !crate::util::is_symlink_or_reparse_point(&meta) => path.canonicalize()?,
        Ok(_) => return Err(io::Error::new(io::ErrorKind::InvalidInput, "save root is not an ordinary directory")),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            // Recovery after accidental deletion can identify the original
            // directory by its existing parent and original leaf name.
            let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no save parent"))?;
            let leaf = path.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no save name"))?;
            parent.canonicalize()?.join(leaf)
        }
        Err(err) => return Err(err),
    };
    let bytes = canonical.as_os_str().as_encoded_bytes();
    Ok(ring::digest::digest(&ring::digest::SHA256, bytes).as_ref().iter()
        .map(|b| format!("{b:02x}")).collect())
}

pub fn locate_snapshot_root(snapshot: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    let archive = ZipArchive::new(File::open(snapshot).ok()?).ok()?;
    let comment = std::str::from_utf8(archive.comment()).ok()?;
    if let Some(id) = comment.strip_prefix(SAVE_ARCHIVE_COMMENT) {
        roots.iter().find(|root| save_root_fingerprint(root).is_ok_and(|hash| hash == id)).cloned()
    } else {
        // A legacy snapshot can only target one unambiguous, existing root.
        let mut existing = roots.iter().filter(|root| root.is_dir());
        let root = existing.next()?;
        existing.next().is_none().then(|| root.clone())
    }
}

fn snapshot_reason<'a>(name: &'a str, prefix: &str) -> Option<&'a str> {
    let (stamp, reason) = name.strip_prefix(prefix)?.strip_suffix(".zip")?.split_once("__")?;
    let mut parts = stamp.split('-');
    let seconds = parts.next()?;
    if seconds.is_empty() || !seconds.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if parts.any(|p| p.is_empty() || !p.bytes().all(|c| c.is_ascii_digit())) {
        return None;
    }
    Some(reason)
}

impl BackupSnapshot {
    pub fn is_save_backup(&self) -> bool {
        snapshot_reason(&self.file_name, "Saves_").is_some()
    }
}

pub fn stardew_saves_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
            return Some(appdata.join("StardewValley").join("Saves"));
        }
        None
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            let p = PathBuf::from(xdg).join("StardewValley/Saves");
            if p.is_dir() {
                return Some(p);
            }
        }
        let home = crate::config::user_home_dir()?;
        let native = home.join(".config/StardewValley/Saves");
        if native.is_dir() {
            return Some(native);
        }
        let flatpak = home.join(".var/app/com.valvesoftware.Steam/.config/StardewValley/Saves");
        if flatpak.is_dir() {
            return Some(flatpak);
        }
        Some(native)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let home = crate::config::user_home_dir()?;
        Some(home.join(".config/StardewValley/Saves"))
    }
}

pub(crate) fn known_save_roots_for_restore() -> Vec<PathBuf> {
    let mut roots: Vec<_> = stardew_saves_dir().into_iter().collect();
    #[cfg(target_os = "linux")]
    {
        let mut candidates = Vec::new();
        if let Some(config) = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute()) {
            candidates.push(config.join("StardewValley/Saves"));
        }
        if let Some(home) = crate::config::user_home_dir() {
            candidates.push(home.join(".config/StardewValley/Saves"));
            candidates.push(home.join(".var/app/com.valvesoftware.Steam/.config/StardewValley/Saves"));
        }
        for dir in candidates {
            if !roots.contains(&dir) {
                roots.push(dir);
            }
        }
    }
    roots.dedup();
    roots
}

pub fn dir_size_bytes(dir: &Path) -> u64 {
    fn walk(dir: &Path, depth: usize) -> u64 {
        if depth > 32 {
            return 0;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return 0;
        };
        let mut total = 0u64;
        for entry in entries.flatten() {
            let p = entry.path();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            // Never follow symlinks/junctions to prevent infinite recursion or double-counting
            if crate::util::is_symlink_or_reparse_point(&meta) {
                continue;
            }
            if meta.is_dir() {
                total = total.saturating_add(walk(&p, depth + 1));
            } else {
                total = total.saturating_add(meta.len());
            }
        }
        total
    }
    walk(dir, 0)
}

pub fn list_backups(backup_root: &Path) -> Vec<BackupSnapshot> {
    let Ok(entries) = fs::read_dir(backup_root) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let Some(reason) = snapshot_reason(&file_name, "Saves_")
            .or_else(|| snapshot_reason(&file_name, "ModData_"))
            .map(str::to_owned)
        else {
            continue;
        };
        let Ok(meta) = fs::symlink_metadata(&path) else { continue };
        if !meta.is_file() || crate::util::is_symlink_or_reparse_point(&meta) {
            continue;
        }
        // New snapshots include a unique serial in their name. Keep
        // filesystem timestamps as a fallback for legacy archives.
        let size_bytes = meta.len();
        let created_unix = meta.modified().ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs()).unwrap_or(0);

        list.push(BackupSnapshot {
            file_name,
            path,
            reason,
            size_bytes,
            created_unix,
        });
    }
    list.sort_by(|a, b| b.created_unix.cmp(&a.created_unix).then_with(|| b.file_name.cmp(&a.file_name)));
    list
}

pub fn create_save_backup(
    saves_dir: &Path,
    backup_root: &Path,
    reason: &str,
    settings: &BackupSettings,
) -> Result<BackupSnapshot, String> {
    let snapshot = write_save_backup(saves_dir, backup_root, reason)?;
    prune_old_backups(backup_root, settings.max_keep.max(1), &[&snapshot.path]);
    Ok(snapshot)
}

fn write_save_backup(
    saves_dir: &Path,
    backup_root: &Path,
    reason: &str,
) -> Result<BackupSnapshot, String> {
    if !saves_dir.is_dir() {
        return Err("未找到星露谷存档目录 (~/.config/StardewValley/Saves)".into());
    }
    fs::create_dir_all(backup_root).map_err(|e| format!("创建备份目录失败: {e}"))?;

    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let source = saves_dir.canonicalize().map_err(|e| format!("读取存档目录失败: {e}"))?;
    let destination = backup_root.canonicalize().map_err(|e| format!("读取备份目录失败: {e}"))?;
    if destination.starts_with(&source) {
        return Err("Backup directory must be outside the saves directory.".into());
    }
    let safe_reason: String = reason
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let file_name = format!(
        "Saves_{}-{:09}-{}-{:020}__{safe_reason}.zip",
        now.as_secs(), now.subsec_nanos(), std::process::id(), crate::util::next_unique_seq()
    );
    let out_path = backup_root.join(&file_name);

    let tmp_path = backup_root.join(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        crate::util::next_unique_seq()
    ));
    let mut tmp_guard = crate::util::TempPathGuard::new(tmp_path.clone());
    let file = fs::OpenOptions::new().write(true).create_new(true).open(&tmp_path)
        .map_err(|e| format!("创建备份文件失败: {e}"))?;
    let mut zip = ZipWriter::new(file);
    let root_id = save_root_fingerprint(&source).map_err(|e| format!("识别存档目录失败: {e}"))?;
    zip.set_comment(format!("{SAVE_ARCHIVE_COMMENT}{root_id}"));
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    add_dir_to_zip(&mut zip, saves_dir, saves_dir, opts)
        .map_err(|e| format!("压缩存档失败: {e}"))?;
    zip.finish().and_then(|file| Ok(file.sync_all()?))
        .map_err(|e| format!("完成压缩失败: {e}"))?;
    fs::rename(&tmp_path, &out_path).map_err(|e| format!("提交备份文件失败: {e}"))?;
    tmp_guard.disarm();

    let size_bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    Ok(BackupSnapshot {
        file_name,
        path: out_path,
        reason: reason.to_string(),
        size_bytes,
        created_unix: now.as_secs(),
    })
}

fn add_dir_to_zip(
    zip: &mut ZipWriter<File>,
    root: &Path,
    current: &Path,
    opts: SimpleFileOptions,
) -> io::Result<()> {
    fn walk(
        zip: &mut ZipWriter<File>,
        root: &Path,
        current: &Path,
        opts: SimpleFileOptions,
        depth: usize,
    ) -> io::Result<()> {
        if depth > 32 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "save tree is too deep"));
        }
        for entry in fs::read_dir(current)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name();
            if name.to_string_lossy() == ".DS_Store" {
                continue;
            }
            let meta = fs::symlink_metadata(&path)?;
            if crate::util::is_symlink_or_reparse_point(&meta) {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if meta.is_dir() {
                zip.add_directory(format!("{rel}/"), opts)?;
                walk(zip, root, &path, opts, depth + 1)?;
            } else if meta.is_file() {
                zip.start_file(rel, opts)?;
                let mut f = File::open(&path)?;
                io::copy(&mut f, zip)?;
            }
        }
        Ok(())
    }
    walk(zip, root, current, opts, 0)
}

fn prune_old_backups(backup_root: &Path, max_keep: usize, preserve: &[&Path]) {
    // Don't delete files based on their names alone, and never rotate legacy
    // archives (their origin cannot be verified).
    let mut kept = 0;
    for old in list_backups(backup_root).into_iter().filter(|s| s.is_save_backup()) {
        let owned = File::open(&old.path)
            .ok()
            .and_then(|f| ZipArchive::new(f).ok())
            .is_some_and(|zip| zip.comment().starts_with(SAVE_ARCHIVE_COMMENT.as_bytes()));
        if !owned {
            continue;
        }
        if preserve.contains(&old.path.as_path()) {
            continue;
        }
        if kept < max_keep.saturating_sub(preserve.len()) {
            kept += 1;
        } else {
            let _ = fs::remove_file(old.path);
        }
    }
}

fn set_restore_mtime(path: &Path, modified: std::time::SystemTime) -> io::Result<()> {
    #[cfg(windows)]
    let file = {
        use std::os::windows::fs::OpenOptionsExt;
        // SetFileTime needs FILE_WRITE_ATTRIBUTES, even on a copied read-only file.
        const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;
        fs::OpenOptions::new().access_mode(FILE_WRITE_ATTRIBUTES).open(path)?
    };
    #[cfg(not(windows))]
    let file = File::open(path)?;
    file.set_times(fs::FileTimes::new().set_modified(modified))
}

fn clone_restore_tree(source: &Path, destination: &Path, depth: usize) -> io::Result<()> {
    if depth > 64 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "restore tree is too deep"));
    }
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let meta = fs::symlink_metadata(entry.path())?;
        if crate::util::is_symlink_or_reparse_point(&meta) {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "restore tree contains a link"));
        }
        let target = destination.join(entry.file_name());
        if meta.is_dir() {
            fs::create_dir(&target)?;
            clone_restore_tree(&entry.path(), &target, depth + 1)?;
        } else if meta.is_file() {
            fs::copy(entry.path(), &target)?;
            if let Ok(modified) = meta.modified() {
                // Timestamp fidelity is desirable, but failure to set metadata
                // must not prevent a successful, byte-preserving recovery.
                let _ = set_restore_mtime(&target, modified);
            }
        } else {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "unsupported restore file type"));
        }
    }
    Ok(())
}

pub(crate) fn stage_restore(saves_dir: &Path) -> Result<crate::util::TempPathGuard, String> {
    let parent = saves_dir.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent).map_err(|e| format!("准备存档目录失败: {e}"))?;
    let staged = parent.join(format!(
        ".junimobox-restore-{}-{}", std::process::id(), crate::util::next_unique_seq()
    ));
    fs::create_dir(&staged).map_err(|e| format!("创建临时恢复目录失败: {e}"))?;
    let guard = crate::util::TempPathGuard::new(staged);
    match fs::symlink_metadata(saves_dir) {
        Ok(meta) if meta.is_dir() && !crate::util::is_symlink_or_reparse_point(&meta) => {
            clone_restore_tree(saves_dir, guard.path(), 0).map_err(|e| format!("复制现有存档失败: {e}"))?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Ok(_) => return Err("Refusing to restore into a link or non-directory.".into()),
        Err(e) => return Err(format!("读取存档目录失败: {e}")),
    }
    Ok(guard)
}

pub(crate) fn commit_restore(staged: &Path, saves_dir: &Path) -> Result<(), String> {
    if !saves_dir.exists() {
        return fs::rename(staged, saves_dir).map_err(|e| format!("提交存档恢复失败: {e}"));
    }
    let previous = staged.with_extension("previous");
    if fs::symlink_metadata(&previous).is_ok() {
        return Err("Restore recovery directory already exists.".into());
    }
    fs::rename(saves_dir, &previous).map_err(|e| format!("保留原存档失败: {e}"))?;
    if let Err(err) = fs::rename(staged, saves_dir) {
        if let Err(rollback_err) = fs::rename(&previous, saves_dir) {
            return Err(format!("提交恢复失败: {err}; 原存档保留在 {}: {rollback_err}", previous.display()));
        }
        return Err(format!("提交存档恢复失败，已还原原存档: {err}"));
    }
    // A durable protection snapshot was written before the commit. If cleanup
    // fails, retaining the previous tree is safer than failing the restore.
    let _ = fs::remove_dir_all(previous);
    Ok(())
}

fn extract_restore(
    archive: &mut ZipArchive<File>,
    staged: &Path,
) -> Result<usize, String> {
    let mut seen = std::collections::HashSet::new();
    let mut files = 0;
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(|e| format!("读取备份条目失败: {e}"))?;
        let rel = f.enclosed_name().ok_or("Invalid backup entry path.")?;
        if rel.as_os_str().is_empty() || !rel.components().all(|c| matches!(c, std::path::Component::Normal(_)))
            || !seen.insert(rel.clone())
            || f.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            return Err("Unsafe or duplicate backup entry.".into());
        }
        let dst = staged.join(rel);
        if f.is_dir() {
            fs::create_dir_all(&dst).map_err(|e| format!("创建目录失败: {e}"))?;
        } else {
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("创建父目录失败: {e}"))?;
            }
            let mut out = File::create(&dst).map_err(|e| format!("恢复存档文件失败: {e}"))?;
            io::copy(&mut f, &mut out).map_err(|e| format!("写入存档失败: {e}"))?;
            out.sync_all().map_err(|e| format!("保存恢复数据失败: {e}"))?;
            files += 1;
        }
    }
    Ok(files)
}

pub fn restore_save_backup(
    snapshot_path: &Path,
    saves_dir: &Path,
    backup_root: &Path,
    settings: &BackupSettings,
) -> Result<(), String> {
    if !snapshot_path.file_name().and_then(|s| s.to_str())
        .is_some_and(|name| snapshot_reason(name, "Saves_").is_some())
    {
        return Err("Not a JunimoBOX save snapshot.".into());
    }
    let file = File::open(snapshot_path).map_err(|e| format!("打开备份包失败: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("备份包损坏: {e}"))?;
    if let Some(hash) = std::str::from_utf8(archive.comment()).ok()
        .and_then(|comment| comment.strip_prefix(SAVE_ARCHIVE_COMMENT))
    {
        if !save_root_fingerprint(saves_dir).is_ok_and(|expected| expected == hash) {
            return Err("The snapshot belongs to a different save root.".into());
        }
    }
    let staged = stage_restore(saves_dir)?;
    if extract_restore(&mut archive, staged.path())? == 0 {
        return Err("The snapshot contains no save files.".into());
    }
    drop(archive);
    let protection = if saves_dir.is_dir() {
        Some(write_save_backup(saves_dir, backup_root, "回滚前自动保护")
            .map_err(|e| format!("回滚前自动保护备份失败，已中止覆盖: {e}"))?)
    } else {
        None
    };
    commit_restore(staged.path(), saves_dir)?;
    let mut preserve = vec![snapshot_path];
    if let Some(ref p) = protection {
        preserve.push(p.path.as_path());
    }
    prune_old_backups(backup_root, settings.max_keep.max(1), &preserve);
    Ok(())
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}


/// Packs Mod-specific data & configs (config.json, data/*.json, etc.) that Steam Cloud does NOT back up.
pub fn create_mod_data_backup(
    library_dir: &Path,
    backup_root: &Path,
    full_mods: bool,
) -> Result<BackupSnapshot, String> {
    if !library_dir.is_dir() {
        return Err("当前 MOD 库目录不存在".into());
    }
    fs::create_dir_all(backup_root).map_err(|e| format!("创建备份目录失败: {e}"))?;
    let library = library_dir.canonicalize().map_err(|e| format!("读取目标目录失败 {}: {e}", library_dir.display()))?;
    let destination = backup_root.canonicalize().map_err(|e| format!("读取备份目录失败: {e}"))?;
    if destination.starts_with(library) {
        return Err("Backup directory must be outside the Mod library.".into());
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let label = if full_mods { "Mod全量打包" } else { "Mod数据与配置" };
    let file_name = format!(
        "ModData_{}-{:09}-{}-{:020}__{label}.zip",
        now.as_secs(), now.subsec_nanos(), std::process::id(), crate::util::next_unique_seq()
    );
    let out_path = backup_root.join(&file_name);
    let temp = backup_root.join(format!(".{file_name}.tmp"));
    let file = fs::OpenOptions::new().write(true).create_new(true).open(&temp)
        .map_err(|e| format!("创建 Mod 数据备份失败: {e}"))?;
    let mut guard = crate::util::TempPathGuard::new(temp.clone());
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    add_mod_data_to_zip(&mut zip, library_dir, library_dir, full_mods, opts)
        .map_err(|e| format!("打包 Mod 数据失败: {e}"))?;
    zip.finish().and_then(|file| Ok(file.sync_all()?)).map_err(|e| format!("完成压缩失败: {e}"))?;
    fs::rename(temp, &out_path).map_err(|e| format!("提交备份文件失败: {e}"))?;
    guard.disarm();

    let size_bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    Ok(BackupSnapshot {
        file_name,
        path: out_path,
        reason: label.to_string(),
        size_bytes,
        created_unix: now.as_secs(),
    })
}

pub(crate) fn is_mod_data_file(path: &Path) -> bool {
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if fname == "config.json" || fname == "config.user.json" || fname.ends_with(".cfg") || fname.ends_with(".ini") {
        return true;
    }
    let full = path.to_string_lossy().replace('\\', "/").to_lowercase();
    (full.starts_with("data/") || full.starts_with("savedata/") || full.starts_with("saves/")
        || full.contains("/data/") || full.contains("/savedata/") || full.contains("/saves/"))
        && (fname.ends_with(".json") || fname.ends_with(".xml") || fname.ends_with(".txt"))
}

fn add_mod_data_to_zip(
    zip: &mut ZipWriter<File>,
    root: &Path,
    current: &Path,
    full_mods: bool,
    opts: SimpleFileOptions,
) -> io::Result<()> {
    fn walk(
        zip: &mut ZipWriter<File>,
        root: &Path,
        current: &Path,
        full_mods: bool,
        opts: SimpleFileOptions,
        depth: usize,
    ) -> io::Result<()> {
        if depth > 64 {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "Mod backup tree is too deep"));
        }
        for entry in fs::read_dir(current)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name();
            if name.to_string_lossy() == ".DS_Store" {
                continue;
            }
            let meta = fs::symlink_metadata(&path)?;
            if crate::util::is_symlink_or_reparse_point(&meta) {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if meta.is_dir() {
                walk(zip, root, &path, full_mods, opts, depth + 1)?;
            } else if meta.is_file() && (full_mods || is_mod_data_file(&path)) {
                zip.start_file(rel, opts)?;
                let mut f = File::open(&path)?;
                io::copy(&mut f, zip)?;
            }
        }
        Ok(())
    }
    walk(zip, root, current, full_mods, opts, 0)
}

pub fn restore_mod_data_backup(snapshot_path: &Path, library_dir: &Path) -> Result<usize, String> {
    if !snapshot_path.file_name().and_then(|s| s.to_str())
        .is_some_and(|name| snapshot_reason(name, "ModData_").is_some())
    {
        return Err("Not a JunimoBOX mod data snapshot.".into());
    }
    let file = File::open(snapshot_path).map_err(|e| format!("打开 Mod 备份包失败: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Mod 备份包损坏: {e}"))?;
    let staged = stage_restore(library_dir)?;
    let count = extract_restore(&mut archive, staged.path())?;
    drop(archive);
    commit_restore(staged.path(), library_dir)?;
    Ok(count)
}


#[derive(Debug, Clone)]
pub struct YesterdaySaveInfo {
    pub saves_root: PathBuf,
    pub save_folder: String,
    pub farm_name: String,
    pub current_date_label: String,
    pub yesterday_date_label: String,
}

fn quick_xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let a = xml.find(&open)? + open.len();
    let b = xml[a..].find(&close)? + a;
    Some(xml[a..b].trim())
}

fn format_xml_date(xml: &str) -> String {
    let y = quick_xml_tag(xml, "yearForSaveGame")
        .or_else(|| quick_xml_tag(xml, "year"))
        .unwrap_or("1");
    let d = quick_xml_tag(xml, "dayOfMonthForSaveGame")
        .or_else(|| quick_xml_tag(xml, "dayOfMonth"))
        .unwrap_or("1");
    let s = match quick_xml_tag(xml, "seasonForSaveGame")
        .or_else(|| quick_xml_tag(xml, "currentSeason"))
        .unwrap_or("0")
    {
        "1" | "summer" => "夏",
        "2" | "fall" => "秋",
        "3" | "winter" => "冬",
        _ => "春",
    };
    format!("第{y}年 {s}季第{d}日")
}

/// Scans all save roots for Stardew Valley saves that have a native `_old` yesterday backup.
pub fn list_yesterday_rollbacks(save_roots: &[PathBuf]) -> Vec<YesterdaySaveInfo> {
    let mut out = Vec::new();
    for root in save_roots {
        let Ok(entries) = fs::read_dir(root) else { continue };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() { continue; }
            let folder = entry.file_name().to_string_lossy().into_owned();
            if folder.starts_with('.') { continue; }
            let old_main = dir.join(format!("{folder}_old"));
            if !old_main.is_file() { continue; }

            let cur_xml = fs::read_to_string(dir.join("SaveGameInfo"))
                .or_else(|_| fs::read_to_string(dir.join(&folder)))
                .unwrap_or_default();
            let old_xml = fs::read_to_string(dir.join("SaveGameInfo_old"))
                .or_else(|_| fs::read_to_string(&old_main))
                .unwrap_or_default();
            let farm_name = quick_xml_tag(&cur_xml, "farmName")
                .or_else(|| quick_xml_tag(&old_xml, "farmName"))
                .unwrap_or(&folder)
                .to_string();

            out.push(YesterdaySaveInfo {
                saves_root: root.clone(),
                save_folder: folder,
                farm_name,
                current_date_label: format_xml_date(&cur_xml),
                yesterday_date_label: format_xml_date(&old_xml),
            });
        }
    }
    out.sort_by(|a, b| a.farm_name.cmp(&b.farm_name));
    out
}

/// Safely rolls back a Stardew Valley save to its native `_old` yesterday snapshot.
/// Automatically creates a full safety backup snapshot first before overwriting today's save!
pub fn rollback_save_to_yesterday(
    saves_root: &Path,
    save_folder: &str,
    backup_root: &Path,
    settings: &BackupSettings,
) -> Result<String, String> {
    let mut parts = Path::new(save_folder).components();
    if !matches!(parts.next(), Some(std::path::Component::Normal(_))) || parts.next().is_some() {
        return Err("Invalid farm directory name.".into());
    }
    let save_dir = saves_root.join(save_folder);
    let old_file = save_dir.join(format!("{save_folder}_old"));
    if !old_file.is_file() {
        return Err(format!("存档「{save_folder}」未找到昨天的 _old 备份文件"));
    }

    // Stage both files before changing the live tree (including its other farms).
    let staged = stage_restore(saves_root)?;
    let staged_save = staged.path().join(save_folder);
    fs::copy(&old_file, staged_save.join(save_folder))
        .map_err(|e| format!("回档主存档文件失败: {e}"))?;
    let old_info = save_dir.join("SaveGameInfo_old");
    if old_info.is_file() {
        fs::copy(&old_info, staged_save.join("SaveGameInfo"))
            .map_err(|e| format!("回档存档信息失败: {e}"))?;
    }
    let protection = write_save_backup(saves_root, backup_root, "返回昨天前自动保护")
        .map_err(|e| format!("返回昨天前自动保护备份失败，已中止覆盖: {e}"))?;
    commit_restore(staged.path(), saves_root)?;
    prune_old_backups(backup_root, settings.max_keep.max(1), &[&protection.path]);

    Ok(format!("已将「{save_folder}」一键回档至昨天的存档（已自动保护今日存档）"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backup_fixture() -> (crate::util::TempPathGuard, PathBuf, PathBuf) {
        let dir = crate::util::unique_temp_path("junimobox-backup", "");
        let guard = crate::util::TempPathGuard::new(dir.clone());
        let saves = dir.join("Saves");
        let backups = dir.join("Backups");
        fs::create_dir_all(saves.join("Farm_1")).unwrap();
        fs::create_dir_all(&backups).unwrap();
        (guard, saves, backups)
    }

    #[test]
    fn rotation_leaves_unrelated_legacy_and_mod_archives_alone() {
        let (_guard, saves, backups) = backup_fixture();
        fs::write(saves.join("Farm_1/Farm_1"), "sample").unwrap();
        for name in ["photos.zip", "ModData_17__config.zip", "Saves_17__legacy.zip"] {
            fs::write(backups.join(name), b"untouched").unwrap();
        }
        let settings = BackupSettings { max_keep: 1, ..Default::default() };
        let old = create_save_backup(&saves, &backups, "same", &settings).unwrap();
        let new = create_save_backup(&saves, &backups, "same", &settings).unwrap();
        assert_ne!(old.path, new.path);
        assert!(!old.path.exists());
        assert!(new.path.is_file());
        for name in ["photos.zip", "ModData_17__config.zip", "Saves_17__legacy.zip"] {
            assert_eq!(fs::read(backups.join(name)).unwrap(), b"untouched");
        }
    }

    #[test]
    fn restores_oldest_at_capacity_and_keeps_input_and_protection() {
        let (_guard, saves, backups) = backup_fixture();
        let farm = saves.join("Farm_1/Farm_1");
        let settings = BackupSettings { max_keep: 2, ..Default::default() };
        fs::write(&farm, "oldest").unwrap();
        let oldest = create_save_backup(&saves, &backups, "oldest", &settings).unwrap();
        fs::write(&farm, "later").unwrap();
        create_save_backup(&saves, &backups, "later", &settings).unwrap();
        fs::write(&farm, "current").unwrap();
        let other = saves.join("Other.txt");
        fs::write(&other, b"not part of the archived save").unwrap();
        set_restore_mtime(
            &other,
            std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000),
        ).unwrap();
        let other_mtime = fs::metadata(&other).unwrap().modified().unwrap();
        restore_save_backup(&oldest.path, &saves, &backups, &settings).unwrap();
        assert_eq!(fs::read_to_string(&farm).unwrap(), "oldest");
        assert_eq!(fs::read(&other).unwrap(), b"not part of the archived save");
        assert_eq!(fs::metadata(&other).unwrap().modified().unwrap(), other_mtime);
        assert!(oldest.path.is_file());
        let entries = list_backups(&backups);
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().any(|b| b.reason == "回滚前自动保护"));
        let different = backups.join("OtherSaves");
        fs::create_dir_all(&different).unwrap();
        assert_eq!(locate_snapshot_root(&oldest.path, &[different.clone(), saves.clone()]), Some(saves.clone()));
        assert!(restore_save_backup(&oldest.path, &different, &backups, &settings).is_err());
    }

    #[test]
    fn restore_staging_failure_does_not_change_any_live_save() {
        use std::io::Write;
        let (_guard, saves, backups) = backup_fixture();
        let farm = saves.join("Farm_1");
        fs::write(farm.join("Farm_1"), "current").unwrap();
        // An ordinary file colliding with a directory in a historical snapshot.
        fs::write(farm.join("Notes"), "keep").unwrap();
        let input = backups.join("Saves_17__legacy.zip");
        let mut archive = ZipWriter::new(File::create(&input).unwrap());
        archive.start_file("Farm_1/Farm_1", SimpleFileOptions::default()).unwrap();
        archive.write_all(b"old").unwrap();
        archive.start_file("Farm_1/Notes/note.txt", SimpleFileOptions::default()).unwrap();
        archive.write_all(b"historic").unwrap();
        archive.finish().unwrap();
        assert!(restore_save_backup(&input, &saves, &backups, &BackupSettings::default()).is_err());
        assert_eq!(fs::read_to_string(farm.join("Farm_1")).unwrap(), "current");
        assert_eq!(fs::read_to_string(farm.join("Notes")).unwrap(), "keep");
        assert!(input.is_file());
    }

    #[test]
    fn restores_owned_snapshot_after_save_root_is_deleted() {
        let (_guard, saves, backups) = backup_fixture();
        let farm = saves.join("Farm_1/Farm_1");
        fs::write(&farm, b"before deletion").unwrap();
        let settings = BackupSettings::default();
        let snapshot = create_save_backup(&saves, &backups, "fixture", &settings).unwrap();
        fs::remove_dir_all(&saves).unwrap();
        assert_eq!(locate_snapshot_root(&snapshot.path, &[saves.clone()]), Some(saves.clone()));
        restore_save_backup(&snapshot.path, &saves, &backups, &settings).unwrap();
        assert_eq!(fs::read(&farm).unwrap(), b"before deletion");
        assert!(snapshot.path.is_file());
    }

    #[test]
    fn backs_up_prunes_and_restores_saves() {
        let base = std::env::temp_dir().join(format!("junimobox_bkp_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let saves = base.join("Saves");
        let backups = base.join("Backups");
        fs::create_dir_all(saves.join("Farm_1")).unwrap();
        fs::write(saves.join("Farm_1/Farm_1"), "<SaveGame><money>500</money></SaveGame>").unwrap();

        let settings = BackupSettings {
            max_keep: 2,
            ..Default::default()
        };
        let snap = create_save_backup(&saves, &backups, "启动前", &settings).unwrap();
        assert!(snap.path.is_file());

        // Corrupt save then roll back
        fs::write(saves.join("Farm_1/Farm_1"), "CORRUPTED").unwrap();
        restore_save_backup(&snap.path, &saves, &backups, &settings).unwrap();
        let restored = fs::read_to_string(saves.join("Farm_1/Farm_1")).unwrap();
        assert!(restored.contains("<money>500</money>"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn backs_up_and_restores_mod_data_configs_without_assets() {
        let base = std::env::temp_dir().join(format!("junimobox_moddata_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let lib = base.join("library");
        let bkp = base.join("backups");
        fs::create_dir_all(lib.join("TestMod/assets")).unwrap();
        fs::write(lib.join("TestMod/config.json"), r#"{"Speed": 2}"#).unwrap();
        fs::write(lib.join("TestMod/assets/big.png"), vec![0u8; 1024]).unwrap();

        let snap = create_mod_data_backup(&lib, &bkp, false).unwrap();
        fs::write(lib.join("TestMod/config.json"), r#"{"Speed": 1}"#).unwrap();
        let restored = restore_mod_data_backup(&snap.path, &lib).unwrap();
        assert_eq!(restored, 1);
        assert!(fs::read_to_string(lib.join("TestMod/config.json")).unwrap().contains("2"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn rolls_back_stardew_save_to_yesterday_old_snapshot() {
        let base = std::env::temp_dir().join(format!("junimobox_yday_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let saves_root = base.join("Saves");
        let save_dir = saves_root.join("Pelican_7");
        let backup_root = base.join("Backups");
        fs::create_dir_all(&save_dir).unwrap();
        fs::write(save_dir.join("Pelican_7"), "<SaveGame><farmName>Pelican</farmName><year>2</year><currentSeason>spring</currentSeason><dayOfMonth>15</dayOfMonth></SaveGame>").unwrap();
        fs::write(save_dir.join("Pelican_7_old"), "<SaveGame><farmName>Pelican</farmName><year>2</year><currentSeason>spring</currentSeason><dayOfMonth>14</dayOfMonth></SaveGame>").unwrap();

        let list = list_yesterday_rollbacks(std::slice::from_ref(&saves_root));
        assert_eq!(list.len(), 1);
        assert!(list[0].current_date_label.contains("15"));
        assert!(list[0].yesterday_date_label.contains("14"));

        let settings = BackupSettings::default();
        rollback_save_to_yesterday(&saves_root, "Pelican_7", &backup_root, &settings).unwrap();
        let after = fs::read_to_string(save_dir.join("Pelican_7")).unwrap();
        assert!(after.contains("<dayOfMonth>14</dayOfMonth>"));

        let _ = fs::remove_dir_all(&base);
    }
}
