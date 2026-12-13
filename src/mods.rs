use crate::coop_sync_archive::{fingerprint_mod, ModFingerprint};
use crate::smapi::detect_installed_smapi_version;
use serde::Deserialize;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;
use zip::ZipArchive;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct RawManifest {
    #[serde(alias = "name", alias = "NAME")]
    pub name: Option<String>,
    #[serde(alias = "author", alias = "AUTHOR")]
    pub author: Option<String>,
    #[serde(alias = "version", alias = "VERSION")]
    pub version: Option<serde_json::Value>,
    #[serde(alias = "description", alias = "DESCRIPTION")]
    pub description: Option<String>,
    #[serde(rename = "UniqueID", alias = "uniqueID", alias = "uniqueId", alias = "UniqueId", alias = "unique_id", alias = "UNIQUEID")]
    pub unique_id: Option<String>,
    #[serde(alias = "contentPackFor", alias = "contentpackfor", alias = "content_pack_for", alias = "ContentPackfor")]
    pub content_pack_for: Option<ManifestRef>,
    #[serde(default, alias = "dependencies", alias = "DEPENDENCIES")]
    pub dependencies: Vec<ManifestDep>,
    #[serde(default, alias = "updateKeys", alias = "update_keys", alias = "updatekeys")]
    pub update_keys: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ManifestRef {
    #[serde(rename = "UniqueID", alias = "uniqueID", alias = "uniqueId", alias = "UniqueId", alias = "unique_id", alias = "UNIQUEID")]
    pub unique_id: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ManifestDep {
    #[serde(rename = "UniqueID", alias = "uniqueID", alias = "uniqueId", alias = "UniqueId", alias = "unique_id", alias = "UNIQUEID")]
    pub unique_id: String,
    #[serde(alias = "isRequired", alias = "is_required", alias = "isrequired")]
    pub is_required: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModCategory {
    Framework,
    Expansion,
    Visual,
    Utility,
    Other,
}

impl ModCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::Framework => "核心框架",
            Self::Expansion => "大型扩展",
            Self::Visual => "美化皮肤",
            Self::Utility => "功能便利",
            Self::Other => "其他",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ModEntry {
    pub dir_name: String,
    pub path: PathBuf,
    pub enabled: bool,
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
    pub unique_ids: Vec<String>,
    pub required_deps: Vec<String>,
    pub missing_deps: Vec<String>,
    pub nexus_id: Option<u64>,
    /// Strict, unambiguous primary manifest ID, independent of update matching.
    pub cover_nexus_id: Option<u64>,
    pub category: ModCategory,
    pub translations: Vec<String>,
    pub attached_translations: Vec<AttachedTranslation>,
    pub is_unmatched_translation: bool,
    pub search_haystack: String,
    pub has_config_json: bool,
    pub has_previewable_skins: bool,
    pub modified_unix: u64,
}

#[derive(Debug, Clone)]
pub struct AttachedTranslation {
    /// A name match is a suggestion, not proof of an installed language resource.
    pub verified_target: bool,
    pub dir_name: String,
    pub name: String,
}

#[derive(Debug, Clone, Default)]
pub struct GamePaths {
    pub game_dir: Option<PathBuf>,
    pub mods_dir: Option<PathBuf>,
    pub smapi_bin: Option<PathBuf>,
    pub smapi_version: Option<String>,
}


pub fn detect_smapi_binary(game_dir: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let exe = game_dir.join("StardewModdingAPI.exe");
        if exe.is_file() {
            return Some(exe);
        }
    }
    let unix_bin = game_dir.join("StardewModdingAPI");
    if unix_bin.is_file() {
        return Some(unix_bin);
    }
    let exe_fallback = game_dir.join("StardewModdingAPI.exe");
    exe_fallback.is_file().then_some(exe_fallback)
}

impl GamePaths {
    pub fn from_game_dir(game_dir: PathBuf) -> Self {
        let mods_dir = game_dir.join("Mods");
        let _ = fs::create_dir_all(&mods_dir);
        let smapi_bin = detect_smapi_binary(&game_dir);
        let smapi_version = smapi_bin
            .as_ref()
            .and_then(|_| detect_installed_smapi_version(&game_dir));
        Self {
            game_dir: Some(game_dir),
            mods_dir: mods_dir.is_dir().then_some(mods_dir),
            smapi_bin,
            smapi_version,
        }
    }

    pub fn from_mods_dir(mods_dir: PathBuf) -> Self {
        let game_dir = mods_dir.parent().map(Path::to_path_buf);
        let smapi_bin = game_dir.as_deref().and_then(detect_smapi_binary);
        let smapi_version = game_dir
            .as_ref()
            .filter(|_| smapi_bin.is_some())
            .and_then(|g| detect_installed_smapi_version(g));
        Self {
            game_dir,
            mods_dir: Some(mods_dir),
            smapi_bin,
            smapi_version,
        }
    }

    pub fn refresh(&mut self) {
        if let Some(game_dir) = self.game_dir.clone() {
            *self = Self::from_game_dir(game_dir);
        } else if let Some(mods_dir) = self.mods_dir.clone() {
            *self = Self::from_mods_dir(mods_dir);
        }
    }

    pub(crate) fn known_game_candidates() -> Vec<PathBuf> {
        let mut game_dirs: Vec<PathBuf> = Vec::new();
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            #[cfg(target_os = "macos")]
            game_dirs.push(
                home.join("Library/Application Support/Steam/steamapps/common/Stardew Valley/Contents/MacOS"),
            );

            #[cfg(target_os = "linux")]
            {
                let steam_roots = [
                    home.join(".local/share/Steam"),
                    home.join(".steam/steam"),
                    home.join(".steam/debian-installation"),
                    home.join(".steam/root"),
                    home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam"),
                    home.join("snap/steam/common/.local/share/Steam"),
                ];
                for root in &steam_roots {
                    game_dirs.push(root.join("steamapps/common/Stardew Valley"));
                    for vdf in [
                        root.join("steamapps/libraryfolders.vdf"),
                        root.join("config/libraryfolders.vdf"),
                    ] {
                        if let Ok(raw) = fs::read_to_string(&vdf) {
                            for lib in parse_steam_library_folders_vdf(&raw) {
                                game_dirs.push(lib.join("steamapps/common/Stardew Valley"));
                            }
                        }
                    }
                }
                game_dirs.push(home.join("GOG Games/Stardew Valley/game"));
                game_dirs.push(home.join("Games/Heroic/Stardew Valley/game"));
                game_dirs.push(home.join("Games/stardew-valley"));
                game_dirs.push(PathBuf::from("/opt/Stardew Valley"));
                game_dirs.extend(crate::env_check::detect_steam_deck_stardew_paths());

                for mount_root in ["/run/media", "/media", "/mnt"] {
                    if let Ok(entries) = fs::read_dir(mount_root) {
                        for entry in entries.flatten() {
                            let p = entry.path();
                            game_dirs.push(p.join("SteamLibrary/steamapps/common/Stardew Valley"));
                            game_dirs.push(p.join("steamapps/common/Stardew Valley"));
                            if let Ok(sub) = fs::read_dir(&p) {
                                for s in sub.flatten() {
                                    let sp = s.path();
                                    game_dirs.push(sp.join("SteamLibrary/steamapps/common/Stardew Valley"));
                                    game_dirs.push(sp.join("steamapps/common/Stardew Valley"));
                                }
                            }
                        }
                    }
                }
            }

            #[cfg(not(any(target_os = "macos", target_os = "linux")))]
            game_dirs.push(home.join(".local/share/Steam/steamapps/common/Stardew Valley"));
        }
        game_dirs.push(PathBuf::from("/Applications/Stardew Valley.app/Contents/MacOS"));

    if let Ok(entries) = fs::read_dir("/Volumes") {
            for entry in entries.flatten() {
                let vol = entry.path();
                game_dirs.push(
                    vol.join("SteamLibrary/steamapps/common/Stardew Valley/Contents/MacOS"),
                );
                game_dirs.push(vol.join("Steam/steamapps/common/Stardew Valley/Contents/MacOS"));
                game_dirs.push(vol.join("Stardew Valley.app/Contents/MacOS"));
            }
        }

        #[cfg(target_os = "windows")]
        {
            for drive in b'C'..=b'Z' {
                let root = PathBuf::from(format!("{}:\\", drive as char));
                if !root.exists() {
                    continue;
                }
                game_dirs.push(root.join("Program Files (x86)\\Steam\\steamapps\\common\\Stardew Valley"));
                game_dirs.push(root.join("Program Files\\Steam\\steamapps\\common\\Stardew Valley"));
                game_dirs.push(root.join("SteamLibrary\\steamapps\\common\\Stardew Valley"));
                game_dirs.push(root.join("Steam\\steamapps\\common\\Stardew Valley"));
                game_dirs.push(root.join("GOG Galaxy\\Games\\Stardew Valley"));
                game_dirs.push(root.join("GOG Games\\Stardew Valley"));
                game_dirs.push(root.join("XboxGames\\Stardew Valley\\Content"));
            }
        }

        game_dirs
    }

    pub fn detect() -> Self {
        for dir in Self::known_game_candidates() {
            if detect_smapi_binary(&dir).is_some()
                || dir.join("Stardew Valley.exe").is_file()
                || dir.join("Stardew Valley").is_file()
                || dir.join("StardewValley").is_file()
                || dir.join("Mods").is_dir()
            {
                return Self::from_game_dir(dir);
            }
        }

        Self::default()
    }
}
#[cfg(any(target_os = "linux", test))]
fn parse_steam_library_folders_vdf(raw: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix(r#""path""#) else {
            continue;
        };
        let rest = rest.trim();
        if let Some(inner) = rest.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            let unescaped = inner.replace("\\\\", "\\");
            if !unescaped.is_empty() {
                let p = PathBuf::from(unescaped);
                if !out.contains(&p) {
                    out.push(p);
                }
            }
        }
    }
    out
}


pub fn normalize_game_dir(selected: PathBuf) -> PathBuf {
    if selected.file_name().and_then(|n| n.to_str()) == Some("Mods") {
        if let Some(parent) = selected.parent() {
            return parent.to_path_buf();
        }
    }
    let macos = selected.join("Contents/MacOS");
    if macos.is_dir() {
        return macos;
    }
    let inner_app = selected.join("Stardew Valley.app/Contents/MacOS");
    if inner_app.is_dir() {
        return inner_app;
    }
    selected
}

fn format_version(val: Option<&serde_json::Value>) -> String {
    match val {
        Some(serde_json::Value::String(s)) => s.clone(),
        Some(serde_json::Value::Object(map)) => {
            let major = map.get("MajorVersion").and_then(|v| v.as_i64()).unwrap_or(0);
            let minor = map.get("MinorVersion").and_then(|v| v.as_i64()).unwrap_or(0);
            let patch = map.get("PatchVersion").and_then(|v| v.as_i64()).unwrap_or(0);
            format!("{major}.{minor}.{patch}")
        }
        _ => String::new(),
    }
}

// Unlike update checks, do not infer a gallery image from an unrelated bundled
// component or a key with an ambiguous numeric prefix.
fn cover_nexus_id(manifests: &[(PathBuf, RawManifest)]) -> Option<u64> {
    let (path, primary) = manifests.first()?;
    let mut found = None;
    for (other_path, manifest) in manifests {
        for key in &manifest.update_keys {
            let Some((source, value)) = key.trim().split_once(':') else { continue };
            if !source.eq_ignore_ascii_case("nexus") { continue; }
            if !value.bytes().all(|b| b.is_ascii_digit()) { return None; }
            let id = value.parse::<u64>().ok()?;
            if id == 0 || found.is_some_and(|old| old != id) { return None; }
            if other_path != path && found.is_none() { return None; }
            found = Some(id);
        }
    }
    found.filter(|id| extract_nexus_id(&primary.update_keys) == Some(*id))
}

fn extract_nexus_id(keys: &[String]) -> Option<u64> {
    for k in keys {
        let lower = k.trim().to_lowercase();
        if let Some(rest) = lower.strip_prefix("nexus:") {
            let num: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(id) = num.parse::<u64>() {
                return Some(id);
            }
        }
    }
    None
}

