use crate::fomod::{
    execute_fomod_install, parse_fomod_file, FomodGroupChoice,
    FomodPluginChoice, FomodStepChoice, FomodWizardState,
};
use crate::mods::{
    extract_archive_to_dir, install_archive_or_prepare_fomod, install_managed_folders,
    ArchiveInstallOutcome, InstallPolicy, ModEntry,
};
use crate::nexus::{fetch_official_nexus_download_url, nexus_mod_file_download_page, NxmLink};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NxmCollectionLink {
    pub game_domain: String,
    pub slug: String,
    pub revision: Option<u32>,
    pub key: Option<String>,
    pub expires: Option<String>,
}

/// Parse `nxm://<game>/collections/<slug>/revisions/<rev|latest>[?key=...&expires=...]`.
pub fn parse_nxm_collection_url(url: &str) -> Option<NxmCollectionLink> {
    let trimmed = url.trim();
    let rest = trimmed.strip_prefix("nxm://")?;
    let (path_part, query_part) = match rest.split_once('?') {
        Some((p, q)) => (p, Some(q)),
        None => (rest, None),
    };
    let segs: Vec<&str> = path_part.split('/').filter(|s| !s.is_empty()).collect();
    // <game>/collections/<slug> or <game>/collections/<slug>/revisions/<rev>
    if segs.len() < 3 || !segs[1].eq_ignore_ascii_case("collections") {
        return None;
    }
    let game_domain = segs[0].to_ascii_lowercase();
    let slug = segs[2].to_string();
    if slug.is_empty() {
        return None;
    }
    let revision = if segs.len() >= 5 && segs[3].eq_ignore_ascii_case("revisions") {
        if segs[4].eq_ignore_ascii_case("latest") {
            None
        } else {
            segs[4].parse::<u32>().ok()
        }
    } else {
        None
    };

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

    Some(NxmCollectionLink {
        game_domain,
        slug,
        revision,
        key,
        expires,
    })
}

/// Parse web URL like `https://next.nexusmods.com/stardewvalley/collections/<slug>`
/// or `https://www.nexusmods.com/games/stardewvalley/collections/<slug>/revisions/5`.
pub fn parse_nexus_collection_web_url(url: &str) -> Option<NxmCollectionLink> {
    let trimmed = url.trim();
    if let Some(nxm) = parse_nxm_collection_url(trimmed) {
        return Some(nxm);
    }
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))?;
    let path_only = without_scheme.split('?').next().unwrap_or(without_scheme);
    let path_only = path_only.split('#').next().unwrap_or(path_only);
    let segs: Vec<&str> = path_only.split('/').filter(|s| !s.is_empty()).collect();
    if segs.is_empty() || !segs[0].to_ascii_lowercase().contains("nexusmods.com") {
        return None;
    }
    let col_pos = segs
        .iter()
        .position(|s| s.eq_ignore_ascii_case("collections"))?;
    if col_pos == 0 || col_pos + 1 >= segs.len() {
        return None;
    }
    let game_domain = segs[col_pos - 1].to_ascii_lowercase();
    let slug = segs[col_pos + 1].to_string();
    if game_domain == "nexusmods.com" || slug.is_empty() {
        return None;
    }
    let revision = if col_pos + 3 < segs.len() && segs[col_pos + 2].eq_ignore_ascii_case("revisions") {
        segs[col_pos + 3].parse::<u32>().ok()
    } else {
        None
    };
    Some(NxmCollectionLink {
        game_domain,
        slug,
        revision,
        key: None,
        expires: None,
    })
}

