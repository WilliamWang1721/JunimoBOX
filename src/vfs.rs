use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

// Clean-Room Cross-Platform File-Level Virtual File Tree (VFS Beta).
// Inspired conceptually by Mod Organizer 2's priority-layered virtual tree & Overwrite folder,
// implemented 100% cleanly from scratch (ZERO GPL code, ZERO DLL injection) for macOS & Windows.

const VFS_MANIFEST_FILE: &str = ".junimobox_vfs_manifest.json";
const MAX_SCAN_DEPTH: usize = 24;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfsFileEntry {
    /// Relative path inside `Mods/` (using `/` separators).
    pub rel_path: String,
    /// Owning mod folder name in central library (winner in priority order).
    pub owner_mod: String,
    /// Absolute source path in central library.
    pub source_path: PathBuf,
    pub size_bytes: u64,
    pub mtime_secs: u64,
    /// Projection mode used: "hardlink" | "symlink" | "copy".
    pub link_mode: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VfsConflictRecord {
    pub rel_path: String,
    pub winner_mod: String,
    pub shadowed_mods: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct VfsSummary {
    pub total_mods: usize,
    pub total_files: usize,
    pub hardlinked_files: usize,
    pub symlinked_files: usize,
    pub copied_files: usize,
    pub conflicts: Vec<VfsConflictRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct VfsManifest {
    version: u32,
    entries: HashMap<String, VfsFileEntry>,
}

#[derive(Debug, Clone, Default)]
pub struct VfsSyncReport {
    pub written_back_configs: usize,
    pub captured_overwrite_files: usize,
}

/// Build the priority-ordered file-level Virtual File Tree in memory without touching disk.
/// `ordered_enabled_mods`: earlier items have lower priority; later items override earlier ones.
pub fn build_virtual_file_tree(
    library_dir: &Path,
    ordered_enabled_mods: &[String],
) -> (Vec<VfsFileEntry>, Vec<VfsConflictRecord>) {
    let mut winners: HashMap<String, VfsFileEntry> = HashMap::new();
    let mut shadowed_map: HashMap<String, Vec<String>> = HashMap::new();

    for mod_dir_name in ordered_enabled_mods {
        let mod_root = library_dir.join(mod_dir_name);
        if !mod_root.is_dir() {
            continue;
        }
        let mut stack: Vec<(PathBuf, String, usize)> = vec![(mod_root, mod_dir_name.clone(), 0)];
        while let Some((cur_dir, rel_prefix, depth)) = stack.pop() {
            if depth > MAX_SCAN_DEPTH {
                continue;
            }
            let Ok(rd) = fs::read_dir(&cur_dir) else {
                continue;
            };
            for entry in rd.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name == ".DS_Store" || name == "__MACOSX" || name == VFS_MANIFEST_FILE {
                    continue;
                }
                let path = entry.path();
                let Ok(meta) = fs::symlink_metadata(&path) else {
                    continue;
                };
                // Never follow symlinks during tree scan (prevents infinite cycles)
                if meta.file_type().is_symlink() {
                    continue;
                }
                let rel_path = format!("{rel_prefix}/{name}");
                if meta.is_dir() {
                    stack.push((path, rel_path, depth + 1));
                } else if meta.is_file() {
                    let key = rel_path.to_lowercase();
                    let mtime_secs = meta
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let new_entry = VfsFileEntry {
                        rel_path: rel_path.clone(),
                        owner_mod: mod_dir_name.clone(),
                        source_path: path,
                        size_bytes: meta.len(),
                        mtime_secs,
                        link_mode: String::new(),
                    };
                    if let Some(prev) = winners.insert(key.clone(), new_entry) {
                        if prev.owner_mod != *mod_dir_name {
                            shadowed_map.entry(key).or_default().push(prev.owner_mod);
                        }
                    }
                }
            }
        }
    }

    let mut conflicts: Vec<VfsConflictRecord> = shadowed_map
        .into_iter()
        .filter_map(|(k, shadowed)| {
            let winner = winners.get(&k)?;
            Some(VfsConflictRecord {
                rel_path: winner.rel_path.clone(),
                winner_mod: winner.owner_mod.clone(),
                shadowed_mods: shadowed,
            })
        })
        .collect();
    conflicts.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));

    let mut entries: Vec<VfsFileEntry> = winners.into_values().collect();
    entries.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    (entries, conflicts)
}