pub fn parse_manifest(path: &Path) -> Option<RawManifest> {
    let raw = fs::read_to_string(path).ok()?;
    let trimmed = raw.trim_start_matches('\u{feff}');
    json5::from_str::<RawManifest>(trimmed).ok()
}

fn collect_manifests(dir: &Path, depth: usize, out: &mut Vec<(PathBuf, RawManifest)>) {
    if depth > 4 {
        return;
    }
    let manifest_path = dir.join("manifest.json");
    if manifest_path.is_file() {
        if let Some(m) = parse_manifest(&manifest_path) {
            out.push((manifest_path, m));
            return;
        }
    }
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let name = entry.file_name();
                let name = name.to_string_lossy();
                if name.starts_with('.') || name == "__MACOSX" {
                    continue;
                }
                collect_manifests(&path, depth + 1, out);
            }
        }
    }
}

pub fn scan_mods(mods_dir: &Path) -> Vec<ModEntry> {
    let Ok(entries) = fs::read_dir(mods_dir) else {
        return Vec::new();
    };

    let mut mods = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let dir_name = entry.file_name().to_string_lossy().into_owned();
        if dir_name == ".DS_Store" || dir_name == "__MACOSX" || dir_name.starts_with(MOD_INSTALL_STAGE_PREFIX) {
            continue;
        }

        let enabled = !dir_name.starts_with('.');
        let display_fallback = dir_name.trim_start_matches('.').to_string();
        let modified_unix = fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);

        let mut manifests = Vec::new();
        collect_manifests(&path, 0, &mut manifests);

        if manifests.is_empty() {
            let search_haystack = format!("{display_fallback}\0{dir_name}").to_lowercase();
            let has_config_json = path.join("config.json").is_file();
            let has_previewable_skins = crate::cp_preview::mod_has_previewable_skins(&path);
            mods.push(ModEntry {
                dir_name,
                path,
                enabled,
                name: display_fallback,
                author: String::new(),
                version: String::new(),
                description: String::new(),
                unique_ids: Vec::new(),
                required_deps: Vec::new(),
                missing_deps: Vec::new(),
                nexus_id: None,
                cover_nexus_id: None,
                category: ModCategory::Other,
                translations: Vec::new(),
                attached_translations: Vec::new(),
                search_haystack,
                is_unmatched_translation: false,
                has_config_json,
                has_previewable_skins,
                modified_unix,
            });
            continue;
        }

        manifests.sort_by_key(|(p, _)| p.components().count());
        let primary = &manifests[0].1;

        let mut unique_ids = Vec::new();
        let mut required_deps = Vec::new();
        let mut nexus_id = None;

        for (_, m) in &manifests {
            if nexus_id.is_none() {
                nexus_id = extract_nexus_id(&m.update_keys);
            }
            if let Some(uid) = &m.unique_id {
                unique_ids.push(uid.clone());
            }
            if let Some(cp) = &m.content_pack_for {
                required_deps.push(cp.unique_id.clone());
            }
            for dep in &m.dependencies {
                if dep.is_required.unwrap_or(true) {
                    required_deps.push(dep.unique_id.clone());
                }
            }
        }

        let own_lower: HashSet<String> = unique_ids.iter().map(|s| s.to_lowercase()).collect();
        let mut dedup_deps = HashSet::new();
        required_deps.retain(|d| {
            let low = d.to_lowercase();
            !own_lower.contains(&low) && dedup_deps.insert(low)
        });

        let name = if manifests.len() > 1 {
            display_fallback
        } else {
            primary.name.clone().unwrap_or(display_fallback)
        };

        let desc = primary.description.clone().unwrap_or_default();
        let author = primary.author.clone().unwrap_or_default();
        let category = classify_mod(&name, &desc, &path, &required_deps);
        let search_haystack = format!("{name}\0{author}\0{dir_name}").to_lowercase();
        let has_config_json = path.join("config.json").is_file();
        let has_previewable_skins = crate::cp_preview::mod_has_previewable_skins(&path);
        mods.push(ModEntry {
            dir_name,
            path,
            enabled,
            name,
            author,
            version: format_version(primary.version.as_ref()),
            description: desc,
            unique_ids,
            required_deps,
            missing_deps: Vec::new(),
            nexus_id,
            cover_nexus_id: cover_nexus_id(&manifests),
            category,
            translations: Vec::new(),
            attached_translations: Vec::new(),
            search_haystack,
            is_unmatched_translation: false,
            has_config_json,
            has_previewable_skins,
            modified_unix,
        });
    }

    merge_translation_mods(&mut mods);
    recompute_missing_deps(&mut mods);
    mods.sort_by_key(|a| a.name.to_lowercase());
    mods
}

pub fn recompute_missing_deps(mods: &mut [ModEntry]) {
    let enabled_ids: HashSet<String> = mods
        .iter()
        .filter(|m| m.enabled)
        .flat_map(|m| m.unique_ids.iter().map(|s| s.to_lowercase()))
        .collect();
    let all_installed_ids: HashSet<String> = mods
        .iter()
        .flat_map(|m| m.unique_ids.iter().map(|s| s.to_lowercase()))
        .collect();

    for m in mods.iter_mut() {
        // Enabled mods must have dependencies enabled; disabled mods still report uninstalled prerequisites
        // so missing frameworks (e.g. Content Patcher) are caught even before toggling them on.
        let pool = if m.enabled { &enabled_ids } else { &all_installed_ids };
        m.missing_deps = m
            .required_deps
            .iter()
            .filter(|dep| !pool.contains(&dep.to_lowercase()))
            .cloned()
            .collect();
    }
}

/// Fast directory fingerprint (entry names + mtimes) for periodic auto-refresh of external Mod changes.
pub fn compute_mods_dir_fingerprint(dir: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let Ok(rd) = fs::read_dir(dir) else {
        return 0;
    };
    let mut entries: Vec<(String, u64)> = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let mtime = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        entries.push((name, mtime));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    entries.hash(&mut hasher);
    hasher.finish()
}

pub fn toggle_mod(entry: &ModEntry) -> io::Result<PathBuf> {
    let parent = entry
        .path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "无效路径"))?;
    let new_name = if entry.enabled {
        format!(".{}", entry.dir_name)
    } else {
        entry.dir_name.trim_start_matches('.').to_string()
    };
    let target = parent.join(new_name);
    if target.exists() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "目标同名目录已存在",
        ));
    }
    fs::rename(&entry.path, &target)?;
    Ok(target)
}

pub fn find_nexus_id_for_mod(mods: &[ModEntry], query: &str) -> Option<u64> {
    let low = query.trim().to_lowercase();
    mods.iter()
        .find(|m| {
            m.name.to_lowercase() == low
                || m.name.to_lowercase().contains(&low)
                || low.contains(&m.name.to_lowercase())
                || m.unique_ids.iter().any(|u| u.to_lowercase() == low)
        })
        .and_then(|m| m.nexus_id)
}

/// Moves a mod directory to the OS Trash / Recycle Bin, falling back to `remove_dir_all`
/// only when moving to Trash is unavailable or fails.
pub fn move_to_trash(path: &Path) -> io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            let trash_dir = PathBuf::from(home).join(".Trash");
            if trash_dir.is_dir() {
                let base = path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "mod".to_string());
                let mut dst = trash_dir.join(&base);
                if dst.exists() {
                    let ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    dst = trash_dir.join(format!("{base}_{ts}_{}", crate::util::next_unique_seq()));
                }
                if fs::rename(path, &dst).is_ok() {
                    return Ok(());
                }
            }
        }
        if let Some(p_str) = path.to_str() {
            if let Ok(st) = std::process::Command::new("osascript")
                .args([
                    "-e",
                    "on run argv",
                    "-e",
                    r#"tell application "Finder" to delete (POSIX file (item 1 of argv) as alias)"#,
                    "-e",
                    "end run",
                    "--",
                    p_str,
                ])
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
            {
                if st.success() && !path.exists() {
                    return Ok(());
                }
            }
        }
    }
    #[cfg(target_os = "windows")]
    {
        if windows_recycle_bin(path) && !path.exists() {
            return Ok(());
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Ok(st) = std::process::Command::new("gio")
            .arg("trash")
            .arg(path)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
        {
            if st.success() && !path.exists() {
                return Ok(());
            }
        }
        let trash_root = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
            .map(|d| d.join("Trash"));
        if let Some(root) = trash_root {
            let files_dir = root.join("files");
            let info_dir = root.join("info");
            if fs::create_dir_all(&files_dir).is_ok() && fs::create_dir_all(&info_dir).is_ok() {
                let base = path
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "mod".to_string());
                let mut name = base.clone();
                let mut dst = files_dir.join(&name);
                if dst.exists() {
                    let ts = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    name = format!("{base}_{ts}_{}", crate::util::next_unique_seq());
                    dst = files_dir.join(&name);
                }
                if fs::rename(path, &dst).is_ok() {
                    let encoded_path: String = path
                        .to_string_lossy()
                        .split('/')
                        .map(crate::util::url_encode)
                        .collect::<Vec<_>>()
                        .join("/");
                    let secs = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let days = (secs / 86_400) as i64;
                    let tod = secs % 86_400;
                    let (hh, mm, ss) = (tod / 3600, (tod % 3600) / 60, tod % 60);
                    // Civil date from Unix epoch days (Howard Hinnant's algorithm)
                    let z = days + 719_468;
                    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
                    let doe = (z - era * 146_097) as u64;
                    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
                    let y = yoe as i64 + era * 400;
                    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
                    let mp = (5 * doy + 2) / 153;
                    let d = doy - (153 * mp + 2) / 5 + 1;
                    let m = if mp < 10 { mp + 3 } else { mp - 9 };
                    let y = if m <= 2 { y + 1 } else { y };
                    let info = format!(
                        "[Trash Info]\nPath={encoded_path}\nDeletionDate={y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}\n"
                    );
                    let _ = fs::write(info_dir.join(format!("{name}.trashinfo")), info);
                    return Ok(());
                }
            }
        }
    }
    fs::remove_dir_all(path)
}

#[cfg(target_os = "windows")]
fn windows_recycle_bin(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    #[repr(C)]
    struct SHFILEOPSTRUCTW {
        hwnd: *mut std::ffi::c_void,
        w_func: u32,
        p_from: *const u16,
        p_to: *const u16,
        f_flags: u16,
        f_any_operations_aborted: i32,
        h_name_mappings: *mut std::ffi::c_void,
        lpsz_progress_title: *const u16,
    }
    #[link(name = "shell32")]
    extern "system" {
        fn SHFileOperationW(lp_file_op: *mut SHFILEOPSTRUCTW) -> i32;
    }
    const FO_DELETE: u32 = 3;
    const FOF_SILENT: u16 = 0x0004;
    const FOF_NOCONFIRMATION: u16 = 0x0010;
    const FOF_ALLOWUNDO: u16 = 0x0040;
    const FOF_NOERRORUI: u16 = 0x0400;

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    wide.push(0);
    let mut op = SHFILEOPSTRUCTW {
        hwnd: std::ptr::null_mut(),
        w_func: FO_DELETE,
        p_from: wide.as_ptr(),
        p_to: std::ptr::null(),
        f_flags: FOF_SILENT | FOF_NOCONFIRMATION | FOF_ALLOWUNDO | FOF_NOERRORUI,
        f_any_operations_aborted: 0,
        h_name_mappings: std::ptr::null_mut(),
        lpsz_progress_title: std::ptr::null(),
    };
    unsafe { SHFileOperationW(&mut op) == 0 && op.f_any_operations_aborted == 0 }
}

pub fn delete_mod(entry: &ModEntry) -> io::Result<()> {
    move_to_trash(&entry.path)
}

const MOD_INSTALL_STAGE_PREFIX: &str = ".junimobox-install-";
static MOD_INSTALL_LOCK: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy)]
pub struct InstallPolicy {
    nexus_id: Option<u64>,
    keep_old_version: bool,
    is_update: bool,
}

impl InstallPolicy {
    pub fn new(nexus_id: Option<u64>, keep_old_version: bool) -> Self {
        Self { nexus_id, keep_old_version, is_update: false }
    }
}

struct InstalledMod {
    path: PathBuf,
    mod_key: String,
    version: String,
}

