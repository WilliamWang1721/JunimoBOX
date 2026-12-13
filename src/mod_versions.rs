//! Local multi-version Mod vault:
//! - Preserves existing Mod versions before installing a newer version (coexistence).
//! - Lets users inspect and switch between any locally stored versions of a Mod on demand.

use crate::config::AppConfig;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredModVersion {
    pub version: String,
    pub dir_name: String,
    pub archived_at: String,
    pub size_bytes: u64,
    #[serde(skip)]
    pub vault_dir: PathBuf,
}

fn sanitize_segment(raw: &str) -> String {
    let mut out: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if out.is_empty() || out == "." || out == ".." {
        out = "unknown".into();
    }
    out
}

pub fn mod_vault_root(mod_key: &str) -> PathBuf {
    AppConfig::data_root_dir()
        .join("mod_versions")
        .join(sanitize_segment(&mod_key.to_lowercase()))
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<u64, String> {
    copy_dir_recursive_depth(src, dst, 0)
}

fn copy_dir_recursive_depth(src: &Path, dst: &Path, depth: usize) -> Result<u64, String> {
    if depth > 64 {
        return Err("Mod archive is too deeply nested.".into());
    }
    fs::create_dir_all(dst).map_err(|e| format!("创建目录失败: {e}"))?;
    let mut total = 0u64;
    for entry in fs::read_dir(src).map_err(|e| format!("读取目录失败: {e}"))? {
        let entry = entry.map_err(|e| format!("读取目录条目失败: {e}"))?;
        let ft = fs::symlink_metadata(entry.path()).map_err(|e| format!("读取文件类型失败: {e}"))?;
        if crate::util::is_symlink_or_reparse_point(&ft) {
            return Err("A Mod directory contains a link; it was left unchanged.".into());
        }
        let name = entry.file_name();
        if name == ".DS_Store" || name == "__MACOSX" {
            continue;
        }
        let sp = entry.path();
        let dp = dst.join(name);
        if ft.is_dir() {
            total += copy_dir_recursive_depth(&sp, &dp, depth + 1)?;
        } else if ft.is_file() {
            total += fs::copy(&sp, &dp).map_err(|e| format!("复制文件失败: {e}"))?;
        } else {
            return Err(format!("Unsupported file in the Mod recovery snapshot: {}", sp.display()));
        }
    }
    Ok(total)
}

fn current_timestamp_label() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("ts-{secs}")
}

fn create_stage(parent: &Path) -> Result<crate::util::TempPathGuard, String> {
    fs::create_dir_all(parent).map_err(|e| format!("准备版本目录失败: {e}"))?;
    let path = parent.join(format!(
        ".junimobox-version-stage-{}-{}", std::process::id(), crate::util::next_unique_seq()
    ));
    fs::create_dir(&path).map_err(|e| format!("创建版本暂存目录失败: {e}"))?;
    Ok(crate::util::TempPathGuard::new(path))
}

/// A published directory whose previous contents are still available.
struct DirectorySwap {
    destination: PathBuf,
    staged: PathBuf,
    previous: PathBuf,
    hold: Option<PathBuf>,
}

impl DirectorySwap {
    fn commit(self) {
        if let Some(hold) = self.hold {
            let _ = fs::remove_dir_all(hold);
        }
    }

    fn rollback(self) -> Result<(), String> {
        fs::rename(&self.destination, &self.staged).map_err(|e| {
            let original = self.hold.as_deref().unwrap_or(&self.previous);
            format!("无法回退新目录 {}；原目录保留在 {}: {e}", self.destination.display(), original.display())
        })?;
        if let Some(hold) = self.hold {
            fs::rename(&hold, &self.previous).map_err(|e| {
                format!("无法恢复原目录，数据保留在 {}: {e}", hold.display())
            })?;
        }
        Ok(())
    }
}

