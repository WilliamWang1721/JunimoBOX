use crate::backup::{
    create_mod_data_backup, create_save_backup, dir_size_bytes, format_bytes, list_backups,
    list_yesterday_rollbacks, restore_mod_data_backup, restore_save_backup,
    rollback_save_to_yesterday, stardew_saves_dir, BackupSnapshot, YesterdaySaveInfo,
};
use crate::checkup::{
    calculate_battery_charging, calculate_crop_profits, calculate_keg_profit, parse_save_checkup,
    save_file_mtime, CheckupReport, FertilizerKind, ProcessMethod, ProfitSeason,
};
use crate::compat_db::{spawn_sync_compat_db, CompatDatabase, CompatStatus};
use crate::farm_planner::{FarmPlannerGrid, PlannerTool, PLANNER_H, PLANNER_W};
use crate::i18n_audit::{scan_all_mods_i18n, ModI18nAuditReport};
use crate::predictor::{predict_from_save_xml, SeedPredictionReport};
use crate::config::{AppConfig, BackupTier, ConfigBridgeMode, GameKind, UpdateChannel};
use crate::cp_preview::load_cp_skin_previews;
use crate::diagnostics::{all_preset_bug_solutions, export_full_error_report, match_bug_solution, BugFixAction, BugSolution};
use crate::macos_menu::{drain_menu_actions, install_native_macos_menu, switch_to_english_ime, MenuAction};
use crate::companion::{
    companion_cache_dir, diagnose_companion, ensure_companion_in_profile, inspect_companion_status, silent_sync_companion_if_outdated, COMPANION_VERSION,
    companion_payload_available, CompanionDiagnosis, CompanionFacts, COMPANION_MOD_FOLDER,
    install_companion_to_game_dir, load_all_cached_states, save_cached_state,
    uninstall_companion_from_game_dir, STANDALONE_CONFIG_MENU_ID, STANDALONE_CONFIG_MENU_NEXUS_ID, CacheFreshness, CachedCompanionRecord, CompanionEvent,
    builtin_stardew_items, CompanionGatewayClient, CompanionInstallStatus, GameItemEntry,
    GiveItemPayload, GodEditPayload, RawGameState,
};
use crate::gmcm::GmcmModSchema;
use crate::cloud_sync::{detect_default_cloud_dir, spawn_cloud_sync, SyncDirection, SyncProtocol};
use crate::i18n::{self, AppLang};
use crate::keybinds::Heatmap;
use crate::process_ctrl::{format_duration_hms, freeze_game_process, resume_game_process, set_game_window_visible};
use crate::save_slimmer::slim_stardew_save;
use crate::timelapse::{
    export_timelapse_media_to, frame_existing_screenshot_to, parse_farm_layout_from_xml,
    TimelapseLibrary,
};
use crate::perf::{spawn_perf_sample, PerfHistory, PerfSample};
use crate::sfx::{play_sfx, set_sfx_enabled, Sfx};
use crate::self_update::{spawn_check_github_release, spawn_download_release_asset, ReleaseInfo, UpdateCheckEvent};
use crate::translate::TranslateManager;
use crate::editor::{
    load_mod_config_json, load_save_god_fields, save_god_fields, SaveConfigEditor,
    save_mod_config_json, scan_save_previews, SaveGodFields, SavePreviewCard,
};
use crate::mods::{
    build_dependency_chain, delete_mod, detect_all_games, detect_mod_conflicts,
    find_nexus_id_for_mod, import_existing_game_mods_to_library,
    is_smapi_builtin_mod, is_supported_archive, normalize_game_dir, scan_library_mods, DepNodeState, GamePaths,
    ModCategory, ModConflict, ModEntry,
};
use crate::nexus::{
    drain_nxm_queue, lookup_known_prereq_nexus_id, open_url_in_browser,
    parse_github_repo, parse_nexus_id_input, parse_nxm_url, register_nxm_protocol,
    spawn_direct_zip_download, spawn_github_release_download, spawn_mod_update_by_id_with_cookie,
    spawn_nxm_download_with_cookie, validate_api_key, NexusEvent, NexusUser, ESSENTIAL_BASE_MODS,
};
use crate::nexus_thumbs::ThumbManager;
use crate::coop_crypto::compute_mod_content_hash;
use crate::p2p::{
    compute_mod_diff, decode_peer_code, CheckStatus, CoopSessionMode,
    CoopStartConfig, CoopTransportMode, LanRoomScanner, NatType, P2pEvent, P2pRole,
    P2pTunnelHandle, PeerHandshakeSnapshot, PeerModSummary,
};
use crate::tailscale::{TailscaleBackend, TailscaleManager, TailscaleState};
use crate::app_log;
use crate::profiler_debug::{
    debug_mode_available, debug_mode_unavailable_message, ensure_debug_mode_injected,
    ensure_profiler_injected, estimate_mod_load_weights, preserve_stale_debug_mode, ModProfilerData,
};
use crate::changelog::{load_bundled_changelog, ChangelogEntry};
use crate::mod_org::{ModOrgStore, PRESET_TAG_COLORS};
use crate::mod_versions::{
    archive_mod_version, delete_stored_version, list_stored_versions, switch_to_stored_version,
    StoredModVersion,
};
use crate::pixel_icons::{draw_mod_badge_icon, draw_pixel_farmer, draw_pixel_icon, ModBadgeIcon, PixelIcon};
use crate::presets::{
    decode_preset_share_code, encode_preset_share_code, export_preset_to_file,
    import_preset_from_file, ModPreset, PresetStore,
};
use crate::profiles::{detect_stardew_saves, ProfileStore};
use crate::smapi::{
    clear_macos_quarantine, fetch_latest_smapi_release, is_newer_version, spawn_smapi_installer,
    InstallEvent, RunnerEvent, SmapiProcess, SmapiRelease,
};
use crate::smapi_log::{
    parse_log_line, spawn_fetch_smapi_web_log, summarize_smapi_health, AlertSeverity, AutoFix,
    LogLevel, LogLine, RuntimeModStatus, SmartAlert, WebLogParseResult,
};
use crate::smapi_shortlink::{spawn_generate_smapi_shortlink, ShortlinkResult};
use crate::env_check::{spawn_silent_env_check, EnvCheckReport, IssueSeverity};
use crate::vfs::{sync_vfs_overwrite_on_exit, verify_vfs_health, VfsHealthReport, VfsSummary};
use crate::theme::{
    draw_pixel_junimo, metro_tile, metro_tile_interactive, stardew_mod_card_interactive, PARCHMENT_INPUT, page_header_banner, paint_desk_pattern, paint_sidebar_wood_grain,
    paint_pixel_check, paint_pixel_flag, pixel_badge, pixel_bold_label, pixel_button, pixel_button_sized, pixel_checkbox, pixel_chip_button, pixel_icon_chip_button,
    pixel_perf_bars, pixel_pie_chart, pixel_progress_bar, format_gold_compact, pixel_search_box, truncate_ellipsis,
    show_pixel_toast_at, notched_fill, pixel_box, wood_frame, PixelShapes, GOLD_COIN, WOOD_OUTLINE, sidebar_quick_search_bar, paint_custom_shortcut_badge_right, sidebar_garden_strip, sidebar_pixel_tab_with_icon, stardew_card, stardew_gold_coin_bar,
    stardew_hero_button, stardew_panel, stardew_stage_flowchart, toggle_switch, PixelBtnStyle, BERRY_SOFT, BERRY_WARN,
    DESK_BG, GOLD_COIN as HONEY_GOLD, HONEY_SOFT, INK_MUTED, INK_PRIMARY, JUNIMO_GREEN, JUNIMO_LO, BERRY_LO,
    JUNIMO_SOFT, PARCHMENT_BG, PARCHMENT_CARD as CREAM_CARD, PARCHMENT_DIM, PARCHMENT_HI,
    PARCHMENT_OUTER as WARM_SURFACE, TERM_BG, TERM_DIM, TERM_GOLD, TERM_GREEN, TERM_RED,
    TERM_TEXT, WOOD_BAR_BG, WOOD_MID as WOOD_DARK, WOOD_OUTLINE as WOOD_BORDER, WOOD_SHADOW,
};
use crate::theme_bridge::{BridgeCommand, BridgeModSummary, BridgeStateSnapshot, ThemeBridgeServer};
use crate::theme_registry::{
    find_theme, install_theme_from_path, list_all_themes, uninstall_user_theme, user_themes_dir,
    InstalledTheme, ThemeEngine, DEFAULT_THEME_ID,
};
use crate::updates::{retain_applicable_updates, spawn_batch_update_check, ModUpdateInfo};
use crate::config::{CustomWikiSource, WikiDisplayMode, WikiNetworkMode};
use crate::wiki::{
    active_cf_sessions, clear_cf_sessions, clear_wiki_cache,
    normalize_custom_wiki_urls, probe_custom_wiki_source, wiki_cache_stats, WikiBlock,
    WikiFetchConfig, WikiImageState, WikiInline, WikiLang, WikiManager, WikiPageVariant,
};
use crate::loading_anim::{junimo_image_placeholder, junimo_loader, junimo_spinner};
use egui::{
    Align, Color32, CornerRadius, CursorIcon, Frame, Key, Layout, Margin, RichText, Stroke, Vec2,
};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

mod farm_board;
mod home;
mod command_palette;
mod live_photo_view;
mod onboarding;
mod advisor_panel;
mod coop_game_launch;
mod coop_hub_panel;
mod coop_auto_mod;
mod coop_friends;
mod coop_clipboard;
mod coop_qr;
mod coop_preflight;
mod coop_retry;
mod bisect_panel;
mod predictor_panel;
mod sections;
mod backup_view;
mod bg_tasks;
mod exit_guard;
use exit_guard::{ExitGate, ExitIntent};
mod editor_view;
mod modals;
mod classic_menu;
mod mods_view;
mod mod_setting_controls;
mod heatmap_view;
mod mod_translation;
mod p2p_view;
mod settings_view;
mod tools_and_checkup_view;
mod update_channel_view;
mod wiki_view;
use tools_and_checkup_view::render_inline_flowchart;
use wiki_view::{build_inline_rich_job, extract_markdown_translatable_lines, render_markdown_rich_text};
mod collections_panel;
mod tracker_cards;
use onboarding::{TourAnchor, TourState};

const JUNIMOBOX_NEXUS_MOD_URL: &str = "https://www.nexusmods.com/stardewvalley/mods/56529";

impl ActiveView {
    /// The sidebar tab that owns this view (merged sections share one tab).
    fn section(self) -> Self {
        match self {
            Self::Checkup | Self::RightNow | Self::ShoppingList | Self::Predictor => Self::Dashboard,
            Self::Keybinds | Self::Tools => Self::Studio,
            v => v,
        }
    }
}

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/AppIcon.png");

#[derive(Clone)]
enum PendingSaveAction {
    CompanionScreenshot,
    CompanionLivePhoto,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BgTaskStatus {
    Running,
    Completed,
    Error,
    Paused,
    Terminated,
}

impl BgTaskStatus {
    fn label(self) -> &'static str {
        match self {
            Self::Running => "运行中",
            Self::Completed => "已完成",
            Self::Error => "错误",
            Self::Paused => "已暂停",
            Self::Terminated => "已终止",
        }
    }
}