fn ordinary_dir(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.is_dir() && !crate::util::is_symlink_or_reparse_point(&meta) => Ok(true),
        Ok(_) => Err(format!("目标不是普通目录: {}", path.display())),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(format!("读取目标目录失败 {}: {err}", path.display())),
    }
}

/// Merge only ordinary files/directories into a private staging tree. A copy
/// error is never ignored and cannot result in promoting an incomplete tree.
pub(crate) fn copy_mod_tree(source: &Path, target: &Path, depth: usize) -> Result<(), String> {
    if depth > 64 {
        return Err("Mod 目录层级过深".into());
    }
    fs::create_dir_all(target).map_err(|e| format!("创建安装临时目录失败: {e}"))?;
    for entry in fs::read_dir(source).map_err(|e| format!("读取 Mod 目录失败: {e}"))? {
        let entry = entry.map_err(|e| format!("读取 Mod 目录条目失败: {e}"))?;
        let name = entry.file_name();
        if name == ".DS_Store" || name == "__MACOSX" {
            continue;
        }
        let path = entry.path();
        let meta = fs::symlink_metadata(&path).map_err(|e| format!("读取 Mod 文件失败: {e}"))?;
        if crate::util::is_symlink_or_reparse_point(&meta) {
            return Err(format!("Mod 包含不能安全替换的链接: {}", path.display()));
        }
        let dst = target.join(name);
        if meta.is_dir() {
            copy_mod_tree(&path, &dst, depth + 1)?;
        } else if meta.is_file() {
            fs::copy(&path, &dst).map_err(|e| format!("暂存 Mod 文件失败 {}: {e}", dst.display()))?;
        } else {
            return Err(format!("Mod 包含不支持的文件类型: {}", path.display()));
        }
    }
    Ok(())
}

// Keep known per-user config/data when the incoming version still contains
// the matching directory. Do not revive removed content packs or old DLLs.
fn retain_mod_settings(old: &Path, staged: &Path, depth: usize) -> Result<(), String> {
    retain_mod_settings_at(old, old, staged, depth)
}

fn retain_mod_settings_at(root: &Path, old: &Path, staged: &Path, depth: usize) -> Result<(), String> {
    if depth > 64 {
        return Err("Mod 目录层级过深".into());
    }
    let err = |e| format!("暂存 Mod 文件失败 {}: {e}", old.display());
    for entry in fs::read_dir(old).map_err(err)? {
        let entry = entry.map_err(err)?;
        let src = entry.path();
        let dst = staged.join(entry.file_name());
        let meta = fs::symlink_metadata(&src).map_err(err)?;
        if crate::util::is_symlink_or_reparse_point(&meta) {
            continue;
        }
        if meta.is_dir() && dst.is_dir() {
            retain_mod_settings_at(root, &src, &dst, depth + 1)?;
        } else if meta.is_file() && src.strip_prefix(root).is_ok_and(crate::backup::is_mod_data_file) {
            if let Err(e) = fs::symlink_metadata(&dst) {
                if e.kind() != io::ErrorKind::NotFound {
                    return Err(err(e));
                }
                fs::copy(&src, &dst).map_err(err)?;
            }
        }
    }
    Ok(())
}

fn promote_staged_mod(
    stage: &mut crate::util::TempPathGuard,
    payload: &Path,
    target: &Path,
    replacing: bool,
) -> Result<(), String> {
    if !replacing {
        // An install planned as new must not replace even an empty folder.
        // Recheck after staging/history, in addition to the index under the lock.
        if ordinary_dir(target)? {
            return Err(format!("The Mod destination appeared during installation: {}", target.display()));
        }
        return fs::rename(payload, target).map_err(|e| format!("安装 Mod 失败: {e}"));
    }
    let previous = stage.path().join("previous");
    fs::rename(target, &previous).map_err(|e| format!("无法暂存已安装 Mod: {e}"))?;
    if let Err(install_err) = fs::rename(payload, target) {
        if let Err(recover_err) = fs::rename(&previous, target) {
            // Do not let the temporary-directory guard remove the only
            // recovery copy when another process blocks both renames.
            stage.disarm();
            return Err(format!(
                "安装失败: {install_err}；自动恢复失败: {recover_err}。原 Mod 保存在 {}",
                previous.display()
            ));
        }
        return Err(format!("安装失败，原 Mod 已恢复: {install_err}"));
    }
    // The stage guard cleans the old tree only after the new one is in place.
    Ok(())
}

fn archive_folder_name(archive: &Path) -> String {
    let name = archive.file_stem().and_then(|s| s.to_str()).unwrap_or("ImportedMod")
        .trim_end_matches(".tar").trim_start_matches('.');
    if name.is_empty() || name.contains(['/', '\\', ':']) {
        "ImportedMod".into()
    } else {
        name.into()
    }
}

fn extracted_payload(
    archive: &Path,
    extract_root: &Path,
) -> Result<(String, PathBuf), String> {
    let mut entries = fs::read_dir(extract_root)
        .map_err(|e| format!("读取解压结果失败: {e}"))?
        .collect::<io::Result<Vec<_>>>()
        .map_err(|e| format!("读取解压条目失败: {e}"))?;
    entries.retain(|e| e.file_name() != "__MACOSX" && e.file_name() != ".DS_Store");
    if entries.is_empty() {
        return Err("压缩包为空".into());
    }
    if entries.len() == 1 {
        let only = entries[0].path();
        if ordinary_dir(&only).unwrap_or(false) {
            let name = entries[0].file_name().into_string().map_err(|_| "无法识别 Mod 目录名")?;
            if name.starts_with(MOD_INSTALL_STAGE_PREFIX) {
                return Err("压缩包目录名与安装暂存区冲突".into());
            }
            return Ok((name, only));
        }
    }
    Ok((archive_folder_name(archive), extract_root.to_path_buf()))
}

struct InstalledFolder {
    path: PathBuf,
    manifests: Vec<(PathBuf, RawManifest)>,
}

/// Scan the library once per transaction, not once per FOMOD component.
struct InstallIndex {
    installed: Vec<InstalledFolder>,
    incoming_ids: HashSet<String>,
}

fn index_installed_mods(root: &Path) -> Result<InstallIndex, String> {
    let mut installed = Vec::new();
    for entry in fs::read_dir(root).map_err(|e| format!("读取 Mod 库失败: {e}"))? {
        let entry = entry.map_err(|e| format!("读取 Mod 库条目失败: {e}"))?;
        let path = entry.path();
        if entry.file_name().to_string_lossy().starts_with(MOD_INSTALL_STAGE_PREFIX)
            || !entry.file_type().map_err(|e| format!("读取 Mod 类型失败: {e}"))?.is_dir()
            || !ordinary_dir(&path)?
        {
            continue;
        }
        let mut manifests = Vec::new();
        collect_manifests(&path, 0, &mut manifests);
        if !manifests.is_empty() {
            installed.push(InstalledFolder { path, manifests });
        }
    }
    Ok(InstallIndex { installed, incoming_ids: HashSet::new() })
}

/// An automatic update targets a verified manifest, not the remote archive's
/// basename (which often includes the version, or is just a temporary file).
fn match_install_destination(
    index: &mut InstallIndex,
    incoming: &Path,
    policy: InstallPolicy,
) -> Result<Option<InstalledMod>, String> {
    let mut new = Vec::new();
    collect_manifests(incoming, 0, &mut new);
    let new_ids: HashSet<_> = new.iter().filter_map(|(_, m)| {
        m.unique_id.as_ref().map(|id| id.to_ascii_lowercase())
    }).collect();
    if !index.incoming_ids.is_disjoint(&new_ids) {
        return Err("多个安装组件包含相同 Mod 标识，已取消安装".into());
    }
    index.incoming_ids.extend(new_ids.iter().cloned());
    let mut matches = Vec::new();
    let mut installed_nexus_id = false;
    for InstalledFolder { path, manifests: previous } in &index.installed {
        let nexus_matches = previous.iter().any(|(_, m)| policy.nexus_id.is_some() && extract_nexus_id(&m.update_keys) == policy.nexus_id);
        installed_nexus_id |= nexus_matches;

        let mut overlap = Vec::new();
        for (old_manifest, m) in previous {
            let Some(id) = m.unique_id.as_deref() else { continue };
            if new_ids.contains(&id.to_ascii_lowercase()) {
                if policy.nexus_id.zip(extract_nexus_id(&m.update_keys)).is_some_and(|(expected, actual)| expected != actual) {
                    return Err("同一 Mod 标识已关联到其他 Nexus 项目；未覆盖".into());
                }
                let old_rel = old_manifest.strip_prefix(path).ok();
                let same_layout = new.iter().any(|(new_manifest, n)| {
                    n.unique_id.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(id))
                        && new_manifest.strip_prefix(incoming).ok() == old_rel
                });
                if !same_layout {
                    return Err("新版 Mod 的内部目录布局已变；请人工确认，已保留现有版本".into());
                }
                overlap.push(m);
            }
        }
        if let Some(match_key) = overlap.first().and_then(|m| m.unique_id.clone()) {
            // Use the same primary manifest and vault key as the installed Mod
            // list; comparison manifests may include multiple content packs.
            let Some((_, primary)) = previous.iter().min_by_key(|(p, _)| (p.components().count(), p))
            else { continue };
            matches.push(InstalledMod {
                path: path.clone(),
                mod_key: primary.unique_id.clone().unwrap_or(match_key),
                version: format_version(primary.version.as_ref()),
            });
        }
    }
    match matches.len() {
        0 if policy.is_update && installed_nexus_id =>
            Err("下載包不包含已安装 Mod 的标识；未覆盖现有版本".into()),
        0 => Ok(None),
        1 => Ok(matches.pop()),
        _ => Err("下载包匹配多个已安装目录；未覆盖任何版本".into()),
    }
}

fn create_install_stage(root: &Path) -> Result<crate::util::TempPathGuard, String> {
    fs::create_dir_all(root).map_err(|e| format!("创建 Mod 库失败: {e}"))?;
    if !ordinary_dir(root)? {
        return Err("Mod 库目录不存在".into());
    }
    let stage = root.join(format!(
        "{MOD_INSTALL_STAGE_PREFIX}{}-{}", std::process::id(), crate::util::next_unique_seq()
    ));
    fs::create_dir(&stage).map_err(|e| format!("创建 Mod 安装暂存区失败: {e}"))?;
    Ok(crate::util::TempPathGuard::new(stage))
}

struct PreparedMod {
    stage: crate::util::TempPathGuard,
    payload: PathBuf,
    target: PathBuf,
    previous: Option<InstalledMod>,
}

fn prepare_managed_mod(
    root: &Path,
    index: &mut InstallIndex,
    stage: crate::util::TempPathGuard,
    incoming: &Path,
    default_name: &str,
    policy: InstallPolicy,
) -> Result<PreparedMod, String> {
    let previous = match_install_destination(index, incoming, policy)?;
    let target = previous.as_ref().map(|m| m.path.clone()).unwrap_or_else(|| root.join(default_name));
    let replacing = ordinary_dir(&target)?;
    if replacing && previous.is_none() {
        return Err("下载文件与已安装目录同名但无相同 Mod 标识；未覆盖".into());
    }
    let payload = stage.path().join("merged");
    copy_mod_tree(incoming, &payload, 0)?;
    if replacing {
        retain_mod_settings(&target, &payload, 0)?;
    }
    Ok(PreparedMod { stage, payload, target, previous })
}

fn preserve_version(item: &InstalledMod) -> Result<(), String> {
    crate::mod_versions::archive_mod_version(&item.mod_key, &item.version, &item.path).map(|_| ())
}

/// Multiple top-level FOMOD folders are one selection: prepare and archive
/// every target before changing any live directory. Keep the previous trees
/// until the last rename succeeds so that a later failure can undo the rest.
fn commit_managed_mods(
    mods: Vec<PreparedMod>,
    keep_old_version: bool,
    preserve_old: impl FnMut(&InstalledMod) -> Result<(), String>,
) -> Result<Vec<String>, String> {
    commit_managed_mods_guarded(mods, keep_old_version, preserve_old, || Ok(()), |_| Ok(()))
}