fn begin_replace(
    staged: &Path,
    previous: &Path,
    destination: &Path,
    rename: &mut impl FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<DirectorySwap, String> {
    let hold = match fs::symlink_metadata(previous) {
        Ok(_) => {
            let hold = staged.with_extension("previous");
            rename(previous, &hold).map_err(|e| format!("保留原目录失败: {e}"))?;
            Some(hold)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("读取原目录失败: {e}")),
    };
    if let Err(e) = rename(staged, destination) {
        if let Some(hold) = &hold {
            // A rollback can fail independently (e.g. a locked directory on Windows).
            // A plain PathBuf, not a TempPathGuard, must own this recovery location.
            fs::rename(hold, previous)
                .map_err(|restore| format!("替换失败: {e}; 原目录保留在 {}: {restore}", hold.display()))?;
        }
        return Err(format!("提交版本目录失败: {e}"));
    }
    Ok(DirectorySwap {
        destination: destination.to_path_buf(),
        staged: staged.to_path_buf(),
        previous: previous.to_path_buf(),
        hold,
    })
}

/// Archives an installed Mod folder into the local version vault without deleting the active copy.
pub fn archive_mod_version(
    mod_key: &str,
    version: &str,
    active_mod_dir: &Path,
) -> Result<StoredModVersion, String> {
    archive_at(&mod_vault_root(mod_key), mod_key, version, active_mod_dir)
}

/// Co-op alignment can replace different payloads bearing the same version
/// label. Its recovery snapshots never reuse the ordinary per-version slot.
pub(crate) fn archive_mod_version_unique(
    mod_key: &str,
    version: &str,
    active_mod_dir: &Path,
) -> Result<StoredModVersion, String> {
    archive_unique_at(&mod_vault_root(mod_key), mod_key, version, active_mod_dir)
}

fn archive_unique_at(
    root: &Path,
    mod_key: &str,
    version: &str,
    active_mod_dir: &Path,
) -> Result<StoredModVersion, String> {
    let (stage, mut meta) = stage_archive(root, mod_key, version, active_mod_dir)?;
    let mut slot = reserve_coop_snapshot(root)?;
    meta.vault_dir = slot.path().join("snapshot");
    fs::rename(stage.path(), &meta.vault_dir)
        .map_err(|err| format!("Could not publish the Mod recovery snapshot: {err}"))?;
    slot.disarm();
    Ok(meta)
}

fn reserve_coop_snapshot(root: &Path) -> Result<crate::util::TempPathGuard, String> {
    // Reserve the snapshot directory exclusively rather than perform a
    // check-then-replace. Keep incomplete snapshots out of the version list:
    // it only sees a slot after the staged payload and metadata move in.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos();
    loop {
        let candidate = root.join(format!(
            "coop-{secs}-{}-{}", std::process::id(), crate::util::next_unique_seq()
        ));
        match fs::create_dir(&candidate) {
            Ok(()) => return Ok(crate::util::TempPathGuard::new(candidate)),
            Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(format!("Could not reserve a Mod recovery snapshot: {err}")),
        }
    }
}

fn coop_snapshot_parent(snapshot: &Path) -> Option<&Path> {
    let parent = snapshot.parent()?;
    (snapshot.file_name()? == "snapshot"
        && parent.file_name()?.to_string_lossy().starts_with("coop-"))
        .then_some(parent)
}

fn archive_at(
    root: &Path,
    mod_key: &str,
    version: &str,
    active_mod_dir: &Path,
) -> Result<StoredModVersion, String> {
    let (stage, meta) = stage_archive(root, mod_key, version, active_mod_dir)?;
    begin_replace(stage.path(), &meta.vault_dir, &meta.vault_dir, &mut |from, to| fs::rename(from, to))?
        .commit();
    Ok(meta)
}

fn stage_archive(
    root: &Path,
    mod_key: &str,
    version: &str,
    active_mod_dir: &Path,
) -> Result<(crate::util::TempPathGuard, StoredModVersion), String> {
    if !active_mod_dir.is_dir() {
        return Err("当前 Mod 目录不存在".into());
    }
    let dir_name = active_mod_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| sanitize_segment(mod_key));
    let ver_label = if version.trim().is_empty() { "unknown" } else { version.trim() };
    let slot = root.join(sanitize_segment(ver_label));
    let stage = create_stage(root)?;
    let size_bytes = copy_dir_recursive(active_mod_dir, &stage.path().join("payload"))?;

    let meta = StoredModVersion {
        version: ver_label.to_string(),
        dir_name,
        archived_at: current_timestamp_label(),
        size_bytes,
        vault_dir: slot.clone(),
    };
    let json = serde_json::to_vec_pretty(&meta).map_err(|e| format!("序列化版本信息失败: {e}"))?;
    crate::config::atomic_write(&stage.path().join("version_meta.json"), json)
        .map_err(|e| format!("写入版本信息失败: {e}"))?;
    Ok((stage, meta))
}

