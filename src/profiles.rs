use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModProfile {
    pub id: String,
    pub name: String,
    pub save_name: Option<String>,
    #[serde(default)]
    pub enabled_mods: Vec<String>,
    /// Protected read-only profile managed by a Nexus Collection (prevents accidental edits).
    #[serde(default)]
    pub protected: bool,
    #[serde(default)]
    pub collection_id: Option<String>,
    #[serde(default)]
    pub collection_slug: Option<String>,
    #[serde(default)]
    pub collection_revision: Option<u32>,
    #[serde(default)]
    pub collection_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProfileStore {
    pub active_profile_id: String,
    pub profiles: Vec<ModProfile>,
}

impl Default for ProfileStore {
    fn default() -> Self {
        Self {
            active_profile_id: "default".into(),
            profiles: vec![ModProfile {
                id: "default".into(),
                name: "默认方案".into(),
                save_name: None,
                enabled_mods: Vec::new(),
                protected: false,
                collection_id: None,
                collection_slug: None,
                collection_revision: None,
                collection_name: None,
            }],
        }
    }
}

impl ProfileStore {
    /// Space-free root directory (~/.junimobox) so SMAPI --mods-path on macOS never hits shell space issues.
    pub fn root_dir() -> PathBuf {
        crate::config::AppConfig::data_root_dir()
    }

    pub(crate) fn store_path() -> PathBuf {
        Self::root_dir().join("profiles.json")
    }

    pub fn load() -> Self {
        let mut store: Self = fs::read_to_string(Self::store_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if store.profiles.is_empty() {
            store = Self::default();
        }
        if !store
            .profiles
            .iter()
            .any(|p| p.id == store.active_profile_id)
        {
            store.active_profile_id = store.profiles[0].id.clone();
        }
        store
    }

    pub fn save(&self) {
        let _ = self.save_at(&Self::store_path());
    }

    pub(crate) fn save_at(&self, path: &Path) -> std::io::Result<()> {
        let json = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        crate::config::atomic_write(path, json)
    }

    pub fn active(&self) -> &ModProfile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_profile_id)
            .unwrap_or(&self.profiles[0])
    }

    pub fn active_mut(&mut self) -> &mut ModProfile {
        let id = self.active_profile_id.clone();
        if let Some(idx) = self.profiles.iter().position(|p| p.id == id) {
            &mut self.profiles[idx]
        } else {
            &mut self.profiles[0]
        }
    }

    pub fn create_profile(&mut self, name: String, save_name: Option<String>, copy_current: bool) {
        let base_id: String = name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
            .collect();
        let mut id = format!(
            "p_{}_{}",
            base_id.trim_matches('_'),
            self.profiles.len() + 1
        );
        if id.len() < 4 {
            id = format!("profile_{}", self.profiles.len() + 1);
        }
        while self.profiles.iter().any(|p| p.id == id) {
            id.push('x');
        }
        let enabled_mods = if copy_current {
            self.active().enabled_mods.clone()
        } else {
            Vec::new()
        };
        self.profiles.push(ModProfile {
            id: id.clone(),
            name,
            save_name,
            enabled_mods,
            protected: false,
            collection_id: None,
            collection_slug: None,
            collection_revision: None,
            collection_name: None,
        });
        self.active_profile_id = id;
        self.save();
    }

    pub fn is_active_protected(&self) -> bool {
        self.active().protected
    }

    /// Create or update a protected read-only profile tied to a Nexus Collection.
    pub fn create_or_update_collection_profile(
        &mut self,
        collection_id: &str,
        slug: Option<String>,
        revision: Option<u32>,
        collection_name: String,
        enabled_mods: Vec<String>,
        activate: bool,
    ) -> String {
        let display_name = match revision {
            Some(r) => format!("[合集] {} (r{})", collection_name, r),
            None => format!("[合集] {}", collection_name),
        };
        if let Some(existing) = self
            .profiles
            .iter_mut()
            .find(|p| p.collection_id.as_deref() == Some(collection_id))
        {
            existing.name = display_name;
            existing.collection_slug = slug;
            existing.collection_revision = revision;
            existing.collection_name = Some(collection_name);
            existing.protected = true;
            for m in enabled_mods {
                if !existing.enabled_mods.iter().any(|x| x.eq_ignore_ascii_case(&m)) {
                    existing.enabled_mods.push(m);
                }
            }
            let id = existing.id.clone();
            if activate {
                self.active_profile_id = id.clone();
            }
            self.save();
            return id;
        }

        let clean_cid: String = collection_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
            .collect();
        let mut id = format!("col_{}", clean_cid.trim_matches('_'));
        if id.len() < 6 {
            id = format!("col_{}", self.profiles.len() + 1);
        }
        while self.profiles.iter().any(|p| p.id == id) {
            id.push('x');
        }
        self.profiles.push(ModProfile {
            id: id.clone(),
            name: display_name,
            save_name: None,
            enabled_mods,
            protected: true,
            collection_id: Some(collection_id.to_string()),
            collection_slug: slug,
            collection_revision: revision,
            collection_name: Some(collection_name),
        });
        if activate {
            self.active_profile_id = id.clone();
        }
        self.save();
        id
    }

    /// One-click clone any profile (especially a protected collection profile) into a free editable profile.
    pub fn clone_profile(&mut self, source_id: &str, custom_name: Option<String>) -> Option<String> {
        let src = self.profiles.iter().find(|p| p.id == source_id)?.clone();
        let base_name = custom_name
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                let raw = src
                    .collection_name
                    .as_deref()
                    .unwrap_or(src.name.trim_start_matches("[合集]").trim());
                format!("{raw} (自定义克隆)")
            });
        let base_id: String = base_name
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
            .collect();
        let mut id = format!("p_clone_{}_{}", base_id.trim_matches('_'), self.profiles.len() + 1);
        while self.profiles.iter().any(|p| p.id == id) {
            id.push('x');
        }
        self.profiles.push(ModProfile {
            id: id.clone(),
            name: base_name,
            save_name: src.save_name.clone(),
            enabled_mods: src.enabled_mods.clone(),
            protected: false,
            collection_id: None,
            collection_slug: None,
            collection_revision: None,
            collection_name: None,
        });
        self.active_profile_id = id.clone();
        self.save();
        Some(id)
    }

    pub fn set_enabled_in_profile(&mut self, profile_id: &str, dir_name: &str, enabled: bool) {
        if let Some(prof) = self.profiles.iter_mut().find(|p| p.id == profile_id) {
            prof.enabled_mods.retain(|m| !m.eq_ignore_ascii_case(dir_name));
            if enabled {
                prof.enabled_mods.push(dir_name.to_string());
            }
            self.save();
        }
    }

    pub fn set_enabled_in_active(&mut self, dir_name: &str, enabled: bool) {
        if self.active().protected {
            return;
        }
        let list = &mut self.active_mut().enabled_mods;
        list.retain(|m| !m.eq_ignore_ascii_case(dir_name));
        if enabled {
            list.push(dir_name.to_string());
        }
        self.save();
    }

    pub fn remove_mod_from_all_profiles(&mut self, dir_name: &str) {
        for p in &mut self.profiles {
            p.enabled_mods.retain(|m| !m.eq_ignore_ascii_case(dir_name));
        }
        self.save();
    }

    pub fn profile_mods_dir(profile_id: &str) -> PathBuf {
        Self::root_dir()
            .join("profiles")
            .join(profile_id)
            .join("Mods")
    }

    pub fn profile_overwrite_dir(profile_id: &str) -> PathBuf {
        Self::root_dir()
            .join("profiles")
            .join(profile_id)
            .join("Overwrite")
    }

    pub fn profile_bisect_mods_dir(profile_id: &str) -> PathBuf {
        Self::root_dir()
            .join("profiles")
            .join(profile_id)
            .join("BisectMods")
    }

    /// Materialize the active profile's isolated Mods directory using zero-copy symlinks/junctions into the central library.
    pub fn materialize_active_profile(&self, library_dir: &Path) -> Result<PathBuf, String> {
        let profile = self.active();
        let mods_dir = Self::profile_mods_dir(&profile.id);
        crate::vfs::recover_pending_session(&mods_dir, Some(&Self::profile_overwrite_dir(&profile.id)))?;
        materialize_profile_links(library_dir, &mods_dir, &profile.enabled_mods)?;
        Ok(mods_dir)
    }

    /// Materialize the active profile using either Classic Folder Isolation or Production File-Level VFS.
    pub fn materialize_active_profile_with_mode(
        &self,
        library_dir: &Path,
        use_vfs: bool,
    ) -> Result<(PathBuf, Option<crate::vfs::VfsSummary>), String> {
        let profile = self.active();
        let mods_dir = Self::profile_mods_dir(&profile.id);
        if use_vfs {
            let overwrite_dir = Self::profile_overwrite_dir(&profile.id);
            let summary = crate::vfs::materialize_vfs_with_options(
                library_dir,
                &mods_dir,
                &profile.enabled_mods,
                Some(&overwrite_dir),
                true,
            )?;
            Ok((mods_dir, Some(summary)))
        } else {
            self.materialize_active_profile(library_dir).map(|dir| (dir, None))
        }
    }
}