// The co-op worker can spend seconds copying payloads and taking snapshots.
// Revalidate permission immediately before publishing, not just when it starts.
// Keep every old tree until the profile has also been durably updated.
fn commit_managed_mods_guarded(
    mut mods: Vec<PreparedMod>,
    keep_old_version: bool,
    mut preserve_old: impl FnMut(&InstalledMod) -> Result<(), String>,
    authorize: impl FnOnce() -> Result<(), String>,
    save_profile: impl FnOnce(&[String]) -> Result<(), String>,
) -> Result<Vec<String>, String> {
    let mut names = Vec::new();
    let mut seen = HashSet::new();
    for item in &mods {
        let name = item.target.file_name().and_then(|n| n.to_str()).ok_or("无法识别文件夹名称")?;
        if !seen.insert(name.to_lowercase()) {
            return Err(format!("多个安装组件指向同一目录，已取消安装: {name}"));
        }
        names.push(name.to_owned());
    }
    if keep_old_version {
        for item in mods.iter().filter_map(|m| m.previous.as_ref()) {
            preserve_old(item).map_err(|e| format!("保存旧版本失败，已取消更新: {e}"))?;
        }
    }
    authorize()?;
    let mut promoted = 0;
    let result = mods.iter_mut().try_for_each(|item| {
        promote_staged_mod(&mut item.stage, &item.payload, &item.target, item.previous.is_some())?;
        promoted += 1;
        Ok::<(), String>(())
    }).and_then(|()| save_profile(&names));
    if let Err(mut error) = result {
        for done in mods[..promoted].iter_mut().rev() {
            let rollback = fs::rename(&done.target, &done.payload).and_then(|_| {
                if done.previous.is_some() {
                    fs::rename(done.stage.path().join("previous"), &done.target)?;
                }
                Ok(())
            });
            if let Err(e) = rollback {
                done.stage.disarm();
                error.push_str(&format!(
                    "；回退 {} 失败: {e}。暂存目录已保留: {}",
                    done.target.display(), done.stage.path().display(),
                ));
            }
        }
        return Err(error);
    }
    Ok(names)
}

fn install_archive_transaction(
    archive: &Path,
    root: &Path,
    policy: InstallPolicy,
    preserve_old: impl FnMut(&InstalledMod) -> Result<(), String>,
) -> Result<String, String> {
    let _lock = MOD_INSTALL_LOCK.lock().map_err(|_| "Mod 安装事务已中断")?;
    let stage = create_install_stage(root)?;
    let extracted = stage.path().join("archive");
    extract_archive_to_dir(archive, &extracted)?;
    let (default_name, incoming) = extracted_payload(archive, &extracted)?;
    let mut index = index_installed_mods(root)?;
    let item = prepare_managed_mod(root, &mut index, stage, &incoming, &default_name, policy)?;
    let mut names = commit_managed_mods(vec![item], policy.keep_old_version, preserve_old)?;
    names.pop().ok_or_else(|| "无法识别文件夹名称".into())
}

/// Install already assembled FOMOD outputs or a collection's bundled folder
/// under the same identity, history and replacement rules as a managed archive.
pub fn install_managed_folders(
    folders: &[(&Path, &str)],
    root: &Path,
    policy: InstallPolicy,
) -> Result<Vec<String>, String> {
    let _lock = MOD_INSTALL_LOCK.lock().map_err(|_| "Mod 安装事务已中断")?;
    fs::create_dir_all(root).map_err(|e| format!("创建 Mod 库失败: {e}"))?;
    ordinary_dir(root)?;
    let dest = root.canonicalize().map_err(|e| format!("读取 Mod 库失败: {e}"))?;
    let mut index = index_installed_mods(root)?;
    let mut mods = Vec::with_capacity(folders.len());
    for &(src, name) in folders {
        let name = name.trim_start_matches('.');
        if name.is_empty() || name.contains(['/', '\\', ':']) || !ordinary_dir(src)? {
            return Err("所选路径不是有效文件夹".into());
        }
        let source = src.canonicalize().map_err(|e| format!("读取 Mod 目录失败: {e}"))?;
        if dest.starts_with(&source) {
            return Err("所选路径不是有效文件夹".into());
        }
        let stage = create_install_stage(root)?;
        mods.push(prepare_managed_mod(root, &mut index, stage, &source, name, policy)?);
    }
    commit_managed_mods(mods, policy.keep_old_version, preserve_version)
}

/// An exact, authorized offer plus the install planner's observed destination.
pub(crate) struct VerifiedCoopFolder<'a> {
    pub source: &'a Path,
    pub name: &'a str,
    pub expected_source: &'a ModFingerprint,
    /// None means the manifest ID was completely absent from the local library.
    pub expected_previous: Option<(&'a Path, &'a ModFingerprint)>,
}

fn require_coop_fingerprint(path: &Path, expected: &ModFingerprint, context: &str) -> Result<(), String> {
    let actual = fingerprint_mod(path).map_err(|err| format!("{context}: {err}"))?;
    if &actual != expected {
        return Err(format!("{context}: the Mod identity or files changed."));
    }
    Ok(())
}