#[derive(Debug, Clone)]
struct BgTaskRecord {
    id: u64,
    title: String,
    kind: String,
    status: BgTaskStatus,
    progress: f32,
    detail: String,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum ActiveView {
    Home,
    Dashboard,
    Mods,
    P2p,
    Backup,
    Editor,
    Checkup,
    RightNow,
    ShoppingList,
    Predictor,
    Studio,
    LivePhoto,
    Keybinds,
    Tools,
    Wiki,
    Guide,
    SmapiTerminal,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterTab {
    All,
    Enabled,
    Issues,
    Updatable,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ModSortMode {
    NameAsc,
    RecentModified,
    EnabledFirst,
}

impl ModSortMode {
    fn label(self) -> &'static str {
        match self {
            ModSortMode::NameAsc => "按名称",
            ModSortMode::RecentModified => "最近修改",
            ModSortMode::EnabledFirst => "已启用优先",
        }
    }
}

#[derive(Clone)]
struct ExternalImportDialog {
    source_label: String,
    title: String,
    detail: String,
    nxm_url: Option<String>,
    paths: Vec<PathBuf>,
    started: bool,
}

struct TimelapseViewCache {
    root: PathBuf,
    folder: String,
    configured_dir: Option<PathBuf>,
    count: usize,
    library: TimelapseLibrary,
    updated: Instant,
}

pub struct JunimoApp {
    config: AppConfig,
    paths: GamePaths,
    library_dir: PathBuf,
    profiles: ProfileStore,
    detected_saves: Vec<String>,
    save_previews: Vec<SavePreviewCard>,
    mods: Vec<ModEntry>,
    conflicts: Vec<ModConflict>,
    view: ActiveView,
    view_switched_at: Instant,
    search: String,
    filter: FilterTab,
    category_filter: Option<ModCategory>,
    grid_mode: bool,
    show_lib_profile_drawer: bool,
    show_add_mod_popup: bool,
    show_vortex_guide_modal: bool,
    important_modal: Option<(String, String, bool)>,
    pending_nxm_after_key: Option<String>,
    expanded_chain_dir: Option<String>,
    confirm_delete: Option<(String, Instant)>,
    status_msg: Option<(String, bool)>,
    toast_expires_at: Option<Instant>,

    // Onboarding (mandatory unless importing backup)
    show_onboarding: bool,
    onboarding_step: usize,
    onboarding_update_channel: Option<UpdateChannel>,
    update_channel_confirmation: Option<update_channel_view::UpdateChannelSurface>,
    onboarding_step_at: Instant,
    onboarding_dir: f32,
    onboarding_furthest: usize,
    onboarding_more: bool,

    // Spotlight feature tour (dims the window and points at one sidebar control at a time)
    tour: Option<TourState>,
    tour_anchors: HashMap<TourAnchor, egui::Rect>,
    tour_focus: Option<TourAnchor>,
    /// `nxm://` links open JunimoBox (checked at startup, set after a successful registration).
    nxm_registered: bool,

    // Profile & multi-game / multi-library creation
    show_new_profile_bar: bool,
    new_profile_name: String,
    new_profile_save: Option<String>,
    new_profile_copy_current: bool,
    new_game_name: String,

    // SMAPI version check & auto-installer
    latest_smapi: Option<SmapiRelease>,
    release_rx: Option<Receiver<Result<SmapiRelease, crate::github_http::Failure>>>,
    install_rx: Option<Receiver<InstallEvent>>,
    install_progress: f32,
    install_stage: String,
    install_logs: Vec<String>,

    // Batch update checker & queue
    update_check_rx: Option<Receiver<Result<HashMap<String, ModUpdateInfo>, String>>>,
    available_updates: HashMap<String, ModUpdateInfo>,
    batch_update_queue: VecDeque<(String, u64)>,
    waiting_for_nxm_before_next_batch: bool,
    last_nexus_result: Option<Result<String, String>>,

    // Embedded SMAPI dual-instance terminal & diagnostics
    smapi_proc: Option<SmapiProcess>,
    smapi_session_paths: Option<(PathBuf, PathBuf, Option<PathBuf>)>,
    smapi_proc_second: Option<SmapiProcess>,
    pending_second_launch_at: Option<(Instant, PathBuf, PathBuf)>,
    exit_gate: ExitGate,
    ready_update_for_install: Option<(PathBuf, ReleaseInfo)>,
    runtime_status: RuntimeModStatus,
    console_logs: Vec<LogLine>,
    smart_alerts: Vec<SmartAlert>,
    cmd_input: String,

    // Save backups & periodic timer
    backups: Vec<BackupSnapshot>,
    saves_size_bytes: u64,
    last_periodic_backup: Instant,

    // God Editor & hidden Advanced Editor
    show_advanced_editor: bool,
    show_save_picker_modal: bool,
    save_config_editor: SaveConfigEditor,
    god_fields: Option<SaveGodFields>,

    // Nexus / GitHub / Thumbnails
    nexus_user: Option<NexusUser>,
    nexus_rx: Option<Receiver<NexusEvent>>,
    nexus_check: Option<crate::updates::NexusCheck>,
    current_during_batch: Vec<(crate::updates::NexusCheck, String)>,
    nexus_progress: f32,
    nexus_stage: String,
    link_import_input: String,
    last_nxm_poll: Instant,
    thumb_mgr: ThumbManager,
    thumb_textures: HashMap<u64, egui::TextureHandle>,
    thumb_texture_order: VecDeque<u64>,
    cached_mod_load_weights: Vec<(String, f64)>,
    cached_derived_dashboard: Option<(u64, String, crate::companion::DerivedDashboard)>,

    // Skin preview modal
    skin_preview_title: Option<String>,
    skin_preview_textures: Vec<(String, String, egui::TextureHandle)>,

    // Presets
    preset_store: PresetStore,
    preset_selected_dirs: HashSet<String>,
    new_preset_name: String,
    new_preset_desc: String,
    preset_import_code: String,
    last_exported_preset_code: String,
    preset_missing_mods: Vec<(String, Option<u64>)>,

    // Upgraded Multi-Transport Co-op (LAN / STUN P2P / Tailscale + Duo/Multiplayer + Handshake)
    coop_transport: CoopTransportMode,
    coop_host_transport: CoopTransportMode,
    coop_session_mode: CoopSessionMode,
    coop_max_players: u8,
    coop_display_name: String,
    coop_room_name: String,
    coop_show_encryption_status: bool,
    coop_require_admission: bool,
    coop_host_shared_info: bool,
    coop_room_bound_save: Option<String>,
    coop_game_launch: coop_game_launch::CoopGameLaunchUi,
    coop_auto_mod_sync: bool,
    coop_auto: coop_auto_mod::CoopAutoMods,
    coop_lobby_step: p2p_view::CoopLobbyStep,
    coop_startup_clipboard: coop_clipboard::StartupRoomClipboard,
    coop_peers: Vec<PeerHandshakeSnapshot>,
    coop_selected_peer: Option<std::net::SocketAddr>,
    coop_lan_scanner: LanRoomScanner,
    coop_host_lan_discoverable: bool,
    tailscale: TailscaleManager,
    tailscale_opened_url: String,
    p2p_role: Option<P2pRole>,
    p2p_handle: Option<P2pTunnelHandle>,
    coop_preflight: coop_preflight::CoopPreflight,
    coop_recovery: coop_retry::CoopRecovery,
    p2p_my_code: String,
    p2p_nat_label: String,
    p2p_nat_hard: bool,
    p2p_peer_input: String,
    p2p_status: String,
    p2p_connected_hint: Option<String>,

    // Bundled Changelog, About App Icon, Categorized Settings, Default Save Dir
    changelog_entries: Vec<ChangelogEntry>,
    show_changelog_modal: bool,
    app_icon_texture: Option<egui::TextureHandle>,
    settings_category: usize,
    show_lang_modal: bool,
    terminal_search: String,
    terminal_level_filter: u8,
    selected_alert_modal: Option<usize>,
    home_layout_drag_idx: Option<usize>,
    home_edit_mode: bool,
    home_drag: Option<home::HomeDrag>,
    home_resize_tile: Option<String>,
    mod_details_archived_cache: Option<(String, usize)>,
    dep_board_mod_dir: Option<String>,
    show_bg_tasks_modal: bool,
    bg_tasks: Vec<BgTaskRecord>,
    next_bg_task_id: u64,
    mods_dir_fingerprint: u64,
    last_mods_watch_at: Instant,
    sleep_inhibitor: Option<crate::process_ctrl::SleepInhibitor>,
    pending_nxm_queue: VecDeque<String>,
    gmcm_show_translated: bool,
    view_guide_step: usize,
    show_save_dir_modal: bool,
    pending_save_action: Option<PendingSaveAction>,

    // Mod Organization (Tags / Custom Categories / Preset Pixel Icons) & Multi-Version Vault
    mod_org: ModOrgStore,
    custom_cat_filter: Option<String>,
    tag_filter: Option<String>,
    show_tag_manager_modal: bool,
    /// Pending batch delete confirmation: (list of (dir_name, display_name), cancel_focus_initialized)
    pending_batch_delete: Option<(Vec<(String, String)>, bool)>,
    /// 10-second single-step undo snapshot after clicking "全关": (profile_id, prev_enabled_mods, captured_at)
    disable_all_undo: Option<(String, Vec<String>, Instant)>,
    /// Pending backup rollback confirmation: (snapshot_path, file_name, is_mod, cancel_focus_initialized)
    pending_rollback: Option<(PathBuf, String, bool, bool)>,
    new_tag_name: String,
    new_tag_color: [u8; 3],
    new_cat_name: String,
    editing_mod_org: Option<(String, String)>,
    version_mgr_mod: Option<(String, String, String, PathBuf)>,
    version_mgr_list: Vec<StoredModVersion>,

    // GitHub Release Auto-Updater (Stable / Preview channel + startup check)
    self_update_rx: Option<Receiver<UpdateCheckEvent>>,
    self_update_status: String,
    self_update_available: Option<ReleaseInfo>,
    self_update_downloading: bool,
    self_update_progress: Option<(u64, u64)>,
    show_auto_update_modal: bool,
    pending_auto_update_modal: Option<Instant>,
    pending_changelog_modal: Option<Instant>,

    // Live Embedded GMCM Controller
    gmcm_mods: Vec<GmcmModSchema>,
    gmcm_selected_mod_id: Option<String>,
    gmcm_last_poll: Instant,
    gmcm_connected: bool,

    // Unified Mod Settings Modal (GMCM live OR config.json fallback) inside MOD Library
    mod_settings_dir: Option<String>,
    mod_settings_section_idx: usize,
    mod_settings_force_json: bool,
    mod_settings_json_text: Option<String>,
    mod_settings_json_error: bool,
    mod_detail_tab: usize,
    multi_select_mode: bool,
    selected_mod_dirs: HashSet<String>,
    mod_settings_cfg_path: Option<PathBuf>,
    mod_settings_cfg_val: Option<Value>,

    // Optional Google Translate for Mod names & config labels
    translator: TranslateManager,
    mod_translations: mod_translation::Warmup,

    // Live runtime performance telemetry (CPU% & RAM MB)
    perf_history: PerfHistory,
    perf_rx: Option<Receiver<PerfSample>>,
    perf_last_poll: Instant,

    // Open-source licenses modal
    show_licenses_modal: bool,
    /// Standalone config-menu mods currently enabled in the active profile (conflict with Junimo Config).
    config_bridge_conflict: Vec<PathBuf>,
    /// "Later" pressed in the conflict dialog: hide it until the next app start.
    config_bridge_dialog_snoozed: bool,

    // Discreet system framework drawer & essential base mods installer
    show_framework_drawer: bool,
    show_essentials_modal: bool,
    essential_selected: HashSet<u64>,

    // Embedded MIT Profiler & JunimoBox Coop Mod-Sync state
    profiler_data: ModProfilerData,
    // Check the optional bundle on startup, settings entry and launch, not every frame.
    debug_mode_available: bool,
    peer_mods: Option<Vec<PeerModSummary>>,
    local_peer_mods_cache: Option<Vec<PeerModSummary>>,

    // Built-in MediaWiki API Stardew Valley Wiki reader (zero browser engine)
    wiki: WikiManager,
    // Dual-engine Theme System (Default Stardew egui + React shadcn/ui + User Theme Standard)
    installed_themes: Vec<InstalledTheme>,
    theme_bridge: Option<ThemeBridgeServer>,
    bridge_last_sync: Instant,

    // SMAPI Log one-click smapi.io shortlink generator
    shortlink_rx: Option<Receiver<Result<ShortlinkResult, String>>>,
    last_shortlink: Option<ShortlinkResult>,

    // File-Level Virtual File Tree (VFS Production) & Mod Bisect Wizard
    last_vfs_summary: Option<VfsSummary>,
    last_vfs_health: Option<VfsHealthReport>,
    bisect_session: Option<crate::bisect::BisectSession>,
    bisect_auto_pin_deps: bool,
    smapi_launched_for_bisect: bool,

    // Silent Onboarding Environment & External Drive Speed Check
    env_check_rx: Option<Receiver<EnvCheckReport>>,
    env_report: Option<EnvCheckReport>,

    // Unified Companion Mod Gateway, Live/Cached Dashboard & Live UpdateTicked God Editor
    companion: CompanionGatewayClient,
    companion_install_status: CompanionInstallStatus,
    cached_dashboards: Vec<(CachedCompanionRecord, CacheFreshness)>,
    selected_dashboard_save: Option<String>,
    dashboard_sub_tab: usize,
    dashboard_npc_search: String,
    dashboard_only_incomplete_bundles: bool,
    dashboard_only_untalked_npcs: bool,
    dashboard_only_giftable_loved_npcs: bool,
    gift_guide: crate::gift_guide::GiftGuideState,
    notifications: crate::notifications::NotificationEngine,
    dashboard_always_on_top: bool,
    live_god_time_of_day: i32,
    live_god_qi_gems: i64,
    live_god_weather_tomorrow: String,
    live_god_freeze_time: bool,
    live_god_synced_save: Option<String>,
    show_bug_solutions_modal: bool,
    show_terrain_reset_modal: bool,
    terrain_reset_req: crate::companion::TerrainResetRequest,
    terrain_reset_busy: bool,
    terrain_reset_last: Option<Result<crate::companion::TerrainResetResponse, String>>,
    bug_solution_search: String,
    mods_sub_tab: usize,
    collections: crate::collections::CollectionStore,
    collection_url_input: String,
    collection_filter: collections_panel::CollectionFilter,
    collection_importing: bool,
    collection_import_rx: Option<Receiver<crate::collections::CollectionImportEvent>>,
    collection_worker_rx: Option<Receiver<crate::collections::CollectionWorkerEvent>>,
    collection_worker_status: String,
    collection_worker_progress: f32,
    collection_cancel_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    fomod_modal: Option<collections_panel::FomodModalSession>,
    nxm_pending_queue: VecDeque<String>,
    external_import_modal: Option<ExternalImportDialog>,
    // Translation drawer
    // P2P UDP mutual-consent mod sync & transfer state
    p2p_incoming_sync_req: Option<(std::net::SocketAddr, Vec<String>)>,
    p2p_transfer_progress: Option<(std::net::SocketAddr, String, f32, bool)>,
    // Stardew Checkup (auto-watching local saves + Perfection + Grandpa + Charging/Profit Calculators)
    checkup_report: Option<CheckupReport>,
    predictor_report: Option<SeedPredictionReport>,
    show_web_log_modal: bool,
    web_log_url_input: String,
    web_log_rx: Option<Receiver<Result<WebLogParseResult, String>>>,
    web_log_result: Option<WebLogParseResult>,
    web_log_error: Option<String>,
    // v4.0.0: SMAPI Compatibility DB, Crop Profit Engine, Farm Planner & i18n Validator
    compat_db: CompatDatabase,
    compat_sync_rx: Option<Receiver<Result<CompatDatabase, String>>>,
    i18n_audit_reports: Vec<ModI18nAuditReport>,
    i18n_audit_rx: Option<Receiver<Vec<ModI18nAuditReport>>>,
    i18n_audit_scanned: bool,
    profit_season: ProfitSeason,
    profit_days: u32,
    profit_fert: FertilizerKind,
    profit_method: ProcessMethod,
    profit_tiller: bool,
    studio_sub_tab: usize,
    farm_planner: FarmPlannerGrid,
    planner_tool: PlannerTool,
    checkup_selected_save: Option<(PathBuf, String)>,
    checkup_sub_tab: usize,
    checkup_last_watch: Instant,
    advisor: advisor_panel::AdvisorPanelState,
    command_palette: command_palette::CommandPaletteState,
    mods_health_alerts_expanded: bool,
    terminal_auto_scroll: bool,
    cmd_history: Vec<String>,
    cmd_history_idx: Option<usize>,
    pending_backpack_shrink: Option<i64>,
    mod_sort: ModSortMode,
    vfs_fallback_hint_shown: bool,
    predictor_panel: predictor_panel::PredictorPanelState,
    coop_hub: crate::coop_hub::CoopHubRuntime,
    coop_hub_panel: coop_hub_panel::CoopHubPanelState,
    coop_invite_service: Option<crate::p2p::CoopInviteService>,
    coop_friend_signaling: coop_friends::CoopFriendSignaling,
    local_coop_integrity: Option<crate::coop_hub::PeerIntegrityReport>,
    coop_local_peer_id: String,
    coop_last_panel_broadcast: Instant,
    coop_last_broadcast_seq: u64,
    calc_lightning_rods: u32,
    calc_solar_panels: u32,
    calc_storm_days: u32,
    calc_target_batteries: u32,
    calc_kegs: u32,
    calc_fruit_price: i64,
    calc_artisan: bool,
    // One-Click Rollback to Yesterday + God Mode (Cheat Mode) Gate & Live Item Spawner
    yesterday_saves: Vec<YesterdaySaveInfo>,
    show_god_mode_confirm_modal: bool,
    god_item_catalog: Vec<GameItemEntry>,
    god_item_search: String,
    god_item_category: String,
    god_item_custom_id: String,
    god_item_count: i32,
    god_item_quality: i32,
    // Wiki TOC collapse & scroll-to-heading
    wiki_toc_collapsed: bool,
    wiki_scroll_target: Option<String>,
    custom_wiki_name: String,
    custom_wiki_api: String,
    custom_wiki_base: String,
    custom_wiki_lang: String,
    custom_wiki_probe_msg: Option<String>,
    custom_wiki_probe_rx: Option<std::sync::mpsc::Receiver<Result<(String, String), String>>>,
    // Multi-protocol Cloud Sync
    cloud_sync_rx: Option<Receiver<Result<String, String>>>,
    cloud_sync_pulls_config: bool,
    cloud_sync_is_pulling: bool,
    cloud_sync_status: String,
    // Freeze Mode (0% CPU) & Timed AFK Mode
    game_frozen: bool,
    restore_pause_on_resume: bool,
    game_launched_at: Option<Instant>,
    /// Why the companion could not be put into this launch's mods folder (None = it was).
    companion_link_error: Option<String>,
    /// When SMAPI finished loading mods while the companion was still not connected.
    companion_wait_since: Option<Instant>,
    /// The automatic companion check already ran for this launch.
    companion_watchdog_done: bool,
    freeze_started_at: Option<Instant>,
    /// First click on 回床保存退出 arms it; a second click within a few seconds sends it.
    quick_exit_armed_at: Option<Instant>,
    total_frozen_secs: u64,
    afk_active: bool,
    afk_started_at: Option<Instant>,
    afk_target_minutes: u32,
    // Conflict Visual Gallery Modal
    conflict_gallery_idx: Option<usize>,
    conflict_gallery_a_textures: Vec<(String, egui::TextureHandle)>,
    conflict_gallery_b_textures: Vec<(String, egui::TextureHandle)>,
    // Keybind Heatmap Cache
    keybind_map: Heatmap,
    selected_keybind_cap: Option<String>,
    // Timelapse & Branded Screenshot Studio
    timelapse_selected_save: Option<(PathBuf, String)>,
    timelapse_auto_frame_border: bool,
    timelapse_job_rx: Option<Receiver<Result<String, String>>>,
    timelapse_frame_count: Option<TimelapseViewCache>,
    // Live Photo Studio (Synchronized Companion Mod capture & multi-platform export)
    live_photo_status: crate::live_photo::LivePhotoStatus,
    live_photo_last_poll: Instant,
    live_photo_config_synced: bool,
    live_photo_handled_job_id: String,
    live_photo_export_rx: Option<Receiver<Result<crate::live_photo::LivePhotoExportResult, String>>>,
    live_photo_last_job: Option<crate::live_photo::LivePhotoReadyJob>,
    live_photo_last_result: Option<crate::live_photo::LivePhotoExportResult>,
    live_photo_preview_tex: Option<egui::TextureHandle>,
    live_photo_last_msg: String,
    live_photo_use_custom_export: bool,
    live_photo_custom_ios: bool,
    live_photo_custom_android: bool,
    live_photo_custom_mp4: bool,
    live_photo_custom_caption: String,
    show_live_photo_settings_modal: bool,
    show_notify_settings_modal: bool,
}

/// Backdrops and window surfaces need mouse clicks, but must never take a Tab stop.
fn modal_pointer_sense() -> egui::Sense {
    egui::Sense::click() - egui::Sense::focusable_noninteractive()
}

#[derive(Clone, Default)]
struct DeskModalFocus {
    active: bool,
    restore: Option<egui::Id>,
}

/// Isolate the Classic desk on the very first visible modal frame, not just
/// once egui has a modal layer from the previous frame.
fn sync_desk_modal_focus(ctx: &egui::Context, modal: bool) {
    let key = egui::Id::new("classic-desk-modal-focus");
    let mut state = ctx.data_mut(|d| d.get_temp::<DeskModalFocus>(key)).unwrap_or_default();
    let focused = ctx.memory(|m| m.focused());
    let desk_focus = focused.filter(|id| {
        ctx.read_response(*id)
            .is_some_and(|r| r.layer_id.order == egui::Order::Background)
    });
    if modal {
        if !state.active && desk_focus.is_some() {
            state.restore = desk_focus;
        }
        if let Some(id) = desk_focus {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
    } else if state.restore.is_some() {
        if ctx.memory(|m| m.top_modal_layer().is_none()) {
            if let Some(id) = state.restore.take() {
                // A widget from another view may have disappeared while the
                // overlay was open. In that case leave focus unset.
                if desk_focus.is_none() && ctx.read_response(id).is_some() {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
            }
        } else {
            ctx.request_repaint();
        }
    }
    state.active = modal;
    ctx.data_mut(|d| d.insert_temp(key, state));
}

fn disable_modal_background(ui: &mut egui::Ui, modal: bool) {
    if modal {
        ui.disable();
    }
}

/// Unified modal backdrop helper: paints a dimmed overlay that closes on Esc or outside click.
fn stardew_modal_backdrop(ctx: &egui::Context, backdrop_id: &str, alpha: u8) -> bool {
    let screen = ctx.screen_rect();
    let mut dismiss = ctx.input(|i| i.key_pressed(Key::Escape));
    let backdrop = egui::Area::new(egui::Id::new(backdrop_id))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .movable(false)
        .sense(egui::Sense::hover());
    ctx.memory_mut(|m| m.set_modal_layer(backdrop.layer()));
    backdrop.show(ctx, |ui| {
        let resp = ui.allocate_rect(screen, modal_pointer_sense());
        ui.painter()
            .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(30, 12, 6, alpha));
        if resp.clicked() {
            dismiss = true;
        }
    });
    dismiss
}

#[cfg(test)]
mod classic_modal_focus_tests {
    use super::*;

    fn key(key: egui::Key, shift: bool) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers { shift, ..Default::default() },
        }
    }

    #[test]
    fn classic_dialog_owns_tab_enter_escape_and_restores_desk_focus() {
        let ctx = egui::Context::default();
        let mut open = false;
        let mut desk_id = None;
        let mut buttons = [None, None];
        let mut desk_clicks = 0;
        let mut modal_clicks = 0;

        let mut frame = |open: &mut bool, event: Option<egui::Event>| {
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(840.0, 640.0))),
                    events: event.into_iter().collect(),
                    ..Default::default()
                },
                |ctx| {
                    sync_desk_modal_focus(ctx, *open);
                    egui::CentralPanel::default().show(ctx, |ui| {
                        disable_modal_background(ui, *open);
                        let desk = ui.button("Underlying desk action");
                        desk_id = Some(desk.id);
                        desk_clicks += usize::from(desk.clicked());
                    });
                    if *open {
                        if stardew_modal_backdrop(ctx, "test_modal_backdrop", 170) {
                            *open = false;
                        }
                        egui::Area::new(egui::Id::new("test_modal_card"))
                            .sense(modal_pointer_sense())
                            .order(egui::Order::Foreground)
                            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                            .show(ctx, |ui| {
                                for (i, label) in ["Apply", "Cancel"].into_iter().enumerate() {
                                    let button = ui.button(label);
                                    buttons[i] = Some(button.id);
                                    modal_clicks += usize::from(button.clicked());
                                }
                            });
                    }
                },
            );
            (desk_id.unwrap(), buttons, desk_clicks, modal_clicks, ctx.memory(|m| m.focused()))
        };

        let (desk, _, _, _, _) = frame(&mut open, None);
        ctx.memory_mut(|m| m.request_focus(desk));
        open = true;
        let (_, _, desk_clicks, modal_clicks, focus) = frame(&mut open, Some(key(egui::Key::Enter, false)));
        assert_eq!((desk_clicks, modal_clicks, focus), (0, 0, None));

        // Let egui finish the first layout-only sizing frame.
        let (_, ids, _, _, _) = frame(&mut open, None);
        let (_, _, _, _, focus) = frame(&mut open, Some(key(egui::Key::Tab, false)));
        assert_eq!(focus, ids[0]);
        let (_, _, _, _, focus) = frame(&mut open, Some(key(egui::Key::Tab, false)));
        assert_eq!(focus, ids[1]);
        frame(&mut open, Some(key(egui::Key::Tab, true)));
        let (_, _, _, _, focus) = frame(&mut open, None);
        assert_eq!(focus, ids[0]);

        let (_, _, desk_clicks, modal_clicks, _) = frame(&mut open, Some(key(egui::Key::Enter, false)));
        assert_eq!((desk_clicks, modal_clicks), (0, 1));
        frame(&mut open, Some(key(egui::Key::Escape, false)));
        assert!(!open);
        frame(&mut open, None);
        let (_, _, desk_clicks, modal_clicks, focus) = frame(&mut open, None);
        assert_eq!((desk_clicks, modal_clicks, focus), (0, 1, Some(desk)));
    }
}