pub fn is_collection_nxm_url(url: &str) -> bool {
    parse_nxm_collection_url(url).is_some()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum ModSourceSpec {
    Nexus {
        mod_id: u64,
        file_id: u64,
        #[serde(default)]
        md5: Option<String>,
        #[serde(default)]
        file_size: Option<u64>,
        #[serde(default)]
        logical_filename: Option<String>,
        #[serde(default)]
        update_policy: String,
    },
    Direct {
        url: String,
        #[serde(default)]
        md5: Option<String>,
        #[serde(default)]
        file_size: Option<u64>,
        #[serde(default)]
        logical_filename: Option<String>,
    },
    Browse {
        url: String,
        #[serde(default)]
        logical_filename: Option<String>,
    },
    Manual {
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        logical_filename: Option<String>,
    },
    Bundle {
        bundled_path: String,
    },
}

impl ModSourceSpec {
    pub fn kind_label(&self) -> &'static str {
        match self {
            Self::Nexus { .. } => "Nexus",
            Self::Direct { .. } => "站外直链",
            Self::Browse { .. } => "站外网页",
            Self::Manual { .. } => "手动获取",
            Self::Bundle { .. } => "合集内置",
        }
    }

    pub fn expected_md5(&self) -> Option<&str> {
        match self {
            Self::Nexus { md5, .. } | Self::Direct { md5, .. } => md5.as_deref(),
            _ => None,
        }
    }

    pub fn nexus_ids(&self) -> Option<(u64, u64)> {
        match self {
            Self::Nexus { mod_id, file_id, .. } => Some((*mod_id, *file_id)),
            _ => None,
        }
    }

    pub fn external_url(&self, domain: &str) -> Option<String> {
        match self {
            Self::Nexus { mod_id, file_id, .. } => {
                Some(nexus_mod_file_download_page(domain, *mod_id, *file_id))
            }
            Self::Direct { url, .. } | Self::Browse { url, .. } => Some(url.clone()),
            Self::Manual { url, .. } => url.clone(),
            Self::Bundle { .. } => None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionModSpec {
    pub index: usize,
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub optional: bool,
    #[serde(default = "default_domain")]
    pub domain_name: String,
    pub source: ModSourceSpec,
    #[serde(default)]
    pub fomod_choices: Option<Vec<FomodStepChoice>>,
    #[serde(default)]
    pub instructions: Option<String>,
}

impl CollectionModSpec {
    pub fn install_policy(&self, keep_old_version: bool) -> InstallPolicy {
        // A collection can install several distinct files from the same Nexus project.
        InstallPolicy::new(self.source.nexus_ids().map(|(id, _)| id), keep_old_version)
    }
}

fn default_domain() -> String {
    "stardewvalley".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionManifest {
    pub id: String,
    #[serde(default)]
    pub slug: Option<String>,
    #[serde(default)]
    pub revision: Option<u32>,
    #[serde(default = "default_domain")]
    pub domain_name: String,
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub game_versions: Vec<String>,
    #[serde(default)]
    pub mods: Vec<CollectionModSpec>,
    #[serde(default)]
    pub bundled_root: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LocalMatchKind {
    None,
    Exact {
        dir_name: String,
        version: String,
    },
    VersionMismatch {
        dir_name: String,
        local_version: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CollectionItemStatus {
    Pending,
    WaitingUserClick,
    Downloading,
    Installed,
    SkippedOptional,
    ExternalManual,
    Failed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionQueueItem {
    pub spec: CollectionModSpec,
    pub status: CollectionItemStatus,
    #[serde(default = "default_local_match")]
    pub local_match: LocalMatchKind,
    #[serde(default)]
    pub installed_dirs: Vec<String>,
    #[serde(default)]
    pub cached_archive: Option<PathBuf>,
}

fn default_local_match() -> LocalMatchKind {
    LocalMatchKind::None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CollectionSession {
    pub id: String,
    pub manifest: CollectionManifest,
    pub items: Vec<CollectionQueueItem>,
    #[serde(default)]
    pub include_optional: bool,
    #[serde(default)]
    pub profile_id: Option<String>,
    #[serde(default)]
    pub paused: bool,
    #[serde(default)]
    pub active_queue_index: Option<usize>,
    #[serde(default)]
    pub updated_at: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct SessionCounts {
    pub total_active: usize,
    pub installed: usize,
    pub matched_local: usize,
    pub pending: usize,
    pub external_manual: usize,
    pub failed: usize,
    pub optional_total: usize,
}

impl CollectionSession {
    pub fn from_manifest(manifest: CollectionManifest, local_mods: &[ModEntry]) -> Self {
        let items: Vec<CollectionQueueItem> = manifest
            .mods
            .iter()
            .cloned()
            .map(|spec| {
                let status = if spec.optional {
                    CollectionItemStatus::SkippedOptional
                } else if matches!(spec.source, ModSourceSpec::Browse { .. } | ModSourceSpec::Manual { .. }) {
                    CollectionItemStatus::ExternalManual
                } else {
                    CollectionItemStatus::Pending
                };
                CollectionQueueItem {
                    spec,
                    status,
                    local_match: LocalMatchKind::None,
                    installed_dirs: Vec::new(),
                    cached_archive: None,
                }
            })
            .collect();
        let mut session = Self {
            id: manifest.id.clone(),
            manifest,
            items,
            include_optional: false,
            profile_id: None,
            paused: false,
            active_queue_index: None,
            updated_at: crate::util::now_unix_secs(),
        };
        session.reconcile_local_mods(local_mods);
        session
    }

    pub fn set_include_optional(&mut self, include: bool, local_mods: &[ModEntry]) {
        self.include_optional = include;
        for item in &mut self.items {
            if !item.spec.optional {
                continue;
            }
            if include {
                if item.status == CollectionItemStatus::SkippedOptional {
                    item.status = if matches!(
                        item.spec.source,
                        ModSourceSpec::Browse { .. } | ModSourceSpec::Manual { .. }
                    ) {
                        CollectionItemStatus::ExternalManual
                    } else {
                        CollectionItemStatus::Pending
                    };
                }
            } else if !matches!(item.status, CollectionItemStatus::Installed) {
                item.status = CollectionItemStatus::SkippedOptional;
            }
        }
        self.reconcile_local_mods(local_mods);
    }

    /// Match locally installed mods against collection items to avoid redundant downloads.
    pub fn reconcile_local_mods(&mut self, local_mods: &[ModEntry]) {
        for item in &mut self.items {
            let matched = find_local_match(&item.spec, local_mods);
            item.local_match = matched.clone();
            if let LocalMatchKind::Exact { dir_name, .. } = matched {
                if !item.installed_dirs.iter().any(|d| d.eq_ignore_ascii_case(&dir_name)) {
                    item.installed_dirs.push(dir_name);
                }
                if !matches!(item.status, CollectionItemStatus::SkippedOptional) {
                    item.status = CollectionItemStatus::Installed;
                }
            }
        }
    }

    pub fn counts(&self) -> SessionCounts {
        let mut c = SessionCounts::default();
        for it in &self.items {
            if it.spec.optional {
                c.optional_total += 1;
            }
            if it.status == CollectionItemStatus::SkippedOptional {
                continue;
            }
            c.total_active += 1;
            if matches!(it.local_match, LocalMatchKind::Exact { .. }) {
                c.matched_local += 1;
            }
            match it.status {
                CollectionItemStatus::Installed => c.installed += 1,
                CollectionItemStatus::Pending
                | CollectionItemStatus::WaitingUserClick
                | CollectionItemStatus::Downloading => c.pending += 1,
                CollectionItemStatus::ExternalManual => c.external_manual += 1,
                CollectionItemStatus::Failed(_) => c.failed += 1,
                CollectionItemStatus::SkippedOptional => {}
            }
        }
        c
    }

    pub fn next_pending_index(&self) -> Option<usize> {
        self.items.iter().position(|it| {
            matches!(
                it.status,
                CollectionItemStatus::Pending
                    | CollectionItemStatus::WaitingUserClick
                    | CollectionItemStatus::Failed(_)
            )
        })
    }

    pub fn find_matching_nexus_item(&self, mod_id: u64, file_id: u64) -> Option<usize> {
        self.items
            .iter()
            .position(|it| {
                !matches!(it.status, CollectionItemStatus::Installed)
                    && it.spec.source.nexus_ids() == Some((mod_id, file_id))
            })
            .or_else(|| {
                self.items.iter().position(|it| {
                    !matches!(it.status, CollectionItemStatus::Installed)
                        && it.spec.source.nexus_ids().map(|(m, _)| m) == Some(mod_id)
                })
            })
    }

    pub fn all_installed_dirs(&self) -> Vec<String> {
        let mut dirs = Vec::new();
        for it in &self.items {
            if it.status == CollectionItemStatus::Installed {
                for d in &it.installed_dirs {
                    if !dirs.iter().any(|x: &String| x.eq_ignore_ascii_case(d)) {
                        dirs.push(d.clone());
                    }
                }
            }
        }
        dirs
    }
}

fn find_local_match(spec: &CollectionModSpec, local_mods: &[ModEntry]) -> LocalMatchKind {
    // 1. Match by Nexus Mod ID (most reliable)
    if let Some((nexus_id, _)) = spec.source.nexus_ids() {
        if let Some(m) = local_mods.iter().find(|m| m.nexus_id == Some(nexus_id)) {
            if versions_equivalent(&m.version, &spec.version) || spec.version.trim().is_empty() {
                return LocalMatchKind::Exact {
                    dir_name: m.dir_name.clone(),
                    version: m.version.clone(),
                };
            }
            return LocalMatchKind::VersionMismatch {
                dir_name: m.dir_name.clone(),
                local_version: m.version.clone(),
            };
        }
    }
    // 2. Fallback: match by normalized name or directory name
    let target_norm = normalize_mod_key(&spec.name);
    if target_norm.len() >= 4 {
        if let Some(m) = local_mods.iter().find(|m| {
            normalize_mod_key(&m.name) == target_norm
                || normalize_mod_key(&m.dir_name) == target_norm
        }) {
            if versions_equivalent(&m.version, &spec.version) || spec.version.trim().is_empty() {
                return LocalMatchKind::Exact {
                    dir_name: m.dir_name.clone(),
                    version: m.version.clone(),
                };
            }
            return LocalMatchKind::VersionMismatch {
                dir_name: m.dir_name.clone(),
                local_version: m.version.clone(),
            };
        }
    }
    LocalMatchKind::None
}

fn normalize_mod_key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn versions_equivalent(local: &str, expected: &str) -> bool {
    let a = local.trim().trim_start_matches(['v', 'V']);
    let b = expected.trim().trim_start_matches(['v', 'V']);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a.eq_ignore_ascii_case(b) {
        return true;
    }
    let trim_zero = |s: &str| {
        let mut parts: Vec<&str> = s.split('.').collect();
        while parts.len() > 2 && parts.last() == Some(&"0") {
            parts.pop();
        }
        parts.join(".")
    };
    trim_zero(a).eq_ignore_ascii_case(&trim_zero(b))
}

#[derive(Debug, Default)]
pub struct CollectionStore {
    pub sessions: Vec<CollectionSession>,
    pub active_session_id: Option<String>,
}

impl CollectionStore {
    pub fn root_dir() -> PathBuf {
        crate::config::AppConfig::data_root_dir().join("collections")
    }

    pub fn sessions_dir() -> PathBuf {
        Self::root_dir().join("sessions")
    }

    pub fn downloads_dir() -> PathBuf {
        Self::root_dir().join("downloads")
    }

    pub fn bundles_dir() -> PathBuf {
        Self::root_dir().join("bundles")
    }

    pub fn load() -> Self {
        let dir = Self::sessions_dir();
        let mut sessions = Vec::new();
        if let Ok(rd) = fs::read_dir(&dir) {
            for e in rd.flatten() {
                let p = e.path();
                if p.extension().and_then(|x| x.to_str()) == Some("json") {
                    if let Ok(raw) = fs::read_to_string(&p) {
                        if let Ok(s) = serde_json::from_str::<CollectionSession>(&raw) {
                            sessions.push(s);
                        }
                    }
                }
            }
        }
        sessions.sort_by_key(|b| std::cmp::Reverse(b.updated_at));
        let active_session_id = sessions.first().map(|s| s.id.clone());
        Self {
            sessions,
            active_session_id,
        }
    }

    pub fn active(&self) -> Option<&CollectionSession> {
        let id = self.active_session_id.as_deref()?;
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn active_mut(&mut self) -> Option<&mut CollectionSession> {
        let id = self.active_session_id.clone()?;
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    pub fn save_session(session: &CollectionSession) {
        let dir = Self::sessions_dir();
        let _ = fs::create_dir_all(&dir);
        let safe_id: String = session
            .id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let path = dir.join(format!("{safe_id}.json"));
        if let Ok(json) = serde_json::to_string_pretty(session) {
            let _ = crate::config::atomic_write(&path, json);
        }
    }

    pub fn upsert_session(&mut self, mut session: CollectionSession) {
        session.updated_at = crate::util::now_unix_secs();
        Self::save_session(&session);
        let id = session.id.clone();
        if let Some(pos) = self.sessions.iter().position(|s| s.id == id) {
            self.sessions[pos] = session;
        } else {
            self.sessions.insert(0, session);
        }
        self.active_session_id = Some(id);
    }

    pub fn remove_session(&mut self, session_id: &str) {
        self.sessions.retain(|s| s.id != session_id);
        let safe_id: String = session_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let _ = fs::remove_file(Self::sessions_dir().join(format!("{safe_id}.json")));
        if self.active_session_id.as_deref() == Some(session_id) {
            self.active_session_id = self.sessions.first().map(|s| s.id.clone());
        }
    }
}

// ---------------------------------------------------------------------------
// Parsing Nexus `collection.json` and local `.7z` / `.zip` collection archives
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct RawCollectionFile {
    info: Option<RawCollectionInfo>,
    #[serde(default)]
    mods: Vec<RawCollectionMod>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCollectionInfo {
    name: Option<String>,
    author: Option<String>,
    summary: Option<String>,
    description: Option<String>,
    domain_name: Option<String>,
    #[serde(default)]
    game_versions: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawCollectionMod {
    name: Option<String>,
    version: Option<String>,
    #[serde(default)]
    optional: bool,
    domain_name: Option<String>,
    source: Option<RawModSource>,
    choices: Option<RawModChoices>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawModSource {
    #[serde(rename = "type")]
    source_type: Option<String>,
    mod_id: Option<u64>,
    file_id: Option<u64>,
    md5: Option<String>,
    file_size: Option<u64>,
    logical_filename: Option<String>,
    update_policy: Option<String>,
    url: Option<String>,
    instructions: Option<String>,
    bundled_path: Option<String>,
}

#[derive(Deserialize)]
struct RawModChoices {
    #[serde(rename = "type")]
    choice_type: Option<String>,
    #[serde(default)]
    options: Vec<RawFomodStep>,
}

#[derive(Deserialize)]
struct RawFomodStep {
    name: Option<String>,
    #[serde(default)]
    groups: Vec<RawFomodGroup>,
}

#[derive(Deserialize)]
struct RawFomodGroup {
    name: Option<String>,
    #[serde(default)]
    choices: Vec<RawFomodChoice>,
}

#[derive(Deserialize)]
struct RawFomodChoice {
    name: Option<String>,
    idx: Option<usize>,
}

pub fn parse_collection_json(
    raw: &str,
    slug_hint: Option<&str>,
    revision_hint: Option<u32>,
    bundled_root: Option<PathBuf>,
) -> Result<CollectionManifest, String> {
    let clean = raw.trim_start_matches('\u{feff}');
    let parsed: RawCollectionFile =
        serde_json::from_str(clean).map_err(|e| format!("解析 collection.json 失败: {e}"))?;
    let info = parsed.info.unwrap_or(RawCollectionInfo {
        name: None,
        author: None,
        summary: None,
        description: None,
        domain_name: None,
        game_versions: Vec::new(),
    });
    let domain_name = info
        .domain_name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "stardewvalley".into())
        .to_ascii_lowercase();
    let name = info
        .name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| slug_hint.unwrap_or("Nexus Collection").to_string());
    let slug_str = slug_hint.map(|s| s.to_string());
    let id = match (&slug_str, revision_hint) {
        (Some(s), Some(r)) => format!("{domain_name}:{s}:r{r}"),
        (Some(s), None) => format!("{domain_name}:{s}"),
        (None, _) => format!(
            "{domain_name}:local:{}",
            normalize_mod_key(&name).chars().take(24).collect::<String>()
        ),
    };

    let mut mods = Vec::with_capacity(parsed.mods.len());
    for (idx, rm) in parsed.mods.into_iter().enumerate() {
        let m_domain = rm
            .domain_name
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| domain_name.clone());
        let src = rm.source.unwrap_or(RawModSource {
            source_type: Some("manual".into()),
            mod_id: None,
            file_id: None,
            md5: None,
            file_size: None,
            logical_filename: None,
            update_policy: None,
            url: None,
            instructions: None,
            bundled_path: None,
        });
        let instructions = src.instructions.clone();
        let stype = src
            .source_type
            .as_deref()
            .unwrap_or("nexus")
            .to_ascii_lowercase();
        let source = match stype.as_str() {
            "nexus" => {
                if let (Some(mid), Some(fid)) = (src.mod_id, src.file_id) {
                    ModSourceSpec::Nexus {
                        mod_id: mid,
                        file_id: fid,
                        md5: src.md5,
                        file_size: src.file_size,
                        logical_filename: src.logical_filename,
                        update_policy: src.update_policy.unwrap_or_else(|| "exact".into()),
                    }
                } else {
                    ModSourceSpec::Manual {
                        url: src.url,
                        logical_filename: src.logical_filename,
                    }
                }
            }
            "direct" => ModSourceSpec::Direct {
                url: src.url.unwrap_or_default(),
                md5: src.md5,
                file_size: src.file_size,
                logical_filename: src.logical_filename,
            },
            "browse" => ModSourceSpec::Browse {
                url: src.url.unwrap_or_default(),
                logical_filename: src.logical_filename,
            },
            "bundle" => ModSourceSpec::Bundle {
                bundled_path: src.bundled_path.unwrap_or_default(),
            },
            _ => ModSourceSpec::Manual {
                url: src.url,
                logical_filename: src.logical_filename,
            },
        };

        let fomod_choices = rm.choices.and_then(|ch| {
            let is_fomod = ch
                .choice_type
                .as_deref()
                .map(|t| t.eq_ignore_ascii_case("fomod"))
                .unwrap_or(true);
            if !is_fomod || ch.options.is_empty() {
                return None;
            }
            Some(
                ch.options
                    .into_iter()
                    .map(|st| FomodStepChoice {
                        name: st.name.unwrap_or_default(),
                        groups: st
                            .groups
                            .into_iter()
                            .map(|g| FomodGroupChoice {
                                name: g.name.unwrap_or_default(),
                                choices: g
                                    .choices
                                    .into_iter()
                                    .map(|c| FomodPluginChoice {
                                        name: c.name.unwrap_or_default(),
                                        idx: c.idx,
                                    })
                                    .collect(),
                            })
                            .collect(),
                    })
                    .collect(),
            )
        });

        mods.push(CollectionModSpec {
            index: idx,
            name: rm
                .name
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| format!("Mod #{}", idx + 1)),
            version: rm.version.unwrap_or_default(),
            optional: rm.optional,
            domain_name: m_domain,
            source,
            fomod_choices,
            instructions,
        });
    }

    Ok(CollectionManifest {
        id,
        slug: slug_str,
        revision: revision_hint,
        domain_name,
        name,
        author: info.author.unwrap_or_default(),
        summary: info.summary.or(info.description).unwrap_or_default(),
        game_versions: info.game_versions,
        mods,
        bundled_root,
    })
}

pub fn import_collection_from_local_file(path: &Path) -> Result<CollectionManifest, String> {
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if fname.ends_with(".json") {
        let raw = fs::read_to_string(path).map_err(|e| format!("读取合集文件失败: {e}"))?;
        return parse_collection_json(&raw, None, None, None);
    }

    let bundle_dir = CollectionStore::bundles_dir().join(format!(
        "col_{}_{}",
        crate::util::now_unix_secs(),
        crate::util::next_unique_seq()
    ));
    extract_archive_to_dir(path, &bundle_dir)?;
    let col_json = find_collection_json_in(&bundle_dir)
        .ok_or_else(|| "压缩包内未找到 collection.json（非有效的 Nexus 合集包）".to_string())?;
    let raw = fs::read_to_string(&col_json).map_err(|e| format!("读取 collection.json 失败: {e}"))?;
    let bundled_root = col_json.parent().map(|p| p.join("bundled")).filter(|p| p.is_dir());
    parse_collection_json(&raw, None, None, bundled_root)
}

fn find_collection_json_in(dir: &Path) -> Option<PathBuf> {
    let direct = dir.join("collection.json");
    if direct.is_file() {
        return Some(direct);
    }
    if let Ok(rd) = fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                let sub = p.join("collection.json");
                if sub.is_file() {
                    return Some(sub);
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Nexus Mods Official GraphQL v2 Collection Resolver (zero scraping)
// ---------------------------------------------------------------------------

fn http_agent(read_secs: u64) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(12))
        .timeout_read(std::time::Duration::from_secs(read_secs))
        .build()
}

pub fn fetch_collection_from_nexus(
    link: &NxmCollectionLink,
    api_key: &str,
) -> Result<CollectionManifest, String> {
    let gql_url = "https://api.nexusmods.com/v2/graphql";
    let query = r#"
query CollectionRevision($slug: String!, $domainName: String, $revision: Int) {
  collectionRevision(slug: $slug, domainName: $domainName, revision: $revision) {
    revisionNumber
    downloadLink
    collection {
      name
      slug
      summary
      user { name }
    }
    modFiles {
      optional
      fileId
      file {
        fileId
        name
        version
        sizeInBytes
        md5
        mod {
          modId
          name
          author
          version
        }
      }
    }
    externalResources {
      name
      resourceType
      resourceUrl
    }
  }
}"#;

    let mut vars = serde_json::Map::new();
    vars.insert("slug".into(), serde_json::Value::String(link.slug.clone()));
    vars.insert(
        "domainName".into(),
        serde_json::Value::String(link.game_domain.clone()),
    );
    if let Some(r) = link.revision {
        vars.insert("revision".into(), serde_json::Value::Number(r.into()));
    }

    let payload = serde_json::json!({
        "query": query,
        "variables": vars
    });

    let mut req = http_agent(25)
        .post(gql_url)
        .set("Content-Type", "application/json")
        .set("User-Agent", crate::util::APP_USER_AGENT);
    if !api_key.trim().is_empty() {
        req = req.set("apikey", api_key.trim());
    }
    let resp = req
        .send_json(payload)
        .map_err(|e| format!("查询 Nexus Collections API 失败: {e}"))?;
    let val: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("解析 Nexus Collections 响应失败: {e}"))?;

    let rev = val
        .get("data")
        .and_then(|d| d.get("collectionRevision"))
        .filter(|v| !v.is_null())
        .ok_or_else(|| {
            let err_msg = val
                .get("errors")
                .and_then(|e| e.as_array())
                .and_then(|a| a.first())
                .and_then(|e| e.get("message"))
                .and_then(|m| m.as_str())
                .unwrap_or("未找到对应合集或版本");
            format!("获取合集信息失败：{err_msg}")
        })?;

    let rev_num = rev
        .get("revisionNumber")
        .and_then(|v| v.as_u64())
        .map(|n| n as u32)
        .or(link.revision);

    // 1. If official collection `.7z` downloadLink is available and user has API key, download it
    //    so we get full FOMOD `choices` presets and `bundled/` files!
    if let Some(dl_link) = rev.get("downloadLink").and_then(|v| v.as_str()) {
        if !dl_link.is_empty() && !api_key.trim().is_empty() {
            if let Ok(manifest) = download_and_parse_collection_archive(
                dl_link,
                &link.slug,
                rev_num,
                api_key,
                link.key.as_deref(),
                link.expires.as_deref(),
            ) {
                return Ok(manifest);
            }
        }
    }

    // 2. Fallback: construct manifest cleanly from GraphQL `modFiles` & `externalResources`
    let col = rev.get("collection");
    let col_name = col
        .and_then(|c| c.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or(&link.slug)
        .to_string();
    let author = col
        .and_then(|c| c.get("user"))
        .and_then(|u| u.get("name"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let summary = col
        .and_then(|c| c.get("summary"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut mods = Vec::new();
    if let Some(arr) = rev.get("modFiles").and_then(|v| v.as_array()) {
        for item in arr {
            let optional = item
                .get("optional")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let file_obj = item.get("file");
            let mod_obj = file_obj.and_then(|f| f.get("mod"));
            let file_id = item
                .get("fileId")
                .and_then(|v| v.as_u64())
                .or_else(|| file_obj.and_then(|f| f.get("fileId")).and_then(|v| v.as_u64()));
            let mod_id = mod_obj.and_then(|m| m.get("modId")).and_then(|v| v.as_u64());
            let (Some(mid), Some(fid)) = (mod_id, file_id) else {
                continue;
            };
            let name = mod_obj
                .and_then(|m| m.get("name"))
                .and_then(|v| v.as_str())
                .or_else(|| file_obj.and_then(|f| f.get("name")).and_then(|v| v.as_str()))
                .unwrap_or("Nexus Mod")
                .to_string();
            let version = file_obj
                .and_then(|f| f.get("version"))
                .and_then(|v| v.as_str())
                .or_else(|| mod_obj.and_then(|m| m.get("version")).and_then(|v| v.as_str()))
                .unwrap_or("")
                .to_string();
            let md5 = file_obj
                .and_then(|f| f.get("md5"))
                .and_then(|v| v.as_str())
                .map(ToString::to_string);
            let file_size = file_obj
                .and_then(|f| f.get("sizeInBytes"))
                .and_then(|v| v.as_u64());
            let logical_filename = file_obj
                .and_then(|f| f.get("name"))
                .and_then(|v| v.as_str())
                .map(ToString::to_string);

            mods.push(CollectionModSpec {
                index: mods.len(),
                name,
                version,
                optional,
                domain_name: link.game_domain.clone(),
                source: ModSourceSpec::Nexus {
                    mod_id: mid,
                    file_id: fid,
                    md5,
                    file_size,
                    logical_filename,
                    update_policy: "exact".into(),
                },
                fomod_choices: None,
                instructions: None,
            });
        }
    }

    if let Some(exts) = rev.get("externalResources").and_then(|v| v.as_array()) {
        for ext in exts {
            let name = ext
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("External Mod")
                .to_string();
            let rtype = ext
                .get("resourceType")
                .and_then(|v| v.as_str())
                .unwrap_or("browse")
                .to_ascii_lowercase();
            let url = ext
                .get("resourceUrl")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let source = if rtype == "direct" && !url.is_empty() {
                ModSourceSpec::Direct {
                    url,
                    md5: None,
                    file_size: None,
                    logical_filename: None,
                }
            } else {
                ModSourceSpec::Browse {
                    url,
                    logical_filename: None,
                }
            };
            mods.push(CollectionModSpec {
                index: mods.len(),
                name,
                version: String::new(),
                optional: false,
                domain_name: link.game_domain.clone(),
                source,
                fomod_choices: None,
                instructions: None,
            });
        }
    }

    let id = match rev_num {
        Some(r) => format!("{}:{}:r{r}", link.game_domain, link.slug),
        None => format!("{}:{}", link.game_domain, link.slug),
    };

    Ok(CollectionManifest {
        id,
        slug: Some(link.slug.clone()),
        revision: rev_num,
        domain_name: link.game_domain.clone(),
        name: col_name,
        author,
        summary,
        game_versions: Vec::new(),
        mods,
        bundled_root: None,
    })
}

fn download_and_parse_collection_archive(
    dl_link: &str,
    slug: &str,
    revision: Option<u32>,
    api_key: &str,
    key: Option<&str>,
    expires: Option<&str>,
) -> Result<CollectionManifest, String> {
    let mut meta_url = if dl_link.starts_with("http") {
        dl_link.to_string()
    } else {
        format!("https://api.nexusmods.com{dl_link}")
    };
    if let (Some(k), Some(e)) = (key, expires) {
        let sep = if meta_url.contains('?') { '&' } else { '?' };
        meta_url.push_str(&format!("{sep}key={k}&expires={e}"));
    }
    let resp = http_agent(25)
        .get(&meta_url)
        .set("apikey", api_key.trim())
        .set("User-Agent", crate::util::APP_USER_AGENT)
        .call()
        .map_err(|e| format!("获取合集归档链接失败: {e}"))?;
    let val: serde_json::Value = resp
        .into_json()
        .map_err(|e| format!("解析合集归档镜像失败: {e}"))?;
    let cdn_url = val
        .get("download_links")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .and_then(|x| x.get("URI"))
        .and_then(|u| u.as_str())
        .or_else(|| {
            val.as_array()
                .and_then(|a| a.first())
                .and_then(|x| x.get("URI"))
                .and_then(|u| u.as_str())
        })
        .ok_or_else(|| "未返回合集归档下载镜像".to_string())?;

    let tmp_guard = crate::util::TempPathGuard::new(crate::util::unique_temp_path(
        &format!("junimobox_col_{slug}"),
        "7z",
    ));
    download_file_to(cdn_url, tmp_guard.path(), None)?;

    let bundle_dir = CollectionStore::bundles_dir().join(format!(
        "{slug}_r{}",
        revision.unwrap_or(0)
    ));
    if bundle_dir.exists() {
        let _ = fs::remove_dir_all(&bundle_dir);
    }
    extract_archive_to_dir(tmp_guard.path(), &bundle_dir)?;
    let col_json = find_collection_json_in(&bundle_dir)
        .ok_or_else(|| "合集归档内缺少 collection.json".to_string())?;
    let raw = fs::read_to_string(&col_json).map_err(|e| format!("读取 collection.json 失败: {e}"))?;
    let bundled_root = col_json.parent().map(|p| p.join("bundled")).filter(|p| p.is_dir());
    parse_collection_json(&raw, Some(slug), revision, bundled_root)
}

// ---------------------------------------------------------------------------
// Background Workers & Archive Installation (with MD5 + FOMOD Preset Support)
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum CollectionImportEvent {
    Loaded(CollectionManifest),
    Failed(String),
}

#[derive(Debug)]
pub enum CollectionWorkerEvent {
    ItemProgress {
        session_id: String,
        item_index: usize,
        label: String,
        ratio: f32,
    },
    ItemInstalled {
        session_id: String,
        item_index: usize,
        installed_dirs: Vec<String>,
        cached_archive: Option<PathBuf>,
    },
    ItemNeedsFomodWizard {
        session_id: String,
        item_index: usize,
        temp_extract_dir: PathBuf,
        content_root: PathBuf,
        fomod_xml: PathBuf,
        fallback_name: String,
        policy: InstallPolicy,
        preset_choices: Option<Vec<FomodStepChoice>>,
        cached_archive: Option<PathBuf>,
    },
    ItemExternalManual {
        session_id: String,
        item_index: usize,
    },
    ItemFailed {
        session_id: String,
        item_index: usize,
        error: String,
    },
    BatchFinished {
        session_id: String,
        paused: bool,
    },
}

pub fn spawn_import_collection_from_link(
    link: NxmCollectionLink,
    api_key: String,
) -> Receiver<CollectionImportEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || match fetch_collection_from_nexus(&link, &api_key) {
        Ok(m) => {
            let _ = tx.send(CollectionImportEvent::Loaded(m));
        }
        Err(e) => {
            let _ = tx.send(CollectionImportEvent::Failed(e));
        }
    });
    rx
}

/// Premium track: auto-download & assemble all pending mods in the collection.
pub fn spawn_premium_batch_install(
    session: CollectionSession,
    api_key: String,
    library_dir: PathBuf,
    keep_old_version: bool,
    cancel: Arc<AtomicBool>,
) -> Receiver<CollectionWorkerEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let session_id = session.id.clone();
        let bundled_root = session.manifest.bundled_root.clone();
        let mut paused = false;

        for (idx, item) in session.items.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                paused = true;
                break;
            }
            if !matches!(
                item.status,
                CollectionItemStatus::Pending
                    | CollectionItemStatus::WaitingUserClick
                    | CollectionItemStatus::Failed(_)
            ) {
                continue;
            }

            match &item.spec.source {
                ModSourceSpec::Browse { .. } | ModSourceSpec::Manual { .. } => {
                    let _ = tx.send(CollectionWorkerEvent::ItemExternalManual {
                        session_id: session_id.clone(),
                        item_index: idx,
                    });
                    continue;
                }
                ModSourceSpec::Bundle { bundled_path } => {
                    let _ = tx.send(CollectionWorkerEvent::ItemProgress {
                        session_id: session_id.clone(),
                        item_index: idx,
                        label: format!("正在安装合集内置组件「{}」…", item.spec.name),
                        ratio: 0.4,
                    });
                    match install_bundled_item(
                        bundled_root.as_deref(), bundled_path, &library_dir, &item.spec, keep_old_version,
                    ) {
                        Ok(dirs) => {
                            let _ = tx.send(CollectionWorkerEvent::ItemInstalled {
                                session_id: session_id.clone(),
                                item_index: idx,
                                installed_dirs: dirs,
                                cached_archive: None,
                            });
                        }
                        Err(e) => {
                            let _ = tx.send(CollectionWorkerEvent::ItemFailed {
                                session_id: session_id.clone(),
                                item_index: idx,
                                error: e,
                            });
                        }
                    }
                    continue;
                }
                ModSourceSpec::Direct { url, .. } => {
                    process_download_and_install_item(
                        &session_id,
                        idx,
                        &item.spec,
                        url,
                        item.cached_archive.as_deref(),
                        &library_dir,
                        keep_old_version,
                        &tx,
                        true,
                    );
                }
                ModSourceSpec::Nexus {
                    mod_id,
                    file_id,
                    ..
                } => {
                    let _ = tx.send(CollectionWorkerEvent::ItemProgress {
                        session_id: session_id.clone(),
                        item_index: idx,
                        label: format!("正在向 Nexus 请求「{}」官方高速下载链接…", item.spec.name),
                        ratio: 0.08,
                    });
                    match fetch_official_nexus_download_url(
                        &item.spec.domain_name,
                        *mod_id,
                        *file_id,
                        &api_key,
                        None,
                        None,
                    ) {
                        Ok(cdn_url) => {
                            process_download_and_install_item(
                                &session_id,
                                idx,
                                &item.spec,
                                &cdn_url,
                                item.cached_archive.as_deref(),
                                &library_dir,
                                keep_old_version,
                                &tx,
                                true,
                            );
                        }
                        Err(e) => {
                            let _ = tx.send(CollectionWorkerEvent::ItemFailed {
                                session_id: session_id.clone(),
                                item_index: idx,
                                error: e,
                            });
                        }
                    }
                }
            }
        }

        let _ = tx.send(CollectionWorkerEvent::BatchFinished {
            session_id,
            paused,
        });
    });
    rx
}

/// Free track: take over an incoming `nxm://` link (with official `key` & `expires`) for a collection item.
pub fn spawn_free_nxm_takeover(
    session_id: String,
    item_index: usize,
    spec: CollectionModSpec,
    link: NxmLink,
    api_key: String,
    library_dir: PathBuf,
    keep_old_version: bool,
) -> Receiver<CollectionWorkerEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(CollectionWorkerEvent::ItemProgress {
            session_id: session_id.clone(),
            item_index,
            label: format!("已接管 nxm:// 授权，正在获取「{}」下载地址…", spec.name),
            ratio: 0.10,
        });
        match fetch_official_nexus_download_url(
            &link.game_domain,
            link.mod_id,
            link.file_id,
            &api_key,
            link.key.as_deref(),
            link.expires.as_deref(),
        ) {
            Ok(cdn_url) => {
                process_download_and_install_item(
                    &session_id,
                    item_index,
                    &spec,
                    &cdn_url,
                    None,
                    &library_dir,
                    keep_old_version,
                    &tx,
                    false,
                );
            }
            Err(e) => {
                let _ = tx.send(CollectionWorkerEvent::ItemFailed {
                    session_id: session_id.clone(),
                    item_index,
                    error: e,
                });
            }
        }
        let _ = tx.send(CollectionWorkerEvent::BatchFinished {
            session_id,
            paused: false,
        });
    });
    rx
}

/// Single-item direct download (for `Direct` source in Free mode or single-item retry).
pub fn spawn_single_direct_install(
    session_id: String,
    item_index: usize,
    spec: CollectionModSpec,
    url: String,
    library_dir: PathBuf,
    keep_old_version: bool,
) -> Receiver<CollectionWorkerEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        process_download_and_install_item(
            &session_id,
            item_index,
            &spec,
            &url,
            None,
            &library_dir,
            keep_old_version,
            &tx,
            false,
        );
        let _ = tx.send(CollectionWorkerEvent::BatchFinished {
            session_id,
            paused: false,
        });
    });
    rx
}

#[allow(clippy::too_many_arguments)]
fn process_download_and_install_item(
    session_id: &str,
    item_index: usize,
    spec: &CollectionModSpec,
    cdn_url: &str,
    existing_cache: Option<&Path>,
    library_dir: &Path,
    keep_old_version: bool,
    tx: &Sender<CollectionWorkerEvent>,
    auto_fomod_default_if_no_preset: bool,
) {
    let expected_md5 = spec.source.expected_md5();
    let cache_path = if let Some(p) = existing_cache.filter(|p| p.is_file()) {
        p.to_path_buf()
    } else {
        let dl_dir = CollectionStore::downloads_dir();
        let _ = fs::create_dir_all(&dl_dir);
        let ext = guess_archive_ext(cdn_url);
        let base_key = match &spec.source {
            ModSourceSpec::Nexus { mod_id, file_id, .. } => format!("nexus_{mod_id}_{file_id}"),
            _ => format!(
                "ext_{}_{}",
                normalize_mod_key(&spec.name).chars().take(20).collect::<String>(),
                item_index
            ),
        };
        let dst = dl_dir.join(format!("{base_key}.{ext}"));

        // Reuse already-downloaded file if MD5 matches
        let mut need_download = true;
        if dst.is_file() {
            if let Some(exp) = expected_md5.filter(|s| !s.trim().is_empty()) {
                if md5_file(&dst)
                    .map(|actual| actual.eq_ignore_ascii_case(exp.trim()))
                    .unwrap_or(false)
                {
                    need_download = false;
                }
            }
        }

        if need_download {
            let sid = session_id.to_string();
            let name = spec.name.clone();
            let tx_c = tx.clone();
            let mut progress_cb = move |got: u64, total: u64| {
                let ratio = if total > 0 {
                    0.15 + (got as f32 / total as f32).clamp(0.0, 1.0) * 0.65
                } else {
                    0.45
                };
                let label = if total > 0 {
                    format!(
                        "正在下载「{name}」({:.1} / {:.1} MB)…",
                        got as f64 / 1_048_576.0,
                        total as f64 / 1_048_576.0
                    )
                } else {
                    format!("正在下载「{name}」({:.1} MB)…", got as f64 / 1_048_576.0)
                };
                let _ = tx_c.send(CollectionWorkerEvent::ItemProgress {
                    session_id: sid.clone(),
                    item_index,
                    label,
                    ratio,
                });
            };
            if let Err(e) = download_file_to(cdn_url, &dst, Some(&mut progress_cb)) {
                let _ = tx.send(CollectionWorkerEvent::ItemFailed {
                    session_id: session_id.to_string(),
                    item_index,
                    error: e,
                });
                return;
            }
        }
        dst
    };

    install_cached_archive_for_item(
        session_id,
        item_index,
        spec,
        &cache_path,
        library_dir,
        keep_old_version,
        tx,
        auto_fomod_default_if_no_preset,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn install_cached_archive_for_item(
    session_id: &str,
    item_index: usize,
    spec: &CollectionModSpec,
    archive_path: &Path,
    library_dir: &Path,
    keep_old_version: bool,
    tx: &Sender<CollectionWorkerEvent>,
    auto_fomod_default_if_no_preset: bool,
) {
    if let Some(exp) = spec.source.expected_md5().filter(|s| !s.trim().is_empty()) {
        let _ = tx.send(CollectionWorkerEvent::ItemProgress {
            session_id: session_id.to_string(),
            item_index,
            label: format!("正在校验「{}」文件完整性 (MD5)…", spec.name),
            ratio: 0.84,
        });
        match md5_file(archive_path) {
            Ok(actual) if actual.eq_ignore_ascii_case(exp.trim()) => {}
            Ok(actual) => {
                let _ = tx.send(CollectionWorkerEvent::ItemFailed {
                    session_id: session_id.to_string(),
                    item_index,
                    error: format!("MD5 校验不匹配（预期 {exp}，实际 {actual}）"),
                });
                return;
            }
            Err(e) => {
                let _ = tx.send(CollectionWorkerEvent::ItemFailed {
                    session_id: session_id.to_string(),
                    item_index,
                    error: format!("读取文件计算 MD5 失败: {e}"),
                });
                return;
            }
        }
    }

    let _ = tx.send(CollectionWorkerEvent::ItemProgress {
        session_id: session_id.to_string(),
        item_index,
        label: format!("正在解压并装配「{}」…", spec.name),
        ratio: 0.90,
    });

    let policy = spec.install_policy(keep_old_version);
    let result = match install_archive_or_prepare_fomod(archive_path, library_dir, policy) {
        Ok(ArchiveInstallOutcome::Installed(dirs)) => Ok(dirs),
        Ok(ArchiveInstallOutcome::NeedsFomod {
            temp_extract_dir, content_root, fomod_xml, ..
        }) => {
            let mut guard = crate::util::TempPathGuard::new(temp_extract_dir.clone());
            if spec.fomod_choices.is_none() && !auto_fomod_default_if_no_preset {
                if tx.send(CollectionWorkerEvent::ItemNeedsFomodWizard {
                    session_id: session_id.to_string(),
                    item_index,
                    temp_extract_dir,
                    content_root,
                    fomod_xml,
                    fallback_name: spec.name.clone(),
                    policy,
                    preset_choices: None,
                    cached_archive: Some(archive_path.to_path_buf()),
                }).is_ok() {
                    guard.disarm();
                }
                return;
            }
            // A failed FOMOD install (including a failed backup) must not fall
            // through to a second attempt installing the raw, unselected package.
            install_collection_fomod(spec, &content_root, &fomod_xml, library_dir, policy)
        }
        Err(e) => Err(e),
    };
    let event = match result {
        Ok(installed_dirs) => CollectionWorkerEvent::ItemInstalled {
            session_id: session_id.to_string(),
            item_index,
            installed_dirs,
            cached_archive: Some(archive_path.to_path_buf()),
        },
        Err(error) => CollectionWorkerEvent::ItemFailed {
            session_id: session_id.to_string(),
            item_index,
            error,
        },
    };
    let _ = tx.send(event);
}

fn install_collection_fomod(
    spec: &CollectionModSpec,
    content_root: &Path,
    fomod_xml: &Path,
    library_dir: &Path,
    policy: InstallPolicy,
) -> Result<Vec<String>, String> {
    let mut state = FomodWizardState::new(parse_fomod_file(fomod_xml)?);
    if let Some(presets) = &spec.fomod_choices {
        state.apply_collection_choices(presets);
    }
    execute_fomod_install(content_root, &state, library_dir, &spec.name, policy)
}

fn install_bundled_item(
    bundled_root: Option<&Path>,
    bundled_path: &str,
    library_dir: &Path,
    spec: &CollectionModSpec,
    keep_old_version: bool,
) -> Result<Vec<String>, String> {
    let root = bundled_root.ok_or_else(|| "缺少合集内置 bundled 目录".to_string())?;
    let clean_rel = bundled_path.replace('\\', "/");
    let mut safe_rel = PathBuf::new();
    for comp in Path::new(&clean_rel).components() {
        match comp {
            std::path::Component::Normal(seg) => safe_rel.push(seg),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir
            | std::path::Component::RootDir
            | std::path::Component::Prefix(_) => {
                return Err(format!("非法合集内置路径（拒绝越权访问）: {bundled_path}"));
            }
        }
    }
    if safe_rel.as_os_str().is_empty() {
        return Err(format!("合集内置路径为空: {bundled_path}"));
    }
    let src = root.join(&safe_rel);
    if !src.exists() {
        return Err(format!("合集内置路径不存在: {bundled_path}"));
    }
    let canon_root = fs::canonicalize(root).map_err(|e| format!("解析 bundled 目录失败: {e}"))?;
    let canon_src = fs::canonicalize(&src).map_err(|e| format!("解析内置文件路径失败: {e}"))?;
    if !canon_src.starts_with(&canon_root) {
        return Err(format!("非法合集内置路径（符号链接越界）: {bundled_path}"));
    }
    let policy = spec.install_policy(keep_old_version);
    if canon_src.is_dir() {
        let name = canon_src.file_name().and_then(|n| n.to_str()).ok_or("无法识别文件夹名称")?;
        return install_managed_folders(&[(&canon_src, name)], library_dir, policy);
    }
    match install_archive_or_prepare_fomod(&canon_src, library_dir, policy)? {
        ArchiveInstallOutcome::Installed(dirs) => Ok(dirs),
        ArchiveInstallOutcome::NeedsFomod {
            temp_extract_dir, content_root, fomod_xml, ..
        } => {
            let _guard = crate::util::TempPathGuard::new(temp_extract_dir);
            install_collection_fomod(spec, &content_root, &fomod_xml, library_dir, policy)
        }
    }
}

fn guess_archive_ext(url: &str) -> &'static str {
    let path = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    if path.ends_with(".7z") {
        "7z"
    } else if path.ends_with(".rar") {
        "rar"
    } else if path.ends_with(".tar.gz") {
        "tar.gz"
    } else {
        "zip"
    }
}

fn download_file_to(
    url: &str,
    dst: &Path,
    mut on_progress: Option<&mut dyn FnMut(u64, u64)>,
) -> Result<(), String> {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建下载目录失败: {e}"))?;
    }
    let resp = http_agent(120)
        .get(url.trim())
        .set("User-Agent", crate::util::APP_USER_AGENT)
        .call()
        .map_err(|e| format!("下载请求失败: {e}"))?;
    let total: u64 = resp
        .header("Content-Length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let tmp = dst.with_extension("part");
    let mut reader = resp.into_reader();
    let mut out = File::create(&tmp).map_err(|e| format!("创建下载临时文件失败: {e}"))?;
    let mut buf = [0u8; 32 * 1024];
    let mut got: u64 = 0;
    let mut last_report: u64 = 0;
    let copy_res: Result<(), String> = (|| {
        loop {
            let n = reader.read(&mut buf).map_err(|e| format!("下载中断: {e}"))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n])
                .map_err(|e| format!("写入下载文件失败: {e}"))?;
            got += n as u64;
            if let Some(cb) = on_progress.as_deref_mut() {
                if got - last_report >= 128 * 1024 || got == total {
                    last_report = got;
                    cb(got, total);
                }
            }
        }
        Ok(())
    })();
    drop(out);
    if let Err(e) = copy_res {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if dst.exists() {
        let _ = fs::remove_file(dst);
    }
    fs::rename(&tmp, dst).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("保存下载文件失败: {e}")
    })?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Pure-Rust RFC 1321 MD5 (zero external dependencies, zero GPL)
// ---------------------------------------------------------------------------

pub fn md5_file(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Md5State::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize_hex())
}