/// Commit room packages only after private staging, explicit authorization,
/// and a current cross-profile ownership check by the caller. Recheck identity,
/// expected presence/absence and the finished stage under the shared install
/// lock. Never hand a stale plan to a fresh, unconstrained destination lookup.
pub(crate) fn install_verified_coop_folders(
    folders: &[VerifiedCoopFolder<'_>],
    root: &Path,
) -> Result<Vec<String>, String> {
    install_verified_coop_folders_guarded(folders, root, || Ok(()), || Ok(()), |_| Ok(()))
}

pub(crate) fn install_verified_coop_folders_guarded(
    folders: &[VerifiedCoopFolder<'_>],
    root: &Path,
    check_cancel: impl Fn() -> Result<(), String>,
    authorize: impl FnOnce() -> Result<(), String>,
    save_profile: impl FnOnce(&[String]) -> Result<(), String>,
) -> Result<Vec<String>, String> {
    let _lock = MOD_INSTALL_LOCK.lock().map_err(|_| "Mod installation was interrupted.")?;
    check_cancel()?;
    fs::create_dir_all(root).map_err(|err| format!("Could not create the Mod library: {err}"))?;
    if !ordinary_dir(root)? {
        return Err("The Mod library does not exist.".into());
    }
    let root = root.canonicalize().map_err(|err| format!("Could not resolve the Mod library: {err}"))?;
    let mut index = index_installed_mods(&root)?;
    let mut names = std::collections::HashMap::<_, usize>::new();
    for entry in fs::read_dir(&root).map_err(|err| format!("Could not read the Mod library: {err}"))? {
        let entry = entry.map_err(|err| format!("Could not read a Mod library entry: {err}"))?;
        *names.entry(entry.file_name().to_string_lossy().to_lowercase()).or_default() += 1;
    }
    let mut prepared = Vec::with_capacity(folders.len());
    let mut previous_fingerprints = std::collections::HashMap::new();
    for request in folders {
        check_cancel()?;
        if crate::coop_sync::canonical_mod_id(request.name).as_deref() != Some(request.name)
            || request.name != request.expected_source.unique_id
            || !ordinary_dir(request.source)?
        {
            return Err("The room Mod has an invalid source or destination name.".into());
        }
        let source = request.source.canonicalize().map_err(|err| format!("Could not resolve the room Mod: {err}"))?;
        if root.starts_with(&source) || source.starts_with(&root) {
            return Err("The room staging folder must be private and outside the Mod library.".into());
        }
        require_coop_fingerprint(&source, request.expected_source, "Unable to verify the room Mod")?;
        let previous = match_install_destination(&mut index, &source, InstallPolicy::new(None, true))?;
        let target = match (previous.as_ref(), request.expected_previous) {
            (None, None) => {
                if names.contains_key(request.name) {
                    return Err("A local folder already uses this Mod's destination name.".into());
                }
                root.join(request.name)
            }
            (Some(found), Some((expected_path, expected_fingerprint))) => {
                if expected_fingerprint.unique_id != request.expected_source.unique_id
                    || !ordinary_dir(expected_path)?
                    || expected_path.canonicalize().map_err(|err| format!("Could not resolve the existing Mod: {err}"))?
                        != found.path.canonicalize().map_err(|err| format!("Could not resolve the target Mod: {err}"))?
                    || !found.path.file_name().is_some_and(|name| names.get(&name.to_string_lossy().to_lowercase()) == Some(&1))
                {
                    return Err("The previously approved Mod destination changed.".into());
                }
                require_coop_fingerprint(&found.path, expected_fingerprint, "Unable to verify the previously approved Mod")?;
                previous_fingerprints.insert(found.path.clone(), expected_fingerprint);
                found.path.clone()
            }
            _ => return Err("The Mod library changed during room preparation; nothing was overwritten.".into()),
        };
        check_cancel()?;
        let stage = create_install_stage(&root)?;
        let payload = stage.path().join("merged");
        copy_mod_tree(&source, &payload, 0)?;
        if previous.is_some() {
            retain_mod_settings(&target, &payload, 0)?;
        }
        require_coop_fingerprint(&payload, request.expected_source, "Unable to verify the final staged Mod")?;
        prepared.push(PreparedMod { stage, payload, target, previous });
    }

    commit_managed_mods_guarded(prepared, true, |item| {
        // Preserve the exact label, but reserve a distinct restore point even
        // when an existing snapshot has that label or equal transferable bytes.
        check_cancel()?;
        let expected = previous_fingerprints.get(&item.path).ok_or("No verified previous Mod found.")?;
        require_coop_fingerprint(&item.path, expected, "Unable to verify the Mod before taking its recovery snapshot")?;
        crate::mod_versions::archive_mod_version_unique(&item.mod_key, &item.version, &item.path).map(|_| ())
    }, authorize, save_profile)
}

pub fn install_folder_with_history(src_dir: &Path, mods_dir: &Path, keep_old: bool) -> Result<String, String> {
    if !src_dir.is_dir() {
        return Err("所选路径不是有效文件夹".into());
    }
    let folder_name = src_dir
        .file_name()
        .and_then(|s| s.to_str())
        .map(|s| s.trim_start_matches('.'))
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "无法识别文件夹名称".to_string())?;
    install_folder_as(src_dir, mods_dir, folder_name, keep_old, |_| Ok(()))
}

/// Named embedded bundles use the same fresh staging and rollback as manual installs.
/// Validate the staged files before merging any previous settings or replacing a live mod.
pub(crate) fn install_folder_as(
    src_dir: &Path,
    mods_dir: &Path,
    folder_name: &str,
    keep_old: bool,
    validate: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<String, String> {
    if Path::new(folder_name).file_name() != Some(std::ffi::OsStr::new(folder_name)) {
        return Err("无法识别文件夹名称".into());
    }
    let _lock = MOD_INSTALL_LOCK.lock().map_err(|_| "Mod 安装事务已中断")?;
    if !ordinary_dir(src_dir)? {
        return Err("所选路径不是有效文件夹".into());
    }
    let source = src_dir.canonicalize().map_err(|e| format!("读取 Mod 目录失败: {e}"))?;
    fs::create_dir_all(mods_dir).map_err(|e| format!("创建 Mod 库失败: {e}"))?;
    ordinary_dir(mods_dir)?;
    let root = mods_dir.canonicalize().map_err(|e| format!("读取目标目录失败 {}: {e}", mods_dir.display()))?;
    let dst = root.join(folder_name);
    let replacing = ordinary_dir(&dst)?;
    if replacing {
        let existing = dst.canonicalize().map_err(|e| format!("读取目标目录失败 {}: {e}", dst.display()))?;
        if source == existing {
            validate(&source)?;
            return Ok(folder_name.to_string());
        }
    }
    // Staging inside the source would recursively copy the stage into itself.
    if root.starts_with(&source) {
        return Err("所选路径不是有效文件夹".into());
    }
    let mut stage_guard = create_install_stage(&root)?;
    let payload = stage_guard.path().join("folder");
    copy_mod_tree(&source, &payload, 0)?;
    validate(&payload)?;
    if replacing {
        retain_mod_settings(&dst, &payload, 0)?;
        if keep_old {
            let mut manifests = Vec::new();
            collect_manifests(&dst, 0, &mut manifests);
            manifests.sort_by_key(|(p, _)| (p.components().count(), p.clone()));
            let manifest = manifests.first().map(|(_, m)| m);
            let key = manifest.and_then(|m| m.unique_id.as_deref()).unwrap_or(folder_name);
            let version = format_version(manifest.and_then(|m| m.version.as_ref()));
            crate::mod_versions::archive_mod_version(key, &version, &dst)?;
        }
    }
    promote_staged_mod(&mut stage_guard, &payload, &dst, replacing)?;
    Ok(folder_name.to_string())
}


pub fn scan_library_mods(library_dir: &Path, enabled_dirs: &[String]) -> Vec<ModEntry> {
    let mut mods = scan_mods(library_dir);
    let enabled_lower: HashSet<String> = enabled_dirs.iter().map(|s| s.to_lowercase()).collect();
    for m in &mut mods {
        m.enabled = enabled_lower.contains(&m.dir_name.to_lowercase());
    }
    recompute_missing_deps(&mut mods);
    mods
}

pub fn import_existing_game_mods_to_library(
    game_mods_dir: &Path,
    library_dir: &Path,
) -> Result<Vec<(String, bool)>, String> {
    let Ok(entries) = fs::read_dir(game_mods_dir) else {
        return Ok(Vec::new());
    };
    fs::create_dir_all(library_dir).map_err(|e| format!("创建中央库失败: {e}"))?;
    let mut imported = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let raw_name = entry.file_name().to_string_lossy().into_owned();
        if raw_name == ".DS_Store" || raw_name == "__MACOSX" {
            continue;
        }
        let was_enabled = !raw_name.starts_with('.');
        let clean_name = raw_name.trim_start_matches('.').to_string();
        if clean_name.is_empty() {
            continue;
        }
        let dst = library_dir.join(&clean_name);
        if !dst.exists() {
            crate::util::copy_dir_recursive(&path, &dst).map_err(|e| format!("收纳「{clean_name}」失败: {e}"))?;
        }
        imported.push((clean_name, was_enabled));
    }
    Ok(imported)
}


#[derive(Debug, Clone)]
pub struct ModConflict {
    pub mod_a: String,
    pub mod_b: String,
    pub target: String,
    pub kind: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DepNodeState {
    Enabled,
    DisabledInLibrary,
    Missing,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct DepChainNode {
    pub id_or_name: String,
    pub dir_name: Option<String>,
    pub state: DepNodeState,
    pub depth: usize,
}

#[derive(Debug, Clone, Default)]
pub struct DependencyChain {
    pub upstream: Vec<DepChainNode>,
    pub downstream: Vec<String>,
}

pub fn detect_mod_conflicts(mods: &[ModEntry]) -> Vec<ModConflict> {
    use std::collections::HashMap;
    let mut conflicts = Vec::new();
    let mut uid_owners: HashMap<String, String> = HashMap::new();
    let mut target_owners: HashMap<String, String> = HashMap::new();

    for m in mods.iter().filter(|m| m.enabled) {
        // 1. Duplicate UniqueID collision
        for uid in &m.unique_ids {
            let low = uid.to_lowercase();
            if let Some(prev) = uid_owners.get(&low) {
                if prev != &m.name {
                    conflicts.push(ModConflict {
                        mod_a: prev.clone(),
                        mod_b: m.name.clone(),
                        target: uid.clone(),
                        kind: "重复 UniqueID 排斥".into(),
                    });
                }
            } else {
                uid_owners.insert(low, m.name.clone());
            }
        }

        if conflicts.len() >= 500 {
            break;
        }
        // 2. Content Patcher content.json Target collision (OOM-safe for massive multi-MB expansion collections)
        let cp_path = m.path.join("content.json");
        if cp_path.is_file() {
            let file_len = cp_path.metadata().map(|md| md.len()).unwrap_or(0);
            let mut seen_in_mod = HashSet::new();
            let mut extracted_targets: Vec<String> = Vec::new();
            if file_len > 0 && file_len <= 4 * 1024 * 1024 {
                if let Ok(raw) = fs::read_to_string(&cp_path) {
                    let trimmed = raw.trim_start_matches('\u{feff}');
                    if let Ok(val) = json5::from_str::<serde_json::Value>(trimmed) {
                        if let Some(changes) = val.get("Changes").and_then(|c| c.as_array()) {
                            for ch in changes {
                                let action = ch
                                    .get("Action")
                                    .and_then(|a| a.as_str())
                                    .unwrap_or("")
                                    .to_lowercase();
                                if action != "load" && action != "editimage" && action != "editmap" {
                                    continue;
                                }
                                if let Some(target) = ch.get("Target").and_then(|t| t.as_str()) {
                                    extracted_targets.push(target.trim().to_string());
                                }
                            }
                        }
                    }
                }
            } else if file_len > 4 * 1024 * 1024 {
                // Fast streaming line scan for giant >4MB expansion content.json without building huge DOM
                if let Ok(file) = fs::File::open(&cp_path) {
                    use std::io::{BufRead, BufReader};
                    for line in BufReader::new(file).lines().map_while(Result::ok) {
                        if let Some(pos) = line.find("\"Target\"") {
                            if let Some(colon) = line[pos..].find(':') {
                                let rest = line[pos + colon + 1..].trim();
                                if let Some(after_q) = rest.strip_prefix('"') {
                                    if let Some(end_q) = after_q.find('"') {
                                        extracted_targets.push(after_q[..end_q].trim().to_string());
                                    }
                                }
                            }
                        }
                    }
                }
            }

            for target in extracted_targets {
                let norm = target.to_lowercase();
                if norm.is_empty() || !seen_in_mod.insert(norm.clone()) {
                    continue;
                }
                if let Some(prev) = target_owners.get(&norm) {
                    if prev != &m.name && conflicts.len() < 500 {
                        conflicts.push(ModConflict {
                            mod_a: prev.clone(),
                            mod_b: m.name.clone(),
                            target,
                            kind: "资源覆写排斥 (Content Patcher)".into(),
                        });
                    }
                } else {
                    target_owners.insert(norm, m.name.clone());
                }
            }
        }
    }
    conflicts
}

pub fn build_dependency_chain(mods: &[ModEntry], target_dir_name: &str) -> DependencyChain {
    let Some(target) = mods.iter().find(|m| m.dir_name == target_dir_name) else {
        return DependencyChain::default();
    };

    let mut upstream = Vec::new();
    let mut visited = HashSet::new();
    visited.insert(target.dir_name.to_lowercase());

    fn walk_up(
        mods: &[ModEntry],
        deps: &[String],
        depth: usize,
        visited: &mut HashSet<String>,
        out: &mut Vec<DepChainNode>,
    ) {
        if depth > 6 {
            return;
        }
        for dep in deps {
            let low = dep.to_lowercase();
            if !visited.insert(low.clone()) {
                continue;
            }
            if let Some(found) = mods
                .iter()
                .find(|m| m.unique_ids.iter().any(|u| u.to_lowercase() == low))
            {
                let state = if found.enabled {
                    DepNodeState::Enabled
                } else {
                    DepNodeState::DisabledInLibrary
                };
                out.push(DepChainNode {
                    id_or_name: format!("{} ({dep})", found.name),
                    dir_name: Some(found.dir_name.clone()),
                    state,
                    depth,
                });
                walk_up(mods, &found.required_deps, depth + 1, visited, out);
            } else {
                out.push(DepChainNode {
                    id_or_name: dep.clone(),
                    dir_name: None,
                    state: DepNodeState::Missing,
                    depth,
                });
            }
        }
    }

    walk_up(mods, &target.required_deps, 0, &mut visited, &mut upstream);

    let target_ids: HashSet<String> = target
        .unique_ids
        .iter()
        .map(|s| s.to_lowercase())
        .collect();
    let downstream: Vec<String> = mods
        .iter()
        .filter(|m| {
            m.dir_name != target.dir_name
                && m.required_deps
                    .iter()
                    .any(|d| target_ids.contains(&d.to_lowercase()))
        })
        .map(|m| m.name.clone())
        .collect();

    DependencyChain {
        upstream,
        downstream,
    }
}

pub fn is_supported_archive(path: &Path) -> bool {
    let lower = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    lower.ends_with(".zip")
        || lower.ends_with(".7z")
        || lower.ends_with(".rar")
        || lower.ends_with(".tar.gz")
        || lower.ends_with(".tgz")
        || lower.ends_with(".tar.xz")
        || lower.ends_with(".tar")
}

#[derive(Debug, Clone)]
pub enum ArchiveInstallOutcome {
    Installed(Vec<String>),
    NeedsFomod {
        temp_extract_dir: PathBuf,
        content_root: PathBuf,
        fomod_xml: PathBuf,
        fallback_name: String,
    },
}

/// Extract any supported archive (.zip / .7z / .rar / .tar.*) into `dst_dir`.
pub fn extract_archive_to_dir(archive_path: &Path, dst_dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dst_dir).map_err(|e| format!("创建解压目录失败: {e}"))?;
    let lower = archive_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if lower.ends_with(".zip") {
        let file = File::open(archive_path).map_err(|e| format!("无法打开压缩包: {e}"))?;
        let mut archive = ZipArchive::new(file).map_err(|e| format!("无效的 ZIP 文件: {e}"))?;
        for i in 0..archive.len() {
            let mut f = archive.by_index(i).map_err(|e| format!("读取条目失败: {e}"))?;
            let rel = f.enclosed_name().ok_or("压缩包包含无效路径")?;
            if !rel.components().all(|c| {
                matches!(c, Component::Normal(seg) if !seg.to_string_lossy().contains(':'))
            }) || rel.as_os_str().is_empty()
                || f.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000)
            {
                return Err("压缩包包含不支持的文件条目".into());
            }
            if let Some(Component::Normal(first)) = rel.components().next() {
                let s = first.to_string_lossy();
                if s == "__MACOSX" || s == ".DS_Store" {
                    continue;
                }
            }
            let out_path = dst_dir.join(&rel);
            if f.is_dir() {
                fs::create_dir_all(&out_path).map_err(|e| format!("创建目录失败: {e}"))?;
            } else {
                if let Some(parent) = out_path.parent() {
                    fs::create_dir_all(parent).map_err(|e| format!("创建父目录失败: {e}"))?;
                }
                let mut out_file = File::create(&out_path).map_err(|e| format!("写入文件失败: {e}"))?;
                io::copy(&mut f, &mut out_file).map_err(|e| format!("解压失败: {e}"))?;
            }
        }
        return Ok(());
    }
    let ok = try_extract_external(archive_path, dst_dir)?;
    if !ok {
        return Err("解压失败：请确认系统已安装 7z / bsdtar / unar（macOS 可执行 brew install p7zip unar）".into());
    }
    Ok(())
}

/// Extract archive and check for `fomod/ModuleConfig.xml`; if FOMOD is present, returns `NeedsFomod`
/// so the caller can either apply collection presets or open the interactive FOMOD wizard.
fn zip_has_fomod_manifest(archive_path: &Path) -> Option<bool> {
    let lower = archive_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !lower.ends_with(".zip") {
        return None;
    }
    let file = fs::File::open(archive_path).ok()?;
    let archive = zip::ZipArchive::new(file).ok()?;
    for name in archive.file_names() {
        let norm = name.replace('\\', "/").to_ascii_lowercase();
        if norm.ends_with("/fomod/moduleconfig.xml") || norm == "fomod/moduleconfig.xml" {
            return Some(true);
        }
    }
    Some(false)
}

pub fn install_archive_or_prepare_fomod(
    archive_path: &Path,
    dst_root: &Path,
    policy: InstallPolicy,
) -> Result<ArchiveInstallOutcome, String> {
    if zip_has_fomod_manifest(archive_path) == Some(false) {
        let installed = install_archive_transaction(archive_path, dst_root, policy, preserve_version)?;
        return Ok(ArchiveInstallOutcome::Installed(vec![installed]));
    }
    let tmp_dir = crate::util::unique_temp_path("junimobox_fomod_chk", "");
    let mut tmp_guard = crate::util::TempPathGuard::new(tmp_dir.clone());
    extract_archive_to_dir(archive_path, &tmp_dir)?;

    let fallback_name = archive_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("ImportedMod")
        .trim_end_matches(".tar")
        .trim_start_matches('.')
        .to_string();

    if let Some((content_root, fomod_xml)) = crate::fomod::detect_fomod_root(&tmp_dir) {
        tmp_guard.disarm();
        return Ok(ArchiveInstallOutcome::NeedsFomod {
            temp_extract_dir: tmp_dir,
            content_root,
            fomod_xml,
            fallback_name,
        });
    }

    drop(tmp_guard);
    let installed = install_archive_transaction(archive_path, dst_root, policy, preserve_version)?;
    Ok(ArchiveInstallOutcome::Installed(vec![installed]))
}

/// Multi-format archive installer: native Rust zip + system bsdtar/7z/unar/unrar.
pub fn install_managed_archive(
    archive_path: &Path,
    dst_root: &Path,
    nexus_id: Option<u64>,
    keep_old_version: bool,
    is_update: bool,
) -> Result<String, String> {
    install_archive_transaction(
        archive_path, dst_root,
        InstallPolicy { nexus_id, keep_old_version, is_update },
        preserve_version,
    )
}

fn try_extract_external(archive_path: &Path, dst: &Path) -> Result<bool, String> {
    use std::process::Command;
    // 1. bsdtar / tar (macOS ships with libarchive bsdtar supporting .7z, .tar.gz, .zip, and some .rar)
    for bin in ["bsdtar", "tar"] {
        if let Ok(st) = Command::new(bin)
            .arg("-xf")
            .arg(archive_path)
            .arg("-C")
            .arg(dst)
            .status()
        {
            if st.success() {
                return Ok(true);
            }
        }
    }
    // 2. 7z / 7zz
    for bin in ["7z", "7zz"] {
        if let Ok(st) = Command::new(bin)
            .arg("x")
            .arg("-y")
            .arg(format!("-o{}", dst.display()))
            .arg(archive_path)
            .status()
        {
            if st.success() {
                return Ok(true);
            }
        }
    }
    // 3. unar (handles .rar / .7z cleanly on macOS)
    if let Ok(st) = Command::new("unar")
        .args(["-quiet", "-force-overwrite", "-output-directory"])
        .arg(dst)
        .arg(archive_path)
        .status()
    {
        if st.success() {
            return Ok(true);
        }
    }
    // 4. unrar
    if let Ok(st) = Command::new("unrar")
        .args(["x", "-o+"])
        .arg(archive_path)
        .arg(dst)
        .status()
    {
        if st.success() {
            return Ok(true);
        }
    }
    Ok(false)
}

pub fn detect_all_games() -> Vec<(String, PathBuf, crate::config::GameKind)> {
    use crate::config::GameKind;
    let mut found = Vec::new();
    let mut seen = HashSet::new();
    let mut push_if_valid = |name: String, dir: PathBuf, kind: GameKind| {
        if (detect_smapi_binary(&dir).is_some()
            || dir.join("Stardew Valley.exe").is_file()
            || dir.join("Stardew Valley").is_file()
            || dir.join("StardewValley").is_file()
            || dir.join("Mods").is_dir())
            && seen.insert(dir.clone())
        {
            found.push((name, dir, kind));
        }
    };

    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        push_if_valid(
            "本机 Steam 星露谷".into(),
            home.join("Library/Application Support/Steam/steamapps/common/Stardew Valley/Contents/MacOS"),
            GameKind::Steam,
        );
        push_if_valid(
            "Linux Steam 星露谷".into(),
            home.join(".local/share/Steam/steamapps/common/Stardew Valley"),
            GameKind::Steam,
        );
    }
    push_if_valid(
        "Applications 独立版星露谷".into(),
        PathBuf::from("/Applications/Stardew Valley.app/Contents/MacOS"),
        GameKind::Standalone,
    );

    if let Ok(entries) = fs::read_dir("/Volumes") {
        for entry in entries.flatten() {
            let vol = entry.path();
            let vol_name = entry.file_name().to_string_lossy().into_owned();
            push_if_valid(
                format!("外置盘 {vol_name} (Steam)"),
                vol.join("SteamLibrary/steamapps/common/Stardew Valley/Contents/MacOS"),
                GameKind::Steam,
            );
            push_if_valid(
                format!("外置盘 {vol_name} (Steam)"),
                vol.join("Steam/steamapps/common/Stardew Valley/Contents/MacOS"),
                GameKind::Steam,
            );
            push_if_valid(
                format!("外置盘 {vol_name} (独立版)"),
                vol.join("Stardew Valley.app/Contents/MacOS"),
                GameKind::Standalone,
            );
        }
    }
    found
}