pub fn list_stored_versions(mod_key: &str) -> Vec<StoredModVersion> {
    list_stored_at(&mod_vault_root(mod_key), mod_key)
}

fn list_stored_at(root: &Path, mod_key: &str) -> Vec<StoredModVersion> {
    let Ok(rd) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for entry in rd.flatten() {
        let mut slot = entry.path();
        if entry.file_name().to_string_lossy().starts_with("coop-") && slot.join("snapshot").is_dir() {
            slot = slot.join("snapshot");
        }
        // The vault must not offer unpublished snapshots or crash-recovery directories.
        if entry.file_name().to_string_lossy().starts_with(".junimobox-version-stage-")
            || !slot.is_dir() || !slot.join("payload").is_dir() {
            continue;
        }
        let meta_path = slot.join("version_meta.json");
        let mut item = fs::read_to_string(&meta_path)
            .ok()
            .and_then(|s| serde_json::from_str::<StoredModVersion>(&s).ok())
            .unwrap_or_else(|| StoredModVersion {
                version: entry.file_name().to_string_lossy().into_owned(),
                dir_name: sanitize_segment(mod_key),
                archived_at: String::new(),
                size_bytes: 0,
                vault_dir: slot.clone(),
            });
        item.vault_dir = slot;
        list.push(item);
    }
    list.sort_by(|a, b| {
        if crate::smapi::is_newer_version(&b.version, &a.version) {
            std::cmp::Ordering::Greater
        } else if crate::smapi::is_newer_version(&a.version, &b.version) {
            std::cmp::Ordering::Less
        } else {
            b.version.cmp(&a.version)
                .then_with(|| b.archived_at.cmp(&a.archived_at))
                .then_with(|| b.vault_dir.cmp(&a.vault_dir))
        }
    });
    list
}

/// Switches the active Mod in `library_dir` to a stored version while preserving the previously active version in the vault.
pub fn switch_to_stored_version(
    mod_key: &str,
    current_version: &str,
    current_active_dir: &Path,
    target: &StoredModVersion,
    library_dir: &Path,
) -> Result<String, String> {
    switch_at(
        &mod_vault_root(mod_key), mod_key, current_version, current_active_dir, target, library_dir,
    )
}

fn switch_at(
    root: &Path,
    mod_key: &str,
    current_version: &str,
    current_active_dir: &Path,
    target: &StoredModVersion,
    library_dir: &Path,
) -> Result<String, String> {
    switch_at_with(
        root, mod_key, current_version, current_active_dir, target, library_dir,
        &mut |from, to| fs::rename(from, to),
    )
}

