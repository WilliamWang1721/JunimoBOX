use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GameKind {
    Steam,
    Gog,
    Standalone,
}

impl GameKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Steam => "Steam 正版",
            Self::Gog => "GOG 版本",
            Self::Standalone => "非 Steam / 独立版",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameInstallEntry {
    pub id: String,
    pub name: String,
    pub game_dir: PathBuf,
    pub kind: GameKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModLibraryEntry {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BackupTier {
    /// 轻量：仅在 Mod 变动或切换方案时备份
    Breeze,
    /// 标准：启动前 + Mod 变动时备份（推荐）
    Harvest,
    /// 高频：启动前 + Mod 变动 + 定时快照
    Iridium,
    /// 自定义
    Custom,
}

impl BackupTier {
    pub fn label(self) -> &'static str {
        match self {
            Self::Breeze => "轻量（仅变动时）",
            Self::Harvest => "标准（推荐）",
            Self::Iridium => "高频（定时快照）",
            Self::Custom => "自定义",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupSettings {
    pub tier: BackupTier,
    pub on_launch: bool,
    pub on_mod_action: bool,
    pub periodic_enabled: bool,
    pub periodic_minutes: u32,
    pub max_keep: usize,
    pub custom_backup_dir: Option<PathBuf>,
}

impl Default for BackupSettings {
    fn default() -> Self {
        Self {
            tier: BackupTier::Harvest,
            on_launch: true,
            on_mod_action: true,
            periodic_enabled: false,
            periodic_minutes: 20,
            max_keep: 8,
            custom_backup_dir: None,
        }
    }
}

impl BackupSettings {
    pub fn apply_tier(&mut self, tier: BackupTier) {
        self.tier = tier;
        match tier {
            BackupTier::Breeze => {
                self.on_launch = false;
                self.on_mod_action = true;
                self.periodic_enabled = false;
                self.periodic_minutes = 30;
            }
            BackupTier::Harvest => {
                self.on_launch = true;
                self.on_mod_action = true;
                self.periodic_enabled = false;
                self.periodic_minutes = 20;
            }
            BackupTier::Iridium => {
                self.on_launch = true;
                self.on_mod_action = true;
                self.periodic_enabled = true;
                self.periodic_minutes = 15;
            }
            BackupTier::Custom => {}
        }
    }
}

/// How JunimoBox's in-game mod settings hub (Junimo Config) works. The companion
/// always keeps its own UniqueID (`JunimoBox.Companion`) in every mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigBridgeMode {
    /// The standalone config-menu mod is installed and used in game; the companion
    /// copies every registration so JunimoBox can read and write the same settings.
    #[serde(alias = "mirror")]
    Sync,
    /// No standalone config-menu mod: the companion answers other mods' requests for
    /// the config-menu API itself, so their settings still show in JunimoBox.
    #[serde(alias = "builtin")]
    Standalone,
    /// Turn JunimoBox's settings hub off entirely.
    Off,
}

impl ConfigBridgeMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Sync => "祝尼魔设置中心：同步模式",
            Self::Standalone => "祝尼魔设置中心：独立模式",
            Self::Off => "祝尼魔设置中心：已关闭",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UpdateChannel {
    #[default]
    Stable,
    Preview,
    Nightly,
}

impl UpdateChannel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Stable => "正式版 (Stable)",
            Self::Preview => "预览版 (Preview)",
            Self::Nightly => "每夜版 (Nightly)",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HomeTileConfig {
    pub id: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_span_w")]
    pub span_w: usize,
    #[serde(default = "default_span_h")]
    pub span_h: usize,
}

fn default_span_w() -> usize { 2 }
fn default_span_h() -> usize { 1 }

pub fn default_home_layout() -> Vec<HomeTileConfig> {
    vec![
        HomeTileConfig { id: "hero".into(), enabled: true, span_w: 2, span_h: 2 },
        HomeTileConfig { id: "rest".into(), enabled: true, span_w: 2, span_h: 2 },
        HomeTileConfig { id: "features".into(), enabled: true, span_w: 4, span_h: 2 },
        HomeTileConfig { id: "digest".into(), enabled: true, span_w: 2, span_h: 1 },
        HomeTileConfig { id: "wiki".into(), enabled: true, span_w: 2, span_h: 1 },
        HomeTileConfig { id: "monitor".into(), enabled: true, span_w: 2, span_h: 2 },
        HomeTileConfig { id: "smapi".into(), enabled: true, span_w: 1, span_h: 1 },
        HomeTileConfig { id: "terminal".into(), enabled: true, span_w: 3, span_h: 1 },
        HomeTileConfig { id: "loaded".into(), enabled: true, span_w: 2, span_h: 2 },
        HomeTileConfig { id: "profiler".into(), enabled: true, span_w: 2, span_h: 2 },
        HomeTileConfig { id: "gmcm".into(), enabled: true, span_w: 4, span_h: 2 },
    ]
}


/// Network routing mode for Stardew Valley Wiki requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WikiNetworkMode {
    /// Try direct connection first (bypassing dirty proxy exits), then fall back to proxy.
    #[default]
    Auto,
    /// Force direct connection without any proxy (`--noproxy '*'`).
    Direct,
    /// Route through system proxy or user-configured custom proxy URL.
    Proxy,
}

/// Display mode when searching and browsing Wiki entries across multiple sources.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WikiDisplayMode {
    /// Default: aggregate all enabled wiki sources and merge same-title entries with version switcher.
    #[default]
    Aggregate,
    /// Only search and display the explicitly selected wiki source(s).
    Selected,
}

/// User-defined custom MediaWiki source configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomWikiSource {
    pub id: String,
    pub name: String,
    pub api_url: String,
    #[serde(default)]
    pub article_base_url: String,
    #[serde(default = "default_wiki_lang")]
    pub lang: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

/// Choose how action buttons on Classic Mod cards are labeled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ClassicModActionDisplay {
    #[default]
    IconOnly,
    TextOnly,
    IconAndText,
}