impl JunimoApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::theme::apply_stardew_theme(&cc.egui_ctx);
        crate::macos_menu::bind_quit_ui(&cc.egui_ctx);
        install_native_macos_menu();

        let mut config = AppConfig::load();
        if config.games.is_empty() {
            for (name, dir, kind) in detect_all_games() {
                config.upsert_game(name, dir, kind);
            }
        }
        let paths = match config.active_game_dir() {
            Some(g) if g.is_dir() => GamePaths::from_game_dir(g),
            _ => GamePaths::detect(),
        };
        if config.active_game_dir().is_none() {
            if let Some(g) = paths.game_dir.clone() {
                let kind = AppConfig::infer_game_kind(&g);
                config.upsert_game("自动探测星露谷".into(), g, kind);
            }
        }

        let library_dir = config.active_library_path();
        let mut profiles = ProfileStore::load();

        let lib_empty = fs::read_dir(&library_dir)
            .map(|mut it| it.next().is_none())
            .unwrap_or(true);
        if lib_empty {
            if let Some(game_mods) = paths.mods_dir.as_deref() {
                if let Ok(imported) = import_existing_game_mods_to_library(game_mods, &library_dir) {
                    for (name, was_enabled) in imported {
                        if was_enabled {
                            profiles.set_enabled_in_active(&name, true);
                        }
                    }
                }
            }
        }

        let show_onboarding = !config.onboarding_dismissed;
        let detected_saves = detect_stardew_saves();
        let save_previews = scan_save_previews(&config.all_save_roots());
        let saves_size_bytes = stardew_saves_dir()
            .as_deref()
            .map(dir_size_bytes)
            .unwrap_or(0);
        let backups = list_backups(&config.backup_root_dir());
        i18n::set_active_lang(AppLang::from_code(&config.ui_lang));
        let initial_wiki_lang = WikiLang::from_code(&config.wiki_lang);
        let mut initial_wiki = WikiManager::new(initial_wiki_lang);
        initial_wiki.sync_config(&config);
        let installed_themes = list_all_themes();
        // Default opening theme is ALWAYS Stardew Native unless user explicitly saved a custom native token theme.
        if config.active_theme_id.is_empty() {
            config.active_theme_id = DEFAULT_THEME_ID.to_string();
        }
        let active_theme_meta = find_theme(&config.active_theme_id);
        if active_theme_meta.manifest.engine == ThemeEngine::NativeEgui {
            crate::theme::apply_native_theme_tokens(&cc.egui_ctx, active_theme_meta.manifest.native_tokens.as_ref());
        }

        set_sfx_enabled(config.enable_ui_sfx);
        let check_on_start = config.auto_check_updates && !show_onboarding;
        let startup_update_rx = if check_on_start {
            Some(spawn_check_github_release(config.update_channel))
        } else {
            None
        };
        let startup_update_status = if check_on_start {
            format!("启动时正在检查 {} 更新…", config.update_channel.label())
        } else {
            String::new()
        };
        let show_changelog_on_start = config.onboarding_dismissed
            && config.last_seen_changelog_version != env!("CARGO_PKG_VERSION");
        let coop_local_peer_id = format!("peer-{}", crate::coop_hub::now_ms() % 1_000_000);
        let mut app = Self {
            config,
            paths,
            library_dir,
            profiles,
            detected_saves,
            save_previews,
            mods: Vec::new(),
            conflicts: Vec::new(),
            view: ActiveView::Home,
            view_switched_at: Instant::now(),
            search: String::new(),
            filter: FilterTab::All,
            category_filter: None,
            grid_mode: true,
            show_lib_profile_drawer: false,
            show_add_mod_popup: false,
            show_vortex_guide_modal: false,
            important_modal: None,
            pending_nxm_after_key: None,
            expanded_chain_dir: None,
            confirm_delete: None,
            status_msg: None,
            toast_expires_at: None,
            show_onboarding,
            onboarding_step: 0,
            onboarding_update_channel: None,
            update_channel_confirmation: None,
            onboarding_step_at: Instant::now(),
            onboarding_dir: 1.0,
            onboarding_furthest: 0,
            onboarding_more: false,
            tour: None,
            tour_anchors: HashMap::new(),
            tour_focus: None,
            nxm_registered: crate::nexus::is_nxm_protocol_registered(),
            show_new_profile_bar: false,
            new_profile_name: String::new(),
            new_profile_save: None,
            new_profile_copy_current: false,
            new_game_name: String::new(),
            latest_smapi: None,
            release_rx: None,
            install_rx: None,
            install_progress: 0.0,
            install_stage: String::new(),
            install_logs: Vec::new(),
            update_check_rx: None,
            available_updates: HashMap::new(),
            batch_update_queue: VecDeque::new(),
            waiting_for_nxm_before_next_batch: false,
            last_nexus_result: None,
            smapi_proc: None,
            smapi_session_paths: None,
            smapi_proc_second: None,
            pending_second_launch_at: None,
            exit_gate: ExitGate::default(),
            ready_update_for_install: None,
            runtime_status: RuntimeModStatus::default(),
            console_logs: Vec::new(),
            smart_alerts: Vec::new(),
            cmd_input: String::new(),
            backups,
            saves_size_bytes,
            last_periodic_backup: Instant::now(),
            show_advanced_editor: false,
            show_save_picker_modal: false,
            save_config_editor: SaveConfigEditor::default(),
            god_fields: None,
            nexus_user: None,
            nexus_rx: None,
            nexus_check: None,
            current_during_batch: Vec::new(),
            nexus_progress: 0.0,
            nexus_stage: String::new(),
            link_import_input: String::new(),
            last_nxm_poll: Instant::now() - Duration::from_secs(5),
            thumb_mgr: ThumbManager::new(),
            thumb_textures: HashMap::new(),
            thumb_texture_order: VecDeque::new(),
            cached_mod_load_weights: Vec::new(),
            cached_derived_dashboard: None,
            skin_preview_title: None,
            skin_preview_textures: Vec::new(),
            preset_store: PresetStore::load(),
            preset_selected_dirs: HashSet::new(),
            new_preset_name: String::new(),
            new_preset_desc: String::new(),
            preset_import_code: String::new(),
            last_exported_preset_code: String::new(),
            preset_missing_mods: Vec::new(),
            coop_transport: CoopTransportMode::Lan,
            coop_host_transport: CoopTransportMode::Lan,
            coop_session_mode: CoopSessionMode::Duo,
            coop_max_players: 4,
            coop_display_name: std::env::var("USER")
                .or_else(|_| std::env::var("USERNAME"))
                .unwrap_or_else(|_| "农场主".into()),
            coop_room_name: String::new(),
            coop_show_encryption_status: false,
            coop_require_admission: true,
            coop_host_shared_info: false,
            coop_room_bound_save: None,
            coop_game_launch: coop_game_launch::CoopGameLaunchUi::default(),
            coop_auto_mod_sync: false,
            coop_auto: coop_auto_mod::CoopAutoMods::default(),
            coop_lobby_step: p2p_view::CoopLobbyStep::ChooseRole,
            coop_startup_clipboard: coop_clipboard::StartupRoomClipboard::new(show_onboarding),
            coop_peers: Vec::new(),
            coop_selected_peer: None,
            coop_lan_scanner: LanRoomScanner::new(),
            coop_host_lan_discoverable: false,
            tailscale: TailscaleManager::new(),
            tailscale_opened_url: String::new(),
            p2p_role: None,
            p2p_handle: None,
            coop_preflight: coop_preflight::CoopPreflight::startup(),
            coop_recovery: coop_retry::CoopRecovery::default(),
            p2p_my_code: String::new(),
            p2p_nat_label: String::new(),
            p2p_nat_hard: false,
            p2p_peer_input: String::new(),
            p2p_status: String::new(),
            p2p_connected_hint: None,
            changelog_entries: load_bundled_changelog(),
            show_changelog_modal: false,
            app_icon_texture: None,
            settings_category: 0,
            show_lang_modal: false,
            terminal_search: String::new(),
            terminal_level_filter: 0,
            selected_alert_modal: None,
            home_layout_drag_idx: None,
            home_edit_mode: false,
            home_drag: None,
            home_resize_tile: None,
            mod_details_archived_cache: None,
            dep_board_mod_dir: None,
            show_bg_tasks_modal: false,
            bg_tasks: Vec::new(),
            next_bg_task_id: 1,
            mods_dir_fingerprint: 0,
            last_mods_watch_at: Instant::now(),
            sleep_inhibitor: None,
            pending_nxm_queue: VecDeque::new(),
            gmcm_show_translated: true,
            view_guide_step: 0,
            show_save_dir_modal: false,
            pending_save_action: None,
            mod_org: ModOrgStore::load(),
            custom_cat_filter: None,
            tag_filter: None,
            show_tag_manager_modal: false,
            pending_batch_delete: None,
            disable_all_undo: None,
            pending_rollback: None,
            new_tag_name: String::new(),
            new_tag_color: PRESET_TAG_COLORS[0].1,
            new_cat_name: String::new(),
            editing_mod_org: None,
            version_mgr_mod: None,
            version_mgr_list: Vec::new(),
            self_update_rx: startup_update_rx,
            self_update_status: startup_update_status,
            self_update_available: None,
            self_update_downloading: false,
            self_update_progress: None,
            show_auto_update_modal: false,
            pending_auto_update_modal: None,
            pending_changelog_modal: None,
            gmcm_mods: Vec::new(),
            gmcm_selected_mod_id: None,
            gmcm_last_poll: Instant::now() - Duration::from_secs(5),
            gmcm_connected: false,
            mod_settings_dir: None,
            mod_settings_section_idx: 0,
            mod_settings_force_json: false,
            mod_settings_json_text: None,
            mod_settings_json_error: false,
            mod_detail_tab: 0,
            multi_select_mode: false,
            selected_mod_dirs: HashSet::new(),
            mod_settings_cfg_path: None,
            mod_settings_cfg_val: None,
            translator: TranslateManager::new(),
            mod_translations: mod_translation::Warmup::default(),
            perf_history: PerfHistory::default(),
            perf_rx: None,
            perf_last_poll: Instant::now() - Duration::from_secs(5),
            show_licenses_modal: false,
            config_bridge_conflict: Vec::new(),
            config_bridge_dialog_snoozed: false,
            show_framework_drawer: false,
            show_essentials_modal: false,
            essential_selected: ESSENTIAL_BASE_MODS
                .iter()
                .filter(|e| e.default_checked)
                .map(|e| e.nexus_id)
                .collect(),
            profiler_data: ModProfilerData::default(),
            debug_mode_available: debug_mode_available(),
            peer_mods: None,
            local_peer_mods_cache: None,
            wiki: initial_wiki,
            installed_themes,
            theme_bridge: None,
            bridge_last_sync: Instant::now() - Duration::from_secs(5),
            shortlink_rx: None,
            last_shortlink: None,
            last_vfs_summary: None,
            last_vfs_health: None,
            bisect_session: crate::bisect::BisectSession::load(),
            bisect_auto_pin_deps: true,
            smapi_launched_for_bisect: false,
            env_check_rx: None,
            env_report: None,
            companion: CompanionGatewayClient::start(),
            companion_install_status: CompanionInstallStatus::NoGameDir,
            cached_dashboards: Vec::new(),
            selected_dashboard_save: None,
            dashboard_sub_tab: 0,
            dashboard_npc_search: String::new(),
            dashboard_only_incomplete_bundles: true,
            dashboard_only_untalked_npcs: false,
            dashboard_only_giftable_loved_npcs: false,
            gift_guide: crate::gift_guide::GiftGuideState::new(),
            notifications: crate::notifications::NotificationEngine::new(),
            dashboard_always_on_top: false,
            live_god_time_of_day: 900,
            live_god_qi_gems: 0,
            live_god_weather_tomorrow: "Sun".to_string(),
            live_god_freeze_time: false,
            live_god_synced_save: None,
            show_bug_solutions_modal: false,
            show_terrain_reset_modal: false,
            terrain_reset_req: crate::companion::TerrainResetRequest::default(),
            terrain_reset_busy: false,
            terrain_reset_last: None,
            bug_solution_search: String::new(),
            mods_sub_tab: 0,
            collections: crate::collections::CollectionStore::load(),
            collection_url_input: String::new(),
            collection_filter: collections_panel::CollectionFilter::All,
            collection_importing: false,
            collection_import_rx: None,
            collection_worker_rx: None,
            collection_worker_status: String::new(),
            collection_worker_progress: 0.0,
            collection_cancel_flag: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            fomod_modal: None,
            nxm_pending_queue: VecDeque::new(),
            external_import_modal: None,
            p2p_incoming_sync_req: None,
            p2p_transfer_progress: None,
            checkup_report: None,
            predictor_report: None,
            show_web_log_modal: false,
            web_log_url_input: String::new(),
            web_log_rx: None,
            web_log_result: None,
            web_log_error: None,
            compat_db: CompatDatabase::load_cached_or_baseline(),
            compat_sync_rx: None,
            i18n_audit_reports: Vec::new(),
            i18n_audit_rx: None,
            i18n_audit_scanned: false,
            profit_season: ProfitSeason::Summer,
            profit_days: 28,
            profit_fert: FertilizerKind::DeluxeSpeedGro,
            profit_method: ProcessMethod::Keg,
            profit_tiller: true,
            studio_sub_tab: 0,
            farm_planner: FarmPlannerGrid::default(),
            planner_tool: PlannerTool::IridiumSprinkler,
            checkup_selected_save: None,
            checkup_sub_tab: 0,
            checkup_last_watch: Instant::now() - Duration::from_secs(5),
            advisor: advisor_panel::AdvisorPanelState::default(),
            command_palette: command_palette::CommandPaletteState::default(),
            mods_health_alerts_expanded: false,
            terminal_auto_scroll: true,
            cmd_history: Vec::new(),
            cmd_history_idx: None,
            pending_backpack_shrink: None,
            mod_sort: ModSortMode::NameAsc,
            vfs_fallback_hint_shown: false,
            predictor_panel: predictor_panel::PredictorPanelState::default(),
            coop_hub: crate::coop_hub::CoopHubRuntime::load(),
            coop_hub_panel: coop_hub_panel::CoopHubPanelState::default(),
            coop_invite_service: None,
            coop_friend_signaling: coop_friends::CoopFriendSignaling::default(),
            local_coop_integrity: None,
            coop_local_peer_id,
            coop_last_panel_broadcast: Instant::now() - Duration::from_secs(10),
            coop_last_broadcast_seq: 0,
            calc_lightning_rods: 15,
            calc_solar_panels: 10,
            calc_storm_days: 4,
            calc_target_batteries: 50,
            calc_kegs: 116,
            calc_fruit_price: 550,
            calc_artisan: true,
            yesterday_saves: Vec::new(),
            show_god_mode_confirm_modal: false,
            god_item_catalog: builtin_stardew_items(),
            god_item_search: String::new(),
            god_item_category: "全部".to_string(),
            god_item_custom_id: String::new(),
            god_item_count: 1,
            god_item_quality: 0,
            wiki_toc_collapsed: false,
            wiki_scroll_target: None,
            custom_wiki_name: String::new(),
            custom_wiki_api: String::new(),
            custom_wiki_base: String::new(),
            custom_wiki_lang: "zh".to_string(),
            custom_wiki_probe_msg: None,
            custom_wiki_probe_rx: None,
            cloud_sync_rx: None,
            cloud_sync_pulls_config: false,
            cloud_sync_is_pulling: false,
            cloud_sync_status: String::new(),
            game_frozen: false,
            restore_pause_on_resume: false,
            game_launched_at: None,
            companion_link_error: None,
            companion_wait_since: None,
            companion_watchdog_done: false,
            freeze_started_at: None,
            quick_exit_armed_at: None,
            total_frozen_secs: 0,
            afk_active: false,
            afk_started_at: None,
            afk_target_minutes: 30,
            conflict_gallery_idx: None,
            conflict_gallery_a_textures: Vec::new(),
            conflict_gallery_b_textures: Vec::new(),
            keybind_map: Heatmap::default(),
            selected_keybind_cap: None,
            timelapse_selected_save: None,
            timelapse_auto_frame_border: true,
            timelapse_job_rx: None,
            timelapse_frame_count: None,
            live_photo_status: crate::live_photo::LivePhotoStatus::default(),
            live_photo_last_poll: Instant::now() - Duration::from_secs(10),
            live_photo_config_synced: false,
            live_photo_handled_job_id: String::new(),
            live_photo_export_rx: None,
            live_photo_last_job: None,
            live_photo_last_result: None,
            live_photo_preview_tex: None,
            live_photo_last_msg: String::new(),
            live_photo_use_custom_export: false,
            live_photo_custom_ios: true,
            live_photo_custom_android: true,
            live_photo_custom_mp4: true,
            live_photo_custom_caption: String::new(),
            show_live_photo_settings_modal: false,
            show_notify_settings_modal: false,
        };
        if app.config.enable_companion_mod {
            if let Some(gd) = app.paths.game_dir.clone() {
                let mode = app.config.config_bridge_mode;
                std::thread::spawn(move || {
                    if let Err(err) = silent_sync_companion_if_outdated(&gd, true, mode) {
                        app_log::log_error("COMPANION", format!("Startup sync failed: {err}"));
                    }
                });
            }
        }
        if show_changelog_on_start {
            app.request_open_changelog_modal();
        }
        app.refresh_companion_status_and_cache();
        app.env_check_rx = Some(spawn_silent_env_check(
            app.paths.game_dir.clone(),
            app.library_dir.clone(),
        ));
        app.reload_mods();
        app.check_smapi_update_async();
        app.start_silent_batch_update_check();
        app
    }

    fn check_smapi_update_async(&mut self) {
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let _ = tx.send(fetch_latest_smapi_release());
        });
        self.release_rx = Some(rx);
    }

    fn start_silent_batch_update_check(&mut self) {
        if self.update_check_rx.is_some() || self.mods.is_empty() {
            return;
        }
        self.current_during_batch.clear();
        self.update_check_rx = Some(spawn_batch_update_check(self.mods.clone()));
        self.register_bg_task("update_check", "后台批量检查 Mod 更新".into(), "正在查询 SMAPI 更新…".into());
    }

    fn start_batch_auto_update(&mut self) {
        self.batch_update_queue.clear();
        for m in &self.mods {
            if self.available_updates.contains_key(&m.dir_name) {
                if let Some(nid) = m.nexus_id {
                    self.batch_update_queue.push_back((m.name.clone(), nid));
                }
            }
        }
        if self.batch_update_queue.is_empty() {
            self.set_status("没有支持自动更新的 Nexus Mod", false);
            return;
        }
        self.maybe_backup_on_action("批量更新前");
        let total = self.batch_update_queue.len();
        self.set_status(format!("已加入 {total} 个 Mod 到自动更新队列"), false);
        self.pump_batch_update_queue();
    }

    fn pump_batch_update_queue(&mut self) {
        if self.nexus_rx.is_some() {
            return;
        }
        if let Some((name, nid)) = self.batch_update_queue.pop_front() {
            self.trigger_mod_update(name, Some(nid));
        }
    }

    fn smapi_has_update(&self) -> bool {
        match (&self.latest_smapi, &self.paths.smapi_version) {
            (Some(latest), Some(curr)) => is_newer_version(&latest.version, curr),
            _ => false,
        }
    }

    pub(super) fn derived_dashboard_for(&mut self, state: &RawGameState) -> crate::companion::DerivedDashboard {
        if let Some((seq, ref folder, ref derived)) = self.cached_derived_dashboard {
            if seq == state.snapshot_seq && folder == &state.save_folder {
                return derived.clone();
            }
        }
        let d = crate::companion::compute_derived_with_gifts(state, &self.gift_guide.catalog);
        self.cached_derived_dashboard = Some((state.snapshot_seq, state.save_folder.clone(), d.clone()));
        d
    }

    fn reload_mods(&mut self) {
        self.keybind_map = Heatmap::default();
        self.local_peer_mods_cache = None;
        self.paths.refresh();
        self.library_dir = self.config.active_library_path();
        self.mods = scan_library_mods(&self.library_dir, &self.profiles.active().enabled_mods);
        self.mod_translations.invalidate();
        self.mark_coop_inventory_changed();
        retain_applicable_updates(&mut self.available_updates, &self.mods);
        for alert in &mut self.smart_alerts {
            alert.resolve_installed_update(&self.mods);
        }
        self.cached_mod_load_weights = estimate_mod_load_weights(&self.mods, 8);
        self.conflicts = detect_mod_conflicts(&self.mods);
        self.confirm_delete = None;
        self.refresh_config_bridge_conflict();

        // Lazy thumbnail prefetch: only warm up first 18 visible mods to prevent network storms on 1000+ mod collections
        for m in self.mods.iter().take(18) {
            if let Some(nid) = m.nexus_id {
                self.thumb_mgr.request(nid, &self.config.nexus_api_key);
            }
        }
    }

    fn refresh_backups(&mut self) {
        self.saves_size_bytes = stardew_saves_dir()
            .as_deref()
            .map(dir_size_bytes)
            .unwrap_or(0);
        self.backups = list_backups(&self.config.backup_root_dir());
        self.yesterday_saves = list_yesterday_rollbacks(&self.config.all_save_roots());
        self.detected_saves = detect_stardew_saves();
        self.save_previews = scan_save_previews(&self.config.all_save_roots());
    }

    fn run_save_backup(&mut self, reason: &str) {
        let Some(saves_dir) = stardew_saves_dir() else {
            self.set_status("未找到星露谷存档目录", true);
            return;
        };
        let bkp_root = self.config.backup_root_dir();
        match create_save_backup(&saves_dir, &bkp_root, reason, &self.config.backup) {
            Ok(snap) => {
                self.refresh_backups();
                self.last_periodic_backup = Instant::now();
                self.set_status(
                    format!("已备份存档（{} · {}）", reason, format_bytes(snap.size_bytes)),
                    false,
                );
            }
            Err(err) => self.set_status(err, true),
        }
    }

    fn maybe_backup_on_action(&mut self, reason: &str) {
        if self.config.backup.on_mod_action {
            if let Some(saves_dir) = stardew_saves_dir() {
                if saves_dir.is_dir() {
                    let bkp_root = self.config.backup_root_dir();
                    let _ = create_save_backup(&saves_dir, &bkp_root, reason, &self.config.backup);
                    self.refresh_backups();
                }
            }
        }
    }

    fn set_status(&mut self, msg: impl Into<String>, is_err: bool) {
        self.status_msg = Some((msg.into(), is_err));
        self.toast_expires_at = Some(Instant::now() + Duration::from_millis(4500));
    }

    fn show_important_notice(&mut self, title: impl Into<String>, body: impl Into<String>, is_err: bool) {
        let t = title.into();
        let b = body.into();
        if is_err {
            app_log::log_error("NOTICE", format!("{t}: {b}"));
        } else {
            app_log::log_info("NOTICE", format!("{t}: {b}"));
        }
        self.important_modal = Some((t, b, is_err));
    }

    fn is_game_running_any(&self) -> bool {
        self.smapi_proc.is_some()
            || self.smapi_proc_second.is_some()
            || crate::process_ctrl::is_stardew_process_running()
    }


    fn open_add_mod_entry(&mut self) {
        if self.config.import_prefer_file_tree {
            self.pick_and_install_archive();
        } else {
            self.show_add_mod_popup = true;
        }
    }

    fn add_game_folder_dialog(&mut self, kind: GameKind) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title(crate::i18n::localize_str("选择 Stardew Valley.app 或游戏目录").as_ref())
            .pick_folder()
        {
            let game_dir = normalize_game_dir(folder);
            let name = if self.new_game_name.trim().is_empty() {
                format!(
                    "{} ({})",
                    kind.label(),
                    game_dir.file_name().and_then(|s| s.to_str()).unwrap_or("Stardew")
                )
            } else {
                self.new_game_name.trim().to_string()
            };
            self.new_game_name.clear();
            self.config.upsert_game(name.clone(), game_dir.clone(), kind);
            self.paths = GamePaths::from_game_dir(game_dir);
            self.reload_mods();
            self.set_status(format!("已添加游戏「{name}」"), false);
        }
    }

    fn add_extra_save_dir_dialog(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title(crate::i18n::localize_str("选择额外的星露谷存档目录（Saves）").as_ref())
            .pick_folder()
        {
            if !self.config.extra_save_dirs.contains(&folder) {
                self.config.extra_save_dirs.push(folder);
                self.config.save();
                self.refresh_backups();
                self.set_status("已添加额外存档目录", false);
            }
        }
    }

    fn add_library_dialog(&mut self) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title(crate::i18n::localize_str("选择或新建 MOD 文档库目录").as_ref())
            .pick_folder()
        {
            let name = folder
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("自定义 MOD 库")
                .to_string();
            self.config.add_library(name.clone(), folder);
            self.reload_mods();
            self.set_status(format!("已切换到 MOD 库「{name}」"), false);
        }
    }

    fn start_smapi_install(&mut self) {
        if self.install_rx.is_some() {
            return;
        }
        let Some(game_dir) = self.paths.game_dir.clone() else {
            self.set_status("请先添加星露谷游戏目录", true);
            return;
        };
        self.install_logs.clear();
        self.install_progress = 0.05;
        self.install_stage = "准备安装 SMAPI…".into();
        self.install_rx = Some(spawn_smapi_installer(game_dir));
    }

    fn block_game_start_during_cloud_pull(&mut self) -> bool {
        let pulling = self.cloud_sync_is_pulling && self.cloud_sync_rx.is_some();
        if pulling {
            self.set_status("Cloud sync is pulling data. Wait for it to finish before starting the game.", true);
        }
        pulling
    }

    fn start_embedded_smapi(&mut self) {
        if self.block_game_start_during_cloud_pull() {
            return;
        }
        if self.is_game_running_any() || self.pending_second_launch_at.is_some() {
            self.view = ActiveView::Home;
            return;
        }
        let Some(game_dir) = self.paths.game_dir.clone() else {
            self.set_status("请先配置星露谷游戏目录", true);
            return;
        };
        if self.paths.smapi_bin.is_none() {
            self.set_status("尚未安装 SMAPI，请在首页一键安装", true);
            self.view = ActiveView::Home;
            return;
        }

        if self.config.backup.on_launch {
            self.run_save_backup("启动前备份");
        }

        let isolated_mods_dir = match self.profiles.materialize_active_profile_with_mode(&self.library_dir, self.config.enable_vfs).map(|(dir, sum)| {
            if let Some(ref s) = sum {
                if s.symlink_fallback_to_copy > 0 && !self.vfs_fallback_hint_shown {
                    self.vfs_fallback_hint_shown = true;
                    self.set_status(
                        format!(
                            "提示：VFS 有 {} 个文件从软链接降级为复制。建议开启 Windows 开发者模式以启用零复制软链接，可大幅加快切换并节省磁盘空间。",
                            s.symlink_fallback_to_copy
                        ),
                        false,
                    );
                }
            }
            self.last_vfs_summary = sum;
            dir
        }) {
            Ok(dir) => dir,
            Err(err) => {
                self.set_status(err, true);
                return;
            }
        };
        self.companion_link_error = ensure_companion_in_profile(
            &game_dir,
            &isolated_mods_dir,
            self.config.enable_companion_mod,
            self.config.config_bridge_mode,
        ).err();
        self.companion_wait_since = None;
        self.companion_watchdog_done = false;
        self.companion_install_status = inspect_companion_status(Some(&game_dir));
        let _ = ensure_profiler_injected(&isolated_mods_dir, self.config.show_mod_profiler);
        // Materialization already marked the VFS session active. Track it before
        // setup so a failed cleanup or spawn takes the same exit path as a game.
        let overwrite = self.config.enable_vfs
            .then(|| ProfileStore::profile_overwrite_dir(&self.profiles.active().id));
        self.smapi_session_paths = Some((game_dir.clone(), isolated_mods_dir.clone(), overwrite));
        let debug_requested = self.config.enable_debug_mode;
        let debug_result = ensure_debug_mode_injected(&isolated_mods_dir, debug_requested);
        let debug_injected = debug_requested && debug_result.is_ok();
        if let Err(mut error) = debug_result {
            let title = i18n::localize_str("调试模式设置失败");
            if !debug_requested {
                // Never start with a stale Debug Mode after the user opted out.
                self.finish_smapi_session_if_idle();
                self.show_important_notice(title, error, true);
                return;
            }
            self.debug_mode_available = debug_mode_available();
            // VFS preserves internal folders. Do not launch a stale copy or discard
            // its settings merely because this build lacks the optional bundle.
            match preserve_stale_debug_mode(&isolated_mods_dir) {
                Ok(Some(path)) => error.push_str(&format!("\n{}: {}", i18n::localize_str("备份"), path.display())),
                Ok(None) => {}
                Err(cleanup) => {
                    self.finish_smapi_session_if_idle();
                    self.show_important_notice(title, format!("{error}\n{cleanup}"), true);
                    return;
                }
            }
            self.config.enable_debug_mode = false;
            self.config.save();
            self.show_important_notice(title, error, true);
        } else if debug_requested {
            self.debug_mode_available = true;
        }

        self.console_logs.clear();
        self.smart_alerts.clear();
        self.runtime_status.reset();
        self.profiler_data.reset();
        self.last_periodic_backup = Instant::now();
        let profile_name = self.profiles.active().name.clone();
        match SmapiProcess::spawn(&game_dir, Some(&isolated_mods_dir)) {
            Ok(proc) => {
                if self.config.auto_switch_english_ime {
                    switch_to_english_ime();
                }
                self.smapi_proc = Some(proc);
                self.sync_native_game_exit_guard();
                self.profiler_data.debug_mode_injected = debug_injected;
                self.game_launched_at = Some(Instant::now());
                if let Some(err) = self.companion_link_error.clone() {
                    self.push_console_line(&format!("[JunimoBox] 伴生 Mod 未能装入本次启动：{err}"));
                }
                self.view = ActiveView::Home;
                self.set_status(format!("已按方案「{profile_name}」启动 SMAPI"), false);
            }
            Err(err) => {
                self.set_status(err, true);
                self.finish_smapi_session_if_idle();
            }
        }
    }

    fn start_dual_embedded_smapi(&mut self) {
        if self.block_game_start_during_cloud_pull() {
            return;
        }
        if self.smapi_proc.is_none() {
            self.start_embedded_smapi();
        }
        if self.smapi_proc.is_none() || self.smapi_proc_second.is_some() {
            return;
        }
        let Some((game_dir, isolated_mods_dir, _)) = self.smapi_session_paths.clone() else {
            return;
        };
        self.pending_second_launch_at = Some((
            Instant::now() + Duration::from_millis(1500),
            game_dir,
            isolated_mods_dir,
        ));
        self.sync_native_game_exit_guard();
        self.push_console_line("[JunimoBox] 正在拉起第 2 窗口：副窗口输入 127.0.0.1 加入主窗口");
        self.set_status("已启动双开：副窗口加入 127.0.0.1 即可同机联机", false);
    }

    fn stop_embedded_smapi(&mut self) {
        self.reset_game_controls();
        self.pending_second_launch_at = None;
        let mut stopped = 0;
        if let Some(mut proc) = self.smapi_proc.take() {
            proc.stop();
            stopped += 1;
        }
        if let Some(mut proc2) = self.smapi_proc_second.take() {
            proc2.stop();
            stopped += 1;
        }
        self.sync_native_game_exit_guard();
        if stopped > 0 {
            self.finish_smapi_session_if_idle();
            self.push_console_line(&format!("[JunimoBox] 已停止 {stopped} 个游戏进程"));
            self.set_status(format!("已停止 {stopped} 个游戏进程"), false);
        }
    }

    fn finish_smapi_session_if_idle(&mut self) {
        if self.smapi_proc.is_some() || self.smapi_proc_second.is_some()
            || self.pending_second_launch_at.is_some()
        {
            return;
        }
        if let Some((_, mods_dir, Some(overwrite))) = self.smapi_session_paths.take() {
            match sync_vfs_overwrite_on_exit(&mods_dir, &overwrite) {
                Ok(report) if report.written_back_configs > 0 || report.captured_overwrite_files > 0 => {
                    self.set_status(format!(
                        "VFS write-back: {} configs and {} new files.",
                        report.written_back_configs, report.captured_overwrite_files
                    ), false);
                }
                Ok(_) => {}
                Err(error) => self.set_status(error, true),
            }
        }
    }

    fn push_console_line(&mut self, raw: &str) {
        self.profiler_data.ingest_log_line(raw);
        let parsed = parse_log_line(raw);
        if let Some(mut alert) = self.runtime_status.ingest(&parsed) {
            alert.resolve_installed_update(&self.mods);
            if let AutoFix::UpdateMod {
                ref mod_name,
                ref mut nexus_id,
            } = alert.fix
            {
                if nexus_id.is_none() {
                    *nexus_id = find_nexus_id_for_mod(&self.mods, mod_name);
                }
            }
            let duplicate = self
                .smart_alerts
                .iter()
                .any(|a| a.title == alert.title && a.mod_name == alert.mod_name);
            if !alert.resolved && !duplicate && self.smart_alerts.len() < 300 {
                self.smart_alerts.push(alert);
            }
        }
        self.console_logs.push(parsed);
        if self.console_logs.len() > 2500 {
            self.console_logs.drain(0..500);
        }
    }

    fn open_nxm_import_modal(&mut self, url: &str) {
        let Some(link) = parse_nxm_url(url) else {
            self.set_status("无效的 nxm:// 链接", true);
            return;
        };
        let has_key = !self.config.nexus_api_key.trim().is_empty();
        let has_sig = link.key.is_some() && link.expires.is_some();
        self.external_import_modal = Some(ExternalImportDialog {
            source_label: "Vortex nxm:// 协议跳转".to_string(),
            title: format!("准备导入 Nexus Mod #{}", link.mod_id),
            detail: format!(
                "游戏域：{}  ·  文件 ID：#{}  ·  授权签名：{}",
                link.game_domain,
                link.file_id,
                if has_sig { "已携带时效授权 ✓" } else { "直连查询模式" }
            ),
            nxm_url: Some(url.to_string()),
            paths: Vec::new(),
            started: has_key,
        });
        if has_key {
            self.handle_nxm_url(url);
        }
    }

    fn handle_nxm_url(&mut self, url: &str) {
        let Some(link) = parse_nxm_url(url) else {
            self.set_status("无效的 nxm:// 链接", true);
            return;
        };
        if self.config.nexus_api_key.trim().is_empty() && self.config.nexus_session_cookie.trim().is_empty() {
            self.pending_nxm_after_key = Some(url.to_string());
            self.open_nxm_import_modal(url);
            return;
        }
        if self.nexus_rx.is_some() {
            self.pending_nxm_queue.push_back(url.to_string());
            self.set_status(format!("已将 Nexus Mod #{} 加入后台下载队列", link.mod_id), false);
            return;
        }
        self.maybe_backup_on_action("安装Mod前");
        self.nexus_stage = format!("从 Nexus 下载 Mod #{}…", link.mod_id);
        self.nexus_progress = 0.05;
        self.last_nexus_result = None;
        self.register_bg_task(
            "nexus_dl",
            format!("下载 Nexus Mod #{}", link.mod_id),
            self.nexus_stage.clone(),
        );
        self.nexus_rx = Some(spawn_nxm_download_with_cookie(
            link,
            self.config.nexus_api_key.clone(),
            self.config.nexus_session_cookie.clone(),
            self.library_dir.clone(),
            self.config.keep_old_mod_version,
        ));
    }

    fn trigger_mod_update(&mut self, mod_name: String, nexus_id: Option<u64>) {
        let resolved_id = nexus_id.or_else(|| find_nexus_id_for_mod(&self.mods, &mod_name));
        let Some(id) = resolved_id else {
            let q = mod_name.replace(' ', "+");
            open_url_in_browser(&format!(
                "https://www.nexusmods.com/stardewvalley/search/?BH=0&RH_ModList=nav:true,home:false,type:0,user_id:0,game_id:1303,advfilt:true,search%5Bfilename%5D:{q}"
            ));
            self.set_status(format!("已打开 Nexus 搜索「{mod_name}」"), false);
            return;
        };

        if self.nexus_rx.is_some() {
            self.batch_update_queue.push_back((mod_name, id));
            return;
        }
        self.nexus_stage = format!("拉取「{mod_name}」最新版…");
        self.nexus_progress = 0.05;
        self.last_nexus_result = None;
        self.register_bg_task(
            "nexus_dl",
            format!("下载 Mod：{mod_name}"),
            self.nexus_stage.clone(),
        );
        self.nexus_check = crate::updates::NexusCheck::capture(
            &self.mods, &self.profiles.active().id, &mod_name, id, &self.available_updates,
        );
        let installed_version = self.nexus_check.as_ref().map(|check| check.version.clone());
        self.nexus_rx = Some(spawn_mod_update_by_id_with_cookie(
            id,
            mod_name,
            installed_version,
            self.config.nexus_api_key.clone(),
            self.config.nexus_session_cookie.clone(),
            self.library_dir.clone(),
            self.config.keep_old_mod_version,
        ));
    }

    fn disable_in_active_profile_by_name(&mut self, query: &str) -> Result<String, String> {
        let low = query.trim().to_lowercase();
        let found = self
            .mods
            .iter()
            .find(|m| {
                m.enabled
                    && (m.name.to_lowercase() == low
                        || m.name.to_lowercase().contains(&low)
                        || low.contains(&m.name.to_lowercase())
                        || m.dir_name.to_lowercase().contains(&low))
            })
            .map(|m| (m.dir_name.clone(), m.name.clone()));

        let Some((dir_name, display)) = found else {
            return Err(format!("未找到已启用的「{query}」"));
        };
        self.profiles.set_enabled_in_active(&dir_name, false);
        self.reload_mods();
        Ok(display)
    }

    fn deduplicate_in_active_profile(&mut self, query: &str) -> Result<String, String> {
        let low = query.trim().to_lowercase();
        let mut matches: Vec<(String, String)> = self
            .mods
            .iter()
            .filter(|m| {
                m.enabled
                    && (m.name.to_lowercase().contains(&low)
                        || low.contains(&m.name.to_lowercase())
                        || m.dir_name.to_lowercase().contains(&low))
            })
            .map(|m| (m.dir_name.clone(), m.version.clone()))
            .collect();
        if matches.len() < 2 {
            return Err(format!("未发现「{query}」的重复副本"));
        }
        matches.sort_by(|a, b| b.1.cmp(&a.1));
        let count = matches.len() - 1;
        for (dir_name, _) in matches.into_iter().skip(1) {
            self.profiles.set_enabled_in_active(&dir_name, false);
        }
        self.reload_mods();
        Ok(format!("已自动关闭 {count} 个重复副本"))
    }

    /// Works out why the companion gateway isn't answering from this launch's own SMAPI output.
    fn diagnose_companion_now(&self) -> CompanionDiagnosis {
        let dll_in_game = self
            .paths
            .game_dir
            .as_ref()
            .map(|g| g.join("Mods").join(COMPANION_MOD_FOLDER).join("JunimoBox.Companion.dll").is_file())
            .unwrap_or(false);
        let dll_bundled = companion_payload_available();
        let companion_errors: Vec<&str> = self
            .console_logs
            .iter()
            .filter(|l| {
                let about_companion = l.source.contains("JunimoBox Companion") || l.message.contains("JunimoBox Companion");
                about_companion
                    && (l.level == LogLevel::Error
                        || l.message.contains("failed to bind")
                        || l.message.contains("failed on entry"))
            })
            .map(|l| l.message.trim())
            .collect();
        let facts = CompanionFacts {
            enabled: self.config.enable_companion_mod,
            game_running: self.smapi_proc.is_some(),
            dll_available: dll_in_game || dll_bundled,
            linked: match &self.companion_link_error {
                Some(e) => Err(e.as_str()),
                None => Ok(()),
            },
            mods_loaded: self.runtime_status.expected_loaded_count.is_some() || self.runtime_status.game_ready,
            loaded_mod_names: self.runtime_status.active_mods.iter().map(|m| m.name.as_str()).collect(),
            skipped_mods: self
                .runtime_status
                .skipped_mods
                .iter()
                .map(|m| (m.name.as_str(), m.reason.as_str()))
                .collect(),
            companion_errors,
        };
        diagnose_companion(&facts)
    }

    /// Automatic check: once SMAPI has loaded mods, give the companion a few seconds to answer;
    /// if it doesn't, diagnose why and post a smart alert with a repair button.
    fn companion_watchdog(&mut self) {
        if self.smapi_proc.is_none() || !self.config.enable_companion_mod || self.companion_watchdog_done {
            return;
        }
        if self.companion.connected {
            self.companion_watchdog_done = true;
            return;
        }
        let mods_loaded = self.runtime_status.expected_loaded_count.is_some() || self.runtime_status.game_ready;
        if !mods_loaded {
            return;
        }
        let since = *self.companion_wait_since.get_or_insert_with(Instant::now);
        if since.elapsed() < Duration::from_secs(10) {
            return;
        }
        self.companion_watchdog_done = true;
        let diag = self.diagnose_companion_now();
        if matches!(diag, CompanionDiagnosis::StillLoading | CompanionDiagnosis::GameNotRunning) {
            self.companion_watchdog_done = false;
            self.companion_wait_since = None;
            return;
        }
        self.push_console_line(&format!("[JunimoBox] 伴生 Mod 未连接：{}", diag.message()));
        self.raise_companion_alert(&diag);
        self.set_status(format!("伴生 Mod 未启动：{}", diag.message()), true);
    }

    fn raise_companion_alert(&mut self, diag: &CompanionDiagnosis) {
        let title = "伴生 Mod 没有启动".to_string();
        if self.smart_alerts.iter().any(|a| !a.resolved && a.title == title) {
            return;
        }
        self.smart_alerts.push(SmartAlert {
            severity: AlertSeverity::Error,
            mod_name: "JunimoBox Companion".into(),
            title,
            suggestion: diag.message(),
            fix: if diag.repairable() { AutoFix::RepairCompanion } else { AutoFix::None },
            resolved: false,
            raw: String::new(),
        });
    }

    /// Reinstalls the companion into the game folder and links it into the active profile.
    /// Takes effect the next time the game starts (never kills a running game).
    fn repair_companion(&mut self) -> Result<String, String> {
        let game_dir = self.paths.game_dir.clone().ok_or("请先配置星露谷游戏目录")?;
        install_companion_to_game_dir(&game_dir, self.config.config_bridge_mode)?;
        let profile_mods = ProfileStore::profile_mods_dir(&self.profiles.active().id);
        ensure_companion_in_profile(&game_dir, &profile_mods, true, self.config.config_bridge_mode)?;
        self.companion_install_status = inspect_companion_status(Some(&game_dir));
        self.companion_link_error = None;
        Ok(if self.smapi_proc.is_some() {
            "伴生 Mod 已重新安装。保存游戏后重启一次，就会自动连接。".to_string()
        } else {
            "伴生 Mod 已重新安装，下次启动游戏时自动生效。".to_string()
        })
    }

    fn apply_autofix(&mut self, alert_idx: usize) {
        let Some(fix) = self.smart_alerts.get(alert_idx).map(|a| a.fix.clone()) else {
            return;
        };
        let mut mark_resolved = false;
        match fix {
            AutoFix::None => {}
            AutoFix::UpdateSmapi => {
                self.start_smapi_install();
                mark_resolved = true;
            }
            AutoFix::DisableMod(name) => match self.disable_in_active_profile_by_name(&name) {
                Ok(n) => {
                    self.set_status(format!("已关闭「{n}」"), false);
                    mark_resolved = true;
                }
                Err(e) => self.set_status(e, true),
            },
            AutoFix::DeduplicateMod(name) => match self.deduplicate_in_active_profile(&name) {
                Ok(msg) => {
                    self.set_status(msg, false);
                    mark_resolved = true;
                }
                Err(e) => self.set_status(e, true),
            },
            AutoFix::FixPermissions => {
                if let Some(dir) = self.paths.game_dir.clone() {
                    match clear_macos_quarantine(&dir) {
                        Ok(_) => {
                            self.set_status("已清除 macOS 隔离属性", false);
                            mark_resolved = true;
                        }
                        Err(e) => self.set_status(e, true),
                    }
                }
            }
            AutoFix::RepairCompanion => match self.repair_companion() {
                Ok(msg) => {
                    self.set_status(msg, false);
                    mark_resolved = true;
                }
                Err(e) => self.set_status(e, true),
            },
            AutoFix::UpdateMod { mod_name, nexus_id } => {
                self.trigger_mod_update(mod_name, nexus_id);
                mark_resolved = true;
            }
            AutoFix::InstallDependency { dep_name, nexus_id } => {
                self.trigger_mod_update(dep_name, nexus_id);
                mark_resolved = true;
            }
        }
        if mark_resolved {
            if let Some(alert) = self.smart_alerts.get_mut(alert_idx) {
                alert.resolved = true;
            }
        }
    }

    fn auto_fix_all_local(&mut self) {
        let mut fixed_count = 0usize;
        let len = self.smart_alerts.len();
        for i in 0..len {
            if self.smart_alerts[i].resolved {
                continue;
            }
            if matches!(
                self.smart_alerts[i].fix,
                AutoFix::DisableMod(_) | AutoFix::DeduplicateMod(_) | AutoFix::FixPermissions | AutoFix::RepairCompanion
            ) {
                self.apply_autofix(i);
                fixed_count += 1;
            }
        }
        if fixed_count > 0 {
            self.set_status(format!("已自动修复 {fixed_count} 项问题"), false);
        } else if let Some(idx) = self
            .smart_alerts
            .iter()
            .position(|a| !a.resolved && a.fix != AutoFix::None)
        {
            self.apply_autofix(idx);
        }
    }


    fn install_paths(&mut self, paths: &[PathBuf]) {
        self.maybe_backup_on_action("导入Mod前");
        let mut installed = Vec::new();
        for path in paths {
            if path.is_dir() {
                match crate::mods::install_folder_with_history(path, &self.library_dir, self.config.keep_old_mod_version) {
                    Ok(name) => {
                        self.profiles.set_enabled_in_active(&name, true);
                        installed.push(name);
                    }
                    Err(err) => {
                        self.set_status(err, true);
                        return;
                    }
                }
                continue;
            }
            if !is_supported_archive(path) {
                self.set_status("仅支持 .zip/.7z/.rar/.tar.gz 或文件夹", true);
                continue;
            }
            let policy = crate::mods::InstallPolicy::new(None, self.config.keep_old_mod_version);
            match crate::mods::install_archive_or_prepare_fomod(path, &self.library_dir, policy) {
                Ok(crate::mods::ArchiveInstallOutcome::Installed(names)) => {
                    for name in names {
                        self.profiles.set_enabled_in_active(&name, true);
                        installed.push(name);
                    }
                }
                Ok(crate::mods::ArchiveInstallOutcome::NeedsFomod {
                    temp_extract_dir,
                    content_root,
                    fomod_xml,
                    fallback_name,
                }) => {
                    match crate::fomod::parse_fomod_file(&fomod_xml) {
                        Ok(cfg) => {
                            self.fomod_modal = Some(collections_panel::FomodModalSession {
                                temp_extract_dir,
                                content_root,
                                fallback_name,
                                policy,
                                state: crate::fomod::FomodWizardState::new(cfg),
                                collection_ctx: None,
                                preview_tex: None,
                                error_msg: None,
                            });
                            self.set_status("检测到 FOMOD 多分支组件包，请在向导中选择需要安装的选项", false);
                        }
                        Err(e) => {
                            let _ = std::fs::remove_dir_all(&temp_extract_dir);
                            self.set_status(e, true);
                        }
                    }
                }
                Err(err) => {
                    self.set_status(err, true);
                    return;
                }
            }
        }
        if !installed.is_empty() {
            self.reload_mods();
            play_sfx(Sfx::SuccessChime);
            self.set_status(format!("已入库并开启: {}", installed.join(", ")), false);
        }
    }

    fn pick_and_install_archive(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .set_title(crate::i18n::localize_str("选择 Mod 压缩包").as_ref())
            .add_filter(crate::i18n::localize_str("Mod 压缩包").as_ref(), &["zip", "7z", "rar", "gz", "tgz", "xz", "tar"])
            .pick_files()
        {
            self.install_paths(&files);
        }
    }

    fn pick_and_install_folder(&mut self) {
        if let Some(folders) = rfd::FileDialog::new()
            .set_title(crate::i18n::localize_str("选择已解压的 Mod 文件夹").as_ref())
            .pick_folders()
        {
            self.install_paths(&folders);
        }
    }

    fn import_from_input(&mut self, raw: &str) {
        let input = raw.trim();
        if input.is_empty() {
            return;
        }
        if input.starts_with("nxm://") {
            self.handle_nxm_url(input);
            return;
        }
        if let Some(mod_id) = parse_nexus_id_input(input) {
            self.trigger_mod_update(format!("NexusMod #{mod_id}"), Some(mod_id));
            return;
        }
        if self.nexus_rx.is_some() {
            self.set_status("Wait for the current download to finish.", true);
            return;
        }
        if let Some((owner, repo)) = parse_github_repo(input) {
            self.nexus_stage = format!("解析 GitHub {owner}/{repo}…");
            self.nexus_progress = 0.08;
            self.nexus_rx = Some(spawn_github_release_download(
                owner,
                repo,
                self.library_dir.clone(),
                self.config.keep_old_mod_version,
            ));
            return;
        }
        if input.starts_with("https://") || input.starts_with("http://") {
            self.nexus_stage = "从直链下载 Mod…".into();
            self.nexus_progress = 0.08;
            self.nexus_rx = Some(spawn_direct_zip_download(
                input.to_string(),
                self.library_dir.clone(),
                self.config.keep_old_mod_version,
            ));
            return;
        }
        self.set_status("请输入 Nexus ID、GitHub 仓库、nxm:// 或 .zip 直链", true);
    }

    fn open_in_finder(path: &Path) {
        #[cfg(target_os = "macos")]
        {
            let mut cmd = Command::new("open");
            if path.is_file() {
                cmd.arg("-R");
            }
            let _ = cmd.arg(path).spawn();
        }
        #[cfg(target_os = "windows")]
        {
            if path.is_file() {
                let _ = Command::new("explorer")
                    .arg(format!("/select,{}", path.display()))
                    .spawn();
            } else {
                let _ = Command::new("explorer").arg(path).spawn();
            }
        }
        #[cfg(target_os = "linux")]
        {
            if path.is_file() {
                let p = path.to_path_buf();
                std::thread::spawn(move || {
                    let encoded_path = p
                        .to_string_lossy()
                        .split('/')
                        .map(crate::util::url_encode)
                        .collect::<Vec<_>>()
                        .join("/");
                    let uri = format!("file://{encoded_path}");
                    let ok = Command::new("dbus-send")
                        .args([
                            "--session",
                            "--dest=org.freedesktop.FileManager1",
                            "--type=method_call",
                            "/org/freedesktop/FileManager1",
                            "org.freedesktop.FileManager1.ShowItems",
                            &format!("array:string:{uri}"),
                            "string:",
                        ])
                        .status()
                        .map(|s| s.success())
                        .unwrap_or(false);
                    if !ok {
                        let target = p.parent().unwrap_or(p.as_path());
                        let _ = Command::new("xdg-open").arg(target).spawn();
                    }
                });
            } else {
                let _ = Command::new("xdg-open").arg(path).spawn();
            }
        }
    }

    fn open_unified_mod_settings(&mut self, dir_name: &str) {
        self.mod_settings_dir = Some(dir_name.to_string());
        self.mod_detail_tab = 0;
        self.mod_settings_section_idx = 0;
        self.mod_settings_force_json = false;
        self.mod_settings_json_text = None;
        self.mod_settings_json_error = false;
        if let Some(m) = self.mods.iter().find(|m| m.dir_name == dir_name) {
            if let Some((path, val)) = load_mod_config_json(&m.path) {
                self.mod_settings_cfg_path = Some(path);
                self.mod_settings_cfg_val = Some(val);
            } else {
                self.mod_settings_cfg_path = None;
                self.mod_settings_cfg_val = None;
            }
        } else {
            self.mod_settings_cfg_path = None;
            self.mod_settings_cfg_val = None;
        }
        if self.companion.connected || self.smapi_proc.is_some() {
            self.companion.request_gmcm_mods();
        }
    }

    fn open_unified_mod_settings_by_gmcm_id(&mut self, mod_id: &str, mod_name: &str) {
        // Keep the selected menu's ID when a folder bundles multiple live mods.
        let found = self.mods.iter().find(|m| {
            m.enabled && m.unique_ids.iter().any(|u| u.eq_ignore_ascii_case(mod_id))
        });
        if let Some(found) = found.filter(|m| {
            crate::gmcm::find_live_schema(&self.gmcm_mods, &m.unique_ids, mod_name).is_some()
        }) {
            let dir = found.dir_name.clone();
            self.open_unified_mod_settings(&dir);
        } else {
            self.open_unified_mod_settings(&format!("gmcm::{mod_id}"));
        }
    }


    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.has_blocking_dialog() {
            return;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(Key::K)) {
            self.command_palette.toggle();
            return;
        }
        if self.command_palette.open {
            return;
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        let mut switched_view: Option<ActiveView> = None;
        ctx.input(|i| {
            if i.modifiers.command {
                for spec in NAV_SHORTCUTS {
                    if i.key_pressed(spec.key) {
                        switched_view = Some(spec.view);
                        break;
                    }
                }
            }
        });
        if let Some(target) = switched_view {
            if matches!(target, ActiveView::Backup | ActiveView::Editor) {
                self.refresh_backups();
            }
            if self.view.section() != target {
                self.view = target;
                self.view_switched_at = Instant::now();
            }
        }
        let (cmd_i, cmd_r, cmd_b, cmd_enter) = ctx.input(|i| {
            let cmd = i.modifiers.command;
            (
                cmd && i.key_pressed(Key::I),
                cmd && i.key_pressed(Key::R),
                cmd && i.key_pressed(Key::B),
                cmd && i.key_pressed(Key::Enter),
            )
        });
        if cmd_i {
            self.view = ActiveView::Mods;
            self.open_add_mod_entry();
        }
        if cmd_r {
            self.reload_mods();
            self.start_silent_batch_update_check();
        }
        if cmd_b {
            self.run_save_backup("快捷键备份");
        }
        if cmd_enter {
            self.start_embedded_smapi();
        }
    }
}