pub fn materialize_profile_links(
    library_dir: &Path,
    profile_mods_dir: &Path,
    enabled_mods: &[String],
) -> Result<(), String> {
    fs::create_dir_all(profile_mods_dir).map_err(|e| format!("创建隔离 Mods 目录失败: {e}"))?;

    let desired: HashSet<String> = enabled_mods.iter().cloned().collect();

    // Remove symlinks/entries no longer enabled
    if let Ok(entries) = fs::read_dir(profile_mods_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let path = entry.path();
            let meta = fs::symlink_metadata(&path);
            let is_symlink = meta
                .as_ref()
                .map(crate::util::is_symlink_or_reparse_point)
                .unwrap_or(false);
            if !desired.contains(&name) || !library_dir.join(&name).is_dir() {
                if is_symlink {
                    #[cfg(target_os = "windows")]
                    {
                        let _ = fs::remove_dir(&path).or_else(|_| fs::remove_file(&path));
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        let _ = fs::remove_file(&path);
                    }
                } else if path.is_file() {
                    let _ = fs::remove_file(&path);
                } else if path.is_dir() {
                    let _ = fs::remove_dir_all(&path);
                }
            }
        }
    }

    // Create symlinks for enabled mods
    for mod_dir_name in enabled_mods {
        let src = library_dir.join(mod_dir_name);
        if !src.is_dir() {
            continue;
        }
        let dst = profile_mods_dir.join(mod_dir_name);
        if let Ok(meta) = fs::symlink_metadata(&dst) {
            if crate::util::is_symlink_or_reparse_point(&meta) {
                if dst.canonicalize().ok().zip(src.canonicalize().ok())
                    .is_some_and(|(actual, expected)| actual == expected)
                {
                    continue;
                }
                #[cfg(unix)]
                fs::remove_file(&dst).map_err(|e| format!("移除旧模组链接失败: {e}"))?;
                #[cfg(target_os = "windows")]
                fs::remove_dir(&dst).or_else(|_| fs::remove_file(&dst))
                    .map_err(|e| format!("移除旧模组链接失败: {e}"))?;
            } else {
            // Stale real directory/file left behind (e.g. switching back from File-Level VFS)
            if meta.is_dir() {
                let _ = crate::vfs::clean_dir_entries_safely(&dst);
                let _ = fs::remove_dir(&dst);
            } else {
                let _ = fs::remove_file(&dst);
            }
            }
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(src.canonicalize().map_err(|e| format!("读取模组目录失败: {e}"))?, &dst)
                .map_err(|e| format!("链接模组「{mod_dir_name}」失败: {e}"))?;
        }
        #[cfg(target_os = "windows")]
        {
            create_windows_junction_or_copy(&src, &dst)?;
        }
    }
    Ok(())
}