impl ClassicModActionDisplay {
    pub const OPTIONS: [Self; 3] = [Self::IconOnly, Self::TextOnly, Self::IconAndText];

    pub fn label(self) -> &'static str {
        match self {
            Self::IconOnly => "仅图标",
            Self::TextOnly => "仅文字",
            Self::IconAndText => "图标和文字",
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct AppConfig {
    /// Device-local preference. Never export device paths via cloud config.
    #[serde(skip)]
    pub primary_save: Option<crate::primary_save::PrimarySave>,
    pub game_dir: Option<PathBuf>,
    pub mods_dir: Option<PathBuf>,
    #[serde(default)]
    pub games: Vec<GameInstallEntry>,
    #[serde(default)]
    pub active_game_id: Option<String>,
    #[serde(default)]
    pub libraries: Vec<ModLibraryEntry>,
    #[serde(default)]
    pub active_library_id: Option<String>,
    #[serde(default)]
    pub nexus_api_key: String,
    #[serde(default)]
    pub nexus_is_premium: Option<bool>,
    #[serde(default)]
    pub nexus_username: String,
    #[serde(default)]
    pub nexus_session_cookie: String,
    #[serde(default)]
    pub nexus_open_all_at_once: bool,
    #[serde(default)]
    pub onboarding_dismissed: bool,
    /// Spotlight feature tour has been completed or skipped at least once.
    #[serde(default)]
    pub feature_tour_done: bool,
    #[serde(default)]
    pub backup: BackupSettings,
    #[serde(default)]
    pub extra_save_dirs: Vec<PathBuf>,
    #[serde(default)]
    pub import_prefer_file_tree: bool,
    #[serde(default)]
    pub auto_translate_zh: bool,
    #[serde(default)]
    pub auto_translate_mod_labels: bool,
    #[serde(default = "default_true")]
    pub show_mod_profiler: bool,
    #[serde(default)]
    pub enable_debug_mode: bool,
    #[serde(default = "default_true")]
    pub auto_switch_english_ime: bool,
    #[serde(default = "default_theme_id")]
    pub active_theme_id: String,
    #[serde(default)]
    pub classic_mod_action_display: ClassicModActionDisplay,
    #[cfg(any(target_os = "macos", test))]
    #[serde(default)]
    pub mac_classic_titlebar: bool,
    #[cfg(any(target_os = "macos", test))]
    #[serde(default)]
    pub mac_titlebar_reduce_motion: bool,
    #[serde(default = "default_wiki_lang")]
    pub wiki_lang: String,
    #[serde(default = "default_true", alias = "enable_vfs_beta")]
    pub enable_vfs: bool,
    /// Opt-in: the Companion Mod (local 127.0.0.1 gateway inside the game) is only installed after the user enables it.
    #[serde(default)]
    pub enable_companion_mod: bool,
    #[serde(default)]
    pub companion_ingame_hud: bool,
    #[serde(default)]
    pub god_mode_enabled: bool,
    #[serde(default = "default_ui_lang")]
    pub ui_lang: String,
    #[serde(default = "default_home_layout")]
    pub home_layout: Vec<HomeTileConfig>,
    #[serde(default = "default_compat_sync_hours")]
    pub compat_sync_interval_hours: u32,
    #[serde(default)]
    pub last_compat_sync_epoch: u64,
    #[serde(default = "default_wiki_font_preset")]
    pub wiki_font_preset: String,
    #[serde(default = "default_wiki_font_size")]
    pub wiki_font_size: f32,
    #[serde(default)]
    pub wiki_letter_spacing: f32,
    #[serde(default)]
    pub seen_view_guides: Vec<String>,
    #[serde(default)]
    pub cloud_sync: crate::cloud_sync::CloudSyncConfig,
    #[serde(default = "default_true")]
    pub timelapse_auto_capture: bool,
    /// User's choice for resolving a conflict with a standalone config-menu mod.
    /// `None` = not decided yet (the conflict dialog asks when one is detected).
    #[serde(default)]
    pub config_bridge_mode: Option<ConfigBridgeMode>,
    /// Last app version whose changelog modal the user has acknowledged.
    #[serde(default)]
    pub last_seen_changelog_version: String,
    /// Kept separate from changelog and update-channel choices.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub acknowledged_companion_notice_version: String,
    /// User-configured default output directory for screenshots and exported files.
    #[serde(default)]
    pub default_save_dir: Option<PathBuf>,
    /// When installing a new version of an existing Mod, archive and keep the previous version.
    #[serde(default = "default_true")]
    pub keep_old_mod_version: bool,
    #[serde(default)]
    pub update_channel: UpdateChannel,
    #[serde(default = "default_true")]
    pub auto_check_updates: bool,
    #[serde(default)]
    pub check_game_updates_on_start: bool,
    #[serde(default)]
    pub last_game_notice: String,
    #[serde(default = "default_true")]
    pub enable_ui_sfx: bool,
    #[serde(default)]
    pub wiki_network_mode: WikiNetworkMode,
    #[serde(default)]
    pub wiki_proxy_url: String,
    #[serde(default)]
    pub wiki_display_mode: WikiDisplayMode,
    #[serde(
        default = "default_wiki_enabled_sources",
        deserialize_with = "deserialize_wiki_enabled_sources"
    )]
    pub wiki_enabled_sources: Vec<String>,
    #[serde(default, deserialize_with = "deserialize_wiki_selected_source")]
    pub wiki_selected_source_id: Option<String>,
    #[serde(default)]
    pub wiki_custom_sources: Vec<CustomWikiSource>,
    #[serde(default = "default_true")]
    pub wiki_webview_fallback: bool,
    /// Opt-in: in-game Live Photo capture is only active after the user enables it.
    #[serde(default)]
    pub enable_companion_live_photo: bool,
    #[serde(default = "default_live_photo_hotkey")]
    pub live_photo_hotkey: String,
    #[serde(default = "default_live_photo_countdown")]
    pub live_photo_countdown_sec: f32,
    #[serde(default = "default_live_photo_duration")]
    pub live_photo_duration_sec: f32,
    #[serde(default = "default_live_photo_fps")]
    pub live_photo_fps: u8,
    #[serde(default)]
    pub live_photo_trigger_mode: crate::live_photo::LivePhotoTriggerMode,
    #[serde(default = "default_true")]
    pub live_photo_hide_hud: bool,
    #[serde(default)]
    pub live_photo_default_format: crate::live_photo::LivePhotoDefaultFormat,
    #[serde(default = "default_true")]
    pub live_photo_add_frame: bool,
    /// When false (default), capturing jumps to JunimoBOX with a fullscreen live preview so the user can inspect and pick a save location; when true, exports silently without jumping.
    #[serde(default)]
    pub live_photo_auto_save: bool,
    /// Dedicated default export directory for Live Photos (falls back to default_save_dir / Desktop).
    #[serde(default)]
    pub live_photo_export_dir: Option<PathBuf>,
    /// Revealing an export may focus the file manager, so never do it without opting in.
    #[serde(default)]
    pub live_photo_reveal_after_export: bool,
    #[serde(default)]
    pub live_photo_custom_frame_path: Option<PathBuf>,
    #[serde(default = "default_true")]
    pub notify_desktop_enabled: bool,
    #[serde(default = "default_true")]
    pub notify_ingame_enabled: bool,
    #[serde(default = "default_true")]
    pub notify_crops_and_machines: bool,
    #[serde(default = "default_shipping_alert_gold")]
    pub notify_shipping_threshold: i64,
    #[serde(default = "default_true")]
    pub notify_late_night_and_vitals: bool,
    #[serde(default = "default_low_vital_pct")]
    pub notify_low_vital_pct: i32,
    #[serde(default = "default_true")]
    pub notify_tomorrow_preview: bool,
    /// Whether hovering sidebar tabs and shortcut-bearing buttons displays custom shortcut badges.
    #[serde(default = "default_true")]
    pub show_hover_shortcuts: bool,
    /// Whether to display the optional scenario quick-action strip on the Home Bento view.
    #[serde(default = "default_true")]
    pub show_home_scenario_shortcuts: bool,
    /// Farm Board sub-tab IDs hidden by the user (e.g. "right_now", "checkup", "predictor").
    #[serde(default)]
    pub hidden_farm_board_tabs: Vec<String>,
}