#[derive(Clone, Copy)]
struct NavShortcutSpec {
    view: ActiveView,
    icon: PixelIcon,
    key: Key,
    key_digit: &'static str,
    sidebar_label: &'static str,
    menu_label: &'static str,
}

const NAV_SHORTCUTS: &[NavShortcutSpec] = &[
    NavShortcutSpec { view: ActiveView::Home,      icon: PixelIcon::Home,     key: Key::Num1, key_digit: "1", sidebar_label: "首页",     menu_label: "首页" },
    NavShortcutSpec { view: ActiveView::Wiki,      icon: PixelIcon::Book,     key: Key::Num2, key_digit: "2", sidebar_label: "百科",     menu_label: "星露谷百科" },
    NavShortcutSpec { view: ActiveView::Dashboard, icon: PixelIcon::Calendar, key: Key::Num3, key_digit: "3", sidebar_label: "农场看板", menu_label: "农场看板 · 实时看板" },
    NavShortcutSpec { view: ActiveView::Mods,      icon: PixelIcon::Chest,    key: Key::Num4, key_digit: "4", sidebar_label: "MOD 库",   menu_label: "MOD 库" },
    NavShortcutSpec { view: ActiveView::P2p,       icon: PixelIcon::Coop,     key: Key::Num5, key_digit: "5", sidebar_label: "联机",     menu_label: "联机" },
    NavShortcutSpec { view: ActiveView::Backup,    icon: PixelIcon::SaveBox,  key: Key::Num6, key_digit: "6", sidebar_label: "存档备份", menu_label: "存档备份" },
    NavShortcutSpec { view: ActiveView::Editor,    icon: PixelIcon::Coin,     key: Key::Num7, key_digit: "7", sidebar_label: "上帝编辑", menu_label: "上帝编辑" },
    NavShortcutSpec { view: ActiveView::Studio,    icon: PixelIcon::Camera,   key: Key::Num8, key_digit: "8", sidebar_label: "工具棚",   menu_label: "工具棚" },
    NavShortcutSpec { view: ActiveView::Guide,     icon: PixelIcon::Gear,     key: Key::Num9, key_digit: "9", sidebar_label: "系统设置", menu_label: "系统设置" },
];