fn classify_mod(name: &str, desc: &str, path: &Path, deps: &[String]) -> ModCategory {
    let text = format!("{} {}", name.to_lowercase(), desc.to_lowercase());
    if text.contains("framework")
        || text.contains("content patcher")
        || text.contains("spacecore")
        || text.contains("farm type manager")
        || text.contains("alternative textures")
        || text.contains("fashion sense")
        || text.contains("custom companions")
        || text.contains("mapping extensions")
        || text.contains("extra properties")
        || text.contains("extra map layers")
        || text.contains("json assets")
        || text.contains("expanded preconditions")
        || text.contains("generic mod config")
        || text.contains("item extensions")
        || text.contains("calcifer")
        || text.contains("custom npc exclusions")
        || text.contains("error handler")
        || text.contains("api")
        || text.contains("前置")
        || text.contains("框架")
    {
        return ModCategory::Framework;
    }
    if text.contains("expanded")
        || text.contains("ridgeside")
        || text.contains("east scarp")
        || text.contains("npc")
        || text.contains("village")
        || text.contains("quest")
        || text.contains("扩展")
        || text.contains("剧情")
    {
        return ModCategory::Expansion;
    }
    if path.join("content.json").is_file()
        || text.contains("portrait")
        || text.contains("recolor")
        || text.contains("texture")
        || text.contains("sprite")
        || text.contains("hair")
        || text.contains("clothes")
        || text.contains("美化")
        || text.contains("皮肤")
        || text.contains("头像")
        || deps.iter().any(|d| d.to_lowercase().contains("fashion") || d.to_lowercase().contains("alternative"))
    {
        return ModCategory::Visual;
    }
    if text.contains("lookup")
        || text.contains("cheat")
        || text.contains("automate")
        || text.contains("tractor")
        || text.contains("ui info")
        || text.contains("chest")
        || text.contains("speed")
        || text.contains("便利")
        || text.contains("辅助")
    {
        return ModCategory::Utility;
    }
    ModCategory::Other
}

fn is_framework_mod_id(uid: &str) -> bool {
    let low = uid.to_ascii_lowercase();
    matches!(
        low.as_str(),
        "pathoschild.contentpatcher"
            | "spacechase0.jsonassets"
            | "spacechase0.spacecore"
            | "spacechase0.genericmodconfigmenu"
            | "spacechase0.customnpcfixes"
            | "esca.farmtypemanager"
            | "peacefulend.alternativetextures"
            | "peacefulend.fashionSense"
            | "peacefulend.fashionsense"
            | "platonymous.tmxloader"
            | "cherry.shoptileframework"
            | "bcmpinc.stardewhack"
            | "pathoschild.centralstation"
            | "leclair.bettercrafting"
            | "aedenthorn.customfixeddialogue"
            | "mushymato.machineprogression"
            | "kdau.publicaccessTV"
            | "kdau.publicaccesstv"
    )
}

fn is_translation_mod(m: &ModEntry) -> bool {
    let text = format!("{} {}", m.name.to_lowercase(), m.dir_name.to_lowercase());
    text.contains("汉化")
        || text.contains("中文")
        || text.contains("简中")
        || text.contains("繁中")
        || text.contains("chinese")
        || text.contains("translation")
        || text.contains("zh-cn")
        || text.contains("zh_cn")
        || text.contains("zh-tw")
        || text.contains("zh_tw")
        || text.contains("[cn]")
        || text.contains("(cn)")
        || text.contains("chs")
        || text.contains("i18n")
}

/// Merges standalone Chinese translation packs into their target parent Mod so they appear as clean sub-badges.
fn normalize_mod_match_key(raw: &str) -> String {
    let mut s = raw.to_lowercase();
    for noise in [
        "[cp]", "[ja]", "[ftm]", "[at]", "[fs]", "[i18n]", "chinese translation", "simplified chinese",
        "traditional chinese", "zh-cn", "zh_cn", "zh-tw", "zh_tw", "chinese", "translation",
        "简体中文", "繁体中文", "中文汉化", "汉化包", "中文版", "汉化", "中文", "简中", "繁中", "翻译", "i18n", "chs", "cht",
    ] {
        s = s.replace(noise, " ");
    }
    let has_sve = s.split(|c: char| !c.is_alphanumeric()).any(|w| w == "sve");
    if has_sve {
        s.push_str(" stardew valley expanded");
    }
    let has_rsv = s.split(|c: char| !c.is_alphanumeric()).any(|w| w == "rsv");
    if has_rsv {
        s.push_str(" ridgeside village");
    }
    s.chars()
        .filter(|c| c.is_alphanumeric() || ('\u{4e00}'..='\u{9fff}').contains(c))
        .collect()
}