fn default_shipping_alert_gold() -> i64 {
    10_000
}

fn default_low_vital_pct() -> i32 {
    20
}


pub fn user_home_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("USERPROFILE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("HOME").map(PathBuf::from)
    }
}

const NATIVE_MODE_MARKER: &str = ".junimobox-use-native";

fn portable_selected(dir: &Path) -> bool {
    dir.is_dir()
        && matches!(
            fs::symlink_metadata(dir.join(NATIVE_MODE_MARKER)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound
        )
}

fn set_portable_selected(dir: &Path, enabled: bool) -> std::io::Result<()> {
    let marker = dir.join(NATIVE_MODE_MARKER);
    if enabled {
        fs::create_dir_all(dir)?;
        match fs::remove_file(marker) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    } else if dir.is_dir() {
        // Keep the entire portable directory, including old external layouts.
        match fs::OpenOptions::new().write(true).create_new(true).open(marker) {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e),
        }
    } else {
        Ok(())
    }
}

#[cfg(any(target_os = "macos", test))]
fn rebase_macos_builtin_library(path: &Path, active_root: &Path) -> Option<PathBuf> {
    // Recognize only JunimoBOX's bundle-local default, never a distinct
    // user-selected library.
    let old_bundle_default = path.ends_with("Contents/MacOS/JunimoBoxData/library")
        && path.ancestors().any(|p| p.extension().and_then(|e| e.to_str()) == Some("app"));
    old_bundle_default.then(|| active_root.join("library"))
}