fn shortcut_hint(key: &str) -> String {
    if cfg!(target_os = "macos") {
        let k = if key == "Enter" { "↩" } else { key };
        format!("⌘{k}")
    } else {
        format!("Ctrl+{key}")
    }
}

fn menu_label_with_shortcut(zh_label: &str, key: &str) -> String {
    format!("{} ({})", i18n::localize_str(zh_label), shortcut_hint(key))
}

impl Drop for JunimoApp {
    fn drop(&mut self) {
        if self.afk_active {
            self.stop_afk_mode();
        }
        if self.game_frozen {
            if let Some(proc) = self.smapi_proc.as_ref() {
                let _ = resume_game_process(proc.pid(), true);
            }
        }
    }
}

impl eframe::App for JunimoApp {
    /// Fixes macOS window-resize white-flash bug by clearing framebuffer directly to warm desk wood!
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        DESK_BG.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_exit_requests(ctx);
        if self.exit_gate.closing {
            return;
        }
        self.tour_anchors.clear();
        self.poll_background_tasks(ctx);
        self.poll_coop_game_launch();
        self.sync_native_game_exit_guard();
        if self.exit_gate.closing {
            return;
        }
        self.poll_timelapse_job();
        self.wiki.poll(ctx);
        if let Some(rx) = &self.custom_wiki_probe_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.custom_wiki_probe_rx = None;
                    match res {
                        Ok((sitename, base_url)) => {
                            if self.custom_wiki_name.trim().is_empty() {
                                self.custom_wiki_name = sitename.clone();
                            }
                            if self.custom_wiki_base.trim().is_empty() {
                                self.custom_wiki_base = base_url.clone();
                            }
                            self.custom_wiki_probe_msg = Some(format!("连接成功：{sitename}（{base_url}）"));
                        }
                        Err(e) => {
                            self.custom_wiki_probe_msg = Some(format!("连接测试失败：{e}"));
                        }
                    }
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.custom_wiki_probe_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if self.exit_gate.pending.is_none() {
            self.poll_theme_bridge(ctx);
            self.handle_shortcuts(ctx);
        }
        if self.view != ActiveView::Home && self.home_drag.take().is_some() {
            ctx.stop_dragging();
        }

        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if self.exit_gate.pending.is_none() && !dropped.is_empty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            if dropped.len() == 1
                && dropped[0]
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.eq_ignore_ascii_case("collection.json"))
            {
                self.import_collection_from_path(&dropped[0]);
            } else {
            let names: Vec<String> = dropped
                .iter()
                .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .collect();
            let has_symlink = dropped
                .iter()
                .any(|p| fs::symlink_metadata(p).map(|m| m.file_type().is_symlink()).unwrap_or(false));
            self.external_import_modal = Some(ExternalImportDialog {
                source_label: if has_symlink { "软链接导入确认".into() } else { "拖拽文件 / 文件夹导入".into() },
                title: format!("检测到 {} 个待导入 Mod 项", dropped.len()),
                detail: names.join("、"),
                nxm_url: None,
                paths: dropped,
                started: false,
            });
            }
        }

        let modal = self.is_fullscreen_or_modal_active();
        self.poll_startup_room_clipboard(ctx);
        sync_desk_modal_focus(ctx, modal);

        // Clean Left Stardew Wooden Sidebar (SMAPI moved out to Home Bento!)
        egui::SidePanel::left("stardew_sidebar")
            .resizable(false)
            .exact_width(184.0)
            .frame(
                Frame::new()
                    .fill(WOOD_BAR_BG)
                    .inner_margin(Margin::symmetric(10, 12))
                    .stroke(Stroke::new(3.0_f32, WOOD_BORDER)),
            )
            .show(ctx, |ui| {
                disable_modal_background(ui, modal);
                paint_sidebar_wood_grain(ui);

                // Launch controls stay docked at the bottom; everything above scrolls on short
                // windows, so the launch button can never cover a nav tab.
                egui::TopBottomPanel::bottom("sidebar_launch_dock")
                    .frame(Frame::new().inner_margin(Margin { left: 0, right: 0, top: 8, bottom: 0 }))
                    .show_separator_line(false)
                    .resizable(false)
                    .show_inside(ui, |ui| {
                        let full_w = ui.available_width();
                        // Seasonal mini farm plot (only on roomy windows)
                        if ctx.screen_rect().height() >= 720.0 {
                            sidebar_garden_strip(ui, full_w);
                            ui.add_space(4.0);
                        }

                        let any_running = self.smapi_proc.is_some()
                            || self.smapi_proc_second.is_some()
                            || self.pending_second_launch_at.is_some();

                        if any_running {
                            let stop_lbl = if self.smapi_proc_second.is_some() || self.pending_second_launch_at.is_some() {
                                "■ 停止双开"
                            } else {
                                "■ 停止游戏"
                            };
                            if stardew_hero_button(ui, stop_lbl, PixelBtnStyle::Red, Vec2::new(full_w, 48.0)).clicked() {
                                self.stop_embedded_smapi();
                            }
                            if self.smapi_proc_second.is_none() && self.pending_second_launch_at.is_none() {
                                ui.add_space(6.0);
                                if pixel_button_sized(ui, "+ 第 2 窗口", PixelBtnStyle::Gold, Vec2::new(full_w, 30.0)).clicked() {
                                    self.start_dual_embedded_smapi();
                                }
                            }
                        } else {
                            let launch = stardew_hero_button(ui, "▶ 启动游戏", PixelBtnStyle::Green, Vec2::new(full_w, 50.0));
                            self.tour_anchors.insert(TourAnchor::Launch, launch.rect);
                            if launch.clicked() {
                                self.start_embedded_smapi();
                            }
                            ui.add_space(8.0);
                            let dual = pixel_button_sized(ui, "一键双开", PixelBtnStyle::Gold, Vec2::new(full_w, 30.0));
                            self.tour_anchors.insert(TourAnchor::DualLaunch, dual.rect);
                            if dual.clicked() {
                                self.start_dual_embedded_smapi();
                            }
                        }
                        ui.add_space(6.0);
                        let active_prof_raw = self.profiles.active().name.clone();
                        let active_prof = crate::i18n::localize_str(&active_prof_raw);
                        ui.vertical_centered(|ui| {
                            pixel_badge(
                                ui,
                                &format!("{}: {active_prof}", crate::i18n::localize_str("方案")),
                                WOOD_SHADOW,
                                PARCHMENT_HI,
                            );
                        });
                    });

                egui::CentralPanel::default()
                    .frame(Frame::new())
                    .show_inside(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("sidebar_nav_scroll")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            draw_pixel_junimo(ui, 3.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 2.0;
                                pixel_bold_label(ui, crate::i18n::tr("祝尼魔盒子", "祝尼魔盒子", "JunimoBOX"), 16.5, PARCHMENT_HI);
                                ui.label(
                                    RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                                        .size(11.5)
                                        .color(GOLD_COIN),
                                );
                            });
                            #[cfg(not(target_os = "macos"))]
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let menu_id = ui.make_persistent_id("sidebar_main_menu_btn");
                                let (btn_rect, btn_resp) = ui.allocate_exact_size(Vec2::new(24.0, 24.0), egui::Sense::click());
                                let bg = if btn_resp.hovered() { Color32::from_rgb(104, 64, 36) } else { Color32::from_rgb(76, 46, 26) };
                                let mut sh = PixelShapes::new();
                                pixel_box(&mut sh, btn_rect, bg, WOOD_OUTLINE, 2.0, 2.0);
                                ui.painter().add(sh.into_shape());
                                for dy in [-4.5_f32, 0.0, 4.5] {
                                    let bar = egui::Rect::from_center_size(
                                        btn_rect.center() + Vec2::new(0.0, dy),
                                        Vec2::new(11.0, 2.0),
                                    );
                                    ui.painter().rect_filled(bar, 0.0, PARCHMENT_HI);
                                }
                                if btn_resp.clicked() {
                                    ui.memory_mut(|m| m.toggle_popup(menu_id));
                                }
                                btn_resp.clone().on_hover_text(i18n::localize_str("主菜单（文件 / 操作 / 视图 / 帮助）").as_ref());
                                egui::popup_below_widget(ui, menu_id, &btn_resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                                    ui.set_min_width(132.0);
                                    ui.visuals_mut().override_text_color = Some(INK_PRIMARY);
                                    ui.menu_button(i18n::localize_str("文件").as_ref(), |ui| {
                                        if ui.button(menu_label_with_shortcut("添加 Mod 压缩包…", "I")).clicked() {
                                            self.pick_and_install_archive();
                                            ui.close_menu();
                                        }
                                        if ui.button(i18n::localize_str("添加 Mod 文件夹…").as_ref()).clicked() {
                                            self.pick_and_install_folder();
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui.button(menu_label_with_shortcut("立即备份存档", "B")).clicked() {
                                            self.run_save_backup("菜单备份");
                                            ui.close_menu();
                                        }
                                        if ui.button(i18n::localize_str("打开 MOD 库目录").as_ref()).clicked() {
                                            Self::open_in_finder(&self.library_dir);
                                            ui.close_menu();
                                        }
                                    });
                                    ui.menu_button(i18n::localize_str("操作").as_ref(), |ui| {
                                        if ui.button(menu_label_with_shortcut("启动星露谷", "Enter")).clicked() {
                                            self.start_embedded_smapi();
                                            ui.close_menu();
                                        }
                                        if ui.button(i18n::localize_str("一键双开游戏").as_ref()).clicked() {
                                            self.start_dual_embedded_smapi();
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui.button(menu_label_with_shortcut("后台查更新", "R")).clicked() {
                                            self.start_silent_batch_update_check();
                                            ui.close_menu();
                                        }
                                    });
                                    ui.menu_button(i18n::localize_str("视图").as_ref(), |ui| {
                                        for spec in NAV_SHORTCUTS {
                                            if ui.button(menu_label_with_shortcut(spec.menu_label, spec.key_digit)).clicked() {
                                                if matches!(spec.view, ActiveView::Backup | ActiveView::Editor) {
                                                    self.refresh_backups();
                                                }
                                                self.view = spec.view;
                                                self.view_switched_at = Instant::now();
                                                ui.close_menu();
                                            }
                                            if spec.view == ActiveView::Dashboard {
                                                if ui.button(i18n::localize_str("农场看板 · 存档体检").as_ref()).clicked() {
                                                    self.view = ActiveView::Checkup;
                                                    self.view_switched_at = Instant::now();
                                                    ui.close_menu();
                                                }
                                            }
                                        }
                                    });
                                    ui.menu_button(i18n::localize_str("帮助").as_ref(), |ui| {
                                        if ui.button(i18n::localize_str("重新打开开机引导").as_ref()).clicked() {
                                            self.open_onboarding();
                                            ui.close_menu();
                                        }
                                        if ui.button(i18n::localize_str("功能导览").as_ref()).clicked() {
                                            self.start_feature_tour();
                                            ui.close_menu();
                                        }
                                        if ui.button(i18n::localize_str("导出全量诊断报告").as_ref()).clicked() {
                                            let prof = self.profiles.active().name.clone();
                                            if let Ok(p) = export_full_error_report(
                                                self.paths.game_dir.as_deref(),
                                                self.paths.smapi_version.as_deref(),
                                                &self.library_dir,
                                                &prof,
                                                AppConfig::is_portable_active(),
                                                &self.mods,
                                                &self.conflicts,
                                                &self.runtime_status,
                                                &self.smart_alerts,
                                                &self.console_logs,
                                                &self.profiler_data,
                                            ) {
                                                Self::open_in_finder(&p);
                                                self.set_status("已导出全量诊断报告", false);
                                            }
                                            ui.close_menu();
                                        }
                                    });
                                });
                            });
                        });

                        ui.add_space(12.0);
                        let cmd_k_key = if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl+K" };
                        let search_resp = sidebar_quick_search_bar(ui, cmd_k_key);
                        if search_resp.clicked() {
                            self.command_palette.open_now();
                        }
                        if self.config.show_hover_shortcuts && search_resp.hovered() {
                            paint_custom_shortcut_badge_right(ctx, search_resp.rect, cmd_k_key);
                        }

                        ui.add_space(14.0);
                        let (sep_rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), egui::Sense::hover());
                        ui.painter().rect_filled(sep_rect, 0.0, Color32::from_rgba_unmultiplied(245, 224, 184, 38));
                        ui.add_space(10.0);

                        let unresolved_cnt = self
                            .smart_alerts
                            .iter()
                            .filter(|a| !a.resolved && a.severity != AlertSeverity::Info)
                            .count();

                        let main_mod_cnt = self.mods.iter().filter(|m| !is_smapi_builtin_mod(m) && m.category != ModCategory::Framework).count();
                        for (idx, spec) in NAV_SHORTCUTS.iter().enumerate() {
                            if idx > 0 {
                                ui.add_space(3.0);
                            }
                            let lbl = match spec.view {
                                ActiveView::Home => {
                                    let base = i18n::localize_str(spec.sidebar_label);
                                    if self.smapi_proc.is_some() {
                                        if unresolved_cnt > 0 {
                                            format!("● {base} ({unresolved_cnt})")
                                        } else {
                                            format!("● {base}")
                                        }
                                    } else {
                                        base.into_owned()
                                    }
                                }
                                ActiveView::Dashboard => {
                                    let base = i18n::localize_str(spec.sidebar_label);
                                    if self.companion.is_live_save_loaded() {
                                        format!("● {base}")
                                    } else {
                                        base.into_owned()
                                    }
                                }
                                ActiveView::Mods => {
                                    format!("{} ({main_mod_cnt})", i18n::localize_str(spec.sidebar_label))
                                }
                                ActiveView::P2p => {
                                    let base = i18n::localize_str(spec.sidebar_label);
                                    if self.p2p_connected_hint.is_some() {
                                        format!("● {base}")
                                    } else {
                                        base.into_owned()
                                    }
                                }
                                _ => i18n::localize_str(spec.sidebar_label).into_owned(),
                            };
                            self.nav_tab(ui, spec.view, spec.icon, lbl, spec.key_digit);
                        }
                            });
                    });
            });

        // Live Download Progress Banner
        if !self.nexus_stage.is_empty() {
            egui::TopBottomPanel::top("nexus_download_bar")
                .frame(
                    Frame::new()
                        .fill(HONEY_SOFT)
                        .inner_margin(Margin::symmetric(16, 6))
                        .stroke(Stroke::new(2.0_f32, WOOD_BORDER)),
                )
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        junimo_spinner(ui, 22.0);
                        pixel_progress_bar(ui, self.nexus_progress, &self.nexus_stage, JUNIMO_GREEN);
                    });
                });
        }

        // Main Desk Canvas
        egui::CentralPanel::default()
            .frame(Frame::new().fill(DESK_BG).inner_margin(Margin::same(16)))
            .show(ctx, |ui| {
                disable_modal_background(ui, modal);
                paint_desk_pattern(ui);
                if !modal {
                    self.render_startup_room_offer(ui);
                    self.render_incoming_coop_friend_hint(ui);
                }
                let elapsed = self.view_switched_at.elapsed().as_secs_f32();
                if elapsed < 0.20 {
                    let t = (elapsed / 0.20).clamp(0.0, 1.0);
                    let ease_out = 1.0 - (1.0 - t).powi(3);
                    let slide_y = (1.0 - ease_out) * 12.0;
                    ui.add_space(slide_y);
                    ctx.request_repaint();
                }
                match self.view {
                    ActiveView::Home => self.render_home_bento_view(ui),
                    ActiveView::Dashboard | ActiveView::Checkup | ActiveView::RightNow | ActiveView::ShoppingList | ActiveView::Predictor => {
                        let key = if self.view == ActiveView::Checkup { "checkup" } else { "farm" };
                        let has_data = self.companion.connected || self.checkup_report.is_some();
                        self.render_view_first_time_guide(ui, key, has_data);
                        self.render_farm_board(ui, ctx);
                    }
                    ActiveView::Mods => self.render_mods_view(ui),
                    ActiveView::P2p => self.render_p2p_view(ui),
                    ActiveView::Backup => self.render_backup_view(ui),
                    ActiveView::Editor => self.render_editor_view(ui),
                    ActiveView::Studio | ActiveView::LivePhoto | ActiveView::Keybinds | ActiveView::Tools => self.render_tool_shed(ui),
                    ActiveView::Wiki => self.render_wiki_view(ui),
                    ActiveView::Guide => self.render_guide_view(ui),
                    ActiveView::SmapiTerminal => self.render_smapi_terminal_view(ui),
                }
            });

        #[cfg(target_os = "macos")]
        crate::self_update::acknowledge_macos_update_frame();

        if self.exit_gate.pending.is_some() {
            self.render_exit_confirmation(ctx);
            return;
        }
        if !self.show_onboarding && self.update_channel_confirmation.is_none() {
            self.render_auto_update_modal(ctx);
        }
        self.render_lang_modal(ctx);
        if self.exit_gate.pending.is_some() || self.exit_gate.closing {
            // The language/update dialog can request an exit during this frame.
            ctx.request_repaint();
            return;
        }
        self.render_alert_detail_modal(ctx);
        self.render_dep_board_modal(ctx);
        self.render_bg_tasks_modal(ctx);
        self.render_coop_recovery_modal(ctx);
        self.render_changelog_modal(ctx);
        self.render_live_photo_settings_modal(ctx);
        self.render_notify_settings_modal(ctx);
        self.render_save_dir_modal(ctx);
        self.render_mod_org_modals(ctx);
        self.render_mod_version_manager_modal(ctx);
        self.render_command_palette_modal(ctx);

        // Unified Add Mod Modal (Dimmed backdrop + Drag Zone + Smart Import + Bottom File Picker Bar!)
        if self.show_add_mod_popup {
            if stardew_modal_backdrop(ctx, "add_mod_dim", 175) {
                self.show_add_mod_popup = false;
            }

            egui::Area::new(egui::Id::new("add_mod_unified_modal"))
                .sense(modal_pointer_sense())
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(540.0);
                    stardew_panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            draw_pixel_icon(ui, PixelIcon::Chest, 2.6);
                            pixel_bold_label(ui, "添加 Mod", 18.5, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                    self.show_add_mod_popup = false;
                                }
                                if pixel_chip_button(ui, "Vortex 下载引导", PixelBtnStyle::Gold).clicked() {
                                    self.show_vortex_guide_modal = true;
                                }
                            });
                        });

                        ui.add_space(10.0);

                        let modal_w = ui.available_width();

                        // Big Drag & Drop Zone (exact 100% flush width)
                        metro_tile(ui, modal_w, 134.0, CREAM_CARD, Some(JUNIMO_GREEN), |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add_space(6.0);
                                draw_pixel_icon(ui, PixelIcon::Junimo, 3.2);
                                ui.add_space(8.0);
                                pixel_bold_label(ui, "将 Mod 压缩包或文件夹直接拖到这里", 15.5, INK_PRIMARY);
                                ui.label(
                                    RichText::new(i18n::localize_str("自动识别 .zip / .7z / .rar / .tar.gz 及已解压文件夹").as_ref())
                                        .size(12.5)
                                        .color(INK_MUTED),
                                );
                            });
                        });

                        ui.add_space(8.0);

                        // Smart Link / ID / GitHub Import (exact 100% flush width matching Drop Zone & Bottom Bar!)
                        metro_tile(ui, modal_w, 82.0, PARCHMENT_BG, Some(WOOD_BORDER), |ui| {
                            pixel_bold_label(ui, "智能链接 / ID 导入", 14.0, INK_PRIMARY);
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                let btn_w = 72.0;
                                let input_w = (ui.available_width() - btn_w - 8.0).max(180.0);
                                let resp = ui.add_sized(
                                    Vec2::new(input_w, 30.0),
                                    egui::TextEdit::singleline(&mut self.link_import_input)
                                        .hint_text(i18n::localize_str("输入 Nexus ID（如 1915）、GitHub 仓库、nxm:// 或直链…").as_ref()),
                                );
                                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                                if (pixel_button_sized(ui, "下载", PixelBtnStyle::Green, Vec2::new(btn_w, 30.0)).clicked() || enter)
                                    && !self.link_import_input.trim().is_empty()
                                {
                                    let u = self.link_import_input.trim().to_string();
                                    self.link_import_input.clear();
                                    self.show_add_mod_popup = false;
                                    self.import_from_input(&u);
                                }
                            });
                        });

                        ui.add_space(8.0);

                        // Bottom Full-Width Bar: Pick from File Directory (exact 100% flush width!)
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let half = (modal_w - 8.0) * 0.5;
                            if pixel_button_sized(
                                ui,
                                "点击进入文件目录选择压缩包",
                                PixelBtnStyle::Wood,
                                Vec2::new(half, 38.0),
                            )
                            .clicked()
                            {
                                self.show_add_mod_popup = false;
                                self.pick_and_install_archive();
                            }
                            if pixel_button_sized(
                                ui,
                                "点击进入文件目录选择文件夹",
                                PixelBtnStyle::Parchment,
                                Vec2::new(half, 38.0),
                            )
                            .clicked()
                            {
                                self.show_add_mod_popup = false;
                                self.pick_and_install_folder();
                            }
                        });
                    });
                });
        }

        // Vortex / Nexus Mod Manager Jump Guide Modal
        if self.show_vortex_guide_modal {
            if stardew_modal_backdrop(ctx, "vortex_guide_dim", 175) {
                self.show_vortex_guide_modal = false;
            }

            egui::Area::new(egui::Id::new("vortex_guide_modal"))
                .sense(modal_pointer_sense())
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(520.0);
                    stardew_panel(ui, |ui| {
                        pixel_bold_label(ui, "如何在 Nexus 网页用 Vortex 按钮直连 JunimoBox", 17.0, INK_PRIMARY);
                        ui.add_space(10.0);
                        for (step, text) in [
                            ("1", "确保已在「系统设置」填入免费的 Nexus API Key 并点过「注册 NXM」。"),
                            ("2", "在 Nexus 网页打开任意星露谷 Mod 的 Files 页，点击「Mod Manager Download / Vortex」。"),
                            ("3", "浏览器会弹出「是否允许打开 JunimoBox」，点击「允许」后 JunimoBox 会自动弹出进度条下载并入库。"),
                        ] {
                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                ui.horizontal(|ui| {
                                    pixel_badge(ui, step, JUNIMO_GREEN, Color32::WHITE);
                                    ui.label(text);
                                });
                            });
                            ui.add_space(5.0);
                        }
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if pixel_button(ui, "一键重新注册 NXM", PixelBtnStyle::Wood).clicked() {
                                match register_nxm_protocol() {
                                    Ok(m) => {
                                        self.nxm_registered = true;
                                        self.show_important_notice("NXM 协议注册成功", m, false)
                                    }
                                    Err(e) => self.show_important_notice("NXM 注册失败", e, true),
                                }
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_button(ui, "知道了", PixelBtnStyle::Green).clicked() {
                                    self.show_vortex_guide_modal = false;
                                }
                            });
                        });
                    });
                });
        }

        self.render_destructive_confirm_modals(ctx);

        // Important Dimmed-Backdrop Big Notice Modal (for Portable Mode, missing Nexus API Key, NXM registration!)
        if let Some((title, body, is_err)) = self.important_modal.clone() {
            if stardew_modal_backdrop(ctx, "important_notice_dim", 185) {
                self.important_modal = None;
            }

            egui::Area::new(egui::Id::new("important_notice_modal"))
                .sense(modal_pointer_sense())
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(500.0);
                    stardew_panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            pixel_badge(
                                ui,
                                if is_err { "提示" } else { "完成" },
                                if is_err { BERRY_WARN } else { JUNIMO_GREEN },
                                Color32::WHITE,
                            );
                            pixel_bold_label(ui, &title, 18.0, INK_PRIMARY);
                        });
                        ui.add_space(10.0);
                        ui.label(RichText::new(i18n::localize_str(&body).as_ref()).size(14.5).color(INK_PRIMARY));

                        // If triggered by an incoming nxm:// with missing API Key, allow pasting Key right here!
                        if self.pending_nxm_after_key.is_some() {
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    Vec2::new(290.0, 28.0),
                                    egui::TextEdit::singleline(&mut self.config.nexus_api_key)
                                        .password(true)
                                        .hint_text(i18n::localize_str("粘贴 Nexus Personal API Key…").as_ref()),
                                );
                                if pixel_chip_button(ui, "去获取", PixelBtnStyle::Gold).clicked() {
                                    open_url_in_browser("https://www.nexusmods.com/users/myaccount?tab=api");
                                }
                            });
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                if pixel_button(ui, "保存并立即继续下载", PixelBtnStyle::Green).clicked()
                                    && !self.config.nexus_api_key.trim().is_empty()
                                {
                                    self.config.save();
                                    self.important_modal = None;
                                    if let Some(pending) = self.pending_nxm_after_key.take() {
                                        self.handle_nxm_url(&pending);
                                    }
                                }
                                if pixel_button(ui, "稍后再说", PixelBtnStyle::Parchment).clicked() {
                                    self.pending_nxm_after_key = None;
                                    self.important_modal = None;
                                }
                            });
                        } else {
                            if is_err {
                                if let Some(sol) = match_bug_solution(&format!("{title} {body}")) {
                                    ui.add_space(8.0);
                                    if let Some(act) = self.render_visual_bug_solution_card(ui, &sol) {
                                        self.important_modal = None;
                                        self.execute_bug_fix_action(act);
                                    }
                                }
                            }
                            ui.add_space(12.0);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_button(ui, "知道了", PixelBtnStyle::Green).clicked() {
                                    self.important_modal = None;
                                }
                            });
                        }
                    });
                });
        }

        // Official-Style Stardew Save Picker Modal (with Pixel Farmer Portrait!)
        if self.show_save_picker_modal {
            let mut picked: Option<SavePreviewCard> = None;
            if stardew_modal_backdrop(ctx, "save_picker_dim", 180) {
                self.show_save_picker_modal = false;
            }

            egui::Area::new(egui::Id::new("custom_stardew_save_picker"))
                .sense(modal_pointer_sense())
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(580.0);
                    stardew_panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            draw_pixel_icon(ui, PixelIcon::SaveBox, 2.6);
                            pixel_bold_label(ui, "选择星露谷农场存档", 18.5, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                    self.show_save_picker_modal = false;
                                }
                            });
                        });
                        ui.add_space(10.0);
                        if self.save_previews.is_empty() {
                            metro_tile(ui, ui.available_width(), 72.0, CREAM_CARD, Some(BERRY_WARN), |ui| {
                                ui.label(i18n::localize_str("未找到本地存档，可在「系统设置」中添加额外存档目录。").as_ref());
                            });
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("stardew_save_picker_sc")
                                .max_height(380.0)
                                .show(ui, |ui| {
                                    let row_w = ui.available_width();
                                    for card in &self.save_previews {
                                        let tile_rect_before = ui.cursor().min;
                                        metro_tile(ui, row_w, 86.0, CREAM_CARD, Some(HONEY_GOLD), |ui| {
                                            ui.horizontal_centered(|ui| {
                                                Frame::new()
                                                    .fill(PARCHMENT_BG)
                                                    .stroke(Stroke::new(2.0_f32, WOOD_BORDER))
                                                    .inner_margin(Margin::same(4))
                                                    .show(ui, |ui| {
                                                        draw_pixel_farmer(ui, 3.0, card.hair_rgb, card.shirt_rgb);
                                                    });
                                                ui.add_space(10.0);
                                                let farm_short = truncate_ellipsis(&card.farm_name, 14);
                                                let player_short = truncate_ellipsis(&card.player_name, 12);
                                                let gold_compact = format_gold_compact(card.money);
                                                ui.vertical(|ui| {
                                                    ui.set_max_width((row_w - 220.0).max(160.0));
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(format!("{farm_short} 农场"))
                                                                .size(16.0)
                                                                .strong()
                                                                .color(INK_PRIMARY),
                                                        )
                                                        .truncate(),
                                                    )
                                                    .on_hover_text(format!("{} 农场", card.farm_name));
                                                    ui.add(
                                                        egui::Label::new(
                                                            RichText::new(format!("农夫：{player_short}  ·  {}", card.season_label))
                                                                .size(12.5)
                                                                .color(INK_MUTED),
                                                        )
                                                        .truncate(),
                                                    )
                                                    .on_hover_text(format!("农夫：{} · {}", card.player_name, card.season_label));
                                                });
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    pixel_badge(ui, &gold_compact, HONEY_SOFT, WOOD_DARK)
                                                        .on_hover_text(format!("精确金额：{} G", card.money));
                                                });
                                            });
                                        });
                                        let click_rect = egui::Rect::from_min_size(tile_rect_before, Vec2::new(row_w, 86.0));
                                        let resp = ui.interact(
                                            click_rect,
                                            egui::Id::new(("save_card_pick", &card.saves_root, &card.save_folder)),
                                            egui::Sense::click(),
                                        ).on_hover_cursor(CursorIcon::PointingHand);
                                        if resp.clicked() {
                                            picked = Some(card.clone());
                                        }
                                        ui.add_space(8.0);
                                    }
                                });
                        }
                    });
                });

            if let Some(card) = picked {
                self.show_save_picker_modal = false;
                if self.save_config_editor.is_dirty()
                    && !self.save_config_editor.selection_matches(&card.saves_root, &card.save_folder)
                {
                    self.set_status("请先保存或放弃未保存的配置修改", true);
                } else {
                    match load_save_god_fields(&card.saves_root, &card.save_folder) {
                        Ok(fields) => {
                            self.save_config_editor.select(card.saves_root, card.save_folder);
                            if self.show_advanced_editor {
                                self.save_config_editor.load_if_needed();
                            }
                            // Picker selection is an on-disk save. Never put its values
                            // into the controls that are editing the currently loaded game.
                            if !self.companion.is_live_save_loaded() {
                                self.god_fields = Some(fields);
                            }
                        }
                        Err(err) => self.set_status(err, true),
                    }
                }
            }
        }

        if let Some(target_dir) = self.mod_settings_dir.clone() {
            self.render_mod_settings_modal(ctx, &target_dir);
        }

        if self.show_licenses_modal {
            self.render_licenses_modal(ctx);
        }

        if self.show_bug_solutions_modal {
            self.render_bug_solutions_modal(ctx);
        }
        if self.show_terrain_reset_modal {
            self.render_terrain_reset_modal(ctx);
        }

        if self.show_web_log_modal {
            self.render_web_log_parser_modal(ctx);
        }

        if self.config_bridge_dialog_needed() {
            self.render_config_bridge_conflict_modal(ctx);
        }

        if self.external_import_modal.is_some() {
            self.render_external_import_modal(ctx);
        }
        if self.fomod_modal.is_some() {
            self.render_fomod_wizard_modal(ctx);
        }

        if self.show_god_mode_confirm_modal {
            self.render_god_mode_confirm_modal(ctx);
        }

        if self.conflict_gallery_idx.is_some() {
            self.render_conflict_gallery_modal(ctx);
        }

        if self.skin_preview_title.is_some() {
            self.render_skin_preview_modal(ctx);
        }

        if self.show_essentials_modal {
            self.render_essentials_modal(ctx);
        }

        if self.show_onboarding {
            self.render_onboarding_overlay(ctx);
        } else if self.tour.is_some() {
            self.render_feature_tour(ctx);
        }

        self.render_update_channel_confirmation(ctx);

        if let Some((msg, is_err)) = self.status_msg.clone() {
            if let Some(exp) = self.toast_expires_at {
                if Instant::now() < exp {
                    let center_screen = self.is_fullscreen_or_modal_active();
                    let toast_x_off = if center_screen { 0.0 } else { 92.0 };
                    if show_pixel_toast_at(ctx, &msg, is_err, toast_x_off, center_screen) {
                        self.toast_expires_at = None;
                    }
                } else {
                    self.toast_expires_at = None;
                }
            }
        }

        let is_hovering_files = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if is_hovering_files {
            let screen = ctx.screen_rect();
            let painter = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("drop_overlay"),
            ));
            painter.rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(250, 243, 224, 225));
            painter.rect_stroke(
                screen.shrink(20.0),
                0.0,
                Stroke::new(3.0_f32, JUNIMO_GREEN),
                egui::StrokeKind::Inside,
            );
            painter.text(
                screen.center(),
                egui::Align2::CENTER_CENTER,
                "松开即可自动入库 Mod（压缩包或文件夹）",
                egui::FontId::proportional(20.0),
                JUNIMO_GREEN,
            );
        }
    }
}

