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

fn replace_directory(staged: &Path, previous: &Path, destination: &Path) -> Result<(), String> {
    let hold = staged.with_extension("previous");
    let has_previous = fs::symlink_metadata(previous).is_ok();
    if has_previous {
        fs::rename(previous, &hold).map_err(|e| format!("保留原目录失败: {e}"))?;
    }
    if let Err(e) = fs::rename(staged, destination) {
        if has_previous {
            fs::rename(&hold, previous)
                .map_err(|restore| format!("替换失败: {e}; 原目录保留在 {}: {restore}", hold.display()))?;
        }
        return Err(format!("提交版本目录失败: {e}"));
    }
    if has_previous {
        let _ = fs::remove_dir_all(hold);
    }
    Ok(())
}

/// Archives an installed Mod folder into the local version vault without deleting the active copy.
pub fn archive_mod_version(
    mod_key: &str,
    version: &str,
    active_mod_dir: &Path,
) -> Result<StoredModVersion, String> {
    archive_at(&mod_vault_root(mod_key), mod_key, version, active_mod_dir)
}

fn archive_at(
    root: &Path,
    mod_key: &str,
    version: &str,
    active_mod_dir: &Path,
) -> Result<StoredModVersion, String> {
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
    replace_directory(stage.path(), &slot, &slot)?;
    Ok(meta)
}

pub fn list_stored_versions(mod_key: &str) -> Vec<StoredModVersion> {
    let root = mod_vault_root(mod_key);
    let Ok(rd) = fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for entry in rd.flatten() {
        let slot = entry.path();
        if !slot.is_dir() || !slot.join("payload").is_dir() {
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
    // Copy the selected payload before archiving the current version: when
    // their version labels match, the archive is the very same vault slot.
    let stage = create_stage(library_dir)?;
    copy_dir_recursive(&payload, stage.path())?;
    if current_active_dir.is_dir() {
        archive_at(root, mod_key, current_version, current_active_dir)
            .map_err(|e| format!("归档当前版本失败，已中止切换以防丢失: {e}"))?;
    }
    replace_directory(stage.path(), current_active_dir, &dst_dir)?;
    Ok(dst_name)
}

pub fn delete_stored_version(target: &StoredModVersion) -> Result<(), String> {
    if target.vault_dir.is_dir() {
        fs::remove_dir_all(&target.vault_dir).map_err(|e| format!("删除存档版本失败: {e}"))?;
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
}