#[cfg(any(target_os = "macos", target_os = "linux", all(test, unix)))]
fn seed_first_run_config(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            // A previous portable profile stays authoritative; do not merge it
            // with another profile or replace it with first-launch choices.
            if fs::symlink_metadata(path)?.is_file() { return Ok(()); }
            return Err(error);
        }
        Err(error) => return Err(error),
    };
    let write = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if write.is_err() {
        let _ = fs::remove_file(path);
    }
    write
}

#[cfg(target_os = "macos")]
fn check_macos_portable_writable(path: &Path) -> std::io::Result<()> {
    let probe = path.join(format!(
        ".junimobox-write-test.{}-{}",
        std::process::id(), crate::util::next_unique_seq()
    ));
    let handle = fs::OpenOptions::new().create_new(true).write(true).open(&probe)?;
    drop(handle);
    fs::remove_file(probe)
}

impl AppConfig {
    /// Portable data directory:
    /// - macOS: stored cleanly INSIDE `JunimoBox.app/Contents/MacOS/JunimoBoxData` (no external sibling folder!).
    /// - Windows/Linux: prefers internal/OS appdata without cluttering sibling folders next to the single .exe.
    pub fn portable_root_candidate() -> Option<PathBuf> {
        #[cfg(target_os = "linux")]
        // AppImage's executable runs from a temporary, often read-only AppDir.
        // Put portable data beside the actual image so it survives relaunches and updates.
        if let Some(image) = std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute() && path.is_file())
        {
            return image.parent().map(|base| base.join("JunimoBoxData"));
        }
        let exe = std::env::current_exe().ok()?;
        #[cfg(target_os = "macos")]
        {
            // Store directly inside JunimoBox.app/Contents/MacOS/JunimoBoxData
            if let Some(macos_dir) = exe.parent() {
                let inside = macos_dir.join("JunimoBoxData");
                if inside.is_dir() {
                    return Some(inside);
                }
                // Legacy compatibility: if user already had an external JunimoBoxData next to .app, keep reading it
                if let Some(legacy_parent) = exe
                    .ancestors()
                    .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
                    .and_then(|app| app.parent())
                {
                    let legacy = legacy_parent.join("JunimoBoxData");
                    if legacy.is_dir() {
                        return Some(legacy);
                    }
                }
                return Some(inside);
            }
        }
        let base = exe.parent()?;
        Some(base.join("JunimoBoxData"))
    }

    /// The active root is fixed for the process so a mode change cannot split
    /// writes between two stores while views and background jobs are still open.
    fn active_portable_root() -> &'static Option<PathBuf> {
        static ROOT: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
        ROOT.get_or_init(|| Self::portable_root_candidate().filter(|dir| portable_selected(dir)))
    }

    pub fn is_portable_active() -> bool {
        Self::active_portable_root().is_some()
    }

    pub fn is_portable_selected() -> bool {
        Self::portable_root_candidate().is_some_and(|dir| portable_selected(&dir))
    }

    pub fn enable_portable_mode() -> Result<PathBuf, String> {
        let _ = Self::active_portable_root();
        let dir = Self::portable_root_candidate()
            .ok_or_else(|| "无法确定程序所在目录".to_string())?;
        #[cfg(target_os = "macos")]
        {
            // The read-only DMG or Gatekeeper's translocated view must not
            // appear to accept a choice that cannot be saved.
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            if exe.components().any(|part| part.as_os_str() == "AppTranslocation") {
                return Err(crate::i18n::localize_str(
                    "请先把 JunimoBOX.app 复制到可写位置，再开启便携模式。",
                ).into_owned());
            }
            let prepare = || -> std::io::Result<()> {
                let created = match fs::symlink_metadata(&dir) {
                    Ok(metadata) if metadata.is_dir() => false,
                    Ok(_) => return Err(std::io::Error::other("Portable data path is not a directory")),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        fs::create_dir(&dir)?;
                        true
                    }
                    Err(error) => return Err(error),
                };
                if let Err(error) = check_macos_portable_writable(&dir) {
                    if created {
                        // A failed probe must not leave an empty directory that
                        // the next launch would mistake for an opted-in profile.
                        let _ = fs::remove_dir(&dir);
                    }
                    return Err(error);
                }
                Ok(())
            };
            prepare().map_err(|e| format!("{} {e}", crate::i18n::localize_str(
                "请先把 JunimoBOX.app 复制到可写位置，再开启便携模式。",
            )))?;
        }
        set_portable_selected(&dir, true).map_err(|e| format!("启用便携模式失败: {e}"))?;
        Ok(dir)
    }

    pub fn disable_portable_mode() -> Result<(), String> {
        let _ = Self::active_portable_root();
        if let Some(dir) = Self::portable_root_candidate() {
            set_portable_selected(&dir, false).map_err(|e| format!("关闭便携模式失败: {e}"))?;
        }
        Ok(())
    }

    pub fn data_root_dir() -> PathBuf {
        if let Some(portable) = Self::active_portable_root() {
            return portable.clone();
        }
        #[cfg(target_os = "windows")]
        {
            if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
                return appdata.join("JunimoBox");
            }
        }
        let home = user_home_dir().unwrap_or_else(std::env::temp_dir);
        home.join(".junimobox")
    }

    pub fn app_support_dir() -> Option<PathBuf> {
        if Self::is_portable_active() {
            return Some(Self::data_root_dir());
        }
        #[cfg(target_os = "windows")]
        {
            return std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .map(|d| d.join("JunimoBox"));
        }
        #[cfg(target_os = "macos")]
        {
            return user_home_dir().map(|h| h.join("Library/Application Support/JunimoBox"));
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows")))]
        {
            if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
                return Some(PathBuf::from(xdg).join("junimobox"));
            }
            user_home_dir().map(|h| h.join(".config/junimobox"))
        }
    }

    fn config_path() -> PathBuf {
        Self::data_root_dir().join("config.json")
    }

    /// Canonical space-free nxm:// IPC queue path shared by macOS AppleEvent helper in both Portable & Native mode.
    pub fn nxm_queue_path() -> Option<PathBuf> {
        let home = user_home_dir()?;
        Some(home.join(".junimobox_nxm_queue.txt"))
    }

    pub fn load() -> Self {
        let primary_path = Self::config_path();
        let primary_raw = fs::read_to_string(&primary_path).ok();
        let primary_parsed = primary_raw
            .as_deref()
            .and_then(|s| serde_json::from_str::<Self>(s).ok());
        if primary_raw.is_some() && primary_parsed.is_none() {
            let corrupt_bak = primary_path.with_extension(format!(
                "json.corrupt.{}",
                crate::util::now_unix_secs()
            ));
            let _ = fs::copy(&primary_path, &corrupt_bak);
        }
        let mut cfg: Self = primary_parsed
            .or_else(|| {
                // Backward compatibility with previous Application Support location
                Self::app_support_dir()
                    .map(|d| d.join("config.json"))
                    .and_then(|p| fs::read_to_string(p).ok())
                    .and_then(|s| serde_json::from_str(&s).ok())
            })
            .unwrap_or_else(|| serde_json::from_str("{}").unwrap_or_default());
        cfg.primary_save = crate::primary_save::PrimarySave::load(&Self::data_root_dir());
        if cfg.wiki_font_size < 1.0 {
            cfg.wiki_font_size = default_wiki_font_size();
        }
        if cfg.wiki_font_preset.trim().is_empty() {
            cfg.wiki_font_preset = default_wiki_font_preset();
        }
        if cfg.wiki_enabled_sources.is_empty() {
            cfg.wiki_enabled_sources = default_wiki_enabled_sources();
        }
        if cfg.home_layout.is_empty() {
            cfg.home_layout = default_home_layout();
        }

        if cfg.libraries.is_empty() {
            let default_lib = Self::data_root_dir().join("library");
            let _ = fs::create_dir_all(&default_lib);
            cfg.libraries.push(ModLibraryEntry {
                id: "default_lib".into(),
                name: if Self::is_portable_active() {
                    "便携默认 MOD 库".into()
                } else {
                    "本机默认 MOD 库".into()
                },
                path: default_lib,
            });
            cfg.active_library_id = Some("default_lib".into());
        }
        if cfg.active_library_id.is_none() {
            cfg.active_library_id = cfg.libraries.first().map(|l| l.id.clone());
        }
        #[cfg(target_os = "macos")]
        if let Some(root) = Self::active_portable_root() {
            for library in cfg.libraries.iter_mut().filter(|l| l.id == "default_lib") {
                if let Some(rebased) = rebase_macos_builtin_library(&library.path, root) {
                    library.path = rebased;
                }
            }
        }
        cfg
    }

    pub fn save(&self) {
        let path = Self::config_path();
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = atomic_write_private(&path, json);
            restrict_to_owner(&path);
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    pub(crate) fn finish_portable_setup(&self) -> std::io::Result<()> {
        if Self::is_portable_active() || !Self::is_portable_selected() {
            return Ok(());
        }
        let target = Self::portable_root_candidate()
            .ok_or_else(|| std::io::Error::other("Missing portable directory"))?;
        self.seed_first_run_portable_profile(&Self::data_root_dir(), &target)
    }

    #[cfg(any(target_os = "macos", target_os = "linux", all(test, unix)))]
    fn seed_first_run_portable_profile(&self, active_root: &Path, target: &Path) -> std::io::Result<()> {
        // Carry first-run choices to a new portable profile. Reset only the
        // managed default library, not locations the user chose explicitly.
        let old_default = active_root.join("library");
        let target_default = target.join("library");
        let mut value = serde_json::to_value(self)?;
        if let Some(libraries) = value["libraries"].as_array_mut() {
            for library in libraries {
                if library["id"].as_str() == Some("default_lib")
                    && library["path"].as_str().is_some_and(|p| Path::new(p) == old_default)
                {
                    library["path"] = serde_json::to_value(&target_default)?;
                }
            }
        }
        seed_first_run_config(&target.join("config.json"), &serde_json::to_vec_pretty(&value)?)
    }

    pub fn active_library_path(&self) -> PathBuf {
        if let Some(id) = &self.active_library_id {
            if let Some(lib) = self.libraries.iter().find(|l| &l.id == id) {
                let _ = fs::create_dir_all(&lib.path);
                return lib.path.clone();
            }
        }
        let fallback = Self::data_root_dir().join("library");
        let _ = fs::create_dir_all(&fallback);
        fallback
    }

    pub fn active_game_dir(&self) -> Option<PathBuf> {
        if let Some(id) = &self.active_game_id {
            if let Some(g) = self.games.iter().find(|g| &g.id == id) {
                return Some(g.game_dir.clone());
            }
        }
        self.game_dir.clone()
    }

    pub fn upsert_game(&mut self, name: String, game_dir: PathBuf, kind: GameKind) {
        if let Some(existing) = self.games.iter_mut().find(|g| g.game_dir == game_dir) {
            existing.name = name;
            existing.kind = kind;
            self.active_game_id = Some(existing.id.clone());
        } else {
            let mut n = self.games.len() + 1;
            let id = loop {
                let cand = format!("game_{n}");
                if !self.games.iter().any(|g| g.id == cand) {
                    break cand;
                }
                n += 1;
            };
            self.games.push(GameInstallEntry {
                id: id.clone(),
                name,
                game_dir: game_dir.clone(),
                kind,
            });
            self.active_game_id = Some(id);
        }
        self.game_dir = Some(game_dir);
        self.save();
    }

    pub fn add_library(&mut self, name: String, path: PathBuf) {
        let _ = fs::create_dir_all(&path);
        if let Some(existing) = self.libraries.iter().find(|l| l.path == path) {
            self.active_library_id = Some(existing.id.clone());
        } else {
            let mut n = self.libraries.len() + 1;
            let id = loop {
                let cand = format!("lib_{n}");
                if !self.libraries.iter().any(|l| l.id == cand) {
                    break cand;
                }
                n += 1;
            };
            self.libraries.push(ModLibraryEntry {
                id: id.clone(),
                name,
                path,
            });
            self.active_library_id = Some(id);
        }
        self.save();
    }

    pub fn backup_root_dir(&self) -> PathBuf {
        let dir = self
            .backup
            .custom_backup_dir
            .clone()
            .unwrap_or_else(|| Self::data_root_dir().join("backups"));
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn infer_game_kind(path: &Path) -> GameKind {
        let s = path.to_string_lossy().to_lowercase();
        if s.contains("steam") {
            GameKind::Steam
        } else if s.contains("gog") {
            GameKind::Gog
        } else {
            GameKind::Standalone
        }
    }

    pub fn all_save_roots(&self) -> Vec<PathBuf> {
        let mut roots = Vec::new();
        if let Some(default_saves) = crate::backup::stardew_saves_dir() {
            if default_saves.is_dir() {
                roots.push(default_saves);
            }
        }
        for p in &self.extra_save_dirs {
            if p.is_dir() && !roots.contains(p) {
                roots.push(p.clone());
            }
        }
        roots
    }

    pub fn save_restore_roots(&self) -> Vec<PathBuf> {
        let mut roots = crate::backup::known_save_roots_for_restore();
        for path in &self.extra_save_dirs {
            if !roots.contains(path) {
                roots.push(path.clone());
            }
        }
        roots
    }

    pub fn import_from_backup_file(path: &Path) -> Result<Self, String> {
        let raw = fs::read_to_string(path).map_err(|e| format!("读取备份配置失败: {e}"))?;
        let mut cfg: Self = serde_json::from_str(&raw).map_err(|e| format!("配置格式无效: {e}"))?;
        cfg.onboarding_dismissed = true;
        cfg.save();
        Ok(cfg)
    }
}
fn default_true() -> bool {
    true
}

fn default_theme_id() -> String {
    crate::theme_registry::DEFAULT_THEME_ID.to_string()
}

fn default_wiki_lang() -> String {
    "zh".to_string()
}

fn default_ui_lang() -> String {
    crate::i18n::detect_system_lang().code().to_string()
}

fn default_compat_sync_hours() -> u32 { 24 }

fn default_wiki_font_preset() -> String { "default".to_string() }
fn default_wiki_font_size() -> f32 { 14.0 }
fn default_live_photo_hotkey() -> String { "F8".to_string() }
fn default_live_photo_countdown() -> f32 { 3.0 }
fn default_live_photo_duration() -> f32 { 3.0 }
fn default_live_photo_fps() -> u8 { 15 }

/// Keep existing opt-ins when these community wikis move hosts, without
/// adding a third-party expansion source to an existing default setup.
pub(crate) fn canonical_wiki_builtin_source_id(id: &str) -> &str {
    match id {
        "sve_fandom" => "sve_wiki_gg",
        "ridgeside_fandom" => "ridgeside_wiki_gg",
        _ => id,
    }
}

fn deserialize_wiki_enabled_sources<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Vec<String>, D::Error> {
    let ids = Vec::<String>::deserialize(deserializer)?;
    let mut seen = std::collections::HashSet::new();
    Ok(ids.into_iter()
        .map(|id| canonical_wiki_builtin_source_id(&id).to_owned())
        .filter(|id| seen.insert(id.clone()))
        .collect())
}

fn deserialize_wiki_selected_source<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<String>, D::Error> {
    Ok(Option::<String>::deserialize(deserializer)?
        .map(|id| canonical_wiki_builtin_source_id(&id).to_owned()))
}

pub fn default_wiki_enabled_sources() -> Vec<String> {
    vec![
        "stardew_zh".to_string(),
        "bwiki_zh".to_string(),
        "stardew_en".to_string(),
        "stardew_modding".to_string(),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_channel_defaults_and_backwards_compatibility() {
        use UpdateChannel::*;
        let old: AppConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(old.update_channel, Stable);
        assert_eq!(AppConfig::default().update_channel, Stable);
        for (channel, key) in [(Stable, "stable"), (Preview, "preview"), (Nightly, "nightly")] {
            let config: AppConfig = serde_json::from_value(serde_json::json!({
                "update_channel": key,
                "auto_check_updates": false,
            })).unwrap();
            assert_eq!(config.update_channel, channel);
            assert!(!config.auto_check_updates);
            let saved = serde_json::to_value(config).unwrap();
            assert_eq!(saved["update_channel"], key);
            assert_eq!(saved["auto_check_updates"], false);
        }
    }

    #[test]
    fn fresh_config_has_expected_defaults() {
        let cfg: AppConfig = serde_json::from_str("{}").expect("empty json deserializes");
        assert_eq!(cfg.wiki_font_preset, "default");
        assert_eq!(cfg.wiki_font_size, 14.0);
        assert_eq!(cfg.compat_sync_interval_hours, 24);
        assert!(!cfg.home_layout.is_empty());
        assert_eq!(cfg.home_layout[1].id, "rest");
    }
}

/// Crash-safe atomic file write (write to sibling temp file, fsync, then rename).
/// config.json holds the Nexus API key and the optional WebDAV password: keep it owner-only on Unix.
#[cfg(unix)]
fn restrict_to_owner(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_to_owner(_path: &std::path::Path) {}

pub fn atomic_write(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    atomic_write_with_privacy(path, bytes.as_ref(), false)
}

pub(crate) fn atomic_write_private(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    atomic_write_with_privacy(path, bytes.as_ref(), true)
}

fn atomic_write_with_privacy(path: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let seq = crate::util::next_unique_seq();
    let tmp_path = path.with_file_name(format!(
        ".{file_name}.{}.{seq}.junimobox.tmp",
        std::process::id()
    ));
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        if private { options.mode(0o600); }
    }
    #[cfg(not(unix))]
    let _ = private;
    let mut file = options.open(&tmp_path)?;
    let write_res = file.write_all(bytes).and_then(|_| file.sync_all());
    drop(file);
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(e);
    }
    match fs::rename(&tmp_path, path) {
        Ok(()) => Ok(()),
        Err(rename_err) => {
            #[cfg(target_os = "windows")]
            {
                match fs::symlink_metadata(path) {
                    Ok(meta) if meta.is_file() && !crate::util::is_symlink_or_reparse_point(&meta) => {}
                    Err(ref e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    _ => {
                        let _ = fs::remove_file(&tmp_path);
                        return Err(rename_err);
                    }
                }
                let bak_path = path.with_file_name(format!(
                    ".{file_name}.{}.{seq}.junimobox.bak",
                    std::process::id()
                ));
                let _ = fs::remove_file(&bak_path);
                if path.exists() {
                    if let Err(e) = fs::rename(path, &bak_path) {
                        let _ = fs::remove_file(&tmp_path);
                        return Err(e);
                    }
                }
                match fs::rename(&tmp_path, path) {
                    Ok(()) => {
                        let _ = fs::remove_file(&bak_path);
                        return Ok(());
                    }
                    Err(e) => {
                        let _ = fs::rename(&bak_path, path);
                        let _ = fs::remove_file(&tmp_path);
                        return Err(e);
                    }
                }
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = fs::remove_file(&tmp_path);
                Err(rename_err)
            }
        }
    }
}

#[cfg(test)]
mod atomic_write_tests {
    use super::*;

    #[test]
    fn moving_a_mac_bundle_rebases_only_its_managed_default_library() {
        let root = Path::new("/Volumes/New Drive/JunimoBOX.app/Contents/MacOS/JunimoBoxData");
        assert_eq!(
            rebase_macos_builtin_library(
                Path::new("/Applications/JunimoBOX.app/Contents/MacOS/JunimoBoxData/library"),
                root,
            ),
            Some(root.join("library"))
        );
        assert_eq!(
            rebase_macos_builtin_library(Path::new("/Volumes/User Mods/my-library"), root),
            None
        );
    }

    #[cfg(unix)]
    #[test]
    fn first_run_portable_handoff_keeps_choices_and_rebases_only_managed_library() {
        let root = crate::util::unique_temp_path("junimobox-profile-handoff", "");
        let _guard = crate::util::TempPathGuard::new(root.clone());
        let native = root.join("native");
        let portable = root.join("JunimoBoxData");
        let selected = root.join("my-selected-library");
        fs::create_dir_all(&portable).unwrap();
        fs::create_dir_all(native.join("library")).unwrap();
        fs::write(native.join("library/mod.zip"), b"old profile data").unwrap();
        let config = AppConfig {
            onboarding_dismissed: true,
            update_channel: UpdateChannel::Preview,
            libraries: vec![
                ModLibraryEntry { id: "default_lib".into(), name: "Default".into(), path: native.join("library") },
                ModLibraryEntry { id: "chosen".into(), name: "Chosen".into(), path: selected.clone() },
            ],
            active_library_id: Some("chosen".into()),
            ..Default::default()
        };
        config.seed_first_run_portable_profile(&native, &portable).unwrap();
        let saved: AppConfig = serde_json::from_slice(&fs::read(portable.join("config.json")).unwrap()).unwrap();
        assert!(saved.onboarding_dismissed);
        assert_eq!(saved.update_channel, UpdateChannel::Preview);
        assert_eq!(saved.libraries[0].path, portable.join("library"));
        assert_eq!(saved.libraries[1].path, selected);
        assert_eq!(saved.active_library_id.as_deref(), Some("chosen"));
        assert!(!portable.join("library/mod.zip").exists());
        assert_eq!(fs::read(native.join("library/mod.zip")).unwrap(), b"old profile data");
    }

    #[cfg(unix)]
    #[test]
    fn first_run_seed_never_overwrites_an_existing_portable_profile() {
        use std::os::unix::fs::PermissionsExt;
        let root = crate::util::unique_temp_path("junimobox-profile-seed", "");
        fs::create_dir(&root).unwrap();
        let config = root.join("config.json");
        seed_first_run_config(&config, b"initial choices").unwrap();
        assert_eq!(config.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        seed_first_run_config(&config, b"different choices").unwrap();
        assert_eq!(fs::read(&config).unwrap(), b"initial choices");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn portable_mode_toggle_does_not_delete_old_backups_or_config() {
        use super::*;
        let dir = crate::util::unique_temp_path("junimobox-portable", "");
        let _guard = crate::util::TempPathGuard::new(dir.clone());
        assert!(!portable_selected(&dir));
        set_portable_selected(&dir, true).unwrap();
        fs::create_dir_all(dir.join("backups")).unwrap();
        fs::write(dir.join("backups/farm.zip"), b"backup").unwrap();
        fs::write(dir.join("config.json"), b"{}").unwrap();
        set_portable_selected(&dir, false).unwrap();
        set_portable_selected(&dir, false).unwrap();
        assert!(!portable_selected(&dir));
        assert_eq!(fs::read(dir.join("backups/farm.zip")).unwrap(), b"backup");
        assert_eq!(fs::read(dir.join("config.json")).unwrap(), b"{}");
        set_portable_selected(&dir, true).unwrap();
        assert!(portable_selected(&dir));
        assert!(dir.join("backups/farm.zip").is_file());
    }

    #[test]
    fn atomic_write_creates_and_replaces_without_temp_leftover() {
        let base = std::env::temp_dir().join(format!("junimobox_aw_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let target = base.join("config.json");

        atomic_write(&target, br#"{"v":1}"#).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), r#"{"v":1}"#);

        atomic_write(&target, br#"{"v":2}"#).unwrap();
        assert_eq!(fs::read_to_string(&target).unwrap(), r#"{"v":2}"#);

        let entries: Vec<_> = fs::read_dir(&base).unwrap().flatten().collect();
        assert_eq!(entries.len(), 1);
        let _ = fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod opt_in_defaults_tests {
    use super::*;

    #[test]
    fn classic_mod_action_display_defaults_and_round_trips() {
        use ClassicModActionDisplay::*;

        let old: AppConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(old.classic_mod_action_display, IconOnly);
        assert_eq!(AppConfig::default().classic_mod_action_display, IconOnly);

        for (mode, serialized) in [(IconOnly, "icon_only"), (TextOnly, "text_only"), (IconAndText, "icon_and_text")] {
            let config = AppConfig {
                classic_mod_action_display: mode,
                ..AppConfig::default()
            };
            let json = serde_json::to_value(&config).unwrap();
            assert_eq!(json["classic_mod_action_display"], serialized);
            let restored: AppConfig = serde_json::from_value(json).unwrap();
            assert_eq!(restored.classic_mod_action_display, mode);
        }
    }

    #[test]
    fn live_photo_reveal_is_opt_in_and_round_trips() {
        let old: AppConfig = serde_json::from_str(r#"{"enable_companion_live_photo":true}"#).unwrap();
        assert!(!old.live_photo_reveal_after_export);

        let opted_in = AppConfig { live_photo_reveal_after_export: true, ..old };
        let restored: AppConfig = serde_json::from_str(&serde_json::to_string(&opted_in).unwrap()).unwrap();
        assert!(restored.live_photo_reveal_after_export);
    }

    /// SECURITY.md promises that networked / injected components are off until the user enables them.
    #[test]
    fn fresh_config_keeps_sensitive_components_opt_in() {
        let cfg: AppConfig = serde_json::from_str("{}").expect("empty config parses");
        assert!(!cfg.enable_companion_mod, "Companion Mod must be opt-in");
        assert!(!cfg.enable_companion_live_photo, "Companion Live Photo must be opt-in");
        assert!(!cfg.god_mode_enabled, "god mode must be opt-in");
        assert!(!cfg.enable_debug_mode, "debug mode must be opt-in");
        assert!(!cfg.auto_translate_mod_labels);
        assert!(!cfg.check_game_updates_on_start);
        assert!(!cfg.auto_translate_zh, "online translation must be opt-in");
        assert!(cfg.nexus_api_key.is_empty());
        assert!(cfg.cloud_sync.password.is_empty());
    }
}