impl JunimoApp {
    fn nav_tab(&mut self, ui: &mut egui::Ui, target: ActiveView, icon: PixelIcon, label: String, shortcut_digit: &str) {
        // Merged sections: one sidebar tab stays lit for every sub-page it owns.
        let active = self.view.section() == target;
        let resp = sidebar_pixel_tab_with_icon(ui, icon, &label, active);
        if self.config.show_hover_shortcuts && resp.hovered() {
            paint_custom_shortcut_badge_right(ui.ctx(), resp.rect, &shortcut_hint(shortcut_digit));
        }
        self.tour_anchors.insert(TourAnchor::Nav(target), resp.rect);
        // Keep the tab the feature tour is pointing at scrolled into view.
        if self.tour_focus == Some(TourAnchor::Nav(target)) && !ui.clip_rect().contains_rect(resp.rect) {
            resp.scroll_to_me(None);
        }
        if resp.clicked() {
            if target == ActiveView::Backup || target == ActiveView::Editor {
                self.refresh_backups();
            }
            if self.view.section() != target {
                self.view = target;
                self.view_switched_at = Instant::now();
            }
        }
    }












    fn apply_preset(&mut self, preset: &ModPreset) {
        self.maybe_backup_on_action("应用预设前");
        let mut missing = Vec::new();
        let mut enabled_dirs = Vec::new();
        for item in &preset.mods {
            let found = self.mods.iter().find(|m| {
                m.dir_name.eq_ignore_ascii_case(&item.dir_name)
                    || item
                        .unique_id
                        .as_deref()
                        .map(|uid| m.unique_ids.iter().any(|u| u.eq_ignore_ascii_case(uid)))
                        .unwrap_or(false)
            });
            if let Some(m) = found {
                enabled_dirs.push(m.dir_name.clone());
            } else {
                missing.push((item.name.clone(), item.nexus_id));
            }
        }
        self.profiles.active_mut().enabled_mods = enabled_dirs;
        self.profiles.save();
        self.reload_mods();
        self.preset_missing_mods = missing;
        self.set_status(format!("已应用预设「{}」", preset.name), false);
    }