fn switch_at_with(
    root: &Path,
    mod_key: &str,
    current_version: &str,
    current_active_dir: &Path,
    target: &StoredModVersion,
    library_dir: &Path,
    rename: &mut impl FnMut(&Path, &Path) -> std::io::Result<()>,
) -> Result<String, String> {
    let payload = target.vault_dir.join("payload");
    if !payload.is_dir() {
        return Err("目标版本快照文件缺失".into());
    }
    let dst_name = if !target.dir_name.is_empty() {
        target.dir_name.clone()
    } else {
        current_active_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| sanitize_segment(mod_key))
    };
    let mut components = Path::new(&dst_name).components();
    if !matches!(components.next(), Some(std::path::Component::Normal(_))) || components.next().is_some() {
        return Err("Invalid stored Mod directory name.".into());
    }
    let dst_dir = library_dir.join(&dst_name);
    if dst_dir != current_active_dir && fs::symlink_metadata(&dst_dir).is_ok() {
        return Err("Target Mod directory already exists and was left unchanged.".into());
    }
    // Stage both copies before touching either namespace. In particular, a
    // same-label (or sanitized-alias) slot can be the selected snapshot itself.
    let stage = create_stage(library_dir)?;
    copy_dir_recursive(&payload, stage.path())?;
    let archive = if current_active_dir.is_dir() {
        Some(stage_archive(root, mod_key, current_version, current_active_dir)
            .map_err(|e| format!("归档当前版本失败，已中止切换以防丢失: {e}"))?)
    } else {
        None
    };

    // Restoring a snapshot from a room must not overwrite a normal or other
    // room restore point when archiving the currently active (same-label) Mod.
    let mut unique_slot = if archive.is_some() && coop_snapshot_parent(&target.vault_dir).is_some() {
        Some(reserve_coop_snapshot(root)?)
    } else {
        None
    };
    // Do not publish a vault copy until activation has succeeded. Keep the
    // exact original active directory until the vault commit also succeeds.
    let activation = begin_replace(stage.path(), current_active_dir, &dst_dir, rename)?;
    if let Some((archive_stage, meta)) = archive {
        let slot = unique_slot.as_ref().map(|guard| guard.path().join("snapshot")).unwrap_or(meta.vault_dir);
        match begin_replace(archive_stage.path(), &slot, &slot, rename) {
            Ok(snapshot) => {
                snapshot.commit();
                if let Some(slot) = &mut unique_slot { slot.disarm(); }
            }
            Err(e) => {
                activation.rollback().map_err(|r| format!("归档当前版本失败: {e}; {r}"))?;
                return Err(format!("归档当前版本失败，已恢复原目录: {e}"));
            }
        }
    }
    activation.commit();
    Ok(dst_name)
}

pub fn delete_stored_version(target: &StoredModVersion) -> Result<(), String> {
    if target.vault_dir.is_dir() {
        fs::remove_dir_all(&target.vault_dir).map_err(|e| format!("删除存档版本失败: {e}"))?;
        if let Some(parent) = coop_snapshot_parent(&target.vault_dir) {
            let _ = fs::remove_dir(parent);
        }
    }
    Ok(())
}


#[cfg(test)]
mod review_tests {
    use super::*;

    #[test]
    fn same_version_swap_preserves_selected_and_current_payloads() {
        let base = crate::util::unique_temp_path("junimobox-version-swap", "");
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let archive = base.join("archive");
        let lib = base.join("library");
        let active = lib.join("Example");
        fs::create_dir_all(&active).unwrap();
        fs::write(active.join("config.json"), "old config").unwrap();
        let stored = archive_at(&archive, "example", "1.0", &active).unwrap();
        fs::write(active.join("config.json"), "current config").unwrap();
        switch_at(&archive, "example", "1.0", &active, &stored, &lib).unwrap();
        assert_eq!(fs::read_to_string(active.join("config.json")).unwrap(), "old config");
        assert_eq!(fs::read_to_string(stored.vault_dir.join("payload/config.json")).unwrap(), "current config");
    }