#[cfg(test)]
pub fn md5_bytes(data: &[u8]) -> String {
    let mut h = Md5State::new();
    h.update(data);
    h.finalize_hex()
}

struct Md5State {
    a: u32,
    b: u32,
    c: u32,
    d: u32,
    total_len: u64,
    buf: [u8; 64],
    buf_len: usize,
}

impl Md5State {
    fn new() -> Self {
        Self {
            a: 0x6745_2301,
            b: 0xefcd_ab89,
            c: 0x98ba_dcfe,
            d: 0x1032_5476,
            total_len: 0,
            buf: [0; 64],
            buf_len: 0,
        }
    }

    fn update(&mut self, mut input: &[u8]) {
        self.total_len = self.total_len.wrapping_add(input.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(input.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&input[..take]);
            self.buf_len += take;
            input = &input[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.process_block(&block);
                self.buf_len = 0;
            }
        }
        while input.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&input[..64]);
            self.process_block(&block);
            input = &input[64..];
        }
        if !input.is_empty() {
            self.buf[..input.len()].copy_from_slice(input);
            self.buf_len = input.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len.wrapping_mul(8);
        self.update(&[0x80]);
        let pad_zeros = if self.buf_len <= 56 {
            56 - self.buf_len
        } else {
            120 - self.buf_len
        };
        let zeros = [0u8; 64];
        let mut rem = pad_zeros;
        while rem > 0 {
            let n = rem.min(64);
            self.update(&zeros[..n]);
            rem -= n;
        }
        self.update(&bit_len.to_le_bytes());
        let mut out = String::with_capacity(32);
        for word in [self.a, self.b, self.c, self.d] {
            for b in word.to_le_bytes() {
                use std::fmt::Write;
                let _ = write!(&mut out, "{b:02x}");
            }
        }
        out
    }

    fn process_block(&mut self, block: &[u8; 64]) {
        const S: [u32; 64] = [
            7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20,
            5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
            6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
        ];
        const K: [u32; 64] = [
            0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613,
            0xfd469501, 0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193,
            0xa679438e, 0x49b40821, 0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d,
            0x02441453, 0xd8a1e681, 0xe7d3fbc8, 0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed,
            0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a, 0xfffa3942, 0x8771f681, 0x6d9d6122,
            0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70, 0x289b7ec6, 0xeaa127fa,
            0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665, 0xf4292244,
            0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
            0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb,
            0xeb86d391,
        ];
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (self.a, self.b, self.c, self.d);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        self.a = self.a.wrapping_add(a);
        self.b = self.b.wrapping_add(b);
        self.c = self.c.wrapping_add(c);
        self.d = self.d.wrapping_add(d);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::ModCategory;

    #[test]
    fn parses_nxm_and_web_collection_links() {
        let nxm = parse_nxm_collection_url(
            "nxm://stardewvalley/collections/tckf0m/revisions/12?key=xyz&expires=1999999999",
        )
        .expect("parse nxm collection");
        assert_eq!(nxm.game_domain, "stardewvalley");
        assert_eq!(nxm.slug, "tckf0m");
        assert_eq!(nxm.revision, Some(12));
        assert_eq!(nxm.key.as_deref(), Some("xyz"));

        let latest =
            parse_nxm_collection_url("nxm://stardewvalley/collections/tckf0m/revisions/latest")
                .expect("parse latest");
        assert_eq!(latest.revision, None);

        let web = parse_nexus_collection_web_url(
            "https://next.nexusmods.com/stardewvalley/collections/tckf0m?tab=mods",
        )
        .expect("parse web url");
        assert_eq!(web.game_domain, "stardewvalley");
        assert_eq!(web.slug, "tckf0m");
    }

    #[test]
    fn parses_collection_json_and_matches_local_mods() {
        let json = r#"{
          "info": {
            "name": "Stardew Valley VERY Expanded",
            "author": "Community",
            "domainName": "stardewvalley",
            "summary": "Mega expansion pack"
          },
          "mods": [
            {
              "name": "Content Patcher",
              "version": "2.4.0",
              "optional": false,
              "domainName": "stardewvalley",
              "source": {
                "type": "nexus",
                "modId": 1915,
                "fileId": 110001,
                "md5": "d41d8cd98f00b204e9800998ecf8427e"
              }
            },
            {
              "name": "Vibrant Recolor",
              "version": "1.2",
              "optional": true,
              "domainName": "stardewvalley",
              "source": {
                "type": "browse",
                "url": "https://example.com/recolor"
              },
              "choices": {
                "type": "fomod",
                "options": [
                  {
                    "name": "Palette",
                    "groups": [
                      { "name": "Theme", "choices": [{ "name": "Warm", "idx": 0 }] }
                    ]
                  }
                ]
              }
            }
          ]
        }"#;
        let manifest = parse_collection_json(json, Some("svve"), Some(5), None).unwrap();
        assert_eq!(manifest.name, "Stardew Valley VERY Expanded");
        assert_eq!(manifest.mods.len(), 2);
        assert!(manifest.mods[1].fomod_choices.is_some());

        let local = vec![ModEntry {
            dir_name: "ContentPatcher".into(),
            path: PathBuf::from("/tmp/ContentPatcher"),
            enabled: true,
            name: "Content Patcher".into(),
            author: "Pathoschild".into(),
            version: "2.4.0".into(),
            description: String::new(),
            unique_ids: vec!["Pathoschild.ContentPatcher".into()],
            required_deps: Vec::new(),
            missing_deps: Vec::new(),
            nexus_id: Some(1915),
            cover_nexus_id: None,
            category: ModCategory::Framework,
            translations: Vec::new(),
            attached_translations: Vec::new(),
            is_unmatched_translation: false,
            search_haystack: String::new(),
            has_config_json: false,
            has_previewable_skins: false,
            modified_unix: 0,
        }];

        let session = CollectionSession::from_manifest(manifest, &local);
        assert_eq!(session.items[0].status, CollectionItemStatus::Installed);
        assert!(matches!(
            session.items[0].local_match,
            LocalMatchKind::Exact { .. }
        ));
        assert_eq!(session.items[1].status, CollectionItemStatus::SkippedOptional);
    }

    #[test]
    fn computes_rfc1321_md5_vectors() {
        assert_eq!(md5_bytes(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(md5_bytes(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(
            md5_bytes(b"message digest"),
            "f96b697d7cb7938d525a2f31aaf161d0"
        );
    }

    fn test_spec() -> CollectionModSpec {
        serde_json::from_str(r#"{
            "index": 0, "name": "Example", "source": {"kind":"Nexus", "mod_id":42, "file_id":1}
        }"#).unwrap()
    }

    fn package(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, body) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(body.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn collection_archive_tracks_manifest_and_rejects_wrong_nexus_project() {
        let base = crate::util::unique_temp_path("junimobox_collection_managed", "");
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let lib = base.join("library");
        let old = lib.join("Renamed");
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("manifest.json"), r#"{"UniqueID":"example.Mod","UpdateKeys":["Nexus:42"]}"#).unwrap();
        fs::write(old.join("config.json"), "user").unwrap();
        fs::write(old.join("obsolete.dll"), "old").unwrap();
        let zip = base.join("nexus_42_1.zip");
        package(&zip, &[("Changed/manifest.json", r#"{"UniqueID":"example.Mod","Version":"2.0"}"#)]);
        let install = |spec: &CollectionModSpec| {
            let (tx, rx) = mpsc::channel();
            install_cached_archive_for_item("test", 0, spec, &zip, &lib, false, &tx, false);
            rx.try_iter().last().unwrap()
        };
        let mut other = test_spec();
        if let ModSourceSpec::Nexus { mod_id, .. } = &mut other.source {
            *mod_id = 99;
        }
        assert!(matches!(install(&other), CollectionWorkerEvent::ItemFailed { .. }));
        assert!(old.join("obsolete.dll").exists());
        assert!(matches!(
            install(&test_spec()), CollectionWorkerEvent::ItemInstalled { installed_dirs, .. }
                if installed_dirs == ["Renamed"]
        ));
        assert_eq!(fs::read_to_string(old.join("config.json")).unwrap(), "user");
        assert!(!old.join("obsolete.dll").exists());
        assert_eq!(fs::read_dir(lib).unwrap().count(), 1);
    }

    #[test]
    fn collection_allows_distinct_nexus_siblings_but_rejects_overlapping_fomod_outputs() {
        let base = crate::util::unique_temp_path("junimobox_collection_siblings", "");
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let lib = base.join("library");
        fs::create_dir_all(lib.join("Existing")).unwrap();
        let manifest_a = r#"{"UniqueID":"author.A","UpdateKeys":["Nexus:42"]}"#;
        let manifest_b = r#"{"UniqueID":"author.B","UpdateKeys":["Nexus:42"]}"#;
        fs::write(lib.join("Existing/manifest.json"), manifest_a).unwrap();
        fs::write(lib.join("Existing/old.txt"), "old").unwrap();
        let zip = base.join("sibling.zip");
        let install = || {
            let (tx, rx) = mpsc::channel();
            install_cached_archive_for_item("test", 0, &test_spec(), &zip, &lib, false, &tx, true);
            rx.try_iter().last().unwrap()
        };
        package(&zip, &[("Sibling/manifest.json", manifest_b)]);
        assert!(matches!(install(), CollectionWorkerEvent::ItemInstalled { installed_dirs, .. }
            if installed_dirs == ["Sibling"]));
        package(&zip, &[
            ("fomod/ModuleConfig.xml", r#"<config><requiredInstallFiles>
                <folder source="Core" destination="First" />
                <folder source="Core" destination="Second" />
            </requiredInstallFiles></config>"#),
            ("Core/manifest.json", manifest_a),
        ]);
        assert!(matches!(install(), CollectionWorkerEvent::ItemFailed { .. }));
        assert_eq!(fs::read_to_string(lib.join("Existing/old.txt")).unwrap(), "old");
        assert_eq!(fs::read_to_string(lib.join("Sibling/manifest.json")).unwrap(), manifest_b);
        assert_eq!(fs::read_dir(lib).unwrap().count(), 2);
    }

    #[test]
    fn collection_history_covers_cached_bundle_and_fomod_entry_points() {
        // The vault lives under AppConfig's process-wide data root. Use a child
        // process so this test never rewrites HOME for concurrent tests.
        const CHILD_HOME: &str = "JUNIMO_COLLECTION_TEST_HOME";
        let Some(home) = std::env::var_os(CHILD_HOME) else {
            let home = crate::util::unique_temp_path("junimobox_collection_vault", "");
            fs::create_dir(&home).unwrap();
            let _guard = crate::util::TempPathGuard::new(home.clone());
            let output = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "collections::tests::collection_history_covers_cached_bundle_and_fomod_entry_points"])
                .env(CHILD_HOME, &home)
                .env("HOME", &home)
                .env("APPDATA", &home)
                .env("USERPROFILE", &home)
                .output().unwrap();
            assert!(output.status.success(), "{output:?}");
            assert!(home.join("checked").is_file());
            return;
        };
        let home = PathBuf::from(home);
        let vault = crate::mod_versions::mod_vault_root("test.History");
        assert!(vault.starts_with(&home), "test vault must be isolated");
        let lib = home.join("library");
        let active = lib.join("LocalName");
        let bundle = home.join("bundled");
        let manifest = |n| format!(r#"{{"UniqueID":"test.History","Version":"{n}","UpdateKeys":["Nexus:42"]}}"#);
        fs::create_dir_all(&active).unwrap();
        fs::create_dir_all(bundle.join("Pack")).unwrap();
        fs::write(active.join("manifest.json"), manifest(1)).unwrap();
        fs::write(active.join("config.json"), "user").unwrap();
        fs::write(bundle.join("Pack/manifest.json"), manifest(2)).unwrap();
        package(&bundle.join("update.zip"), &[("Pack/manifest.json", &manifest(3))]);
        let session = CollectionSession::from_manifest(serde_json::from_value(serde_json::json!({
            "id": "test", "name": "Test", "bundled_root": bundle,
            "mods": [
                {"index":0, "name":"Folder", "source":{"kind":"Bundle","bundled_path":"Pack"}},
                {"index":1, "name":"Archive", "source":{"kind":"Bundle","bundled_path":"update.zip"}}
            ]
        })).unwrap(), &[]);
        let events = spawn_premium_batch_install(
            session, String::new(), lib.clone(), true, Arc::new(AtomicBool::new(false)),
        );
        let mut installed = 0;
        for event in events {
            match event {
                CollectionWorkerEvent::ItemInstalled { installed_dirs, .. } => {
                    assert_eq!(installed_dirs, ["LocalName"]);
                    installed += 1;
                }
                CollectionWorkerEvent::ItemFailed { error, .. } => panic!("{error}"),
                _ => {}
            }
        }
        assert_eq!(installed, 2);
        let zip = home.join("download.zip");
        let install = |keep, auto| {
            let (tx, rx) = mpsc::channel();
            install_cached_archive_for_item("test", 0, &test_spec(), &zip, &lib, keep, &tx, auto);
            rx.try_iter().last().unwrap()
        };
        package(&zip, &[("Different/manifest.json", &manifest(4))]);
        assert!(matches!(install(true, false), CollectionWorkerEvent::ItemInstalled { .. }));
        let fomod = |version, dest: &str| {
            let xml = format!(r#"<config><requiredInstallFiles>
                <folder source="Core" destination="{dest}" />
            </requiredInstallFiles></config>"#);
            package(&zip, &[("fomod/ModuleConfig.xml", &xml), ("Core/manifest.json", &manifest(version))]);
        };
        fomod(5, "");
        assert!(matches!(install(true, true), CollectionWorkerEvent::ItemInstalled { .. }));
        fomod(6, "Named");
        let CollectionWorkerEvent::ItemNeedsFomodWizard {
            temp_extract_dir, content_root, fomod_xml, policy, ..
        } = install(true, false) else { panic!("wizard not opened") };
        let _guard = crate::util::TempPathGuard::new(temp_extract_dir);
        let state = FomodWizardState::new(parse_fomod_file(&fomod_xml).unwrap());
        let dirs = execute_fomod_install(&content_root, &state, &lib, "Named", policy).unwrap();
        assert_eq!(dirs, ["LocalName"]);
        fomod(7, "Named");
        assert!(matches!(install(false, true), CollectionWorkerEvent::ItemInstalled { .. }));
        assert_eq!(fs::read_to_string(active.join("manifest.json")).unwrap(), manifest(7));
        assert_eq!(fs::read_to_string(active.join("config.json")).unwrap(), "user");
        for n in 1..=5 {
            let archived = vault.join(n.to_string()).join("payload/manifest.json");
            assert_eq!(fs::read_to_string(archived).unwrap(), manifest(n));
        }
        assert!(!vault.join("6").exists(), "history was disabled");
        assert_eq!(fs::read_dir(lib).unwrap().count(), 1);
        fs::write(home.join("checked"), "").unwrap();
    }

    #[test]
    fn failed_automatic_fomod_does_not_install_unselected_archive() {
        let base = crate::util::unique_temp_path("junimobox_collection_fomod", "");
        let _guard = crate::util::TempPathGuard::new(base.clone());
        let lib = base.join("library");
        fs::create_dir_all(&lib).unwrap();
        let zip = base.join("automatic.zip");
        package(&zip, &[
            ("fomod/ModuleConfig.xml", r#"<config><requiredInstallFiles>
                <folder source="Missing" destination="Example" />
            </requiredInstallFiles></config>"#),
            ("Unused/manifest.json", r#"{"UniqueID":"example.Unused"}"#),
        ]);
        let (tx, rx) = mpsc::channel();
        install_cached_archive_for_item("test", 0, &test_spec(), &zip, &lib, true, &tx, true);
        assert!(matches!(rx.try_iter().last(), Some(CollectionWorkerEvent::ItemFailed { .. })));
        assert_eq!(fs::read_dir(lib).unwrap().count(), 0);
    }

    #[test]
    fn install_bundled_item_rejects_path_traversal() {
        let base = std::env::temp_dir().join(format!("junimobox_bundled_sec_{}", std::process::id()));
        let bundled = base.join("bundled");
        let lib = base.join("lib");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&bundled).unwrap();
        fs::create_dir_all(&lib).unwrap();

        assert!(install_bundled_item(Some(&bundled), "../secret.zip", &lib, &test_spec(), true).is_err());
        assert!(install_bundled_item(Some(&bundled), "/etc/passwd", &lib, &test_spec(), true).is_err());
        assert!(install_bundled_item(Some(&bundled), "sub/../../escape", &lib, &test_spec(), true).is_err());

        let _ = fs::remove_dir_all(&base);
    }
}