    fn ensure_app_icon_texture(&mut self, ctx: &egui::Context) -> Option<egui::TextureId> {
        if self.app_icon_texture.is_none() {
            if let Ok(img) = image::load_from_memory(APP_ICON_PNG) {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let color_img = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                let tex = ctx.load_texture("junimobox_app_icon", color_img, egui::TextureOptions::LINEAR);
                self.app_icon_texture = Some(tex);
            }
        }
        self.app_icon_texture.as_ref().map(|t| t.id())
    }

    fn trigger_save_action(&mut self, action: PendingSaveAction) {
        if self.config.default_save_dir.is_none() {
            self.pending_save_action = Some(action);
            self.show_save_dir_modal = true;
            return;
        }
        self.execute_save_action(action);
    }

    fn execute_save_action(&mut self, action: PendingSaveAction) {
        match action {
            PendingSaveAction::CompanionScreenshot => {
                self.companion.request_screenshot();
            }
            PendingSaveAction::CompanionLivePhoto => {
                self.companion.start_live_photo(crate::live_photo::LivePhotoCaptureRequest {
                    countdown_sec: self.config.live_photo_countdown_sec,
                    duration_sec: self.config.live_photo_duration_sec,
                    fps: self.config.live_photo_fps,
                    mode: self.config.live_photo_trigger_mode.as_wire().to_string(),
                    hide_hud: self.config.live_photo_hide_hud,
                });
            }
        }
    }

    // A frozen game cannot receive Companion commands until it resumes.
    fn end_afk(&mut self) {
        if let Some(mut inhibitor) = self.sleep_inhibitor.take() {
            inhibitor.release();
        }
        if self.afk_active {
            self.restore_pause_on_resume = self.game_frozen;
            if !self.game_frozen {
                self.companion.send_command("set_pause_when_unfocused", Some(true));
            }
        }
        self.afk_active = false;
        self.afk_started_at = None;
    }

    fn reset_game_controls(&mut self) {
        self.game_frozen = false;
        self.freeze_started_at = None;
        self.restore_pause_on_resume = false;
        self.afk_active = false;
        self.end_afk();
    }

    pub(super) fn start_afk_mode(&mut self) {
        if self.afk_active || self.game_frozen || self.smapi_proc.is_none() {
            return;
        }
        self.companion.send_command("set_pause_when_unfocused", Some(false));
        self.sleep_inhibitor = Some(crate::process_ctrl::SleepInhibitor::acquire());
        set_game_window_visible(false);
        self.afk_active = true;
        self.afk_started_at = Some(Instant::now());
        self.set_status(
            format!(
                "已开启后台挂机（已自动关闭游戏失焦暂停并防系统休眠，{} 分钟后冻结）",
                self.afk_target_minutes
            ),
            false,
        );
    }

    pub(super) fn stop_afk_mode(&mut self) {
        self.end_afk();
        set_game_window_visible(true);
    }

    pub(super) fn trigger_quick_sleep_exit(&mut self, armed: bool) {
        if armed {
            self.quick_exit_armed_at = None;
            if self.afk_active {
                self.stop_afk_mode();
            }
            if self.game_frozen {
                self.toggle_freeze();
            }
            crate::sfx::play_sfx(crate::sfx::Sfx::SleepSave);
            self.companion.send_command("quick_sleep_exit", None);
            self.set_status("已发送「回床保存退出」：角色将传送回床睡眠，存档后自动退出游戏", false);
        } else {
            self.quick_exit_armed_at = Some(Instant::now());
        }
    }