/// Materialize the file-level Virtual File Tree into `profile_mods_dir` using zero-copy hardlinks/symlinks.
pub fn materialize_vfs(
    library_dir: &Path,
    profile_mods_dir: &Path,
    ordered_enabled_mods: &[String],
) -> Result<VfsSummary, String> {
    fs::create_dir_all(profile_mods_dir).map_err(|e| format!("创建 VFS 隔离目录失败: {e}"))?;

    // Clean previous VFS projection safely (never traverses symlinks/junctions into central library)
    clean_dir_entries_safely(profile_mods_dir)?;

    let (mut entries, conflicts) = build_virtual_file_tree(library_dir, ordered_enabled_mods);
    let mut summary = VfsSummary {
        total_mods: ordered_enabled_mods.len(),
        total_files: entries.len(),
        hardlinked_files: 0,
        symlinked_files: 0,
        copied_files: 0,
        conflicts,
    };

    let mut manifest_map: HashMap<String, VfsFileEntry> = HashMap::with_capacity(entries.len());

    for entry in &mut entries {
        let dst = profile_mods_dir.join(&entry.rel_path);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建 VFS 子目录失败 ({}): {e}", parent.display()))?;
        }

        // Priority 1: Zero-copy hardlink (instant, native file semantics, works identically for SMAPI & C# APIs)
        // Note: For mutable `config.json`, prefer copy so edits don't mutate unexpected shared inodes silently before sync-back.
        let is_mutable_cfg = entry
            .rel_path
            .rsplit('/')
            .next()
            .map(|n| n.eq_ignore_ascii_case("config.json"))
            .unwrap_or(false);

        if is_mutable_cfg {
            fs::copy(&entry.source_path, &dst)
                .map_err(|e| format!("投影配置文件失败 ({}): {e}", entry.rel_path))?;
            if let Ok(dst_meta) = fs::metadata(&dst) {
                entry.mtime_secs = dst_meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_secs())
                    .unwrap_or(entry.mtime_secs);
                entry.size_bytes = dst_meta.len();
            }
            entry.link_mode = "copy".into();
            summary.copied_files += 1;
        } else if fs::hard_link(&entry.source_path, &dst).is_ok() {
            entry.link_mode = "hardlink".into();
            summary.hardlinked_files += 1;
        } else if create_file_symlink(&entry.source_path, &dst).is_ok() {
            entry.link_mode = "symlink".into();
            summary.symlinked_files += 1;
        } else {
            fs::copy(&entry.source_path, &dst)
                .map_err(|e| format!("跨卷投影文件失败 ({}): {e}", entry.rel_path))?;
            entry.link_mode = "copy".into();
            summary.copied_files += 1;
        }

        manifest_map.insert(entry.rel_path.to_lowercase(), entry.clone());
    }

    let manifest = VfsManifest {
        version: 1,
        entries: manifest_map,
    };
    let manifest_path = profile_mods_dir.join(VFS_MANIFEST_FILE);
    if let Ok(json) = serde_json::to_string(&manifest) {
        let _ = crate::config::atomic_write(&manifest_path, json);
    }

    Ok(summary)
}