/// Detect real Stardew Valley farm saves cross-platform (~/.config/StardewValley/Saves or %APPDATA%/StardewValley/Saves)
pub fn detect_stardew_saves() -> Vec<String> {
    let Some(saves_dir) = crate::backup::stardew_saves_dir() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(saves_dir) else {
        return Vec::new();
    };
    let mut saves: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    saves.sort();
    saves
}


#[cfg(target_os = "windows")]
pub fn create_windows_junction_or_copy(src: &Path, dst: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let status = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(dst)
        .arg(src)
        .creation_flags(CREATE_NO_WINDOW)
        .status();
    if let Ok(st) = status {
        if st.success() {
            return Ok(());
        }
    }
    std::os::windows::fs::symlink_dir(src, dst)
        .map_err(|e| format!("{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn same_named_classic_mod_is_relinked_when_library_changes() {
        let base = crate::util::unique_temp_path("junimobox-profile-libraries", "");
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let first = base.join("first");
        let second = base.join("second");
        let profile = base.join("profile");
        for (dir, label) in [(&first, "first"), (&second, "second")] {
            fs::create_dir_all(dir.join("Example")).unwrap();
            fs::write(dir.join("Example/value.txt"), label).unwrap();
        }
        let enabled = ["Example".to_owned()];
        materialize_profile_links(&first, &profile, &enabled).unwrap();
        assert_eq!(fs::read_to_string(profile.join("Example/value.txt")).unwrap(), "first");
        materialize_profile_links(&second, &profile, &enabled).unwrap();
        assert_eq!(fs::read_to_string(profile.join("Example/value.txt")).unwrap(), "second");
        assert_eq!(fs::read_to_string(first.join("Example/value.txt")).unwrap(), "first");
    }

    #[test]
    fn isolates_profiles_via_zero_copy_symlinks() {
        let base = std::env::temp_dir().join(format!("junimobox_prof_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let lib = base.join("library");
        let prof_a = base.join("profiles/a/Mods");
        let prof_b = base.join("profiles/b/Mods");
        fs::create_dir_all(lib.join("ModOne")).unwrap();
        fs::create_dir_all(lib.join("ModTwo")).unwrap();

        materialize_profile_links(&lib, &prof_a, &["ModOne".into(), "ModTwo".into()]).unwrap();
        materialize_profile_links(&lib, &prof_b, &["ModOne".into()]).unwrap();

        assert!(prof_a.join("ModOne").exists());
        assert!(prof_a.join("ModTwo").exists());
        assert!(prof_b.join("ModOne").exists());
        assert!(!prof_b.join("ModTwo").exists());

        // Disabling ModTwo in profile A removes symlink without touching library
        materialize_profile_links(&lib, &prof_a, &["ModOne".into()]).unwrap();
        assert!(!prof_a.join("ModTwo").exists());
        assert!(lib.join("ModTwo").is_dir());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn protected_collection_profile_blocks_edits_and_clones_cleanly() {
        let mut store = ProfileStore::default();
        let col_pid = store.create_or_update_collection_profile(
            "stardewvalley:sve:12",
            Some("sve".into()),
            Some(12),
            "SVE Pack".into(),
            vec!["ContentPatcher".into(), "SVE".into()],
            true,
        );
        assert!(store.is_active_protected());
        // Direct user toggle on protected profile must be ignored
        store.set_enabled_in_active("SVE", false);
        assert_eq!(store.active().enabled_mods.len(), 2);

        // One-click clone produces editable profile with identical mods
        let cloned_id = store.clone_profile(&col_pid, None).expect("clone profile");
        assert_eq!(store.active_profile_id, cloned_id);
        assert!(!store.is_active_protected());
        assert_eq!(store.active().enabled_mods, vec!["ContentPatcher", "SVE"]);

        // Cloned profile can be freely edited
        store.set_enabled_in_active("MyExtraMod", true);
        assert_eq!(store.active().enabled_mods.len(), 3);
    }
}