    fn register_bg_task(&mut self, kind: &str, title: String, detail: String) -> u64 {
        let id = self.next_bg_task_id;
        self.next_bg_task_id += 1;
        self.bg_tasks.insert(
            0,
            BgTaskRecord {
                id,
                title,
                kind: kind.to_string(),
                status: BgTaskStatus::Running,
                progress: 0.15,
                detail,
            },
        );
        if self.bg_tasks.len() > 40 {
            self.bg_tasks.truncate(40);
        }
        id
    }

    fn finish_bg_task_by_kind(&mut self, kind: &str, status: BgTaskStatus, detail: String) {
        if let Some(t) = self.bg_tasks.iter_mut().find(|t| t.kind == kind && t.status == BgTaskStatus::Running) {
            t.status = status;
            t.progress = if status == BgTaskStatus::Completed { 1.0 } else { t.progress };
            t.detail = detail;
        }
    }

    fn start_compat_db_sync(&mut self) {
        if self.compat_sync_rx.is_some() {
            return;
        }
        self.compat_sync_rx = Some(spawn_sync_compat_db());
        self.register_bg_task(
            "compat_sync",
            "同步 SMAPI 兼容性数据库".into(),
            "正在拉取最新 SMAPI Mod 兼容性状态…".into(),
        );
    }

    fn install_or_open_missing_dep(&mut self, dep_id: &str) {
        if let Some(nid) = crate::nexus::lookup_known_prereq_nexus_id(dep_id) {
            self.trigger_mod_update(dep_id.to_string(), Some(nid));
        } else {
            let url = format!(
                "https://www.nexusmods.com/stardewvalley/search/?gsearch={}&gsearchtype=mods",
                dep_id
            );
            open_url_in_browser(&url);
            self.set_status(format!("已在浏览器打开 Nexus 搜索前置模组：{dep_id}"), false);
        }
    }





    fn request_open_changelog_modal(&mut self) {
        let mut texts: Vec<String> = Vec::new();
        for entry in &self.changelog_entries {
            if !entry.summary.is_empty() {
                texts.push(entry.summary.clone());
            }
            for sec in &entry.sections {
                texts.push(sec.title.clone());
                for item in &sec.items {
                    texts.push(item.clone());
                }
            }
        }
        let (done, total) = self.translator.enqueue_batch(texts.iter().map(|x| x.as_str()));
        if done >= total {
            self.pending_changelog_modal = None;
            self.show_changelog_modal = true;
        } else {
            self.pending_changelog_modal = Some(Instant::now());
        }
    }






    fn is_essential_installed(&self, unique_id: &str, nexus_id: u64, name: &str) -> bool {
        let uid_low = unique_id.to_lowercase();
        let name_low = name.to_lowercase();
        self.mods.iter().any(|m| {
            m.nexus_id == Some(nexus_id)
                || m.unique_ids.iter().any(|u| u.to_lowercase() == uid_low)
                || m.name.to_lowercase().contains(&name_low)
        })
    }


}

fn category_color(cat: ModCategory) -> Color32 {
    match cat {
        ModCategory::Framework => JUNIMO_GREEN,
        ModCategory::Expansion => Color32::from_rgb(142, 74, 178),
        ModCategory::Visual => HONEY_GOLD,
        ModCategory::Utility => Color32::from_rgb(64, 134, 198),
        ModCategory::Other => WOOD_DARK,
    }
}



impl JunimoApp {
    fn build_bridge_snapshot(&self) -> BridgeStateSnapshot {
        let active_profile_name = self.profiles.active().name.clone();
        let conflict_names: HashSet<String> = self
            .conflicts
            .iter()
            .flat_map(|c| [c.mod_a.clone(), c.mod_b.clone()])
            .collect();
        let visible_mods: Vec<&ModEntry> = self
            .mods
            .iter()
            .filter(|m| !is_smapi_builtin_mod(m))
            .collect();
        let enabled_mods = visible_mods.iter().filter(|m| m.enabled).count();
        let issue_mods = visible_mods
            .iter()
            .filter(|m| !m.missing_deps.is_empty() || conflict_names.contains(&m.name))
            .count();
        let updatable_mods = self.available_updates.len();

        let mods = visible_mods
            .iter()
            .map(|m| BridgeModSummary {
                id: m.dir_name.clone(),
                name: m.name.clone(),
                author: m.author.clone(),
                version: m.version.clone(),
                category: format!("{:?}", m.category),
                enabled: m.enabled,
                has_conflict: !m.missing_deps.is_empty() || conflict_names.contains(&m.name),
                has_update: self.available_updates.contains_key(&m.dir_name),
                description: m.description.clone(),
            })
            .collect();

        BridgeStateSnapshot {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            active_theme_id: self.config.active_theme_id.clone(),
            wiki_lang: self.wiki.lang.code().to_string(),
            active_profile_name,
            game_running: self.smapi_proc.is_some(),
            smapi_installed: self.paths.smapi_bin.as_ref().map(|p| p.is_file()).unwrap_or(false),
            game_dir: self
                .paths
                .game_dir
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default(),
            portable_mode: AppConfig::is_portable_active(),
            auto_switch_english_ime: self.config.auto_switch_english_ime,
            show_mod_profiler: self.config.show_mod_profiler,
            enable_debug_mode: if self.smapi_proc.is_some() || self.smapi_proc_second.is_some() {
                self.profiler_data.debug_mode_injected
            } else {
                self.config.enable_debug_mode && self.debug_mode_available
            },
            total_mods: visible_mods.len(),
            enabled_mods,
            issue_mods,
            updatable_mods,
            mods,
            themes: self.installed_themes.clone(),
        }
    }

    fn ensure_theme_bridge(&mut self) -> Result<String, String> {
        if self.theme_bridge.is_none() {
            let snap = self.build_bridge_snapshot();
            let srv = ThemeBridgeServer::start(snap)?;
            self.theme_bridge = Some(srv);
        }
        self.theme_bridge
            .as_ref()
            .map(|b| b.url())
            .ok_or_else(|| "本地主题桥接未初始化".to_string())
    }

    fn activate_theme(&mut self, ctx: &egui::Context, theme_id: &str, open_web_ui: bool) {
        let theme = find_theme(theme_id);
        self.config.active_theme_id = theme.manifest.id.clone();
        self.config.save();

        match theme.manifest.engine {
            ThemeEngine::NativeEgui => {
                crate::theme::apply_native_theme_tokens(ctx, theme.manifest.native_tokens.as_ref());
                self.set_status(format!("已切换至原生主题：{}", theme.manifest.name), false);
            }
            ThemeEngine::WebBridge => {
                match self.ensure_theme_bridge() {
                    Ok(_) => {
                        let res = match self.theme_bridge.as_ref() {
                            Some(b) => b.set_active_web_theme(&theme.manifest.id),
                            None => Err("本地主题桥接未就绪".to_string()),
                        };
                        match res {
                            Ok(url) => {
                                let snap = self.build_bridge_snapshot();
                                if let Some(b) = &self.theme_bridge {
                                    b.update_state(snap);
                                }
                                if open_web_ui {
                                    open_url_in_browser(&url);
                                }
                                self.set_status(
                                    format!(
                                        "已切换至「{}」（React + shadcn/ui），本地桥接地址：{url}",
                                        theme.manifest.name
                                    ),
                                    false,
                                );
                            }
                            Err(e) => self.set_status(e, true),
                        }
                    }
                    Err(e) => self.set_status(e, true),
                }
            }
        }
    }

    fn poll_theme_bridge(&mut self, ctx: &egui::Context) {
        let Some(bridge) = &self.theme_bridge else {
            return;
        };
        let cmds = bridge.drain_commands();
        for cmd in cmds {
            match cmd {
                BridgeCommand::SelectTheme { theme_id } => {
                    self.activate_theme(ctx, &theme_id, false);
                }
                BridgeCommand::ToggleMod { mod_id } => {
                    if let Some(m) = self.mods.iter().find(|m| m.dir_name == mod_id) {
                        let next = !m.enabled;
                        self.profiles.set_enabled_in_active(&mod_id, next);
                        self.reload_mods();
                    }
                }
                BridgeCommand::SetWikiLang { lang } => {
                    self.wiki.lang = WikiLang::from_code(&lang);
                    self.config.wiki_lang = self.wiki.lang.code().to_string();
                    self.config.save();
                }
                BridgeCommand::LaunchGame => {
                    self.start_embedded_smapi();
                }
                BridgeCommand::OpenThemesDir => {
                    Self::open_in_finder(&user_themes_dir());
                }
                BridgeCommand::RefreshMods => {
                    self.reload_mods();
                }
            }
        }
        if self.bridge_last_sync.elapsed() >= Duration::from_secs(2) {
            let snap = self.build_bridge_snapshot();
            if let Some(b) = &self.theme_bridge {
                b.update_state(snap);
            }
            self.bridge_last_sync = Instant::now();
        }
    }


}

impl JunimoApp {



    fn is_fullscreen_or_modal_active(&self) -> bool {
        self.command_palette.open || self.has_blocking_dialog()
    }

    // The palette owns its own key handling, including its global toggle.
    // Other overlays must not start background actions or change page focus.
    fn has_blocking_dialog(&self) -> bool {
        self.show_onboarding
            || self.tour.is_some()
            || self.show_add_mod_popup
            || self.pending_batch_delete.is_some()
            || self.pending_rollback.is_some()
            || self.editing_mod_org.is_some()
            || self.important_modal.is_some()
            || self.show_vortex_guide_modal
            || self.show_save_picker_modal
            || self.skin_preview_title.is_some()
            || self.show_changelog_modal
            || self.show_lang_modal
            || self.selected_alert_modal.is_some()
            || self.dep_board_mod_dir.is_some()
            || self.show_bg_tasks_modal
            || (self.view == ActiveView::P2p && self.coop_recovery.notice_open())
            || self.show_save_dir_modal
            || self.show_tag_manager_modal
            || self.version_mgr_mod.is_some()
            || self.show_auto_update_modal
            || self.exit_gate.pending.is_some()
            || self.update_channel_confirmation.is_some()
            || self.mod_settings_dir.is_some()
            || self.show_licenses_modal
            || self.show_essentials_modal
            || self.show_bug_solutions_modal
            || self.show_terrain_reset_modal
            || self.fomod_modal.is_some()
            || self.external_import_modal.is_some()
            || self.show_web_log_modal
            || self.show_god_mode_confirm_modal
            || self.show_live_photo_settings_modal
            || self.show_notify_settings_modal
            || self.conflict_gallery_idx.is_some()
            || self.config_bridge_dialog_needed()
    }

}

impl JunimoApp {
    fn refresh_companion_status_and_cache(&mut self) {
        self.companion_install_status = inspect_companion_status(self.paths.game_dir.as_deref());
        let roots = self.config.all_save_roots();
        self.cached_dashboards = load_all_cached_states(&companion_cache_dir(), &roots);
        if self.selected_dashboard_save.is_none() {
            self.selected_dashboard_save = self
                .cached_dashboards
                .first()
                .map(|(rec, _)| rec.save_folder.clone());
        }
    }

    fn apply_companion_install_toggle(&mut self) {
        let Some(gd) = self.paths.game_dir.clone() else {
            self.set_status("请先设置星露谷游戏目录", true);
            return;
        };
        if self.config.enable_companion_mod {
            match install_companion_to_game_dir(&gd, self.config.config_bridge_mode) {
                Ok(st) => {
                    self.companion_install_status = st;
                    self.set_status("已将伴生 MOD 安装到星露谷游戏目录", false);
                }
                Err(e) => self.set_status(e, true),
            }
        } else {
            match uninstall_companion_from_game_dir(&gd) {
                Ok(_) => {
                    self.companion_install_status = inspect_companion_status(Some(&gd));
                    self.set_status("已从游戏目录移除伴生 MOD", false);
                }
                Err(e) => self.set_status(e, true),
            }
        }
    }

    fn sync_god_fields_from_live(&mut self, st: &RawGameState) {
        self.god_fields = Some(SaveGodFields {
            xml_path: PathBuf::new(),
            player_name: st.player_name.clone(),
            farm_name: st.farm_name.clone(),
            money: st.money,
            total_money_earned: st.total_money_earned.max(st.money),
            max_stamina: st.max_stamina.max(100),
            max_health: st.max_health.max(100),
            max_items: st.max_items.clamp(12, 36),
            farming_level: st.farming_level,
            mining_level: st.mining_level,
            foraging_level: st.foraging_level,
            fishing_level: st.fishing_level,
            combat_level: st.combat_level,
        });
        self.live_god_time_of_day = st.time_of_day;
        self.live_god_qi_gems = st.qi_gems;
        if !st.weather_tomorrow.is_empty() {
            self.live_god_weather_tomorrow = st.weather_tomorrow.clone();
        }
        self.live_god_freeze_time = st.time_frozen;
    }




}


impl JunimoApp {
    fn export_dev_logs_now(&mut self) {
        let prof = self.profiles.active().name.clone();
        match app_log::export_developer_log_bundle(
            self.paths.game_dir.as_deref(),
            self.paths.smapi_version.as_deref(),
            &self.library_dir,
            &prof,
            &self.mods,
            &self.console_logs,
        ) {
            Ok(path) => {
                Self::open_in_finder(&path);
                self.set_status("已导出开发者日志包到桌面，可直接发送给开发者排查", false);
            }
            Err(e) => self.set_status(e, true),
        }
    }

}

impl JunimoApp {



    fn open_conflict_gallery(&mut self, idx: usize, ctx: &egui::Context) {
        self.conflict_gallery_a_textures.clear();
        self.conflict_gallery_b_textures.clear();
        if let Some(c) = self.conflicts.get(idx).cloned() {
            if let Some(ma) = self.mods.iter().find(|m| m.name == c.mod_a) {
                for (i, item) in load_cp_skin_previews(&ma.path).into_iter().take(4).enumerate() {
                    let img = egui::ColorImage::from_rgba_unmultiplied([item.width, item.height], &item.rgba);
                    let tex = ctx.load_texture(format!("cg_a_{idx}_{i}"), img, egui::TextureOptions::NEAREST);
                    self.conflict_gallery_a_textures.push((item.label, tex));
                }
            }
            if let Some(mb) = self.mods.iter().find(|m| m.name == c.mod_b) {
                for (i, item) in load_cp_skin_previews(&mb.path).into_iter().take(4).enumerate() {
                    let img = egui::ColorImage::from_rgba_unmultiplied([item.width, item.height], &item.rgba);
                    let tex = ctx.load_texture(format!("cg_b_{idx}_{i}"), img, egui::TextureOptions::NEAREST);
                    self.conflict_gallery_b_textures.push((item.label, tex));
                }
            }
            self.conflict_gallery_idx = Some(idx);
        } else {
            self.conflict_gallery_idx = None;
        }
    }



    /// Finds standalone config-menu mods enabled in the active profile (matched by
    /// UniqueID from each manifest, so renamed or nested folders are caught too).
    fn refresh_config_bridge_conflict(&mut self) {
        let mut found: Vec<PathBuf> = self
            .mods
            .iter()
            .filter(|m| {
                m.enabled
                    && m.unique_ids
                        .iter()
                        .any(|u| u.eq_ignore_ascii_case(STANDALONE_CONFIG_MENU_ID))
            })
            .map(|m| m.path.clone())
            .collect();
        found.sort();
        found.dedup();
        self.config_bridge_conflict = found;
    }

    /// Asks once which Junimo Config mode to use, after onboarding, while the
    /// companion is enabled and no mode has been chosen yet.
    fn config_bridge_dialog_needed(&self) -> bool {
        !self.config_bridge_dialog_snoozed
            && !self.show_onboarding
            && self.config.enable_companion_mod
            && self.config.config_bridge_mode.is_none()
    }

    /// Sync mode needs the standalone config menu: enable a library copy if there is
    /// one, otherwise queue it for download from Nexus. Returns a status note.
    fn ensure_standalone_config_menu_installed(&mut self) -> String {
        if !self.config_bridge_conflict.is_empty() {
            return "已检测到独立设置菜单".to_string();
        }
        let existing = self
            .mods
            .iter()
            .find(|m| {
                m.unique_ids
                    .iter()
                    .any(|u| u.eq_ignore_ascii_case(STANDALONE_CONFIG_MENU_ID))
            })
            .map(|m| m.dir_name.clone());
        if let Some(dir) = existing {
            self.profiles.set_enabled_in_active(&dir, true);
            self.profiles.save();
            return "已在当前方案里启用独立设置菜单".to_string();
        }
        let queued = self
            .batch_update_queue
            .iter()
            .any(|(_, nid)| *nid == STANDALONE_CONFIG_MENU_NEXUS_ID);
        if !queued {
            self.batch_update_queue
                .push_back(("Generic Mod Config Menu".to_string(), STANDALONE_CONFIG_MENU_NEXUS_ID));
            self.pump_batch_update_queue();
        }
        "正在下载安装独立设置菜单".to_string()
    }

    fn apply_config_bridge_choice(&mut self, mode: ConfigBridgeMode) {
        self.config.config_bridge_mode = Some(mode);
        self.config.save();
        self.config_bridge_dialog_snoozed = false;
        let mut msg = match mode {
            ConfigBridgeMode::Sync => {
                let note = self.ensure_standalone_config_menu_installed();
                format!("已切换为同步模式：{note}，设置会同步到 JunimoBox")
            }
            ConfigBridgeMode::Standalone => {
                if self.config_bridge_conflict.is_empty() {
                    "已切换为独立模式：由伴生 MOD 直接接收其他 Mod 的设置".to_string()
                } else {
                    "已切换为独立模式；当前方案启用了独立设置菜单，会先自动用同步模式".to_string()
                }
            }
            ConfigBridgeMode::Off => "已关闭祝尼魔设置中心".to_string(),
        };
        self.reload_mods();
        if let Some(gd) = self.paths.game_dir.clone() {
            if self.config.enable_companion_mod {
                if let Ok(st) = install_companion_to_game_dir(&gd, self.config.config_bridge_mode) {
                    self.companion_install_status = st;
                }
            }
        }
        if self.smapi_proc.is_some() {
            msg.push_str("（重启游戏后生效）");
        }
        self.set_status(msg, false);
    }



    fn start_i18n_audit_scan(&mut self) {
        if self.i18n_audit_rx.is_some() {
            return;
        }
        let pairs: Vec<(String, PathBuf)> = self
            .mods
            .iter()
            .map(|m| (m.name.clone(), m.path.clone()))
            .collect();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let reports = scan_all_mods_i18n(&pairs);
            let _ = tx.send(reports);
        });
        self.i18n_audit_rx = Some(rx);
        self.i18n_audit_scanned = true;
    }


}