fn merge_translation_mods(mods: &mut Vec<ModEntry>) {
    let mut to_remove = HashSet::new();
    let mut attachments: Vec<(usize, AttachedTranslation)> = Vec::new();
    let mut unmatched_indices: Vec<usize> = Vec::new();

    for (idx, m) in mods.iter().enumerate() {
        if !is_translation_mod(m) {
            continue;
        }
        let tr_norm = normalize_mod_match_key(&format!("{} {}", m.name, m.dir_name));

        // 1) Prefer non-framework UniqueID dependency match (prevents [CP] translation packs from attaching to ContentPatcher!)
        let parent_idx = mods
            .iter()
            .enumerate()
            .find(|(j, cand)| {
                if *j == idx || is_translation_mod(cand) {
                    return false;
                }
                m.required_deps.iter().any(|dep| {
                    !is_framework_mod_id(dep)
                        && cand
                            .unique_ids
                            .iter()
                            .any(|uid| uid.eq_ignore_ascii_case(dep))
                })
            })
            // 2) Fallback: normalized name / dir_name match (handles SVE/RSV abbreviations and Chinese-only folder names)
            .or_else(|| {
                mods.iter().enumerate().find(|(j, cand)| {
                    if *j == idx || is_translation_mod(cand) {
                        return false;
                    }
                    if cand.unique_ids.iter().all(|u| is_framework_mod_id(u)) && !cand.unique_ids.is_empty() {
                        return false;
                    }
                    let cand_norm = normalize_mod_match_key(&cand.name);
                    let cand_dir_norm = normalize_mod_match_key(&cand.dir_name);
                    let cand_low = cand.name.to_lowercase();
                    let tr_low = format!("{} {}", m.name.to_lowercase(), m.dir_name.to_lowercase());
                    (cand_low.len() >= 4 && tr_low.contains(&cand_low))
                        || (cand_norm.len() >= 4 && !tr_norm.is_empty() && (tr_norm.contains(&cand_norm) || cand_norm.contains(&tr_norm)))
                        || (cand_dir_norm.len() >= 4 && !tr_norm.is_empty() && (tr_norm.contains(&cand_dir_norm) || cand_dir_norm.contains(&tr_norm)))
                })
            })
            .map(|(j, _)| j);

        if let Some(p_idx) = parent_idx {
            let mut targets = m.required_deps.iter().filter(|id| !is_framework_mod_id(id));
            let verified_target = m.unique_ids.len() == 1 && targets.next().is_some_and(|id| {
                !id.trim().is_empty() && targets.next().is_none()
                    && mods[p_idx].unique_ids.iter().any(|owner| owner.eq_ignore_ascii_case(id))
                    && mods.iter().flat_map(|candidate| &candidate.unique_ids)
                        .filter(|owner| owner.eq_ignore_ascii_case(id)).take(2).count() == 1
            });
            attachments.push((
                p_idx,
                AttachedTranslation {
                    verified_target,
                    dir_name: m.dir_name.clone(),
                    name: m.name.clone(),
                },
            ));
            to_remove.insert(idx);
        } else {
            unmatched_indices.push(idx);
        }
    }

    for u_idx in unmatched_indices {
        mods[u_idx].is_unmatched_translation = true;
    }
    for (p_idx, tr) in attachments {
        mods[p_idx].translations.push(tr.name.clone());
        mods[p_idx].attached_translations.push(tr);
    }
    let mut i = 0usize;
    mods.retain(|_| {
        let keep = !to_remove.contains(&i);
        i += 1;
        keep
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive_fixture(path: &Path, files: &[(&str, &str)]) {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (filename, data) in files {
            zip.start_file(*filename, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    fn co_op_mod_fixture(dir: &Path, id: &str, content: &str) -> ModFingerprint {
        fs::create_dir_all(dir).unwrap();
        fs::write(dir.join("manifest.json"), format!(r#"{{"UniqueID":"{id}","Version":"1.0"}}"#)).unwrap();
        fs::write(dir.join("asset.txt"), content).unwrap();
        fingerprint_mod(dir).unwrap()
    }

    #[test]
    fn room_install_wont_replace_a_mod_that_appeared_after_a_missing_plan() {
        let base = crate::util::unique_temp_path("junimobox-coop-verified", "");
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let incoming = base.join("incoming");
        let library = base.join("library");
        let existing = library.join("User-Chosen-Folder");
        let offer = co_op_mod_fixture(&incoming, "Example.Mod", "incoming room Mod");
        let request = VerifiedCoopFolder {
            source: &incoming, name: &offer.unique_id, expected_source: &offer, expected_previous: None,
        };
        // Another installer downloaded the expected ID under a different
        // folder name between discovery and activation.
        co_op_mod_fixture(&existing, "Example.Mod", "keep existing Mod");
        let error = install_verified_coop_folders(&[request], &library).unwrap_err();
        assert!(error.contains("changed during room preparation"), "{error}");
        assert_eq!(fs::read_to_string(existing.join("asset.txt")).unwrap(), "keep existing Mod");
        assert_eq!(fs::read_dir(&library).unwrap().count(), 1);
    }

    #[test]
    fn room_install_wont_replace_a_relocated_or_changed_existing_mod() {
        let base = crate::util::unique_temp_path("junimobox-coop-stale", "");
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let incoming = base.join("incoming");
        let library = base.join("library");
        let previous = library.join("Initially-Approved");
        let moved = library.join("Moved");
        let offer = co_op_mod_fixture(&incoming, "Example.Mod", "incoming room Mod");
        let existing = co_op_mod_fixture(&previous, "Example.Mod", "approved local Mod");
        let package = || VerifiedCoopFolder {
            source: &incoming, name: &offer.unique_id, expected_source: &offer,
            expected_previous: Some((&previous, &existing)),
        };
        fs::rename(&previous, &moved).unwrap();
        assert!(install_verified_coop_folders(&[package()], &library).unwrap_err().contains("destination changed"));
        fs::rename(&moved, &previous).unwrap();
        fs::write(previous.join("asset.txt"), "new local edits").unwrap();
        assert!(install_verified_coop_folders(&[package()], &library).unwrap_err().contains("identity or files changed"));
        assert_eq!(fs::read_to_string(previous.join("asset.txt")).unwrap(), "new local edits");
    }

    #[test]
    fn room_install_refuses_when_retaining_local_settings_changes_the_verified_payload() {
        let base = crate::util::unique_temp_path("junimobox-coop-stage-mismatch", "");
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let library = base.join("library");
        let existing = library.join("My Mod");
        let incoming = base.join("incoming");
        let offer = co_op_mod_fixture(&incoming, "Example.Mod", "expected room content");
        co_op_mod_fixture(&existing, "Example.Mod", "local content");
        // The shared installer considers *.cfg user settings, but this path
        // isn't excluded from the room's transferable fingerprint.
        fs::write(existing.join("local.cfg"), "must be kept").unwrap();
        let before = fingerprint_mod(&existing).unwrap();
        let request = VerifiedCoopFolder {
            source: &incoming, name: &offer.unique_id, expected_source: &offer,
            expected_previous: Some((&existing, &before)),
        };
        let error = install_verified_coop_folders(&[request], &library).unwrap_err();
        assert!(error.contains("final staged Mod"), "{error}");
        assert_eq!(fingerprint_mod(&existing).unwrap(), before);
        assert_eq!(fs::read_to_string(existing.join("local.cfg")).unwrap(), "must be kept");
        assert_eq!(fs::read_dir(&library).unwrap().count(), 1);
    }

    #[test]
    fn room_install_enforces_batch_source_and_staged_fingerprints() {
        let base = crate::util::unique_temp_path("junimobox-coop-hash", "");
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let library = base.join("library");
        let first = base.join("first");
        let second = base.join("second");
        let staged = base.join("staged");
        let a = co_op_mod_fixture(&first, "Example.First", "first trusted bytes");
        let b = co_op_mod_fixture(&second, "Example.Second", "second trusted bytes");
        fn make<'a>(source: &'a Path, fp: &'a ModFingerprint) -> VerifiedCoopFolder<'a> {
            VerifiedCoopFolder { source, name: &fp.unique_id, expected_source: fp, expected_previous: None }
        }
        copy_mod_tree(&second, &staged, 0).unwrap();
        fs::write(staged.join("asset.txt"), "modified after staging").unwrap();
        assert!(require_coop_fingerprint(&staged, &b, "Unable to verify the final staged Mod").is_err());

        fs::write(second.join("asset.txt"), "modified before installation").unwrap();
        let packages = [make(&first, &a), make(&second, &b)];
        let error = install_verified_coop_folders(&packages, &library).unwrap_err();
        assert!(error.contains("verify the room Mod"), "{error}");
        assert_eq!(fs::read_dir(&library).unwrap().count(), 0);
        assert_eq!(install_verified_coop_folders(&packages[..1], &library).unwrap(), ["example.first"]);
        assert_eq!(fingerprint_mod(&library.join("example.first")).unwrap(), a);
    }

    #[test]
    fn zip_install_leaves_previous_tree_on_overlapping_file_and_directory() {
        let base = crate::util::unique_temp_path("junimobox_zip_rollback", "");
        fs::create_dir(&base).unwrap();
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let library = base.join("library");
        let installed = library.join("ExampleMod");
        fs::create_dir_all(installed.join("Assets")).unwrap();
        fs::write(installed.join("Assets/retained.txt"), "local data").unwrap();
        fs::write(installed.join("manifest.json"), r#"{"Name":"Example","Version":"1.0","UniqueID":"example.Mod"}"#).unwrap();

        // The archive itself has a file/directory collision. Managed installs
        // no longer overlay stale files from the old installation.
        let zip = base.join("new.zip");
        archive_fixture(&zip, &[
            ("ExampleMod/manifest.json", r#"{"Name":"Example","Version":"2.0","UniqueID":"example.Mod"}"#),
            ("ExampleMod/Assets/new.txt", "new data"),
            ("ExampleMod/Assets", "a normal text file"),
        ]);
        assert!(install_managed_archive(&zip, &library, None, false, false).is_err());
        assert_eq!(fs::read_to_string(installed.join("Assets/retained.txt")).unwrap(), "local data");
        assert_eq!(format_version(parse_manifest(&installed.join("manifest.json")).unwrap().version.as_ref()), "1.0");
        assert_eq!(fs::read_dir(&library).unwrap().count(), 1);
    }

    #[test]
    fn nexus_update_matches_manifest_archives_before_replacing_and_keeps_local_data() {
        let base = crate::util::unique_temp_path("junimobox_nexus_stage", "");
        fs::create_dir(&base).unwrap();
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let library = base.join("library");
        let installed = library.join("MyRenamedMod");
        fs::create_dir_all(&installed).unwrap();
        fs::write(installed.join("config.json"), "{local:true}").unwrap();
        fs::write(installed.join("manifest.json"), r#"{"Name":"Example","Version":"1.0","UniqueID":"example.Mod","UpdateKeys":["Nexus:42"]}"#).unwrap();

        let zip = base.join("new-version.zip");
        archive_fixture(&zip, &[
            ("DifferentFolder/manifest.json", r#"{"Name":"Example","Version":"2.0","UniqueID":"example.Mod","UpdateKeys":["Nexus:42"]}"#),
            ("DifferentFolder/assets.txt", "updated"),
        ]);
        let policy = InstallPolicy { nexus_id: Some(42), keep_old_version: true, is_update: true };
        let failed = install_archive_transaction(&zip, &library, policy, |_| Err("unavailable vault".into()));
        assert!(failed.is_err());
        assert_eq!(format_version(parse_manifest(&installed.join("manifest.json")).unwrap().version.as_ref()), "1.0");
        assert!(!installed.join("assets.txt").exists());

        let mut saved = false;
        let name = install_archive_transaction(&zip, &library, policy, |item| {
            assert_eq!(item.path, installed);
            assert_eq!(item.mod_key, "example.Mod");
            assert_eq!(item.version, "1.0");
            assert_eq!(format_version(parse_manifest(&installed.join("manifest.json")).unwrap().version.as_ref()), "1.0");
            saved = true;
            Ok(())
        }).unwrap();
        assert!(saved);
        assert_eq!(name, "MyRenamedMod");
        assert_eq!(fs::read_to_string(installed.join("config.json")).unwrap(), "{local:true}");
        assert_eq!(fs::read_to_string(installed.join("assets.txt")).unwrap(), "updated");
        assert_eq!(format_version(parse_manifest(&installed.join("manifest.json")).unwrap().version.as_ref()), "2.0");
        assert!(!library.join("DifferentFolder").exists());
        assert_eq!(fs::read_dir(&library).unwrap().count(), 1);
    }

    #[test]
    fn managed_batch_archives_before_commit_and_rolls_back_earlier_folders() {
        let base = crate::util::unique_temp_path("junimobox_fomod_batch", "");
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let lib = base.join("library");
        let policy = InstallPolicy::new(None, true);
        for name in ["A", "B"] {
            let old = lib.join(name);
            let new = base.join(name);
            fs::create_dir_all(&old).unwrap();
            fs::create_dir_all(&new).unwrap();
            let manifest = format!(r#"{{"UniqueID":"example.{name}","Version":"1"}}"#);
            fs::write(old.join("manifest.json"), &manifest).unwrap();
            fs::write(new.join("manifest.json"), &manifest).unwrap();
            fs::write(old.join("version.txt"), "old").unwrap();
            fs::write(new.join("version.txt"), "new").unwrap();
        }
        let prepare = || {
            let mut index = index_installed_mods(&lib).unwrap();
            ["A", "B"].into_iter().map(|name| {
                let stage = create_install_stage(&lib).unwrap();
                prepare_managed_mod(&lib, &mut index, stage, &base.join(name), name, policy).unwrap()
            }).collect::<Vec<_>>()
        };
        let check_old = || {
            for name in ["A", "B"] {
                assert_eq!(fs::read_to_string(lib.join(name).join("version.txt")).unwrap(), "old");
            }
        };
        let mut archived = Vec::new();
        let result = commit_managed_mods(prepare(), true, |item| {
            check_old();
            archived.push(item.mod_key.clone());
            if item.mod_key == "example.B" { Err("vault full".into()) } else { Ok(()) }
        });
        assert!(result.unwrap_err().contains("vault full"));
        assert_eq!(archived, ["example.A", "example.B"]);
        check_old();

        // A lost room before publication, or a failed profile write after
        // publication, must leave both original directories intact.
        let cancelled = commit_managed_mods_guarded(
            prepare(), true, |_| Ok(()), || Err("lost room".into()),
            |_| panic!("no persistence without approval"),
        );
        assert_eq!(cancelled.unwrap_err(), "lost room");
        check_old();
        let write_failed = commit_managed_mods_guarded(
            prepare(), true, |_| Ok(()), || Ok(()), |names| {
                assert_eq!(names, ["A", "B"]);
                for name in names {
                    assert_eq!(fs::read_to_string(lib.join(name).join("version.txt")).unwrap(), "new");
                }
                Err("profile write failed".into())
            },
        );
        assert_eq!(write_failed.unwrap_err(), "profile write failed");
        check_old();

        // A late promotion error must restore both the failed item and A.
        let items = prepare();
        fs::rename(&items[1].payload, items[1].stage.path().join("unavailable")).unwrap();
        assert!(commit_managed_mods(items, false, |_| panic!("history disabled")).is_err());
        check_old();
        assert_eq!(fs::read_dir(&lib).unwrap().count(), 2);

        // If A was a new install, rollback must remove it, not create a placeholder.
        fs::rename(lib.join("A"), base.join("old-a")).unwrap();
        let items = prepare();
        fs::rename(&items[1].payload, items[1].stage.path().join("unavailable")).unwrap();
        assert!(commit_managed_mods(items, false, |_| panic!("history disabled")).is_err());
        assert!(!lib.join("A").exists());
        assert_eq!(fs::read_to_string(lib.join("B/version.txt")).unwrap(), "old");
        assert_eq!(fs::read_dir(lib).unwrap().count(), 1);
    }

    #[test]
    fn failed_promotion_rolls_back_original_directory() {
        let base = crate::util::unique_temp_path("junimobox_promotion", "");
        fs::create_dir(&base).unwrap();
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let stage = base.join("stage");
        fs::create_dir(&stage).unwrap();
        let mut stage = crate::util::TempPathGuard::new(stage);
        let installed = base.join("installed");
        fs::create_dir(&installed).unwrap();
        fs::write(installed.join("original.txt"), "must survive").unwrap();
        let missing = stage.path().join("not-present");
        assert!(promote_staged_mod(&mut stage, &missing, &installed, true).is_err());
        assert_eq!(fs::read_to_string(installed.join("original.txt")).unwrap(), "must survive");
    }

    #[test]
    fn folder_install_stages_replacement_and_keeps_local_files() {
        let base = crate::util::unique_temp_path("junimobox_folder_stage", "");
        fs::create_dir(&base).unwrap();
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let library = base.join("library");
        let installed = library.join("ExampleMod");
        let incoming = base.join("incoming").join("ExampleMod");
        fs::create_dir_all(installed.join("Assets")).unwrap();
        fs::create_dir_all(&incoming).unwrap();
        fs::write(installed.join("config.json"), b"local settings").unwrap();
        fs::write(installed.join("manifest.json"), b"v1").unwrap();
        fs::write(incoming.join("manifest.json"), b"v2").unwrap();
        fs::write(installed.join("Assets/obsolete.dll"), b"old asset").unwrap();
        assert_eq!(install_folder_with_history(&incoming, &library, false).unwrap(), "ExampleMod");
        assert_eq!(fs::read(installed.join("manifest.json")).unwrap(), b"v2");
        assert_eq!(fs::read(installed.join("config.json")).unwrap(), b"local settings");
        assert!(!installed.join("Assets/obsolete.dll").exists());
        assert_eq!(install_folder_with_history(&installed, &library, false).unwrap(), "ExampleMod");
        assert_eq!(fs::read_dir(&library).unwrap().count(), 1);
    }

    #[test]
    fn parses_steam_library_folders_vdf() {
        let sample = r#"
"libraryfolders"
{
    "0"
    {
        "path"		"/home/deck/.local/share/Steam"
    }
    "1"
    {
        "path"		"/run/media/mmcblk0p1/SteamLibrary"
    }
}
"#;
        let libs = parse_steam_library_folders_vdf(sample);
        assert_eq!(libs.len(), 2);
        assert_eq!(libs[0], PathBuf::from("/home/deck/.local/share/Steam"));
        assert_eq!(libs[1], PathBuf::from("/run/media/mmcblk0p1/SteamLibrary"));
    }


    #[test]
    fn parses_case_insensitive_manifest_aliases_and_checks_disabled_deps() {
        let json = r#"{
            "name": "My Cool Pack",
            "uniqueID": "author.MyPack",
            "version": "1.0.0",
            "contentPackFor": { "uniqueId": "Pathoschild.ContentPatcher" },
            "dependencies": [
                { "unique_id": "spacechase0.SpaceCore", "isRequired": true },
                { "UniqueID": "optional.Mod", "isRequired": false }
            ]
        }"#;
        let raw: RawManifest = json5::from_str(json).expect("case-insensitive manifest should parse");
        assert_eq!(raw.unique_id.as_deref(), Some("author.MyPack"));
        assert_eq!(raw.content_pack_for.as_ref().unwrap().unique_id, "Pathoschild.ContentPatcher");
        assert_eq!(raw.dependencies.len(), 2);
        assert_eq!(raw.dependencies[0].is_required, Some(true));

        let mut mods = vec![ModEntry {
            dir_name: ".MyCoolPack".into(),
            path: PathBuf::from("/tmp/.MyCoolPack"),
            enabled: false,
            name: "My Cool Pack".into(),
            author: String::new(),
            version: "1.0.0".into(),
            description: String::new(),
            unique_ids: vec!["author.MyPack".into()],
            required_deps: vec!["Pathoschild.ContentPatcher".into()],
            missing_deps: Vec::new(),
            nexus_id: None,
            cover_nexus_id: None,
            category: ModCategory::Other,
            translations: Vec::new(),
            attached_translations: Vec::new(),
            is_unmatched_translation: false,
            search_haystack: String::new(),
            has_config_json: false,
            has_previewable_skins: false,
            modified_unix: 0,
        }];
        recompute_missing_deps(&mut mods);
        assert_eq!(mods[0].missing_deps, vec!["Pathoschild.ContentPatcher"]);
    }


    #[test]
    fn covers_reject_ambiguous_or_invalid_manifest_ids() {
        let manifest = |folder: &str, keys: &[&str]| -> (PathBuf, RawManifest) {
            (folder.into(), serde_json::from_value(serde_json::json!({"UpdateKeys": keys})).unwrap())
        };
        for key in ["Nexus:0", "Nexus:123oops", "Nexus:12:34", "Nexus:+8"] {
            assert_eq!(cover_nexus_id(&[manifest("A", &[key])]), None);
        }
        assert_eq!(cover_nexus_id(&[manifest("A", &["Nexus:19", "Nexus:20"])]), None);
        assert_eq!(cover_nexus_id(&[manifest("A", &[]), manifest("B", &["Nexus:20"])]), None);
        assert_eq!(cover_nexus_id(&[manifest("A", &["Nexus:19"]), manifest("B", &["Nexus:20"])]), None);
        assert_eq!(cover_nexus_id(&[manifest("A", &["nEXus:19"])]), Some(19));
    }

    #[test]
    fn parses_json5_manifest_and_nexus_update_key() {
        let tmp = std::env::temp_dir().join(format!("junimobox_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let mod_a = tmp.join("ModA");
        let mod_b = tmp.join(".ModB");
        fs::create_dir_all(&mod_a).unwrap();
        fs::create_dir_all(&mod_b).unwrap();

        fs::write(
            mod_a.join("manifest.json"),
            "\u{feff}{\n  // comment\n  \"Name\": \"Test Mod A\",\n  \"Author\": \"Farmer\",\n  \"Version\": \"1.2.3\",\n  \"UniqueID\": \"farmer.ModA\",\n  \"UpdateKeys\": [\"Nexus:1915\"],\n  \"Dependencies\": [{\"UniqueID\": \"farmer.ModB\"},],\n}",
        )
        .unwrap();
        fs::write(
            mod_b.join("manifest.json"),
            "{\"Name\": \"Test Mod B\", \"Author\": \"Farmer\", \"Version\": {\"MajorVersion\": 2, \"MinorVersion\": 0, \"PatchVersion\": 1}, \"UniqueID\": \"farmer.ModB\"}",
        )
        .unwrap();

        let mods = scan_mods(&tmp);
        assert_eq!(mods.len(), 2);
        assert_eq!(mods[0].nexus_id, Some(1915));
        assert_eq!(mods[0].cover_nexus_id, Some(1915));
        assert_eq!(mods[0].missing_deps, vec!["farmer.ModB"]);

        toggle_mod(&mods[1]).unwrap();
        let mods_after = scan_mods(&tmp);
        assert!(mods_after[0].missing_deps.is_empty());

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn imports_mod_folder_recursively_skipping_macos_junk() {
        let base = std::env::temp_dir().join(format!("junimobox_folder_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let incoming = base.join("incoming/MyCoolMod");
        let mods_dir = base.join("Mods");
        fs::create_dir_all(&incoming).unwrap();
        fs::create_dir_all(&mods_dir).unwrap();
        fs::write(incoming.join("manifest.json"), r#"{"Name":"Cool","UniqueID":"me.cool"}"#).unwrap();
        fs::write(incoming.join(".DS_Store"), "junk").unwrap();

        let installed = install_folder_with_history(&incoming, &mods_dir, false).unwrap();
        assert_eq!(installed, "MyCoolMod");
        assert!(mods_dir.join("MyCoolMod/manifest.json").is_file());
        assert!(!mods_dir.join("MyCoolMod/.DS_Store").exists());

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn detects_content_patcher_conflict_and_dependency_chain() {
        let base = std::env::temp_dir().join(format!("junimobox_chain_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let cp = base.join("CP");
        let p1 = base.join("PortraitA");
        let p2 = base.join("PortraitB");
        fs::create_dir_all(&cp).unwrap();
        fs::create_dir_all(&p1).unwrap();
        fs::create_dir_all(&p2).unwrap();

        fs::write(cp.join("manifest.json"), r#"{"Name":"Content Patcher","UniqueID":"Pathoschild.ContentPatcher","Version":"2.0"}"#).unwrap();
        fs::write(p1.join("manifest.json"), r#"{"Name":"Portrait A","UniqueID":"me.p1","Version":"1.0","ContentPackFor":{"UniqueID":"Pathoschild.ContentPatcher"}}"#).unwrap();
        fs::write(p1.join("content.json"), r#"{"Changes":[{"Action":"Load","Target":"Portraits/Abigail"}]}"#).unwrap();
        fs::write(p2.join("manifest.json"), r#"{"Name":"Portrait B","UniqueID":"me.p2","Version":"1.0","ContentPackFor":{"UniqueID":"Pathoschild.ContentPatcher"}}"#).unwrap();
        fs::write(p2.join("content.json"), r#"{"Changes":[{"Action":"Load","Target":"Portraits/Abigail"}]}"#).unwrap();

        let mods = scan_mods(&base);
        let conflicts = detect_mod_conflicts(&mods);
        assert_eq!(conflicts.len(), 1);
        assert_eq!(conflicts[0].target, "Portraits/Abigail");

        let chain_p1 = build_dependency_chain(&mods, "PortraitA");
        assert_eq!(chain_p1.upstream.len(), 1);
        assert_eq!(chain_p1.upstream[0].state, DepNodeState::Enabled);

        let chain_cp = build_dependency_chain(&mods, "CP");
        assert_eq!(chain_cp.downstream.len(), 2);

        let _ = fs::remove_dir_all(&base);
    }
}
/// Returns true for SMAPI-bundled utility mods (`SaveBackup`, `ConsoleCommands`) and internal bridge
/// that follow SMAPI itself and should stay hidden from the everyday Mod Library UI.
pub fn is_smapi_builtin_mod(entry: &ModEntry) -> bool {
    let dir_low = entry.dir_name.trim_start_matches('.').to_lowercase();
    let name_low = entry.name.to_lowercase();
    if matches!(
        dir_low.as_str(),
        "savebackup" | "save backup" | "consolecommands" | "console commands" | "junimobox.companion" | "junimoboxcompanion" | "junimobox.gmcmbridge" | "junimoboxgmcmbridge" | "junimoboxprofiler" | "junimoboxdebugmode" | "profiler" | "debugmode"
    ) || matches!(
        name_low.as_str(),
        "save backup" | "savebackup" | "console commands" | "consolecommands" | "junimobox companion" | "junimobox gmcm bridge"
    ) {
        return true;
    }
    entry.unique_ids.iter().any(|u| {
        let ul = u.to_lowercase();
        ul == "smapi.savebackup"
            || ul == "smapi.consolecommands"
            || ul == "pathoschild.savebackup"
            || ul == "pathoschild.consolecommands"
            || ul == "junimobox.companion" || ul == "junimobox.gmcmbridge" || ul == "sinz.profiler" || ul == "pathoschild.debugmode"
    })

}

#[cfg(all(test, unix))]
mod symlink_safety_tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn copy_dir_recursive_skips_symlinks_without_looping() {
        let base = std::env::temp_dir().join(format!("junimobox_sym_loop_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let src = base.join("src");
        let dst = base.join("dst");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("manifest.json"), b"{}").unwrap();
        symlink(&src, src.join("loop_self")).unwrap();

        crate::util::copy_dir_recursive(&src, &dst).unwrap();
        assert!(dst.join("manifest.json").is_file());
        assert!(!dst.join("loop_self").exists());
        let _ = fs::remove_dir_all(&base);
    }
}