/// Sync runtime-modified configs back to their owning mod and capture brand-new runtime files into `Overwrite/`.
pub fn sync_vfs_overwrite_on_exit(
    profile_mods_dir: &Path,
    overwrite_dir: &Path,
) -> Result<VfsSyncReport, String> {
    let manifest_path = profile_mods_dir.join(VFS_MANIFEST_FILE);
    if !manifest_path.is_file() {
        return Ok(VfsSyncReport::default());
    }
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("读取 VFS 清单失败: {e}"))?;
    let manifest: VfsManifest =
        serde_json::from_str(&raw).map_err(|e| format!("解析 VFS 清单失败: {e}"))?;

    let mut report = VfsSyncReport::default();
    let mut stack: Vec<(PathBuf, String, usize)> = vec![(profile_mods_dir.to_path_buf(), String::new(), 0)];

    while let Some((cur_dir, rel_prefix, depth)) = stack.pop() {
        if depth > MAX_SCAN_DEPTH {
            continue;
        }
        let Ok(rd) = fs::read_dir(&cur_dir) else {
            continue;
        };
        for entry in rd.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name == VFS_MANIFEST_FILE || name == ".DS_Store" {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if crate::util::is_symlink_or_reparse_point(&meta) {
                continue;
            }
            let rel_path = if rel_prefix.is_empty() {
                name
            } else {
                format!("{rel_prefix}/{name}")
            };
            if meta.is_dir() {
                stack.push((path, rel_path, depth + 1));
            } else if meta.is_file() {
                let key = rel_path.to_lowercase();
                if let Some(orig) = manifest.entries.get(&key) {
                    // Check if copied mutable config.json was modified during gameplay
                    if orig.link_mode == "copy" {
                        let cur_mtime = meta
                            .modified()
                            .ok()
                            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        if (cur_mtime > orig.mtime_secs || meta.len() != orig.size_bytes)
                            && orig.source_path.parent().map(|p| p.is_dir()).unwrap_or(false)
                                && fs::copy(&path, &orig.source_path).is_ok() {
                                    report.written_back_configs += 1;
                                }
                    }
                } else {
                    // Brand-new file generated at runtime -> collect into Overwrite/
                    let dst = overwrite_dir.join(&rel_path);
                    if let Some(parent) = dst.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    if fs::copy(&path, &dst).is_ok() {
                        report.captured_overwrite_files += 1;
                    }
                }
            }
        }
    }

    Ok(report)
}

/// Safely remove all entries inside a directory without ever following symlinks or Windows NTFS junctions.
pub fn clean_dir_entries_safely(dir: &Path) -> Result<(), String> {
    let Ok(rd) = fs::read_dir(dir) else {
        return Ok(());
    };
    for entry in rd.flatten() {
        let p = entry.path();
        let Ok(meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if crate::util::is_symlink_or_reparse_point(&meta) {
            #[cfg(target_os = "windows")]
            {
                let _ = fs::remove_dir(&p).or_else(|_| fs::remove_file(&p));
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = fs::remove_file(&p);
            }
        } else if meta.is_dir() {
            clean_dir_entries_safely(&p)?;
            let _ = fs::remove_dir(&p);
        } else {
            let _ = fs::remove_file(&p);
        }
    }
    Ok(())
}

fn create_file_symlink(src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(src, dst)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(src, dst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vfs_projects_files_and_syncs_overwrite_safely() {
        let base = std::env::temp_dir().join("junimobox_vfs_test_v34");
        let _ = fs::remove_dir_all(&base);
        let lib = base.join("library");
        let mods_out = base.join("profile/Mods");
        let overwrite = base.join("profile/Overwrite");

        fs::create_dir_all(lib.join("ModA/assets")).unwrap();
        fs::write(lib.join("ModA/manifest.json"), r#"{"Name":"ModA"}"#).unwrap();
        fs::write(lib.join("ModA/config.json"), r#"{"Speed":1}"#).unwrap();
        fs::write(lib.join("ModA/assets/tex.png"), b"pngA").unwrap();

        let summary = materialize_vfs(&lib, &mods_out, &["ModA".to_string()]).unwrap();
        assert_eq!(summary.total_files, 3);
        assert!(mods_out.join("ModA/assets/tex.png").is_file());

        // Simulate runtime config edit + new generated file
        fs::write(mods_out.join("ModA/config.json"), r#"{"Speed":99}"#).unwrap();
        fs::write(mods_out.join("ModA/runtime_cache.dat"), b"hello").unwrap();

        let sync = sync_vfs_overwrite_on_exit(&mods_out, &overwrite).unwrap();
        assert_eq!(sync.written_back_configs, 1);
        assert_eq!(sync.captured_overwrite_files, 1);
        assert_eq!(
            fs::read_to_string(lib.join("ModA/config.json")).unwrap(),
            r#"{"Speed":99}"#
        );
        assert!(overwrite.join("ModA/runtime_cache.dat").is_file());

        let _ = fs::remove_dir_all(&base);
    }
}