    #[test]
    fn same_version_coop_snapshots_never_replace_an_older_restore_point() {
        let base = crate::util::unique_temp_path("junimobox-coop-vault", "");
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let vault = base.join("vault");
        let library = base.join("library");
        let active = library.join("Example");
        fs::create_dir_all(&active).unwrap();
        fs::write(active.join("content.json"), "original history").unwrap();
        let ordinary = archive_at(&vault, "example", "1.0", &active).unwrap();
        fs::write(active.join("content.json"), "first replaced copy").unwrap();
        let first = archive_unique_at(&vault, "example", "1.0", &active).unwrap();
        fs::write(active.join("content.json"), "second replaced copy").unwrap();
        let second = archive_unique_at(&vault, "example", "1.0", &active).unwrap();

        let stored = list_stored_at(&vault, "example");
        assert_eq!(stored.len(), 3);
        assert!(stored.iter().all(|entry| entry.version == "1.0" && entry.dir_name == "Example"));
        for (entry, payload) in [(&ordinary, "original history"), (&first, "first replaced copy"), (&second, "second replaced copy")] {
            assert_eq!(fs::read_to_string(entry.vault_dir.join("payload/content.json")).unwrap(), payload);
            assert!(stored.iter().any(|found| found.vault_dir == entry.vault_dir));
        }
        fs::write(active.join("content.json"), "new room copy").unwrap();
        switch_at(&vault, "example", "1.0", &active, &second, &library).unwrap();
        assert_eq!(fs::read_to_string(active.join("content.json")).unwrap(), "second replaced copy");
        assert_eq!(fs::read_to_string(ordinary.vault_dir.join("payload/content.json")).unwrap(), "original history");
        assert_eq!(fs::read_to_string(second.vault_dir.join("payload/content.json")).unwrap(), "second replaced copy");
        assert_eq!(list_stored_at(&vault, "example").len(), 4);
    }

    fn failed_swap(current_version: &str, archived_version: &str, fail_at_archive: bool) {
        let base = crate::util::unique_temp_path("junimobox-version-swap-failure", "");
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let archive = base.join("archive");
        let lib = base.join("library");
        let active = lib.join("Example");
        fs::create_dir_all(&active).unwrap();
        fs::write(active.join("config.json"), "selected payload").unwrap();
        let stored = archive_at(&archive, "example", archived_version, &active).unwrap();
        assert_eq!(sanitize_segment(current_version), sanitize_segment(archived_version));
        let original_metadata = fs::read(stored.vault_dir.join("version_meta.json")).unwrap();
        fs::write(active.join("config.json"), "current payload").unwrap();

        let fail_destination = if fail_at_archive { &stored.vault_dir } else { &active };
        let mut fault_observed = false;
        let mut rename = |source: &Path, destination: &Path| {
            if destination == fail_destination {
                // Let the transaction move the original aside first, then fail
                // the promotion. This is deterministic even as root on Linux.
                assert!(!destination.exists());
                fault_observed = true;
                return Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied));
            }
            fs::rename(source, destination)
        };
        let result = switch_at_with(
            &archive, "example", current_version, &active, &stored, &lib, &mut rename,
        );
        assert!(result.is_err());
        assert!(fault_observed);
        assert_eq!(fs::read_to_string(active.join("config.json")).unwrap(), "current payload");
        assert_eq!(
            fs::read_to_string(stored.vault_dir.join("payload/config.json")).unwrap(),
            "selected payload"
        );
        assert_eq!(fs::read(stored.vault_dir.join("version_meta.json")).unwrap(), original_metadata);
        assert_eq!(fs::read_dir(&lib).unwrap().count(), 1);
        assert_eq!(fs::read_dir(&archive).unwrap().count(), 1);
    }

    #[test]
    fn same_version_activation_failure_leaves_vault_and_active_unchanged() {
        failed_swap("1.0", "1.0", false);
    }

    #[test]
    fn sanitized_version_alias_failure_preserves_both_payloads() {
        failed_swap("1.0+two", "1.0_two", false);
    }

    #[test]
    fn alias_archive_promotion_failure_rolls_back_activation() {
        failed_swap("1.0+two", "1.0_two", true);
    }
}
