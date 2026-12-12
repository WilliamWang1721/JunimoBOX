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
    locate_companion_source_dir, CompanionDiagnosis, CompanionFacts, COMPANION_MOD_FOLDER,
    install_companion_to_game_dir, load_all_cached_states, save_cached_state,
    uninstall_companion_from_game_dir, STANDALONE_CONFIG_MENU_ID, STANDALONE_CONFIG_MENU_NEXUS_ID, CacheFreshness, CachedCompanionRecord, CompanionEvent,
    builtin_stardew_items, CompanionGatewayClient, CompanionInstallStatus, GameItemEntry,
    GiveItemPayload, GodEditPayload, RawGameState,
    COMPANION_GATEWAY_BASE,
};
use crate::gmcm::GmcmModSchema;
use crate::cloud_sync::{detect_default_cloud_dir, spawn_cloud_sync, SyncDirection, SyncProtocol};
use crate::i18n::{self, AppLang};
use crate::keybinds::{scan_all_keybinds, KeybindEntry, KeybindOwnerKind};
use crate::process_ctrl::{format_duration_hms, freeze_game_process, resume_game_process, set_game_window_visible};
use crate::save_slimmer::slim_stardew_save;
use crate::timelapse::{
    export_timelapse_media_to, frame_existing_screenshot_to, list_timelapse_frames,
    parse_farm_layout_from_xml, render_farm_snapshot_png, timelapse_dir_for_save,
};
use crate::perf::{spawn_perf_sample, PerfHistory, PerfSample};
use crate::sfx::{play_sfx, set_sfx_enabled, Sfx};
use crate::self_update::{apply_overwrite_update, spawn_check_github_release, spawn_download_release_asset, ReleaseInfo, UpdateCheckEvent};
use crate::translate::TranslateManager;
use crate::editor::{
    list_editable_code_files, load_mod_config_json, load_save_god_fields, save_god_fields,
    save_mod_config_json, scan_save_previews, SaveGodFields, SavePreviewCard,
};
use crate::mods::{
    build_dependency_chain, delete_mod, detect_all_games, detect_mod_conflicts,
    find_nexus_id_for_mod, import_existing_game_mods_to_library, install_archive, install_folder,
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
    compute_mod_diff, decode_peer_code, start_coop_session, CheckStatus, CoopSessionMode,
    CoopStartConfig, CoopTransportMode, LanRoomScanner, NatType, P2pEvent, P2pRole,
    P2pTunnelHandle, PeerHandshakeSnapshot, PeerModSummary,
};
use crate::tailscale::{TailscaleBackend, TailscaleManager, TailscaleState};
use crate::app_log;
use crate::profiler_debug::{
    ensure_debug_mode_injected, ensure_profiler_injected, estimate_mod_load_weights, ModProfilerData,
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
use crate::updates::{spawn_batch_update_check, ModUpdateInfo};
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
mod coop_hub_panel;
mod bisect_panel;
mod predictor_panel;
mod sections;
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditorSubTab {
    SaveGod,
    ModConfig,
    CodeFiles,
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
    release_rx: Option<Receiver<Result<SmapiRelease, String>>>,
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
    smapi_proc_second: Option<SmapiProcess>,
    pending_second_launch_at: Option<(Instant, PathBuf, PathBuf)>,
    runtime_status: RuntimeModStatus,
    console_logs: Vec<LogLine>,
    smart_alerts: Vec<SmartAlert>,
    cmd_input: String,

    // Save backups & periodic timer
    backups: Vec<BackupSnapshot>,
    saves_size_bytes: u64,
    last_periodic_backup: Instant,

    // God Editor & hidden Advanced Editor
    editor_tab: EditorSubTab,
    show_advanced_editor: bool,
    show_save_picker_modal: bool,
    selected_save_for_god: Option<String>,
    god_fields: Option<SaveGodFields>,
    selected_mod_for_editor: Option<String>,
    mod_config_path: Option<PathBuf>,
    mod_config_val: Option<Value>,
    selected_code_file: Option<PathBuf>,
    code_file_content: String,

    // Nexus / GitHub / Thumbnails
    nexus_user: Option<NexusUser>,
    nexus_rx: Option<Receiver<NexusEvent>>,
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
    coop_session_mode: CoopSessionMode,
    coop_max_players: u8,
    coop_display_name: String,
    coop_room_name: String,
    coop_encrypt_traffic: bool,
    coop_peers: Vec<PeerHandshakeSnapshot>,
    coop_selected_peer: Option<std::net::SocketAddr>,
    coop_lan_scanner: LanRoomScanner,
    tailscale: TailscaleManager,
    tailscale_opened_url: String,
    p2p_role: Option<P2pRole>,
    p2p_handle: Option<P2pTunnelHandle>,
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
    home_drag_tile: Option<String>,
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
    mod_detail_tab: usize,
    multi_select_mode: bool,
    selected_mod_dirs: HashSet<String>,
    mod_settings_cfg_path: Option<PathBuf>,
    mod_settings_cfg_val: Option<Value>,

    // Optional Google Translate for Mod names & config labels
    translator: TranslateManager,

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
    peer_mods: Option<Vec<PeerModSummary>>,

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
    live_god_synced_once: bool,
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
    coop_invite_service: crate::p2p::CoopInviteService,
    coop_view_tab: usize,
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
    cloud_sync_status: String,
    // Freeze Mode (0% CPU) & Timed AFK Mode
    game_frozen: bool,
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
    keybind_map: HashMap<String, Vec<KeybindEntry>>,
    selected_keybind_cap: Option<String>,
    // Timelapse & Branded Screenshot Studio
    timelapse_selected_save: Option<(PathBuf, String)>,
    timelapse_auto_frame_border: bool,
    last_timelapse_msg: String,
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

/// Unified modal backdrop helper: paints a dimmed overlay that closes on Esc or outside click.
fn stardew_modal_backdrop(ctx: &egui::Context, backdrop_id: &str, alpha: u8) -> bool {
    let screen = ctx.screen_rect();
    let mut dismiss = ctx.input(|i| i.key_pressed(Key::Escape));
    egui::Area::new(egui::Id::new(backdrop_id))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .movable(false)
        .show(ctx, |ui| {
            let resp = ui.allocate_rect(screen, egui::Sense::click());
            ui.painter()
                .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(30, 12, 6, alpha));
            if resp.clicked() {
                dismiss = true;
            }
        });
    dismiss
}

impl JunimoApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        crate::theme::apply_stardew_theme(&cc.egui_ctx);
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
        let startup_update_rx = if config.auto_check_updates {
            Some(spawn_check_github_release(config.update_channel))
        } else {
            None
        };
        let startup_update_status = if config.auto_check_updates {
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
            smapi_proc_second: None,
            pending_second_launch_at: None,
            runtime_status: RuntimeModStatus::default(),
            console_logs: Vec::new(),
            smart_alerts: Vec::new(),
            cmd_input: String::new(),
            backups,
            saves_size_bytes,
            last_periodic_backup: Instant::now(),
            editor_tab: EditorSubTab::SaveGod,
            show_advanced_editor: false,
            show_save_picker_modal: false,
            selected_save_for_god: None,
            god_fields: None,
            selected_mod_for_editor: None,
            mod_config_path: None,
            mod_config_val: None,
            selected_code_file: None,
            code_file_content: String::new(),
            nexus_user: None,
            nexus_rx: None,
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
            coop_session_mode: CoopSessionMode::Duo,
            coop_max_players: 4,
            coop_display_name: std::env::var("USER")
                .or_else(|_| std::env::var("USERNAME"))
                .unwrap_or_else(|_| "农场主".into()),
            coop_room_name: String::new(),
            coop_encrypt_traffic: true,
            coop_peers: Vec::new(),
            coop_selected_peer: None,
            coop_lan_scanner: LanRoomScanner::new(),
            tailscale: TailscaleManager::new(),
            tailscale_opened_url: String::new(),
            p2p_role: None,
            p2p_handle: None,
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
            home_drag_tile: None,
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
            mod_detail_tab: 0,
            multi_select_mode: false,
            selected_mod_dirs: HashSet::new(),
            mod_settings_cfg_path: None,
            mod_settings_cfg_val: None,
            translator: TranslateManager::new(),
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
            peer_mods: None,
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
            live_god_synced_once: false,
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
            coop_invite_service: crate::p2p::CoopInviteService::new(
                coop_local_peer_id.clone(),
                std::env::var("USER")
                    .or_else(|_| std::env::var("USERNAME"))
                    .unwrap_or_else(|_| "Farmer".into()),
            ),
            coop_view_tab: 0,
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
            cloud_sync_status: String::new(),
            game_frozen: false,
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
            keybind_map: HashMap::new(),
            selected_keybind_cap: None,
            timelapse_selected_save: None,
            timelapse_auto_frame_border: true,
            last_timelapse_msg: String::new(),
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
                    let _ = silent_sync_companion_if_outdated(&gd, true, mode);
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
        self.update_check_rx = Some(spawn_batch_update_check(self.mods.clone()));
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
        self.paths.refresh();
        self.library_dir = self.config.active_library_path();
        self.mods = scan_library_mods(&self.library_dir, &self.profiles.active().enabled_mods);
        self.cached_mod_load_weights = estimate_mod_load_weights(&self.mods, 8);
        self.conflicts = detect_mod_conflicts(&self.mods);
        let _ = self.profiles.materialize_active_profile(&self.library_dir);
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

    fn render_destructive_confirm_modals(&mut self, ctx: &egui::Context) {
        // 1. Batch Delete Confirmation Modal
        if let Some((targets, focus_init)) = self.pending_batch_delete.clone() {
            let mut do_cancel = stardew_modal_backdrop(ctx, "batch_del_dim", 185);
            let mut do_confirm = false;
            let total = targets.len();
            egui::Area::new(egui::Id::new("batch_del_confirm_modal"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(480.0);
                    stardew_panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            pixel_badge(ui, "危险操作", BERRY_WARN, Color32::WHITE);
                            pixel_bold_label(
                                ui,
                                &format!("{} ({total})", i18n::localize_str("确认批量删除 Mod")),
                                17.5,
                                INK_PRIMARY,
                            );
                        });
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                i18n::localize_str("以下选中的 Mod 文件夹将被移入系统回收站（若不支持回收站则直接删除）：").as_ref(),
                            )
                            .size(13.0)
                            .color(INK_PRIMARY),
                        );
                        ui.add_space(6.0);
                        stardew_card(ui, PARCHMENT_INPUT, WOOD_BORDER, |ui| {
                            for (_, name) in targets.iter().take(5) {
                                ui.label(RichText::new(format!("• {name}")).size(12.5).color(INK_PRIMARY));
                            }
                            if total > 5 {
                                ui.label(
                                    RichText::new(format!(
                                        "… {} {}",
                                        i18n::localize_str("以及其余"),
                                        total - 5
                                    ))
                                    .size(12.0)
                                    .color(INK_MUTED),
                                );
                            }
                        });
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let cancel_resp = pixel_button(ui, "取消", PixelBtnStyle::Parchment);
                            if !focus_init {
                                cancel_resp.request_focus();
                            }
                            if cancel_resp.clicked() {
                                do_cancel = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_button(ui, "确认移入回收站", PixelBtnStyle::Red).clicked() {
                                    do_confirm = true;
                                }
                            });
                        });
                    });
                });

            if let Some((_, ref mut inited)) = self.pending_batch_delete {
                *inited = true;
            }
            if do_cancel {
                self.pending_batch_delete = None;
            } else if do_confirm {
                self.pending_batch_delete = None;
                self.maybe_backup_on_action("批量删除Mod前");
                let mut removed = 0usize;
                let mut failed: Vec<String> = Vec::new();
                for (dir, name) in targets {
                    if let Some(m) = self.mods.iter().find(|x| x.dir_name == dir).cloned() {
                        match delete_mod(&m) {
                            Ok(()) => {
                                self.profiles.remove_mod_from_all_profiles(&m.dir_name);
                                removed += 1;
                            }
                            Err(e) => failed.push(format!("{name}: {e}")),
                        }
                    }
                }
                self.selected_mod_dirs.clear();
                self.reload_mods();
                if failed.is_empty() {
                    self.set_status(format!("已将 {removed} 个 Mod 移入回收站"), false);
                } else {
                    self.show_important_notice(
                        "部分 Mod 删除失败",
                        format!("成功移除 {removed} 个，失败 {} 个：\n{}", failed.len(), failed.join("\n")),
                        true,
                    );
                }
            }
        }

        // 2. Backup Rollback Confirmation Modal
        if let Some((path, fname, is_mod, focus_init)) = self.pending_rollback.clone() {
            let mut do_cancel = stardew_modal_backdrop(ctx, "rollback_dim", 185);
            let mut do_confirm = false;
            egui::Area::new(egui::Id::new("rollback_confirm_modal"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(480.0);
                    stardew_panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            pixel_badge(ui, "回滚确认", BERRY_WARN, Color32::WHITE);
                            pixel_bold_label(
                                ui,
                                i18n::localize_str("确认覆盖并回滚到此备份？").as_ref(),
                                17.5,
                                INK_PRIMARY,
                            );
                        });
                        ui.add_space(8.0);
                        stardew_card(ui, PARCHMENT_INPUT, WOOD_BORDER, |ui| {
                            ui.label(RichText::new(&fname).size(13.0).strong().color(INK_PRIMARY));
                            ui.add_space(4.0);
                            let desc_key = if is_mod {
                                "回滚前将自动备份当前 Mod 配置与数据，随后用此快照覆盖对应文件。"
                            } else {
                                "回滚前将自动为当前存档创建保护快照，随后用此快照覆盖当前存档目录。"
                            };
                            ui.label(
                                RichText::new(i18n::localize_str(desc_key).as_ref())
                                    .size(12.5)
                                    .color(INK_MUTED),
                            );
                        });
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let cancel_resp = pixel_button(ui, "取消", PixelBtnStyle::Parchment);
                            if !focus_init {
                                cancel_resp.request_focus();
                            }
                            if cancel_resp.clicked() {
                                do_cancel = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_button(ui, "确认回滚", PixelBtnStyle::Red).clicked() {
                                    do_confirm = true;
                                }
                            });
                        });
                    });
                });

            if let Some((_, _, _, ref mut inited)) = self.pending_rollback {
                *inited = true;
            }
            if do_cancel {
                self.pending_rollback = None;
            } else if do_confirm {
                self.pending_rollback = None;
                if self.is_game_running_any() {
                    self.show_important_notice(
                        "回滚已中止",
                        "检测到星露谷物语或 SMAPI 正在运行，请先关闭游戏后再执行回滚。",
                        true,
                    );
                } else if is_mod {
                    let r = self.config.backup_root_dir();
                    if let Err(e) = create_mod_data_backup(&self.library_dir, &r, false) {
                        self.show_important_notice(
                            "回滚已中止",
                            format!("回滚前自动保护当前 Mod 数据失败：{e}"),
                            true,
                        );
                    } else {
                        match restore_mod_data_backup(&path, &self.library_dir) {
                            Ok(cnt) => {
                                self.reload_mods();
                                self.refresh_backups();
                                self.set_status(format!("已还原 {cnt} 个 Mod 文件"), false);
                            }
                            Err(e) => self.show_important_notice("Mod 数据回滚失败", e, true),
                        }
                    }
                } else if let Some(saves_dir) = stardew_saves_dir() {
                    let r = self.config.backup_root_dir();
                    match restore_save_backup(&path, &saves_dir, &r, &self.config.backup) {
                        Ok(()) => {
                            self.refresh_backups();
                            self.set_status("存档已回滚（已自动保护原存档）", false);
                        }
                        Err(e) => self.show_important_notice("存档回滚失败", e, true),
                    }
                } else {
                    self.show_important_notice("存档回滚失败", "未找到星露谷存档目录，无法执行回滚。", true);
                }
            }
        }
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

    fn start_embedded_smapi(&mut self) {
        if self.smapi_proc.is_some() {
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
        let _ = ensure_debug_mode_injected(&isolated_mods_dir, self.config.enable_debug_mode);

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
                self.game_launched_at = Some(Instant::now());
                if let Some(err) = self.companion_link_error.clone() {
                    self.push_console_line(&format!("[JunimoBox] 伴生 Mod 未能装入本次启动：{err}"));
                }
                self.view = ActiveView::Home;
                self.set_status(format!("已按方案「{profile_name}」启动 SMAPI"), false);
            }
            Err(err) => self.set_status(err, true),
        }
    }

    fn start_dual_embedded_smapi(&mut self) {
        if self.smapi_proc.is_none() {
            self.start_embedded_smapi();
        }
        if self.smapi_proc.is_none() || self.smapi_proc_second.is_some() {
            return;
        }
        let Some(game_dir) = self.paths.game_dir.clone() else {
            return;
        };
        let Ok(isolated_mods_dir) = self.profiles.materialize_active_profile(&self.library_dir) else {
            return;
        };
        self.pending_second_launch_at = Some((
            Instant::now() + Duration::from_millis(1500),
            game_dir,
            isolated_mods_dir,
        ));
        self.push_console_line("[JunimoBox] 正在拉起第 2 窗口：副窗口输入 127.0.0.1 加入主窗口");
        self.set_status("已启动双开：副窗口加入 127.0.0.1 即可同机联机", false);
    }

    fn stop_embedded_smapi(&mut self) {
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
        if stopped > 0 {
            self.push_console_line(&format!("[JunimoBox] 已停止 {stopped} 个游戏进程"));
            self.set_status(format!("已停止 {stopped} 个游戏进程"), false);
        }
    }

    fn push_console_line(&mut self, raw: &str) {
        self.profiler_data.ingest_log_line(raw);
        let parsed = parse_log_line(raw);
        if let Some(mut alert) = self.runtime_status.ingest(&parsed) {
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
            if !duplicate && self.smart_alerts.len() < 300 {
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
            self.register_bg_task(
                "nexus_dl",
                format!("排队下载 Nexus Mod #{}", link.mod_id),
                "当前已有下载任务进行中，已自动加入后台队列等待执行".into(),
            );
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

        self.nexus_stage = format!("拉取「{mod_name}」最新版…");
        self.nexus_progress = 0.05;
        self.last_nexus_result = None;
        self.register_bg_task(
            "nexus_dl",
            format!("下载 Mod：{mod_name}"),
            self.nexus_stage.clone(),
        );
        self.nexus_rx = Some(spawn_mod_update_by_id_with_cookie(
            id,
            mod_name,
            self.config.nexus_api_key.clone(),
            self.config.nexus_session_cookie.clone(),
            self.library_dir.clone(),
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
        let dll_bundled = locate_companion_source_dir()
            .map(|d| d.join("JunimoBox.Companion.dll").is_file())
            .unwrap_or(false);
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

    fn poll_background_tasks(&mut self, ctx: &egui::Context) {
        // Periodic auto-refresh of Mods directory (every 3s) to sync external manual add/remove
        if self.last_mods_watch_at.elapsed() >= Duration::from_secs(3) {
            self.last_mods_watch_at = Instant::now();
            let watch_dir = if self.library_dir.is_dir() {
                self.library_dir.clone()
            } else if let Some(md) = self.paths.mods_dir.clone() {
                md
            } else {
                PathBuf::new()
            };
            if watch_dir.is_dir() {
                let fp = crate::mods::compute_mods_dir_fingerprint(&watch_dir);
                if self.mods_dir_fingerprint != 0 && fp != self.mods_dir_fingerprint {
                    self.mods_dir_fingerprint = fp;
                    self.reload_mods();
                } else if self.mods_dir_fingerprint == 0 {
                    self.mods_dir_fingerprint = fp;
                }
            }
        }
        // Periodic SMAPI compatibility DB auto-sync based on user-configured interval
        if self.compat_sync_rx.is_none() && self.config.compat_sync_interval_hours > 0 {
            let now_secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let interval = (self.config.compat_sync_interval_hours as u64) * 3600;
            if now_secs.saturating_sub(self.config.last_compat_sync_epoch) >= interval {
                self.start_compat_db_sync();
            }
        }
        for act in drain_menu_actions() {
            match act {
                MenuAction::ImportArchive => self.pick_and_install_archive(),
                MenuAction::ImportFolder => self.pick_and_install_folder(),
                MenuAction::BackupNow => self.run_save_backup("菜单备份"),
                MenuAction::OpenLibraryDir => Self::open_in_finder(&self.library_dir),
                MenuAction::LaunchGame => self.start_embedded_smapi(),
                MenuAction::DualLaunch => self.start_dual_embedded_smapi(),
                MenuAction::CheckUpdates => self.start_silent_batch_update_check(),
                MenuAction::SwitchHome => { self.view = ActiveView::Home; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchMods => { self.view = ActiveView::Mods; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchPresets => { self.view = ActiveView::Mods; self.mods_sub_tab = 1; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchCoop => { self.view = ActiveView::P2p; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchBackup => { self.refresh_backups(); self.view = ActiveView::Backup; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchEditor => { self.refresh_backups(); self.view = ActiveView::Editor; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchSettings => { self.view = ActiveView::Guide; self.view_switched_at = Instant::now(); }
                MenuAction::OpenOnboarding => self.open_onboarding(),
                MenuAction::OpenFeatureTour => self.start_feature_tour(),
                MenuAction::ExportReport => {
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
                        self.config.enable_debug_mode,
                    ) {
                        Self::open_in_finder(&p);
                        self.set_status("已导出全量诊断报告", false);
                    }
                }
            }
        }
        // Upload any fetched Nexus cover thumbnails to GPU textures
        while let Ok(fetched) = self.thumb_mgr.rx.try_recv() {
            if !self.thumb_textures.contains_key(&fetched.nexus_id) {
                while self.thumb_textures.len() >= 96 {
                    if let Some(evict_id) = self.thumb_texture_order.pop_front() {
                        self.thumb_textures.remove(&evict_id);
                    } else {
                        break;
                    }
                }
                self.thumb_texture_order.push_back(fetched.nexus_id);
            }
            let tex = ctx.load_texture(
                format!("nexus_thumb_{}", fetched.nexus_id),
                fetched.to_color_image(),
                egui::TextureOptions::LINEAR,
            );
            self.thumb_textures.insert(fetched.nexus_id, tex);
        }

        if let Some(rx) = &self.env_check_rx {
            match rx.try_recv() {
                Ok(report) => {
                    self.env_check_rx = None;
                    self.env_report = Some(report);
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.env_check_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = &self.i18n_audit_rx {
            match rx.try_recv() {
                Ok(reports) => {
                    self.i18n_audit_rx = None;
                    self.i18n_audit_reports = reports;
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.i18n_audit_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = &self.compat_sync_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.compat_sync_rx = None;
                    match res {
                        Ok(db) => {
                            let cnt = db.fetched_count;
                            self.compat_db = db;
                            self.config.last_compat_sync_epoch = crate::util::now_unix_secs();
                            self.config.save();
                            self.finish_bg_task_by_kind("compat_sync", BgTaskStatus::Completed, "SMAPI 兼容性数据库同步完成".into());
                            self.set_status(format!("已同步 SMAPI 官方兼容性数据库（收录 {cnt} 条预警）"), false);
                        }
                        Err(e) => self.set_status(e, true),
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.compat_sync_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.web_log_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.web_log_rx = None;
                    match res {
                        Ok(parsed) => {
                            self.web_log_error = None;
                            self.web_log_result = Some(parsed);
                        }
                        Err(e) => {
                            self.web_log_error = Some(e);
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.web_log_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.shortlink_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.shortlink_rx = None;
                    match res {
                        Ok(sl) => {
                            ctx.copy_text(sl.url.clone());
                            self.set_status(
                                format!("已生成 SMAPI 日志短链并自动复制：{}", sl.url),
                                false,
                            );
                            self.last_shortlink = Some(sl);
                        }
                        Err(e) => self.set_status(e, true),
                    }
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.shortlink_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        if self.config.backup.periodic_enabled && self.smapi_proc.is_some() {
            let interval =
                Duration::from_secs(u64::from(self.config.backup.periodic_minutes.max(5)) * 60);
            if self.last_periodic_backup.elapsed() >= interval {
                self.run_save_backup("定时备份");
            }
        }

        // Poll Cloud Sync background task
        if let Some(rx) = &self.cloud_sync_rx {
            match rx.try_recv() {
                Ok(res) => {
                    match res {
                        Ok(msg) => {
                            self.cloud_sync_status = msg.clone();
                            self.reload_mods();
                            self.refresh_backups();
                            self.set_status(msg, false);
                        }
                        Err(err) => {
                            self.cloud_sync_status = format!("✕ {err}");
                            self.set_status(err, true);
                        }
                    }
                    self.cloud_sync_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.cloud_sync_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        // Timed AFK Mode auto-freeze check
        if self.afk_active && !self.game_frozen {
            if let (Some(started), Some(proc)) = (self.afk_started_at, &self.smapi_proc) {
                let target_secs = (self.afk_target_minutes as u64) * 60;
                if target_secs > 0 && started.elapsed().as_secs() >= target_secs {
                    let pid = proc.pid();
                    if freeze_game_process(pid, true).is_ok() {
                        self.game_frozen = true;
                        self.freeze_started_at = Some(Instant::now());
                        self.afk_active = false;
                        self.show_important_notice(
                            "定时挂机已到点",
                            format!("已挂机满 {} 分钟，JunimoBox 已自动冻结星露谷进程（CPU 归零）并隐藏窗口。需要继续游玩时点击首页「恢复游戏」即可。", self.afk_target_minutes),
                            false,
                        );
                    }
                }
            }
        }

        // Keep lightweight 500ms repaint heartbeat so background nxm:// Vortex jumps wake immediately!
        ctx.request_repaint_after(Duration::from_millis(500));
        if self.last_nxm_poll.elapsed() >= Duration::from_millis(350) {
            self.last_nxm_poll = Instant::now();
            for incoming in drain_nxm_queue() {
                self.nxm_pending_queue.push_back(incoming);
            }
        }
        self.poll_collection_events();
        if self.nexus_rx.is_none() && self.external_import_modal.is_none() {
            if let Some(next_nxm) = self.nxm_pending_queue.pop_front() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                if crate::collections::is_collection_nxm_url(&next_nxm) {
                    self.start_collection_import_from_url(&next_nxm);
                } else if let Some(link) = parse_nxm_url(&next_nxm) {
                    if !self.try_intercept_nxm_for_collection(&link) {
                        self.open_nxm_import_modal(&next_nxm);
                    }
                } else {
                    self.open_nxm_import_modal(&next_nxm);
                }
            }
        }

        if let Some(rx) = &self.release_rx {
            match rx.try_recv() {
                Ok(res) => {
                    if let Ok(rel) = res {
                        self.latest_smapi = Some(rel);
                    }
                    self.release_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.release_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = &self.update_check_rx {
            match rx.try_recv() {
                Ok(res) => {
                    match res {
                        Ok(map) => {
                            let cnt = map.len();
                            self.available_updates = map;
                            if cnt > 0 {
                                self.set_status(format!("发现 {cnt} 个 Mod 可更新"), false);
                            }
                        }
                        Err(e) => self.set_status(e, true),
                    }
                    self.update_check_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.update_check_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = &self.install_rx {
            let events: Vec<InstallEvent> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
            let mut finished = false;
            for ev in events {
                match ev {
                    InstallEvent::Progress { stage, ratio } => {
                        self.install_stage = stage;
                        self.install_progress = ratio;
                    }
                    InstallEvent::Log(line) => self.install_logs.push(line),
                    InstallEvent::Done(ver) => {
                        self.install_progress = 1.0;
                        self.install_stage = format!("SMAPI {ver} 已就绪");
                        self.set_status(format!("SMAPI {ver} 安装/更新成功"), false);
                        finished = true;
                    }
                    InstallEvent::Failed(err) => {
                        self.install_stage = format!("安装失败: {err}");
                        self.set_status(err, true);
                        finished = true;
                    }
                }
            }
            if finished {
                self.install_rx = None;
                self.reload_mods();
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }

        if let Some(rx) = &self.nexus_rx {
            let events: Vec<NexusEvent> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
            let mut finished = false;
            let mut opened_browser_fallback = false;
            let mut installed_name: Option<String> = None;
            for ev in events {
                match ev {
                    NexusEvent::Progress { label, ratio } => {
                        self.nexus_stage = label.clone();
                        self.nexus_progress = ratio;
                        let parsed_name = label
                            .split('「')
                            .nth(1)
                            .and_then(|rest| rest.split('」').next())
                            .filter(|n| !n.trim().is_empty())
                            .map(|n| format!("下载 Mod：{n}"));
                        if let Some(t) = self.bg_tasks.iter_mut().find(|t| t.kind == "nexus_dl" && t.status == BgTaskStatus::Running) {
                            t.progress = ratio;
                            t.detail = label;
                            if let Some(new_title) = parsed_name {
                                t.title = new_title;
                            }
                        } else {
                            let title = parsed_name.unwrap_or_else(|| "下载 Mod".into());
                            self.register_bg_task("nexus_dl", title, label);
                        }
                    }
                    NexusEvent::Installed { mod_name } => {
                        self.nexus_progress = 1.0;
                        self.nexus_stage.clear();
                        self.waiting_for_nxm_before_next_batch = false;
                        self.last_nexus_result = Some(Ok(mod_name.clone()));
                        self.profiles.set_enabled_in_active(&mod_name, true);
                        self.available_updates.remove(&mod_name);
                        self.finish_bg_task_by_kind("nexus_dl", BgTaskStatus::Completed, format!("已自动下载并启用「{mod_name}」"));
                        self.set_status(format!("已入库并启用「{mod_name}」"), false);
                        installed_name = Some(mod_name);
                        finished = true;
                    }
                    NexusEvent::OpenBrowserFallback { url, reason } => {
                        open_url_in_browser(&url);
                        self.nexus_stage.clear();
                        self.finish_bg_task_by_kind("nexus_dl", BgTaskStatus::Paused, reason.clone());
                        if !self.config.nexus_open_all_at_once && !self.batch_update_queue.is_empty() {
                            self.waiting_for_nxm_before_next_batch = true;
                            let rem = self.batch_update_queue.len();
                            self.set_status(
                                format!("{reason}（剩余 {rem} 个将在本 Mod 下载完成后自动依次打开）"),
                                false,
                            );
                        } else {
                            self.set_status(reason, false);
                        }
                        opened_browser_fallback = true;
                        finished = true;
                    }
                    NexusEvent::Failed(err) => {
                        self.nexus_stage.clear();
                        self.last_nexus_result = Some(Err(err.clone()));
                        self.finish_bg_task_by_kind("nexus_dl", BgTaskStatus::Error, err.clone());
                        self.set_status(err, true);
                        finished = true;
                    }
                }
            }
            if finished {
                self.nexus_rx = None;
                self.reload_mods();
                if let Some(ref inst) = installed_name {
                    let low = inst.to_lowercase();
                    let matching_dirs: Vec<String> = self
                        .mods
                        .iter()
                        .filter(|m| m.dir_name.to_lowercase() == low || m.name.to_lowercase() == low)
                        .map(|m| m.dir_name.clone())
                        .collect();
                    if !matching_dirs.is_empty() {
                        for d in matching_dirs {
                            self.profiles.set_enabled_in_active(&d, true);
                        }
                        self.reload_mods();
                    }
                }
                if let Some(next_nxm) = self.pending_nxm_queue.pop_front() {
                    self.handle_nxm_url(&next_nxm);
                } else if !(opened_browser_fallback && !self.config.nexus_open_all_at_once) {
                    self.pump_batch_update_queue();
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }

        let mut pending_lines = Vec::new();
        let mut exited_code: Option<Option<i32>> = None;
        if let Some(proc) = self.smapi_proc.as_mut() {
            while let Ok(ev) = proc.rx.try_recv() {
                match ev {
                    RunnerEvent::Line(line) => pending_lines.push(line),
                }
            }
            exited_code = proc.try_poll_exit();
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        for line in pending_lines {
            self.push_console_line(&line);
        }
        if let Some(code) = exited_code {
            self.smapi_proc = None;
            if self.afk_active || self.sleep_inhibitor.is_some() {
                if let Some(mut inh) = self.sleep_inhibitor.take() {
                    inh.release();
                }
                self.afk_active = false;
                self.afk_started_at = None;
            }
            if self.smapi_launched_for_bisect {
                self.smapi_launched_for_bisect = false;
            } else if self.config.enable_vfs {
                let prof_id = self.profiles.active().id.clone();
                let mods_dir = ProfileStore::profile_mods_dir(&prof_id);
                let ov_dir = ProfileStore::profile_overwrite_dir(&prof_id);
                if let Ok(rep) = sync_vfs_overwrite_on_exit(&mods_dir, &ov_dir) {
                    if rep.written_back_configs > 0 || rep.captured_overwrite_files > 0 {
                        self.set_status(
                            format!(
                                "VFS 退出回写完成：{} 份配置已同步回库，{} 个新增文件已收入 Overwrite",
                                rep.written_back_configs, rep.captured_overwrite_files
                            ),
                            false,
                        );
                    }
                }
            }
            let note = match code {
                Some(0) | None => "[JunimoBox] 主游戏进程已退出".to_string(),
                Some(c) => format!("[JunimoBox] 主游戏进程已退出 ({c})"),
            };
            self.push_console_line(&note);
        }

        if let Some((when, game_dir, mods_dir)) = self.pending_second_launch_at.clone() {
            if Instant::now() >= when {
                self.pending_second_launch_at = None;
                match SmapiProcess::spawn(&game_dir, Some(&mods_dir)) {
                    Ok(proc2) => {
                        self.smapi_proc_second = Some(proc2);
                        self.push_console_line("[JunimoBox] 副窗口 (#2) 已启动，输入 127.0.0.1 加入");
                    }
                    Err(err) => self.set_status(format!("启动副窗口失败: {err}"), true),
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        let mut pending_lines_2 = Vec::new();
        let mut exited_code_2: Option<Option<i32>> = None;
        if let Some(proc2) = self.smapi_proc_second.as_mut() {
            while let Ok(ev) = proc2.rx.try_recv() {
                match ev {
                    RunnerEvent::Line(line) => pending_lines_2.push(line),
                }
            }
            exited_code_2 = proc2.try_poll_exit();
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        for line in pending_lines_2 {
            self.push_console_line(&format!("[分身#2] {line}"));
        }
        if let Some(code) = exited_code_2 {
            self.smapi_proc_second = None;
            let note = match code {
                Some(0) | None => "[JunimoBox] 副窗口 (#2) 已退出".to_string(),
                Some(c) => format!("[JunimoBox] 副窗口 (#2) 已退出 ({c})"),
            };
            self.push_console_line(&note);
        }

        if let Some(rx) = &self.self_update_rx {
            let evs: Vec<UpdateCheckEvent> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
            let mut done = false;
            for ev in evs {
                match ev {
                    UpdateCheckEvent::UpToDate { current, channel } => {
                        self.self_update_status = format!("✓ 已是最新 v{current}（{}）", channel.label());
                        self.self_update_available = None;
                        done = true;
                    }
                    UpdateCheckEvent::UpdateAvailable(rel) => {
                        let ch = if rel.prerelease { "Preview" } else { "Stable" };
                        let lines = extract_markdown_translatable_lines(&rel.body);
                        let (tr_done, tr_total) = self
                            .translator
                            .enqueue_batch(lines.iter().map(|l| l.as_str()));
                        self.self_update_available = Some(rel.clone());
                        if tr_done >= tr_total {
                            self.self_update_status = format!("发现新版本 v{} [{ch}]", rel.version);
                            self.pending_auto_update_modal = None;
                            self.show_auto_update_modal = true;
                        } else {
                            self.self_update_status = format!("发现新版本 v{} [{ch}]，正在翻译更新内容…", rel.version);
                            self.pending_auto_update_modal = Some(Instant::now());
                            self.show_auto_update_modal = false;
                        }
                        done = true;
                    }
                    UpdateCheckEvent::CheckFailed(err) => {
                        self.self_update_status = err;
                        done = true;
                    }
                    UpdateCheckEvent::DownloadProgress { downloaded, total } => {
                        self.self_update_progress = Some((downloaded, total));
                    }
                    UpdateCheckEvent::DownloadReady { path, release } => {
                        self.self_update_downloading = false;
                        self.self_update_progress = None;
                        self.config.save();
                        self.self_update_status = format!("已下载 v{}，正在保留数据并替换重启…", release.version);
                        done = true;
                        if let Err(e) = apply_overwrite_update(&path) {
                            self.show_important_notice("自动替换更新失败", e, true);
                        }
                    }
                    UpdateCheckEvent::DownloadFailed(err) => {
                        self.self_update_downloading = false;
                        self.self_update_progress = None;
                        self.self_update_status = err.clone();
                        self.show_important_notice("下载更新失败", err, true);
                        done = true;
                    }
                }
            }
            if done {
                self.self_update_rx = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }

        if let Some(since) = self.pending_auto_update_modal {
            let timed_out = since.elapsed() >= Duration::from_secs(12);
            let all_ready = if let Some(rel) = &self.self_update_available {
                let lines = extract_markdown_translatable_lines(&rel.body);
                let (d, t) = self.translator.enqueue_batch(lines.iter().map(|l| l.as_str()));
                d >= t || !self.translator.has_inflight()
            } else {
                true
            };
            if all_ready || timed_out {
                self.pending_auto_update_modal = None;
                if let Some(rel) = &self.self_update_available {
                    let ch = if rel.prerelease { "Preview" } else { "Stable" };
                    self.self_update_status = format!("发现新版本 v{} [{ch}]", rel.version);
                    self.show_auto_update_modal = true;
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }

        if let Some(since) = self.pending_changelog_modal {
            let timed_out = since.elapsed() >= Duration::from_secs(10);
            if !self.translator.has_inflight() || timed_out {
                self.pending_changelog_modal = None;
                self.show_changelog_modal = true;
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }

        if self.view != ActiveView::P2p {
            self.coop_lan_scanner.stop();
        }
        if self.view == ActiveView::P2p {
            self.coop_lan_scanner.poll();
            if self.tailscale.poll() {
                if let TailscaleState::WaitingForSignIn { ref auth_url } = self.tailscale.snapshot.state {
                    if !auth_url.is_empty() && self.tailscale_opened_url != *auth_url {
                        self.tailscale_opened_url = auth_url.clone();
                        open_url_in_browser(auth_url);
                    }
                }
            }
            if matches!(self.tailscale.snapshot.state, TailscaleState::WaitingForSignIn { .. })
                || self.tailscale.busy
            {
                ctx.request_repaint_after(Duration::from_millis(400));
            }
        }

        let active_save_name = self
            .companion
            .live_state
            .as_ref()
            .map(|r| r.farm_name.clone())
            .unwrap_or_default();
        self.coop_invite_service.update_local_status(
            self.coop_display_name.clone(),
            self.p2p_handle.is_some(),
            self.coop_room_name.clone(),
            active_save_name,
        );
        for inv_ev in self.coop_invite_service.poll() {
            if let crate::p2p::CoopInviteEvent::InviteReceived { packet: ref pkt, .. } = inv_ev {
                self.set_status(
                    format!("收到来自 {}（{}）的联机请求（{}），请前往「联机 · 协作中心」查看", pkt.from_peer_name, pkt.from_endpoint, pkt.room_name),
                    false,
                );
            }
            self.coop_hub.apply_invite_event(inv_ev);
        }
        if self.p2p_handle.is_some() {
            let events: Vec<P2pEvent> = self
                .p2p_handle
                .as_ref()
                .map(|h| std::iter::from_fn(|| h.rx.try_recv().ok()).collect())
                .unwrap_or_default();
            let mut hub_broadcasts: Vec<Vec<u8>> = Vec::new();
            let mut hub_sends: Vec<(String, Vec<u8>)> = Vec::new();
            let mut failed = false;
            for ev in events {
                match ev {
                    P2pEvent::EndpointReady {
                        bind_addr,
                        share_code,
                        nat_type,
                        local_game_port,
                        transport,
                    } => {
                        self.p2p_my_code = share_code;
                        self.p2p_nat_label = format!("{} ({bind_addr})", nat_type.label());
                        self.p2p_nat_hard = nat_type == NatType::SymmetricHard;
                        self.p2p_status = match (self.p2p_role, transport) {
                            (Some(P2pRole::Host), CoopTransportMode::Lan) => {
                                "局域网房间已广播，同网段好友可直接发现加入，或复制联机码".into()
                            }
                            (Some(P2pRole::Host), CoopTransportMode::Tailscale) => {
                                "Tailscale 房间已就绪，发给好友联机码即可直连并自动握手".into()
                            }
                            (Some(P2pRole::Host), CoopTransportMode::StunP2p) => {
                                "已生成打洞房主码，发给好友并填入对方回传码".into()
                            }
                            (_, CoopTransportMode::StunP2p) => {
                                format!("已生成好友码（本地端口 {local_game_port}），互换后点开始直连")
                            }
                            _ => format!("好友端点已就绪（本地端口 {local_game_port}），请选择房间或填入房主码"),
                        };
                    }
                    P2pEvent::Status(s) => self.p2p_status = s,
                    P2pEvent::PeerUpdated(snap) => {
                        let snap = *snap;
                        let addr = snap.peer_addr;
                        if let Some(existing) = self.coop_peers.iter_mut().find(|p| p.peer_addr == addr) {
                            *existing = snap;
                        } else {
                            self.coop_peers.push(snap);
                        }
                        if self.coop_selected_peer.is_none() {
                            self.coop_selected_peer = Some(addr);
                        }
                    }
                    P2pEvent::PeerDisconnected { peer, reason } => {
                        self.coop_peers.retain(|p| p.peer_addr != peer);
                        if self.coop_selected_peer == Some(peer) {
                            self.coop_selected_peer = self.coop_peers.first().map(|p| p.peer_addr);
                        }
                        self.p2p_status = format!("成员 {peer} 已断开：{reason}");
                    }
                    P2pEvent::Connected {
                        peer,
                        rtt_ms,
                        local_join_hint,
                    } => {
                        play_sfx(Sfx::CoopConnect);
                        self.p2p_status = format!("✓ 握手通过，加密隧道已放行 · {peer} ({rtt_ms} ms)");
                        self.p2p_connected_hint = Some(local_join_hint);
                        if let Ok(bytes) = crate::coop_hub::CoopHubMessage::RequestFullSync.encode() {
                            hub_broadcasts.push(bytes);
                        }
                        self.coop_last_panel_broadcast = Instant::now() - Duration::from_secs(10);
                        self.coop_last_broadcast_seq = 0;
                    }
                    P2pEvent::PeerModsReceived { peer, mods } => {
                        let cnt = mods.len();
                        self.peer_mods = Some(mods);
                        self.coop_selected_peer = Some(peer);
                        self.set_status(format!("已收到 {peer} 的 {cnt} 个 Mod 清单与内容哈希"), false);
                    }
                    P2pEvent::SyncRequestedByPeer { peer, unique_ids } => {
                        let cnt = unique_ids.len();
                        self.p2p_incoming_sync_req = Some((peer, unique_ids));
                        self.set_status(format!("成员 {peer} 请求加密直连同步 {cnt} 个缺失 Mod，请在「联机」页确认"), false);
                    }
                    P2pEvent::SyncRejectedByPeer(_peer) => {
                        self.p2p_transfer_progress = None;
                        self.set_status("对方拒绝了本次 Mod 传输请求", true);
                    }
                    P2pEvent::ModTransferProgress { peer, mod_name, ratio, sending } => {
                        self.p2p_transfer_progress = Some((peer, mod_name, ratio, sending));
                    }
                    P2pEvent::ModTransferReceived { peer: _, mod_name, zip_bytes } => {
                        self.p2p_transfer_progress = None;
                        let tmp_zip = std::env::temp_dir().join(format!(
                            "junimobox_p2p_{}.zip",
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_millis())
                                .unwrap_or(0)
                        ));
                        if fs::write(&tmp_zip, &zip_bytes).is_ok() {
                            match install_archive(&tmp_zip, &self.library_dir) {
                                Ok(installed_dir) => {
                                    self.profiles.set_enabled_in_active(&installed_dir, true);
                                    self.reload_mods();
                                    self.set_status(format!("✓ 已通过加密直连接收并自动安装启用：{mod_name}"), false);
                                }
                                Err(e) => self.set_status(format!("P2P 解压安装 {mod_name} 失败: {e}"), true),
                            }
                            let _ = fs::remove_file(&tmp_zip);
                        }
                    }
                    P2pEvent::HubPayload { peer_id, payload } => {
                        if let Ok(msg) = crate::coop_hub::CoopHubMessage::decode(&payload) {
                            if let crate::coop_hub::CoopHubMessage::ShoppingCheckSync {
                                ref item_key,
                                checked,
                                ..
                            } = msg
                            {
                                if checked {
                                    self.advisor.shopping.checked_keys.insert(item_key.clone());
                                } else {
                                    self.advisor.shopping.checked_keys.remove(item_key);
                                }
                                crate::shopping_list::save_checked_keys(
                                    &AppConfig::data_root_dir(),
                                    &self.advisor.shopping.checked_keys,
                                );
                            }
                            if let Some(reply) = self.coop_hub.apply_message(&peer_id, msg) {
                                if let Ok(bytes) = reply.encode() {
                                    hub_sends.push((peer_id, bytes));
                                }
                            }
                        }
                    }
                    P2pEvent::Failed(err) => {
                        self.p2p_status = format!("✕ {err}");
                        self.p2p_connected_hint = None;
                        failed = true;
                    }
                }
            }
            if let Some(h) = &self.p2p_handle {
                for b in hub_broadcasts {
                    h.broadcast_hub_payload(b);
                }
                for (p, b) in hub_sends {
                    h.send_hub_payload(p, b);
                }
            }
            if failed {
                self.p2p_handle = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        // Unified Single-Channel Companion Gateway: state telemetry, push receiver, GMCM, screenshots & live commands
        self.companion.poll_if_due(self.smapi_proc.is_some());
        if self.p2p_handle.is_some() && !self.coop_peers.is_empty() {
            let cur_seq = self
                .companion
                .live_state
                .as_ref()
                .map(|r| r.snapshot_seq)
                .unwrap_or(1);
            let due = self.coop_last_panel_broadcast.elapsed() >= Duration::from_secs(5)
                && (cur_seq != self.coop_last_broadcast_seq || self.coop_last_broadcast_seq == 0);
            if due {
                self.coop_last_panel_broadcast = Instant::now();
                self.coop_last_broadcast_seq = cur_seq;
                if self.coop_hub.store.share_settings.share_player_progress
                    || self.coop_hub.store.share_settings.share_junimobox_panel
                {
                    let panel = self.build_local_coop_panel();
                    if let (Some(handle), Ok(bytes)) = (
                        &self.p2p_handle,
                        crate::coop_hub::CoopHubMessage::PeerPanelUpdate(panel).encode(),
                    ) {
                        handle.broadcast_hub_payload(bytes);
                    }
                }
                if self.coop_hub.store.share_settings.share_mod_integrity {
                    self.refresh_local_coop_integrity();
                    if let Some(rep) = &self.local_coop_integrity {
                        if let (Some(handle), Ok(bytes)) = (
                            &self.p2p_handle,
                            crate::coop_hub::CoopHubMessage::IntegrityReport(rep.clone()).encode(),
                        ) {
                            handle.broadcast_hub_payload(bytes);
                        }
                    }
                }
            }
        }
        self.companion_watchdog();

        // Synchronize Live Photo config on connect & poll countdown/recording/ready status
        if self.companion.connected {
            if !self.live_photo_config_synced {
                self.sync_live_photo_config_to_companion();
                self.live_photo_config_synced = true;
            }
            let poll_interval = if self.live_photo_status.is_busy() {
                Duration::from_millis(120)
            } else if self.view == ActiveView::LivePhoto {
                Duration::from_millis(500)
            } else if self.config.enable_companion_live_photo {
                Duration::from_millis(1200)
            } else {
                Duration::from_secs(10)
            };
            if self.live_photo_last_poll.elapsed() >= poll_interval {
                self.live_photo_last_poll = Instant::now();
                self.companion.poll_live_photo_status();
            }
        } else {
            self.live_photo_config_synced = false;
            if self.live_photo_status.is_busy() {
                self.live_photo_status.phase = "idle".to_string();
            }
        }

        // Drain background Live Photo export result
        if let Some(rx) = &self.live_photo_export_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.live_photo_export_rx = None;
                    match res {
                        Ok(exported) => {
                            if let Ok(img) = image::open(&exported.preview_path) {
                                let rgba = img.to_rgba8();
                                let sz = [rgba.width() as usize, rgba.height() as usize];
                                let ci = egui::ColorImage::from_rgba_unmultiplied(sz, rgba.as_raw());
                                self.live_photo_preview_tex = Some(ctx.load_texture(
                                    format!("lp_preview_{}", exported.job.job_id),
                                    ci,
                                    egui::TextureOptions::LINEAR,
                                ));
                            }
                            let cnt = exported.outputs.len();
                            let first_path = exported.outputs.first().map(|o| o.path.clone());
                            self.live_photo_last_msg = format!(
                                "✓ Live Photo 导出完成，共生成 {cnt} 个文件（{}×{} · {} 帧）",
                                exported.job.width, exported.job.height, exported.job.frame_count
                            );
                            self.set_status(self.live_photo_last_msg.clone(), false);
                            self.live_photo_last_result = Some(exported);
                            if let Some(p) = first_path {
                                Self::open_in_finder(&p);
                            }
                        }
                        Err(e) => {
                            self.live_photo_last_msg = format!("导出失败：{e}");
                            self.set_status(e, true);
                        }
                    }
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.live_photo_export_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let comp_events = self.companion.drain_events();
        for evt in comp_events {
            match evt {
                CompanionEvent::StateUpdated { state, .. } => {
                    if !self.companion.handshake.completed {
                        self.companion.request_handshake();
                    }
                    if state.is_loaded && !state.save_folder.is_empty() {
                        if state.snapshot_seq != self.companion.last_cached_seq {
                            self.companion.last_cached_seq = state.snapshot_seq;
                            let roots = self.config.all_save_roots();
                            let _ = save_cached_state(&companion_cache_dir(), &roots, &state);
                            let rec = CachedCompanionRecord {
                                save_folder: state.save_folder.clone(),
                                save_mtime_secs: 0,
                                cached_at_unix: crate::util::now_unix_secs(),
                                state: (*state).clone(),
                            };
                            if let Some(existing) = self
                                .cached_dashboards
                                .iter_mut()
                                .find(|(r, _)| r.save_folder == state.save_folder)
                            {
                                existing.0 = rec;
                                existing.1 = CacheFreshness::Live;
                            } else {
                                self.cached_dashboards.insert(0, (rec, CacheFreshness::Live));
                            }
                        }
                        if !self.live_god_synced_once {
                            self.sync_god_fields_from_live(&state);
                            self.live_god_synced_once = true;
                        }
                        self.live_god_freeze_time = state.time_frozen;
                        let is_zh = i18n::active_lang().is_chinese();
                        let alerts = self.notifications.evaluate(
                            &state,
                            &self.config,
                            &self.gift_guide.catalog,
                            is_zh,
                        );
                        for ev in alerts {
                            let t_lbl = format!("{:02}:{:02}", (state.time_of_day / 100) % 24, state.time_of_day % 100);
                            self.notifications.record_alert(&t_lbl, &ev.title, &ev.body, ev.urgent);
                            if self.config.notify_desktop_enabled {
                                crate::notifications::send_desktop_notification(&ev.title, &ev.body, ev.urgent);
                            }
                            if self.config.notify_ingame_enabled {
                                self.companion
                                    .send_hud_notify(format!("JunimoBox: {} — {}", ev.title, ev.body), ev.urgent);
                            }
                        }
                    }
                    ctx.request_repaint();
                }
                CompanionEvent::Disconnected => {
                    self.gmcm_connected = false;
                    self.live_god_synced_once = false;
                    self.notifications.reset();
                }
                CompanionEvent::HandshakeDone(hs) => {
                    if hs.is_healthy_for_current() {
                        self.push_console_line(&format!(
                            "[JunimoBox] 伴生 Mod 握手自检通过：v{}（协议 v{} · {}ms · 已确认 {} 项能力）",
                            hs.mod_version,
                            hs.protocol_version,
                            hs.latency_ms,
                            hs.capabilities.len()
                        ));
                    } else {
                        let missing = if hs.missing_capabilities.is_empty() {
                            "版本号不一致".to_string()
                        } else {
                            format!("缺少能力: {}", hs.missing_capabilities.join(", "))
                        };
                        self.push_console_line(&format!(
                            "[JunimoBox] 伴生 Mod 握手自检发现版本不匹配：游戏端 v{}（预期 v{}，{}），正在后台静默更新…",
                            hs.mod_version, COMPANION_VERSION, missing
                        ));
                        if self.config.enable_companion_mod {
                            if let Some(gd) = self.paths.game_dir.clone() {
                                let mode = self.config.config_bridge_mode;
                                std::thread::spawn(move || {
                                    let _ = silent_sync_companion_if_outdated(&gd, true, mode);
                                });
                            }
                        }
                    }
                }
                CompanionEvent::GodEditDone(res) => match res {
                    Ok(msg) => self.set_status(msg, false),
                    Err(err) => self.set_status(err, true),
                },
                CompanionEvent::GiveItemDone(res) => match res {
                    Ok(msg) => self.set_status(msg, false),
                    Err(err) => self.set_status(err, true),
                },
                CompanionEvent::GameItemsLoaded(items) => {
                    let mut merged = builtin_stardew_items();
                    let mut seen: HashSet<String> = merged.iter().map(|i| i.qualified_id.clone()).collect();
                    for it in items {
                        if seen.insert(it.qualified_id.clone()) {
                            merged.push(it);
                        }
                    }
                    let cnt = merged.len();
                    self.god_item_catalog = merged;
                    self.set_status(format!("已同步游戏内全部物品目录（共 {cnt} 种，含 Mod 物品）"), false);
                },
                CompanionEvent::CommandDone(res) => match res {
                    Ok(msg) => self.set_status(msg, false),
                    Err(err) => self.set_status(err, true),
                },
                CompanionEvent::StatusSynced { hud_enabled, time_frozen } => {
                    if self.config.companion_ingame_hud != hud_enabled {
                        self.config.companion_ingame_hud = hud_enabled;
                    }
                    self.live_god_freeze_time = time_frozen;
                },
                CompanionEvent::CommandNeedsRepair { command, detail } => {
                    // Auto-recover by syncing the latest bundled JunimoBox.Companion DLL into Mods/
                    self.apply_companion_install_toggle();
                    self.set_status(
                        format!(
                            "指令「{command}」被游戏端返回 400（{detail}）：已自动更新本地伴生 MOD 文件，重启星露谷后即可生效。"
                        ),
                        true,
                    );
                },
                CompanionEvent::ScreenshotDone(res) => match res {
                    Ok(path) => {
                        if self.timelapse_auto_frame_border {
                            match frame_existing_screenshot_to(Path::new(&path), "IN-GAME SHOT", self.config.default_save_dir.as_deref()) {
                                Ok(framed) => self.set_status(format!("已保存带 JunimoBox 边框的纯净截图：{}", framed.display()), false),
                                Err(_) => self.set_status(format!("游戏截图已保存：{path}"), false),
                            }
                        } else {
                            self.set_status(format!("游戏截图已保存：{path}"), false);
                        }
                    }
                    Err(err) => self.set_status(err, true),
                },
                CompanionEvent::LivePhotoStartResult(res) => match res {
                    Ok(()) => {
                        self.live_photo_last_msg = "已通知伴生 MOD，游戏界面与工具棚同步倒计时中…".to_string();
                        self.companion.poll_live_photo_status();
                    }
                    Err(err) => {
                        self.live_photo_last_msg = format!("启动失败：{err}");
                        self.set_status(err, true);
                    }
                },
                CompanionEvent::LivePhotoStatusUpdated(st) => {
                    if let Some(err) = st.error.clone() {
                        if st.phase == "error" && self.live_photo_status.phase != "error" {
                            self.set_status(err, true);
                        }
                    }
                    if st.phase == "ready" {
                        if let Some(job) = st.ready_job.clone() {
                            if !job.job_id.is_empty() && job.job_id != self.live_photo_handled_job_id {
                                self.live_photo_handled_job_id = job.job_id.clone();
                                self.companion.ack_live_photo_job(job.job_id.clone());
                                self.spawn_live_photo_export(job);
                            }
                        }
                    }
                    self.live_photo_status = st;
                    if self.live_photo_status.is_busy() {
                        ctx.request_repaint();
                    }
                },
                CompanionEvent::GmcmMods(res) => match res {
                    Ok(mods) => {
                        self.gmcm_connected = true;
                        if self.gmcm_selected_mod_id.is_none() {
                            self.gmcm_selected_mod_id = mods.first().map(|m| m.mod_id.clone());
                        }
                        self.gmcm_mods = mods;
                    }
                    Err(_) => {
                        self.gmcm_connected = false;
                    }
                },
                CompanionEvent::TerrainResetResult(res) => {
                    self.terrain_reset_busy = false;
                    match &res {
                        Ok(r) => self.set_status(r.summary.clone(), false),
                        Err(e) => self.set_status(format!("地形清理失败: {e}"), true),
                    }
                    self.terrain_reset_last = Some(res);
                }
                CompanionEvent::TestResult(res) => match res {
                    Ok(msg) => {
                        self.set_status(msg, false);
                        self.companion.force_poll();
                    }
                    Err(err) => {
                        let diag = self.diagnose_companion_now();
                        let mut reason = diag.message();
                        if diag.repairable() {
                            self.raise_companion_alert(&diag);
                            reason.push_str("\n\n首页「诊断提醒」里已经放好了「修复」按钮。");
                        }
                        reason.push_str(&format!("\n\n（连接错误：{err}）"));
                        self.show_important_notice("伴生 Mod 连接检测", reason, true);
                    }
                }
                CompanionEvent::PollUnchanged { .. } => {
                    if self.companion.connected && !self.companion.handshake.completed {
                        self.companion.request_handshake();
                    }
                }
            }
        }
        if (self.companion.connected || self.smapi_proc.is_some() || self.mod_settings_dir.is_some())
            && self.gmcm_last_poll.elapsed() >= Duration::from_secs(3)
        {
            self.gmcm_last_poll = Instant::now();
            self.companion.request_gmcm_mods();
        }

        // Live CPU% & RAM polling while SMAPI is running
        let mut running_pids = Vec::new();
        if let Some(p) = &self.smapi_proc {
            running_pids.push(p.pid());
        }
        if let Some(p2) = &self.smapi_proc_second {
            running_pids.push(p2.pid());
        }
        if let Some(rx) = &self.perf_rx {
            match rx.try_recv() {
                Ok(sample) => {
                    if !running_pids.is_empty() {
                        self.perf_history.push(sample);
                    }
                    self.perf_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.perf_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        } else if !running_pids.is_empty()
            && self.perf_last_poll.elapsed() >= Duration::from_millis(1200)
        {
            self.perf_last_poll = Instant::now();
            self.perf_rx = Some(spawn_perf_sample(running_pids));
        } else if running_pids.is_empty() && !self.perf_history.cpu_points.is_empty() {
            self.perf_history.reset();
        }

        self.translator.poll();
        ctx.request_repaint_after(Duration::from_millis(450));
    }

    fn install_paths(&mut self, paths: &[PathBuf]) {
        self.maybe_backup_on_action("导入Mod前");
        let mut installed = Vec::new();
        for path in paths {
            if self.config.keep_old_mod_version {
                self.archive_matching_existing_mod_before_install(path);
            }
            if path.is_dir() {
                match install_folder(path, &self.library_dir) {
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
            match crate::mods::install_archive_or_prepare_fomod(path, &self.library_dir) {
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
        if let Some((owner, repo)) = parse_github_repo(input) {
            self.nexus_stage = format!("解析 GitHub {owner}/{repo}…");
            self.nexus_progress = 0.08;
            self.nexus_rx = Some(spawn_github_release_download(
                owner,
                repo,
                self.library_dir.clone(),
            ));
            return;
        }
        if input.starts_with("https://") || input.starts_with("http://") {
            self.nexus_stage = "从直链下载 Mod…".into();
            self.nexus_progress = 0.08;
            self.nexus_rx = Some(spawn_direct_zip_download(
                input.to_string(),
                self.library_dir.clone(),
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
        if let Some(found) = self.mods.iter().find(|m| {
            m.unique_ids.iter().any(|u| u.eq_ignore_ascii_case(mod_id))
                || m.name.eq_ignore_ascii_case(mod_name)
        }) {
            let dir = found.dir_name.clone();
            self.open_unified_mod_settings(&dir);
        } else {
            self.open_unified_mod_settings(&format!("gmcm::{mod_id}"));
        }
    }

    fn render_mod_settings_modal(&mut self, ctx: &egui::Context, target_dir: &str) {
        let direct_gmcm_id = target_dir.strip_prefix("gmcm::");
        let mod_entry_opt = if direct_gmcm_id.is_none() {
            self.mods.iter().find(|m| m.dir_name == target_dir).cloned()
        } else {
            None
        };

        // Match live GMCM schema by direct ID, UniqueID, or Name if game is running
        let live_gmcm_idx = if self.gmcm_connected {
            if let Some(gid) = direct_gmcm_id {
                self.gmcm_mods.iter().position(|g| g.mod_id.eq_ignore_ascii_case(gid))
            } else if let Some(me) = &mod_entry_opt {
                self.gmcm_mods.iter().position(|g| {
                    me.unique_ids.iter().any(|u| u.eq_ignore_ascii_case(&g.mod_id))
                        || g.name.eq_ignore_ascii_case(&me.name)
                })
            } else {
                None
            }
        } else {
            None
        };

        let mod_entry = if let Some(me) = mod_entry_opt {
            me
        } else if let Some(idx) = live_gmcm_idx {
            let g = &self.gmcm_mods[idx];
            ModEntry {
                dir_name: target_dir.to_string(),
                path: PathBuf::new(),
                enabled: true,
                name: g.name.clone(),
                author: String::new(),
                version: String::new(),
                description: String::new(),
                unique_ids: vec![g.mod_id.clone()],
                required_deps: Vec::new(),
                missing_deps: Vec::new(),
                nexus_id: None,
                category: ModCategory::Other,
                translations: Vec::new(),
                attached_translations: Vec::new(),
                is_unmatched_translation: false,
                search_haystack: String::new(),
                has_config_json: true,
                has_previewable_skins: false,
                modified_unix: 0,
            }
        } else {
            self.mod_settings_dir = None;
            return;
        };

        let mut close_modal = stardew_modal_backdrop(ctx, "mod_settings_dim", 175);
        let mut pending_gmcm_sets: Vec<(String, String, Value)> = Vec::new();
        let mut reset_gmcm_id: Option<String> = None;
        let mut save_cfg_now = false;
        // Collect ALL strings across GMCM options & nested config.json (including collapsed sections)
        let mut all_translatable: Vec<String> = vec![mod_entry.name.clone()];
        if let Some(g_idx) = live_gmcm_idx {
            for opt in &self.gmcm_mods[g_idx].options {
                all_translatable.push(opt.name.clone());
                if !opt.tooltip.is_empty() {
                    all_translatable.push(opt.tooltip.clone());
                }
            }
        }
        if let Some(val) = &self.mod_settings_cfg_val {
            fn collect_json_keys(v: &Value, out: &mut Vec<String>) {
                if let Some(map) = v.as_object() {
                    for (k, child) in map {
                        out.push(k.clone());
                        collect_json_keys(child, out);
                    }
                }
            }
            collect_json_keys(val, &mut all_translatable);
        }
        let (tr_done, tr_total) = if self.gmcm_show_translated {
            self.translator.enqueue_batch(all_translatable.iter().map(String::as_str))
        } else {
            (0, all_translatable.len())
        };
        let auto_tr = self.gmcm_show_translated;
        if auto_tr && tr_done < tr_total {
            ctx.request_repaint_after(Duration::from_millis(120));
        }

        let has_interactive_gmcm = live_gmcm_idx
            .map(|i| {
                self.gmcm_mods[i]
                    .options
                    .iter()
                    .any(|o| matches!(o.kind.as_str(), "bool" | "int" | "float" | "text" | "keybind"))
            })
            .unwrap_or(false);
        let use_live_gmcm = live_gmcm_idx.is_some() && has_interactive_gmcm && !self.mod_settings_force_json;
        let gmcm_section_count = if use_live_gmcm {
            let idx = live_gmcm_idx.unwrap();
            let mut cnt = 0usize;
            let mut cur_has_ctrl = false;
            for o in &self.gmcm_mods[idx].options {
                if o.kind == "section" {
                    if cur_has_ctrl { cnt += 1; }
                    cur_has_ctrl = false;
                } else if matches!(o.kind.as_str(), "bool" | "int" | "float" | "text" | "keybind") {
                    cur_has_ctrl = true;
                }
            }
            if cur_has_ctrl { cnt += 1; }
            cnt
        } else {
            0
        };
        let modal_w = if use_live_gmcm && gmcm_section_count >= 2 { 760.0 } else { 640.0 };

        egui::Area::new(egui::Id::new("unified_mod_settings_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(modal_w);
                stardew_panel(ui, |ui| {
                    let title_zh = self.translator.get_or_request(&mod_entry.name, auto_tr).to_string();
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Gear, 2.4);
                        pixel_bold_label(ui, &format!("{} · {title_zh}", crate::i18n::localize_str("模组详情")), 17.5, INK_PRIMARY);
                        if use_live_gmcm {
                            pixel_badge(ui, "● 游戏运行中 · 实时生效", JUNIMO_SOFT, JUNIMO_LO);
                        } else if self.mod_settings_cfg_path.is_some() {
                            pixel_badge(ui, "config.json 本地配置", HONEY_SOFT, WOOD_DARK);
                        } else if live_gmcm_idx.is_some() {
                            pixel_badge(ui, "无标准可编辑控件", BERRY_SOFT, BERRY_LO);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                close_modal = true;
                            }
                            if tr_total > 0 {
                                let (pill_lbl, pill_style, pill_tip) = if !self.gmcm_show_translated {
                                    ("翻译设置".to_string(), PixelBtnStyle::Parchment, "点击异步全量翻译并本地缓存")
                                } else if tr_done < tr_total {
                                    (format!("翻译中 {tr_done}/{tr_total}"), PixelBtnStyle::Gold, "正在异步翻译全部设置项（含折叠项），点击可切回原文")
                                } else {
                                    ("翻译完成".to_string(), PixelBtnStyle::Green, "已全量翻译并持久化缓存，再次点击一键恢复原文")
                                };
                                if pixel_chip_button(ui, &pill_lbl, pill_style)
                                    .on_hover_text(pill_tip)
                                    .clicked()
                                {
                                    self.gmcm_show_translated = !self.gmcm_show_translated;
                                }
                            }
                        });
                    });

                    ui.add_space(10.0);

                    // Integrated Mod Details quick bar: Versions & Dependencies always visible inside Details!
                    if !mod_entry.dir_name.is_empty() && !mod_entry.dir_name.starts_with("gmcm::") {
                        let mkey = mod_entry
                            .unique_ids
                            .first()
                            .cloned()
                            .unwrap_or_else(|| mod_entry.dir_name.clone());
                        let archived_cnt = match &self.mod_details_archived_cache {
                            Some((k, c)) if k == &mkey => *c,
                            _ => {
                                let c = list_stored_versions(&mkey).len();
                                self.mod_details_archived_cache = Some((mkey.clone(), c));
                                c
                            }
                        };
                        let dep_cnt = mod_entry.required_deps.len();
                        let miss_cnt = mod_entry.missing_deps.len();
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if !mod_entry.version.is_empty() {
                                    pixel_badge(ui, &format!("v{}", mod_entry.version), HONEY_SOFT, WOOD_DARK);
                                }
                                if !mod_entry.author.is_empty() {
                                    ui.label(RichText::new(&mod_entry.author).size(12.0).color(INK_MUTED));
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let ver_lbl = format!("{} ({archived_cnt})", crate::i18n::localize_str("版本管理"));
                                    if pixel_chip_button(ui, &ver_lbl, PixelBtnStyle::Parchment).clicked() {
                                        self.version_mgr_list = list_stored_versions(&mkey);
                                        self.mod_details_archived_cache = Some((mkey.clone(), self.version_mgr_list.len()));
                                        self.version_mgr_mod = Some((
                                            mkey.clone(),
                                            mod_entry.name.clone(),
                                            mod_entry.version.clone(),
                                            mod_entry.path.clone(),
                                        ));
                                    }
                                    let dep_lbl = if miss_cnt > 0 {
                                        format!("{} ({dep_cnt} · {miss_cnt}!)", crate::i18n::localize_str("依赖关系"))
                                    } else {
                                        format!("{} ({dep_cnt})", crate::i18n::localize_str("依赖关系"))
                                    };
                                    if pixel_chip_button(
                                        ui,
                                        &dep_lbl,
                                        if miss_cnt > 0 { PixelBtnStyle::Red } else { PixelBtnStyle::Parchment },
                                    ).clicked() {
                                        self.dep_board_mod_dir = Some(mod_entry.dir_name.clone());
                                    }
                                });
                            });
                            if !mod_entry.required_deps.is_empty() {
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(format!("{}:", crate::i18n::localize_str("依赖关系"))).size(11.5).color(INK_MUTED));
                                    for dep in &mod_entry.required_deps {
                                        let is_missing = mod_entry.missing_deps.iter().any(|md| md.eq_ignore_ascii_case(dep));
                                        pixel_badge(
                                            ui,
                                            dep,
                                            if is_missing { BERRY_SOFT } else { JUNIMO_SOFT },
                                            if is_missing { BERRY_LO } else { JUNIMO_LO },
                                        );
                                    }
                                });
                            }
                            if !mod_entry.translations.is_empty() {
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(crate::i18n::localize_str("已匹配汉化:").as_ref()).size(11.5).color(INK_MUTED));
                                    for tr in &mod_entry.translations {
                                        pixel_badge(ui, tr, JUNIMO_SOFT, JUNIMO_LO);
                                    }
                                });
                            }
                        });
                        ui.add_space(6.0);
                    }

                    if use_live_gmcm {
                        let g_idx = live_gmcm_idx.unwrap();
                        let m = &mut self.gmcm_mods[g_idx];
                        let mid = m.mod_id.clone();

                        // Group options into navigable sections, keeping only sections with interactive controls
                        struct GmcmSec {
                            title: String,
                            indices: Vec<usize>,
                            ctrl_count: usize,
                        }
                        let mut sections: Vec<GmcmSec> = Vec::new();
                        let mut cur_title = i18n::localize_str("常规设置").into_owned();
                        let mut cur_indices: Vec<usize> = Vec::new();
                        let mut cur_ctrls = 0usize;
                        for (idx, opt) in m.options.iter().enumerate() {
                            if opt.kind == "section" {
                                if cur_ctrls > 0 {
                                    sections.push(GmcmSec { title: cur_title, indices: std::mem::take(&mut cur_indices), ctrl_count: cur_ctrls });
                                    cur_ctrls = 0;
                                } else {
                                    cur_indices.clear();
                                }
                                let t = self.translator.get_or_request(&opt.name, auto_tr).to_string();
                                cur_title = if t.trim().is_empty() { i18n::localize_str("常规设置").into_owned() } else { t };
                            } else {
                                if matches!(opt.kind.as_str(), "bool" | "int" | "float" | "text" | "keybind") {
                                    cur_ctrls += 1;
                                }
                                cur_indices.push(idx);
                            }
                        }
                        if cur_ctrls > 0 {
                            sections.push(GmcmSec { title: cur_title, indices: cur_indices, ctrl_count: cur_ctrls });
                        }
                        let total_ctrls: usize = sections.iter().map(|sec| sec.ctrl_count).sum();
                        if self.mod_settings_section_idx > sections.len() {
                            self.mod_settings_section_idx = 0;
                        }

                        let render_option_row = |ui: &mut egui::Ui,
                                                 opt: &mut crate::gmcm::GmcmOption,
                                                 translator: &mut TranslateManager,
                                                 pending: &mut Vec<(String, String, Value)>| {
                            let opt_label = translator.get_or_request(&opt.name, auto_tr).to_string();
                            let tip = if opt.tooltip.is_empty() {
                                opt.name.clone()
                            } else {
                                format!("{}
{}", opt.name, opt.tooltip)
                            };
                            match opt.kind.as_str() {
                                "paragraph" => {
                                    ui.label(RichText::new(&opt_label).size(12.0).color(INK_MUTED));
                                    ui.add_space(2.0);
                                }
                                "bool" => {
                                    let mut cur = opt.value.as_ref().and_then(|v| v.as_bool()).unwrap_or(false);
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&opt_label).size(13.0).color(INK_PRIMARY)).on_hover_text(&tip);
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if toggle_switch(ui, cur).clicked() {
                                                cur = !cur;
                                                opt.value = Some(Value::Bool(cur));
                                                pending.push((mid.clone(), opt.field_id.clone(), Value::Bool(cur)));
                                            }
                                        });
                                    });
                                    ui.add_space(3.0);
                                }
                                "int" => {
                                    let mut cur = opt.value.as_ref().and_then(|v| v.as_i64()).unwrap_or(0);
                                    let min = opt.min.unwrap_or(-9999.0) as i64;
                                    let max = opt.max.unwrap_or(9999.0) as i64;
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&opt_label).size(13.0).color(INK_PRIMARY)).on_hover_text(&tip);
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            let ch = if opt.min.is_some() && opt.max.is_some() {
                                                ui.add(egui::Slider::new(&mut cur, min..=max)).changed()
                                            } else {
                                                ui.add(egui::DragValue::new(&mut cur)).changed()
                                            };
                                            if ch {
                                                opt.value = Some(Value::from(cur));
                                                pending.push((mid.clone(), opt.field_id.clone(), Value::from(cur)));
                                            }
                                        });
                                    });
                                    ui.add_space(3.0);
                                }
                                "float" => {
                                    let mut cur = opt.value.as_ref().and_then(|v| v.as_f64()).unwrap_or(0.0);
                                    let min = opt.min.unwrap_or(-999.0);
                                    let max = opt.max.unwrap_or(999.0);
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&opt_label).size(13.0).color(INK_PRIMARY)).on_hover_text(&tip);
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            let ch = if opt.min.is_some() && opt.max.is_some() {
                                                ui.add(egui::Slider::new(&mut cur, min..=max)).changed()
                                            } else {
                                                ui.add(egui::DragValue::new(&mut cur).speed(0.1)).changed()
                                            };
                                            if ch {
                                                if let Some(num) = serde_json::Number::from_f64(cur) {
                                                    opt.value = Some(Value::Number(num.clone()));
                                                    pending.push((mid.clone(), opt.field_id.clone(), Value::Number(num)));
                                                }
                                            }
                                        });
                                    });
                                    ui.add_space(3.0);
                                }
                                "text" | "keybind" => {
                                    let mut cur = opt.value.as_ref().and_then(|v| v.as_str()).unwrap_or("").to_string();
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(&opt_label).size(13.0).color(INK_PRIMARY)).on_hover_text(&tip);
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if let Some(allowed) = &opt.allowed_values {
                                                egui::ComboBox::from_id_salt(("m_gmcm", &mid, &opt.field_id))
                                                    .selected_text(&cur)
                                                    .show_ui(ui, |ui| {
                                                        for choice in allowed {
                                                            if ui.selectable_label(&cur == choice, choice).clicked() {
                                                                cur = choice.clone();
                                                                opt.value = Some(Value::String(cur.clone()));
                                                                pending.push((mid.clone(), opt.field_id.clone(), Value::String(cur.clone())));
                                                            }
                                                        }
                                                    });
                                            } else if ui.add(egui::TextEdit::singleline(&mut cur).desired_width(140.0)).lost_focus() {
                                                opt.value = Some(Value::String(cur.clone()));
                                                pending.push((mid.clone(), opt.field_id.clone(), Value::String(cur)));
                                            }
                                        });
                                    });
                                    ui.add_space(3.0);
                                }
                                _ => {}
                            }
                        };

                        if sections.len() >= 2 {
                            ui.horizontal_top(|ui| {
                                // Left clickable category sidebar
                                ui.vertical(|ui| {
                                    ui.set_width(178.0);
                                    egui::ScrollArea::vertical()
                                        .id_salt("modal_gmcm_sec_nav")
                                        .max_height(400.0)
                                        .show(ui, |ui| {
                                            let all_lbl = format!("{} ({total_ctrls})", i18n::localize_str("全部选项"));
                                            if pixel_button_sized(
                                                ui,
                                                &all_lbl,
                                                if self.mod_settings_section_idx == 0 { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                                Vec2::new(168.0, 28.0),
                                            ).clicked() {
                                                self.mod_settings_section_idx = 0;
                                            }
                                            ui.add_space(4.0);
                                            for (s_idx, sec) in sections.iter().enumerate() {
                                                let nav_idx = s_idx + 1;
                                                let lbl = format!("{} ({})", truncate_ellipsis(&sec.title, 11), sec.ctrl_count);
                                                if pixel_button_sized(
                                                    ui,
                                                    &lbl,
                                                    if self.mod_settings_section_idx == nav_idx { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                                    Vec2::new(168.0, 28.0),
                                                ).on_hover_text(&sec.title).clicked() {
                                                    self.mod_settings_section_idx = nav_idx;
                                                }
                                                ui.add_space(3.0);
                                            }
                                        });
                                });
                                ui.add_space(8.0);
                                // Right interactive controls pane
                                ui.vertical(|ui| {
                                    ui.set_width((modal_w - 220.0).max(340.0));
                                    egui::ScrollArea::vertical()
                                        .id_salt(("modal_gmcm_sc", self.mod_settings_section_idx))
                                        .max_height(400.0)
                                        .show(ui, |ui| {
                                            if self.mod_settings_section_idx == 0 {
                                                for sec in &sections {
                                                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                                        pixel_bold_label(ui, &sec.title, 14.0, WOOD_DARK);
                                                        ui.add_space(4.0);
                                                        for &opt_i in &sec.indices {
                                                            render_option_row(ui, &mut m.options[opt_i], &mut self.translator, &mut pending_gmcm_sets);
                                                        }
                                                    });
                                                    ui.add_space(6.0);
                                                }
                                            } else if let Some(sec) = sections.get(self.mod_settings_section_idx - 1) {
                                                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                                    pixel_bold_label(ui, &sec.title, 14.5, WOOD_DARK);
                                                    ui.add_space(6.0);
                                                    for &opt_i in &sec.indices {
                                                        render_option_row(ui, &mut m.options[opt_i], &mut self.translator, &mut pending_gmcm_sets);
                                                    }
                                                });
                                            }
                                        });
                                });
                            });
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("modal_gmcm_sc")
                                .max_height(410.0)
                                .show(ui, |ui| {
                                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                        for opt in &mut m.options {
                                            if opt.kind == "section" {
                                                let lbl = self.translator.get_or_request(&opt.name, auto_tr).to_string();
                                                ui.add_space(4.0);
                                                pixel_bold_label(ui, &lbl, 14.5, WOOD_DARK);
                                            } else {
                                                render_option_row(ui, opt, &mut self.translator, &mut pending_gmcm_sets);
                                            }
                                        }
                                    });
                                });
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if pixel_button(ui, "恢复默认设置", PixelBtnStyle::Red).clicked() {
                                reset_gmcm_id = Some(mid);
                            }
                            if self.mod_settings_cfg_val.is_some() {
                                if pixel_chip_button(ui, "切换 config.json 编辑", PixelBtnStyle::Parchment).clicked() {
                                    self.mod_settings_force_json = true;
                                }
                            }
                        });
                    } else if let Some(mut val) = self.mod_settings_cfg_val.clone() {
                        if live_gmcm_idx.is_some() && !has_interactive_gmcm {
                            stardew_card(ui, HONEY_SOFT, HONEY_GOLD, |ui| {
                                ui.label(
                                    RichText::new(i18n::localize_str("该 Mod 的游戏内 GMCM 菜单未暴露标准控件（可能使用自定义界面或伴生 MOD 待更新），已自动切换为 config.json 可视化编辑。").as_ref())
                                        .size(12.0)
                                        .color(WOOD_DARK),
                                );
                            });
                            ui.add_space(6.0);
                        }
                        egui::ScrollArea::vertical()
                            .id_salt("modal_cfg_sc")
                            .max_height(390.0)
                            .show(ui, |ui| {
                                render_json_visual_fields_translated(ui, &mut val, "", Some(&mut self.translator), auto_tr);
                            });
                        self.mod_settings_cfg_val = Some(val);
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if pixel_button(ui, "保存设置", PixelBtnStyle::Green).clicked() {
                                save_cfg_now = true;
                            }
                            if pixel_chip_button(ui, "代码视图编辑", PixelBtnStyle::Parchment).clicked() {
                                close_modal = true;
                                self.open_mod_in_editor(target_dir);
                            }
                            if live_gmcm_idx.is_some() && has_interactive_gmcm {
                                if pixel_chip_button(ui, "返回实时 GMCM", PixelBtnStyle::Gold).clicked() {
                                    self.mod_settings_force_json = false;
                                }
                            }
                        });
                    } else {
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            if live_gmcm_idx.is_some() && !has_interactive_gmcm {
                                pixel_bold_label(ui, "该 Mod 仅注册了标题或自定义界面，暂无可直接调控的标准选项", 13.5, INK_PRIMARY);
                                ui.add_space(4.0);
                                ui.label(RichText::new(i18n::localize_str("请确认已更新并重启新版伴生 MOD（支持同步 GMCM 全部页面），或在游戏内打开该 Mod 的原生配置界面。").as_ref()).size(12.0).color(INK_MUTED));
                                ui.add_space(6.0);
                                if pixel_chip_button(ui, "重新拉取 GMCM 选项", PixelBtnStyle::Gold).clicked() {
                                    self.companion.request_gmcm_mods();
                                }
                            } else {
                                ui.label(i18n::localize_str("该 Mod 暂无 config.json，且尚未在运行中的游戏注册设置选项。").as_ref());
                                ui.label(RichText::new(i18n::localize_str("提示：首次启动游戏后，支持配置的 Mod 会自动生成 config.json 或接入祝尼魔设置中心。").as_ref()).size(12.5).color(INK_MUTED));
                            }
                        });
                    }
                });
            });

        for (mid, fid, val) in pending_gmcm_sets {
            self.companion.set_gmcm_option(mid, fid, val);
        }
        if let Some(mid) = reset_gmcm_id {
            self.companion.reset_gmcm_mod(mid);
            self.set_status("已恢复该 Mod 默认参数", false);
        }
        if save_cfg_now {
            if let (Some(p), Some(v)) = (&self.mod_settings_cfg_path, &self.mod_settings_cfg_val) {
                match save_mod_config_json(p, v) {
                    Ok(_) => self.set_status("Mod 设置已保存写入 config.json", false),
                    Err(e) => self.set_status(e, true),
                }
            }
        }
        if close_modal {
            self.mod_settings_dir = None;
        }
    }

    fn open_mod_in_editor(&mut self, dir_name: &str) {
        self.selected_mod_for_editor = Some(dir_name.to_string());
        self.show_advanced_editor = true;
        if let Some(m) = self.mods.iter().find(|m| m.dir_name == dir_name) {
            if let Some((path, val)) = load_mod_config_json(&m.path) {
                self.mod_config_path = Some(path);
                self.mod_config_val = Some(val);
                self.editor_tab = EditorSubTab::ModConfig;
            } else {
                self.mod_config_path = None;
                self.mod_config_val = None;
                self.editor_tab = EditorSubTab::CodeFiles;
            }
            self.selected_code_file = None;
            self.code_file_content.clear();
        }
        self.view = ActiveView::Editor;
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if self.show_onboarding || self.tour.is_some() {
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

impl eframe::App for JunimoApp {
    /// Fixes macOS window-resize white-flash bug by clearing framebuffer directly to warm desk wood!
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        DESK_BG.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tour_anchors.clear();
        self.poll_background_tasks(ctx);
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
        self.poll_theme_bridge(ctx);
        self.handle_shortcuts(ctx);

        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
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
                        let active_prof = self.profiles.active().name.clone();
                        ui.vertical_centered(|ui| {
                            pixel_badge(ui, &format!("方案: {active_prof}"), WOOD_SHADOW, PARCHMENT_HI);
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
                                                self.config.enable_debug_mode,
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
                paint_desk_pattern(ui);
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

        self.render_auto_update_modal(ctx);
        self.render_lang_modal(ctx);
        self.render_alert_detail_modal(ctx);
        self.render_dep_board_modal(ctx);
        self.render_bg_tasks_modal(ctx);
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
                                            egui::Id::new(("save_card_pick", &card.save_folder)),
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
                self.selected_save_for_god = Some(card.save_folder.clone());
                match load_save_god_fields(&card.saves_root, &card.save_folder) {
                    Ok(fields) => self.god_fields = Some(fields),
                    Err(err) => self.set_status(err, true),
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

    /// Compressed, high-density-content MOD Library with Grid/List mode, Nexus thumbnails, categories,
    /// merged Chinese translations, custom search box, square "查更新" & "添加" buttons, and inline flowchart chain!
    fn render_mods_view(&mut self, ui: &mut egui::Ui) {
        if let Some((_, armed_at)) = &self.confirm_delete {
            if armed_at.elapsed() >= Duration::from_secs(5) {
                self.confirm_delete = None;
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(400));
            }
        }
        let conflict_mod_names: std::collections::HashSet<&str> = self
            .conflicts
            .iter()
            .flat_map(|c| [c.mod_a.as_str(), c.mod_b.as_str()])
            .collect();
        let mut issue_mod_dirs: std::collections::HashSet<String> = std::collections::HashSet::new();

        let (mut total, mut enabled_cnt, mut upd_cnt) = (0usize, 0usize, 0usize);
        for m in &self.mods {
            if is_smapi_builtin_mod(m) {
                continue;
            }
            if m.category != ModCategory::Framework && !m.is_unmatched_translation {
                total += 1;
                if m.enabled {
                    enabled_cnt += 1;
                }
            }
            if !m.missing_deps.is_empty()
                || conflict_mod_names.contains(m.name.as_str())
                || self.compat_db.lookup_any(&m.unique_ids).is_some()
            {
                issue_mod_dirs.insert(m.dir_name.clone());
            }
            if self.available_updates.contains_key(&m.dir_name) {
                upd_cnt += 1;
            }
        }
        let issue_cnt = issue_mod_dirs.len();

        let _gap = 8.0;

        // ROW 1: Unified Page Header Banner (1:1 identical title style across all views!)
        let mut do_check_upd = false;
        let mut do_open_add = false;
        page_header_banner(
            ui,
            PixelIcon::Chest,
            "MOD 库",
            "磁贴管理 · 多语言合并 · 依赖检查",
            |ui| {
                if pixel_button(ui, "+ 添加 Mod", PixelBtnStyle::Green).clicked() {
                    do_open_add = true;
                }
                if pixel_button(ui, "后台查更新", PixelBtnStyle::Gold).clicked() {
                    do_check_upd = true;
                }
            },
        );
        if do_check_upd {
            self.start_silent_batch_update_check();
            self.start_compat_db_sync();
            self.register_bg_task("update_check", "后台批量检查 Mod 更新".into(), "正在并发查询 Nexus 最新版本…".into());
            self.set_status("正在后台静默查更新并同步兼容性库…", false);
        }
        if do_open_add {
            self.open_add_mod_entry();
        }

        // Integrated Sub-Tab Switcher: MOD Library & MOD Presets merged cleanly!
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if pixel_chip_button(
                ui,
                &format!("MOD 列表 ({total})"),
                if self.mods_sub_tab == 0 { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
            )
            .clicked()
            {
                self.mods_sub_tab = 0;
            }
            if pixel_chip_button(
                ui,
                &format!("MOD 预设方案 ({})", self.preset_store.presets.len()),
                if self.mods_sub_tab == 1 { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
            )
            .clicked()
            {
                self.mods_sub_tab = 1;
            }
            if pixel_chip_button(
                ui,
                "多语言校验 (I18N)",
                if self.mods_sub_tab == 2 { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
            )
            .clicked()
            {
                self.mods_sub_tab = 2;
                if !self.i18n_audit_scanned {
                    self.start_i18n_audit_scan();
                }
            }
            let bisect_lbl = if let Some(s) = &self.bisect_session {
                format!("二分排错 (第{}轮)", s.round)
            } else {
                "二分排错向导".to_string()
            };
            let bisect_btn_style = if self.mods_sub_tab == 3 {
                PixelBtnStyle::Green
            } else if self.bisect_session.is_some() {
                PixelBtnStyle::Red
            } else {
                PixelBtnStyle::Parchment
            };
            if pixel_chip_button(ui, &bisect_lbl, bisect_btn_style).clicked() {
                self.mods_sub_tab = 3;
            }
            if pixel_chip_button(
                ui,
                &format!("N 网合集 ({})", self.collections.sessions.len()),
                if self.mods_sub_tab == 4 { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
            )
            .clicked()
            {
                self.mods_sub_tab = 4;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let running_cnt = self.bg_tasks.iter().filter(|t| t.status == BgTaskStatus::Running).count();
                let task_lbl = if running_cnt > 0 {
                    format!("后台任务 ({running_cnt})")
                } else {
                    "后台任务".to_string()
                };
                if pixel_chip_button(
                    ui,
                    &task_lbl,
                    if running_cnt > 0 { PixelBtnStyle::Green } else { PixelBtnStyle::Gold },
                )
                .clicked()
                {
                    self.show_bg_tasks_modal = true;
                }
                if pixel_chip_button(ui, "刷新目录", PixelBtnStyle::Parchment).clicked() {
                    self.reload_mods();
                    if self.library_dir.is_dir() {
                        self.mods_dir_fingerprint = crate::mods::compute_mods_dir_fingerprint(&self.library_dir);
                    }
                    self.set_status("已手动刷新 MOD 目录并重新校验前置依赖", false);
                }
            });
        });
        ui.add_space(6.0);
        if self.mods_sub_tab == 1 {
            self.render_presets_view(ui);
            return;
        }
        if self.mods_sub_tab == 2 {
            self.render_i18n_audit_subview(ui);
            return;
        }
        if self.mods_sub_tab == 3 {
            self.render_bisect_subview(ui);
            return;
        }
        if self.mods_sub_tab == 4 {
            self.render_collections_subview(ui);
            return;
        }
        if let Some(sess) = self.bisect_session.clone() {
            let mut jump_bisect = false;
            let mut abort_bisect = false;
            stardew_card(ui, HONEY_SOFT, BERRY_WARN, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_badge(ui, "二分排错进行中", BERRY_WARN, Color32::WHITE);
                    ui.label(
                        RichText::new(format!(
                            "第 {} 轮 · 剩余嫌疑 {} 个 Mod（原始配置已安全备份）",
                            sess.round,
                            sess.suspects.len()
                        ))
                        .size(12.0)
                        .strong()
                        .color(INK_PRIMARY),
                    );
                    if pixel_chip_button(ui, "回到二分向导", PixelBtnStyle::Green).clicked() {
                        jump_bisect = true;
                    }
                    if pixel_chip_button(ui, "中止并恢复原配置", PixelBtnStyle::Parchment).clicked() {
                        abort_bisect = true;
                    }
                });
            });
            ui.add_space(6.0);
            if jump_bisect {
                self.mods_sub_tab = 3;
                return;
            }
            if abort_bisect {
                self.finish_bisect_and_restore(None);
            }
        }

        // Protected Collection Read-Only Profile Banner + One-Click Clone
        if self.profiles.is_active_protected() {
            let active_name = self.profiles.active().name.clone();
            let active_id = self.profiles.active_profile_id.clone();
            let mut do_clone = false;
            stardew_card(ui, HONEY_SOFT, GOLD_COIN, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_badge(ui, "受保护只读配置", GOLD_COIN, WOOD_OUTLINE);
                    ui.label(
                        RichText::new(format!(
                            "当前处于合集受保护配置「{active_name}」，已锁定防误改，方便后续无痛跟随合集作者更新。"
                        ))
                        .size(12.5)
                        .color(INK_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pixel_chip_button(ui, "一键克隆为自由配置", PixelBtnStyle::Green).clicked() {
                            do_clone = true;
                        }
                    });
                });
            });
            ui.add_space(6.0);
            if do_clone {
                if self.profiles.clone_profile(&active_id, None).is_some() {
                    self.reload_mods();
                    self.set_status("已一键克隆出自由可编辑配置，现在可以随意增删个人 Mod！", false);
                }
            }
        }

        self.render_view_first_time_guide(ui, "mods", !self.mods.is_empty());

        // Single collapsible 「健康预警条」 merging missing deps, SMAPI compat warnings, and mod conflicts
        let mut missing_map: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        if issue_cnt > 0 {
            for m in &self.mods {
                for dep in &m.missing_deps {
                    *missing_map.entry(dep.clone()).or_insert(0) += 1;
                }
            }
        }
        let compat_flagged: usize = self
            .mods
            .iter()
            .filter(|m| self.compat_db.lookup_any(&m.unique_ids).is_some())
            .count();
        let conflict_cnt = self.conflicts.len();
        let health_issue_types = usize::from(!missing_map.is_empty())
            + usize::from(compat_flagged > 0)
            + usize::from(conflict_cnt > 0);
        if health_issue_types > 0 {
            let mut dep_to_install: Option<String> = None;
            let mut open_conflict_gal = false;
            stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_badge(ui, "健康预警", BERRY_WARN, Color32::WHITE);
                    let mut parts: Vec<String> = Vec::new();
                    if !missing_map.is_empty() {
                        parts.push(format!("缺前置 {} 项", missing_map.len()));
                    }
                    if compat_flagged > 0 {
                        parts.push(format!("兼容性预警 {compat_flagged} 个"));
                    }
                    if conflict_cnt > 0 {
                        parts.push(format!("Mod 冲突 {conflict_cnt} 处"));
                    }
                    ui.label(RichText::new(parts.join(" · ")).size(12.0).strong().color(INK_PRIMARY));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let toggle_lbl = if self.mods_health_alerts_expanded { "收起详情 ▴" } else { "展开详情 ▾" };
                        if pixel_chip_button(ui, toggle_lbl, PixelBtnStyle::Parchment).clicked() {
                            self.mods_health_alerts_expanded = !self.mods_health_alerts_expanded;
                        }
                        if conflict_cnt > 0 && pixel_chip_button(ui, "冲突画廊", PixelBtnStyle::Red).clicked() {
                            open_conflict_gal = true;
                        }
                    });
                });
                if self.mods_health_alerts_expanded {
                    ui.add_space(6.0);
                    if !missing_map.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            pixel_badge(ui, "缺失前置", BERRY_WARN, Color32::WHITE);
                            for (dep_id, cnt) in missing_map.iter().take(6) {
                                ui.label(RichText::new(format!("{dep_id} (影响 {cnt} 个)")).size(12.0).color(INK_PRIMARY));
                                if pixel_chip_button(ui, "一键安装", PixelBtnStyle::Green).clicked() {
                                    dep_to_install = Some(dep_id.clone());
                                }
                            }
                        });
                    }
                    if compat_flagged > 0 {
                        ui.horizontal_wrapped(|ui| {
                            pixel_badge(ui, "兼容性", WOOD_DARK, Color32::WHITE);
                            ui.label(
                                RichText::new(format!(
                                    "{compat_flagged} 个 Mod 被标记为「已失效 / 已废弃 / 需非官方更新」，已在卡片标出。"
                                ))
                                .size(12.0)
                                .color(INK_PRIMARY),
                            );
                        });
                    }
                    if conflict_cnt > 0 {
                        ui.horizontal_wrapped(|ui| {
                            pixel_badge(ui, "排斥冲突", BERRY_WARN, Color32::WHITE);
                            ui.label(
                                RichText::new(format!(
                                    "检测到 {conflict_cnt} 处冲突（{} ⇄ {}）",
                                    self.conflicts[0].mod_a, self.conflicts[0].mod_b
                                ))
                                .size(12.0)
                                .color(BERRY_LO),
                            );
                        });
                    }
                }
            });
            ui.add_space(6.0);
            if let Some(dep_id) = dep_to_install {
                self.install_or_open_missing_dep(&dep_id);
            }
            if open_conflict_gal {
                self.open_conflict_gallery(0, ui.ctx());
            }
        }

        // ROW 2: Category Chips + Custom Search Box + View Toggle + Library/Profile Drawer in ONE clean row!
        ui.horizontal_wrapped(|ui| {
            let all_sel = self.category_filter.is_none();
            if pixel_chip_button(ui, "全部", if all_sel { PixelBtnStyle::Wood } else { PixelBtnStyle::Parchment }).clicked() {
                self.category_filter = None;
            }
            for cat in [
                ModCategory::Expansion,
                ModCategory::Visual,
                ModCategory::Utility,
                ModCategory::Other,
            ] {
                let sel = self.category_filter == Some(cat);
                if pixel_chip_button(ui, cat.label(), if sel { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment }).clicked() {
                    self.category_filter = Some(cat);
                }
            }
            pixel_search_box(ui, &mut self.search, "搜索 Mod / 作者…", 185.0);
            if pixel_chip_button(ui, if self.grid_mode { "列表视图" } else { "磁贴视图" }, PixelBtnStyle::Parchment).clicked() {
                self.grid_mode = !self.grid_mode;
            }
            if pixel_chip_button(ui, if self.show_lib_profile_drawer { "收起方案 ▴" } else { "库与方案 ▾" }, PixelBtnStyle::Parchment).clicked() {
                self.show_lib_profile_drawer = !self.show_lib_profile_drawer;
            }
            if upd_cnt > 0 && pixel_chip_button(ui, "批量更新", PixelBtnStyle::Green).clicked() {
                self.start_batch_auto_update();
            }
            if !self.conflicts.is_empty()
                && pixel_chip_button(
                    ui,
                    &format!("可视化冲突画廊 ({})", self.conflicts.len()),
                    PixelBtnStyle::Red,
                )
                .clicked()
            {
                self.open_conflict_gallery(0, ui.ctx());
            }
        });

        // Hidden-by-default Library & Profile Switcher Drawer
        let mut need_reload = false;
        if self.show_lib_profile_drawer {
            ui.add_space(6.0);
            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(i18n::localize_str("文档库:").as_ref());
                    let cur_lib = self
                        .config
                        .libraries
                        .iter()
                        .find(|l| Some(&l.id) == self.config.active_library_id.as_ref())
                        .map(|l| l.name.clone())
                        .unwrap_or_else(|| "默认库".into());
                    egui::ComboBox::from_id_salt("lib_sel")
                        .selected_text(cur_lib)
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            let cur_id = self.config.active_library_id.clone();
                            for l in self.config.libraries.clone() {
                                if ui.selectable_label(cur_id.as_deref() == Some(&l.id), &l.name).clicked() {
                                    self.config.active_library_id = Some(l.id);
                                    self.config.save();
                                    need_reload = true;
                                }
                            }
                        });
                    if pixel_chip_button(ui, "+ 库", PixelBtnStyle::Parchment).clicked() {
                        self.add_library_dialog();
                    }

                    ui.label(i18n::localize_str("隔离方案:").as_ref());
                    let cur_prof = self.profiles.active().name.clone();
                    egui::ComboBox::from_id_salt("prof_sel")
                        .selected_text(cur_prof)
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            let active_id = self.profiles.active_profile_id.clone();
                            for p in self.profiles.profiles.clone() {
                                if ui.selectable_label(active_id == p.id, &p.name).clicked() {
                                    self.maybe_backup_on_action("切换方案前");
                                    self.profiles.active_profile_id = p.id;
                                    self.profiles.save();
                                    need_reload = true;
                                }
                            }
                        });
                    if pixel_chip_button(ui, "+ 新方案", PixelBtnStyle::Parchment).clicked() {
                        self.show_new_profile_bar = !self.show_new_profile_bar;
                    }
                    if pixel_chip_button(ui, "一键克隆", PixelBtnStyle::Gold).clicked() {
                        let aid = self.profiles.active_profile_id.clone();
                        if self.profiles.clone_profile(&aid, None).is_some() {
                            need_reload = true;
                            self.set_status("已一键克隆当前配置为自由可编辑方案", false);
                        }
                    }
                    if !self.profiles.is_active_protected() {
                        if pixel_chip_button(ui, "全开", PixelBtnStyle::Green).clicked() {
                            self.profiles.active_mut().enabled_mods =
                                self.mods.iter().map(|m| m.dir_name.clone()).collect();
                            self.profiles.save();
                            need_reload = true;
                        }
                        if pixel_chip_button(ui, "全关", PixelBtnStyle::Parchment).clicked() {
                            let prev = self.profiles.active().enabled_mods.clone();
                            if !prev.is_empty() {
                                let prof_id = self.profiles.active_profile_id.clone();
                                self.disable_all_undo = Some((prof_id, prev, Instant::now()));
                                self.profiles.active_mut().enabled_mods.clear();
                                self.profiles.save();
                                need_reload = true;
                                self.set_status("已关闭当前方案全部 Mod（10 秒内可撤销）", false);
                            }
                        }
                    }
                });

                if self.show_new_profile_bar {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            Vec2::new(190.0, 26.0),
                            egui::TextEdit::singleline(&mut self.new_profile_name).hint_text(i18n::localize_str("新方案名称").as_ref()),
                        );
                        pixel_checkbox(ui, &mut self.new_profile_copy_current, "复制当前启用项");
                        if pixel_chip_button(ui, "创建", PixelBtnStyle::Green).clicked()
                            && !self.new_profile_name.trim().is_empty()
                        {
                            let n = self.new_profile_name.trim().to_string();
                            self.new_profile_name.clear();
                            self.show_new_profile_bar = false;
                            self.profiles.create_profile(n, self.new_profile_save.take(), self.new_profile_copy_current);
                            need_reload = true;
                        }
                    });
                }
            });
        }
        if need_reload {
            self.reload_mods();
        }

        if let Some((prof_id, prev_mods, at)) = self.disable_all_undo.clone() {
            let elapsed = at.elapsed().as_secs_f32();
            if elapsed >= 10.0 {
                self.disable_all_undo = None;
            } else {
                let remain = (10.0 - elapsed).ceil() as u32;
                ui.ctx().request_repaint_after(Duration::from_millis(250));
                ui.add_space(6.0);
                let mut do_undo = false;
                let mut do_dismiss = false;
                stardew_card(ui, HONEY_SOFT, GOLD_COIN, |ui| {
                    ui.horizontal(|ui| {
                        pixel_badge(ui, &format!("{remain}s"), GOLD_COIN, INK_PRIMARY);
                        ui.label(
                            RichText::new(format!(
                                "{} ({})",
                                i18n::localize_str("已清空当前方案启用列表，误点可立即恢复"),
                                prev_mods.len()
                            ))
                            .size(12.5)
                            .color(INK_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                do_dismiss = true;
                            }
                            let undo_lbl = format!("{} ({})", i18n::localize_str("撤销全关"), prev_mods.len());
                            if pixel_chip_button(ui, &undo_lbl, PixelBtnStyle::Green).clicked() {
                                do_undo = true;
                            }
                        });
                    });
                });
                if do_undo {
                    if let Some(p) = self.profiles.profiles.iter_mut().find(|p| p.id == prof_id) {
                        p.enabled_mods = prev_mods;
                        self.profiles.save();
                        self.reload_mods();
                        self.set_status("已撤销全关并恢复先前的 Mod 启用状态", false);
                    }
                    self.disable_all_undo = None;
                } else if do_dismiss {
                    self.disable_all_undo = None;
                }
            }
        }

        ui.add_space(5.0);

        // Compact stat filter capsules (replaces 4 tall KPI cards to maximize first-screen list height)
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
            if pixel_chip_button(
                ui,
                &format!("全部 {total}"),
                if self.filter == FilterTab::All { PixelBtnStyle::Wood } else { PixelBtnStyle::Parchment },
            )
            .clicked()
            {
                self.filter = FilterTab::All;
            }
            if pixel_chip_button(
                ui,
                &format!("已开启 {enabled_cnt}"),
                if self.filter == FilterTab::Enabled { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
            )
            .clicked()
            {
                self.filter = FilterTab::Enabled;
            }
            if pixel_chip_button(
                ui,
                &format!("异常/冲突 {issue_cnt}"),
                if self.filter == FilterTab::Issues {
                    PixelBtnStyle::Red
                } else if issue_cnt > 0 {
                    PixelBtnStyle::Gold
                } else {
                    PixelBtnStyle::Parchment
                },
            )
            .clicked()
            {
                self.filter = FilterTab::Issues;
            }
            if pixel_chip_button(
                ui,
                &format!("可更新 {upd_cnt}"),
                if self.filter == FilterTab::Updatable {
                    PixelBtnStyle::Gold
                } else {
                    PixelBtnStyle::Parchment
                },
            )
            .clicked()
            {
                self.filter = FilterTab::Updatable;
            }
            ui.add_space(8.0);
            ui.label(RichText::new(i18n::localize_str("排序:").as_ref()).size(12.0).color(INK_MUTED));
            for mode in [ModSortMode::NameAsc, ModSortMode::RecentModified, ModSortMode::EnabledFirst] {
                if pixel_chip_button(
                    ui,
                    mode.label(),
                    if self.mod_sort == mode { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                {
                    self.mod_sort = mode;
                }
            }
        });

        ui.add_space(6.0);

        // Structured Category & Tag Filter Panel (cleanly separated from Management & Multi-Select controls)
        stardew_card(ui, PARCHMENT_INPUT, WOOD_BORDER, |ui| {
            // Row 1: Custom Categories on the left, Management / Multi-Select actions pinned to the right
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if !self.mod_org.custom_categories.is_empty() {
                    pixel_badge(ui, &onboarding::t("分类", "Categories"), WOOD_DARK, PARCHMENT_HI);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                        let cats = self.mod_org.custom_categories.clone();
                        for cat in cats {
                            let active = self.custom_cat_filter.as_deref() == Some(cat.as_str());
                            let disp_cat = crate::mod_org::display_category(&cat);
                            if pixel_chip_button(
                                ui,
                                &disp_cat,
                                if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                            )
                            .clicked()
                            {
                                self.custom_cat_filter = if active { None } else { Some(cat) };
                            }
                        }
                    });
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if pixel_chip_button(
                        ui,
                        if self.multi_select_mode { "退出多选" } else { "多选" },
                        if self.multi_select_mode { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.multi_select_mode = !self.multi_select_mode;
                        if !self.multi_select_mode {
                            self.selected_mod_dirs.clear();
                        }
                    }
                    if pixel_chip_button(ui, "管理标签与分类", PixelBtnStyle::Gold).clicked() {
                        self.show_tag_manager_modal = true;
                    }
                    if self.waiting_for_nxm_before_next_batch && !self.batch_update_queue.is_empty() {
                        let lbl = format!("{} ({})", crate::i18n::localize_str("打开下一个"), self.batch_update_queue.len());
                        if pixel_chip_button(ui, &lbl, PixelBtnStyle::Green).clicked() {
                            self.waiting_for_nxm_before_next_batch = false;
                            self.pump_batch_update_queue();
                        }
                    }
                });
            });

            // Row 2: Dedicated Tag Row (only shown when the user has created tags)
            if !self.mod_org.tags.is_empty() {
                ui.add_space(5.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(6.0, 4.0);
                    pixel_badge(ui, &onboarding::t("标签", "Tags"), HONEY_SOFT, WOOD_DARK);
                    let mut next_tag: Option<Option<String>> = None;
                    for tag in &self.mod_org.tags {
                        let active = self.tag_filter.as_deref() == Some(tag.id.as_str());
                        let bg = Color32::from_rgb(tag.color[0], tag.color[1], tag.color[2]);
                        let lbl: std::borrow::Cow<'_, str> = if active {
                            std::borrow::Cow::Owned(format!("✓ {}", tag.name))
                        } else {
                            std::borrow::Cow::Borrowed(tag.name.as_str())
                        };
                        let resp = pixel_badge(
                            ui,
                            &lbl,
                            if active { bg } else { bg.gamma_multiply(0.85) },
                            Color32::WHITE,
                        )
                        .interact(egui::Sense::click())
                        .on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            next_tag = Some(if active { None } else { Some(tag.id.clone()) });
                        }
                    }
                    if let Some(nt) = next_tag {
                        self.tag_filter = nt;
                    }
                });
            }
        });
        ui.add_space(6.0);

        // Filtered Indices: Main Gameplay / Functional / CP Visual Mods (hiding SMAPI built-ins & separating System Frameworks)
        let query = self.search.trim().to_lowercase();
        let filtered: Vec<usize> = self
            .mods
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                if is_smapi_builtin_mod(m) || m.category == ModCategory::Framework {
                    return false;
                }
                let tab_ok = match self.filter {
                    FilterTab::All => true,
                    FilterTab::Enabled => m.enabled,
                    FilterTab::Issues => issue_mod_dirs.contains(&m.dir_name),
                    FilterTab::Updatable => self.available_updates.contains_key(&m.dir_name),
                };
                let cat_ok = self.category_filter.map(|c| m.category == c).unwrap_or(true);
                let mkey = m.unique_ids.first().map(|s| s.as_str()).unwrap_or(&m.dir_name);
                let meta = self.mod_org.get_meta(mkey);
                let custom_cat_ok = match &self.custom_cat_filter {
                    None => true,
                    Some(cf) => meta.and_then(|x| x.custom_category.as_deref()) == Some(cf.as_str()),
                };
                let tag_ok = match &self.tag_filter {
                    None => true,
                    Some(tf) => meta.map(|x| x.tags.iter().any(|t| t == tf)).unwrap_or(false),
                };
                let q_ok = query.is_empty() || m.search_haystack.contains(&query);
                tab_ok && cat_ok && custom_cat_ok && tag_ok && q_ok
            })
            .map(|(i, _)| i)
            .collect();
        let mut filtered = filtered;
        match self.mod_sort {
            ModSortMode::NameAsc => {
                filtered.sort_by(|&a, &b| {
                    self.mods[a]
                        .name
                        .to_lowercase()
                        .cmp(&self.mods[b].name.to_lowercase())
                });
            }
            ModSortMode::RecentModified => {
                filtered.sort_by(|&a, &b| {
                    self.mods[b]
                        .modified_unix
                        .cmp(&self.mods[a].modified_unix)
                        .then_with(|| self.mods[a].name.to_lowercase().cmp(&self.mods[b].name.to_lowercase()))
                });
            }
            ModSortMode::EnabledFirst => {
                filtered.sort_by(|&a, &b| {
                    self.mods[b]
                        .enabled
                        .cmp(&self.mods[a].enabled)
                        .then_with(|| self.mods[a].name.to_lowercase().cmp(&self.mods[b].name.to_lowercase()))
                });
            }
        }

        // System / Core Framework Mods (placed in discreet bottom collapsible area)
        let framework_indices: Vec<usize> = self
            .mods
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                !is_smapi_builtin_mod(m)
                    && m.category == ModCategory::Framework
                    && (self.filter != FilterTab::Issues || issue_mod_dirs.contains(&m.dir_name))
                    && (query.is_empty() || m.search_haystack.contains(&query))
            })
            .map(|(i, _)| i)
            .collect();

        let mut action_toggle: Option<usize> = None;
        let mut action_delete: Option<usize> = None;
        let mut action_update: Option<(String, Option<u64>)> = None;
        let mut action_skin: Option<(String, PathBuf)> = None;
        let mut action_mod_settings: Option<String> = None;
        let mut action_edit_org: Option<(String, String)> = None;
        let mut chain_enable_dir: Option<String> = None;
        let mut chain_install_dep: Option<(String, Option<u64>)> = None;

        if self.multi_select_mode {
            let mut batch_enable = false;
            let mut batch_disable = false;
            let mut batch_delete = false;
            stardew_card(ui, HONEY_SOFT, JUNIMO_GREEN, |ui| {
                ui.horizontal(|ui| {
                    let sel_cnt = self.selected_mod_dirs.len();
                    pixel_badge(ui, &format!("已选 {sel_cnt} 个 Mod"), JUNIMO_SOFT, JUNIMO_LO);
                    if pixel_chip_button(ui, "全选", PixelBtnStyle::Parchment).clicked() {
                        for &i in &filtered {
                            self.selected_mod_dirs.insert(self.mods[i].dir_name.clone());
                        }
                    }
                    if pixel_chip_button(ui, "取消全选", PixelBtnStyle::Parchment).clicked() {
                        self.selected_mod_dirs.clear();
                    }
                    if sel_cnt > 0 {
                        if pixel_chip_button(ui, "批量启用", PixelBtnStyle::Green).clicked() {
                            batch_enable = true;
                        }
                        if pixel_chip_button(ui, "批量禁用", PixelBtnStyle::Gold).clicked() {
                            batch_disable = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "批量删除", PixelBtnStyle::Red).clicked() {
                                batch_delete = true;
                            }
                        });
                    }
                });
            });
            ui.add_space(6.0);
            if batch_enable || batch_disable {
                if self.profiles.is_active_protected() {
                    self.set_status(
                        "当前为受保护的合集专属方案，请先点击「一键克隆为自定义方案」后再批量修改",
                        true,
                    );
                } else {
                    let dirs: Vec<String> = self.selected_mod_dirs.iter().cloned().collect();
                    for d in &dirs {
                        self.profiles.set_enabled_in_active(d, batch_enable);
                    }
                    self.reload_mods();
                    self.set_status(
                        format!(
                            "{} {} 个 Mod",
                            if batch_enable { crate::i18n::localize_str("批量启用") } else { crate::i18n::localize_str("批量禁用") },
                            dirs.len()
                        ),
                        false,
                    );
                }
            } else if batch_delete {
                let targets: Vec<(String, String)> = self
                    .selected_mod_dirs
                    .iter()
                    .filter_map(|d| {
                        self.mods
                            .iter()
                            .find(|x| &x.dir_name == d)
                            .map(|m| (m.dir_name.clone(), m.name.clone()))
                    })
                    .collect();
                if !targets.is_empty() {
                    self.pending_batch_delete = Some((targets, false));
                }
            }
        }

        let total_filtered = filtered.len();
        egui::ScrollArea::vertical()
            .id_salt("mods_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if filtered.is_empty() && framework_indices.is_empty() {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(crate::i18n::localize_str("暂无匹配 Mod，点击右上角「添加」或直接拖入文件").as_ref()).color(INK_MUTED));
                    });
                    return;
                }
                if filtered.is_empty() && !framework_indices.is_empty() {
                    self.show_framework_drawer = true;
                }

                // High-performance viewport culling for large Collections (500–2000+ mods stay locked at 60fps!)
                let clip_min_y = ui.clip_rect().top() - 320.0;
                let clip_max_y = ui.clip_rect().bottom() + 320.0;

                if self.grid_mode {
                    // Strict Windows-Metro Tile Grid: flush 100% width, identical tile_h per row, zero overflow!
                    let avail_w = ui.available_width().max(480.0);
                    let tgap = 8.0;
                    let cols: usize = if avail_w >= 860.0 { 3 } else { 2 };
                    let tile_w = (avail_w - tgap * (cols as f32 - 1.0)) / cols as f32;
                    let orig_col = Color32::from_rgb(138, 96, 56);

                    for row_chunk in filtered.chunks(cols) {
                        let any_thumb_in_row = row_chunk
                            .iter()
                            .any(|&i| self.mods[i].nexus_id.and_then(|id| self.thumb_textures.get(&id)).is_some());
                        let any_tags_in_row = row_chunk.iter().any(|&i| {
                            let mk = self.mods[i].unique_ids.first().cloned().unwrap_or_else(|| self.mods[i].dir_name.clone());
                            self.mod_org.get_meta(&mk).map(|um| um.custom_category.is_some() || !um.tags.is_empty()).unwrap_or(false)
                        });
                        let est_row_h = (if any_thumb_in_row { 226.0 } else { 150.0 }) + if any_tags_in_row { 22.0 } else { 0.0 };
                        let row_has_expanded = row_chunk.iter().any(|&i| {
                            self.expanded_chain_dir.as_deref() == Some(self.mods[i].dir_name.as_str())
                        });
                        let cur_y = ui.cursor().top();
                        if !row_has_expanded && total_filtered > 45 && (cur_y + est_row_h < clip_min_y || cur_y > clip_max_y) {
                            ui.allocate_space(Vec2::new(avail_w, est_row_h + tgap));
                            continue;
                        }
                        let tile_h = est_row_h;

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = tgap;
                            for &idx in row_chunk {
                                let m = &self.mods[idx];
                                if let Some(nid) = m.nexus_id {
                                    if !self.thumb_textures.contains_key(&nid) {
                                        self.thumb_mgr.request(nid, &self.config.nexus_api_key);
                                    }
                                }
                                let has_upd = self.available_updates.contains_key(&m.dir_name);
                                let cat_color = category_color(m.category);
                                let fill = if m.enabled { PARCHMENT_INPUT } else { Color32::from_rgb(220, 206, 182) };
                                let is_card_sel = self.multi_select_mode && self.selected_mod_dirs.contains(&m.dir_name);
                                let (disp_name, orig_name) = self.translator.get_pair(&m.name, self.config.auto_translate_zh);

                                let card_clicked = metro_tile_interactive(
                                    ui,
                                    egui::Id::new(("mod_grid_card", &m.dir_name)),
                                    tile_w,
                                    tile_h,
                                    fill,
                                    is_card_sel,
                                    Some(cat_color),
                                    |ui| {
                                    // Optional Nexus Cover Art Banner
                                    if let Some(tex) = m.nexus_id.and_then(|id| self.thumb_textures.get(&id)) {
                                        let img_w = ui.available_width();
                                        ui.image((tex.id(), Vec2::new(img_w, 72.0)));
                                        ui.add_space(4.0);
                                    }

                                    let mkey_top = m
                                        .unique_ids
                                        .first()
                                        .cloned()
                                        .unwrap_or_else(|| m.dir_name.clone());
                                    // Zone 1: Multi-select / Toggle + Category + Status Badges + top-right compact Tag button
                                    ui.horizontal(|ui| {
                                        if self.multi_select_mode {
                                            let mut is_sel = self.selected_mod_dirs.contains(&m.dir_name);
                                            if pixel_checkbox(ui, &mut is_sel, "").clicked() {
                                                if is_sel {
                                                    self.selected_mod_dirs.insert(m.dir_name.clone());
                                                } else {
                                                    self.selected_mod_dirs.remove(&m.dir_name);
                                                }
                                            }
                                        } else if toggle_switch(ui, m.enabled).clicked() {
                                            action_toggle = Some(idx);
                                        }
                                        pixel_badge(ui, m.category.label(), cat_color, Color32::WHITE);
                                        if !m.translations.is_empty() {
                                            let tr_lbl = if m.translations.len() > 1 {
                                                format!("已汉化 ({})", m.translations.len())
                                            } else {
                                                "已汉化".to_string()
                                            };
                                            pixel_badge(ui, &tr_lbl, JUNIMO_SOFT, JUNIMO_LO)
                                                .on_hover_text(format!("已匹配汉化：
{}", m.translations.join("
")));
                                        }
                                        if has_upd {
                                            pixel_badge(ui, "可更新", HONEY_SOFT, WOOD_DARK);
                                        }
                                        if !m.missing_deps.is_empty() {
                                            pixel_badge(ui, "缺前置", BERRY_SOFT, BERRY_LO);
                                        }
                                        if let Some(ce) = self.compat_db.lookup_any(&m.unique_ids) {
                                            let (bg, fg) = match ce.status {
                                                CompatStatus::Broken => (BERRY_WARN, Color32::WHITE),
                                                CompatStatus::Obsolete => (HONEY_SOFT, WOOD_DARK),
                                                CompatStatus::UnofficialUpdate => (Color32::from_rgb(218, 232, 250), Color32::from_rgb(28, 72, 148)),
                                                CompatStatus::Ok => (JUNIMO_SOFT, JUNIMO_LO),
                                            };
                                            pixel_badge(ui, ce.status.label_cn(), bg, fg)
                                                .on_hover_text(format!("{}
{}", ce.name, ce.summary));
                                        }
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if pixel_icon_chip_button(ui, PixelIcon::Tag, PixelBtnStyle::Gold)
                                                .on_hover_text(crate::i18n::localize_str("打标签 / 分类 / 图标"))
                                                .clicked()
                                            {
                                                action_edit_org = Some((mkey_top.clone(), m.name.clone()));
                                            }
                                        });
                                    });

                                    ui.add_space(4.0);

                                    // Zone 2: Preset Pixel Icon + Bold Title + Custom Category & Colored Tags
                                    let mkey = m
                                        .unique_ids
                                        .first()
                                        .cloned()
                                        .unwrap_or_else(|| m.dir_name.clone());
                                    let umeta = self.mod_org.get_meta(&mkey).cloned();
                                    ui.horizontal(|ui| {
                                        if let Some(icon) = umeta.as_ref().and_then(|x| x.icon) {
                                            draw_mod_badge_icon(ui, icon, 1.5);
                                        }
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&disp_name)
                                                    .size(14.5)
                                                    .strong()
                                                    .color(if m.enabled { INK_PRIMARY } else { INK_MUTED }),
                                            )
                                            .truncate(),
                                        );
                                    });
                                    if let Some(ref um) = umeta {
                                        if um.custom_category.is_some() || !um.tags.is_empty() {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                if let Some(ref cc) = um.custom_category {
                                                    pixel_badge(ui, &crate::mod_org::display_category(cc), HONEY_SOFT, WOOD_DARK);
                                                }
                                                for tid in um.tags.iter().take(3) {
                                                    if let Some(td) = self.mod_org.tags.iter().find(|t| &t.id == tid) {
                                                        pixel_badge(
                                                            ui,
                                                            &td.name,
                                                            Color32::from_rgb(td.color[0], td.color[1], td.color[2]),
                                                            Color32::WHITE,
                                                        );
                                                    }
                                                }
                                            });
                                        }
                                    }

                                    if let Some(orig) = orig_name {
                                        ui.add(egui::Label::new(RichText::new(orig).size(11.0).color(orig_col)).truncate());
                                    } else {
                                        let meta = match (m.version.is_empty(), m.author.is_empty()) {
                                            (false, false) => format!("v{} · {}", m.version, m.author),
                                            (false, true) => format!("v{}", m.version),
                                            (true, false) => m.author.clone(),
                                            (true, true) => m.dir_name.clone(),
                                        };
                                        ui.add(egui::Label::new(RichText::new(meta).size(11.5).color(INK_MUTED)).truncate());
                                    }

                                    // Zone 3: Essential quick action buttons only (whole card click opens Details!)
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 5.0;
                                        if m.has_previewable_skins
                                            && pixel_icon_chip_button(ui, PixelIcon::Palette, PixelBtnStyle::Gold)
                                                .on_hover_text(crate::i18n::localize_str("预览皮肤"))
                                                .clicked()
                                        {
                                            action_skin = Some((m.name.clone(), m.path.clone()));
                                        }
                                        if let Some(nid) = m.nexus_id {
                                            if pixel_icon_chip_button(ui, PixelIcon::Update, PixelBtnStyle::Green)
                                                .on_hover_text(crate::i18n::localize_str("检查 / 更新 Mod"))
                                                .clicked()
                                            {
                                                action_update = Some((m.name.clone(), Some(nid)));
                                            }
                                        }
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if self.confirm_delete.as_ref().map(|(d, _)| d.as_str()) == Some(m.dir_name.as_str()) {
                                                if pixel_chip_button(ui, "×", PixelBtnStyle::Parchment).clicked() {
                                                    self.confirm_delete = None;
                                                }
                                                if pixel_chip_button(ui, "确认", PixelBtnStyle::Red).clicked() {
                                                    action_delete = Some(idx);
                                                }
                                            } else if pixel_icon_chip_button(ui, PixelIcon::Trash, PixelBtnStyle::Red)
                                                .on_hover_text(crate::i18n::localize_str("删除 Mod"))
                                                .clicked()
                                            {
                                                self.confirm_delete = Some((m.dir_name.clone(), Instant::now()));
                                            }
                                        });
                                    });
                                });
                                if card_clicked {
                                    if self.multi_select_mode {
                                        if !self.selected_mod_dirs.remove(&m.dir_name) {
                                            self.selected_mod_dirs.insert(m.dir_name.clone());
                                        }
                                    } else {
                                        action_mod_settings = Some(m.dir_name.clone());
                                    }
                                }
                            }
                        });
                        ui.add_space(tgap);

                        // Inline Horizontal Flowchart right beneath the row if any Mod in this row has chain expanded!
                        for &idx in row_chunk {
                            let m = &self.mods[idx];
                            if self.expanded_chain_dir.as_deref() == Some(m.dir_name.as_str()) {
                                render_inline_flowchart(
                                    ui,
                                    &self.mods,
                                    m,
                                    &mut chain_enable_dir,
                                    &mut chain_install_dep,
                                );
                                ui.add_space(tgap);
                            }
                        }
                    }
                } else {
                    // List Mode with viewport culling (O(1) per-frame cost on 1000+ mod collections)
                    let list_avail_w = ui.available_width().max(480.0);
                    for &idx in &filtered {
                        let m = &self.mods[idx];
                        let is_expanded = self.expanded_chain_dir.as_deref() == Some(m.dir_name.as_str());
                        let cur_y = ui.cursor().top();
                        if !is_expanded && total_filtered > 45 && (cur_y + 68.0 < clip_min_y || cur_y > clip_max_y) {
                            ui.allocate_space(Vec2::new(list_avail_w, 68.0));
                            continue;
                        }
                        let cat_color = category_color(m.category);
                        let fill = if m.enabled { PARCHMENT_INPUT } else { Color32::from_rgb(220, 206, 182) };
                        let is_card_sel = self.multi_select_mode && self.selected_mod_dirs.contains(&m.dir_name);

                        let list_card_clicked = stardew_mod_card_interactive(
                            ui,
                            egui::Id::new(("mod_list_card", &m.dir_name)),
                            fill,
                            is_card_sel,
                            cat_color,
                            |ui| {
                            ui.horizontal(|ui| {
                                if self.multi_select_mode {
                                    let mut is_sel = self.selected_mod_dirs.contains(&m.dir_name);
                                    if pixel_checkbox(ui, &mut is_sel, "").clicked() {
                                        if is_sel {
                                            self.selected_mod_dirs.insert(m.dir_name.clone());
                                        } else {
                                            self.selected_mod_dirs.remove(&m.dir_name);
                                        }
                                    }
                                } else if toggle_switch(ui, m.enabled).clicked() {
                                    action_toggle = Some(idx);
                                }
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        let mkey = m
                                            .unique_ids
                                            .first()
                                            .cloned()
                                            .unwrap_or_else(|| m.dir_name.clone());
                                        let umeta = self.mod_org.get_meta(&mkey).cloned();
                                        if let Some(icon) = umeta.as_ref().and_then(|x| x.icon) {
                                            draw_mod_badge_icon(ui, icon, 1.5);
                                        }
                                        let (display_name, orig_name) = self.translator.get_pair(&m.name, self.config.auto_translate_zh);
                                        pixel_bold_label(ui, &display_name, 14.5, if m.enabled { INK_PRIMARY } else { INK_MUTED });
                                        if let Some(ref um) = umeta {
                                            if let Some(ref cc) = um.custom_category {
                                                pixel_badge(ui, &crate::mod_org::display_category(cc), HONEY_SOFT, WOOD_DARK);
                                            }
                                            for tid in &um.tags {
                                                if let Some(td) = self.mod_org.tags.iter().find(|t| &t.id == tid) {
                                                    pixel_badge(
                                                        ui,
                                                        &td.name,
                                                        Color32::from_rgb(td.color[0], td.color[1], td.color[2]),
                                                        Color32::WHITE,
                                                    );
                                                }
                                            }
                                        }
                                        if let Some(orig) = orig_name {
                                            ui.label(RichText::new(orig).size(11.5).color(Color32::from_rgb(138, 96, 56)));
                                        }
                                        pixel_badge(ui, m.category.label(), cat_color, Color32::WHITE);
                                        if !m.translations.is_empty() {
                                            let tr_lbl = if m.translations.len() > 1 {
                                                format!("已汉化 ({})", m.translations.len())
                                            } else {
                                                "已汉化".to_string()
                                            };
                                            pixel_badge(ui, &tr_lbl, JUNIMO_SOFT, JUNIMO_LO)
                                                .on_hover_text(format!("已匹配汉化：\n{}", m.translations.join("\n")));
                                        }
                                        if !m.missing_deps.is_empty() {
                                            pixel_badge(ui, "缺前置", BERRY_SOFT, BERRY_LO);
                                        }
                                    });
                                    ui.label(RichText::new(format!("v{} · {}", m.version, m.author)).size(12.0).color(INK_MUTED));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if self.confirm_delete.as_ref().map(|(d, _)| d.as_str()) == Some(m.dir_name.as_str()) {
                                        if pixel_chip_button(ui, "×", PixelBtnStyle::Parchment).clicked() {
                                            self.confirm_delete = None;
                                        }
                                        if pixel_chip_button(ui, "确认删", PixelBtnStyle::Red).clicked() {
                                            action_delete = Some(idx);
                                        }
                                    } else if pixel_icon_chip_button(ui, PixelIcon::Trash, PixelBtnStyle::Red)
                                        .on_hover_text(crate::i18n::localize_str("删除 Mod"))
                                        .clicked()
                                    {
                                        self.confirm_delete = Some((m.dir_name.clone(), Instant::now()));
                                    }
                                    if let Some(nid) = m.nexus_id {
                                        if pixel_icon_chip_button(ui, PixelIcon::Update, PixelBtnStyle::Green)
                                            .on_hover_text(crate::i18n::localize_str("检查 / 更新 Mod"))
                                            .clicked()
                                        {
                                            action_update = Some((m.name.clone(), Some(nid)));
                                        }
                                    }
                                    if pixel_icon_chip_button(ui, PixelIcon::Tag, PixelBtnStyle::Gold)
                                        .on_hover_text(crate::i18n::localize_str("打标签 / 分类 / 图标"))
                                        .clicked()
                                    {
                                        let mkey = m.unique_ids.first().cloned().unwrap_or_else(|| m.dir_name.clone());
                                        action_edit_org = Some((mkey, m.name.clone()));
                                    }
                                    if m.has_previewable_skins
                                        && pixel_icon_chip_button(ui, PixelIcon::Palette, PixelBtnStyle::Gold)
                                            .on_hover_text(crate::i18n::localize_str("预览皮肤"))
                                            .clicked()
                                    {
                                        action_skin = Some((m.name.clone(), m.path.clone()));
                                    }
                                });
                            });
                        });
                        if list_card_clicked {
                            if self.multi_select_mode {
                                if !self.selected_mod_dirs.remove(&m.dir_name) {
                                    self.selected_mod_dirs.insert(m.dir_name.clone());
                                }
                            } else {
                                action_mod_settings = Some(m.dir_name.clone());
                            }
                        }
                        if self.expanded_chain_dir.as_deref() == Some(m.dir_name.as_str()) {
                            ui.add_space(4.0);
                            render_inline_flowchart(
                                ui,
                                &self.mods,
                                m,
                                &mut chain_enable_dir,
                                &mut chain_install_dep,
                            );
                        }
                        ui.add_space(6.0);
                    }
                }

                // Discreet, low-profile collapsible section for System / Core Framework Mods
                ui.add_space(18.0);
                let fw_total = framework_indices.len();
                let fw_enabled = framework_indices.iter().filter(|&&i| self.mods[i].enabled).count();
                Frame::new()
                    .fill(PARCHMENT_DIM)
                    .corner_radius(CornerRadius::ZERO)
                    .stroke(Stroke::new(1.5_f32, WOOD_BORDER))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let arrow = if self.show_framework_drawer { "▾" } else { "▸" };
                            let header_resp = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{arrow} 底层前置框架 ({fw_total} 个 · 已启用 {fw_enabled} 个)  ·  系统依赖项，平时无需关注"
                                        ))
                                        .size(12.5)
                                        .color(INK_MUTED),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if header_resp.clicked() {
                                self.show_framework_drawer = !self.show_framework_drawer;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "基础前置安装", PixelBtnStyle::Parchment)
                                    .on_hover_text(i18n::localize_str("一键检查并安装 Content Patcher、SpaceCore、FTM、AT、FS、MEEP 等常用底层前置").as_ref())
                                    .clicked()
                                {
                                    self.show_essentials_modal = true;
                                }
                            });
                        });

                        if self.show_framework_drawer {
                            ui.add_space(8.0);
                            if framework_indices.is_empty() {
                                ui.label(
                                    RichText::new(i18n::localize_str("当前尚未安装底层前置框架，可点击右侧「基础前置安装」一键补齐。").as_ref())
                                        .size(12.0)
                                        .color(INK_MUTED),
                                );
                            } else {
                                for &idx in &framework_indices {
                                    let m = &self.mods[idx];
                                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                        ui.horizontal(|ui| {
                                            if toggle_switch(ui, m.enabled).clicked() {
                                                action_toggle = Some(idx);
                                            }
                                            ui.add_space(4.0);
                                            let display_name = self
                                                .translator
                                                .get_or_request(&m.name, self.config.auto_translate_zh)
                                                .to_string();
                                            pixel_bold_label(
                                                ui,
                                                &display_name,
                                                13.5,
                                                if m.enabled { INK_PRIMARY } else { INK_MUTED },
                                            );
                                            ui.label(
                                                RichText::new(format!("v{}", m.version))
                                                    .size(11.5)
                                                    .color(INK_MUTED),
                                            );
                                            if self.available_updates.contains_key(&m.dir_name) {
                                                pixel_badge(ui, "可更新", HONEY_SOFT, WOOD_DARK);
                                            }
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if self.confirm_delete.as_ref().map(|(d, _)| d.as_str()) == Some(m.dir_name.as_str()) {
                                                    if pixel_chip_button(ui, "×", PixelBtnStyle::Parchment).clicked() {
                                                        self.confirm_delete = None;
                                                    }
                                                    if pixel_chip_button(ui, "确认删", PixelBtnStyle::Red).clicked() {
                                                        action_delete = Some(idx);
                                                    }
                                                } else if pixel_chip_button(ui, "删除", PixelBtnStyle::Red).clicked() {
                                                    self.confirm_delete = Some((m.dir_name.clone(), Instant::now()));
                                                }
                                                if pixel_chip_button(ui, "设置", PixelBtnStyle::Wood).clicked() {
                                                    action_mod_settings = Some(m.dir_name.clone());
                                                }
                                                if let Some(nid) = m.nexus_id {
                                                    if pixel_chip_button(ui, "更新", PixelBtnStyle::Green).clicked() {
                                                        action_update = Some((m.name.clone(), Some(nid)));
                                                    }
                                                }
                                            });
                                        });
                                    });
                                    ui.add_space(4.0);
                                }
                            }
                        }
                    });
            });

        if let Some(d) = chain_enable_dir {
            self.profiles.set_enabled_in_active(&d, true);
            self.reload_mods();
            self.set_status("已一键开启前置", false);
        }
        if let Some((dep, nid)) = chain_install_dep {
            self.trigger_mod_update(dep, nid);
        }
        if let Some((title, path)) = action_skin {
            let items = load_cp_skin_previews(&path);
            let ctx = ui.ctx().clone();
            self.skin_preview_textures = items
                .into_iter()
                .enumerate()
                .map(|(i, item)| {
                    let tex = ctx.load_texture(
                        format!("skin_{title}_{i}"),
                        item.to_color_image(),
                        egui::TextureOptions::NEAREST,
                    );
                    (item.label, item.target, tex)
                })
                .collect();
            self.skin_preview_title = Some(title);
        }
        if let Some((mk, mn)) = action_edit_org {
            self.editing_mod_org = Some((mk, mn));
        }
        if let Some(dir) = action_mod_settings {
            self.open_unified_mod_settings(&dir);
        }
        if let Some((name, nid)) = action_update {
            self.trigger_mod_update(name, nid);
        }
        if let Some(idx) = action_toggle {
            if self.profiles.is_active_protected() {
                self.set_status("当前为合集受保护只读配置，请点击上方「一键克隆为自由配置」后再增删 Mod", true);
            } else {
                let dir = self.mods[idx].dir_name.clone();
                let next = !self.mods[idx].enabled;
                self.profiles.set_enabled_in_active(&dir, next);
                self.reload_mods();
            }
        }
        if let Some(idx) = action_delete {
            let entry = &self.mods[idx];
            let dir = entry.dir_name.clone();
            if delete_mod(entry).is_ok() {
                self.profiles.remove_mod_from_all_profiles(&dir);
                self.reload_mods();
                self.set_status("已从库中删除", false);
            }
        }
    }

    /// Save Backup Page: Waterfall Layout + Expanding/Shrinking Clickable Tier Cards (no nested buttons!) + Pie Chart!
    fn render_backup_view(&mut self, ui: &mut egui::Ui) {
        page_header_banner(
            ui,
            PixelIcon::SaveBox,
            "存档备份与回滚",
            "点击卡片即可切换策略 · 自动保护防坏档",
            |ui| {
                if pixel_button(ui, "立即备份", PixelBtnStyle::Green).clicked() {
                    self.run_save_backup("手动备份");
                }
            },
        );

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let total_w = ui.available_width();

                // One-Click Rollback to Yesterday (`_old` native Stardew snapshot)
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        pixel_bold_label(ui, "一键回档 · 返回昨天", 16.0, INK_PRIMARY);
                        pixel_badge(ui, "自动保护今日存档", JUNIMO_SOFT, JUNIMO_LO);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "刷新检测", PixelBtnStyle::Parchment).clicked() {
                                self.refresh_backups();
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(i18n::localize_str("直接利用星露谷原生 _old 昨日存档，一键回到昨天（回档前会自动备份今日存档，随时可恢复）。").as_ref())
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                    ui.add_space(6.0);
                    if self.yesterday_saves.is_empty() {
                        ui.label(RichText::new(i18n::localize_str("当前未检测到含 _old 昨日记录的本地存档。").as_ref()).size(12.5).color(INK_MUTED));
                    } else {
                        let mut rollback_req: Option<(PathBuf, String)> = None;
                        for ys in &self.yesterday_saves {
                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    pixel_bold_label(ui, &format!("{} 农场", truncate_ellipsis(&ys.farm_name, 14)), 14.0, INK_PRIMARY);
                                    pixel_badge(ui, &format!("{} → 回到 {}", ys.current_date_label, ys.yesterday_date_label), HONEY_SOFT, WOOD_DARK);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if pixel_chip_button(ui, "⏪ 一键返回昨天", PixelBtnStyle::Gold).clicked() {
                                            rollback_req = Some((ys.saves_root.clone(), ys.save_folder.clone()));
                                        }
                                    });
                                });
                            });
                            ui.add_space(4.0);
                        }
                        if let Some((root, folder)) = rollback_req {
                            let broot = self.config.backup_root_dir();
                            match rollback_save_to_yesterday(&root, &folder, &broot, &self.config.backup) {
                                Ok(msg) => {
                                    app_log::log_recovery("BACKUP", &msg);
                                    self.refresh_backups();
                                    self.set_status(msg, false);
                                }
                                Err(err) => self.set_status(err, true),
                            }
                        }
                    }
                });
                ui.add_space(10.0);

                // Save Slimmer Panel (clean orphan modData & invalid item IDs)
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        pixel_bold_label(ui, "存档瘦身（清理残留数据与无效物品 ID）", 15.5, INK_PRIMARY);
                        pixel_badge(ui, "瘦身前自动备份", JUNIMO_SOFT, JUNIMO_LO);
                    });
                    ui.add_space(6.0);
                    let mut slim_req: Option<(PathBuf, String)> = None;
                    ui.horizontal_wrapped(|ui| {
                        for card in &self.save_previews {
                            let lbl = format!("瘦身「{}」", truncate_ellipsis(&card.farm_name, 10));
                            if pixel_chip_button(ui, &lbl, PixelBtnStyle::Parchment).clicked() {
                                slim_req = Some((card.saves_root.clone(), card.save_folder.clone()));
                            }
                        }
                    });
                    if let Some((root, folder)) = slim_req {
                        let broot = self.config.backup_root_dir();
                        match slim_stardew_save(&root, &folder, &broot, &self.config.backup) {
                            Ok(rep) => {
                                self.refresh_backups();
                                self.set_status(
                                    format!(
                                        "存档瘦身完成：清理 {} 处残留 modData、{} 项无效条目，节省 {}",
                                        rep.removed_empty_moddata,
                                        rep.removed_invalid_items,
                                        format_bytes(rep.saved_bytes)
                                    ),
                                    false,
                                );
                            }
                            Err(e) => self.set_status(e, true),
                        }
                    }
                });
                ui.add_space(10.0);
                let left_w = (total_w * 0.60 - 8.0).max(360.0);
                let right_w = (total_w - left_w - 14.0).max(240.0);

                ui.horizontal_top(|ui| {
                    // LEFT COLUMN: Expanding/Shrinking 3-Tier Cards + Custom Triggers + Mod Data Backup
                    ui.vertical(|ui| {
                        ui.set_width(left_w);

                        stardew_panel(ui, |ui| {
                            pixel_bold_label(ui, "自动备份策略", 16.0, INK_PRIMARY);
                            ui.add_space(8.0);

                            // Dynamic widths: Selected tier expands to 48%, unselected shrink to 24% each!
                            let inner_w = left_w - 48.0;
                            let tiers = [
                                (BackupTier::Breeze, "轻量", "仅变动时"),
                                (BackupTier::Harvest, "标准", "启动前 + 变动时"),
                                (BackupTier::Iridium, "高频", "含每15分定时"),
                            ];
                            ui.horizontal(|ui| {
                                for (tier, title, sub) in tiers {
                                    let sel = self.config.backup.tier == tier;
                                    let target_frac = if sel { 0.48 } else { 0.24 };
                                    let anim_frac = ui.ctx().animate_value_with_time(
                                        egui::Id::new(("backup_tier_w", title)),
                                        target_frac,
                                        0.24,
                                    );
                                    let card_w = inner_w * anim_frac;
                                    let fill = if sel { JUNIMO_SOFT } else { WARM_SURFACE };
                                    let border = if sel { JUNIMO_GREEN } else { WOOD_BORDER };
                                    let resp = Frame::new()
                                        .fill(fill)
                                        .corner_radius(CornerRadius::ZERO)
                                        .stroke(Stroke::new(if sel { 3.0_f32 } else { 2.0_f32 }, border))
                                        .inner_margin(Margin::symmetric(10, 10))
                                        .show(ui, |ui| {
                                            ui.set_width((card_w - 22.0).max(60.0));
                                            ui.set_min_height(64.0);
                                            ui.vertical(|ui| {
                                                let heading = if sel { format!("✓ {title}") } else { title.to_string() };
                                                pixel_bold_label(
                                                    ui,
                                                    &heading,
                                                    if sel { 16.5 } else { 14.0 },
                                                    if sel { JUNIMO_GREEN } else { INK_PRIMARY },
                                                );
                                                if sel {
                                                    ui.add_space(4.0);
                                                    ui.label(RichText::new(sub).size(12.5).color(INK_MUTED));
                                                }
                                            });
                                        })
                                        .response
                                        .interact(egui::Sense::click())
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    if resp.clicked() {
                                        self.config.backup.apply_tier(tier);
                                        self.config.save();
                                    }
                                }
                            });

                            ui.add_space(10.0);
                            let mut changed = false;
                            ui.horizontal_wrapped(|ui| {
                                changed |= pixel_checkbox(ui, &mut self.config.backup.on_launch, "启动前").changed();
                                changed |= pixel_checkbox(ui, &mut self.config.backup.on_mod_action, "Mod变动前").changed();
                                changed |= pixel_checkbox(ui, &mut self.config.backup.periodic_enabled, "定时").changed();
                                if self.config.backup.periodic_enabled {
                                    changed |= ui
                                        .add(egui::DragValue::new(&mut self.config.backup.periodic_minutes).range(5..=60).suffix(crate::i18n::localize_str("分").as_ref()))
                                        .changed();
                                }
                            });
                            if changed {
                                self.config.backup.tier = BackupTier::Custom;
                                self.config.save();
                            }
                        });

                        ui.add_space(10.0);

                        stardew_panel(ui, |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "Mod 数据独立备份", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pixel_chip_button(ui, "全量打包", PixelBtnStyle::Parchment).clicked() {
                                        let r = self.config.backup_root_dir();
                                        if let Ok(s) = create_mod_data_backup(&self.library_dir, &r, true) {
                                            self.refresh_backups();
                                            self.set_status(format!("已全量打包 ({})", format_bytes(s.size_bytes)), false);
                                        }
                                    }
                                    if pixel_chip_button(ui, "轻量打包", PixelBtnStyle::Green).clicked() {
                                        let r = self.config.backup_root_dir();
                                        if let Ok(s) = create_mod_data_backup(&self.library_dir, &r, false) {
                                            self.refresh_backups();
                                            self.set_status(format!("已打包 Mod 数据 ({})", format_bytes(s.size_bytes)), false);
                                        }
                                    }
                                });
                            });
                        });
                    });

                    ui.add_space(12.0);

                    // RIGHT COLUMN: Retention Pie Chart Card!
                    ui.vertical(|ui| {
                        ui.set_width(right_w);
                        stardew_panel(ui, |ui| {
                            pixel_bold_label(ui, "保留份数与占用", 15.5, INK_PRIMARY);
                            ui.add_space(8.0);
                            let mut keep = self.config.backup.max_keep as u32;
                            let est_single = self.saves_size_bytes.max(1_048_576) / 3;
                            let est_total = est_single * keep as u64;
                            ui.vertical_centered(|ui| {
                                pixel_pie_chart(
                                    ui,
                                    keep as f32 / 30.0,
                                    if keep <= 12 { JUNIMO_GREEN } else { HONEY_GOLD },
                                    PARCHMENT_DIM,
                                    &format!("{keep} 份"),
                                    52.0,
                                );
                                ui.add_space(6.0);
                                ui.label(RichText::new(format!("预计占用 ≈ {}", format_bytes(est_total))).size(12.5).color(INK_MUTED));
                            });
                            ui.add_space(6.0);
                            if ui.add(egui::Slider::new(&mut keep, 3..=30).suffix(crate::i18n::localize_str(" 份").as_ref())).changed() {
                                self.config.backup.max_keep = keep as usize;
                                self.config.save();
                            }
                            ui.add_space(6.0);
                            if pixel_chip_button(ui, "更换存放目录", PixelBtnStyle::Parchment).clicked() {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    self.config.backup.custom_backup_dir = Some(dir);
                                    self.config.save();
                                    self.refresh_backups();
                                }
                            }
                        });
                    });
                });

                ui.add_space(12.0);

                // Snapshots list
                let mut rollback_path: Option<PathBuf> = None;
                stardew_panel(ui, |ui| {
                    pixel_bold_label(ui, &format!("历史快照 ({})", self.backups.len()), 15.5, INK_PRIMARY);
                    ui.add_space(6.0);
                    for snap in &self.backups {
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(&snap.file_name);
                                pixel_badge(ui, &snap.reason, WARM_SURFACE, WOOD_DARK);
                                ui.label(RichText::new(format_bytes(snap.size_bytes)).size(12.0).color(INK_MUTED));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pixel_chip_button(ui, "一键回滚", PixelBtnStyle::Wood).clicked() {
                                        rollback_path = Some(snap.path.clone());
                                    }
                                });
                            });
                        });
                        ui.add_space(4.0);
                    }
                });

                if let Some(p) = rollback_path {
                    if self.is_game_running_any() {
                        self.show_important_notice(
                            "请先关闭星露谷游戏",
                            "检测到星露谷物语或 SMAPI 正在运行，此时回滚可能因文件被占用而失败或损坏存档。请先关闭游戏后再执行回滚。",
                            true,
                        );
                    } else {
                        let fname = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("backup.zip")
                            .to_string();
                        let is_mod = fname.starts_with("ModData_");
                        self.pending_rollback = Some((p, fname, is_mod, false));
                    }
                }
            });
    }

    /// Skeuomorphic In-Game God Editor + Official-Style Save Picker Modal + Hidden Advanced Editor!
    fn render_editor_view(&mut self, ui: &mut egui::Ui) {
        page_header_banner(
            ui,
            PixelIcon::Coin,
            "上帝编辑器",
            "仿游戏内界面可视化调节 · 自动保护存档",
            |ui| {
                if pixel_button(
                    ui,
                    if self.show_advanced_editor { "返回傻瓜编辑" } else { "高级编辑 ▸" },
                    PixelBtnStyle::Parchment,
                )
                .clicked()
                {
                    self.show_advanced_editor = !self.show_advanced_editor;
                    if !self.show_advanced_editor {
                        self.editor_tab = EditorSubTab::SaveGod;
                    } else {
                        self.editor_tab = EditorSubTab::ModConfig;
                    }
                }
                if self.config.god_mode_enabled
                    && pixel_button(ui, "关闭上帝模式", PixelBtnStyle::Red).clicked() {
                        self.config.god_mode_enabled = false;
                        self.config.save();
                        self.set_status("已关闭上帝模式", false);
                    }
                if pixel_button(ui, "选择存档", PixelBtnStyle::Gold).clicked() {
                    self.refresh_backups();
                    self.show_save_picker_modal = true;
                }
            },
        );

        if self.show_advanced_editor {
            ui.horizontal(|ui| {
                if pixel_button(
                    ui,
                    "Mod config.json",
                    if self.editor_tab == EditorSubTab::ModConfig { PixelBtnStyle::Wood } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                {
                    self.editor_tab = EditorSubTab::ModConfig;
                }
                if pixel_button(
                    ui,
                    "文本 / 代码文件",
                    if self.editor_tab == EditorSubTab::CodeFiles { PixelBtnStyle::Wood } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                {
                    self.editor_tab = EditorSubTab::CodeFiles;
                }
            });
            ui.add_space(8.0);
            match self.editor_tab {
                EditorSubTab::ModConfig => self.render_mod_config_editor(ui),
                EditorSubTab::CodeFiles => self.render_code_file_editor(ui),
                EditorSubTab::SaveGod => self.render_save_god_bento(ui),
            }
        } else {
            self.render_save_god_bento(ui);
        }
    }

    fn render_save_god_bento(&mut self, ui: &mut egui::Ui) {
        if !self.config.god_mode_enabled {
            stardew_panel(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(32.0);
                    draw_pixel_icon(ui, PixelIcon::Coin, 4.2);
                    ui.add_space(10.0);
                    pixel_bold_label(ui, "上帝模式（作弊模式）当前未开启", 18.0, INK_PRIMARY);
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(i18n::localize_str("为保护原版探索与农场养成乐趣，上帝模式默认关闭。开启后可实时修改金币、技能、时间，并通过伴生 MOD 直接向游戏背包发放任意物品。").as_ref())
                            .size(13.0)
                            .color(INK_MUTED),
                    );
                    ui.add_space(14.0);
                    if pixel_button(ui, "开启上帝模式（作弊模式）", PixelBtnStyle::Gold).clicked() {
                        self.show_god_mode_confirm_modal = true;
                    }
                    ui.add_space(28.0);
                });
            });
            return;
        }

        let is_live = self.companion.is_live_save_loaded();
        if is_live && self.god_fields.is_none() {
            if let Some(st) = self.companion.live_state.clone() {
                self.sync_god_fields_from_live(&st);
            }
        }

        // Mode status bar: Live UpdateTicked vs Offline XML
        stardew_card(
            ui,
            if is_live { JUNIMO_SOFT } else { HONEY_SOFT },
            if is_live { JUNIMO_GREEN } else { WOOD_BORDER },
            |ui| {
                ui.horizontal(|ui| {
                    if is_live {
                        pixel_badge(ui, "● 实时模式 · UpdateTicked 即时生效", JUNIMO_GREEN, Color32::WHITE);
                        ui.label(
                            RichText::new(i18n::localize_str("无需关闭游戏，修改通过统一网关在下一帧游戏循环直接生效。").as_ref())
                                .size(12.5)
                                .color(INK_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "从游戏同步最新值", PixelBtnStyle::Gold).clicked() {
                                if let Some(st) = self.companion.live_state.clone() {
                                    self.sync_god_fields_from_live(&st);
                                    self.set_status("已同步游戏内当前实时数值", false);
                                }
                            }
                        });
                    } else {
                        pixel_badge(ui, "离线存档模式", WOOD_SHADOW, PARCHMENT_HI);
                        ui.label(
                            RichText::new(i18n::localize_str("游戏未载入存档，当前编辑将写入本地存档 XML；启动游戏进入存档后将自动切换为实时修改。").as_ref())
                                .size(12.5)
                                .color(INK_MUTED),
                        );
                    }
                });
            },
        );
        ui.add_space(8.0);

        let Some(mut fields) = self.god_fields.clone() else {
            stardew_panel(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(30.0);
                    draw_pixel_farmer(ui, 4.5, [124, 68, 34], [68, 128, 188]);
                    ui.add_space(10.0);
                    pixel_bold_label(ui, "尚未选择农场存档", 16.0, INK_PRIMARY);
                    ui.add_space(10.0);
                    if pixel_button(ui, "打开星露谷读档面板", PixelBtnStyle::Gold).clicked() {
                        self.refresh_backups();
                        self.show_save_picker_modal = true;
                    }
                    ui.add_space(24.0);
                });
            });
            return;
        };

        let mut do_save_offline = false;
        let mut do_apply_live = false;
        let mut quick_live_payload: Option<GodEditPayload> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            let total_w = ui.available_width();
            let left_w = (total_w * 0.56 - 8.0).max(320.0);
            let right_w = (total_w - left_w - 14.0).max(240.0);

            ui.horizontal_top(|ui| {
                // LEFT: Skeuomorphic Gold Coin Panel + Stepper Presets + Skills
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    stardew_panel(ui, |ui| {
                        pixel_bold_label(ui, "农场金币", 16.0, INK_PRIMARY);
                        ui.add_space(8.0);
                        stardew_gold_coin_bar(ui, fields.money);
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            for (lbl, delta, st) in [
                                ("-1万", -10_000, PixelBtnStyle::Red),
                                ("-1000", -1_000, PixelBtnStyle::Parchment),
                                ("+1000", 1_000, PixelBtnStyle::Parchment),
                                ("+1万", 10_000, PixelBtnStyle::Gold),
                                ("+10万", 100_000, PixelBtnStyle::Green),
                            ] {
                                if pixel_chip_button(ui, lbl, st).clicked() {
                                    fields.money = (fields.money + delta).clamp(0, 999_999_999);
                                    if is_live {
                                        quick_live_payload = Some(GodEditPayload {
                                            money: Some(fields.money),
                                            ..Default::default()
                                        });
                                    }
                                }
                            }
                        });
                    });

                    ui.add_space(10.0);

                    // Skills Panel
                    stardew_panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            pixel_bold_label(ui, "五大技能等级", 16.0, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "一键全满", PixelBtnStyle::Gold).clicked() {
                                    fields.farming_level = 10;
                                    fields.mining_level = 10;
                                    fields.foraging_level = 10;
                                    fields.fishing_level = 10;
                                    fields.combat_level = 10;
                                    if is_live {
                                        quick_live_payload = Some(GodEditPayload {
                                            farming_level: Some(10),
                                            mining_level: Some(10),
                                            foraging_level: Some(10),
                                            fishing_level: Some(10),
                                            combat_level: Some(10),
                                            ..Default::default()
                                        });
                                    }
                                }
                            });
                        });
                        ui.add_space(8.0);
                        for (skill_idx, (lbl, val)) in [
                            ("耕种", &mut fields.farming_level),
                            ("采矿", &mut fields.mining_level),
                            ("采集", &mut fields.foraging_level),
                            ("钓鱼", &mut fields.fishing_level),
                            ("战斗", &mut fields.combat_level),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(lbl).size(14.0));
                                let prev = *val;
                                if pixel_chip_button(ui, "-", PixelBtnStyle::Parchment).clicked() {
                                    *val = (*val - 1).clamp(0, 10);
                                }
                                pixel_badge(ui, &format!("Lv.{val}"), HONEY_SOFT, INK_PRIMARY);
                                if pixel_chip_button(ui, "+", PixelBtnStyle::Green).clicked() {
                                    *val = (*val + 1).clamp(0, 10);
                                }
                                if is_live && *val != prev {
                                    let mut payload = GodEditPayload::default();
                                    match skill_idx {
                                        0 => payload.farming_level = Some(*val),
                                        1 => payload.mining_level = Some(*val),
                                        2 => payload.foraging_level = Some(*val),
                                        3 => payload.fishing_level = Some(*val),
                                        _ => payload.combat_level = Some(*val),
                                    }
                                    quick_live_payload = Some(payload);
                                }
                            });
                        }
                    });
                });

                ui.add_space(12.0);

                // RIGHT: Character Identity + Vitals + Backpack + Live Controls
                ui.vertical(|ui| {
                    ui.set_width(right_w);
                    stardew_panel(ui, |ui| {
                        pixel_bold_label(ui, "农夫档案", 16.0, INK_PRIMARY);
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(i18n::localize_str("主角:").as_ref());
                            ui.text_edit_singleline(&mut fields.player_name);
                        });
                        ui.horizontal(|ui| {
                            ui.label(i18n::localize_str("农场:").as_ref());
                            ui.text_edit_singleline(&mut fields.farm_name);
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(i18n::localize_str("体力上限:").as_ref());
                            let st_r = ui.add(egui::DragValue::new(&mut fields.max_stamina).range(100..=2000));
                            if is_live && (st_r.drag_stopped() || (st_r.lost_focus() && st_r.changed())) {
                                quick_live_payload = Some(GodEditPayload {
                                    max_stamina: Some(fields.max_stamina),
                                    ..Default::default()
                                });
                            }
                            ui.label(i18n::localize_str("生命上限:").as_ref());
                            let hp_r = ui.add(egui::DragValue::new(&mut fields.max_health).range(100..=2000));
                            if is_live && (hp_r.drag_stopped() || (hp_r.lost_focus() && hp_r.changed())) {
                                quick_live_payload = Some(GodEditPayload {
                                    max_health: Some(fields.max_health),
                                    ..Default::default()
                                });
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(i18n::localize_str("背包:").as_ref());
                            for n in [12, 24, 36] {
                                let st = if fields.max_items == n { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment };
                                if pixel_chip_button(ui, &format!("{n}格"), st).clicked() && fields.max_items != n {
                                    if n < fields.max_items {
                                        self.pending_backpack_shrink = Some(n);
                                    } else {
                                        self.pending_backpack_shrink = None;
                                        fields.max_items = n;
                                        if is_live {
                                            quick_live_payload = Some(GodEditPayload {
                                                max_items: Some(n),
                                                ..Default::default()
                                            });
                                        }
                                    }
                                }
                            }
                        });
                        if let Some(target_n) = self.pending_backpack_shrink {
                            ui.add_space(6.0);
                            stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "⚠ 缩小背包（{}格 → {target_n}格）可能导致超出格子的物品永久丢失！",
                                            fields.max_items
                                        ))
                                        .size(12.0)
                                        .strong()
                                        .color(BERRY_WARN),
                                    );
                                    if pixel_chip_button(ui, "确认缩小", PixelBtnStyle::Red).clicked() {
                                        fields.max_items = target_n;
                                        self.pending_backpack_shrink = None;
                                        if is_live {
                                            quick_live_payload = Some(GodEditPayload {
                                                max_items: Some(target_n),
                                                ..Default::default()
                                            });
                                        }
                                    }
                                    if pixel_chip_button(ui, "取消", PixelBtnStyle::Parchment).clicked() {
                                        self.pending_backpack_shrink = None;
                                    }
                                });
                            });
                        }
                        ui.add_space(12.0);
                        ui.horizontal_wrapped(|ui| {
                            if is_live {
                                if pixel_button(ui, "立即实时生效", PixelBtnStyle::Green).clicked() {
                                    do_apply_live = true;
                                }
                                if pixel_chip_button(ui, "回满体力与生命", PixelBtnStyle::Gold).clicked() {
                                    quick_live_payload = Some(GodEditPayload {
                                        refill_vitals: Some(true),
                                        ..Default::default()
                                    });
                                }
                            } else {
                                if pixel_button(ui, "保存修改到存档", PixelBtnStyle::Green).clicked() {
                                    do_save_offline = true;
                                }
                                pixel_badge(ui, "自动备份", JUNIMO_SOFT, JUNIMO_LO);
                            }
                        });
                    });

                    if is_live {
                        ui.add_space(10.0);
                        stardew_panel(ui, |ui| {
                            pixel_bold_label(ui, "实时世界控制（UpdateTicked）", 15.0, INK_PRIMARY);
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(i18n::localize_str("冻结时间:").as_ref());
                                if toggle_switch(ui, self.live_god_freeze_time).clicked() {
                                    self.live_god_freeze_time = !self.live_god_freeze_time;
                                    self.companion
                                        .send_command("set_freeze_time", Some(self.live_god_freeze_time));
                                }
                                ui.add_space(8.0);
                                ui.label(i18n::localize_str("齐钻:").as_ref());
                                ui.add(egui::DragValue::new(&mut self.live_god_qi_gems).range(0..=99999));
                                if pixel_chip_button(ui, "应用", PixelBtnStyle::Parchment).clicked() {
                                    quick_live_payload = Some(GodEditPayload {
                                        qi_gems: Some(self.live_god_qi_gems),
                                        ..Default::default()
                                    });
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(i18n::localize_str("跳转时间:").as_ref());
                                for (lbl, tod) in [("06:00", 600), ("09:00", 900), ("12:00", 1200), ("18:00", 1800), ("22:00", 2200)] {
                                    if pixel_chip_button(ui, lbl, PixelBtnStyle::Parchment).clicked() {
                                        self.live_god_time_of_day = tod;
                                        quick_live_payload = Some(GodEditPayload {
                                            time_of_day: Some(tod),
                                            ..Default::default()
                                        });
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(i18n::localize_str("明日天气:").as_ref());
                                for (lbl, code) in [("晴天", "Sun"), ("下雨", "Rain"), ("雷雨", "Storm"), ("下雪", "Snow"), ("绿雨", "GreenRain")] {
                                    let st = if self.live_god_weather_tomorrow.eq_ignore_ascii_case(code) {
                                        PixelBtnStyle::Green
                                    } else {
                                        PixelBtnStyle::Parchment
                                    };
                                    if pixel_chip_button(ui, lbl, st).clicked() {
                                        self.live_god_weather_tomorrow = code.to_string();
                                        quick_live_payload = Some(GodEditPayload {
                                            weather_tomorrow: Some(code.to_string()),
                                            ..Default::default()
                                        });
                                    }
                                }
                            });
                        });
                    }
                });
            });

            ui.add_space(10.0);
            self.render_live_item_spawner_panel(ui, is_live);
        });

        self.god_fields = Some(fields.clone());
        if let Some(payload) = quick_live_payload {
            self.companion.send_god_edit(payload);
        }
        if do_apply_live {
            self.companion.send_god_edit(GodEditPayload {
                money: Some(fields.money),
                total_money_earned: Some(fields.total_money_earned.max(fields.money)),
                max_stamina: Some(fields.max_stamina),
                max_health: Some(fields.max_health),
                max_items: Some(fields.max_items),
                farming_level: Some(fields.farming_level),
                mining_level: Some(fields.mining_level),
                foraging_level: Some(fields.foraging_level),
                fishing_level: Some(fields.fishing_level),
                combat_level: Some(fields.combat_level),
                player_name: Some(fields.player_name.clone()),
                farm_name: Some(fields.farm_name.clone()),
                qi_gems: Some(self.live_god_qi_gems),
                ..Default::default()
            });
        }
        if do_save_offline {
            self.run_save_backup("编辑前保护");
            match save_god_fields(&fields) {
                Ok(_) => self.set_status("存档修改已保存", false),
                Err(e) => self.set_status(e, true),
            }
        }
    }

    fn render_mod_config_editor(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            let mut picked_dir: Option<String> = None;
            ui.horizontal(|ui| {
                ui.label(i18n::localize_str("选择 Mod:").as_ref());
                let cur = self.selected_mod_for_editor.as_deref().unwrap_or("请选择");
                egui::ComboBox::from_id_salt("cfg_mod_picker")
                    .selected_text(cur)
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        for m in &self.mods {
                            if ui.selectable_label(self.selected_mod_for_editor.as_deref() == Some(&m.dir_name), &m.name).clicked() {
                                picked_dir = Some(m.dir_name.clone());
                            }
                        }
                    });
            });
            if let Some(d) = picked_dir {
                self.selected_mod_for_editor = Some(d.clone());
                if let Some(m) = self.mods.iter().find(|m| m.dir_name == d) {
                    if let Some((path, val)) = load_mod_config_json(&m.path) {
                        self.mod_config_path = Some(path);
                        self.mod_config_val = Some(val);
                    } else {
                        self.mod_config_path = None;
                        self.mod_config_val = None;
                    }
                }
            }
            ui.add_space(8.0);
            if let (Some(path), Some(mut val)) = (self.mod_config_path.clone(), self.mod_config_val.clone()) {
                egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                    render_json_visual_fields_translated(ui, &mut val, "", None, false);
                });
                ui.add_space(8.0);
                if pixel_button(ui, "保存配置", PixelBtnStyle::Green).clicked()
                    && save_mod_config_json(&path, &val).is_ok() {
                        self.set_status("config.json 已保存", false);
                    }
                self.mod_config_val = Some(val);
            }
        });
    }

    fn render_code_file_editor(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            if let Some(dir_name) = &self.selected_mod_for_editor {
                if let Some(m) = self.mods.iter().find(|m| &m.dir_name == dir_name) {
                    ui.horizontal_wrapped(|ui| {
                        for f in list_editable_code_files(&m.path) {
                            let fname = f.file_name().and_then(|s| s.to_str()).unwrap_or("file").to_string();
                            if pixel_chip_button(ui, &fname, PixelBtnStyle::Parchment).clicked() {
                                if let Ok(txt) = fs::read_to_string(&f) {
                                    self.code_file_content = txt;
                                    self.selected_code_file = Some(f);
                                }
                            }
                        }
                    });
                }
            }
            if let Some(fp) = self.selected_code_file.clone() {
                ui.add_space(8.0);
                egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                    ui.add_sized(Vec2::new(ui.available_width(), 290.0), egui::TextEdit::multiline(&mut self.code_file_content).code_editor());
                });
                ui.add_space(8.0);
                if pixel_button(ui, "保存文件", PixelBtnStyle::Green).clicked() && fs::write(&fp, &self.code_file_content).is_ok() {
                    self.set_status("文件已保存", false);
                }
            }
        });
    }

    /// Builds local enabled Mod manifest with SHA-256 content hashes for Co-op handshake.
    fn build_local_peer_mods(&self) -> Vec<PeerModSummary> {
        self.mods
            .iter()
            .filter(|m| m.enabled && !is_smapi_builtin_mod(m))
            .map(|m| PeerModSummary {
                unique_id: m
                    .unique_ids
                    .first()
                    .cloned()
                    .unwrap_or_else(|| m.dir_name.clone()),
                name: m.name.clone(),
                version: m.version.clone(),
                nexus_id: m.nexus_id,
                content_hash: compute_mod_content_hash(&m.path),
            })
            .collect()
    }

    fn launch_coop_role(&mut self, role: P2pRole) {
        if self.coop_transport == CoopTransportMode::Tailscale
            && self.tailscale.snapshot.self_ip.is_none()
        {
            self.set_status("请先点击「Tailscale 登录 (Sign In)」获取 100.x.y.z 组网地址", true);
            return;
        }
        let local_mods = self.build_local_peer_mods();
        let session_mode = match self.coop_session_mode {
            CoopSessionMode::Duo => CoopSessionMode::Duo,
            CoopSessionMode::Multiplayer { .. } => CoopSessionMode::Multiplayer {
                max_players: self.coop_max_players.clamp(2, 8),
            },
        };
        let smapi_ver = self.paths.smapi_version.clone().unwrap_or_default();
        self.p2p_role = Some(role);
        self.p2p_my_code.clear();
        self.p2p_connected_hint = None;
        self.peer_mods = None;
        self.coop_peers.clear();
        self.coop_selected_peer = None;
        self.p2p_incoming_sync_req = None;
        self.p2p_transfer_progress = None;
        self.p2p_status = match self.coop_transport {
            CoopTransportMode::Lan => "正在初始化局域网直连…".into(),
            CoopTransportMode::StunP2p => "正在探测公网地址与 NAT 类型…".into(),
            CoopTransportMode::Tailscale => "正在初始化 Tailscale 异地组网端点…".into(),
        };
        self.p2p_handle = Some(start_coop_session(CoopStartConfig {
            role,
            transport: self.coop_transport,
            session_mode,
            display_name: self.coop_display_name.clone(),
            room_name: self.coop_room_name.clone(),
            smapi_version: smapi_ver,
            game_version: "1.6".into(),
            tailscale_ip: self.tailscale.snapshot.self_ip,
            encrypt_traffic: self.coop_encrypt_traffic,
            local_mods,
        }));
    }

    fn build_local_coop_panel(&self) -> crate::coop_hub::PeerSharedPanel {
        let raw_opt = if self.companion.is_live_save_loaded() {
            self.companion.live_state.as_ref()
        } else {
            self.cached_dashboards.first().map(|(r, _)| &r.state)
        };
        let mut progress = crate::coop_hub::PeerProgressSnapshot::default();
        let mut panel_data = crate::coop_hub::SharedJunimoPanelData::default();
        let mut save_name = String::new();
        if let Some(raw) = raw_opt {
            let dash = crate::companion::compute_derived_with_gifts(raw, &self.gift_guide.catalog);
            save_name = raw.farm_name.clone();
            progress.farmer_name = if raw.player_name.is_empty() {
                self.coop_display_name.clone()
            } else {
                raw.player_name.clone()
            };
            progress.location = raw.current_location.clone();
            progress.season_day_label = format!(
                "第{}年 {} 第{}天",
                raw.year.max(1),
                crate::companion::season_to_cn(&raw.season),
                raw.day_of_month.max(1)
            );
            progress.money = raw.money;
            progress.health = raw.health as i32;
            progress.max_health = raw.max_health as i32;
            progress.stamina = raw.stamina as i32;
            progress.max_stamina = raw.max_stamina as i32;
            if let Some(tu) = &raw.tool_being_upgraded {
                progress.tool_upgrading = Some(if tu.display_name.is_empty() {
                    tu.tool_name.clone()
                } else {
                    tu.display_name.clone()
                });
                progress.tool_days_left = tu.days_left.max(0) as u32;
            }
            progress.geodes_in_bag = raw.geodes.total_in_inventory.max(0) as u32;
            progress.active_orders_count = raw.special_orders.len();
            progress.fish_caught_count = raw.fish_caught_ids.len();
            progress.bundles_done = dash.completed_bundles;
            progress.bundles_total = dash.total_bundles;
            for so in &raw.special_orders {
                panel_data
                    .active_special_orders
                    .push(format!("{} (剩{}天)", so.title, so.days_left));
            }
        } else {
            progress.farmer_name = self.coop_display_name.clone();
        }
        if let Some(rep) = &self.checkup_report {
            progress.perfection_pct = rep.perfection_pct;
        }
        if self.coop_hub.store.share_settings.share_shopping_checks {
            panel_data.shopping_checked_keys = self
                .advisor
                .shopping
                .checked_keys
                .iter()
                .cloned()
                .collect();
        }
        crate::coop_hub::PeerSharedPanel {
            peer_id: self.coop_local_peer_id.clone(),
            peer_name: self.coop_display_name.clone(),
            save_name,
            progress: self
                .coop_hub
                .store.share_settings
                .share_player_progress
                .then_some(progress),
            panel: self
                .coop_hub
                .store.share_settings
                .share_junimobox_panel
                .then_some(panel_data),
            updated_at_ms: crate::coop_hub::now_ms(),
        }
    }

    fn refresh_local_coop_integrity(&mut self) {
        let mut enabled_mods: Vec<(String, String, String)> = self
            .mods
            .iter()
            .filter(|m| m.enabled)
            .map(|m| {
                let uid = m
                    .unique_ids
                    .first()
                    .cloned()
                    .unwrap_or_else(|| m.dir_name.clone());
                let content_hash = compute_mod_content_hash(&m.path);
                (uid, m.name.clone(), content_hash)
            })
            .collect();
        enabled_mods.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));

        let mut hasher = crate::coop_crypto::Sha256::new();
        for (uid, _, h) in &enabled_mods {
            hasher.update(uid.to_ascii_lowercase().as_bytes());
            hasher.update(b":");
            hasher.update(h.as_bytes());
            hasher.update(b"
");
        }
        let digest = hasher.finalize();
        let mod_hash: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();

        let mods_list: Vec<(String, String)> = enabled_mods
            .into_iter()
            .map(|(uid, name, _)| (uid, name))
            .collect();
        let (god_used, god_cnt, god_last) = self
            .companion
            .live_state
            .as_ref()
            .map(|r| {
                (
                    r.god_mode_audit.used,
                    r.god_mode_audit.action_count,
                    if r.god_mode_audit.last_action.is_empty() {
                        None
                    } else {
                        Some(r.god_mode_audit.last_action.clone())
                    },
                )
            })
            .unwrap_or((false, 0, None));
        let report = crate::coop_hub::audit_installed_mods(
            &mods_list,
            god_used,
            god_cnt.max(0) as u32,
            god_last,
            mod_hash,
            self.coop_local_peer_id.clone(),
            self.coop_display_name.clone(),
        );
        self.local_coop_integrity = Some(report);
    }

    fn dispatch_coop_hub_actions(&mut self, actions: Vec<coop_hub_panel::CoopHubUiAction>) {
        use coop_hub_panel::CoopHubUiAction;
        for act in actions {
            match act {
                CoopHubUiAction::BroadcastMessage(msg) => {
                    if let (Some(handle), Ok(bytes)) = (&self.p2p_handle, msg.encode()) {
                        handle.broadcast_hub_payload(bytes);
                    }
                }
                CoopHubUiAction::SendInvite { target_endpoint, request } => {
                    let pkt = request.to_packet(&self.coop_local_peer_id, crate::p2p::CoopInvitePacketKind::Invite);
                    match self.coop_invite_service.send_invite_packet(&target_endpoint, &pkt) {
                        Ok(()) => self.set_status(format!("✓ 已向 {} 发送联机请求", target_endpoint), false),
                        Err(e) => self.set_status(format!("发送联机请求失败：{e}"), true),
                    }
                }
                CoopHubUiAction::AcceptInvite(req) => {
                    let pkt = req.to_packet(&self.coop_local_peer_id, crate::p2p::CoopInvitePacketKind::Accept);
                    let _ = self.coop_invite_service.send_invite_packet(&req.from_endpoint, &pkt);
                    if !req.join_token.is_empty() {
                        self.p2p_peer_input = req.join_token.clone();
                    }
                    self.coop_room_name = req.room_name.clone();
                    self.coop_transport = match req.transport_mode.as_str() {
                        "tailscale" => CoopTransportMode::Tailscale,
                        "p2p" => CoopTransportMode::StunP2p,
                        _ => CoopTransportMode::Lan,
                    };
                    self.coop_view_tab = 0;
                    self.set_status(format!("✓ 已接受 {} 的联机请求，已自动填入房间信息", req.from_peer_name), false);
                }
                CoopHubUiAction::DeclineInvite(req_id) => {
                    if let Some(req) = self.coop_hub.incoming_invites.iter().find(|r| r.request_id == req_id).cloned() {
                        let pkt = req.to_packet(&self.coop_local_peer_id, crate::p2p::CoopInvitePacketKind::Decline);
                        let _ = self.coop_invite_service.send_invite_packet(&req.from_endpoint, &pkt);
                    }
                    self.set_status("已婉拒该联机请求", false);
                }
                CoopHubUiAction::LaunchPreset(preset) => {
                    self.coop_room_name = preset.room_name.clone();
                    self.coop_transport = match preset.transport_mode.as_str() {
                        "tailscale" => CoopTransportMode::Tailscale,
                        "p2p" => CoopTransportMode::StunP2p,
                        _ => CoopTransportMode::Lan,
                    };
                    self.coop_session_mode = if preset.session_mode == "multiplayer" {
                        CoopSessionMode::Multiplayer { max_players: self.coop_max_players.clamp(2, 8) }
                    } else {
                        CoopSessionMode::Duo
                    };
                    if !preset.target_address.is_empty() {
                        self.p2p_peer_input = preset.target_address.clone();
                    }
                    self.coop_hub.store.share_settings.share_junimobox_panel = preset.auto_share_panel;
                    for (title, cat) in &preset.default_tasks {
                        self.coop_hub.task_board.create_task(title.clone(), *cat, None, String::new(), &self.coop_display_name);
                    }
                    self.coop_view_tab = 0;
                    self.set_status(format!("✓ 已载入固定联机档案「{}」", preset.name), false);
                }
                CoopHubUiAction::ToggleSharedShoppingKey(key, checked) => {
                    if checked {
                        self.advisor.shopping.checked_keys.insert(key.clone());
                    } else {
                        self.advisor.shopping.checked_keys.remove(&key);
                    }
                    crate::shopping_list::save_checked_keys(
                        &AppConfig::data_root_dir(),
                        &self.advisor.shopping.checked_keys,
                    );
                    let msg = crate::coop_hub::CoopHubMessage::ShoppingCheckSync {
                        item_key: key,
                        checked,
                        by: self.coop_display_name.clone(),
                        updated_at_ms: crate::coop_hub::now_ms(),
                    };
                    if let (Some(handle), Ok(bytes)) = (&self.p2p_handle, msg.encode()) {
                        handle.broadcast_hub_payload(bytes);
                    }
                }
                CoopHubUiAction::PingLanPeers => {
                    self.coop_invite_service.ping_lan();
                    self.set_status("已向局域网发送在线 JunimoBOX 探测", false);
                }
                CoopHubUiAction::PingPeerEndpoint(ep) => {
                    self.coop_invite_service.ping_endpoint(&ep);
                }
                CoopHubUiAction::SaveStore => {
                    let _ = self.coop_hub.save_store();
                }
                CoopHubUiAction::RefreshLocalAudit => {
                    self.refresh_local_coop_integrity();
                    if let Some(rep) = &self.local_coop_integrity {
                        let msg = crate::coop_hub::CoopHubMessage::IntegrityReport(rep.clone());
                        if let (Some(handle), Ok(bytes)) = (&self.p2p_handle, msg.encode()) {
                            handle.broadcast_hub_payload(bytes);
                        }
                    }
                }
                CoopHubUiAction::BroadcastLocalPanelNow => {
                    let panel = self.build_local_coop_panel();
                    let msg = crate::coop_hub::CoopHubMessage::PeerPanelUpdate(panel);
                    if let (Some(handle), Ok(bytes)) = (&self.p2p_handle, msg.encode()) {
                        handle.broadcast_hub_payload(bytes);
                    }
                    self.set_status("✓ 已向联机房间同步本机进度与 JunimoBOX 面板", false);
                }
            }
        }
    }

    fn render_p2p_view(&mut self, ui: &mut egui::Ui) {
        self.render_view_first_time_guide(ui, "p2p", self.p2p_connected_hint.is_some());
        let pending_inv = self.coop_hub.pending_incoming_count();
        let hub_desc = if pending_inv > 0 {
            format!("今日分工 · 共享进度与面板 · 防作弊审计 · {} 条新请求", pending_inv)
        } else {
            "今日分工 · 共享进度与面板 · 上帝模式审计 · 固定联机与请求".to_string()
        };
        let coop_tabs = [
            (PixelIcon::Coop, "联机房间与组网", "局域网 / P2P 打洞 / Tailscale 8人加密联机"),
            (PixelIcon::Scroll, "联机协作中心 2.0", hub_desc.as_str()),
        ];
        if let Some(i) = sections::folder_tabs_pub(ui, &coop_tabs, self.coop_view_tab) {
            self.coop_view_tab = i;
        }
        if self.coop_view_tab == 1 {
            if self.local_coop_integrity.is_none() {
                self.refresh_local_coop_integrity();
            }
            let local_panel = self.build_local_coop_panel();
            let peer_names: Vec<String> = self
                .coop_peers
                .iter()
                .map(|p| {
                    if p.display_name.is_empty() {
                        p.peer_addr.to_string()
                    } else {
                        p.display_name.clone()
                    }
                })
                .collect();
            let transport_str = match self.coop_transport {
                CoopTransportMode::Lan => "lan",
                CoopTransportMode::StunP2p => "p2p",
                CoopTransportMode::Tailscale => "tailscale",
            };
            let current_save = self
                .companion
                .live_state
                .as_ref()
                .map(|r| r.farm_name.clone())
                .unwrap_or_default();
            let mod_hash = self
                .local_coop_integrity
                .as_ref()
                .map(|r| r.mod_pack_hash.clone())
                .unwrap_or_default();
            let actions = {
                let render_ctx = coop_hub_panel::CoopHubRenderCtx {
                    local_peer_id: &self.coop_local_peer_id,
                    local_peer_name: &self.coop_display_name,
                    current_room_name: &self.coop_room_name,
                    current_save_name: &current_save,
                    current_transport_mode: transport_str,
                    current_join_token: &self.p2p_my_code,
                    local_mod_pack_hash: &mod_hash,
                    is_tunnel_connected: self.p2p_handle.is_some() && !self.coop_peers.is_empty(),
                    connected_peer_names: &peer_names,
                    local_panel: Some(&local_panel),
                    local_integrity: self.local_coop_integrity.as_ref(),
                };
                coop_hub_panel::render_coop_hub_panel(
                    ui,
                    &mut self.coop_hub_panel,
                    &mut self.coop_hub,
                    &render_ctx,
                )
            };
            self.dispatch_coop_hub_actions(actions);
            return;
        }
        page_header_banner(
            ui,
            PixelIcon::Coop,
            "联机",
            "局域网 / P2P 打洞 / Tailscale 异地组网 · 双人与多人联机 · 版本/加密/Mod 四重握手",
            |_| {},
        );

        egui::ScrollArea::vertical().show(ui, |ui| {
            let full_w = ui.available_width().max(480.0);
            let gap = 8.0;

            // Row 1: 3-column flush Metro tiles for Connection Transport Mode
            if self.p2p_role.is_none() {
                let third = (full_w - gap * 2.0) / 3.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (mode, title, desc) in [
                        (CoopTransportMode::Lan, "局域网直连", "同 Wi-Fi 自动发现房间，零延迟直连"),
                        (CoopTransportMode::StunP2p, "P2P 打洞直连", "免服务器 STUN 穿透，适合圆锥型 NAT"),
                        (CoopTransportMode::Tailscale, "Tailscale 异地组网", "一键登录组网，稳定穿透对称 NAT"),
                    ] {
                        let active = self.coop_transport == mode;
                        let bg = if active { JUNIMO_SOFT } else { CREAM_CARD };
                        let border = if active { JUNIMO_GREEN } else { WOOD_BORDER };
                        let tile_min = ui.cursor().min;
                        metro_tile(ui, third, 82.0, bg, Some(border), |ui| {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, title, 15.0, INK_PRIMARY);
                                if active {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        pixel_badge(ui, "已选", JUNIMO_GREEN, Color32::WHITE);
                                    });
                                }
                            });
                            ui.add_space(4.0);
                            ui.label(RichText::new(desc).size(12.0).color(INK_MUTED));
                        });
                        let resp = ui
                            .interact(
                                egui::Rect::from_min_size(tile_min, Vec2::new(third, 82.0)),
                                egui::Id::new(("coop_mode_tile", title)),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.coop_transport = mode;
                            if mode == CoopTransportMode::Tailscale {
                                self.tailscale.refresh_status();
                            }
                        }
                    }
                });
                ui.add_space(gap);

                // Row 2: Session scale (Duo vs Multiplayer) + Identity + Encryption option
                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_bold_label(ui, "联机人数：", 13.5, INK_PRIMARY);
                        let is_duo = matches!(self.coop_session_mode, CoopSessionMode::Duo);
                        if pixel_chip_button(
                            ui,
                            "双人联机 (1v1)",
                            if is_duo { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                        )
                        .clicked()
                        {
                            self.coop_session_mode = CoopSessionMode::Duo;
                        }
                        if pixel_chip_button(
                            ui,
                            &format!("多人联机 (最多 {} 人)", self.coop_max_players),
                            if !is_duo { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                        )
                        .clicked()
                        {
                            self.coop_session_mode = CoopSessionMode::Multiplayer {
                                max_players: self.coop_max_players,
                            };
                        }
                        if !is_duo {
                            for n in [3u8, 4, 6, 8] {
                                if pixel_chip_button(
                                    ui,
                                    &format!("{n}人"),
                                    if self.coop_max_players == n {
                                        PixelBtnStyle::Gold
                                    } else {
                                        PixelBtnStyle::Parchment
                                    },
                                )
                                .clicked()
                                {
                                    self.coop_max_players = n;
                                    self.coop_session_mode = CoopSessionMode::Multiplayer { max_players: n };
                                }
                            }
                        }
                        ui.add_space(8.0);
                        pixel_checkbox(ui, &mut self.coop_encrypt_traffic, "端到端加密 (X25519 + ChaCha20-Poly1305)");
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(i18n::localize_str("我的昵称：").as_ref()).size(12.5).color(INK_MUTED));
                        ui.add_sized(
                            Vec2::new(150.0, 26.0),
                            egui::TextEdit::singleline(&mut self.coop_display_name).hint_text(i18n::localize_str("农场主").as_ref()),
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new(i18n::localize_str("房间名（房主可见）：").as_ref()).size(12.5).color(INK_MUTED));
                        ui.add_sized(
                            Vec2::new(190.0, 26.0),
                            egui::TextEdit::singleline(&mut self.coop_room_name).hint_text(i18n::localize_str("默认使用昵称命名").as_ref()),
                        );
                    });
                });
                ui.add_space(gap);
            }

            // Tailscale Integration Card (Sign In, status, online peers)
            if self.coop_transport == CoopTransportMode::Tailscale {
                let ts_snap = self.tailscale.snapshot.clone();
                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_bold_label(ui, "Tailscale 异地组网", 15.0, INK_PRIMARY);
                        pixel_badge(
                            ui,
                            ts_snap.backend.label(),
                            if ts_snap.backend == TailscaleBackend::NotFound { BERRY_SOFT } else { HONEY_SOFT },
                            if ts_snap.backend == TailscaleBackend::NotFound { BERRY_WARN } else { WOOD_DARK },
                        );
                        match &ts_snap.state {
                            TailscaleState::Running => {
                                let ip_txt = ts_snap
                                    .self_ip
                                    .map(|ip| format!("已在线 · {ip}"))
                                    .unwrap_or_else(|| "已在线".into());
                                pixel_badge(ui, &ip_txt, JUNIMO_SOFT, JUNIMO_LO);
                            }
                            TailscaleState::WaitingForSignIn { .. } => {
                                pixel_badge(ui, "等待浏览器授权…", HONEY_SOFT, WOOD_DARK);
                            }
                            TailscaleState::LoggedOut => {
                                pixel_badge(ui, "未登录", BERRY_SOFT, BERRY_LO);
                            }
                            TailscaleState::NotInstalled => {
                                pixel_badge(ui, "需安装或打包内嵌 tsnet", BERRY_SOFT, BERRY_LO);
                            }
                            TailscaleState::Error(e) => {
                                pixel_badge(ui, e, BERRY_SOFT, BERRY_LO);
                            }
                            TailscaleState::Unknown => {
                                pixel_badge(ui, "检测中…", PARCHMENT_DIM, INK_MUTED);
                            }
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ts_snap.state == TailscaleState::Running {
                                if pixel_chip_button(ui, "退出登录", PixelBtnStyle::Red).clicked() {
                                    self.tailscale.logout();
                                }
                            } else if ts_snap.backend != TailscaleBackend::NotFound {
                                if pixel_button(ui, "Tailscale 登录 (Sign In)", PixelBtnStyle::Green).clicked() {
                                    self.tailscale_opened_url.clear();
                                    self.tailscale.start_sign_in();
                                }
                            } else if pixel_chip_button(ui, "下载 Tailscale", PixelBtnStyle::Gold).clicked() {
                                open_url_in_browser("https://tailscale.com/download");
                            }
                            if pixel_chip_button(ui, "刷新", PixelBtnStyle::Parchment).clicked() {
                                self.tailscale.redetect();
                            }
                        });
                    });

                    if let TailscaleState::WaitingForSignIn { ref auth_url } = ts_snap.state {
                        ui.add_space(6.0);
                        stardew_card(ui, HONEY_SOFT, JUNIMO_GREEN, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(i18n::localize_str("请在浏览器完成 Tailscale Sign In 授权：").as_ref()).size(12.5).color(INK_PRIMARY));
                                if pixel_chip_button(ui, "打开登录页", PixelBtnStyle::Green).clicked() {
                                    open_url_in_browser(auth_url);
                                }
                                if pixel_chip_button(ui, "复制链接", PixelBtnStyle::Gold).clicked() {
                                    ui.ctx().copy_text(auth_url.clone());
                                    self.set_status("已复制 Tailscale 登录链接", false);
                                }
                            });
                            ui.label(RichText::new(auth_url).size(11.5).color(INK_MUTED));
                        });
                    } else if ts_snap.backend == TailscaleBackend::NotFound {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(i18n::localize_str("未检测到系统 Tailscale 或内嵌 junimobox-tsnet 组件。安装 Tailscale 客户端或使用 tsnet_helper 编译内嵌组件后点击「刷新」即可一键 Sign In 组网。").as_ref())
                                .size(12.0)
                                .color(INK_MUTED),
                        );
                    } else if !ts_snap.peers.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "Tailnet 设备（{} 台，在线 {} 台）：",
                                ts_snap.peers.len(),
                                ts_snap.peers.iter().filter(|p| p.online).count()
                            ))
                            .size(12.0)
                            .color(INK_MUTED),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for peer in ts_snap.peers.iter().take(8) {
                                let lbl = format!(
                                    "{} {} ({})",
                                    if peer.online { "●" } else { "○" },
                                    peer.hostname,
                                    peer.ipv4
                                );
                                if pixel_chip_button(
                                    ui,
                                    &lbl,
                                    if peer.online { PixelBtnStyle::Parchment } else { PixelBtnStyle::Gold },
                                )
                                .clicked()
                                {
                                    self.p2p_peer_input = format!("{}:", peer.ipv4);
                                    self.set_status(format!("已填入 {} 的 Tailscale IP，补全对方端口或粘贴完整 JBOXTS 联机码", peer.hostname), false);
                                }
                            }
                        });
                    }
                });
                ui.add_space(gap);
            }

            // Role Selection (Host / Guest)
            if self.p2p_role.is_none() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    let half = (full_w - gap) * 0.5;
                    let host_sub = match self.coop_transport {
                        CoopTransportMode::Lan => "自动广播局域网房间，好友一键发现加入",
                        CoopTransportMode::Tailscale => "生成 Tailscale 联机码，支持双人/多人加密接入",
                        CoopTransportMode::StunP2p => "生成 STUN 打洞联机码发给好友",
                    };
                    let guest_sub = match self.coop_transport {
                        CoopTransportMode::Lan => "自动搜索附近局域网房间或输入房主码",
                        CoopTransportMode::Tailscale => "填入房主 Tailscale 联机码自动握手直连",
                        CoopTransportMode::StunP2p => "填入房主 JunimoBox 联机码开始打洞",
                    };
                    for (role, title, sub) in [
                        (P2pRole::Host, "我要建房（房主）", host_sub),
                        (P2pRole::Guest, "我要加入（好友）", guest_sub),
                    ] {
                        let tile_min = ui.cursor().min;
                        metro_tile(ui, half, 140.0, CREAM_CARD, Some(WOOD_BORDER), |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add_space(10.0);
                                draw_pixel_icon(ui, PixelIcon::Coop, 3.4);
                                ui.add_space(6.0);
                                pixel_bold_label(ui, title, 17.5, INK_PRIMARY);
                                ui.add_space(4.0);
                                ui.label(RichText::new(sub).size(12.5).color(INK_MUTED));
                            });
                        });
                        let resp = ui
                            .interact(
                                egui::Rect::from_min_size(tile_min, Vec2::new(half, 140.0)),
                                egui::Id::new(("p2p_role_card", title)),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.launch_coop_role(role);
                        }
                    }
                });

                // Nearby LAN Rooms preview even before clicking Guest
                if self.coop_transport == CoopTransportMode::Lan {
                    let rooms = self.coop_lan_scanner.active_rooms();
                    if !rooms.is_empty() {
                        ui.add_space(gap);
                        stardew_panel(ui, |ui| {
                            pixel_bold_label(ui, &format!("附近局域网房间（{}）", rooms.len()), 15.0, INK_PRIMARY);
                            ui.add_space(6.0);
                            for rm in rooms {
                                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                    ui.horizontal(|ui| {
                                        pixel_bold_label(ui, &rm.room_name, 14.0, INK_PRIMARY);
                                        pixel_badge(
                                            ui,
                                            &format!("{}/{} 人", rm.player_count, rm.max_players),
                                            JUNIMO_SOFT,
                                            JUNIMO_GREEN,
                                        );
                                        pixel_badge(
                                            ui,
                                            &format!("{} Mod · v{}", rm.mod_count, rm.app_version),
                                            HONEY_SOFT,
                                            WOOD_DARK,
                                        );
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if pixel_button(ui, "一键加入", PixelBtnStyle::Green).clicked() {
                                                self.launch_coop_role(P2pRole::Guest);
                                                if let Some(h) = &self.p2p_handle {
                                                    h.add_peer(rm.host_addr);
                                                }
                                            }
                                        });
                                    });
                                });
                                ui.add_space(4.0);
                            }
                        });
                    }
                }
                return;
            }

            // Active Session Panel
            stardew_panel(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let role_txt = if self.p2p_role == Some(P2pRole::Host) { "房主模式" } else { "好友模式" };
                    pixel_bold_label(ui, role_txt, 17.0, INK_PRIMARY);
                    pixel_badge(ui, self.coop_transport.label(), HONEY_SOFT, WOOD_DARK);
                    pixel_badge(ui, &self.coop_session_mode.label(), CREAM_CARD, INK_PRIMARY);
                    if !self.p2p_nat_label.is_empty() {
                        pixel_badge(
                            ui,
                            &self.p2p_nat_label,
                            if self.p2p_nat_hard { BERRY_SOFT } else { JUNIMO_SOFT },
                            if self.p2p_nat_hard { BERRY_WARN } else { JUNIMO_GREEN },
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pixel_chip_button(ui, "断开并返回", PixelBtnStyle::Red).clicked() {
                            if let Some(h) = self.p2p_handle.take() {
                                h.stop();
                            }
                            self.p2p_role = None;
                            self.p2p_my_code.clear();
                            self.p2p_connected_hint = None;
                            self.peer_mods = None;
                            self.coop_peers.clear();
                            self.coop_selected_peer = None;
                            self.p2p_incoming_sync_req = None;
                            self.p2p_transfer_progress = None;
                        }
                    });
                });

                ui.add_space(10.0);

                if !self.p2p_my_code.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(i18n::localize_str("1. 我的联机码:").as_ref());
                        let mut code_ro: &str = &self.p2p_my_code;
                        ui.add_sized(Vec2::new(280.0, 28.0), egui::TextEdit::singleline(&mut code_ro));
                        if pixel_button(ui, "复制联机码", PixelBtnStyle::Gold).clicked() {
                            ui.ctx().copy_text(self.p2p_my_code.clone());
                            self.set_status("已复制 JunimoBox 联机码", false);
                        }
                    });
                    ui.add_space(8.0);
                    let need_peer_input = self.p2p_role == Some(P2pRole::Guest)
                        || self.coop_transport == CoopTransportMode::StunP2p;
                    if need_peer_input {
                        ui.horizontal(|ui| {
                            let lbl = if self.p2p_role == Some(P2pRole::Host) {
                                "2. 添加好友码:"
                            } else {
                                "2. 填入房主码:"
                            };
                            ui.label(lbl);
                            ui.add_sized(
                                Vec2::new(280.0, 28.0),
                                egui::TextEdit::singleline(&mut self.p2p_peer_input)
                                    .hint_text(i18n::localize_str("粘贴 JBOX 联机码或 IP:端口…").as_ref()),
                            );
                            let btn_lbl = if self.p2p_role == Some(P2pRole::Host) {
                                "添加并握手"
                            } else {
                                "连接并握手"
                            };
                            if pixel_button(ui, btn_lbl, PixelBtnStyle::Green).clicked() {
                                if let Some(addr) = decode_peer_code(&self.p2p_peer_input) {
                                    if let Some(h) = &self.p2p_handle {
                                        h.add_peer(addr);
                                    }
                                    self.p2p_peer_input.clear();
                                } else {
                                    self.set_status("联机码或 IP:端口 格式无效", true);
                                }
                            }
                        });
                    }
                }

                // LAN Guest room discovery inside active session
                if self.p2p_role == Some(P2pRole::Guest) && self.coop_transport == CoopTransportMode::Lan {
                    let rooms = self.coop_lan_scanner.active_rooms();
                    if !rooms.is_empty() {
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(i18n::localize_str("发现局域网房间：").as_ref()).size(12.5).color(INK_MUTED));
                            for rm in rooms {
                                if pixel_chip_button(
                                    ui,
                                    &format!("{} ({}/{})", rm.room_name, rm.player_count, rm.max_players),
                                    PixelBtnStyle::Green,
                                )
                                .clicked()
                                {
                                    if let Some(h) = &self.p2p_handle {
                                        h.add_peer(rm.host_addr);
                                    }
                                }
                            }
                        });
                    }
                }

                ui.add_space(10.0);
                stardew_card(
                    ui,
                    if self.p2p_connected_hint.is_some() { JUNIMO_SOFT } else { WARM_SURFACE },
                    WOOD_BORDER,
                    |ui| {
                        pixel_bold_label(ui, &self.p2p_status, 14.0, INK_PRIMARY);
                        if let Some(hint) = &self.p2p_connected_hint {
                            ui.label(hint);
                        }
                    },
                );
            });

            // Handshake & Multi-Peer Roster Panel (Version / Crypto / Mods / Admission)
            if !self.coop_peers.is_empty() {
                ui.add_space(gap);
                let peers_snapshot = self.coop_peers.clone();
                let is_host = self.p2p_role == Some(P2pRole::Host);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        pixel_bold_label(
                            ui,
                            &format!("联机握手与成员确认（{} 位）", peers_snapshot.len()),
                            16.0,
                            INK_PRIMARY,
                        );
                    });
                    ui.add_space(8.0);
                    for peer in peers_snapshot {
                        let card_bg = if peer.admitted {
                            JUNIMO_SOFT
                        } else if peer.version_check.status == CheckStatus::Fail
                            || peer.crypto_check.status == CheckStatus::Fail
                        {
                            BERRY_SOFT
                        } else {
                            CREAM_CARD
                        };
                        stardew_card(ui, card_bg, WOOD_BORDER, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                pixel_bold_label(
                                    ui,
                                    &format!("{} ({})", peer.display_name, peer.platform),
                                    14.5,
                                    INK_PRIMARY,
                                );
                                pixel_badge(
                                    ui,
                                    &format!("{} · {} ms", peer.peer_addr, peer.rtt_ms),
                                    CREAM_CARD,
                                    INK_MUTED,
                                );
                                if peer.admitted {
                                    pixel_badge(ui, "✓ 已放行联机", JUNIMO_GREEN, Color32::WHITE);
                                } else {
                                    pixel_badge(ui, "等待握手/准入", HONEY_SOFT, WOOD_DARK);
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if is_host {
                                        if pixel_chip_button(ui, "踢出", PixelBtnStyle::Red).clicked() {
                                            if let Some(h) = &self.p2p_handle {
                                                h.kick_peer(peer.peer_addr, "房主移出了该成员");
                                            }
                                        }
                                        if !peer.admitted
                                            && peer.version_check.status != CheckStatus::Fail
                                            && peer.crypto_check.status == CheckStatus::Pass
                                            && pixel_chip_button(ui, "放行加入", PixelBtnStyle::Green).clicked() {
                                                if let Some(h) = &self.p2p_handle {
                                                    h.approve_peer(peer.peer_addr);
                                                }
                                            }
                                    }
                                    if peer.remote_mods.is_some() {
                                        let selected = self.coop_selected_peer == Some(peer.peer_addr);
                                        if pixel_chip_button(
                                            ui,
                                            if selected { "正在查看 Mod" } else { "查看 Mod 差异" },
                                            if selected { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                                        )
                                        .clicked()
                                        {
                                            self.coop_selected_peer = Some(peer.peer_addr);
                                            self.peer_mods = peer.remote_mods.clone();
                                        }
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                for (prefix, item) in [
                                    ("① 版本", &peer.version_check),
                                    ("② 加密", &peer.crypto_check),
                                    ("③ Mod", &peer.mods_check),
                                ] {
                                    let (bg, fg, icon) = match item.status {
                                        CheckStatus::Pass => (JUNIMO_SOFT, JUNIMO_GREEN, "✓"),
                                        CheckStatus::Warn => (HONEY_SOFT, WOOD_DARK, "⚠"),
                                        CheckStatus::Fail => (BERRY_SOFT, BERRY_WARN, "✕"),
                                        CheckStatus::Pending => (PARCHMENT_DIM, INK_MUTED, "…"),
                                    };
                                    pixel_badge(ui, &format!("{prefix} {icon} {}", item.summary), bg, fg);
                                }
                            });
                            if let Some(ref rej) = peer.rejected_reason {
                                ui.add_space(4.0);
                                ui.label(RichText::new(format!("拒绝原因：{rej}")).size(12.0).color(BERRY_WARN));
                            }
                        });
                        ui.add_space(6.0);
                    }
                });
            }

            // Host Mutual-Consent Banner for Incoming Encrypted Mod Transfer Request
            if let Some((req_peer, req_ids)) = self.p2p_incoming_sync_req.clone() {
                ui.add_space(10.0);
                stardew_card(ui, HONEY_SOFT, JUNIMO_GREEN, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_badge(ui, "加密直连同步请求", JUNIMO_GREEN, Color32::WHITE);
                        pixel_bold_label(
                            ui,
                            &format!("成员 {req_peer} 请求通过加密通道获取 {} 个缺失 Mod，是否同意发送？", req_ids.len()),
                            14.0,
                            INK_PRIMARY,
                        );
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if pixel_button(ui, "同意并加密发送", PixelBtnStyle::Green).clicked() {
                            let mut to_send = Vec::new();
                            for uid in &req_ids {
                                if let Some(m) = self.mods.iter().find(|m| {
                                    m.unique_ids.iter().any(|u| u.eq_ignore_ascii_case(uid))
                                        || m.name.eq_ignore_ascii_case(uid)
                                }) {
                                    to_send.push((m.name.clone(), m.path.clone()));
                                }
                            }
                            if let Some(h) = &self.p2p_handle {
                                h.approve_mod_sync(req_peer, to_send);
                            }
                            self.p2p_incoming_sync_req = None;
                        }
                        if pixel_button(ui, "拒绝", PixelBtnStyle::Red).clicked() {
                            if let Some(h) = &self.p2p_handle {
                                h.reject_mod_sync(req_peer);
                            }
                            self.p2p_incoming_sync_req = None;
                        }
                    });
                });
            }

            if let Some((_peer, ref mname, ratio, sending)) = self.p2p_transfer_progress.clone() {
                ui.add_space(8.0);
                let dir_txt = if sending { "加密直连发送中" } else { "加密直连接收中" };
                pixel_progress_bar(ui, ratio, &format!("{dir_txt}：{mname} ({:.0}%)", ratio * 100.0), JUNIMO_GREEN);
            }

            // Clean-room JunimoBox-to-JunimoBox Mod Consistency & Content-Hash Checker
            if let Some(remote_mods) = self.peer_mods.clone() {
                ui.add_space(12.0);
                let local_mods = self.build_local_peer_mods();
                let diff = compute_mod_diff(&local_mods, &remote_mods);
                let target_peer = self
                    .coop_selected_peer
                    .or_else(|| self.coop_peers.first().map(|p| p.peer_addr));

                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Chest, 2.2);
                        pixel_bold_label(ui, "双方 Mod 内容与一致性校验", 16.0, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if diff.is_identical() {
                                pixel_badge(ui, &format!("✓ 完全一致 ({} 个)", local_mods.len()), JUNIMO_SOFT, JUNIMO_LO);
                            } else {
                                if pixel_chip_button(ui, "一键对齐本地开关", PixelBtnStyle::Gold).clicked() {
                                    self.align_local_profile_to_remote(&remote_mods);
                                }
                                if !diff.missing_locally.is_empty() {
                                    if let Some(tp) = target_peer {
                                        if pixel_chip_button(
                                            ui,
                                            &format!("加密直连拉取缺失 ({})", diff.missing_locally.len()),
                                            PixelBtnStyle::Green,
                                        )
                                        .clicked()
                                        {
                                            let req_ids: Vec<String> = diff
                                                .missing_locally
                                                .iter()
                                                .map(|m| m.unique_id.clone())
                                                .collect();
                                            if let Some(h) = &self.p2p_handle {
                                                h.request_mod_sync(tp, req_ids);
                                            }
                                        }
                                    }
                                }
                                pixel_badge(
                                    ui,
                                    &format!(
                                        "缺 {} · 多 {} · 版本差 {} · 内容差 {}",
                                        diff.missing_locally.len(),
                                        diff.extra_locally.len(),
                                        diff.version_mismatch.len(),
                                        diff.content_mismatch.len()
                                    ),
                                    BERRY_SOFT,
                                    BERRY_WARN,
                                );
                            }
                        });
                    });

                    ui.add_space(8.0);
                    if diff.is_identical() {
                        ui.label(
                            RichText::new(i18n::localize_str("双方已启用的 Mod 清单、版本与内容哈希完全一致，可以直接进游戏联机。").as_ref())
                                .size(13.0)
                                .color(JUNIMO_GREEN),
                        );
                    } else {
                        if !diff.missing_locally.is_empty() {
                            ui.horizontal(|ui| {
                                pixel_bold_label(
                                    ui,
                                    &format!("我缺少的 Mod（{} 个）", diff.missing_locally.len()),
                                    14.0,
                                    BERRY_WARN,
                                );
                                if pixel_chip_button(ui, "一键补齐缺失 Mod", PixelBtnStyle::Green).clicked() {
                                    let mut queued = 0usize;
                                    for m in &diff.missing_locally {
                                        let nid = m
                                            .nexus_id
                                            .or_else(|| lookup_known_prereq_nexus_id(&m.name))
                                            .or_else(|| lookup_known_prereq_nexus_id(&m.unique_id));
                                        if let Some(id) = nid {
                                            self.batch_update_queue.push_back((m.name.clone(), id));
                                            queued += 1;
                                        }
                                    }
                                    if queued > 0 {
                                        self.pump_batch_update_queue();
                                        self.set_status(format!("已加入 {queued} 个缺失 Mod 到下载队列"), false);
                                    } else {
                                        self.set_status("缺失 Mod 未包含 Nexus ID，可使用上方加密直连拉取", true);
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            for m in &diff.missing_locally {
                                ui.label(format!("• {} (v{} · {})", m.name, m.version, m.unique_id));
                            }
                            ui.add_space(8.0);
                        }

                        if !diff.extra_locally.is_empty() {
                            let mut disable_extras = false;
                            ui.horizontal(|ui| {
                                pixel_bold_label(
                                    ui,
                                    &format!("我多出的 Mod（{} 个）", diff.extra_locally.len()),
                                    14.0,
                                    WOOD_DARK,
                                );
                                if pixel_chip_button(ui, "临时关闭多余项", PixelBtnStyle::Gold).clicked() {
                                    disable_extras = true;
                                }
                            });
                            ui.add_space(4.0);
                            for m in &diff.extra_locally {
                                ui.label(format!("• {} (v{})", m.name, m.version));
                            }
                            if disable_extras {
                                let extra_ids: HashSet<String> = diff
                                    .extra_locally
                                    .iter()
                                    .map(|m| m.unique_id.to_lowercase())
                                    .collect();
                                let to_disable: Vec<String> = self
                                    .mods
                                    .iter()
                                    .filter(|m| {
                                        m.unique_ids.iter().any(|u| extra_ids.contains(&u.to_lowercase()))
                                            || extra_ids.contains(&m.dir_name.to_lowercase())
                                    })
                                    .map(|m| m.dir_name.clone())
                                    .collect();
                                for d in to_disable {
                                    self.profiles.set_enabled_in_active(&d, false);
                                }
                                self.reload_mods();
                                self.set_status("已临时关闭对方未安装的多余 Mod", false);
                            }
                            ui.add_space(8.0);
                        }

                        if !diff.version_mismatch.is_empty() {
                            pixel_bold_label(
                                ui,
                                &format!("版本不一致（{} 个）", diff.version_mismatch.len()),
                                14.0,
                                WOOD_DARK,
                            );
                            for (rm, local_ver) in &diff.version_mismatch {
                                ui.label(format!("• {}：本地 v{} ⇄ 对方 v{}", rm.name, local_ver, rm.version));
                            }
                            ui.add_space(6.0);
                        }

                        if !diff.content_mismatch.is_empty() {
                            pixel_bold_label(
                                ui,
                                &format!("文件内容哈希不一致（{} 个）", diff.content_mismatch.len()),
                                14.0,
                                BERRY_WARN,
                            );
                            for (rm, local_hash) in &diff.content_mismatch {
                                ui.label(format!(
                                    "• {} (v{})：本地 #{} ⇄ 对方 #{}",
                                    rm.name, rm.version, local_hash, rm.content_hash
                                ));
                            }
                        }
                    }
                });
            }
        });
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

    fn render_presets_view(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            stardew_panel(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized(Vec2::new(190.0, 28.0), egui::TextEdit::singleline(&mut self.new_preset_name).hint_text(i18n::localize_str("预设名称").as_ref()));
                    ui.add_sized(Vec2::new(200.0, 28.0), egui::TextEdit::singleline(&mut self.new_preset_desc).hint_text(i18n::localize_str("简短备注").as_ref()));
                    if pixel_chip_button(ui, "选当前已开", PixelBtnStyle::Parchment).clicked() {
                        self.preset_selected_dirs = self.mods.iter().filter(|m| m.enabled).map(|m| m.dir_name.clone()).collect();
                    }
                    if pixel_button(ui, &format!("生成 ({})", self.preset_selected_dirs.len()), PixelBtnStyle::Green).clicked()
                        && !self.new_preset_name.trim().is_empty()
                        && !self.preset_selected_dirs.is_empty()
                    {
                        let sel: Vec<&ModEntry> = self.mods.iter().filter(|m| self.preset_selected_dirs.contains(&m.dir_name)).collect();
                        let p = self.preset_store.create_from_selection(self.new_preset_name.trim().to_string(), self.new_preset_desc.trim().to_string(), &sel);
                        if let Ok(c) = encode_preset_share_code(&p) {
                            self.last_exported_preset_code = c;
                        }
                        self.new_preset_name.clear();
                        self.new_preset_desc.clear();
                        self.set_status("预设已生成", false);
                    }
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical().id_salt("preset_pick").max_height(95.0).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for m in &self.mods {
                            let mut c = self.preset_selected_dirs.contains(&m.dir_name);
                            if pixel_checkbox(ui, &mut c, &m.name).changed() {
                                if c {
                                    self.preset_selected_dirs.insert(m.dir_name.clone());
                                } else {
                                    self.preset_selected_dirs.remove(&m.dir_name);
                                }
                            }
                        }
                    });
                });
            });

            ui.add_space(10.0);

            stardew_panel(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized(Vec2::new(ui.available_width() - 220.0, 28.0), egui::TextEdit::singleline(&mut self.preset_import_code).hint_text(i18n::localize_str("粘贴分享码导入…").as_ref()));
                    if pixel_button(ui, "导入码", PixelBtnStyle::Green).clicked() && !self.preset_import_code.trim().is_empty() {
                        match decode_preset_share_code(&self.preset_import_code) {
                            Ok(p) => {
                                self.preset_store.presets.retain(|x| x.name != p.name);
                                self.preset_store.presets.push(p.clone());
                                self.preset_store.save();
                                self.preset_import_code.clear();
                                self.apply_preset(&p);
                            }
                            Err(e) => self.set_status(e, true),
                        }
                    }
                    if pixel_button(ui, "导文件", PixelBtnStyle::Parchment).clicked() {
                        if let Some(f) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                            if let Ok(p) = import_preset_from_file(&f) {
                                self.preset_store.presets.push(p.clone());
                                self.preset_store.save();
                                self.apply_preset(&p);
                            }
                        }
                    }
                });
                if !self.preset_missing_mods.is_empty() {
                    ui.add_space(6.0);
                    for (name, nid) in self.preset_missing_mods.clone() {
                        ui.horizontal(|ui| {
                            ui.label(format!("缺失：{name}"));
                            if pixel_chip_button(ui, "补齐下载", PixelBtnStyle::Gold).clicked() {
                                self.trigger_mod_update(name, nid);
                            }
                        });
                    }
                }
            });

            ui.add_space(10.0);
            let mut apply_target = None;
            let mut del_target = None;
            for p in self.preset_store.presets.clone() {
                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                    ui.horizontal(|ui| {
                        pixel_bold_label(ui, &format!("{} ({} Mod)", p.name, p.mods.len()), 14.5, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "删除", PixelBtnStyle::Red).clicked() {
                                del_target = Some(p.name.clone());
                            }
                            if pixel_chip_button(ui, "导出", PixelBtnStyle::Parchment).clicked() {
                                if let Some(sp) = rfd::FileDialog::new().set_file_name(format!("{}.junimopreset.json", p.name)).save_file() {
                                    let _ = export_preset_to_file(&p, &sp);
                                }
                            }
                            if pixel_chip_button(ui, "复制码", PixelBtnStyle::Gold).clicked() {
                                if let Ok(c) = encode_preset_share_code(&p) {
                                    ui.ctx().copy_text(c.clone());
                                    self.last_exported_preset_code = c;
                                    self.set_status("已复制预设分享码", false);
                                }
                            }
                            if pixel_chip_button(ui, "应用", PixelBtnStyle::Green).clicked() {
                                apply_target = Some(p.clone());
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }
            if let Some(p) = apply_target {
                self.apply_preset(&p);
            }
            if let Some(n) = del_target {
                self.preset_store.delete_by_name(&n);
            }
        });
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

    fn archive_matching_existing_mod_before_install(&self, incoming_path: &Path) {
        let stem = incoming_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_lowercase();
        if stem.is_empty() {
            return;
        }
        for m in &self.mods {
            let dn = m.dir_name.to_lowercase();
            let mn = m.name.to_lowercase();
            if stem == dn || stem.contains(&dn) || dn.contains(&stem) || stem.contains(&mn) {
                let mkey = m
                    .unique_ids
                    .first()
                    .cloned()
                    .unwrap_or_else(|| m.dir_name.clone());
                let _ = archive_mod_version(&mkey, &m.version, &m.path);
            }
        }
    }

    fn render_guide_view(&mut self, ui: &mut egui::Ui) {
        let app_icon_id = self.ensure_app_icon_texture(ui.ctx());

        egui::ScrollArea::vertical()
            .id_salt("settings_about_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let full_w = ui.available_width().max(520.0);
                let gap = 10.0;

                // ================================================================

                // 2. SCROLLABLE CATEGORIZED SETTINGS (Uniform 100% Width Cards)
                // ================================================================
                let categories: [(usize, &str, &str); 7] = [
                    (0, "常规与语言", "界面语言、输入法、翻译与导入"),
                    (1, "文件与路径", "默认保存目录、便携模式、游戏与云同步"),
                    (2, "外观与主题", "主题引擎切换与性能图表"),
                    (3, "伴侣与工具", "Companion 网关、VFS、上帝与调试"),
                    (4, "网络、百科与更新", "维基直连/代理、多源聚合、自定义维基与 Nexus"),
                    (5, "日志与诊断", "运行日志记录与一键回滚"),
                    (6, "关于与致谢", "版本信息、更新日志、GitHub 与开源协议"),
                ];

                // 3x2 flush equal-width category selector tiles
                let cols = 3usize;
                let tile_w = (full_w - 8.0 * (cols as f32 - 1.0)) / cols as f32;
                for row in categories.chunks(cols) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        for &(idx, title, desc) in row {
                            let active = self.settings_category == idx;
                            let bg = if active { JUNIMO_SOFT } else { CREAM_CARD };
                            let border = if active { JUNIMO_GREEN } else { WOOD_BORDER };
                            let tile_min = ui.cursor().min;
                            metro_tile(ui, tile_w, 68.0, bg, Some(border), |ui| {
                                ui.horizontal(|ui| {
                                    pixel_bold_label(ui, title, 14.5, INK_PRIMARY);
                                    if active {
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            pixel_badge(ui, "当前", JUNIMO_GREEN, Color32::WHITE);
                                        });
                                    }
                                });
                                ui.add_space(3.0);
                                ui.label(RichText::new(crate::i18n::localize_str(desc).as_ref()).size(11.5).color(INK_MUTED));
                            });
                            let resp = ui
                                .interact(
                                    egui::Rect::from_min_size(tile_min, Vec2::new(tile_w, 68.0)),
                                    egui::Id::new(("settings_cat_tile", idx)),
                                    egui::Sense::click(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if resp.clicked() {
                                self.settings_category = idx;
                            }
                        }
                    });
                    ui.add_space(8.0);
                }

                ui.add_space(4.0);

                // Helper closure enforcing identical uniform width `full_w` for every settings card
                let card_inner_w = (full_w - 28.0).max(460.0);
                let uniform_card = |ui: &mut egui::Ui, add_contents: &mut dyn FnMut(&mut egui::Ui)| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(full_w, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_min_width(full_w);
                            stardew_panel(ui, |ui| {
                                ui.set_min_width(card_inner_w);
                                add_contents(ui);
                            });
                        },
                    );
                };

                // Clear category banner for the active settings group
                let (cat_title, cat_desc) = categories
                    .get(self.settings_category)
                    .map(|&(_, t, d)| (t, d))
                    .unwrap_or(("常规与语言", "界面语言、输入法、翻译与导入"));
                let cat_icon = match self.settings_category {
                    0 => PixelIcon::Book,
                    1 => PixelIcon::SaveBox,
                    2 => PixelIcon::Sparkle,
                    3 => PixelIcon::Junimo,
                    4 => PixelIcon::Chest,
                    _ => PixelIcon::Scroll,
                };
                stardew_card(ui, HONEY_SOFT, WOOD_BORDER, |ui| {
                    ui.set_min_width((full_w - 28.0).max(460.0));
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, cat_icon, 2.2);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            pixel_bold_label(ui, cat_title, 16.0, INK_PRIMARY);
                            ui.label(RichText::new(crate::i18n::localize_str(cat_desc).as_ref()).size(12.0).color(INK_MUTED));
                        });
                    });
                });
                ui.add_space(gap);

                match self.settings_category {
                    // Category 0: General & Language
                    0 => {
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "界面语言 (Language)", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let cur_lang = i18n::active_lang();
                                    if pixel_chip_button(ui, "切换语言", PixelBtnStyle::Gold).clicked() {
                                        self.show_lang_modal = true;
                                    }
                                    ui.add_space(4.0);
                                    ui.label(RichText::new(cur_lang.label()).size(13.0).color(INK_PRIMARY));
                                    let (flag_rect, _) = ui.allocate_exact_size(Vec2::new(24.0, 16.0), egui::Sense::hover());
                                    paint_pixel_flag(ui.painter(), flag_rect, cur_lang);
                                });
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "界面音效（星露谷像素风提示音）", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.enable_ui_sfx).clicked() {
                                        self.config.enable_ui_sfx = !self.config.enable_ui_sfx;
                                        set_sfx_enabled(self.config.enable_ui_sfx);
                                        self.config.save();
                                        if self.config.enable_ui_sfx {
                                            play_sfx(Sfx::JunimoChirp);
                                        }
                                    }
                                    if pixel_chip_button(ui, "试听祝尼魔音效", PixelBtnStyle::Gold).clicked() {
                                        play_sfx(Sfx::JunimoChirp);
                                    }
                                });
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "鼠标悬浮按钮显示快捷键", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.show_hover_shortcuts).clicked() {
                                        self.config.show_hover_shortcuts = !self.config.show_hover_shortcuts;
                                        self.config.save();
                                    }
                                    ui.label(
                                        RichText::new(if self.config.show_hover_shortcuts {
                                            "已开启（显示在标签右侧）"
                                        } else {
                                            "已关闭"
                                        })
                                        .size(12.5)
                                        .color(INK_MUTED),
                                    );
                                });
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "启动游戏自动切换英文输入法", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.auto_switch_english_ime).clicked() {
                                        self.config.auto_switch_english_ime = !self.config.auto_switch_english_ime;
                                        self.config.save();
                                    }
                                    ui.label(
                                        RichText::new(if self.config.auto_switch_english_ime {
                                            "已开启（防拼音误触）"
                                        } else {
                                            "已关闭"
                                        })
                                        .size(12.5)
                                        .color(INK_MUTED),
                                    );
                                });
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "Mod 名称与设置项中文翻译（可选）", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.auto_translate_zh).clicked() {
                                        self.config.auto_translate_zh = !self.config.auto_translate_zh;
                                        self.config.save();
                                    }
                                    ui.label(
                                        RichText::new(if self.config.auto_translate_zh {
                                            "已开启（保留原文）"
                                        } else {
                                            "默认关闭"
                                        })
                                        .size(12.5)
                                        .color(INK_MUTED),
                                    );
                                });
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "导入 Mod 默认方式与版本保留", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pixel_chip_button(
                                        ui,
                                        "直接打开文件树",
                                        if self.config.import_prefer_file_tree { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                    {
                                        self.config.import_prefer_file_tree = true;
                                        self.config.save();
                                    }
                                    if pixel_chip_button(
                                        ui,
                                        "打开拖拽弹窗（推荐）",
                                        if !self.config.import_prefer_file_tree { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                    {
                                        self.config.import_prefer_file_tree = false;
                                        self.config.save();
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            if pixel_checkbox(ui, &mut self.config.keep_old_mod_version, "安装/更新 Mod 时自动归档保留旧版本（支持版本管理器随时切换）")
                                .changed()
                            {
                                self.config.save();
                            }
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "新手引导与功能导览", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pixel_chip_button(ui, "重新打开开机引导", PixelBtnStyle::Gold).clicked() {
                                        self.open_onboarding();
                                    }
                                    if pixel_chip_button(ui, "开始功能导览", PixelBtnStyle::Green).clicked() {
                                        self.start_feature_tour();
                                    }
                                });
                            });
                        });
                    }

                    // Category 1: Files, Default Save Dir & Paths
                    1 => {
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "默认保存目录（截图 / 延时摄影 / 导出文件）", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pixel_chip_button(ui, "更改目录", PixelBtnStyle::Green).clicked() {
                                        if let Some(dir) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择 JunimoBox 默认保存目录").as_ref())
                                            .pick_folder()
                                        {
                                            self.config.default_save_dir = Some(dir);
                                            self.config.save();
                                            self.set_status("已更新默认保存目录", false);
                                        }
                                    }
                                    if let Some(ref d) = self.config.default_save_dir {
                                        if pixel_chip_button(ui, "打开目录", PixelBtnStyle::Parchment).clicked() {
                                            Self::open_in_finder(d);
                                        }
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            let dir_txt = self
                                .config
                                .default_save_dir
                                .as_ref()
                                .map(|d| d.display().to_string())
                                .unwrap_or_else(|| "尚未设置（首次保存截图或导出文件时将引导您选择）".into());
                            ui.label(RichText::new(format!("当前路径：{dir_txt}")).size(12.5).color(INK_MUTED));
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            let portable = AppConfig::is_portable_active();
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "便携模式", 15.5, INK_PRIMARY);
                                pixel_badge(ui, if portable { "已开启" } else { "本机模式" }, HONEY_SOFT, WOOD_DARK);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if portable {
                                        if pixel_chip_button(ui, "关闭便携", PixelBtnStyle::Red).clicked() {
                                            match AppConfig::disable_portable_mode() {
                                                Ok(_) => self.show_important_notice("已关闭便携模式", "数据目录已切回本机默认位置，重启 JunimoBox 后生效。", false),
                                                Err(e) => self.show_important_notice("关闭便携模式失败", e, true),
                                            }
                                        }
                                    } else if pixel_chip_button(ui, "开启便携", PixelBtnStyle::Green).clicked() {
                                        match AppConfig::enable_portable_mode() {
                                            Ok(dir) => {
                                                self.config.save();
                                                self.show_important_notice(
                                                    "已开启便携模式",
                                                    format!("配置、方案与备份已保存在应用包内部：
{}", dir.display()),
                                                    false,
                                                );
                                            }
                                            Err(e) => self.show_important_notice("开启便携模式失败", e, true),
                                        }
                                    }
                                });
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            pixel_bold_label(ui, "游戏与存档管理", 15.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            let mut switch = None;
                            for g in &self.config.games {
                                let cur = self.config.active_game_id.as_deref() == Some(&g.id);
                                ui.horizontal(|ui| {
                                    pixel_badge(ui, g.kind.label(), if cur { JUNIMO_SOFT } else { WARM_SURFACE }, INK_PRIMARY);
                                    ui.label(&g.name);
                                    if !cur && pixel_chip_button(ui, "切换", PixelBtnStyle::Parchment).clicked() {
                                        switch = Some((g.id.clone(), g.game_dir.clone()));
                                    }
                                });
                            }
                            if let Some((id, d)) = switch {
                                self.config.active_game_id = Some(id);
                                self.config.game_dir = Some(d.clone());
                                self.config.save();
                                self.paths = GamePaths::from_game_dir(d);
                                if self.config.enable_companion_mod {
                                    self.apply_companion_install_toggle();
                                } else {
                                    self.refresh_companion_status_and_cache();
                                }
                                self.reload_mods();
                            }
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                if pixel_button(ui, "+ Steam 游戏", PixelBtnStyle::Parchment).clicked() {
                                    self.add_game_folder_dialog(GameKind::Steam);
                                }
                                if pixel_button(ui, "+ 非 Steam 游戏", PixelBtnStyle::Parchment).clicked() {
                                    self.add_game_folder_dialog(GameKind::Standalone);
                                }
                                if pixel_button(ui, "+ 额外存档位置", PixelBtnStyle::Gold).clicked() {
                                    self.add_extra_save_dir_dialog();
                                }
                            });
                        });
                        ui.add_space(gap);

                        ui.allocate_ui_with_layout(Vec2::new(full_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_min_width(full_w);
                            self.render_cloud_sync_panel(ui);
                        });
                    }

                    // Category 2: Appearance & Themes
                    2 => {
                        ui.allocate_ui_with_layout(Vec2::new(full_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_min_width(full_w);
                            self.render_home_layout_settings_panel(ui);
                        });
                        ui.add_space(gap);
                        ui.allocate_ui_with_layout(Vec2::new(full_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_min_width(full_w);
                            self.render_theme_settings_panel(ui);
                        });
                        ui.add_space(gap);
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "Mod 性能分析图表（Profiler）", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.show_mod_profiler).clicked() {
                                        self.config.show_mod_profiler = !self.config.show_mod_profiler;
                                        self.config.save();
                                    }
                                    ui.label(
                                        RichText::new(if self.config.show_mod_profiler { "已开启" } else { "已隐藏" })
                                            .size(12.5)
                                            .color(INK_MUTED),
                                    );
                                });
                            });
                        });
                    }

                    // Category 3: Companion & Tools
                    3 => {
                        ui.allocate_ui_with_layout(Vec2::new(full_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_min_width(full_w);
                            self.render_companion_settings_panel(ui);
                        });
                        ui.add_space(gap);
                        ui.allocate_ui_with_layout(Vec2::new(full_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_min_width(full_w);
                            self.render_vfs_and_shortlink_panel(ui);
                        });
                        ui.add_space(gap);
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "上帝模式（作弊模式 · 实时属性与物品发放）", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.god_mode_enabled).clicked() {
                                        if self.config.god_mode_enabled {
                                            self.config.god_mode_enabled = false;
                                            self.config.save();
                                            self.set_status("已关闭上帝模式", false);
                                        } else {
                                            self.show_god_mode_confirm_modal = true;
                                        }
                                    }
                                });
                            });
                        });
                        ui.add_space(gap);
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "内置调试模式（Debug Mode）", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.enable_debug_mode).clicked() {
                                        self.config.enable_debug_mode = !self.config.enable_debug_mode;
                                        self.config.save();
                                    }
                                });
                            });
                        });
                    }

                    // Category 4: Network, Wiki Sources, Nexus & Updates
                    4 => {
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "星露谷百科 · 网络连接与防 403 策略", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let cf_cnt = active_cf_sessions();
                                    if cf_cnt > 0 {
                                        pixel_badge(ui, &format!("已缓存 {cf_cnt} 个 CF 会话"), JUNIMO_SOFT, JUNIMO_LO);
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(i18n::localize_str("选择访问 Stardew Valley Wiki 时是否经过代理：强制直连可绕过脏代理节点导致的 Cloudflare 403 撞盾。").as_ref())
                                    .size(12.0)
                                    .color(INK_MUTED),
                            );
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(i18n::localize_str("连接模式：").as_ref()).size(12.5).color(INK_PRIMARY));
                                for (mode, lbl) in [
                                    (WikiNetworkMode::Auto, "智能模式（优先直连，失败切代理）"),
                                    (WikiNetworkMode::Direct, "强制直连（不经过代理）"),
                                    (WikiNetworkMode::Proxy, "经过代理"),
                                ] {
                                    let active = self.config.wiki_network_mode == mode;
                                    if pixel_chip_button(
                                        ui,
                                        lbl,
                                        if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                    {
                                        self.config.wiki_network_mode = mode;
                                        self.config.save();
                                        self.wiki.sync_config(&self.config);
                                    }
                                }
                            });
                            if self.config.wiki_network_mode != WikiNetworkMode::Direct {
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(i18n::localize_str("自定义代理（可选）：").as_ref()).size(12.5).color(INK_PRIMARY));
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut self.config.wiki_proxy_url)
                                            .desired_width(280.0)
                                            .hint_text(crate::i18n::localize_str("留空则自动使用系统代理，如 http://127.0.0.1:7890").as_ref()),
                                    );
                                    if resp.lost_focus() || resp.changed() {
                                        self.config.save();
                                        self.wiki.sync_config(&self.config);
                                    }
                                });
                            }
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "原生 WebView 闭环验证兜底（触发 CF 403 时拉起系统 WebView）", 13.0, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.wiki_webview_fallback).clicked() {
                                        self.config.wiki_webview_fallback = !self.config.wiki_webview_fallback;
                                        self.config.save();
                                        self.wiki.sync_config(&self.config);
                                    }
                                });
                            });
                            ui.add_space(8.0);
                            let stats = wiki_cache_stats();
                            let mb = stats.total_bytes as f64 / 1_048_576.0;
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "本地离线缓存：{} 个词条 · {} 次搜索 · {} 张图片（{:.2} MB）",
                                        stats.pages, stats.searches, stats.images, mb
                                    ))
                                    .size(12.0)
                                    .color(INK_MUTED),
                                );
                                if pixel_chip_button(ui, "清空百科缓存", PixelBtnStyle::Red).clicked() {
                                    clear_wiki_cache();
                                    self.wiki.clear_memory_cache();
                                    self.set_status("已清空本地百科离线缓存", false);
                                }
                                if pixel_chip_button(ui, "清除 CF 会话", PixelBtnStyle::Parchment).clicked() {
                                    clear_cf_sessions();
                                    self.set_status("已清除所有域名的 Cloudflare 验证会话", false);
                                }
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            pixel_bold_label(ui, "星露谷百科 · 维基源与聚合模式", 15.5, INK_PRIMARY);
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(i18n::localize_str("默认开启聚合模式：搜索后同时检索所有启用的维基源，同名词条自动合并并支持在词条内自由切换不同维基版本。").as_ref())
                                    .size(12.0)
                                    .color(INK_MUTED),
                            );
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(i18n::localize_str("展示模式：").as_ref()).size(12.5).color(INK_PRIMARY));
                                for (mode, lbl) in [
                                    (WikiDisplayMode::Aggregate, "聚合模式（合并多维基同名词条）"),
                                    (WikiDisplayMode::Selected, "指定源模式（仅展示勾选源）"),
                                ] {
                                    let active = self.config.wiki_display_mode == mode;
                                    if pixel_chip_button(
                                        ui,
                                        lbl,
                                        if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                    {
                                        self.config.wiki_display_mode = mode;
                                        self.config.save();
                                        self.wiki.sync_config(&self.config);
                                    }
                                }
                            });
                            ui.add_space(8.0);
                            ui.label(RichText::new(i18n::localize_str("内置维基源（点击勾选/取消）：").as_ref()).size(12.5).color(INK_PRIMARY));
                            ui.add_space(4.0);
                            let builtins = crate::wiki::builtin_wiki_sources();
                            ui.horizontal_wrapped(|ui| {
                                for src in &builtins {
                                    let enabled = self.config.wiki_enabled_sources.iter().any(|id| id == &src.id);
                                    let lbl = format!("{} {} ({})", if enabled { "✓" } else { "+" }, src.short_tag, src.lang.code().to_uppercase());
                                    if pixel_chip_button(
                                        ui,
                                        &lbl,
                                        if enabled { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                    {
                                        if enabled {
                                            if self.config.wiki_enabled_sources.len() > 1 || self.config.wiki_custom_sources.iter().any(|c| c.enabled) {
                                                self.config.wiki_enabled_sources.retain(|id| id != &src.id);
                                            }
                                        } else {
                                            self.config.wiki_enabled_sources.push(src.id.clone());
                                        }
                                        self.config.save();
                                        self.wiki.sync_config(&self.config);
                                    }
                                }
                            });

                            ui.add_space(10.0);
                            pixel_bold_label(ui, "自定义维基接入（标准 MediaWiki api.php）", 13.5, INK_PRIMARY);
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(i18n::localize_str("填入任意支持 MediaWiki API 的维基站点（如 https://example.com/api.php 或站点根域名），支持一键测试自动识别。").as_ref())
                                    .size(11.5)
                                    .color(INK_MUTED),
                            );
                            if !self.config.wiki_custom_sources.is_empty() {
                                ui.add_space(6.0);
                                let mut remove_idx: Option<usize> = None;
                                let mut changed_custom = false;
                                for (idx, cw) in self.config.wiki_custom_sources.iter_mut().enumerate() {
                                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                        ui.horizontal(|ui| {
                                            if toggle_switch(ui, cw.enabled).clicked() {
                                                cw.enabled = !cw.enabled;
                                                changed_custom = true;
                                            }
                                            ui.vertical(|ui| {
                                                pixel_bold_label(ui, &cw.name, 13.0, INK_PRIMARY);
                                                ui.label(RichText::new(&cw.api_url).size(11.0).color(INK_MUTED));
                                            });
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if pixel_chip_button(ui, "删除", PixelBtnStyle::Red).clicked() {
                                                    remove_idx = Some(idx);
                                                }
                                            });
                                        });
                                    });
                                    ui.add_space(4.0);
                                }
                                if let Some(idx) = remove_idx {
                                    self.config.wiki_custom_sources.remove(idx);
                                    changed_custom = true;
                                }
                                if changed_custom {
                                    self.config.save();
                                    self.wiki.sync_config(&self.config);
                                }
                            }
                            ui.add_space(6.0);
                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(crate::i18n::localize_str("名称：").as_ref()).size(12.0).color(INK_PRIMARY));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.custom_wiki_name)
                                            .desired_width(130.0)
                                            .hint_text(crate::i18n::localize_str("如：星露谷灰机维基").as_ref()),
                                    );
                                    ui.label(RichText::new(crate::i18n::localize_str("API 地址：").as_ref()).size(12.0).color(INK_PRIMARY));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.custom_wiki_api)
                                            .desired_width(240.0)
                                            .hint_text("https://.../api.php"),
                                    );
                                });
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(crate::i18n::localize_str("词条前缀（可选）：").as_ref()).size(12.0).color(INK_PRIMARY));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.custom_wiki_base)
                                            .desired_width(220.0)
                                            .hint_text(crate::i18n::localize_str("留空自动推断，如 https://.../wiki").as_ref()),
                                    );
                                    ui.label(RichText::new(crate::i18n::localize_str("语言：").as_ref()).size(12.0).color(INK_PRIMARY));
                                    for code in ["zh", "en"] {
                                        let active = self.custom_wiki_lang == code;
                                        if pixel_chip_button(
                                            ui,
                                            if code == "zh" { "中文" } else { "EN" },
                                            if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                        )
                                        .clicked()
                                        {
                                            self.custom_wiki_lang = code.to_string();
                                        }
                                    }
                                    let probing = self.custom_wiki_probe_rx.is_some();
                                    if pixel_chip_button(
                                        ui,
                                        if probing { "测试中…" } else { "测试连接" },
                                        PixelBtnStyle::Gold,
                                    )
                                    .clicked()
                                        && !probing
                                    {
                                        let raw_api = self.custom_wiki_api.clone();
                                        let fetch_cfg = WikiFetchConfig::from_app_config(&self.config);
                                        let (tx, rx) = std::sync::mpsc::channel();
                                        self.custom_wiki_probe_rx = Some(rx);
                                        self.custom_wiki_probe_msg = Some("正在探测 MediaWiki siteinfo…".to_string());
                                        std::thread::spawn(move || {
                                            let _ = tx.send(probe_custom_wiki_source(&raw_api, &fetch_cfg));
                                        });
                                    }
                                    if pixel_chip_button(ui, "添加维基源", PixelBtnStyle::Green).clicked() {
                                        let (api_url, base_url) = normalize_custom_wiki_urls(
                                            &self.custom_wiki_api,
                                            &self.custom_wiki_base,
                                        );
                                        let name = self.custom_wiki_name.trim().to_string();
                                        if api_url.is_empty() || name.is_empty() {
                                            self.custom_wiki_probe_msg = Some("请先填写维基名称与 MediaWiki api.php 地址".to_string());
                                        } else {
                                            let id = format!(
                                                "custom_{}",
                                                std::time::SystemTime::now()
                                                    .duration_since(std::time::UNIX_EPOCH)
                                                    .map(|d| d.as_secs())
                                                    .unwrap_or(1)
                                            );
                                            self.config.wiki_custom_sources.push(CustomWikiSource {
                                                id,
                                                name: name.clone(),
                                                api_url,
                                                article_base_url: base_url,
                                                lang: self.custom_wiki_lang.clone(),
                                                enabled: true,
                                            });
                                            self.config.save();
                                            self.wiki.sync_config(&self.config);
                                            self.custom_wiki_name.clear();
                                            self.custom_wiki_api.clear();
                                            self.custom_wiki_base.clear();
                                            self.custom_wiki_probe_msg = Some(format!("已添加自定义维基源「{name}」"));
                                        }
                                    }
                                });
                                if let Some(msg) = &self.custom_wiki_probe_msg {
                                    ui.add_space(4.0);
                                    ui.label(RichText::new(msg).size(11.5).color(WOOD_DARK));
                                }
                            });
                        });
                        ui.add_space(gap);
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "SMAPI 兼容性数据库", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let syncing = self.compat_sync_rx.is_some();
                                    if pixel_chip_button(
                                        ui,
                                        if syncing { "同步中…" } else { "手动重置同步" },
                                        PixelBtnStyle::Gold,
                                    )
                                    .clicked()
                                        && !syncing
                                    {
                                        self.config.last_compat_sync_epoch = 0;
                                        self.config.save();
                                        self.start_compat_db_sync();
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(i18n::localize_str("自动同步官方 SMAPI 兼容性状态，同时在「后台查更新」时隐式触发更新。").as_ref())
                                    .size(12.0)
                                    .color(INK_MUTED),
                            );
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(i18n::localize_str("同步频率：").as_ref()).size(12.5).color(INK_PRIMARY));
                                for (hrs, lbl) in [(1u32, "每小时"), (12, "每 12 小时"), (24, "每 24 小时"), (168, "每 7 天"), (0, "仅手动")] {
                                    if pixel_chip_button(
                                        ui,
                                        lbl,
                                        if self.config.compat_sync_interval_hours == hrs { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                    {
                                        self.config.compat_sync_interval_hours = hrs;
                                        self.config.save();
                                    }
                                }
                            });
                        });
                        ui.add_space(gap);
                        uniform_card(ui, &mut |ui| {
                            pixel_bold_label(ui, "Nexus 与 NXM 协议", 15.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(Vec2::new(300.0, 28.0), egui::TextEdit::singleline(&mut self.config.nexus_api_key).password(true).hint_text("Nexus API Key"));
                                if pixel_chip_button(ui, "验证保存", PixelBtnStyle::Green).clicked() {
                                    self.config.save();
                                    match validate_api_key(&self.config.nexus_api_key) {
                                        Ok(u) => {
                                            self.config.nexus_is_premium = Some(u.is_premium);
                                            self.config.nexus_username = u.name.clone();
                                            self.config.save();
                                            let tier = if u.is_premium { "Premium 会员" } else { "免费账号" };
                                            self.set_status(format!("已登录 Nexus: {} ({tier})", u.name), false);
                                            self.nexus_user = Some(u);
                                        }
                                        Err(e) => self.set_status(e, true),
                                    }
                                }
                                let (nxm_lbl, nxm_style) = if self.nxm_registered {
                                    ("NXM 已注册", PixelBtnStyle::Green)
                                } else {
                                    ("注册 NXM ?", PixelBtnStyle::Wood)
                                };
                                if pixel_chip_button(ui, nxm_lbl, nxm_style).clicked() {
                                    match register_nxm_protocol() {
                                        Ok(m) => {
                                            self.nxm_registered = true;
                                            self.set_status(m, false);
                                        }
                                        Err(e) => self.set_status(e, true),
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    Vec2::new(300.0, 28.0),
                                    egui::TextEdit::singleline(&mut self.config.nexus_session_cookie)
                                        .password(true)
                                        .hint_text(i18n::localize_str("可选：Nexus 浏览器 Cookie（免费账号免手动点击直链）").as_ref()),
                                );
                                if pixel_chip_button(ui, "保存 Cookie", PixelBtnStyle::Parchment).clicked() {
                                    self.config.save();
                                    self.set_status("已保存 Nexus 免点击会话 Cookie", false);
                                }
                            });
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(crate::i18n::localize_str("批量下载队列打开方式").as_ref()).size(12.5).color(INK_MUTED));
                                if pixel_chip_button(
                                    ui,
                                    "逐个打开（推荐，完成一个再开下一个）",
                                    if !self.config.nexus_open_all_at_once { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                ).clicked() {
                                    self.config.nexus_open_all_at_once = false;
                                    self.config.save();
                                }
                                if pixel_chip_button(
                                    ui,
                                    "一次性全部打开",
                                    if self.config.nexus_open_all_at_once { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                ).clicked() {
                                    self.config.nexus_open_all_at_once = true;
                                    self.config.save();
                                }
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal_wrapped(|ui| {
                                pixel_bold_label(ui, "GitHub Release 自动更新与渠道", 15.5, INK_PRIMARY);
                                pixel_badge(ui, concat!("当前 v", env!("CARGO_PKG_VERSION")), HONEY_SOFT, WOOD_DARK);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pixel_chip_button(ui, "查看更新日志", PixelBtnStyle::Gold).clicked() {
                                        self.show_changelog_modal = true;
                                    }
                                    if pixel_chip_button(ui, "立即检查更新", PixelBtnStyle::Green).clicked()
                                        && !self.self_update_downloading
                                    {
                                        self.self_update_status = format!("正在检查 {} 更新…", self.config.update_channel.label());
                                        self.self_update_rx = Some(spawn_check_github_release(self.config.update_channel));
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(i18n::localize_str("更新渠道：").as_ref()).size(12.5).color(INK_MUTED));
                                for ch in [UpdateChannel::Stable, UpdateChannel::Preview] {
                                    let active = self.config.update_channel == ch;
                                    if pixel_chip_button(
                                        ui,
                                        ch.label(),
                                        if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                        && !active
                                        && !self.self_update_downloading
                                    {
                                        self.config.update_channel = ch;
                                        self.config.save();
                                        self.self_update_status = format!("已切换至 {}，正在检查更新…", ch.label());
                                        self.self_update_rx = Some(spawn_check_github_release(ch));
                                    }
                                }
                                ui.add_space(8.0);
                                if pixel_checkbox(ui, &mut self.config.auto_check_updates, "启动时自动检测更新").changed() {
                                    self.config.save();
                                }
                            });
                            if !self.self_update_status.is_empty() {
                                ui.add_space(4.0);
                                ui.label(RichText::new(&self.self_update_status).size(12.5).color(INK_PRIMARY));
                            }
                            if let Some((dl, tot)) = self.self_update_progress {
                                ui.add_space(4.0);
                                let ratio = if tot > 0 { (dl as f32 / tot as f32).clamp(0.0, 1.0) } else { 0.0 };
                                pixel_progress_bar(
                                    ui,
                                    ratio,
                                    &format!("下载更新包：{:.1} MB / {:.1} MB ({:.0}%)", dl as f64 / 1_048_576.0, tot as f64 / 1_048_576.0, ratio * 100.0),
                                    JUNIMO_GREEN,
                                );
                            }
                            if let Some(rel) = self.self_update_available.clone() {
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    if pixel_button(
                                        ui,
                                        &format!("一键下载并更新至 v{}", rel.version),
                                        PixelBtnStyle::Green,
                                    )
                                    .clicked()
                                        && !self.self_update_downloading
                                    {
                                        self.self_update_downloading = true;
                                        self.self_update_progress = Some((0, rel.asset_size));
                                        self.self_update_status = format!("正在从 GitHub Release 下载 {}…", rel.asset_name);
                                        self.self_update_rx = Some(spawn_download_release_asset(rel));
                                    }
                                });
                            }
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(i18n::localize_str("本地手动覆盖更新（自动保留配置、Mod 与便携模式数据）：").as_ref())
                                    .size(12.0)
                                    .color(INK_MUTED),
                            );
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                #[cfg(target_os = "windows")]
                                {
                                    if pixel_button(ui, "导入 .exe 覆盖更新", PixelBtnStyle::Green).clicked() {
                                        if let Some(exe) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择新版 JunimoBox.exe").as_ref())
                                            .add_filter(crate::i18n::localize_str("Windows 可执行文件").as_ref(), &["exe"])
                                            .pick_file()
                                        {
                                            if let Err(e) = apply_overwrite_update(&exe) {
                                                self.show_important_notice("覆盖更新失败", e, true);
                                            }
                                        }
                                    }
                                    if pixel_button(ui, "导入 .zip 便携包覆盖更新", PixelBtnStyle::Gold).clicked() {
                                        if let Some(zip_pkg) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择新版 JunimoBox Windows 便携压缩包 (.zip)").as_ref())
                                            .add_filter(crate::i18n::localize_str("ZIP 压缩包").as_ref(), &["zip"])
                                            .pick_file()
                                        {
                                            if let Err(e) = apply_overwrite_update(&zip_pkg) {
                                                self.show_important_notice("覆盖更新失败", e, true);
                                            }
                                        }
                                    }
                                }
                                #[cfg(target_os = "macos")]
                                {
                                    if pixel_button(ui, "导入 .dmg 覆盖更新", PixelBtnStyle::Green).clicked() {
                                        if let Some(dmg) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择新版 JunimoBOX (.dmg)").as_ref())
                                            .add_filter(crate::i18n::localize_str("macOS 磁盘镜像").as_ref(), &["dmg"])
                                            .pick_file()
                                        {
                                            if let Err(e) = apply_overwrite_update(&dmg) {
                                                self.show_important_notice("覆盖更新失败", e, true);
                                            }
                                        }
                                    }
                                    if pixel_button(ui, "导入 .app 应用包覆盖更新", PixelBtnStyle::Gold).clicked() {
                                        if let Some(app_pkg) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择新版 JunimoBOX.app").as_ref())
                                            .pick_folder()
                                        {
                                            if let Err(e) = apply_overwrite_update(&app_pkg) {
                                                self.show_important_notice("覆盖更新失败", e, true);
                                            }
                                        }
                                    }
                                }
                                #[cfg(target_os = "linux")]
                                {
                                    if pixel_button(ui, "导入 .AppImage 覆盖更新", PixelBtnStyle::Green).clicked() {
                                        if let Some(img) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择新版 JunimoBOX (.AppImage)").as_ref())
                                            .add_filter("Linux AppImage", &["AppImage", "appimage"])
                                            .pick_file()
                                        {
                                            if let Err(e) = apply_overwrite_update(&img) {
                                                self.show_important_notice("覆盖更新失败", e, true);
                                            }
                                        }
                                    }
                                    if pixel_button(ui, "导入 .tar.gz 压缩包覆盖更新", PixelBtnStyle::Gold).clicked() {
                                        if let Some(tgz) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择新版 JunimoBOX (.tar.gz)").as_ref())
                                            .add_filter(crate::i18n::localize_str("Linux 压缩包").as_ref(), &["gz", "tgz"])
                                            .pick_file()
                                        {
                                            if let Err(e) = apply_overwrite_update(&tgz) {
                                                self.show_important_notice("覆盖更新失败", e, true);
                                            }
                                        }
                                    }
                                }
                            });
                        });
                    }

                    // Category 5: Logs & Rollback
                    5 => {
                        ui.allocate_ui_with_layout(Vec2::new(full_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_min_width(full_w);
                            self.render_app_log_and_rollback_panel(ui);
                        });
                    }
                    // Category 6: About & Credits (moved out of top landing screen)
                    _ => {
                // ================================================================
                // 1. ABOUT HERO PAGE (Landing view when clicking「系统设置」tab)
                // ================================================================
                ui.allocate_ui_with_layout(
                    Vec2::new(full_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_min_width(full_w);
                        stardew_panel(ui, |ui| {
                            ui.set_min_width((full_w - 28.0).max(460.0));
                            ui.vertical_centered(|ui| {
                                ui.add_space(10.0);
                                if let Some(tid) = app_icon_id {
                                    ui.image((tid, Vec2::splat(88.0)));
                                } else {
                                    draw_pixel_icon(ui, PixelIcon::Junimo, 6.0);
                                }
                                ui.add_space(10.0);
                                pixel_bold_label(ui, crate::i18n::tr("祝尼魔盒子", "祝尼魔盒子", "JunimoBOX"), 22.0, INK_PRIMARY);
                                ui.add_space(6.0);
                                let ver_badge = format!("{} v{}", crate::i18n::tr("版本", "版本", "Version"), env!("CARGO_PKG_VERSION"));
                                let b2 = crate::i18n::tr("Rust 原生", "Rust 原生", "Rust Native");
                                let b3 = crate::i18n::tr("零 GPL 开源", "零 GPL 開源", "Zero-GPL OSS");
                                let spacing_x = ui.spacing().item_spacing.x;
                                let measure_badge = |ui: &egui::Ui, txt: &str| -> f32 {
                                    let g = ui.painter().layout_no_wrap(
                                        crate::i18n::localize_str(txt).into_owned(),
                                        egui::FontId::proportional(12.5),
                                        INK_PRIMARY,
                                    );
                                    g.size().x + 16.0
                                };
                                let badge_row_w = measure_badge(ui, &ver_badge)
                                    + measure_badge(ui, b2)
                                    + measure_badge(ui, b3)
                                    + spacing_x * 2.0;
                                ui.horizontal(|ui| {
                                    let pad = ((ui.available_width() - badge_row_w) * 0.5).max(0.0);
                                    ui.add_space(pad);
                                    pixel_badge(ui, &ver_badge, JUNIMO_SOFT, JUNIMO_LO);
                                    pixel_badge(ui, b2, HONEY_SOFT, WOOD_DARK);
                                    pixel_badge(ui, b3, CREAM_CARD, INK_PRIMARY);
                                });
                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new(crate::i18n::tr(
                                        "星露谷物语跨平台像素风模组管理器 · 实时农场看板与进度追踪 · 存档编辑器 · 联机助手",
                                        "星露谷物語跨平台像素風模組管理器 · 即時農場看板與進度追蹤 · 存檔編輯器 · 聯機助手",
                                        "Cross-platform Stardew Valley Mod Manager · Perfection Tracker & Live Companion · Save Editor · P2P Co-op",
                                    ))
                                        .size(13.0)
                                        .color(INK_MUTED),
                                );
                                ui.add_space(12.0);

                                // Author & Project Information directly underneath brand hero
                                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                    ui.set_min_width((full_w - 64.0).max(420.0));
                                    ui.vertical_centered(|ui| {
                                        pixel_bold_label(
                                            ui,
                                            crate::i18n::tr(
                                                "作者：William Wang (@WilliamWang1721)",
                                                "作者：William Wang (@WilliamWang1721)",
                                                "Author: William Wang (@WilliamWang1721)",
                                            ),
                                            14.0,
                                            INK_PRIMARY,
                                        );
                                        ui.add_space(8.0);
                                        let btn_labels = [
                                            "查看更新日志",
                                            "GitHub 仓库 ↗",
                                            "Nexus 主页 (#56529) ↗",
                                            "开源协议与致谢",
                                        ];
                                        let measure_chip = |ui: &egui::Ui, txt: &str| -> f32 {
                                            let g = ui.painter().layout_no_wrap(
                                                crate::i18n::localize_str(txt).into_owned(),
                                                egui::FontId::new(13.5, egui::FontFamily::Proportional),
                                                Color32::WHITE,
                                            );
                                            g.size().x + 18.0
                                        };
                                        let row_w: f32 = btn_labels.iter().map(|t| measure_chip(ui, t)).sum::<f32>()
                                            + spacing_x * (btn_labels.len() as f32 - 1.0);
                                        ui.horizontal(|ui| {
                                            let pad = ((ui.available_width() - row_w) * 0.5).max(0.0);
                                            ui.add_space(pad);
                                            if pixel_chip_button(ui, btn_labels[0], PixelBtnStyle::Green).clicked() {
                                                self.show_changelog_modal = true;
                                            }
                                            if pixel_chip_button(ui, btn_labels[1], PixelBtnStyle::Parchment).clicked() {
                                                open_url_in_browser("https://github.com/WilliamWang1721/JunimoBox");
                                            }
                                            if pixel_chip_button(ui, btn_labels[2], PixelBtnStyle::Gold).clicked() {
                                                open_url_in_browser(JUNIMOBOX_NEXUS_MOD_URL);
                                            }
                                            if pixel_chip_button(ui, btn_labels[3], PixelBtnStyle::Parchment).clicked() {
                                                self.show_licenses_modal = true;
                                            }
                                        });
                                    });
                                });
                            });
                        });
                    },
                );

                ui.add_space(14.0);

                    }
                }
            });
    }

    pub(super) fn start_afk_mode(&mut self) {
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
        self.companion.send_command("set_pause_when_unfocused", Some(true));
        if let Some(mut inh) = self.sleep_inhibitor.take() {
            inh.release();
        }
        set_game_window_visible(true);
        self.afk_active = false;
        self.afk_started_at = None;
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

    fn render_smapi_terminal_view(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width().max(520.0);
        let q = self.terminal_search.trim().to_lowercase();

        // Pre-filter indices using precomputed `raw_lower` (zero per-frame `.to_lowercase()`!)
        let matched_indices: Vec<usize> = self
            .console_logs
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                if self.terminal_level_filter == 1 && line.level != LogLevel::Error {
                    return false;
                }
                if self.terminal_level_filter == 2 && !matches!(line.level, LogLevel::Warn | LogLevel::Error) {
                    return false;
                }
                q.is_empty() || line.raw_lower.contains(&q)
            })
            .map(|(i, _)| i)
            .collect();

        // Header toolbar
        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
            ui.set_min_width((w - 20.0).max(480.0));
            ui.horizontal(|ui| {
                if pixel_chip_button(ui, "← 返回首页", PixelBtnStyle::Parchment).clicked() {
                    self.view = ActiveView::Home;
                    self.view_switched_at = Instant::now();
                }
                ui.add_space(4.0);
                draw_pixel_icon(ui, PixelIcon::Keyboard, 2.0);
                pixel_bold_label(ui, "SMAPI 终端", 16.5, INK_PRIMARY);
                pixel_badge(
                    ui,
                    &format!("{}/{} 行", matched_indices.len(), self.console_logs.len()),
                    HONEY_SOFT,
                    WOOD_DARK,
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_chip_button(ui, "排障工具 →", PixelBtnStyle::Parchment).clicked() {
                        self.view = ActiveView::Tools;
                        self.view_switched_at = Instant::now();
                    }
                    if pixel_chip_button(ui, "清空", PixelBtnStyle::Parchment).clicked() {
                        self.console_logs.clear();
                    }
                    if pixel_chip_button(ui, "复制日志", PixelBtnStyle::Parchment).clicked() {
                        let copied: String = matched_indices
                            .iter()
                            .filter_map(|&i| self.console_logs.get(i))
                            .map(|l| l.raw.as_str())
                            .collect::<Vec<_>>()
                            .join("\n");
                        ui.ctx().copy_text(copied);
                        self.set_status("已复制当前筛选日志到剪贴板", false);
                    }
                    let uploading = self.shortlink_rx.is_some();
                    if pixel_chip_button(
                        ui,
                        if uploading { "上传中…" } else { "生成日志短链" },
                        PixelBtnStyle::Gold,
                    )
                    .clicked()
                        && !uploading
                    {
                        let fallback_txt = self.console_logs.iter().map(|l| l.raw.as_str()).collect::<Vec<_>>().join("\n");
                        self.shortlink_rx = Some(spawn_generate_smapi_shortlink(fallback_txt));
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                crate::theme::pixel_search_box(ui, &mut self.terminal_search, "搜索日志…", 260.0);
                ui.add_space(6.0);
                for (code, lbl) in [(0u8, "全部日志"), (1u8, "仅报错"), (2u8, "仅警告")] {
                    if pixel_chip_button(
                        ui,
                        lbl,
                        if self.terminal_level_filter == code { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.terminal_level_filter = code;
                    }
                }
                ui.add_space(6.0);
                if pixel_chip_button(
                    ui,
                    if self.terminal_auto_scroll { "自动滚底: 开" } else { "自动滚底: 关" },
                    if self.terminal_auto_scroll { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                {
                    self.terminal_auto_scroll = !self.terminal_auto_scroll;
                }
            });
        });

        // Surface smart_alerts one-click fix bar directly inside SMAPI Terminal
        let unresolved_alerts: Vec<usize> = self
            .smart_alerts
            .iter()
            .enumerate()
            .filter(|(_, a)| !a.resolved && a.severity != AlertSeverity::Info)
            .map(|(i, _)| i)
            .collect();
        if !unresolved_alerts.is_empty() {
            ui.add_space(6.0);
            let mut fix_idx: Option<usize> = None;
            let mut open_alert_idx: Option<usize> = None;
            let mut fix_all = false;
            let fixable_cnt = unresolved_alerts
                .iter()
                .filter(|&&i| self.smart_alerts[i].fix != AutoFix::None)
                .count();
            stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_badge(ui, &format!("智能诊断 {} 项", unresolved_alerts.len()), BERRY_WARN, Color32::WHITE);
                    let top_i = unresolved_alerts[0];
                    ui.label(
                        RichText::new(&self.smart_alerts[top_i].title)
                            .size(12.0)
                            .strong()
                            .color(INK_PRIMARY),
                    );
                    if self.smart_alerts[top_i].fix != AutoFix::None
                        && pixel_chip_button(ui, "一键修复", PixelBtnStyle::Green).clicked()
                    {
                        fix_idx = Some(top_i);
                    }
                    if pixel_chip_button(ui, "查看详情", PixelBtnStyle::Parchment).clicked() {
                        open_alert_idx = Some(top_i);
                    }
                    if fixable_cnt > 1 && pixel_chip_button(ui, "全部自动修复", PixelBtnStyle::Gold).clicked() {
                        fix_all = true;
                    }
                });
            });
            if fix_all {
                self.auto_fix_all_local();
            } else if let Some(i) = fix_idx {
                self.apply_autofix(i);
            }
            if let Some(i) = open_alert_idx {
                self.selected_alert_modal = Some(i);
            }
        }

        ui.add_space(8.0);

        // Full-height dark terminal body with virtual scrolling + selectable text + smart auto-scroll
        let avail_h = (ui.available_height() - 48.0).max(200.0);
        let row_h = 18.0;
        let frame_resp = Frame::new()
            .fill(TERM_BG)
            .stroke(Stroke::new(2.0_f32, crate::theme::WOOD_OUTLINE))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width((w - 24.0).max(480.0));
                ui.set_min_height(avail_h);
                if matched_indices.is_empty() {
                    ui.label(
                        RichText::new(crate::i18n::tr(
                            "暂无匹配日志，启动游戏后 SMAPI 实时输出会显示在这里。",
                            "暫無匹配日誌，啟動遊戲後 SMAPI 即時輸出會顯示在這裡。",
                            "No matching logs yet. Live SMAPI output will stream here once the game starts.",
                        ))
                        .monospace()
                        .size(12.0)
                        .color(TERM_DIM),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("dedicated_smapi_terminal_scroll")
                        .max_height(avail_h)
                        .stick_to_bottom(self.terminal_auto_scroll)
                        .auto_shrink([false, false])
                        .show_rows(ui, row_h, matched_indices.len(), |ui, row_range| {
                            for idx in row_range {
                                let line = &self.console_logs[matched_indices[idx]];
                                let col = match line.level {
                                    LogLevel::Error => TERM_RED,
                                    LogLevel::Warn => TERM_GOLD,
                                    LogLevel::Alert => TERM_GREEN,
                                    LogLevel::Trace | LogLevel::Debug => TERM_DIM,
                                    LogLevel::Info => TERM_TEXT,
                                };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&line.raw).monospace().size(12.0).color(col),
                                    )
                                    .selectable(true),
                                );
                            }
                        });
                }
            })
            .response;

        // Pause auto-scroll automatically when the user scrolls upward inside the log viewport
        if frame_resp.hovered() {
            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll_y > 1.0 && self.terminal_auto_scroll {
                self.terminal_auto_scroll = false;
            }
        }

        ui.add_space(6.0);

        // Command input bar with Up/Down command history
        ui.horizontal(|ui| {
            ui.label(RichText::new(">").monospace().size(14.0).strong().color(JUNIMO_GREEN));
            let resp = ui.add_sized(
                Vec2::new((w - 110.0).max(200.0), 28.0),
                egui::TextEdit::singleline(&mut self.cmd_input)
                    .hint_text(crate::i18n::tr(
                        "输入 SMAPI 控制台指令（↑/↓ 翻阅历史，如 help / list_items / debug）按回车发送…",
                        "輸入 SMAPI 控制台指令（↑/↓ 翻閱歷史，如 help / list_items / debug）按 Enter 發送…",
                        "Enter SMAPI command (Up/Down for history, e.g. help, list_items) and press Enter…",
                    )),
            );
            if resp.has_focus() && !self.cmd_history.is_empty() {
                let (up, down) = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
                if up {
                    let next_idx = match self.cmd_history_idx {
                        None => self.cmd_history.len().saturating_sub(1),
                        Some(i) => i.saturating_sub(1),
                    };
                    self.cmd_history_idx = Some(next_idx);
                    self.cmd_input = self.cmd_history[next_idx].clone();
                } else if down {
                    if let Some(i) = self.cmd_history_idx {
                        if i + 1 < self.cmd_history.len() {
                            self.cmd_history_idx = Some(i + 1);
                            self.cmd_input = self.cmd_history[i + 1].clone();
                        } else {
                            self.cmd_history_idx = None;
                            self.cmd_input.clear();
                        }
                    }
                }
            }
            let submit = (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                || pixel_chip_button(ui, "发送", PixelBtnStyle::Green).clicked();
            if submit {
                let cmd = self.cmd_input.trim().to_string();
                if !cmd.is_empty() {
                    if self.cmd_history.last().map(|s| s.as_str()) != Some(cmd.as_str()) {
                        self.cmd_history.push(cmd.clone());
                        if self.cmd_history.len() > 64 {
                            self.cmd_history.remove(0);
                        }
                    }
                    self.cmd_history_idx = None;
                    self.terminal_auto_scroll = true;
                    self.push_console_line(&format!("> {cmd}"));
                    if let Some(p) = &mut self.smapi_proc {
                        let _ = p.send_command(&cmd);
                    }
                    self.cmd_input.clear();
                }
            }
        });
    }

    fn render_alert_detail_modal(&mut self, ctx: &egui::Context) {
        let Some(idx) = self.selected_alert_modal else {
            return;
        };
        if idx >= self.smart_alerts.len() {
            self.selected_alert_modal = None;
            return;
        }
        let alert = self.smart_alerts[idx].clone();
        let (cat_badge, explanation, steps) = alert.plain_diagnosis();

        let mut close_now = stardew_modal_backdrop(ctx, "alert_diag_dim", 175);
        let mut run_fix = false;
        let mut dismiss_now = false;

        egui::Area::new(egui::Id::new("alert_diag_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(580.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Alert, 2.2);
                        pixel_bold_label(ui, "错误详情与智能诊断", 17.0, INK_PRIMARY);
                        pixel_badge(
                            ui,
                            cat_badge,
                            if alert.severity == AlertSeverity::Error { BERRY_SOFT } else { HONEY_SOFT },
                            if alert.severity == AlertSeverity::Error { BERRY_WARN } else { WOOD_DARK },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                close_now = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    pixel_bold_label(ui, &alert.title, 14.5, INK_PRIMARY);
                    if !alert.mod_name.is_empty() {
                        ui.label(RichText::new(format!("Mod: {}", alert.mod_name)).size(12.0).color(INK_MUTED));
                    }
                    ui.add_space(8.0);
                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        ui.label(RichText::new(&explanation).size(13.0).color(INK_PRIMARY));
                    });
                    ui.add_space(8.0);
                    pixel_bold_label(ui, "解决步骤", 13.5, INK_PRIMARY);
                    ui.add_space(4.0);
                    for (si, step) in steps.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            pixel_badge(ui, &format!("{}", si + 1), JUNIMO_SOFT, JUNIMO_LO);
                            ui.label(RichText::new(step).size(12.5).color(INK_PRIMARY));
                        });
                        ui.add_space(2.0);
                    }
                    if !alert.raw.trim().is_empty() {
                        ui.add_space(6.0);
                        Frame::new()
                            .fill(TERM_BG)
                            .stroke(Stroke::new(1.5_f32, crate::theme::WOOD_OUTLINE))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical().id_salt("alert_raw_scroll").max_height(72.0).show(ui, |ui| {
                                    ui.label(RichText::new(&alert.raw).monospace().size(11.0).color(TERM_TEXT));
                                });
                            });
                    }
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        if alert.fix != AutoFix::None
                            && pixel_button(ui, "一键自动修复", PixelBtnStyle::Green).clicked()
                        {
                            run_fix = true;
                            close_now = true;
                        }
                        if alert.severity == AlertSeverity::Error {
                            let bisect_style = if alert.fix == AutoFix::None {
                                PixelBtnStyle::Red
                            } else {
                                PixelBtnStyle::Wood
                            };
                            if pixel_button(ui, "启动二分法定位器", bisect_style)
                                .on_hover_text(i18n::localize_str("未知崩溃或频繁闪退时，通过二分法快速锁定冲突 Mod").as_ref())
                                .clicked()
                            {
                                self.view = ActiveView::Mods;
                                self.mods_sub_tab = 3;
                                self.view_switched_at = Instant::now();
                                close_now = true;
                            }
                        }
                        if pixel_button(ui, "忽略", PixelBtnStyle::Parchment).clicked() {
                            dismiss_now = true;
                            close_now = true;
                        }
                        if pixel_button(ui, "SMAPI 终端", PixelBtnStyle::Gold).clicked() {
                            self.view = ActiveView::SmapiTerminal;
                            self.view_switched_at = Instant::now();
                            close_now = true;
                        }
                    });
                });
            });

        if run_fix {
            self.apply_autofix(idx);
        } else if dismiss_now {
            if let Some(a) = self.smart_alerts.get_mut(idx) {
                a.resolved = true;
            }
        }
        if close_now {
            self.selected_alert_modal = None;
        }
    }

    fn render_home_layout_settings_panel(&mut self, ui: &mut egui::Ui) {
        if self.config.home_layout.is_empty() {
            self.config.home_layout = crate::config::default_home_layout();
        }
        stardew_card(ui, HONEY_SOFT, JUNIMO_GREEN, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(
                    ui,
                    &onboarding::t("可视化首页排版", "Visual Home Layout Editor"),
                    14.0,
                    INK_PRIMARY,
                );
                ui.label(
                    RichText::new(onboarding::t(
                        "直接在首页用鼠标拖拽排序、拖动右下角调整板块大小，实时预览效果。",
                        "Drag tiles to reorder and drag corners to resize directly on the Home board with live preview.",
                    ))
                    .size(12.0)
                    .color(INK_MUTED),
                );
                if pixel_button(
                    ui,
                    &onboarding::t("前往首页拖拽编辑 →", "Edit Directly on Home →"),
                    PixelBtnStyle::Green,
                )
                .clicked()
                {
                    self.home_edit_mode = true;
                    self.view = ActiveView::Home;
                    self.view_switched_at = Instant::now();
                }
            });
        });
        ui.add_space(6.0);
        stardew_panel(ui, |ui| {
            ui.horizontal(|ui| {
                draw_pixel_icon(ui, PixelIcon::Home, 2.0);
                pixel_bold_label(ui, "自定义首页布局", 15.5, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_chip_button(ui, "重置默认布局", PixelBtnStyle::Parchment).clicked() {
                        self.config.home_layout = crate::config::default_home_layout();
                        self.config.save();
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(crate::i18n::tr(
                    "自由开关首页板块、拖拽或上下调整顺序，并在 2×1 / 2×2 / 4×1 / 4×2 固定尺寸档位间切换。",
                    "自由開關首頁板塊、拖曳或上下調整順序，並在 2×1 / 2×2 / 4×1 / 4×2 固定尺寸檔位間切換。",
                    "Toggle Home tiles, drag to reorder, and switch between 2x1 / 2x2 / 4x1 / 4x2 fixed grid sizes.",
                ))
                .size(12.0)
                .color(INK_MUTED),
            );
            ui.add_space(8.0);

            let tile_name = |id: &str| -> &'static str {
                match id {
                    "hero" => "启动星露谷主卡片",
                    "rest" => "挂机与快捷控制（定时/冻结/回床）",
                    "features" => "常用功能快捷入口",
                    "digest" => "今日谷内速报",
                    "wiki" => "星露谷百科速查",
                    "monitor" => "运行监控与双开",
                    "smapi" => "SMAPI 健康度",
                    "terminal" => "SMAPI 终端入口",
                    "loaded" => "本次加载的 Mod",
                    "profiler" => "Mod 性能分析图表",
                    "gmcm" => "快捷模组设置",
                    _ => "首页板块",
                }
            };

            let len = self.config.home_layout.len();
            let mut swap_pair: Option<(usize, usize)> = None;
            let mut changed = false;

            for i in 0..len {
                let id = self.config.home_layout[i].id.clone();
                let mut enabled = self.config.home_layout[i].enabled;
                let mut sw = self.config.home_layout[i].span_w;
                let mut sh = self.config.home_layout[i].span_h;

                let row_min = ui.cursor().min;
                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                    ui.horizontal(|ui| {
                        let drag_r = ui
                            .add(egui::Label::new(RichText::new("::").monospace().strong().size(14.0).color(INK_MUTED)).sense(egui::Sense::drag()))
                            .on_hover_cursor(CursorIcon::Grab);
                        if drag_r.drag_started() {
                            self.home_layout_drag_idx = Some(i);
                        }
                        if pixel_checkbox(ui, &mut enabled, tile_name(&id)).changed() {
                            changed = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if i + 1 < len && pixel_chip_button(ui, "↓", PixelBtnStyle::Parchment).clicked() {
                                swap_pair = Some((i, i + 1));
                            }
                            if i > 0 && pixel_chip_button(ui, "↑", PixelBtnStyle::Parchment).clicked() {
                                swap_pair = Some((i, i - 1));
                            }
                            for (pw, ph, lbl) in [(4, 2, "4×2"), (4, 1, "4×1"), (3, 1, "3×1"), (2, 2, "2×2"), (2, 1, "2×1"), (1, 1, "1×1")] {
                                let active = sw == pw && sh == ph;
                                if pixel_chip_button(
                                    ui,
                                    lbl,
                                    if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                )
                                .clicked()
                                {
                                    sw = pw;
                                    sh = ph;
                                    changed = true;
                                }
                            }
                        });
                    });
                });
                let row_rect = egui::Rect::from_min_max(row_min, egui::Pos2::new(ui.max_rect().right(), ui.cursor().top()));
                if let Some(drag_i) = self.home_layout_drag_idx {
                    if drag_i != i && ui.rect_contains_pointer(row_rect) && ui.input(|inp| inp.pointer.any_released()) {
                        swap_pair = Some((drag_i, i));
                        self.home_layout_drag_idx = None;
                    }
                }
                self.config.home_layout[i].enabled = enabled;
                self.config.home_layout[i].span_w = sw;
                self.config.home_layout[i].span_h = sh;
                ui.add_space(4.0);
            }
            if ui.input(|inp| inp.pointer.any_released()) {
                self.home_layout_drag_idx = None;
            }
            if let Some((a, b)) = swap_pair {
                if a < self.config.home_layout.len() && b < self.config.home_layout.len() {
                    let item = self.config.home_layout.remove(a);
                    self.config.home_layout.insert(b, item);
                    changed = true;
                }
            }
            if changed {
                self.config.save();
            }
        });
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

    fn render_dep_board_modal(&mut self, ctx: &egui::Context) {
        let Some(target_dir) = self.dep_board_mod_dir.clone() else {
            return;
        };
        let Some(target_mod) = self.mods.iter().find(|m| m.dir_name == target_dir).cloned() else {
            self.dep_board_mod_dir = None;
            return;
        };
        let chain = build_dependency_chain(&self.mods, &target_dir);

        let mut close_now = stardew_modal_backdrop(ctx, "dep_board_dim", 175);
        let mut jump_to_name: Option<String> = None;
        let mut install_dep_id: Option<String> = None;
        let mut enable_dir: Option<String> = None;

        egui::Area::new(egui::Id::new("dep_board_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(640.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Chest, 2.2);
                        pixel_bold_label(ui, "依赖关系看板", 17.0, INK_PRIMARY);
                        pixel_badge(ui, &target_mod.name, HONEY_SOFT, WOOD_DARK);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                close_now = true;
                            }
                        });
                    });
                    ui.add_space(8.0);

                    egui::ScrollArea::vertical().id_salt("dep_board_scroll").max_height(420.0).show(ui, |ui| {
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            pixel_bold_label(ui, &format!("前置依赖 ({})", chain.upstream.len()), 14.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            if chain.upstream.is_empty() {
                                ui.label(RichText::new(i18n::localize_str("该模组不依赖其他前置模组。").as_ref()).size(12.5).color(INK_MUTED));
                            } else {
                                for node in &chain.upstream {
                                    ui.horizontal(|ui| {
                                        match node.state {
                                            DepNodeState::Enabled | DepNodeState::DisabledInLibrary => {
                                                let is_en = node.state == DepNodeState::Enabled;
                                                pixel_badge(
                                                    ui,
                                                    if is_en { "已启用" } else { "已停用" },
                                                    if is_en { JUNIMO_SOFT } else { HONEY_SOFT },
                                                    if is_en { JUNIMO_GREEN } else { WOOD_DARK },
                                                );
                                                let r = ui
                                                    .add(egui::Label::new(RichText::new(&node.id_or_name).size(13.0).strong().color(INK_PRIMARY)).sense(egui::Sense::click()))
                                                    .on_hover_cursor(CursorIcon::PointingHand);
                                                if r.clicked() {
                                                    jump_to_name = Some(node.id_or_name.clone());
                                                    close_now = true;
                                                }
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    if pixel_chip_button(ui, "立即定位", PixelBtnStyle::Parchment).clicked() {
                                                        jump_to_name = Some(node.id_or_name.clone());
                                                        close_now = true;
                                                    }
                                                    if !is_en {
                                                        if let Some(dn) = &node.dir_name {
                                                            if pixel_chip_button(ui, "启用", PixelBtnStyle::Green).clicked() {
                                                                enable_dir = Some(dn.clone());
                                                            }
                                                        }
                                                    }
                                                });
                                            }
                                            DepNodeState::Missing => {
                                                pixel_badge(ui, "未安装", BERRY_SOFT, BERRY_LO);
                                                ui.label(RichText::new(&node.id_or_name).size(13.0).strong().color(BERRY_WARN));
                                                if let Some(ce) = self.compat_db.lookup_any(std::slice::from_ref(&node.id_or_name)) {
                                                    pixel_badge(ui, ce.status.label_cn(), HONEY_SOFT, WOOD_DARK);
                                                }
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    if pixel_chip_button(ui, "一键安装", PixelBtnStyle::Green).clicked() {
                                                        install_dep_id = Some(node.id_or_name.clone());
                                                        close_now = true;
                                                    }
                                                });
                                            }
                                        }
                                    });
                                    ui.add_space(3.0);
                                }
                            }
                        });

                        ui.add_space(8.0);

                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            pixel_bold_label(ui, &format!("被以下模组依赖 ({})", chain.downstream.len()), 14.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            if chain.downstream.is_empty() {
                                ui.label(RichText::new(i18n::localize_str("当前没有其他已安装模组依赖它。").as_ref()).size(12.5).color(INK_MUTED));
                            } else {
                                for dname in &chain.downstream {
                                    let found = self.mods.iter().find(|m| &m.name == dname);
                                    let is_en = found.map(|m| m.enabled).unwrap_or(false);
                                    ui.horizontal(|ui| {
                                        pixel_badge(
                                            ui,
                                            if is_en { "已启用" } else { "已停用" },
                                            if is_en { JUNIMO_SOFT } else { HONEY_SOFT },
                                            if is_en { JUNIMO_GREEN } else { WOOD_DARK },
                                        );
                                        let r = ui
                                            .add(egui::Label::new(RichText::new(dname).size(13.0).strong().color(INK_PRIMARY)).sense(egui::Sense::click()))
                                            .on_hover_cursor(CursorIcon::PointingHand);
                                        if r.clicked() {
                                            jump_to_name = Some(dname.clone());
                                            close_now = true;
                                        }
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if pixel_chip_button(ui, "立即定位", PixelBtnStyle::Parchment).clicked() {
                                                jump_to_name = Some(dname.clone());
                                                close_now = true;
                                            }
                                        });
                                    });
                                    ui.add_space(3.0);
                                }
                            }
                        });
                    });
                });
            });

        if let Some(dn) = enable_dir {
            if let Some(m) = self.mods.iter().find(|x| x.dir_name == dn).cloned() {
                if !m.enabled {
                    let _ = crate::mods::toggle_mod(&m);
                    self.reload_mods();
                }
            }
        }
        if let Some(name) = jump_to_name {
            self.filter = FilterTab::All;
            self.search = name;
        }
        if let Some(dep_id) = install_dep_id {
            self.install_or_open_missing_dep(&dep_id);
        }
        if close_now {
            self.dep_board_mod_dir = None;
        }
    }

    fn render_bg_tasks_modal(&mut self, ctx: &egui::Context) {
        if !self.show_bg_tasks_modal {
            return;
        }
        let mut close_now = stardew_modal_backdrop(ctx, "bg_tasks_dim", 175);
        let mut clear_done = false;
        let mut toggle_pause_id: Option<u64> = None;
        let mut terminate_id: Option<u64> = None;

        egui::Area::new(egui::Id::new("bg_tasks_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(600.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Gear, 2.2);
                        pixel_bold_label(ui, "后台任务", 17.0, INK_PRIMARY);
                        pixel_badge(ui, &format!("{} 项", self.bg_tasks.len()), HONEY_SOFT, WOOD_DARK);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                close_now = true;
                            }
                            if pixel_chip_button(ui, "清理已结束", PixelBtnStyle::Parchment).clicked() {
                                clear_done = true;
                            }
                        });
                    });
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical().id_salt("bg_tasks_scroll").max_height(380.0).show(ui, |ui| {
                        if self.bg_tasks.is_empty() {
                            ui.label(RichText::new(i18n::localize_str("当前没有后台任务记录。下载 Mod、检查更新或同步兼容性库时会自动出现在这里。").as_ref()).size(12.5).color(INK_MUTED));
                        } else {
                            for task in &self.bg_tasks {
                                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                    ui.horizontal(|ui| {
                                        let (bg, fg) = match task.status {
                                            BgTaskStatus::Running => (Color32::from_rgb(218, 236, 250), Color32::from_rgb(28, 72, 148)),
                                            BgTaskStatus::Completed => (JUNIMO_SOFT, JUNIMO_LO),
                                            BgTaskStatus::Error => (BERRY_SOFT, BERRY_LO),
                                            BgTaskStatus::Paused => (HONEY_SOFT, WOOD_DARK),
                                            BgTaskStatus::Terminated => (PARCHMENT_DIM, INK_MUTED),
                                        };
                                        pixel_badge(ui, task.status.label(), bg, fg);
                                        pixel_bold_label(ui, &task.title, 13.5, INK_PRIMARY);
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if matches!(task.status, BgTaskStatus::Running | BgTaskStatus::Paused) {
                                                if pixel_chip_button(ui, "终止", PixelBtnStyle::Red).clicked() {
                                                    terminate_id = Some(task.id);
                                                }
                                                if pixel_chip_button(
                                                    ui,
                                                    if task.status == BgTaskStatus::Paused { "继续" } else { "暂停" },
                                                    PixelBtnStyle::Parchment,
                                                )
                                                .clicked()
                                                {
                                                    toggle_pause_id = Some(task.id);
                                                }
                                            }
                                        });
                                    });
                                    if !task.detail.is_empty() {
                                        ui.label(RichText::new(&task.detail).size(11.5).color(INK_MUTED));
                                    }
                                    if task.status == BgTaskStatus::Running {
                                        ui.add_space(3.0);
                                        pixel_progress_bar(ui, task.progress.clamp(0.0, 1.0), &format!("{:.0}%", task.progress * 100.0), JUNIMO_GREEN);
                                    }
                                });
                                ui.add_space(5.0);
                            }
                        }
                    });
                });
            });

        if clear_done {
            self.bg_tasks.retain(|t| matches!(t.status, BgTaskStatus::Running | BgTaskStatus::Paused));
        }
        if let Some(tid) = toggle_pause_id {
            if let Some(t) = self.bg_tasks.iter_mut().find(|x| x.id == tid) {
                t.status = if t.status == BgTaskStatus::Paused { BgTaskStatus::Running } else { BgTaskStatus::Paused };
            }
        }
        if let Some(tid) = terminate_id {
            if let Some(t) = self.bg_tasks.iter_mut().find(|x| x.id == tid) {
                t.status = BgTaskStatus::Terminated;
                t.detail = "已由用户手动终止".into();
            }
        }
        if close_now {
            self.show_bg_tasks_modal = false;
        }
    }

    /// Per-view first-time onboarding banner modeled after the left-tab spotlight tour.
    /// Automatically injects non-interactive demo data when the view has no real data yet,
    /// and clears the demo data permanently once the user completes or skips that view's guide.
    fn render_view_first_time_guide(&mut self, ui: &mut egui::Ui, view_key: &str, has_real_data: bool) {
        if self.show_onboarding
            || self.tour.is_some()
            || self.config.seen_view_guides.iter().any(|k| k == view_key)
        {
            return;
        }
        let ctx = ui.ctx().clone();
        type ViewGuideSpec<'a> = (
            ActiveView,
            PixelIcon,
            (&'static str, &'static str),
            &'a [(&'static str, &'static str, &'static str, &'static str)],
            (&'static str, &'static str),
        );
        let (target_view, icon, title_pair, steps, demo_pair): ViewGuideSpec<'_> = match view_key {
            "wiki" => (
                ActiveView::Wiki,
                PixelIcon::Book,
                ("星露谷百科 · 引导", "Stardew Wiki · Guide"),
                &[
                    (
                        "快速检索与离线缓存",
                        "Fast Search & Offline Cache",
                        "输入物品、村民或任务名直接按回车，自动直达词条并缓存到本地，断网也能随时查阅。",
                        "Type an item, villager, or quest and press Enter. Pages are cached locally for instant offline reading.",
                    ),
                    (
                        "排版与快捷导航",
                        "Typography & Shortcuts",
                        "可调节字体、字号与字距，支持 Cmd+[ / Cmd+] 与 Alt+←/→ 快速前进后退。",
                        "Customize font, size, and spacing, and navigate history with Cmd+[ / Cmd+] or Alt+Left/Right.",
                    ),
                ],
                (
                    "示例词条：铱锭 (Iridium Bar) — 售价 1,000g · 熔炼 5 个铱矿石 + 1 个煤炭",
                    "Sample Entry: Iridium Bar — Sell Price 1,000g · Smelt 5 Iridium Ore + 1 Coal",
                ),
            ),
            "farm" => (
                ActiveView::Dashboard,
                PixelIcon::Parsnip,
                ("农场看板 · 引导", "Farm Dashboard · Guide"),
                &[
                    (
                        "实时与离线同步",
                        "Live & Offline Sync",
                        "运行游戏时通过伴生 MOD 实时更新今日运势、天气、出货箱预估与每日待办。",
                        "When the game is running, the Companion Mod streams live luck, weather, shipping bin value, and daily chores.",
                    ),
                    (
                        "关闭游戏也能回看",
                        "Offline Snapshot",
                        "退出游戏后自动保留上次快照，随时查看作物成熟时间与季节日历。",
                        "After closing the game, your latest farm snapshot stays readable anytime without launching Stardew.",
                    ),
                ],
                (
                    "示例农场：星露农场 · 春季第 14 天 · 运势：精灵们非常开心 · 出货箱 18,450g",
                    "Sample Farm: Starfall Farm · Spring 14 · Luck: Very Happy · Shipping Bin 18,450g",
                ),
            ),
            "checkup" => (
                ActiveView::Checkup,
                PixelIcon::Stardrop,
                ("进度中心 · 引导", "Perfection Tracker · Guide"),
                &[
                    (
                        "100% 完美度追踪",
                        "100% Perfection Tracking",
                        "自动扫描本地存档，拆解社区中心、博物馆、金核桃、星之果实与爷爷的蜡烛。",
                        "Automatically scans local saves to track Community Center, Museum, Golden Walnuts, Stardrops, and Grandpa's Candles.",
                    ),
                    (
                        "收益精算器",
                        "Profit Calculator",
                        "内置酿酒与加工收益计算器，帮你一键规划最高利润的作物与工匠路线。",
                        "Includes a built-in artisan & keg profit calculator to plan your highest-yield crops.",
                    ),
                ],
                (
                    "示例完美度：78% · 爷爷的蜡烛 4/4 · 黄金时钟：未建造 · 博物馆：88/95",
                    "Sample Perfection: 78% · Grandpa's Candles 4/4 · Golden Clock: Not Built · Museum: 88/95",
                ),
            ),
            "mods" => (
                ActiveView::Mods,
                PixelIcon::Chest,
                ("MOD 库 · 引导", "Mod Library · Guide"),
                &[
                    (
                        "拖拽安装与一键详情",
                        "Drag-to-Install & Unified Details",
                        "将压缩包或文件夹拖入窗口即可入库；点击任意模组卡片直接打开整合式详情，集中管理版本、依赖与配置。",
                        "Drop archives or folders anywhere to install. Click any mod card to open unified details for versions, dependencies, and config.",
                    ),
                    (
                        "多选批量操作与自定义标签",
                        "Multi-Select & Custom Tags",
                        "点击顶部「多选」可批量启用、禁用或删除模组；还能自由新建专属标签与分类，右上角可随时查看后台任务。",
                        "Use Multi-Select in the toolbar to batch enable, disable, or delete mods, create your own tags, and track background tasks in the top-right.",
                    ),
                ],
                (
                    "示例模组：Content Patcher v2.5.0 [核心框架 · 已启用] | Stardew Valley Expanded v1.15 [大型扩展]",
                    "Sample Mods: Content Patcher v2.5.0 [Framework · Enabled] | Stardew Valley Expanded v1.15 [Expansion]",
                ),
            ),
            _ => (
                ActiveView::P2p,
                PixelIcon::Coop,
                ("多人联机 · 引导", "Multiplayer · Guide"),
                &[
                    (
                        "零服务器加密直连",
                        "Direct Encrypted P2P",
                        "支持局域网自动发现、STUN P2P 打洞与 Tailscale 异地组网，无需公网 IP。",
                        "Supports LAN discovery, STUN P2P hole-punching, and Tailscale mesh networking with zero dedicated servers.",
                    ),
                    (
                        "Mod 一致性校验",
                        "Mod Parity Check",
                        "联机前自动比对双方 Mod 清单，缺失模组支持点对点加密直传。",
                        "Automatically compares mod lists before joining and transfers missing mods securely peer-to-peer.",
                    ),
                ],
                (
                    "示例房间：鹈鹕镇好友联机 · 通道：Tailscale Mesh (28ms) · 双方 Mod 完全一致 (42 个)",
                    "Sample Room: Pelican Town Co-op · Tailscale Mesh (28ms) · 42/42 Mods Match",
                ),
            ),
        };

        let step_idx = self.view_guide_step.min(steps.len().saturating_sub(1));
        let (st_zh, st_en, body_zh, body_en) = steps[step_idx];
        let screen = ctx.screen_rect();
        let time = ctx.input(|i| i.time) as f32;
        let focused = ctx.input(|i| i.focused);
        ctx.request_repaint_after(std::time::Duration::from_millis(if focused { 33 } else { 400 }));

        // Determine spotlight target rect: step 0 spotlights the view's sidebar tab;
        // step 1+ spotlights the top action region of the current content area.
        let nav_rect = self
            .tour_anchors
            .get(&TourAnchor::Nav(target_view))
            .copied()
            .unwrap_or_else(|| {
                egui::Rect::from_min_size(egui::Pos2::new(screen.left() + 12.0, screen.top() + 120.0), egui::Vec2::new(136.0, 38.0))
            });
        let content_rect = ui.available_rect_before_wrap();
        let header_rect = egui::Rect::from_min_size(
            egui::Pos2::new(content_rect.left().max(screen.left() + 160.0), content_rect.top().max(screen.top() + 48.0)),
            egui::Vec2::new((content_rect.width() - 16.0).clamp(240.0, 560.0), 72.0),
        );
        let since = self.view_switched_at.elapsed().as_secs_f32();
        let anim_k = onboarding::ease_out_cubic((since / 0.35).clamp(0.0, 1.0));
        let target_hole = if step_idx == 0 {
            nav_rect.expand(5.0)
        } else {
            header_rect.expand(4.0)
        };
        let prev_hole = if step_idx == 0 { nav_rect.expand(12.0) } else { nav_rect.expand(5.0) };
        let hole = onboarding::lerp_rect(prev_hole, target_hole, anim_k);

        let mut finish_guide = false;
        let mut next_step = false;
        let mut prev_step = false;
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                finish_guide = true;
            } else if i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::Enter) {
                if step_idx + 1 < steps.len() {
                    next_step = true;
                } else {
                    finish_guide = true;
                }
            } else if i.key_pressed(egui::Key::ArrowLeft) && step_idx > 0 {
                prev_step = true;
            }
        });

        let right_side = hole.right() + 56.0 + 320.0 < screen.right() - 8.0;

        // Dimmed backdrop + glowing animated cutout + bouncing pointer
        egui::Area::new(egui::Id::new(("view_guide_dim", view_key)))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .movable(false)
            .constrain(false)
            .show(&ctx, |ui| {
                let resp = ui.allocate_rect(screen, egui::Sense::click());
                let over_hole = resp.hover_pos().is_some_and(|p| hole.contains(p));
                if over_hole {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() && over_hole {
                    if step_idx + 1 < steps.len() {
                        next_step = true;
                    } else {
                        finish_guide = true;
                    }
                }
                onboarding::paint_spotlight(ui.painter(), screen, hole, time);
                if step_idx == 0 {
                    onboarding::paint_pointer(ui.painter(), hole, right_side, time);
                }
            });

        // Floating wood-framed coachmark bubble
        let bubble_w = 340.0_f32.min(screen.width() - 32.0);
        let (pos, pivot) = if step_idx == 0 {
            if right_side {
                (egui::Pos2::new(hole.right() + 52.0, hole.center().y), egui::Align2::LEFT_CENTER)
            } else {
                (egui::Pos2::new(hole.left() - 52.0, hole.center().y), egui::Align2::RIGHT_CENTER)
            }
        } else {
            (
                egui::Pos2::new(hole.center().x, (hole.bottom() + 20.0).min(screen.bottom() - 240.0)),
                egui::Align2::CENTER_TOP,
            )
        };
        let last = step_idx + 1 >= steps.len();

        egui::Area::new(egui::Id::new(("view_guide_bubble", view_key)))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .pivot(pivot)
            .movable(false)
            .constrain(true)
            .show(&ctx, |ui| {
                ui.multiply_opacity(anim_k.max(0.15));
                let idx = ui.painter().add(egui::Shape::Noop);
                let fr = egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(18, 16))
                    .show(ui, |ui| {
                        ui.set_width(bubble_w - 36.0);
                        ui.horizontal(|ui| {
                            draw_pixel_icon(ui, icon, 2.2);
                            ui.add_space(6.0);
                            pixel_bold_label(ui, &onboarding::t(title_pair.0, title_pair.1), 16.0, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{} / {}", step_idx + 1, steps.len()))
                                        .size(12.0)
                                        .color(INK_MUTED),
                                );
                            });
                        });
                        ui.add_space(6.0);
                        pixel_badge(ui, &onboarding::t(st_zh, st_en), JUNIMO_SOFT, JUNIMO_LO);
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(onboarding::t(body_zh, body_en))
                                .size(13.5)
                                .color(INK_PRIMARY),
                        );

                        if !has_real_data {
                            ui.add_space(8.0);
                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                pixel_badge(
                                    ui,
                                    &onboarding::t("示例预览 · 完成后自动隐藏", "Demo Preview · Hides on finish"),
                                    HONEY_SOFT,
                                    WOOD_DARK,
                                );
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(onboarding::t(demo_pair.0, demo_pair.1))
                                        .size(11.5)
                                        .color(INK_MUTED),
                                );
                            });
                        }

                        ui.add_space(10.0);
                        // Progress pips
                        let n = steps.len();
                        let (pr, _) = ui.allocate_exact_size(egui::Vec2::new(n as f32 * 11.0, 6.0), egui::Sense::hover());
                        let mut sh = PixelShapes::new();
                        for i in 0..n {
                            let c = if i == step_idx {
                                GOLD_COIN
                            } else if i < step_idx {
                                JUNIMO_GREEN
                            } else {
                                PARCHMENT_DIM
                            };
                            let r = egui::Rect::from_min_size(egui::Pos2::new(pr.left() + i as f32 * 11.0, pr.top()), egui::Vec2::new(7.0, 6.0));
                            pixel_box(&mut sh, r, c, WOOD_OUTLINE, 1.0, 0.0);
                        }
                        sh.paint(ui.painter());
                        ui.add_space(10.0);

                        ui.horizontal(|ui| {
                            if pixel_chip_button(ui, &onboarding::t("跳过", "Skip"), PixelBtnStyle::Parchment).clicked() {
                                finish_guide = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let next_lbl = if last {
                                    onboarding::t("完成 ★", "Done ★")
                                } else {
                                    onboarding::t("下一步 →", "Next →")
                                };
                                if pixel_button(ui, &next_lbl, PixelBtnStyle::Green).clicked() {
                                    if last {
                                        finish_guide = true;
                                    } else {
                                        next_step = true;
                                    }
                                }
                                if step_idx > 0 && pixel_button(ui, "←", PixelBtnStyle::Parchment).clicked() {
                                    prev_step = true;
                                }
                            });
                        });
                    })
                    .response
                    .rect;
                let mut sh = PixelShapes::new();
                notched_fill(&mut sh, fr.translate(egui::Vec2::new(0.0, 5.0)), Color32::from_rgba_unmultiplied(10, 4, 0, 145), 6.0);
                wood_frame(&mut sh, fr, PARCHMENT_BG);
                ui.painter().set(idx, sh.into_shape());
            });

        if next_step {
            self.view_guide_step = (step_idx + 1).min(steps.len().saturating_sub(1));
            self.view_switched_at = Instant::now();
        } else if prev_step {
            self.view_guide_step = step_idx.saturating_sub(1);
            self.view_switched_at = Instant::now();
        } else if finish_guide {
            self.view_guide_step = 0;
            if !self.config.seen_view_guides.iter().any(|k| k == view_key) {
                self.config.seen_view_guides.push(view_key.to_string());
                self.config.save();
            }
        }
    }

    fn restart_application(ctx: &egui::Context) {
        if let Ok(exe) = std::env::current_exe() {
            #[cfg(target_os = "macos")]
            {
                if let Some(app_bundle) = exe
                    .ancestors()
                    .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
                {
                    let _ = Command::new("open").arg("-n").arg(app_bundle).spawn();
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    return;
                }
            }
            let _ = Command::new(exe).spawn();
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn render_lang_modal(&mut self, ctx: &egui::Context) {
        if !self.show_lang_modal {
            return;
        }
        if stardew_modal_backdrop(ctx, "lang_modal_dim", 175) {
            self.show_lang_modal = false;
        }

        egui::Area::new(egui::Id::new("lang_modal_card"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(500.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Book, 2.2);
                        pixel_bold_label(ui, "选择界面语言", 17.0, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                self.show_lang_modal = false;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(crate::i18n::tr(
                            "选择语言后将自动重启应用，确保所有界面与翻译缓存完整切换。",
                            "選擇語言後將自動重啟應用，確保所有介面與翻譯快取完整切換。",
                            "JunimoBOX will restart automatically to cleanly reload all translations.",
                        ))
                        .size(12.0)
                        .color(INK_MUTED),
                    );
                    ui.add_space(10.0);
                    let cur_lang = i18n::active_lang();
                    let langs = AppLang::all();
                    let card_w = 224.0;
                    for pair in langs.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            for &lang in pair {
                                let active = cur_lang == lang;
                                let bg = if active { JUNIMO_SOFT } else { CREAM_CARD };
                                let border = if active { JUNIMO_GREEN } else { WOOD_BORDER };
                                let tile_min = ui.cursor().min;
                                metro_tile(ui, card_w, 46.0, bg, Some(border), |ui| {
                                    ui.horizontal_centered(|ui| {
                                        let (fr, _) = ui.allocate_exact_size(Vec2::new(26.0, 18.0), egui::Sense::hover());
                                        paint_pixel_flag(ui.painter(), fr, lang);
                                        ui.add_space(6.0);
                                        ui.label(RichText::new(lang.label()).size(13.5).color(INK_PRIMARY));
                                        if active {
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                let (cr, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
                                                paint_pixel_check(ui.painter(), cr.center(), 10.5, JUNIMO_GREEN);
                                            });
                                        }
                                    });
                                });
                                let resp = ui
                                    .interact(
                                        egui::Rect::from_min_size(tile_min, Vec2::new(card_w, 46.0)),
                                        egui::Id::new(("lang_pick_tile", lang.code())),
                                        egui::Sense::click(),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                if resp.clicked() {
                                    let changed = i18n::active_lang() != lang;
                                    i18n::set_active_lang(lang);
                                    self.translator.set_target_lang(lang);
                                    self.config.ui_lang = lang.code().to_string();
                                    if lang.is_chinese() {
                                        self.wiki.lang = WikiLang::Zh;
                                        self.config.wiki_lang = "zh".to_string();
                                    } else {
                                        self.wiki.lang = WikiLang::En;
                                        self.config.wiki_lang = "en".to_string();
                                    }
                                    self.config.save();
                                    self.show_lang_modal = false;
                                    if changed && !self.show_onboarding {
                                        Self::restart_application(ctx);
                                    }
                                }
                            }
                        });
                        ui.add_space(8.0);
                    }
                });
            });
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

    fn render_auto_update_modal(&mut self, ctx: &egui::Context) {
        if !self.show_auto_update_modal {
            return;
        }
        let Some(rel) = self.self_update_available.clone() else {
            self.show_auto_update_modal = false;
            return;
        };
        if stardew_modal_backdrop(ctx, "auto_upd_dim", 175) {
            self.show_auto_update_modal = false;
        }

        egui::Area::new(egui::Id::new("auto_upd_modal_card"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(560.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Sparkle, 2.4);
                        pixel_bold_label(ui, &format!("发现 JunimoBox 新版本 v{}", rel.version), 18.0, INK_PRIMARY);
                        if rel.prerelease {
                            pixel_badge(ui, "Preview 预览版", HONEY_SOFT, WOOD_DARK);
                        } else {
                            pixel_badge(ui, "Stable 正式版", JUNIMO_SOFT, JUNIMO_LO);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !self.self_update_downloading
                                && pixel_chip_button(ui, "稍后", PixelBtnStyle::Parchment).clicked()
                            {
                                self.show_auto_update_modal = false;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(i18n::localize_str("将从 GitHub Release 拉取适配当前系统的安装包，自动保留全部配置、Mod 与便携模式数据并完成替换重启。").as_ref())
                            .size(12.5)
                            .color(INK_MUTED),
                    );
                    if !rel.body.trim().is_empty() {
                        ui.add_space(8.0);
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("auto_upd_notes_scroll")
                                .max_height(260.0)
                                .show(ui, |ui| {
                                    render_markdown_rich_text(ui, &rel.body, &mut self.translator, true);
                                });
                        });
                    }
                    if let Some((dl, tot)) = self.self_update_progress {
                        ui.add_space(8.0);
                        let ratio = if tot > 0 { (dl as f32 / tot as f32).clamp(0.0, 1.0) } else { 0.0 };
                        pixel_progress_bar(
                            ui,
                            ratio,
                            &format!("正在下载 {} ({:.0}%)", rel.asset_name, ratio * 100.0),
                            JUNIMO_GREEN,
                        );
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if self.self_update_downloading {
                            ui.label(RichText::new(i18n::localize_str("正在后台下载，完成后将自动替换并重启…").as_ref()).size(12.5).color(JUNIMO_GREEN));
                        } else {
                            if !rel.asset_url.is_empty() {
                                let mb = rel.asset_size as f64 / 1_048_576.0;
                                if pixel_button(
                                    ui,
                                    &format!("立即下载并自动更新 ({:.1} MB)", mb),
                                    PixelBtnStyle::Green,
                                )
                                .clicked()
                                {
                                    self.self_update_downloading = true;
                                    self.self_update_progress = Some((0, rel.asset_size));
                                    self.self_update_status = format!("正在下载 {}…", rel.asset_name);
                                    self.self_update_rx = Some(spawn_download_release_asset(rel.clone()));
                                }
                            }
                            if !rel.html_url.is_empty()
                                && pixel_chip_button(ui, "在 GitHub 查看 ↗", PixelBtnStyle::Gold).clicked()
                            {
                                open_url_in_browser(&rel.html_url);
                            }
                        }
                    });
                });
            });
    }

    fn render_changelog_modal(&mut self, ctx: &egui::Context) {
        if !self.show_changelog_modal {
            return;
        }
        if stardew_modal_backdrop(ctx, "changelog_dim", 175) {
            self.show_changelog_modal = false;
        }

        egui::Area::new(egui::Id::new("changelog_modal_card"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(580.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Sparkle, 2.4);
                        pixel_bold_label(ui, &format!("JunimoBOX {}", crate::i18n::localize_str(concat!("更新日志 · v", env!("CARGO_PKG_VERSION")))), 18.0, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "知道了", PixelBtnStyle::Green).clicked() {
                                self.show_changelog_modal = false;
                                self.config.last_seen_changelog_version = env!("CARGO_PKG_VERSION").to_string();
                                self.config.save();
                            }
                        });
                    });
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical()
                        .id_salt("changelog_scroll")
                        .max_height(380.0)
                        .show(ui, |ui| {
                            if self.changelog_entries.is_empty() {
                                ui.label(RichText::new(i18n::localize_str("暂无内置更新日志记录").as_ref()).color(INK_MUTED));
                            } else {
                                let entries = self.changelog_entries.clone();
                                if self.translator.has_inflight() {
                                    ui.horizontal(|ui| {
                                        crate::loading_anim::junimo_spinner(ui, 16.0);
                                        ui.label(RichText::new(crate::i18n::localize_str("正在自动翻译更新日志…").as_ref()).size(11.5).color(INK_MUTED));
                                    });
                                    ui.add_space(4.0);
                                }
                                for entry in &entries {
                                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                        ui.horizontal(|ui| {
                                            pixel_bold_label(ui, &format!("v{}", entry.version), 15.5, INK_PRIMARY);
                                            pixel_badge(ui, &entry.date, HONEY_SOFT, WOOD_DARK);
                                        });
                                        if !entry.summary.is_empty() {
                                            let sum_tr = self.translator.get_or_request(&entry.summary, true).to_string();
                                            ui.label(RichText::new(sum_tr).size(12.0).color(INK_MUTED));
                                        }
                                        ui.add_space(4.0);
                                        for sec in &entry.sections {
                                            let sec_tr = self.translator.get_or_request(&sec.title, true).to_string();
                                            pixel_bold_label(ui, &sec_tr, 13.0, JUNIMO_GREEN);
                                            for item in &sec.items {
                                                let item_tr = self.translator.get_or_request(item, true).to_string();
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 4.0;
                                                    ui.label(RichText::new("▸").size(12.0).color(JUNIMO_GREEN));
                                                    ui.label(build_inline_rich_job(&item_tr, 12.5, INK_PRIMARY));
                                                });
                                            }
                                            ui.add_space(4.0);
                                        }
                                    });
                                    ui.add_space(8.0);
                                }
                            }
                        });
                });
            });
    }

    fn render_save_dir_modal(&mut self, ctx: &egui::Context) {
        if !self.show_save_dir_modal {
            return;
        }
        if stardew_modal_backdrop(ctx, "save_dir_dim", 175) {
            self.show_save_dir_modal = false;
        }

        egui::Area::new(egui::Id::new("save_dir_modal_card"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(500.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::SaveBox, 2.4);
                        pixel_bold_label(ui, "首次保存 · 请设置默认保存目录", 17.5, INK_PRIMARY);
                    });
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(i18n::localize_str("您正在首次保存截图或导出文件。请先选择一个默认保存目录，后续所有截图与导出文件将自动存入此处（随时可在「系统设置 → 文件与路径」更改）。").as_ref())
                            .size(13.0)
                            .color(INK_MUTED),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if pixel_button(ui, "选择默认保存目录…", PixelBtnStyle::Green).clicked() {
                            if let Some(dir) = rfd::FileDialog::new()
                                .set_title(crate::i18n::localize_str("选择 JunimoBox 默认保存目录").as_ref())
                                .pick_folder()
                            {
                                self.config.default_save_dir = Some(dir);
                                self.config.save();
                                self.show_save_dir_modal = false;
                                if let Some(act) = self.pending_save_action.take() {
                                    self.execute_save_action(act);
                                }
                            }
                        }
                        if pixel_chip_button(ui, "取消", PixelBtnStyle::Parchment).clicked() {
                            self.show_save_dir_modal = false;
                            self.pending_save_action = None;
                        }
                    });
                });
            });
    }

    fn render_mod_org_modals(&mut self, ctx: &egui::Context) {
        // 1. Global Tag & Custom Category Manager Modal
        if self.show_tag_manager_modal {
            if stardew_modal_backdrop(ctx, "tag_mgr_dim", 175) {
                self.show_tag_manager_modal = false;
            }

            egui::Area::new(egui::Id::new("tag_mgr_modal"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(540.0);
                    stardew_panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            pixel_bold_label(ui, "管理 Mod 彩色标签与自定义分类", 17.5, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                    self.show_tag_manager_modal = false;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        stardew_card(ui, HONEY_SOFT, WOOD_BORDER, |ui| {
                            if pixel_checkbox(
                                ui,
                                &mut self.config.keep_old_mod_version,
                                "安装新版保留旧版（更新同名 Mod 前自动归档旧版本）",
                            )
                            .changed()
                            {
                                self.config.save();
                            }
                        });
                        ui.add_space(8.0);
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            pixel_bold_label(ui, "新建彩色标签", 14.0, INK_PRIMARY);
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    Vec2::new(180.0, 26.0),
                                    egui::TextEdit::singleline(&mut self.new_tag_name).hint_text(i18n::localize_str("标签名（如 联机必装）").as_ref()),
                                );
                                if pixel_chip_button(ui, "添加标签", PixelBtnStyle::Green).clicked() {
                                    let nm = self.new_tag_name.clone();
                                    self.mod_org.add_tag(&nm, self.new_tag_color);
                                    self.new_tag_name.clear();
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(i18n::localize_str("选择颜色：").as_ref()).size(12.0).color(INK_MUTED));
                                for &(cname, rgb) in PRESET_TAG_COLORS {
                                    let sel = self.new_tag_color == rgb;
                                    let lbl = if sel { format!("✓ {cname}") } else { cname.to_string() };
                                    let resp = pixel_badge(
                                        ui,
                                        &lbl,
                                        Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                                        Color32::WHITE,
                                    )
                                    .interact(egui::Sense::click())
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                    if resp.clicked() {
                                        self.new_tag_color = rgb;
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            let mut rm_tag = None;
                            ui.horizontal_wrapped(|ui| {
                                for t in &self.mod_org.tags {
                                    let bg = Color32::from_rgb(t.color[0], t.color[1], t.color[2]);
                                    if pixel_badge(ui, &format!("{} ×", t.name), bg, Color32::WHITE)
                                        .interact(egui::Sense::click())
                                        .on_hover_text(i18n::localize_str("点击删除此标签").as_ref())
                                        .clicked()
                                    {
                                        rm_tag = Some(t.id.clone());
                                    }
                                }
                            });
                            if let Some(id) = rm_tag {
                                self.mod_org.remove_tag(&id);
                            }
                        });
                        ui.add_space(8.0);
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            pixel_bold_label(ui, "自定义分类", 14.0, INK_PRIMARY);
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    Vec2::new(180.0, 26.0),
                                    egui::TextEdit::singleline(&mut self.new_cat_name).hint_text(i18n::localize_str("分类名（如 养老种田）").as_ref()),
                                );
                                if pixel_chip_button(ui, "添加分类", PixelBtnStyle::Green).clicked() {
                                    let nm = self.new_cat_name.clone();
                                    self.mod_org.add_category(&nm);
                                    self.new_cat_name.clear();
                                }
                            });
                            ui.add_space(6.0);
                            let mut rm_cat = None;
                            ui.horizontal_wrapped(|ui| {
                                for c in &self.mod_org.custom_categories {
                                    if pixel_chip_button(ui, &format!("{c} ×"), PixelBtnStyle::Parchment).clicked() {
                                        rm_cat = Some(c.clone());
                                    }
                                }
                            });
                            if let Some(c) = rm_cat {
                                self.mod_org.remove_category(&c);
                            }
                        });
                    });
                });
        }

        // 2. Per-Mod Tag / Category / Preset Pixel Icon Editor Modal
        if let Some((mkey, mname)) = self.editing_mod_org.clone() {
            if stardew_modal_backdrop(ctx, "mod_org_dim", 175) {
                self.editing_mod_org = None;
            }

            egui::Area::new(egui::Id::new("mod_org_modal"))
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(540.0);
                    stardew_panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            pixel_bold_label(ui, &format!("编辑标签与图标 · {mname}"), 16.5, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "完成", PixelBtnStyle::Green).clicked() {
                                    self.editing_mod_org = None;
                                }
                            });
                        });
                        ui.add_space(8.0);
                        let cur_meta = self.mod_org.get_meta(&mkey).cloned().unwrap_or_default();

                        // Preset Pixel Icons
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "预设像素风图标", 13.5, INK_PRIMARY);
                                if cur_meta.icon.is_some()
                                    && pixel_chip_button(ui, "清除图标", PixelBtnStyle::Parchment).clicked()
                                {
                                    self.mod_org.set_mod_icon(&mkey, None);
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                                for &icon in ModBadgeIcon::ALL {
                                    let active = cur_meta.icon == Some(icon);
                                    let bg = if active { JUNIMO_SOFT } else { PARCHMENT_BG };
                                    let border = if active { JUNIMO_GREEN } else { WOOD_BORDER };
                                    let resp = egui::Frame::new()
                                        .fill(bg)
                                        .stroke(Stroke::new(1.5_f32, border))
                                        .inner_margin(Margin::symmetric(6, 4))
                                        .show(ui, |ui| {
                                            ui.horizontal(|ui| {
                                                draw_mod_badge_icon(ui, icon, 1.6);
                                                ui.label(RichText::new(icon.label()).size(11.5).color(INK_PRIMARY));
                                            });
                                        })
                                        .response
                                        .interact(egui::Sense::click())
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    if resp.clicked() {
                                        self.mod_org.set_mod_icon(&mkey, Some(icon));
                                    }
                                }
                            });
                        });
                        ui.add_space(8.0);

                        // Colored Tags
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            pixel_bold_label(ui, "打上彩色标签（可多选）", 13.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            let tags = self.mod_org.tags.clone();
                            ui.horizontal_wrapped(|ui| {
                                for t in tags {
                                    let has = cur_meta.tags.iter().any(|id| id == &t.id);
                                    let bg = Color32::from_rgb(t.color[0], t.color[1], t.color[2]);
                                    let lbl = if has { format!("✓ {}", t.name) } else { t.name.clone() };
                                    if pixel_badge(
                                        ui,
                                        &lbl,
                                        if has { bg } else { bg.gamma_multiply(0.55) },
                                        Color32::WHITE,
                                    )
                                    .interact(egui::Sense::click())
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .clicked()
                                    {
                                        self.mod_org.toggle_mod_tag(&mkey, &t.id);
                                    }
                                }
                            });
                        });
                        ui.add_space(8.0);

                        // Manual Custom Category
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            pixel_bold_label(ui, "手动归属分类", 13.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            let cats = self.mod_org.custom_categories.clone();
                            ui.horizontal_wrapped(|ui| {
                                if pixel_chip_button(
                                    ui,
                                    "未分类",
                                    if cur_meta.custom_category.is_none() { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                )
                                .clicked()
                                {
                                    self.mod_org.set_mod_category(&mkey, None);
                                }
                                for c in cats {
                                    let active = cur_meta.custom_category.as_deref() == Some(c.as_str());
                                    if pixel_chip_button(
                                        ui,
                                        &c,
                                        if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                    {
                                        self.mod_org.set_mod_category(&mkey, Some(c));
                                    }
                                }
                            });
                        });
                    });
                });
        }
    }

    fn render_mod_version_manager_modal(&mut self, ctx: &egui::Context) {
        let Some((mkey, mname, cur_ver, cur_path)) = self.version_mgr_mod.clone() else {
            return;
        };
        if stardew_modal_backdrop(ctx, "mod_ver_dim", 175) {
            self.version_mgr_mod = None;
        }

        egui::Area::new(egui::Id::new("mod_ver_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(560.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Chest, 2.4);
                        pixel_bold_label(ui, &format!("MOD 版本管理器 · {mname}"), 16.5, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                self.version_mgr_mod = None;
                            }
                        });
                    });
                    ui.add_space(8.0);

                    stardew_card(ui, JUNIMO_SOFT, JUNIMO_GREEN, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            pixel_badge(ui, "当前运行版本", JUNIMO_GREEN, Color32::WHITE);
                            pixel_bold_label(ui, &format!("v{cur_ver}"), 15.0, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "安装新版(保留当前版)", PixelBtnStyle::Green).clicked() {
                                    let _ = archive_mod_version(&mkey, &cur_ver, &cur_path);
                                    self.version_mgr_list = list_stored_versions(&mkey);
                                    if let Some(files) = rfd::FileDialog::new()
                                        .set_title(format!("选择 {mname} 的新版压缩包"))
                                        .add_filter(crate::i18n::localize_str("Mod 压缩包").as_ref(), &["zip", "7z", "rar", "gz", "tgz", "xz", "tar"])
                                        .pick_files()
                                    {
                                        self.install_paths(&files);
                                        self.version_mgr_list = list_stored_versions(&mkey);
                                    }
                                }
                                if pixel_chip_button(ui, "归档当前版本快照", PixelBtnStyle::Gold).clicked() {
                                    match archive_mod_version(&mkey, &cur_ver, &cur_path) {
                                        Ok(_) => {
                                            self.version_mgr_list = list_stored_versions(&mkey);
                                            self.set_status(format!("已归档 {mname} v{cur_ver} 到本地版本库"), false);
                                        }
                                        Err(e) => self.set_status(e, true),
                                    }
                                }
                            });
                        });
                    });

                    ui.add_space(10.0);
                    pixel_bold_label(
                        ui,
                        &format!("本地已存储版本（{} 个）", self.version_mgr_list.len()),
                        14.0,
                        INK_PRIMARY,
                    );
                    ui.add_space(6.0);

                    let versions = self.version_mgr_list.clone();
                    egui::ScrollArea::vertical()
                        .id_salt("mod_ver_scroll")
                        .max_height(280.0)
                        .show(ui, |ui| {
                            if versions.is_empty() {
                                ui.label(
                                    RichText::new(i18n::localize_str("暂无本地存档版本。开启「安装新版保留旧版」或点击上方「归档当前版本快照」后，即可在此随时切换启动不同版本。").as_ref())
                                        .size(12.5)
                                        .color(INK_MUTED),
                                );
                            } else {
                                for ver in versions {
                                    let is_cur = ver.version == cur_ver;
                                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                        ui.horizontal(|ui| {
                                            pixel_bold_label(ui, &format!("v{}", ver.version), 14.5, INK_PRIMARY);
                                            let kb = (ver.size_bytes / 1024).max(1);
                                            pixel_badge(ui, &format!("{kb} KB"), HONEY_SOFT, WOOD_DARK);
                                            if is_cur {
                                                pixel_badge(ui, "与当前一致", JUNIMO_SOFT, JUNIMO_LO);
                                            }
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if pixel_chip_button(ui, "删除", PixelBtnStyle::Red).clicked()
                                                    && delete_stored_version(&ver).is_ok() {
                                                        self.version_mgr_list = list_stored_versions(&mkey);
                                                    }
                                                if pixel_chip_button(ui, "切换并启用此版本", PixelBtnStyle::Green).clicked() {
                                                    match switch_to_stored_version(
                                                        &mkey,
                                                        &cur_ver,
                                                        &cur_path,
                                                        &ver,
                                                        &self.library_dir,
                                                    ) {
                                                        Ok(dir_name) => {
                                                            self.profiles.set_enabled_in_active(&dir_name, true);
                                                            self.reload_mods();
                                                            self.version_mgr_list = list_stored_versions(&mkey);
                                                            self.version_mgr_mod = Some((
                                                                mkey.clone(),
                                                                mname.clone(),
                                                                ver.version.clone(),
                                                                self.library_dir.join(&dir_name),
                                                            ));
                                                            self.set_status(format!("✓ 已切换并启用 {mname} v{}", ver.version), false);
                                                        }
                                                        Err(e) => self.set_status(e, true),
                                                    }
                                                }
                                            });
                                        });
                                    });
                                    ui.add_space(6.0);
                                }
                            }
                        });
                });
            });
    }
    fn render_licenses_modal(&mut self, ctx: &egui::Context) {
        if stardew_modal_backdrop(ctx, "licenses_dim", 175) {
            self.show_licenses_modal = false;
        }

        egui::Area::new(egui::Id::new("licenses_modal_card"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(580.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Scroll, 2.4);
                        pixel_bold_label(ui, "开源协议与第三方组件", 18.0, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                self.show_licenses_modal = false;
                            }
                        });
                    });
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical()
                        .id_salt("licenses_scroll")
                        .max_height(360.0)
                        .show(ui, |ui| {
                            let items = [
                                ("Generic Mod Config Menu (GMCM API)", "MIT License", "spacechase0 · 游戏内模组参数控制桥接接口"),
                                ("Profiler (SinZ.Profiler)", "MIT License", "SinZ163 · 游戏运行期 Mod 性能耗时采样与分析"),
                                ("Debug Mode (Pathoschild.DebugMode)", "MIT License", "Pathoschild · 游戏内调试信息与 SMAPI 终端技术报告联动"),
                                ("Fusion Pixel Font (缝合像素字体 12px)", "SIL OFL 1.1", "TakWolf · 内置中英文像素字体"),
                                ("SMAPI (Stardew Modding API)", "LGPL-3.0", "Pathoschild · 星露谷物语 Mod 加载器"),
                                ("eframe / egui", "MIT / Apache-2.0", "emilk · 跨平台即时模式 GUI 引擎"),
                                ("serde / serde_json / json5", "MIT / Apache-2.0", "配置文件与 JSON5 manifest 解析"),
                                ("ureq / flate2 / tar / zip / sevenz-rust / unrar", "MIT / Apache-2.0 / BSD", "网络请求与多格式压缩包解压"),
                                ("image / rfd / dirs / chrono / base64", "MIT / Apache-2.0", "图像解码、原生文件框与本地路径管理"),
                            ];
                            for (name, lic, desc) in items {
                                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                    ui.horizontal(|ui| {
                                        pixel_bold_label(ui, name, 13.5, INK_PRIMARY);
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            pixel_badge(ui, lic, JUNIMO_SOFT, JUNIMO_LO);
                                        });
                                    });
                                    ui.label(RichText::new(desc).size(12.0).color(INK_MUTED));
                                });
                                ui.add_space(6.0);
                            }
                        });
                });
            });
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

    fn render_essentials_checklist_ui(&mut self, ui: &mut egui::Ui, max_h: f32) {
        pixel_bold_label(
            ui,
            &onboarding::t("常用基础前置 Mod（可选一键安装）", "Essential Base Mods (Optional One-Click Install)"),
            15.5,
            INK_PRIMARY,
        );
        ui.label(
            RichText::new(onboarding::t(
                "以下为星露谷大多数美化与大型扩展的底层前置框架，勾选你需要的即可批量下载安装。",
                "Core frameworks required by most visual overhauls and large expansions. Pick the ones you want to queue.",
            ))
            .size(12.0)
            .color(INK_MUTED),
        );
        ui.add_space(6.0);

        let installed_flags: Vec<bool> = ESSENTIAL_BASE_MODS
            .iter()
            .map(|e| self.is_essential_installed(e.unique_id, e.nexus_id, e.name))
            .collect();

        egui::ScrollArea::vertical()
            .id_salt("essentials_checklist_sc")
            .max_height(max_h)
            .show(ui, |ui| {
                for (def, &installed) in ESSENTIAL_BASE_MODS.iter().zip(installed_flags.iter()) {
                    stardew_card(ui, PARCHMENT_BG, WOOD_BORDER, |ui| {
                        ui.horizontal(|ui| {
                            if installed {
                                pixel_badge(ui, &onboarding::t("已安装 ✓", "Installed ✓"), JUNIMO_SOFT, JUNIMO_LO);
                            } else {
                                let mut checked = self.essential_selected.contains(&def.nexus_id);
                                if pixel_checkbox(ui, &mut checked, "").changed() {
                                    if checked {
                                        self.essential_selected.insert(def.nexus_id);
                                    } else {
                                        self.essential_selected.remove(&def.nexus_id);
                                    }
                                }
                            }
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    pixel_bold_label(ui, def.name, 13.5, INK_PRIMARY);
                                    ui.label(
                                        RichText::new(format!("#{}", def.nexus_id))
                                            .size(11.0)
                                            .color(INK_MUTED),
                                    );
                                });
                                ui.label(RichText::new(def.role_localized()).size(12.0).color(INK_MUTED));
                            });
                        });
                    });
                    ui.add_space(5.0);
                }
            });

        ui.add_space(8.0);
        let pending: Vec<(&'static str, u64)> = ESSENTIAL_BASE_MODS
            .iter()
            .zip(installed_flags.iter())
            .filter(|(def, &inst)| !inst && self.essential_selected.contains(&def.nexus_id))
            .map(|(def, _)| (def.name, def.nexus_id))
            .collect();

        ui.horizontal_wrapped(|ui| {
            if pixel_chip_button(ui, &onboarding::t("全选未装", "Select Missing"), PixelBtnStyle::Parchment).clicked() {
                for (def, &inst) in ESSENTIAL_BASE_MODS.iter().zip(installed_flags.iter()) {
                    if !inst {
                        self.essential_selected.insert(def.nexus_id);
                    }
                }
            }
            if pixel_chip_button(ui, &onboarding::t("清空", "Clear"), PixelBtnStyle::Parchment).clicked() {
                self.essential_selected.clear();
            }
            let btn_lbl = if pending.is_empty() {
                onboarding::t("请选择要安装的前置", "Select mods to install").into_owned()
            } else {
                format!("{} ({})", onboarding::t("一键安装所选", "Install Selected"), pending.len())
            };
            if pixel_button(
                ui,
                &btn_lbl,
                if pending.is_empty() { PixelBtnStyle::Parchment } else { PixelBtnStyle::Green },
            )
            .clicked()
                && !pending.is_empty()
            {
                let cnt = pending.len();
                for (name, nid) in pending {
                    self.batch_update_queue.push_back((name.to_string(), nid));
                }
                self.pump_batch_update_queue();
                self.set_status(
                    if crate::i18n::active_lang().is_chinese() {
                        format!("已加入 {cnt} 个基础前置到下载安装队列")
                    } else {
                        format!("Queued {cnt} essential mod(s) for download & install")
                    },
                    false,
                );
            }
        });
    }

    fn render_essentials_modal(&mut self, ctx: &egui::Context) {
        if stardew_modal_backdrop(ctx, "essentials_dim", 175) {
            self.show_essentials_modal = false;
        }

        egui::Area::new(egui::Id::new("essentials_modal_card"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(620.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Chest, 2.4);
                        pixel_bold_label(ui, "基础前置 Mod 安装向导", 18.0, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                self.show_essentials_modal = false;
                            }
                        });
                    });
                    ui.add_space(8.0);
                    self.render_essentials_checklist_ui(ui, 340.0);
                });
            });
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

/// Inline Left-to-Right Horizontal Flowchart for Mod Upstream & Downstream Dependencies!
fn render_inline_flowchart(
    ui: &mut egui::Ui,
    mods: &[ModEntry],
    target: &ModEntry,
    enable_dir: &mut Option<String>,
    install_dep: &mut Option<(String, Option<u64>)>,
) {
    let chain = build_dependency_chain(mods, &target.dir_name);
    stardew_card(ui, PARCHMENT_BG, WOOD_BORDER, |ui| {
        ui.horizontal_wrapped(|ui| {
            // Upstream prerequisites -> Current Mod -> Downstream dependents
            if chain.upstream.is_empty() {
                pixel_badge(ui, "无前置", WARM_SURFACE, INK_MUTED);
            } else {
                for node in &chain.upstream {
                    let (bg, fg) = match node.state {
                        DepNodeState::Enabled => (JUNIMO_SOFT, JUNIMO_LO),
                        DepNodeState::DisabledInLibrary => (HONEY_SOFT, WOOD_DARK),
                        DepNodeState::Missing => (BERRY_SOFT, BERRY_LO),
                    };
                    pixel_badge(ui, &node.id_or_name, bg, fg);
                    if node.state == DepNodeState::DisabledInLibrary {
                        if let Some(d) = &node.dir_name {
                            if pixel_chip_button(ui, "开启", PixelBtnStyle::Green).clicked() {
                                *enable_dir = Some(d.clone());
                            }
                        }
                    } else if node.state == DepNodeState::Missing
                        && pixel_chip_button(ui, "安装", PixelBtnStyle::Gold).clicked()
                    {
                        let nid = lookup_known_prereq_nexus_id(&node.id_or_name);
                        *install_dep = Some((node.id_or_name.clone(), nid));
                    }
                    ui.label(RichText::new("──▶").color(WOOD_DARK));
                }
            }

            pixel_badge(ui, &format!("★ {}", target.name), WOOD_DARK, PARCHMENT_HI);

            if !chain.downstream.is_empty() {
                ui.label(RichText::new("──▶").color(WOOD_DARK));
                for child in &chain.downstream {
                    pixel_badge(ui, child, CREAM_CARD, INK_PRIMARY);
                }
            }
        });
    });
}

fn render_json_visual_fields_translated(
    ui: &mut egui::Ui,
    val: &mut Value,
    prefix: &str,
    mut translator: Option<&mut TranslateManager>,
    auto_tr: bool,
) {
    if let Value::Object(map) = val {
        for (k, v) in map.iter_mut() {
            let full_key = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            let display = match translator.as_deref_mut() {
                Some(tr) => tr.get_or_request(k, auto_tr).to_string(),
                None => full_key.clone(),
            };
            match v {
                Value::Bool(b) => {
                    ui.horizontal(|ui| {
                        if toggle_switch(ui, *b).clicked() {
                            *b = !*b;
                        }
                        ui.label(&display).on_hover_text(&full_key);
                    });
                }
                Value::Number(n) => {
                    ui.horizontal(|ui| {
                        ui.label(&display).on_hover_text(&full_key);
                        if let Some(i) = n.as_i64() {
                            let mut tmp = i;
                            if ui.add(egui::DragValue::new(&mut tmp)).changed() {
                                *n = serde_json::Number::from(tmp);
                            }
                        } else if let Some(f) = n.as_f64() {
                            let mut tmp = f;
                            if ui.add(egui::DragValue::new(&mut tmp).speed(0.1)).changed() {
                                if let Some(num) = serde_json::Number::from_f64(tmp) {
                                    *n = num;
                                }
                            }
                        }
                    });
                }
                Value::String(st) => {
                    ui.horizontal(|ui| {
                        ui.label(&display).on_hover_text(&full_key);
                        ui.text_edit_singleline(st);
                    });
                }
                Value::Object(_) => {
                    ui.collapsing(&display, |ui| {
                        render_json_visual_fields_translated(
                            ui,
                            v,
                            &full_key,
                            translator.as_deref_mut(),
                            auto_tr,
                        );
                    });
                }
                _ => {}
            }
        }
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
                has_update: m
                    .unique_ids
                    .iter()
                    .any(|uid| self.available_updates.contains_key(&uid.to_lowercase())),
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
            enable_debug_mode: self.config.enable_debug_mode,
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

    fn render_theme_settings_panel(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "外观与主题系统", 16.0, INK_PRIMARY);
                pixel_badge(ui, "支持自定义主题包", JUNIMO_SOFT, JUNIMO_LO);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_chip_button(ui, "刷新列表", PixelBtnStyle::Parchment).clicked() {
                        self.installed_themes = list_all_themes();
                        self.set_status("已重新扫描主题目录", false);
                    }
                    if pixel_chip_button(ui, "打开主题目录", PixelBtnStyle::Wood).clicked() {
                        Self::open_in_finder(&user_themes_dir());
                    }
                    if pixel_chip_button(ui, "安装主题 (.zip)", PixelBtnStyle::Gold).clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter(crate::i18n::localize_str("JunimoBox 主题包").as_ref(), &["zip"])
                            .pick_file()
                        {
                            match install_theme_from_path(&path) {
                                Ok(m) => {
                                    self.installed_themes = list_all_themes();
                                    self.set_status(format!("已安装主题：{} (v{})", m.name, m.version), false);
                                }
                                Err(e) => self.set_status(e, true),
                            }
                        }
                    }
                    if pixel_chip_button(ui, "安装主题文件夹", PixelBtnStyle::Parchment).clicked() {
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            match install_theme_from_path(&folder) {
                                Ok(m) => {
                                    self.installed_themes = list_all_themes();
                                    self.set_status(format!("已安装主题：{} (v{})", m.name, m.version), false);
                                }
                                Err(e) => self.set_status(e, true),
                            }
                        }
                    }
                });
            });

            ui.add_space(6.0);
            ui.label(
                RichText::new(i18n::localize_str("默认启动始终使用「星露谷主题（Rust 原生）」。切换为「简约主题」将保留原生界面并通过零 Electron 本地桥接打开基于 React + shadcn/ui 构建的极简页面；也支持按 JunimoBox Theme Standard v1.0 导入第三方主题。").as_ref())
                .size(12.5)
                .color(INK_MUTED),
            );
            ui.add_space(8.0);

            let themes_snapshot = self.installed_themes.clone();
            let active_id = self.config.active_theme_id.clone();
            let mut pick_theme: Option<String> = None;
            let mut remove_theme: Option<String> = None;

            for t in &themes_snapshot {
                let is_active = t.manifest.id == active_id;
                let border = if is_active { JUNIMO_GREEN } else { WOOD_BORDER };
                let fill = if is_active { JUNIMO_SOFT } else { CREAM_CARD };
                stardew_card(ui, fill, border, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, &t.manifest.name, 14.5, INK_PRIMARY);
                                let engine_badge = match t.manifest.engine {
                                    ThemeEngine::NativeEgui => "Rust · egui 原生",
                                    ThemeEngine::WebBridge => "React · shadcn/ui / Web 桥接",
                                };
                                pixel_badge(ui, engine_badge, HONEY_SOFT, WOOD_DARK);
                                if t.builtin {
                                    pixel_badge(ui, "系统自带", PARCHMENT_BG, INK_MUTED);
                                }
                                if is_active {
                                    pixel_badge(ui, "当前使用", JUNIMO_GREEN, Color32::WHITE);
                                }
                            });
                            ui.label(
                                RichText::new(format!(
                                    "{} · 作者: {} · v{}",
                                    t.manifest.description, t.manifest.author, t.manifest.version
                                ))
                                .size(12.0)
                                .color(INK_MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !t.builtin
                                && pixel_chip_button(ui, "卸载", PixelBtnStyle::Red).clicked()
                            {
                                remove_theme = Some(t.manifest.id.clone());
                            }
                            let btn_txt = if t.manifest.engine == ThemeEngine::WebBridge {
                                if is_active { "打开简约页面" } else { "切换并打开" }
                            } else if is_active {
                                "使用中"
                            } else {
                                "切换到此主题"
                            };
                            let btn_style = if is_active {
                                PixelBtnStyle::Green
                            } else {
                                PixelBtnStyle::Gold
                            };
                            if pixel_chip_button(ui, btn_txt, btn_style).clicked() {
                                pick_theme = Some(t.manifest.id.clone());
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }

            if let Some(id) = pick_theme {
                self.activate_theme(ui.ctx(), &id, true);
            }
            if let Some(id) = remove_theme {
                match uninstall_user_theme(&id) {
                    Ok(_) => {
                        if self.config.active_theme_id == id {
                            self.activate_theme(ui.ctx(), DEFAULT_THEME_ID, false);
                        }
                        self.installed_themes = list_all_themes();
                        self.set_status("已卸载第三方主题", false);
                    }
                    Err(e) => self.set_status(e, true),
                }
            }
            if let Some(b) = &self.theme_bridge {
                ui.label(
                    RichText::new(format!("本地轻量主题桥接已就绪：{}", b.url()))
                        .size(12.0)
                        .color(JUNIMO_GREEN),
                );
            }
        });
    }

    /// Built-in lightweight Stardew Valley Wiki reader powered purely by MediaWiki API + local cache.
    fn render_wiki_view(&mut self, ui: &mut egui::Ui) {
        // Lazy-load default landing page on first visit to Wiki tab
        if self.wiki.current_page.is_none()
            && !self.wiki.loading_page
            && !self.wiki.webview_verifying
            && self.wiki.last_error.is_none()
        {
            let lang = self.wiki.lang;
            let initial_title = if lang == WikiLang::Zh {
                "铱锭".to_string()
            } else {
                "Iridium Bar".to_string()
            };
            self.wiki.open_page(lang, initial_title, false, true);
        }

        let mode_label = match self.config.wiki_display_mode {
            WikiDisplayMode::Aggregate => format!("聚合模式 · {} 个维基源", self.wiki.active_sources().len()),
            WikiDisplayMode::Selected => self.wiki.current_source().name,
        };
        let opp_label = match self.wiki.lang {
            WikiLang::Zh => "切至 English",
            WikiLang::En => "切至 中文",
        };
        let mut do_switch_lang = false;
        let mut do_back = false;
        let mut do_forward = false;
        let mut do_refresh = false;
        let mut open_wiki_settings = false;
        let mut open_ext_url: Option<String> = None;

        page_header_banner(
            ui,
            PixelIcon::Scroll,
            &format!("星露谷百科 · {mode_label}"),
            "多维基源聚合检索 · 直连/代理切换 · 原生 WebView 防 403 闭环 · 本地离线缓存",
            |ui| {
                if pixel_chip_button(ui, "百科设置 ⚙", PixelBtnStyle::Parchment).clicked() {
                    open_wiki_settings = true;
                }
                if let Some(page) = &self.wiki.current_page {
                    if pixel_chip_button(ui, "浏览器打开", PixelBtnStyle::Parchment).clicked() {
                        open_ext_url = Some(page.source_url.clone());
                    }
                }
                if pixel_chip_button(ui, "刷新", PixelBtnStyle::Parchment).clicked() {
                    do_refresh = true;
                }
                if pixel_chip_button(ui, opp_label, PixelBtnStyle::Gold).clicked() {
                    do_switch_lang = true;
                }
                if self.wiki.can_go_forward()
                    && pixel_chip_button(ui, "前进 →", PixelBtnStyle::Wood).clicked()
                {
                    do_forward = true;
                }
                if self.wiki.can_go_back()
                    && pixel_chip_button(ui, "← 返回", PixelBtnStyle::Wood).clicked()
                {
                    do_back = true;
                }
            },
        );

        if open_wiki_settings {
            self.view = ActiveView::Guide;
            self.settings_category = 4;
            self.view_switched_at = Instant::now();
        }
        if let Some(u) = open_ext_url {
            open_url_in_browser(&u);
        }
        if do_switch_lang {
            self.wiki.switch_language();
            self.config.wiki_lang = self.wiki.lang.code().to_string();
            self.config.save();
        }
        if do_back {
            self.wiki.go_back();
        }
        if do_forward {
            self.wiki.go_forward();
        }
        if do_refresh {
            if let Some(p) = self.wiki.current_page.clone() {
                self.wiki.open_page_in_source(&p.source_id, p.title, true, false, None);
            }
        }

        self.render_view_first_time_guide(ui, "wiki", self.wiki.current_page.is_some());
        {
            let family = if self.config.wiki_font_preset == "mono" {
                egui::FontFamily::Monospace
            } else {
                egui::FontFamily::Proportional
            };
            let sz = self.config.wiki_font_size.clamp(11.0, 22.0);
            ui.style_mut().text_styles.insert(egui::TextStyle::Body, egui::FontId::new(sz, family));
        }

        // Row 1: Search bar + Source strip + Typography + Recent searches
        stardew_panel(ui, |ui| {
            let mut run_search = false;
            ui.horizontal(|ui| {
                let search_w = (ui.available_width() - 110.0).max(240.0);
                let search_resp = pixel_search_box(
                    ui,
                    &mut self.wiki.query,
                    "输入词条搜索（如：铱锭、潘妮、姜岛、社区中心…）按回车多源检索",
                    search_w,
                );
                if search_resp.lost_focus()
                    && ui.input(|i| i.key_pressed(Key::Enter))
                    && !self.wiki.query.trim().is_empty()
                {
                    run_search = true;
                }
                if pixel_button(ui, "搜索", PixelBtnStyle::Green).clicked() {
                    run_search = true;
                }
                if self.wiki.searching || self.wiki.webview_verifying {
                    junimo_spinner(ui, 22.0);
                }
            });
            if run_search {
                let q = self.wiki.query.trim().to_string();
                if !q.is_empty() {
                    self.config.wiki_recent_searches.retain(|x| x != &q);
                    self.config.wiki_recent_searches.insert(0, q.clone());
                    self.config.wiki_recent_searches.truncate(10);
                    self.config.save();
                    if self.config.wiki_display_mode == WikiDisplayMode::Selected {
                        let lang = self.wiki.lang;
                        if self.wiki.has_cached_page(lang, &q) {
                            self.wiki.search_groups.clear();
                            self.wiki.open_page(lang, q, false, true);
                        } else {
                            self.wiki.trigger_search();
                        }
                    } else {
                        self.wiki.trigger_search();
                    }
                    ui.ctx().request_repaint();
                }
            }

            // Quick Wiki Source & Network Mode strip
            ui.add_space(4.0);
            let mut quick_switch_source: Option<String> = None;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(i18n::localize_str("维基源：").as_ref()).size(11.5).color(INK_MUTED));
                let agg_active = self.config.wiki_display_mode == WikiDisplayMode::Aggregate;
                if pixel_chip_button(
                    ui,
                    if agg_active { "✓ 聚合模式" } else { "聚合模式" },
                    if agg_active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                {
                    self.config.wiki_display_mode = if agg_active {
                        WikiDisplayMode::Selected
                    } else {
                        WikiDisplayMode::Aggregate
                    };
                    self.config.save();
                    self.wiki.sync_config(&self.config);
                }
                let active_srcs = self.wiki.active_sources().to_vec();
                for src in &active_srcs {
                    let is_cur = self.wiki.active_source_id == src.id;
                    if pixel_chip_button(
                        ui,
                        &src.short_tag,
                        if is_cur { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        quick_switch_source = Some(src.id.clone());
                    }
                }
                ui.add_space(6.0);
                let net_lbl = match self.config.wiki_network_mode {
                    WikiNetworkMode::Auto => "网络: 智能直连",
                    WikiNetworkMode::Direct => "网络: 强制直连",
                    WikiNetworkMode::Proxy => "网络: 代理通道",
                };
                if pixel_chip_button(ui, net_lbl, PixelBtnStyle::Parchment).clicked() {
                    self.config.wiki_network_mode = match self.config.wiki_network_mode {
                        WikiNetworkMode::Auto => WikiNetworkMode::Direct,
                        WikiNetworkMode::Direct => WikiNetworkMode::Proxy,
                        WikiNetworkMode::Proxy => WikiNetworkMode::Auto,
                    };
                    self.config.save();
                    self.wiki.sync_config(&self.config);
                }
            });
            if let Some(src_id) = quick_switch_source {
                let target_title = self
                    .wiki
                    .current_page
                    .as_ref()
                    .map(|p| p.title.clone())
                    .unwrap_or_else(|| "铱锭".to_string());
                self.wiki.open_page_in_source(&src_id, target_title, false, true, None);
            }

            // Curated typography settings strip (preset font, font size, letter spacing)
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(i18n::localize_str("阅读排版：").as_ref()).size(11.5).color(INK_MUTED));
                for (preset, lbl) in [("default", "像素默认"), ("sans", "清晰阅读"), ("mono", "等宽字体")] {
                    let active = self.config.wiki_font_preset == preset;
                    if pixel_chip_button(ui, lbl, if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment }).clicked() {
                        self.config.wiki_font_preset = preset.to_string();
                        self.config.save();
                    }
                }
                ui.add_space(6.0);
                ui.label(RichText::new(format!("字号 {:.0}", self.config.wiki_font_size)).size(11.5).color(INK_MUTED));
                if pixel_chip_button(ui, "A-", PixelBtnStyle::Parchment).clicked() {
                    self.config.wiki_font_size = (self.config.wiki_font_size - 1.0).clamp(11.0, 22.0);
                    self.config.save();
                }
                if pixel_chip_button(ui, "A+", PixelBtnStyle::Parchment).clicked() {
                    self.config.wiki_font_size = (self.config.wiki_font_size + 1.0).clamp(11.0, 22.0);
                    self.config.save();
                }
                ui.add_space(6.0);
                ui.label(RichText::new(format!("字距 {:.1}", self.config.wiki_letter_spacing)).size(11.5).color(INK_MUTED));
                if pixel_chip_button(ui, "-", PixelBtnStyle::Parchment).clicked() {
                    self.config.wiki_letter_spacing = (self.config.wiki_letter_spacing - 0.5).clamp(0.0, 3.0);
                    self.config.save();
                }
                if pixel_chip_button(ui, "+", PixelBtnStyle::Parchment).clicked() {
                    self.config.wiki_letter_spacing = (self.config.wiki_letter_spacing + 0.5).clamp(0.0, 3.0);
                    self.config.save();
                }
            });

            ui.add_space(6.0);
            let mut quick_pick: Option<String> = None;
            let mut clear_recent = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(i18n::localize_str("最近搜索：").as_ref()).size(12.5).color(INK_MUTED));
                if self.config.wiki_recent_searches.is_empty() {
                    ui.label(RichText::new(i18n::localize_str("暂无搜索记录，在上方输入词条按回车即可记录").as_ref()).size(12.0).color(INK_MUTED));
                } else {
                    for term in &self.config.wiki_recent_searches {
                        if pixel_chip_button(ui, term, PixelBtnStyle::Parchment).clicked() {
                            quick_pick = Some(term.clone());
                        }
                    }
                    if pixel_chip_button(ui, "清空", PixelBtnStyle::Red).clicked() {
                        clear_recent = true;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let toc_lbl = if self.wiki_toc_collapsed { "展开目录 ◂" } else { "收起目录 ▸" };
                    if pixel_chip_button(ui, toc_lbl, PixelBtnStyle::Gold).clicked() {
                        self.wiki_toc_collapsed = !self.wiki_toc_collapsed;
                    }
                });
            });
            if clear_recent {
                self.config.wiki_recent_searches.clear();
                self.config.save();
            }
            if let Some(t) = quick_pick {
                self.wiki.query = t;
                self.wiki.trigger_search();
            }

            // Aggregated Search Results (merged by title, with per-source version chips)
            if !self.wiki.search_groups.is_empty() || !self.wiki.search_cf_warnings.is_empty() {
                ui.add_space(6.0);
                let groups = self.wiki.search_groups.clone();
                let cf_warns = self.wiki.search_cf_warnings.clone();
                let mut picked_variant: Option<(String, String, Vec<WikiPageVariant>)> = None;
                let mut verify_cf_search: Option<crate::wiki::CfChallengeInfo> = None;
                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                    ui.horizontal(|ui| {
                        pixel_bold_label(
                            ui,
                            &format!("聚合搜索结果（{} 个词条）", groups.len()),
                            13.5,
                            INK_PRIMARY,
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "收起", PixelBtnStyle::Parchment).clicked() {
                                self.wiki.search_groups.clear();
                                self.wiki.search_cf_warnings.clear();
                            }
                        });
                    });
                    if !cf_warns.is_empty() {
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(crate::i18n::localize_str("以下维基源触发 CF 防护：").as_ref())
                                    .size(11.5)
                                    .color(BERRY_WARN),
                            );
                            for cf in &cf_warns {
                                if pixel_chip_button(
                                    ui,
                                    &format!("WebView 验证「{}」", cf.source_name),
                                    PixelBtnStyle::Gold,
                                )
                                .clicked()
                                {
                                    verify_cf_search = Some(cf.clone());
                                }
                            }
                        });
                    }
                    ui.add_space(4.0);
                    for grp in groups.iter().take(10) {
                        let variants: Vec<WikiPageVariant> = grp
                            .variants
                            .iter()
                            .map(|v| WikiPageVariant {
                                source_id: v.source_id.clone(),
                                source_tag: v.source_tag.clone(),
                                title: v.title.clone(),
                            })
                            .collect();
                        ui.horizontal_wrapped(|ui| {
                            if pixel_chip_button(ui, &grp.display_title, PixelBtnStyle::Gold).clicked() {
                                if let Some(first) = grp.variants.first() {
                                    picked_variant = Some((
                                        first.source_id.clone(),
                                        first.title.clone(),
                                        variants.clone(),
                                    ));
                                }
                            }
                            for v in &grp.variants {
                                if pixel_chip_button(ui, &v.source_tag, PixelBtnStyle::Parchment).clicked() {
                                    picked_variant = Some((
                                        v.source_id.clone(),
                                        v.title.clone(),
                                        variants.clone(),
                                    ));
                                }
                            }
                            if let Some(snip) = grp.variants.iter().find(|v| !v.snippet.is_empty()).map(|v| &v.snippet) {
                                ui.label(RichText::new(snip).size(12.0).color(INK_MUTED));
                            }
                        });
                    }
                });
                if let Some(cf) = verify_cf_search {
                    self.wiki.start_webview_verify(cf, None, true);
                }
                if let Some((src_id, title, variants)) = picked_variant {
                    self.wiki.open_page_in_source(&src_id, title, false, true, Some(variants));
                }
            }
        });

        ui.add_space(8.0);

        // Dedicated Cloudflare 403 Native WebView Closed-Loop Verification Banner
        if let Some(cf) = self.wiki.pending_cf.clone() {
            stardew_card(ui, HONEY_SOFT, WOOD_DARK, |ui| {
                ui.horizontal(|ui| {
                    draw_pixel_icon(ui, PixelIcon::Sparkle, 2.0);
                    pixel_bold_label(
                        ui,
                        &format!("「{}」触发了 Cloudflare 人机验证（403）", cf.source_name),
                        14.5,
                        INK_PRIMARY,
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "{} — 点击下方拉起系统原生 WebView 完成验证，通过后将自动在 WebView 内请求 API 并回传至此渲染，同时缓存会话凭证避免重复验证。",
                        cf.detail
                    ))
                    .size(12.0)
                    .color(INK_MUTED),
                );
                ui.add_space(6.0);
                let mut do_webview = false;
                let mut do_direct_retry = false;
                let mut do_bwiki = false;
                let mut do_browser = false;
                ui.horizontal_wrapped(|ui| {
                    if self.config.wiki_webview_fallback
                        && pixel_button(
                            ui,
                            if self.wiki.webview_verifying {
                                "等待原生 WebView 验证…"
                            } else {
                                "拉起原生 WebView 验证并渲染"
                            },
                            PixelBtnStyle::Green,
                        )
                        .clicked()
                    {
                        do_webview = true;
                    }
                    if pixel_chip_button(ui, "切换强制直连重试", PixelBtnStyle::Gold).clicked() {
                        do_direct_retry = true;
                    }
                    if cf.source_id != "bwiki_zh"
                        && pixel_chip_button(ui, "改用 BWIKI 中文百科", PixelBtnStyle::Parchment).clicked()
                    {
                        do_bwiki = true;
                    }
                    if pixel_chip_button(ui, "系统浏览器打开", PixelBtnStyle::Parchment).clicked() {
                        do_browser = true;
                    }
                });
                if do_webview {
                    let cur_title = self
                        .wiki
                        .current_page
                        .as_ref()
                        .map(|p| p.title.clone())
                        .or_else(|| {
                            let q = self.wiki.query.trim();
                            if q.is_empty() { None } else { Some(q.to_string()) }
                        });
                    self.wiki.start_webview_verify(cf.clone(), cur_title, false);
                }
                if do_direct_retry {
                    self.config.wiki_network_mode = WikiNetworkMode::Direct;
                    self.config.save();
                    self.wiki.sync_config(&self.config);
                    let target = self
                        .wiki
                        .current_page
                        .as_ref()
                        .map(|p| p.title.clone())
                        .unwrap_or_else(|| {
                            let q = self.wiki.query.trim();
                            if q.is_empty() { "铱锭".to_string() } else { q.to_string() }
                        });
                    self.wiki.open_page_in_source(&cf.source_id, target, true, false, None);
                }
                if do_bwiki {
                    let target = self
                        .wiki
                        .current_page
                        .as_ref()
                        .map(|p| p.title.clone())
                        .unwrap_or_else(|| {
                            let q = self.wiki.query.trim();
                            if q.is_empty() { "铱锭".to_string() } else { q.to_string() }
                        });
                    self.wiki.open_page_in_source("bwiki_zh", target, false, true, None);
                }
                if do_browser {
                    open_url_in_browser(&cf.page_url);
                }
            });
            ui.add_space(6.0);
        } else if let Some(err) = self.wiki.last_error.clone() {
            if let Some(sol) = match_bug_solution(&err) {
                if let Some(act) = self.render_visual_bug_solution_card(ui, &sol) {
                    self.execute_bug_fix_action(act);
                }
            } else {
                stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                    ui.label(RichText::new(err).size(13.5).color(BERRY_WARN));
                });
            }
            ui.add_space(6.0);
        }

        if let Some(note) = self.wiki.notice.clone() {
            stardew_card(ui, HONEY_SOFT, WOOD_BORDER, |ui| {
                ui.label(RichText::new(note).size(13.0).color(INK_PRIMARY));
            });
            ui.add_space(6.0);
        }

        if self.wiki.loading_page || self.wiki.webview_verifying {
            stardew_panel(ui, |ui| {
                junimo_loader(
                    ui,
                    Some(if self.wiki.webview_verifying {
                        "等待原生 WebView 完成人机验证并回传数据"
                    } else {
                        "祝尼魔正在翻百科"
                    }),
                );
            });
            return;
        }

        let Some(page) = self.wiki.current_page.clone() else {
            return;
        };

        let mut nav_target: Option<String> = None;
        let mut ext_target: Option<String> = None;

        egui::ScrollArea::vertical()
            .id_salt("wiki_article_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let total_w = ui.available_width().max(540.0);
                let has_sidebar = !self.wiki_toc_collapsed && (page.infobox.is_some() || !page.sections.is_empty());
                let gap = 8.0;
                let right_w = if has_sidebar {
                    (total_w * 0.30).clamp(220.0, 290.0)
                } else {
                    0.0
                };
                let left_w = if has_sidebar { total_w - gap - right_w } else { total_w };

                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;

                    // Left: Main rich-text article
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            stardew_panel(ui, |ui| {
                                let mut switch_variant: Option<(String, String)> = None;
                                ui.horizontal_wrapped(|ui| {
                                    pixel_bold_label(ui, &page.display_title, 20.0, INK_PRIMARY);
                                    pixel_badge(ui, &page.source_tag, CREAM_CARD, WOOD_DARK);
                                    if page.via_webview {
                                        pixel_badge(ui, "WebView 闭环拉取", JUNIMO_SOFT, JUNIMO_LO);
                                    } else if page.from_cache {
                                        pixel_badge(ui, "本地离线缓存", JUNIMO_SOFT, JUNIMO_LO);
                                    } else {
                                        pixel_badge(ui, "实时 API 拉取", HONEY_SOFT, WOOD_DARK);
                                    }
                                });
                                if self.wiki.current_variants.len() > 1 {
                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new(crate::i18n::localize_str("切换维基版本：").as_ref()).size(12.0).color(INK_MUTED));
                                        for v in &self.wiki.current_variants {
                                            let is_cur = v.source_id == page.source_id;
                                            if pixel_chip_button(
                                                ui,
                                                &v.source_tag,
                                                if is_cur { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                            )
                                            .clicked()
                                                && !is_cur
                                            {
                                                switch_variant = Some((v.source_id.clone(), v.title.clone()));
                                            }
                                        }
                                    });
                                }
                                if let Some((sid, stitle)) = switch_variant {
                                    self.wiki.open_page_in_source(&sid, stitle, false, true, None);
                                }
                                ui.add_space(8.0);

                                for block in &page.blocks {
                                    match block {
                                        WikiBlock::Heading { level, text } => {
                                            ui.add_space(8.0);
                                            let sz = match level {
                                                2 => 16.5,
                                                3 => 15.0,
                                                _ => 14.0,
                                            };
                                            let heading_resp = ui.label(RichText::new(text).size(sz).strong().color(WOOD_DARK));
                                            if self.wiki_scroll_target.as_deref() == Some(text.as_str()) {
                                                heading_resp.scroll_to_me(Some(Align::TOP));
                                                self.wiki_scroll_target = None;
                                            }
                                            ui.separator();
                                        }
                                        WikiBlock::Paragraph { inlines } => {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                for inl in inlines {
                                                    match inl {
                                                        WikiInline::Text { text } => {
                                                            let mut rt = RichText::new(text)
                                                                .size(self.config.wiki_font_size.clamp(11.0, 22.0))
                                                                .extra_letter_spacing(self.config.wiki_letter_spacing.clamp(0.0, 3.0))
                                                                .color(INK_PRIMARY);
                                                            if self.config.wiki_font_preset == "mono" {
                                                                rt = rt.monospace();
                                                            }
                                                            ui.label(rt);
                                                        }
                                                        WikiInline::Bold { text } => {
                                                            let mut rt = RichText::new(text)
                                                                .strong()
                                                                .size(self.config.wiki_font_size.clamp(11.0, 22.0))
                                                                .extra_letter_spacing(self.config.wiki_letter_spacing.clamp(0.0, 3.0))
                                                                .color(INK_PRIMARY);
                                                            if self.config.wiki_font_preset == "mono" {
                                                                rt = rt.monospace();
                                                            }
                                                            ui.label(rt);
                                                        }
                                                        WikiInline::Italic { text } => {
                                                            ui.label(
                                                                RichText::new(text)
                                                                    .italics()
                                                                    .size(self.config.wiki_font_size.clamp(11.0, 22.0))
                                                                    .extra_letter_spacing(self.config.wiki_letter_spacing.clamp(0.0, 3.0))
                                                                    .color(INK_MUTED),
                                                            );
                                                        }
                                                        WikiInline::Code { text } => {
                                                            ui.label(RichText::new(text).monospace().size(13.0).color(WOOD_DARK));
                                                        }
                                                        WikiInline::Link { text, target, external } => {
                                                            let resp = ui
                                                                .add(
                                                                    egui::Label::new(
                                                                        RichText::new(text)
                                                                            .size(self.config.wiki_font_size.clamp(11.0, 22.0))
                                                                            .extra_letter_spacing(self.config.wiki_letter_spacing.clamp(0.0, 3.0))
                                                                            .color(JUNIMO_GREEN)
                                                                            .underline(),
                                                                    )
                                                                    .sense(egui::Sense::click()),
                                                                )
                                                                .on_hover_cursor(CursorIcon::PointingHand);
                                                            if resp.clicked() {
                                                                if *external {
                                                                    ext_target = Some(target.clone());
                                                                } else {
                                                                    nav_target = Some(target.clone());
                                                                }
                                                            }
                                                        }
                                                        WikiInline::InlineImage { url, alt } => {
                                                            let on_screen = ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, Vec2::splat(20.0)));
                                                            match self.wiki.image_state_if_visible(url, on_screen) {
                                                                WikiImageState::Ready(tex) => {
                                                                    let sz = tex.size_vec2();
                                                                    let scale = (20.0 / sz.y.max(1.0)).min(1.0);
                                                                    ui.image((tex.id(), sz * scale));
                                                                }
                                                                WikiImageState::Loading => junimo_spinner(ui, 18.0),
                                                                WikiImageState::Failed => {
                                                                    if !alt.is_empty() {
                                                                        ui.label(RichText::new(format!("[{alt}]")).size(11.5).color(INK_MUTED));
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            });
                                            ui.add_space(4.0);
                                        }
                                        WikiBlock::List { ordered, items } => {
                                            for (idx, item) in items.iter().enumerate() {
                                                ui.horizontal_wrapped(|ui| {
                                                    let bullet = if *ordered {
                                                        format!("{}.", idx + 1)
                                                    } else {
                                                        "•".to_string()
                                                    };
                                                    ui.label(RichText::new(bullet).size(13.5).color(WOOD_DARK));
                                                    for inl in item {
                                                        match inl {
                                                            WikiInline::Link { text, target, external } => {
                                                                let resp = ui
                                                                    .add(
                                                                        egui::Label::new(
                                                                            RichText::new(text)
                                                                                .size(13.5)
                                                                                .color(JUNIMO_GREEN)
                                                                                .underline(),
                                                                        )
                                                                        .sense(egui::Sense::click()),
                                                                    )
                                                                    .on_hover_cursor(CursorIcon::PointingHand);
                                                                if resp.clicked() {
                                                                    if *external {
                                                                        ext_target = Some(target.clone());
                                                                    } else {
                                                                        nav_target = Some(target.clone());
                                                                    }
                                                                }
                                                            }
                                                            WikiInline::Bold { text } => {
                                                                ui.label(RichText::new(text).strong().size(13.5).color(INK_PRIMARY));
                                                            }
                                                            WikiInline::Text { text }
                                                            | WikiInline::Italic { text }
                                                            | WikiInline::Code { text } => {
                                                                ui.label(RichText::new(text).size(13.5).color(INK_PRIMARY));
                                                            }
                                                            WikiInline::InlineImage { url, .. } => {
                                                                let on_screen = ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, Vec2::splat(18.0)));
                                                                match self.wiki.image_state_if_visible(url, on_screen) {
                                                                    WikiImageState::Ready(tex) => {
                                                                        let sz = tex.size_vec2();
                                                                        let scale = (18.0 / sz.y.max(1.0)).min(1.0);
                                                                        ui.image((tex.id(), sz * scale));
                                                                    }
                                                                    WikiImageState::Loading => junimo_spinner(ui, 18.0),
                                                                    WikiImageState::Failed => {}
                                                                }
                                                            }
                                                        }
                                                    }
                                                });
                                            }
                                            ui.add_space(4.0);
                                        }
                                        WikiBlock::Quote { text } => {
                                            stardew_card(ui, HONEY_SOFT, WOOD_BORDER, |ui| {
                                                ui.label(RichText::new(text).italics().size(13.0).color(INK_PRIMARY));
                                            });
                                            ui.add_space(4.0);
                                        }
                                        WikiBlock::Image { url, alt, caption } => {
                                            let ph = Vec2::new(120.0, 84.0);
                                            let on_screen = ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, ph));
                                            let shown = match self.wiki.image_state_if_visible(url, on_screen) {
                                                WikiImageState::Ready(tex) => {
                                                    let sz = tex.size_vec2();
                                                    let max_w = (left_w - 48.0).min(360.0);
                                                    let scale = (max_w / sz.x.max(1.0)).min(1.0);
                                                    ui.image((tex.id(), sz * scale));
                                                    true
                                                }
                                                WikiImageState::Loading => {
                                                    junimo_image_placeholder(ui, ph);
                                                    true
                                                }
                                                WikiImageState::Failed => false,
                                            };
                                            if shown {
                                                if !caption.is_empty() || !alt.is_empty() {
                                                    ui.label(
                                                        RichText::new(if !caption.is_empty() { caption } else { alt })
                                                            .size(11.5)
                                                            .color(INK_MUTED),
                                                    );
                                                }
                                                ui.add_space(4.0);
                                            }
                                        }
                                        WikiBlock::Table { headers, rows } => {
                                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                                egui::ScrollArea::horizontal()
                                                    .id_salt(format!("wiki_tbl_{}", rows.len()))
                                                    .show(ui, |ui| {
                                                        egui::Grid::new(format!("wiki_grid_{}_{}", headers.len(), rows.len()))
                                                            .striped(true)
                                                            .spacing([12.0, 5.0])
                                                            .show(ui, |ui| {
                                                                if !headers.is_empty() {
                                                                    for h in headers {
                                                                        ui.label(RichText::new(h).strong().size(12.5).color(WOOD_DARK));
                                                                    }
                                                                    ui.end_row();
                                                                }
                                                                for row in rows.iter().take(25) {
                                                                    for cell in row {
                                                                        ui.label(RichText::new(cell).size(12.5).color(INK_PRIMARY));
                                                                    }
                                                                    ui.end_row();
                                                                }
                                                            });
                                                    });
                                            });
                                            ui.add_space(6.0);
                                        }
                                    }
                                }
                            });
                        },
                    );

                    // Right: Infobox + Table of Contents
                    if has_sidebar {
                        ui.allocate_ui_with_layout(
                            Vec2::new(right_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                if let Some(ib) = &page.infobox {
                                    stardew_panel(ui, |ui| {
                                        if !ib.title.is_empty() {
                                            pixel_bold_label(ui, &ib.title, 15.5, INK_PRIMARY);
                                            ui.add_space(4.0);
                                        }
                                        if let Some(img_url) = &ib.image_url {
                                            match self.wiki.image_state(img_url) {
                                                WikiImageState::Ready(tex) => {
                                                    let sz = tex.size_vec2();
                                                    let scale = (96.0 / sz.x.max(sz.y).max(1.0)).min(2.0);
                                                    ui.centered_and_justified(|ui| {
                                                        ui.image((tex.id(), sz * scale));
                                                    });
                                                    ui.add_space(6.0);
                                                }
                                                WikiImageState::Loading => {
                                                    ui.vertical_centered(|ui| {
                                                        junimo_image_placeholder(ui, Vec2::splat(96.0));
                                                    });
                                                    ui.add_space(6.0);
                                                }
                                                WikiImageState::Failed => {}
                                            }
                                        }
                                        for row in &ib.rows {
                                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                                ui.label(RichText::new(&row.label).strong().size(12.0).color(INK_MUTED));
                                                ui.label(RichText::new(&row.value).size(12.5).color(INK_PRIMARY));
                                            });
                                            ui.add_space(4.0);
                                        }
                                    });
                                    ui.add_space(8.0);
                                }
                                if !page.sections.is_empty() {
                                    stardew_panel(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            pixel_bold_label(ui, "页面目录", 14.5, INK_PRIMARY);
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if pixel_chip_button(ui, "收起 ▸", PixelBtnStyle::Parchment).clicked() {
                                                    self.wiki_toc_collapsed = true;
                                                }
                                            });
                                        });
                                        ui.add_space(4.0);
                                        for sec in &page.sections {
                                            let indent = ((sec.level.saturating_sub(2)) as f32) * 10.0;
                                            ui.horizontal(|ui| {
                                                ui.add_space(indent);
                                                let lbl = format!("{} {}", sec.number, sec.title);
                                                if ui
                                                    .add(
                                                        egui::Label::new(
                                                            RichText::new(lbl)
                                                                .size(12.5)
                                                                .color(JUNIMO_GREEN),
                                                        )
                                                        .sense(egui::Sense::click()),
                                                    )
                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                    .clicked()
                                                {
                                                    self.wiki_scroll_target = Some(sec.title.clone());
                                                }
                                            });
                                        }
                                    });
                                }
                            },
                        );
                    }
                });
            });

        if let Some(target) = nav_target {
            let lang = self.wiki.lang;
            self.wiki.open_page(lang, target, false, true);
        }
        if let Some(u) = ext_target {
            open_url_in_browser(&u);
        }
    }
}

impl JunimoApp {
    fn render_bisect_subview(&mut self, ui: &mut egui::Ui) {
        let profile = self.profiles.active().clone();
        let game_running = self.smapi_proc.is_some();
        let smapi_ready = self.paths.game_dir.is_some() && self.paths.smapi_bin.is_some();
        let action = bisect_panel::render_bisect_wizard_panel(
            ui,
            self.bisect_session.as_ref(),
            &profile.name,
            &profile.enabled_mods,
            &self.mods,
            &mut self.bisect_auto_pin_deps,
            game_running,
            smapi_ready,
        );
        match action {
            bisect_panel::BisectPanelAction::None => {}
            bisect_panel::BisectPanelAction::StartSession => {
                match crate::bisect::BisectSession::start(
                    profile.id.clone(),
                    profile.name.clone(),
                    profile.enabled_mods.clone(),
                    &self.mods,
                    self.bisect_auto_pin_deps,
                ) {
                    Ok(session) => {
                        let est = session.estimated_total_rounds();
                        let cnt = session.initial_suspect_count;
                        self.bisect_session = Some(session);
                        self.set_status(
                            format!("已开启二分排错：共 {cnt} 个嫌疑 Mod，预计约 {est} 轮锁定（原配置已安全备份）"),
                            false,
                        );
                    }
                    Err(err) => self.set_status(err, true),
                }
            }
            bisect_panel::BisectPanelAction::LaunchCurrentRound => {
                if let Some(sess) = self.bisect_session.as_ref() {
                    let active_mods = sess.active_mods_for_current_round(&self.mods);
                    let label = format!("第 {} 轮二分测试", sess.round);
                    self.launch_bisect_test(active_mods, &label);
                }
            }
            bisect_panel::BisectPanelAction::StopRunningGame => {
                if let Some(mut proc) = self.smapi_proc.take() {
                    proc.stop();
                }
                self.smapi_launched_for_bisect = false;
                self.set_status("已停止本轮测试游戏，请根据表现点击「正常」或「仍崩溃」", false);
            }
            bisect_panel::BisectPanelAction::ReportVerdict { crashed } => {
                if self.smapi_launched_for_bisect {
                    if let Some(mut proc) = self.smapi_proc.take() {
                        proc.stop();
                    }
                    self.smapi_launched_for_bisect = false;
                }
                let status_msg = self.bisect_session.as_mut().map(|sess| {
                    sess.report_verdict(crashed);
                    match &sess.status {
                        crate::bisect::BisectStatus::CulpritFound { culprit } => {
                            format!("已精准锁定肇事 Mod：{culprit}")
                        }
                        crate::bisect::BisectStatus::Testing => format!(
                            "已进入第 {} 轮，剩余 {} 个嫌疑 Mod，点击「一键启动本轮测试」继续",
                            sess.round,
                            sess.suspects.len()
                        ),
                        crate::bisect::BisectStatus::ConflictOrIntermittent => {
                            "未锁定单一肇事 Mod，可撤销上一轮或将前置框架纳入排查".to_string()
                        }
                    }
                });
                if let Some(msg) = status_msg {
                    self.set_status(msg, false);
                }
            }
            bisect_panel::BisectPanelAction::UndoLastRound => {
                let undo_msg = self.bisect_session.as_mut().and_then(|sess| {
                    if sess.undo_last_round() {
                        Some(format!("已撤销上一轮，回到第 {} 轮", sess.round))
                    } else {
                        None
                    }
                });
                if let Some(msg) = undo_msg {
                    self.set_status(msg, false);
                }
            }
            bisect_panel::BisectPanelAction::SwapTestHalf => {
                if let Some(sess) = self.bisect_session.as_mut() {
                    sess.swap_test_half();
                    self.set_status("已切换本轮启用与禁用的半区 Mod", false);
                }
            }
            bisect_panel::BisectPanelAction::IncludePinnedInBisect => {
                if let Some(sess) = self.bisect_session.as_mut() {
                    sess.include_pinned_in_bisect();
                    self.set_status("已将前置框架一并纳入二分嫌疑池", false);
                }
            }
            bisect_panel::BisectPanelAction::VerifyCulpritSolo { culprit } => {
                if let Some(sess) = self.bisect_session.as_ref() {
                    let active_mods = sess.active_mods_for_culprit_verify(&culprit, &self.mods);
                    let label = format!("单独复验 {culprit}");
                    self.launch_bisect_test(active_mods, &label);
                }
            }
            bisect_panel::BisectPanelAction::FinishAndRestore { disable_culprit } => {
                self.finish_bisect_and_restore(disable_culprit);
            }
            bisect_panel::BisectPanelAction::OpenModFolder { dir_name } => {
                let target = self.library_dir.join(&dir_name);
                if target.exists() {
                    Self::open_in_finder(&target);
                }
            }
        }
    }

    fn launch_bisect_test(&mut self, active_mods: Vec<String>, label: &str) {
        if self.smapi_proc.is_some() {
            self.set_status("游戏已在运行中，请先停止当前游戏后再启动本轮测试", true);
            return;
        }
        let Some(game_dir) = self.paths.game_dir.clone() else {
            self.set_status("请先配置星露谷游戏目录", true);
            return;
        };
        if self.paths.smapi_bin.is_none() {
            self.set_status("尚未安装 SMAPI，请在首页一键安装", true);
            return;
        }
        let Some(prof_id) = self.bisect_session.as_ref().map(|s| s.profile_id.clone()) else {
            return;
        };
        let bisect_mods_dir = ProfileStore::profile_bisect_mods_dir(&prof_id);
        let summary = match crate::vfs::materialize_vfs_with_options(
            &self.library_dir,
            &bisect_mods_dir,
            &active_mods,
            None,
            false,
        ) {
            Ok(s) => s,
            Err(err) => {
                self.set_status(format!("VFS 二分投影失败：{err}"), true);
                return;
            }
        };
        if let Some(sess) = self.bisect_session.as_mut() {
            sess.record_vfs_switch(&summary);
        }
        self.console_logs.clear();
        self.smart_alerts.clear();
        self.runtime_status.reset();
        match SmapiProcess::spawn(&game_dir, Some(&bisect_mods_dir)) {
            Ok(proc) => {
                if self.config.auto_switch_english_ime {
                    switch_to_english_ime();
                }
                self.smapi_proc = Some(proc);
                self.smapi_launched_for_bisect = true;
                self.game_launched_at = Some(Instant::now());
                self.set_status(
                    format!(
                        "VFS 秒切完成（{}ms，复用 {} / 更新 {} / 移除 {}），已启动「{}」（共 {} 个 Mod）",
                        summary.elapsed_ms,
                        summary.reused_files,
                        summary.added_or_updated_files,
                        summary.removed_files,
                        label,
                        active_mods.len()
                    ),
                    false,
                );
            }
            Err(err) => self.set_status(err, true),
        }
    }

    fn finish_bisect_and_restore(&mut self, disable_culprit: Option<String>) {
        if self.smapi_launched_for_bisect {
            if let Some(mut proc) = self.smapi_proc.take() {
                proc.stop();
            }
            self.smapi_launched_for_bisect = false;
        }
        let Some(sess) = self.bisect_session.take() else {
            return;
        };
        let restored = sess.restored_enabled_mods(disable_culprit.as_deref());
        let target_is_protected = self
            .profiles
            .profiles
            .iter()
            .find(|p| p.id == sess.profile_id)
            .map(|p| p.protected)
            .unwrap_or_else(|| self.profiles.is_active_protected());
        let mut cloned_protected = false;
        if target_is_protected && disable_culprit.is_some() {
            let src_id = if self.profiles.profiles.iter().any(|p| p.id == sess.profile_id) {
                sess.profile_id.clone()
            } else {
                self.profiles.active().id.clone()
            };
            if let Some(new_id) = self.profiles.clone_profile(&src_id, None) {
                if let Some(p) = self.profiles.profiles.iter_mut().find(|p| p.id == new_id) {
                    p.enabled_mods = restored;
                }
                self.profiles.active_profile_id = new_id;
                cloned_protected = true;
            }
        } else if !target_is_protected {
            if let Some(prof) = self
                .profiles
                .profiles
                .iter_mut()
                .find(|p| p.id == sess.profile_id)
            {
                prof.enabled_mods = restored;
            } else {
                self.profiles.active_mut().enabled_mods = restored;
            }
        }
        self.profiles.save();

        let bisect_mods_dir = ProfileStore::profile_bisect_mods_dir(&sess.profile_id);
        if bisect_mods_dir.is_dir() {
            let _ = crate::vfs::clean_dir_entries_safely(&bisect_mods_dir);
            let _ = fs::remove_dir(&bisect_mods_dir);
        }
        crate::bisect::BisectSession::clear_saved();
        self.reload_mods();
        if let Some(bad) = disable_culprit {
            if cloned_protected {
                self.set_status(
                    format!("原合集方案受保护：已自动克隆为自定义方案并禁用肇事 Mod「{bad}」"),
                    false,
                );
            } else {
                self.set_status(format!("已自动恢复原配置，并禁用肇事 Mod「{bad}」"), false);
            }
        } else {
            self.set_status("已结束二分排错，并完整恢复原方案的 Mod 配置", false);
        }
    }

    fn is_fullscreen_or_modal_active(&self) -> bool {
        self.show_onboarding
            || self.tour.is_some()
            || self.command_palette.open
            || self.important_modal.is_some()
            || self.show_vortex_guide_modal
            || self.show_save_picker_modal
            || self.skin_preview_title.is_some()
            || self.show_changelog_modal
            || self.show_lang_modal
            || self.selected_alert_modal.is_some()
            || self.dep_board_mod_dir.is_some()
            || self.show_bg_tasks_modal
            || self.show_save_dir_modal
            || self.show_tag_manager_modal
            || self.version_mgr_mod.is_some()
            || self.show_auto_update_modal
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

    fn render_vfs_and_shortlink_panel(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "文件级虚拟文件树 VFS", 15.5, INK_PRIMARY);
                pixel_badge(ui, "增量零拷贝 · 跨平台", JUNIMO_SOFT, JUNIMO_LO);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, self.config.enable_vfs).clicked() {
                        self.config.enable_vfs = !self.config.enable_vfs;
                        self.config.save();
                        self.set_status(
                            if self.config.enable_vfs {
                                "已开启生产级文件级虚拟文件树 VFS，下次启动将增量零拷贝投影"
                            } else {
                                "已切回经典文件夹级隔离模式"
                            },
                            false,
                        );
                    }
                    ui.label(
                        RichText::new(if self.config.enable_vfs { "已启用" } else { "已关闭" })
                            .size(11.5)
                            .color(INK_MUTED),
                    );
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(i18n::localize_str("纯自研跨平台增量虚拟文件系统（零 GPL）：仅对变更文件执行差量零拷贝投影（500–2,000+ Mod 秒级切换），支持 Overwrite 最高优先级叠层、异常崩溃自动恢复与退出原子回写 config.json。").as_ref())
                .size(12.0)
                .color(INK_MUTED),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                if pixel_chip_button(ui, "立即预演文件树", PixelBtnStyle::Gold).clicked() {
                    let prof = self.profiles.active().clone();
                    let ov_dir = ProfileStore::profile_overwrite_dir(&prof.id);
                    let (entries, conflicts) =
                        crate::vfs::build_virtual_file_tree_with_overwrite(
                            &self.library_dir,
                            &prof.enabled_mods,
                            Some(&ov_dir),
                        );
                    let overwrite_files = entries
                        .iter()
                        .filter(|e| e.owner_mod == crate::vfs::VFS_OVERWRITE_OWNER)
                        .count();
                    self.last_vfs_summary = Some(VfsSummary {
                        total_mods: prof.enabled_mods.len(),
                        total_files: entries.len(),
                        overwrite_files,
                        conflicts,
                        ..Default::default()
                    });
                    self.set_status(
                        format!("VFS 预演完成：共索引 {} 个虚拟文件（含 Overwrite {} 个）", entries.len(), overwrite_files),
                        false,
                    );
                }
                if pixel_chip_button(ui, "健康检查", PixelBtnStyle::Wood).clicked() {
                    let prof = self.profiles.active().clone();
                    let mods_dir = ProfileStore::profile_mods_dir(&prof.id);
                    let ov_dir = ProfileStore::profile_overwrite_dir(&prof.id);
                    let report = verify_vfs_health(
                        &self.library_dir,
                        &mods_dir,
                        &prof.enabled_mods,
                        Some(&ov_dir),
                    );
                    let msg = if report.healthy {
                        format!(
                            "VFS 健康检查通过：{}/{} 个投影文件完整，Overwrite {} 个文件",
                            report.verified_files, report.expected_files, report.overwrite_files
                        )
                    } else {
                        format!(
                            "VFS 发现异常：缺失 {} 个文件，失效链接 {} 个（下次启动将自动增量修复）",
                            report.missing_files, report.broken_symlinks
                        )
                    };
                    self.last_vfs_health = Some(report);
                    self.set_status(msg, false);
                }
                if pixel_chip_button(ui, "打开 Overwrite 目录", PixelBtnStyle::Parchment).clicked() {
                    let ov = ProfileStore::profile_overwrite_dir(&self.profiles.active().id);
                    let _ = fs::create_dir_all(&ov);
                    Self::open_in_finder(&ov);
                }
                if pixel_chip_button(ui, "二分法崩溃定位器", PixelBtnStyle::Parchment).clicked() {
                    self.view = ActiveView::Mods;
                    self.mods_sub_tab = 3;
                }
            });
            if let Some(sum) = &self.last_vfs_summary {
                ui.add_space(6.0);
                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "最近 VFS 索引：{} 个模组 · {} 个虚拟文件 · {} 处覆写 · 复用 {} / 更新 {} / 移除 {} · Overwrite {}（硬链接 {} / 符号链接 {} / 独立配置 {} · 耗时 {}ms）",
                            sum.total_mods,
                            sum.total_files,
                            sum.conflicts.len(),
                            sum.reused_files,
                            sum.added_or_updated_files,
                            sum.removed_files,
                            sum.overwrite_files,
                            sum.hardlinked_files,
                            sum.symlinked_files,
                            sum.copied_files,
                            sum.elapsed_ms,
                        ))
                        .size(12.2)
                        .color(INK_PRIMARY),
                    );
                    if sum.recovered_dirty_session {
                        ui.label(
                            RichText::new(crate::i18n::localize_str("已自动从上次异常退出会话中恢复配置并完成安全回写").as_ref())
                                .size(11.5)
                                .color(JUNIMO_GREEN),
                        );
                    }
                    for c in sum.conflicts.iter().take(6) {
                        ui.label(
                            RichText::new(format!(
                                "• {} → 生效：{}（覆盖：{}）",
                                c.rel_path,
                                c.winner_mod,
                                c.shadowed_mods.join(", ")
                            ))
                            .size(11.5)
                            .color(INK_MUTED),
                        );
                    }
                });
            }
            if let Some(health) = &self.last_vfs_health {
                ui.add_space(4.0);
                let (bg, border) = if health.healthy {
                    (JUNIMO_SOFT, JUNIMO_GREEN)
                } else {
                    (BERRY_SOFT, BERRY_WARN)
                };
                stardew_card(ui, bg, border, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "VFS 健康状态：{} · 清单 {} · 会话 {} · 已校验 {}/{} · 缺失 {} · 失效链接 {} · Overwrite {}",
                            if health.healthy { "正常" } else { "需修复" },
                            if health.manifest_present { "已建立" } else { "待首次启动" },
                            if health.dirty_session_pending { "待恢复" } else { "干净" },
                            health.verified_files,
                            health.expected_files,
                            health.missing_files,
                            health.broken_symlinks,
                            health.overwrite_files,
                        ))
                        .size(12.0)
                        .color(INK_PRIMARY),
                    );
                    for note in &health.notes {
                        ui.label(RichText::new(format!("• {note}")).size(11.5).color(INK_MUTED));
                    }
                });
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "SMAPI 日志一键短链（smapi.io/log）", 15.5, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let uploading = self.shortlink_rx.is_some();
                    let lbl = if uploading { "正在上传" } else { "一键生成短链" };
                    let clicked = pixel_chip_button(ui, lbl, PixelBtnStyle::Green).clicked();
                    if uploading {
                        junimo_spinner(ui, 20.0);
                    }
                    if clicked && !uploading {
                        let fallback_txt: String = self
                            .console_logs
                            .iter()
                            .map(|l| l.raw.as_str())
                            .collect::<Vec<_>>()
                            .join("\n");
                        self.shortlink_rx = Some(spawn_generate_smapi_shortlink(fallback_txt));
                    }
                    if let Some(sl) = self.last_shortlink.clone() {
                        if pixel_chip_button(ui, "打开短链", PixelBtnStyle::Parchment).clicked() {
                            open_url_in_browser(&sl.url);
                        }
                        if pixel_chip_button(ui, "复制短链", PixelBtnStyle::Gold).clicked() {
                            ui.ctx().copy_text(sl.url.clone());
                            self.set_status("已复制 SMAPI 日志短链", false);
                        }
                    }
                });
            });
            if let Some(sl) = &self.last_shortlink {
                ui.label(
                    RichText::new(format!(
                        "最近短链：{}（来源：{}，{:.1} KB）",
                        sl.url,
                        sl.source_label,
                        sl.bytes_uploaded as f64 / 1024.0
                    ))
                    .size(12.5)
                    .color(JUNIMO_GREEN),
                );
            } else {
                ui.label(
                    RichText::new(i18n::localize_str("自动定位本机 SMAPI-crash.txt / SMAPI-latest.txt 并直传 smapi.io 生成官方短链，大崩溃日志自动截取最新 12MB 尾部防溢出。").as_ref())
                    .size(12.0)
                    .color(INK_MUTED),
                );
            }
        });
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

    /// System Settings control card for JunimoBox.Companion (hidden from MOD Library).
    /// Clean, structured row layout with distinct action hierarchy and secondary modals for Live Photo & Notifications.
    fn render_companion_settings_panel(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            // ── Header: Title + Gateway Status + Master Toggle ──
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "JunimoBox 伴生 MOD 与统一网关", 15.5, INK_PRIMARY);
                if self.companion.connected {
                    pixel_badge(
                        ui,
                        &format!("● 在线 · {}ms", self.companion.latency_ms),
                        JUNIMO_SOFT,
                        JUNIMO_GREEN,
                    );
                } else if self.smapi_proc.is_some() {
                    pixel_badge(ui, "运行中 · 未连通", BERRY_SOFT, BERRY_LO);
                } else {
                    pixel_badge(ui, "待机（游戏未运行）", PARCHMENT_DIM, INK_MUTED);
                }
                if self.companion.handshake.completed {
                    if self.companion.handshake.is_healthy_for_current() {
                        pixel_badge(
                            ui,
                            &format!("握手通过 v{}", self.companion.handshake.mod_version),
                            JUNIMO_SOFT,
                            JUNIMO_LO,
                        );
                    } else {
                        pixel_badge(
                            ui,
                            &format!("版本偏旧 v{}", self.companion.handshake.mod_version),
                            BERRY_SOFT,
                            BERRY_WARN,
                        );
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, self.config.enable_companion_mod).clicked() {
                        self.config.enable_companion_mod = !self.config.enable_companion_mod;
                        self.config.save();
                        self.apply_companion_install_toggle();
                    }
                    ui.label(
                        RichText::new(if self.config.enable_companion_mod { "已启用" } else { "已禁用" })
                            .size(12.5)
                            .color(INK_MUTED),
                    );
                });
            });

            ui.add_space(6.0);

            // ── Compact Install Info + High-Contrast Action Bar ──
            let mut open_companion_dir: Option<PathBuf> = None;
            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                ui.horizontal(|ui| {
                    match &self.companion_install_status {
                        CompanionInstallStatus::Installed { path, version, has_dll, .. } => {
                            let dll_fresh = *has_dll && crate::companion::companion_dll_supports_latest(&path.join("JunimoBox.Companion.dll"));
                            let (badge_txt, bg, fg) = if dll_fresh {
                                (format!("v{version} · 就绪"), JUNIMO_SOFT, JUNIMO_LO)
                            } else if *has_dll {
                                (format!("v{version} · 待更新"), HONEY_SOFT, WOOD_DARK)
                            } else {
                                (format!("v{version} · 缺少 DLL"), BERRY_SOFT, BERRY_WARN)
                            };
                            pixel_badge(ui, &badge_txt, bg, fg);
                            let short_path = crate::theme::truncate_ellipsis(&path.display().to_string(), 42);
                            ui.label(RichText::new(short_path).size(11.5).color(INK_MUTED))
                                .on_hover_text(path.display().to_string());
                            open_companion_dir = Some(path.clone());
                        }
                        CompanionInstallStatus::NotInstalled { .. } => {
                            pixel_badge(ui, "未安装", BERRY_SOFT, BERRY_WARN);
                            ui.label(RichText::new(i18n::localize_str("点击右侧按钮安装到游戏目录")).size(12.0).color(INK_MUTED));
                        }
                        CompanionInstallStatus::NoGameDir => {
                            pixel_badge(ui, "未设置游戏目录", BERRY_SOFT, BERRY_WARN);
                            ui.label(RichText::new(i18n::localize_str("请先在「文件与路径」中设置星露谷目录")).size(12.0).color(INK_MUTED));
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(ref p) = open_companion_dir {
                            if pixel_chip_button(ui, "打开目录", PixelBtnStyle::Parchment).clicked() {
                                Self::open_in_finder(p);
                            }
                        }
                    });
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if pixel_button(ui, "安装 / 修复伴生 MOD", PixelBtnStyle::Gold).clicked() {
                        self.config.enable_companion_mod = true;
                        self.config.save();
                        self.apply_companion_install_toggle();
                    }
                    if pixel_button(ui, "检测网关连接", PixelBtnStyle::Wood).clicked() {
                        self.refresh_companion_status_and_cache();
                        self.companion.test_connection();
                        self.set_status("正在检测伴生网关连接并执行握手自检…", false);
                    }
                    if self.companion.connected
                        && pixel_button(ui, "游戏内截图", PixelBtnStyle::Parchment).clicked()
                    {
                        self.trigger_save_action(PendingSaveAction::CompanionScreenshot);
                    }
                });
            });

            ui.add_space(10.0);

            // ── Uniform Settings Rows (Left: Label + Subtitle, Right: Clean Control) ──
            let row_divider = |ui: &mut egui::Ui| {
                ui.add_space(6.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 0.0, WOOD_BORDER.gamma_multiply(0.35));
                ui.add_space(6.0);
            };

            // Row 1: Junimo Config Bridge Mode
            let mut bridge_choice: Option<ConfigBridgeMode> = None;
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    pixel_bold_label(ui, "祝尼魔设置中心模式", 13.5, INK_PRIMARY);
                    ui.label(
                        RichText::new(i18n::localize_str("同步模式与游戏内设置菜单共存；独立模式由伴生 MOD 直接接管"))
                            .size(11.5)
                            .color(INK_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let cur = self.config.config_bridge_mode;
                    let pick = |m: ConfigBridgeMode| if cur == Some(m) { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment };
                    if pixel_chip_button(ui, "关闭", pick(ConfigBridgeMode::Off)).clicked() {
                        bridge_choice = Some(ConfigBridgeMode::Off);
                    }
                    if pixel_chip_button(ui, "独立", pick(ConfigBridgeMode::Standalone)).clicked() {
                        bridge_choice = Some(ConfigBridgeMode::Standalone);
                    }
                    if pixel_chip_button(ui, "同步", pick(ConfigBridgeMode::Sync)).clicked() {
                        bridge_choice = Some(ConfigBridgeMode::Sync);
                    }
                });
            });
            if !self.config_bridge_conflict.is_empty()
                && self.config.config_bridge_mode == Some(ConfigBridgeMode::Standalone)
            {
                ui.label(
                    RichText::new(i18n::localize_str("已检测到独立设置菜单，将自动回退为同步模式。"))
                        .size(11.5)
                        .color(BERRY_WARN),
                );
            }
            if let Some(mode) = bridge_choice {
                self.apply_config_bridge_choice(mode);
            }

            row_divider(ui);

            // Row 2: In-game Floating HUD (F7)
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    pixel_bold_label(ui, "游戏内实时浮屏 HUD（F7）", 13.5, INK_PRIMARY);
                    ui.label(
                        RichText::new(i18n::localize_str("在游戏画面角落显示运势、天气与快捷信息"))
                            .size(11.5)
                            .color(INK_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, self.config.companion_ingame_hud).clicked() {
                        self.config.companion_ingame_hud = !self.config.companion_ingame_hud;
                        self.config.save();
                        self.companion
                            .send_command("set_hud", Some(self.config.companion_ingame_hud));
                    }
                });
            });

            row_divider(ui);

            // Row 3: Live Photo (Single Toggle + Compact Gear Icon Modal)
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    pixel_bold_label(ui, "伴生 MOD Live Photo 实况截图", 13.5, INK_PRIMARY);
                    ui.label(
                        RichText::new(format!(
                            "快捷键 {} · {} · {}",
                            self.config.live_photo_hotkey,
                            self.config.live_photo_default_format.label(),
                            if self.config.live_photo_add_frame { "默认边框" } else { "无边框" }
                        ))
                        .size(11.5)
                        .color(INK_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if pixel_button_sized(ui, "⚙", PixelBtnStyle::Parchment, Vec2::new(30.0, 26.0))
                        .on_hover_text(i18n::localize_str("配置 Live Photo 快捷键、导出格式与边框"))
                        .clicked()
                    {
                        self.show_live_photo_settings_modal = true;
                    }
                    if toggle_switch(ui, self.config.enable_companion_live_photo).clicked() {
                        self.config.enable_companion_live_photo = !self.config.enable_companion_live_photo;
                        self.config.save();
                        self.sync_live_photo_config_to_companion();
                    }
                });
            });

            row_divider(ui);

            // Row 4: Notifications (Consolidated into Secondary Modal)
            let enabled_notify_cnt = [
                self.config.notify_desktop_enabled,
                self.config.notify_ingame_enabled,
                self.config.notify_crops_and_machines,
                self.config.notify_late_night_and_vitals,
                self.config.notify_tomorrow_preview,
            ]
            .into_iter()
            .filter(|b| *b)
            .count();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    pixel_bold_label(ui, "桌面系统通知与游戏内提醒", 13.5, INK_PRIMARY);
                    ui.label(
                        RichText::new(format!(
                            "已开启 {enabled_notify_cnt}/5 项提醒 · 低血警戒 {}%",
                            self.config.notify_low_vital_pct
                        ))
                        .size(11.5)
                        .color(INK_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if pixel_chip_button(ui, "配置通知 ›", PixelBtnStyle::Wood).clicked() {
                        self.show_notify_settings_modal = true;
                    }
                });
            });
        });
    }

    fn render_live_photo_settings_modal(&mut self, ctx: &egui::Context) {
        if !self.show_live_photo_settings_modal {
            return;
        }
        if stardew_modal_backdrop(ctx, "lp_settings_dim", 170) {
            self.show_live_photo_settings_modal = false;
        }
        egui::Area::new(egui::Id::new("lp_settings_modal_card"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(480.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Camera, 2.2);
                        pixel_bold_label(ui, "Live Photo 实况截图设置", 16.5, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "完成", PixelBtnStyle::Gold).clicked() {
                                self.show_live_photo_settings_modal = false;
                            }
                        });
                    });
                    ui.add_space(10.0);
                    let mut dirty = false;

                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        pixel_bold_label(ui, "游戏内触发快捷键", 13.0, INK_PRIMARY);
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for key in ["F6", "F8", "F9", "F10", "F11", "F12"] {
                                let sel = self.config.live_photo_hotkey.eq_ignore_ascii_case(key);
                                if pixel_chip_button(
                                    ui,
                                    key,
                                    if sel { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                                )
                                .clicked()
                                {
                                    self.config.live_photo_hotkey = key.to_string();
                                    dirty = true;
                                }
                            }
                        });

                        ui.add_space(12.0);
                        pixel_bold_label(ui, "默认导出格式", 13.0, INK_PRIMARY);
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for fmt in [
                                crate::live_photo::LivePhotoDefaultFormat::AllPlatforms,
                                crate::live_photo::LivePhotoDefaultFormat::IosLivePhoto,
                                crate::live_photo::LivePhotoDefaultFormat::AndroidMotionPhoto,
                                crate::live_photo::LivePhotoDefaultFormat::DesktopMp4,
                            ] {
                                let sel = self.config.live_photo_default_format == fmt;
                                if pixel_chip_button(
                                    ui,
                                    fmt.label(),
                                    if sel { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                                )
                                .clicked()
                                {
                                    self.config.live_photo_default_format = fmt;
                                    dirty = true;
                                }
                            }
                        });

                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            pixel_bold_label(ui, "默认叠加 JunimoBOX 边框", 13.0, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if toggle_switch(ui, self.config.live_photo_add_frame).clicked() {
                                    self.config.live_photo_add_frame = !self.config.live_photo_add_frame;
                                    dirty = true;
                                }
                            });
                        });
                    });

                    if dirty {
                        self.config.save();
                        self.sync_live_photo_config_to_companion();
                    }
                });
            });
    }

    fn render_notify_settings_modal(&mut self, ctx: &egui::Context) {
        if !self.show_notify_settings_modal {
            return;
        }
        if stardew_modal_backdrop(ctx, "notify_settings_dim", 170) {
            self.show_notify_settings_modal = false;
        }
        egui::Area::new(egui::Id::new("notify_settings_modal_card"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(500.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Sparkle, 2.2);
                        pixel_bold_label(ui, "桌面系统通知与游戏内提醒", 16.5, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "完成", PixelBtnStyle::Gold).clicked() {
                                self.show_notify_settings_modal = false;
                            }
                            if pixel_chip_button(ui, "测试通知", PixelBtnStyle::Wood).clicked() {
                                let is_zh = i18n::active_lang().is_chinese();
                                let (t, b) = if is_zh {
                                    ("通知测试", "桌面系统通知已就绪，挂机或冻结游戏时也会及时提醒。")
                                } else {
                                    ("Notification Test", "Desktop alerts are active for AFK and frozen-game sessions.")
                                };
                                self.notifications.record_alert(if is_zh { "测试" } else { "Test" }, t, b, false);
                                crate::notifications::send_desktop_notification(t, b, false);
                                if self.companion.is_live_save_loaded() && self.config.notify_ingame_enabled {
                                    self.companion.send_hud_notify(format!("JunimoBox: {t} — {b}"), false);
                                }
                                self.set_status("已发送测试通知", false);
                            }
                        });
                    });
                    ui.add_space(10.0);
                    let mut dirty = false;

                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        let mut toggle_row = |ui: &mut egui::Ui, label: &str, val: &mut bool| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(i18n::localize_str(label)).size(13.0).color(INK_PRIMARY));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, *val).clicked() {
                                        *val = !*val;
                                        dirty = true;
                                    }
                                });
                            });
                            ui.add_space(6.0);
                        };

                        toggle_row(ui, "桌面系统通知", &mut self.config.notify_desktop_enabled);
                        toggle_row(ui, "游戏内浮屏提醒", &mut self.config.notify_ingame_enabled);
                        toggle_row(ui, "作物待浇水 / 换季枯萎 / 机器完工", &mut self.config.notify_crops_and_machines);
                        toggle_row(ui, "01:50 快晕倒 / 低血量与体力提醒", &mut self.config.notify_late_night_and_vitals);
                        toggle_row(ui, "明日预告（雨天 / 猪车 / 村民生日）", &mut self.config.notify_tomorrow_preview);

                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(i18n::localize_str("出货箱提醒阈值：")).size(12.5).color(INK_MUTED));
                            for (val, lbl) in [
                                (0i64, "关闭"),
                                (5_000, "5千g"),
                                (10_000, "1万g"),
                                (50_000, "5万g"),
                                (100_000, "10万g"),
                            ] {
                                let sel = self.config.notify_shipping_threshold == val;
                                if pixel_chip_button(
                                    ui,
                                    lbl,
                                    if sel { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                                )
                                .clicked()
                                {
                                    self.config.notify_shipping_threshold = val;
                                    dirty = true;
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(i18n::localize_str("低血/体力警戒线：")).size(12.5).color(INK_MUTED));
                            for pct in [15i32, 20, 30] {
                                let sel = self.config.notify_low_vital_pct == pct;
                                if pixel_chip_button(
                                    ui,
                                    &format!("{pct}%"),
                                    if sel { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                                )
                                .clicked()
                                {
                                    self.config.notify_low_vital_pct = pct;
                                    dirty = true;
                                }
                            }
                        });
                    });

                    if dirty {
                        self.config.save();
                    }
                });
            });
    }

}
impl JunimoApp {
    /// Renders a structured visual step-flow card for a matched BugSolution, returning an optional clicked action.
    fn render_visual_bug_solution_card(
        &self,
        ui: &mut egui::Ui,
        sol: &BugSolution,
    ) -> Option<BugFixAction> {
        let mut clicked_action = None;
        stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_badge(ui, sol.category, BERRY_WARN, Color32::WHITE);
                pixel_bold_label(ui, sol.title, 15.0, INK_PRIMARY);
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("原因定位：{}", sol.root_cause))
                    .size(12.5)
                    .color(INK_PRIMARY),
            );
            ui.add_space(8.0);

            // Visual Horizontal Step-Flow Cards connected by arrows!
            let steps_cnt = sol.steps.len().max(1);
            let arrow_w = 18.0;
            let avail = ui.available_width();
            let step_w = ((avail - arrow_w * (steps_cnt.saturating_sub(1) as f32)) / (steps_cnt as f32)).max(130.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (idx, step) in sol.steps.iter().enumerate() {
                    metro_tile(ui, step_w, 86.0, CREAM_CARD, Some(WOOD_BORDER), |ui| {
                        pixel_badge(ui, step.badge, HONEY_SOFT, WOOD_DARK);
                        ui.add_space(2.0);
                        pixel_bold_label(ui, step.title, 13.0, INK_PRIMARY);
                        ui.label(RichText::new(step.detail).size(11.5).color(INK_MUTED));
                    });
                    if idx + 1 < steps_cnt {
                        ui.allocate_ui_with_layout(
                            Vec2::new(arrow_w, 86.0),
                            Layout::centered_and_justified(egui::Direction::TopDown),
                            |ui| {
                                ui.label(RichText::new("▶").size(14.0).strong().color(WOOD_BORDER));
                            },
                        );
                    }
                }
            });

            if !sol.actions.is_empty() {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for (i, act) in sol.actions.iter().enumerate() {
                        let st = if i == 0 {
                            PixelBtnStyle::Green
                        } else if i == 1 {
                            PixelBtnStyle::Gold
                        } else {
                            PixelBtnStyle::Parchment
                        };
                        if pixel_chip_button(ui, act.label(), st).clicked() {
                            clicked_action = Some(*act);
                        }
                    }
                });
            }
        });
        clicked_action
    }

    fn execute_bug_fix_action(&mut self, action: BugFixAction) {
        match action {
            BugFixAction::RetryWiki => {
                self.wiki.last_error = None;
                let lang = self.wiki.lang;
                let target = self
                    .wiki
                    .current_page
                    .as_ref()
                    .map(|p| p.title.clone())
                    .or_else(|| {
                        let q = self.wiki.query.trim();
                        if q.is_empty() { None } else { Some(q.to_string()) }
                    })
                    .unwrap_or_else(|| lang.default_home_page().to_string());
                self.wiki.open_page(lang, target, true, false);
                self.set_status("正在通过原生系统通道重新拉取 Wiki…", false);
            }
            BugFixAction::SwitchWikiEn => {
                self.wiki.last_error = None;
                self.wiki.lang = WikiLang::En;
                self.config.wiki_lang = "en".to_string();
                self.config.save();
                self.wiki.open_page(WikiLang::En, "Stardew_Valley_Wiki".to_string(), true, true);
                self.set_status("已切换至英文 Wiki", false);
            }
            BugFixAction::OpenWikiInBrowser => {
                let target = self
                    .wiki
                    .current_page
                    .as_ref()
                    .map(|p| p.title.clone())
                    .unwrap_or_else(|| self.wiki.query.trim().to_string());
                let url = if target.is_empty() {
                    self.wiki.lang.base_url().to_string()
                } else {
                    format!("{}/{}", self.wiki.lang.base_url(), target.replace(' ', "_"))
                };
                open_url_in_browser(&url);
            }
            BugFixAction::RepairCompanionMod => {
                self.config.enable_companion_mod = true;
                self.config.save();
                self.apply_companion_install_toggle();
            }
            BugFixAction::TestCompanionGateway => {
                self.companion.force_poll();
                self.set_status("正在重新握手伴生网关…", false);
            }
            BugFixAction::InstallOrUpdateSmapi => {
                self.start_smapi_install();
            }
            BugFixAction::OpenNexusKeyPage => {
                open_url_in_browser("https://www.nexusmods.com/users/myaccount?tab=api");
            }
            BugFixAction::OpenEssentialsInstaller => {
                self.show_essentials_modal = true;
            }
            BugFixAction::FilterModConflicts => {
                self.view = ActiveView::Mods;
                self.filter = FilterTab::Issues;
                self.view_switched_at = Instant::now();
            }
            BugFixAction::ClearMacosQuarantine => {
                if let Some(gd) = &self.paths.game_dir {
                    let _ = clear_macos_quarantine(gd);
                    self.set_status("已清理游戏目录系统隔离属性", false);
                } else {
                    self.set_status("请先设置星露谷游戏目录", true);
                }
            }
            BugFixAction::OpenSystemSettings => {
                self.view = ActiveView::Guide;
                self.view_switched_at = Instant::now();
            }
            BugFixAction::RunEnvCheck => {
                self.env_report = None;
                self.env_check_rx = Some(spawn_silent_env_check(
                    self.paths.game_dir.clone(),
                    self.library_dir.clone(),
                ));
                self.onboarding_step = 2;
                self.onboarding_more = true;
                self.show_onboarding = true;
            }
        }
    }

    fn render_terrain_reset_modal(&mut self, ctx: &egui::Context) {
        let mut close_modal = stardew_modal_backdrop(ctx, "terrain_reset_dim", 180);
        let mut run_dry: Option<bool> = None;
        let mut send_bushreset_cmd = false;

        egui::Area::new(egui::Id::new("terrain_reset_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(600.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Parsnip, 2.2);
                        pixel_bold_label(ui, "错位地形与残留资源清理", 16.5, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                close_modal = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    stardew_card(ui, HONEY_SOFT, HONEY_GOLD, |ui| {
                        ui.label(
                            RichText::new(i18n::localize_str("卸载 SVE / 地图扩展等模组后，常出现飘在海面或地图外的灌木、树木、树桩与残留物体。建议清理前先做一次「存档备份」，清理后睡觉保存即可固化。").as_ref())
                                .size(12.0)
                                .color(WOOD_DARK),
                        );
                    });
                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        pixel_bold_label(ui, "清理范围：", 13.0, INK_PRIMARY);
                        let is_cur = self.terrain_reset_req.scope != "all";
                        if pixel_chip_button(ui, "仅当前所在地图（推荐）", if is_cur { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment }).clicked() {
                            self.terrain_reset_req.scope = "current".to_string();
                        }
                        if pixel_chip_button(ui, "全部已加载地图", if !is_cur { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment }).clicked() {
                            self.terrain_reset_req.scope = "all".to_string();
                        }
                    });
                    ui.add_space(8.0);

                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        pixel_checkbox(ui, &mut self.terrain_reset_req.reset_bushes, "重置地图灌木（等效 SMAPI bushreset，自动保护玩家种植的茶树苗）");
                        ui.add_space(4.0);
                        pixel_checkbox(ui, &mut self.terrain_reset_req.clean_out_of_bounds_terrain, "清理地图边界外错位地形（越界树木、草丛、地板、耕地）");
                        ui.add_space(4.0);
                        pixel_checkbox(ui, &mut self.terrain_reset_req.clean_out_of_bounds_clumps, "清理地图边界外大型资源块（越界树桩、圆木、巨石）");
                        ui.add_space(4.0);
                        pixel_checkbox(ui, &mut self.terrain_reset_req.clean_out_of_bounds_objects, "清理地图边界外残留杂物（越界杂草、石块、模组装饰）");
                        ui.add_space(4.0);
                        pixel_checkbox(ui, &mut self.terrain_reset_req.clean_water_blocked, "同时清理落在水面上的错位资源（谨慎开启）");
                    });

                    ui.add_space(10.0);
                    let in_game = self.companion.is_live_save_loaded();
                    let smapi_alive = self.smapi_proc.is_some();
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add_enabled_ui(in_game && !self.terrain_reset_busy, |ui| {
                            if pixel_button(ui, if self.terrain_reset_busy { "执行中…" } else { "扫描预览（不改存档）" }, PixelBtnStyle::Gold).clicked() {
                                run_dry = Some(true);
                            }
                            if pixel_button(ui, "一键清理错位资源", PixelBtnStyle::Red).clicked() {
                                run_dry = Some(false);
                            }
                        });
                        ui.add_enabled_ui(smapi_alive, |ui| {
                            if pixel_chip_button(ui, "发送 SMAPI debug bushreset", PixelBtnStyle::Parchment)
                                .on_hover_text(i18n::localize_str("直接向 SMAPI 控制台发送内置 debug bushreset 命令（无需伴生 MOD）"))
                                .clicked()
                            {
                                send_bushreset_cmd = true;
                            }
                        });
                    });

                    if !in_game {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(i18n::localize_str("提示：请先启动游戏并进入目标存档，伴生 MOD 连接就绪后即可扫描与一键清理。").as_ref())
                                .size(12.0)
                                .color(INK_MUTED),
                        );
                    }

                    if let Some(res) = &self.terrain_reset_last {
                        ui.add_space(8.0);
                        match res {
                            Ok(r) => {
                                stardew_card(ui, JUNIMO_SOFT, JUNIMO_GREEN, |ui| {
                                    pixel_bold_label(ui, if r.dry_run { "扫描预览结果（未修改游戏）" } else { "清理执行完成" }, 13.5, JUNIMO_LO);
                                    ui.add_space(3.0);
                                    ui.label(RichText::new(&r.summary).size(12.5).color(INK_PRIMARY));
                                });
                            }
                            Err(err) => {
                                stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                                    pixel_bold_label(ui, "执行失败", 13.5, BERRY_LO);
                                    ui.label(RichText::new(err).size(12.0).color(INK_PRIMARY));
                                });
                            }
                        }
                    }
                });
            });

        if let Some(dry) = run_dry {
            self.terrain_reset_req.dry_run = dry;
            self.terrain_reset_busy = true;
            self.companion.request_terrain_reset(self.terrain_reset_req.clone());
        }
        if send_bushreset_cmd {
            if let Some(proc) = self.smapi_proc.as_mut() {
                match proc.send_command("debug bushreset") {
                    Ok(_) => self.set_status("已向 SMAPI 发送 debug bushreset 命令", false),
                    Err(e) => self.set_status(format!("发送 SMAPI 命令失败: {e}"), true),
                }
            }
        }
        if close_modal {
            self.show_terrain_reset_modal = false;
        }
    }

    fn render_bug_solutions_modal(&mut self, ctx: &egui::Context) {
        if stardew_modal_backdrop(ctx, "bug_sol_dim", 180) {
            self.show_bug_solutions_modal = false;
        }

        let mut pending_act: Option<BugFixAction> = None;
        egui::Area::new(egui::Id::new("bug_solutions_catalog_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(720.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Gear, 2.6);
                        pixel_bold_label(ui, "常见故障可视化预设方案库", 18.0, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                self.show_bug_solutions_modal = false;
                            }
                        });
                    });
                    ui.add_space(8.0);
                    let search_w = ui.available_width();
                    pixel_search_box(ui, &mut self.bug_solution_search, "粘贴报错关键词（如 403、24649、SMAPI、NAT、冲突…）", search_w);
                    ui.add_space(8.0);

                    let q = self.bug_solution_search.trim().to_lowercase();
                    let all = all_preset_bug_solutions();
                    egui::ScrollArea::vertical()
                        .id_salt("bug_solutions_scroll")
                        .max_height(460.0)
                        .show(ui, |ui| {
                            for sol in &all {
                                if !q.is_empty()
                                    && !sol.title.to_lowercase().contains(&q)
                                    && !sol.symptom_summary.to_lowercase().contains(&q)
                                    && !sol.root_cause.to_lowercase().contains(&q)
                                    && !sol.category.to_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                if let Some(act) = self.render_visual_bug_solution_card(ui, sol) {
                                    pending_act = Some(act);
                                }
                                ui.add_space(8.0);
                            }
                        });
                });
            });

        if let Some(act) = pending_act {
            self.show_bug_solutions_modal = false;
            self.execute_bug_fix_action(act);
        }
    }
}

impl JunimoApp {
    /// CC-Switch-style Foreground Confirmation & Progress Modal for Vortex (nxm://) and Symlink/Folder Imports!
    fn render_external_import_modal(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.external_import_modal.clone() else {
            return;
        };
        let mut close_modal = stardew_modal_backdrop(ctx, "ext_import_dim", 180);
        let mut trigger_nxm: Option<String> = None;
        let mut trigger_paths: Option<Vec<PathBuf>> = None;

        egui::Area::new(egui::Id::new("cc_switch_external_import_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(540.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Chest, 2.8);
                        ui.vertical(|ui| {
                            pixel_bold_label(ui, &dlg.title, 17.5, INK_PRIMARY);
                            pixel_badge(ui, &dlg.source_label, HONEY_SOFT, WOOD_DARK);
                        });
                    });

                    ui.add_space(10.0);
                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        ui.label(RichText::new(&dlg.detail).size(13.0).color(INK_PRIMARY));
                    });

                    if dlg.started {
                        ui.add_space(10.0);
                        if !self.nexus_stage.is_empty() {
                            pixel_progress_bar(ui, self.nexus_progress, &self.nexus_stage, JUNIMO_GREEN);
                        } else if self.nexus_rx.is_none() {
                            match &self.last_nexus_result {
                                Some(Err(err)) => {
                                    stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                                        pixel_bold_label(ui, &format!("× 导入失败：{err}"), 13.5, BERRY_WARN);
                                    });
                                }
                                Some(Ok(name)) => {
                                    stardew_card(ui, JUNIMO_SOFT, JUNIMO_GREEN, |ui| {
                                        pixel_bold_label(ui, &format!("✓ 已成功导入并启用：{name}"), 14.0, JUNIMO_GREEN);
                                    });
                                }
                                None => {
                                    stardew_card(ui, JUNIMO_SOFT, JUNIMO_GREEN, |ui| {
                                        pixel_bold_label(ui, "✓ 导入任务已处理完毕", 14.0, JUNIMO_GREEN);
                                    });
                                }
                            }
                        }
                    }

                    if dlg.nxm_url.is_some() && self.config.nexus_api_key.trim().is_empty() {
                        ui.add_space(10.0);
                        stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                            ui.label(
                                RichText::new(i18n::localize_str("检测到尚未填写 Nexus Personal API Key，填入后点击「立即下载并安装」即可自动完成：").as_ref())
                                    .size(12.5)
                                    .color(BERRY_WARN),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    Vec2::new(340.0, 28.0),
                                    egui::TextEdit::singleline(&mut self.config.nexus_api_key)
                                        .password(true)
                                        .hint_text(i18n::localize_str("粘贴 Nexus Personal API Key…").as_ref()),
                                );
                                if pixel_chip_button(ui, "获取 Key", PixelBtnStyle::Gold).clicked() {
                                    open_url_in_browser("https://www.nexusmods.com/users/myaccount?tab=api");
                                }
                            });
                        });
                    }

                    let import_succeeded = dlg.started
                        && self.nexus_stage.is_empty()
                        && self.nexus_rx.is_none()
                        && !matches!(self.last_nexus_result, Some(Err(_)));

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if let Some(ref u) = dlg.nxm_url {
                            let has_auth = !self.config.nexus_api_key.trim().is_empty()
                                || !self.config.nexus_session_cookie.trim().is_empty();
                            if !dlg.started {
                                if pixel_button(ui, "立即下载并安装", PixelBtnStyle::Green).clicked() && has_auth {
                                    self.config.save();
                                    dlg.started = true;
                                    trigger_nxm = Some(u.clone());
                                }
                            } else if !import_succeeded
                                && pixel_button(ui, "转入后台运行", PixelBtnStyle::Gold).clicked()
                            {
                                close_modal = true;
                                self.set_status("已转入后台任务队列继续下载安装，可在 MOD 库「后台任务」查看实时进度", false);
                            }
                        } else if !dlg.paths.is_empty() && !dlg.started
                            && pixel_button(ui, "确认导入至 MOD 库", PixelBtnStyle::Green).clicked() {
                                dlg.started = true;
                                trigger_paths = Some(dlg.paths.clone());
                            }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_button(ui, "关闭窗口", PixelBtnStyle::Parchment).clicked() {
                                close_modal = true;
                            }
                        });
                    });
                });
            });

        if close_modal {
            self.external_import_modal = None;
        } else {
            self.external_import_modal = Some(dlg);
        }
        if let Some(u) = trigger_nxm {
            self.handle_nxm_url(&u);
        }
        if let Some(paths) = trigger_paths {
            self.install_paths(&paths);
            self.external_import_modal = None;
        }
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

    /// Built-in App Error Logger & Rollback-Style Recovery Panel inside System Settings.
    fn render_app_log_and_rollback_panel(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            let err_cnt = app_log::error_count();
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(ui, "内置应用日志与故障回退修复", 15.5, INK_PRIMARY);
                pixel_badge(
                    ui,
                    &format!("本次记录异常 {} 条", err_cnt),
                    if err_cnt > 0 { BERRY_SOFT } else { JUNIMO_SOFT },
                    if err_cnt > 0 { BERRY_WARN } else { JUNIMO_GREEN },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_chip_button(ui, "导出日志发给开发者", PixelBtnStyle::Green).clicked() {
                        self.export_dev_logs_now();
                    }
                    if pixel_chip_button(ui, "故障方案库", PixelBtnStyle::Gold).clicked() {
                        self.show_bug_solutions_modal = true;
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(i18n::localize_str("JunimoBox 会自动将所有报错与回退动作记录到本地持久化日志（logs/junimobox.log），遇到异常可一键导出发给开发者，或直接使用下方故障回退修复。").as_ref())
                    .size(12.0)
                    .color(INK_MUTED),
            );
            ui.add_space(8.0);

            // Rollback-Style Quick Recovery Actions
            ui.horizontal_wrapped(|ui| {
                if pixel_chip_button(ui, "回退最近存档备份", PixelBtnStyle::Gold).clicked() {
                    self.refresh_backups();
                    if let Some(latest) = self.backups.first().cloned() {
                        if let Some(saves_dir) = stardew_saves_dir() {
                            let broot = self.config.backup_root_dir();
                            match restore_save_backup(&latest.path, &saves_dir, &broot, &self.config.backup) {
                                Ok(_) => {
                                    app_log::log_recovery("BACKUP", format!("已回退至存档备份 {}", latest.file_name));
                                    self.set_status(format!("已故障回退至备份「{}」", latest.file_name), false);
                                }
                                Err(e) => self.set_status(e, true),
                            }
                        } else {
                            self.set_status("未检测到星露谷存档目录", true);
                        }
                    } else {
                        self.set_status("暂无可回退的本地存档备份", true);
                    }
                }
                if pixel_chip_button(ui, "回退标准映射 (关闭 VFS)", PixelBtnStyle::Parchment).clicked() {
                    self.config.enable_vfs = false;
                    self.config.save();
                    app_log::log_recovery("VFS", "已关闭文件级 VFS 并回退至经典目录隔离模式");
                    self.set_status("已关闭文件级 VFS，回退至经典目录隔离模式", false);
                }
                if pixel_chip_button(ui, "回退默认星露谷主题", PixelBtnStyle::Parchment).clicked() {
                    self.config.active_theme_id = DEFAULT_THEME_ID.to_string();
                    self.config.save();
                    app_log::log_recovery("THEME", "已重置回默认原生星露谷主题");
                    self.set_status("已回退至默认原生星露谷主题", false);
                }
                if pixel_chip_button(ui, "清理损坏缓存", PixelBtnStyle::Parchment).clicked() {
                    let _ = fs::remove_dir_all(AppConfig::data_root_dir().join("wiki_cache"));
                    let _ = fs::remove_dir_all(companion_cache_dir());
                    self.refresh_companion_status_and_cache();
                    app_log::log_recovery("CACHE", "已清理 wiki_cache 与 companion_cache");
                    self.set_status("已清理百科与看板本地缓存", false);
                }
            });

            let recent = app_log::recent_entries(4);
            if !recent.is_empty() {
                ui.add_space(8.0);
                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                    for e in recent {
                        let col = match e.level {
                            app_log::AppLogLevel::Error => BERRY_WARN,
                            app_log::AppLogLevel::Recovery => JUNIMO_GREEN,
                            app_log::AppLogLevel::Info => INK_MUTED,
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("[{}][{}] {}", e.level.tag(), e.category, e.message))
                                    .size(11.5)
                                    .color(col),
                            )
                            .truncate(),
                        );
                    }
                });
            }
        });
    }
}

impl JunimoApp {
    fn align_local_profile_to_remote(&mut self, remote_mods: &[PeerModSummary]) {
        let remote_ids: HashSet<String> = remote_mods
            .iter()
            .map(|m| m.unique_id.to_lowercase())
            .collect();
        let mut enabled_cnt = 0usize;
        let mut disabled_cnt = 0usize;
        for m in &self.mods {
            if is_smapi_builtin_mod(m) {
                continue;
            }
            let in_remote = m
                .unique_ids
                .iter()
                .any(|u| remote_ids.contains(&u.to_lowercase()));
            if in_remote && !m.enabled {
                self.profiles.set_enabled_in_active(&m.dir_name, true);
                for tr in &m.attached_translations {
                    self.profiles.set_enabled_in_active(&tr.dir_name, true);
                }
                enabled_cnt += 1;
            } else if !in_remote && m.enabled {
                self.profiles.set_enabled_in_active(&m.dir_name, false);
                for tr in &m.attached_translations {
                    self.profiles.set_enabled_in_active(&tr.dir_name, false);
                }
                disabled_cnt += 1;
            }
        }
        self.reload_mods();
        self.set_status(
            format!("已自动对齐本地 Mod 开关：开启 {enabled_cnt} 个，停用多余 {disabled_cnt} 个"),
            false,
        );
    }

    /// Stardew Checkup View: Auto-watches local save XMLs + 100% Perfection Tracker + Grandpa Evaluation + Charging/Profit Calculators!
    fn render_checkup_view(&mut self, ui: &mut egui::Ui) {
        // Auto-watch local save directory every 2s
        if self.checkup_last_watch.elapsed() >= Duration::from_secs(2) {
            self.checkup_last_watch = Instant::now();
            if self.save_previews.is_empty() {
                self.save_previews = crate::editor::scan_save_previews(&self.config.all_save_roots());
            }
            if self.checkup_selected_save.is_none() {
                if let Some(first) = self.save_previews.first() {
                    self.checkup_selected_save = Some((first.saves_root.clone(), first.save_folder.clone()));
                }
            }
            if let Some((root, folder)) = self.checkup_selected_save.clone() {
                let xml_path = root.join(&folder).join(&folder);
                let live_mtime = save_file_mtime(&xml_path);
                let need_reload = match &self.checkup_report {
                    None => true,
                    Some(rep) => rep.save_folder != folder || rep.file_mtime_secs != live_mtime,
                };
                if need_reload {
                    if let Ok(rep) = parse_save_checkup(&root, &folder) {
                        self.checkup_report = Some(rep);
                    }
                    if let Ok(pred) = predict_from_save_xml(&root, &folder, 14) {
                        self.predictor_report = Some(pred);
                    }
                }
            }
        }

        let mut do_refresh = false;
        page_header_banner(
            ui,
            PixelIcon::Stardrop,
            "祝尼魔进度中心",
            "自动监听本地存档 · 1.6 完美度与精通 · 爷爷评价 · 农场产值精算师",
            |ui| {
                if pixel_button(ui, "重新扫描存档", PixelBtnStyle::Gold).clicked() {
                    do_refresh = true;
                }
            },
        );
        if do_refresh {
            self.save_previews = crate::editor::scan_save_previews(&self.config.all_save_roots());
            self.checkup_report = None;
            self.checkup_last_watch = Instant::now() - Duration::from_secs(10);
        }

        // Save selector + Auto-watch indicator
        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_badge(ui, "● 自动监听本地存档", JUNIMO_SOFT, JUNIMO_LO);
                for card in self.save_previews.clone() {
                    let sel = self
                        .checkup_selected_save
                        .as_ref()
                        .map(|(_, f)| f == &card.save_folder)
                        .unwrap_or(false);
                    let lbl = format!("{} ({})", truncate_ellipsis(&card.farm_name, 10), truncate_ellipsis(&card.player_name, 8));
                    if pixel_chip_button(
                        ui,
                        &lbl,
                        if sel { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.checkup_selected_save = Some((card.saves_root, card.save_folder));
                        self.checkup_report = None;
                        self.checkup_last_watch = Instant::now() - Duration::from_secs(10);
                    }
                }
            });
        });
        ui.add_space(8.0);

        let Some(rep) = self.checkup_report.clone() else {
            stardew_panel(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    draw_pixel_icon(ui, PixelIcon::Stardrop, 3.8);
                    ui.add_space(8.0);
                    pixel_bold_label(ui, "未检测到本地星露谷存档", 16.0, INK_PRIMARY);
                    ui.label(RichText::new(i18n::localize_str("可在「系统设置」中添加额外存档目录，点击右上角重新扫描即可。").as_ref()).size(12.5).color(INK_MUTED));
                    ui.add_space(20.0);
                });
            });
            return;
        };

        egui::ScrollArea::vertical()
            .id_salt("stardew_checkup_scroll")
            .show(ui, |ui| {
                let avail_w = ui.available_width().max(500.0);
                let gap = 8.0;
                let kpi_w = (avail_w - gap * 3.0) / 4.0;
                let kpi_h = 88.0;

                // Row 1: 4 Equal KPI Metro Tiles
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(JUNIMO_GREEN), |ui| {
                        ui.label(RichText::new(i18n::localize_str("100% 完美度总进度").as_ref()).size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format!("{:.1}%", rep.perfection_pct), 21.0, JUNIMO_GREEN);
                        ui.label(RichText::new(format!("{}农场 · 第{}年 {}季{}日", truncate_ellipsis(&rep.farm_name, 8), rep.year, rep.season_cn, rep.day)).size(11.0).color(INK_MUTED));
                    });
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(HONEY_GOLD), |ui| {
                        ui.label(RichText::new(i18n::localize_str("爷爷的评价 (满分21)").as_ref()).size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format!("{} / 21 分", rep.grandpa_score), 20.0, WOOD_DARK);
                        ui.label(RichText::new(format!("点亮 {} 根蜡烛{}", rep.grandpa_candles, if rep.grandpa_candles >= 4 { " ✓ 完美雕像" } else { "" })).size(11.5).color(JUNIMO_GREEN));
                    });
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(WOOD_BORDER), |ui| {
                        ui.label(RichText::new(i18n::localize_str("建筑与博物馆").as_ref()).size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format!("图腾 {}/4 · 馆 {}/95", rep.obelisks_built, rep.museum_donations), 15.0, INK_PRIMARY);
                        ui.label(RichText::new(if rep.has_gold_clock { "黄金时钟：已建造 ✓" } else { "黄金时钟：未建造" }).size(11.5).color(if rep.has_gold_clock { JUNIMO_GREEN } else { INK_MUTED }));
                    });
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(Color32::from_rgb(64, 142, 204)), |ui| {
                        ui.label(RichText::new(i18n::localize_str("累计收益与时长").as_ref()).size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format_gold_compact(rep.total_money_earned), 17.5, WOOD_DARK);
                        ui.label(RichText::new(format!("游玩时长：{}", rep.play_hours_label())).size(11.5).color(INK_MUTED));
                    });
                });

                ui.add_space(10.0);

                // Sub-tabs
                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if self.checkup_sub_tab > 2 {
                            self.checkup_sub_tab = 0;
                        }
                        for (idx, lbl) in [
                            (0, "100% 完美度与 1.6 精通"),
                            (1, "爷爷评价拆解"),
                            (2, "农场产值与加工精算师"),
                        ] {
                            let st = if self.checkup_sub_tab == idx { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment };
                            if pixel_button(ui, lbl, st).clicked() {
                                self.checkup_sub_tab = idx;
                            }
                        }
                    });
                    ui.add_space(8.0);

                    match self.checkup_sub_tab {
                        0 => {
                            for item in &rep.perfection_items {
                                let ratio = item.ratio();
                                let col = if ratio >= 1.0 { JUNIMO_GREEN } else if ratio >= 0.5 { HONEY_GOLD } else { BERRY_WARN };
                                ui.horizontal(|ui| {
                                    ui.set_min_width(130.0);
                                    pixel_bold_label(ui, item.label, 13.0, INK_PRIMARY);
                                    ui.label(RichText::new(format!("(权重 {:.0}%)", item.weight_pct)).size(11.5).color(INK_MUTED));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(RichText::new(&item.detail).size(12.0).color(INK_MUTED));
                                    });
                                });
                                pixel_progress_bar(ui, ratio, &format!("{:.0}%", ratio * 100.0), col);
                                ui.add_space(5.0);
                            }
                            ui.add_space(8.0);
                            stardew_card(ui, CREAM_CARD, JUNIMO_GREEN, |ui| {
                                pixel_bold_label(ui, "1.6 精通系统 (Mastery) 与探索收集", 14.0, INK_PRIMARY);
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    for (label, done) in &rep.masteries {
                                        pixel_badge(
                                            ui,
                                            &format!("{} {}", if *done { "✓" } else { "○" }, label),
                                            if *done { JUNIMO_SOFT } else { PARCHMENT_BG },
                                            if *done { JUNIMO_GREEN } else { INK_MUTED },
                                        );
                                    }
                                    pixel_badge(ui, &format!("秘密纸条 {}/25", rep.secret_notes_found), HONEY_SOFT, WOOD_DARK);
                                    pixel_badge(ui, &format!("姜岛日记残页 {}/11", rep.journal_scraps_found), HONEY_SOFT, WOOD_DARK);
                                });
                            });
                            ui.add_space(6.0);
                            stardew_card(ui, CREAM_CARD, HONEY_GOLD, |ui| {
                                let got_cnt = rep.stardrops.iter().filter(|(_, ok)| *ok).count();
                                pixel_bold_label(ui, &format!("星之果实逐颗追踪 ({got_cnt}/7)"), 14.0, INK_PRIMARY);
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    for (label, got) in &rep.stardrops {
                                        pixel_badge(
                                            ui,
                                            &format!("{} {}", if *got { "★" } else { "☆" }, label),
                                            if *got { JUNIMO_SOFT } else { PARCHMENT_BG },
                                            if *got { JUNIMO_GREEN } else { INK_MUTED },
                                        );
                                    }
                                });
                            });
                        }
                        1 => {
                            for c in &rep.grandpa_criteria {
                                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                    ui.horizontal(|ui| {
                                        pixel_badge(
                                            ui,
                                            &format!("{}/{} 分", c.earned, c.max_points),
                                            if c.earned >= c.max_points { JUNIMO_SOFT } else { HONEY_SOFT },
                                            if c.earned >= c.max_points { JUNIMO_GREEN } else { WOOD_DARK },
                                        );
                                        pixel_bold_label(ui, c.label, 13.5, INK_PRIMARY);
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(RichText::new(&c.note).size(12.0).color(INK_MUTED));
                                        });
                                    });
                                });
                                ui.add_space(4.0);
                            }
                        }
                        _ => {
                            // JunimoBox Farm Profit & Artisan Actuary Engine
                            stardew_card(ui, CREAM_CARD, HONEY_GOLD, |ui| {
                                pixel_bold_label(ui, "农场产值与加工精算师（按单格日均净利排序）", 15.0, INK_PRIMARY);
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(i18n::localize_str("季节:").as_ref());
                                    for sea in [ProfitSeason::Spring, ProfitSeason::Summer, ProfitSeason::Fall, ProfitSeason::Greenhouse] {
                                        if pixel_chip_button(
                                            ui,
                                            sea.label_cn(),
                                            if self.profit_season == sea { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                        )
                                        .clicked()
                                        {
                                            self.profit_season = sea;
                                            self.profit_days = sea.default_days();
                                        }
                                    }
                                    ui.label(i18n::localize_str("可用天数:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.profit_days).range(1..=112));
                                });
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(i18n::localize_str("肥料:").as_ref());
                                    for f in [FertilizerKind::None, FertilizerKind::SpeedGro, FertilizerKind::DeluxeSpeedGro, FertilizerKind::HyperSpeedGro] {
                                        if pixel_chip_button(
                                            ui,
                                            f.label_cn(),
                                            if self.profit_fert == f { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                                        )
                                        .clicked()
                                        {
                                            self.profit_fert = f;
                                        }
                                    }
                                });
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(i18n::localize_str("加工方式:").as_ref());
                                    for pm in [ProcessMethod::Raw, ProcessMethod::PreservesJar, ProcessMethod::Keg, ProcessMethod::Dehydrator, ProcessMethod::IridiumCask] {
                                        if pixel_chip_button(
                                            ui,
                                            pm.label_cn(),
                                            if self.profit_method == pm { PixelBtnStyle::Wood } else { PixelBtnStyle::Parchment },
                                        )
                                        .clicked()
                                        {
                                            self.profit_method = pm;
                                        }
                                    }
                                    pixel_checkbox(ui, &mut self.profit_tiller, "耕种者(+10%)");
                                    pixel_checkbox(ui, &mut self.calc_artisan, "工匠(+40%)");
                                });
                                ui.add_space(6.0);

                                let rows = calculate_crop_profits(
                                    self.profit_season,
                                    self.profit_days,
                                    self.profit_fert,
                                    self.profit_method,
                                    self.profit_tiller,
                                    self.calc_artisan,
                                );
                                egui::Grid::new("junimo_profit_table")
                                    .striped(true)
                                    .min_col_width(82.0)
                                    .show(ui, |ui| {
                                        for h in ["作物", "收获次数", "加工单价", "单格总净利", "日均收益", "投资回报率"] {
                                            pixel_bold_label(ui, h, 12.0, WOOD_DARK);
                                        }
                                        ui.end_row();
                                        for r in rows.iter().take(10) {
                                            pixel_bold_label(ui, r.name, 12.5, INK_PRIMARY);
                                            ui.label(RichText::new(format!("{} 次", r.harvests)).size(12.0).color(INK_MUTED));
                                            ui.label(RichText::new(format!("{}G", r.unit_sell_price)).size(12.0).color(INK_PRIMARY));
                                            ui.label(
                                                RichText::new(format!("{}G", r.net_profit_per_tile))
                                                    .size(12.0)
                                                    .color(if r.net_profit_per_tile >= 0 { JUNIMO_GREEN } else { BERRY_WARN }),
                                            );
                                            pixel_bold_label(ui, &format!("{:.1} G/天", r.gold_per_day), 12.5, JUNIMO_GREEN);
                                            ui.label(
                                                RichText::new(if r.seed_cost == 0 { "∞".into() } else { format!("{:.0}%", r.roi_pct) })
                                                    .size(12.0)
                                                    .color(INK_MUTED),
                                            );
                                            ui.end_row();
                                        }
                                    });
                            });
                            ui.add_space(8.0);
                            // Battery Charging Calculator + Keg Wine & Gold Clock Countdown Calculator
                            let bat = calculate_battery_charging(
                                self.calc_lightning_rods,
                                self.calc_solar_panels,
                                self.calc_storm_days,
                                self.calc_target_batteries,
                            );
                            stardew_card(ui, CREAM_CARD, JUNIMO_GREEN, |ui| {
                                pixel_bold_label(ui, "电池组 / 避雷针与太阳能板充电计算器", 14.5, INK_PRIMARY);
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(i18n::localize_str("避雷针数量:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.calc_lightning_rods).range(0..=500));
                                    ui.label(i18n::localize_str("太阳能板数量:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.calc_solar_panels).range(0..=500));
                                    ui.label(i18n::localize_str("单季雷雨天数:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.calc_storm_days).range(0..=28));
                                    ui.label(i18n::localize_str("目标电池组:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.calc_target_batteries).range(1..=9999));
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    pixel_badge(ui, &format!("每周预计产出：{:.1} 块电池", bat.batteries_per_week), JUNIMO_SOFT, JUNIMO_LO);
                                    pixel_badge(ui, &format!("达成目标约需：{} 天", bat.days_to_target), HONEY_SOFT, WOOD_DARK);
                                    pixel_badge(ui, &format!("目标总产值：{}", format_gold_compact(bat.total_value_gold)), CREAM_CARD, INK_PRIMARY);
                                });
                            });

                            ui.add_space(8.0);

                            let keg = calculate_keg_profit(
                                self.calc_kegs,
                                self.calc_fruit_price,
                                self.calc_artisan,
                                rep.money,
                            );
                            stardew_card(ui, CREAM_CARD, HONEY_GOLD, |ui| {
                                pixel_bold_label(ui, "小桶酿酒收益与黄金时钟倒计时计算器", 14.5, INK_PRIMARY);
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(i18n::localize_str("小桶数量:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.calc_kegs).range(1..=5000));
                                    ui.label(i18n::localize_str("基础果价:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.calc_fruit_price).range(10..=2000));
                                    if pixel_chip_button(ui, "上古水果(550G)", PixelBtnStyle::Parchment).clicked() {
                                        self.calc_fruit_price = 550;
                                    }
                                    if pixel_chip_button(ui, "杨桃(750G)", PixelBtnStyle::Parchment).clicked() {
                                        self.calc_fruit_price = 750;
                                    }
                                    ui.label(i18n::localize_str("工匠(+40%):").as_ref());
                                    if toggle_switch(ui, self.calc_artisan).clicked() {
                                        self.calc_artisan = !self.calc_artisan;
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    pixel_badge(ui, &format!("单瓶果酒：{} G", keg.wine_unit_price), HONEY_SOFT, WOOD_DARK);
                                    pixel_badge(ui, &format!("每周总收益：{}", format_gold_compact(keg.weekly_revenue)), JUNIMO_SOFT, JUNIMO_LO);
                                    let clock_lbl = if rep.has_gold_clock || keg.weeks_to_gold_clock == 0 {
                                        "黄金时钟资金已达标 ✓".to_string()
                                    } else {
                                        format!("距黄金时钟(1000万)还需 {} 周", keg.weeks_to_gold_clock)
                                    };
                                    pixel_badge(ui, &clock_lbl, BERRY_SOFT, BERRY_LO);
                                });
                            });
                        }
                    }
                });
            });
    }
}

impl JunimoApp {
    fn render_god_mode_confirm_modal(&mut self, ctx: &egui::Context) {
        if stardew_modal_backdrop(ctx, "god_confirm_dim", 185) {
            self.show_god_mode_confirm_modal = false;
        }

        egui::Area::new(egui::Id::new("god_mode_cheat_warning_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(500.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        pixel_badge(ui, "作弊提示", BERRY_WARN, Color32::WHITE);
                        pixel_bold_label(ui, "确认开启上帝模式（作弊模式）？", 17.5, INK_PRIMARY);
                    });
                    ui.add_space(10.0);
                    stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                        ui.label(
                            RichText::new(i18n::localize_str("上帝模式属于作弊模式：开启后可通过内置伴生 MOD 在游戏中实时修改金币、技能、时间，并向玩家背包直接发放任意原版或 Mod 物品。\n\n这可能会明显降低原版农场经营与收集乐趣，是否确认开启？").as_ref())
                                .size(13.5)
                                .color(INK_PRIMARY),
                        );
                    });
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if pixel_button(ui, "确认开启上帝模式", PixelBtnStyle::Green).clicked() {
                            self.config.god_mode_enabled = true;
                            self.config.save();
                            self.show_god_mode_confirm_modal = false;
                            if self.companion.is_live_save_loaded() {
                                self.companion.request_game_items();
                            }
                            self.set_status("已开启上帝模式（可随时在右上角或系统设置关闭）", false);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_button(ui, "取消，保持关闭", PixelBtnStyle::Parchment).clicked() {
                                self.show_god_mode_confirm_modal = false;
                            }
                        });
                    });
                });
            });
    }

    fn render_live_item_spawner_panel(&mut self, ui: &mut egui::Ui, is_live: bool) {
        stardew_panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(ui, "实时物品发放器（伴生 MOD 直发背包）", 15.5, INK_PRIMARY);
                if is_live {
                    pixel_badge(ui, "● 游戏在线 · 点击即得", JUNIMO_GREEN, Color32::WHITE);
                } else {
                    pixel_badge(ui, "需启动游戏并进入存档", PARCHMENT_DIM, INK_MUTED);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if is_live && pixel_chip_button(ui, "同步游戏全物品(含Mod)", PixelBtnStyle::Gold).clicked() {
                        self.companion.request_game_items();
                    }
                });
            });
            ui.add_space(6.0);

            // Search + Count + Quality + Custom ID row
            ui.horizontal_wrapped(|ui| {
                pixel_search_box(ui, &mut self.god_item_search, "搜索物品名或 ID（如 五彩碎片、74、小桶…）", 230.0);
                ui.label(i18n::localize_str("数量:").as_ref());
                ui.add(egui::DragValue::new(&mut self.god_item_count).range(1..=999));
                for n in [1, 5, 20, 99] {
                    if pixel_chip_button(
                        ui,
                        &format!("×{n}"),
                        if self.god_item_count == n { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.god_item_count = n;
                    }
                }
                ui.label(i18n::localize_str("品质:").as_ref());
                for (q, lbl) in [(0, "普通"), (1, "银星"), (2, "金星"), (4, "铱星")] {
                    if pixel_chip_button(
                        ui,
                        lbl,
                        if self.god_item_quality == q { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.god_item_quality = q;
                    }
                }
            });

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for cat in ["全部", "稀有神器", "矿物材料", "作物与酒", "农具机器", "武器装备", "鱼类图鉴"] {
                    let sel = self.god_item_category == cat;
                    if pixel_chip_button(
                        ui,
                        cat,
                        if sel { PixelBtnStyle::Wood } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.god_item_category = cat.to_string();
                    }
                }
                ui.add_space(8.0);
                ui.add_sized(
                    Vec2::new(150.0, 26.0),
                    egui::TextEdit::singleline(&mut self.god_item_custom_id)
                        .hint_text(i18n::localize_str("自定义 ID 如 (O)74").as_ref()),
                );
                if pixel_chip_button(ui, "按 ID 发放", PixelBtnStyle::Green).clicked() {
                    let raw_id = self.god_item_custom_id.trim();
                    if !raw_id.is_empty() {
                        let qid = if raw_id.starts_with('(') {
                            raw_id.to_string()
                        } else {
                            format!("(O){raw_id}")
                        };
                        if is_live {
                            self.companion.give_item(GiveItemPayload {
                                item_id: qid,
                                count: self.god_item_count,
                                quality: self.god_item_quality,
                            });
                        } else {
                            self.set_status("请先进入游戏存档后再实时发放物品", true);
                        }
                    }
                }
            });

            ui.add_space(8.0);
            let q = self.god_item_search.trim().to_lowercase();
            let cat_filter = self.god_item_category.clone();
            let mut give_id: Option<String> = None;

            egui::ScrollArea::vertical()
                .id_salt("god_item_spawner_grid")
                .max_height(210.0)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let mut shown = 0usize;
                        for item in &self.god_item_catalog {
                            if cat_filter != "全部" && item.category != cat_filter {
                                continue;
                            }
                            if !q.is_empty()
                                && !item.display_name.to_lowercase().contains(&q)
                                && !item.qualified_id.to_lowercase().contains(&q)
                            {
                                continue;
                            }
                            if shown >= 120 {
                                break;
                            }
                            shown += 1;
                            let btn_lbl = format!("+ {}", truncate_ellipsis(&item.display_name, 16));
                            if pixel_chip_button(ui, &btn_lbl, PixelBtnStyle::Parchment)
                                .on_hover_text(format!(
                                    "点击立刻发放 {} ×{}\n物品 ID: {}",
                                    item.display_name, self.god_item_count, item.qualified_id
                                ))
                                .clicked()
                            {
                                give_id = Some(item.qualified_id.clone());
                            }
                        }
                        if shown == 0 {
                            ui.label(RichText::new(i18n::localize_str("未找到匹配物品，可直接输入物品 ID 点击「按 ID 发放」。").as_ref()).size(12.5).color(INK_MUTED));
                        }
                    });
                });

            if let Some(qid) = give_id {
                if is_live {
                    self.companion.give_item(GiveItemPayload {
                        item_id: qid,
                        count: self.god_item_count,
                        quality: self.god_item_quality,
                    });
                } else {
                    self.set_status("请先启动游戏并进入存档，伴生 MOD 将立刻把物品发放到你的背包", true);
                }
            }
        });
    }
}

impl JunimoApp {
    /// Multi-Protocol Cloud Sync Panel (iCloud, OneDrive, Google Drive, SMB, WebDAV, FTP)
    fn render_cloud_sync_panel(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(ui, "多协议云同步（存档 · MOD · 配置）", 15.5, INK_PRIMARY);
                pixel_badge(ui, self.config.cloud_sync.protocol.label(), HONEY_SOFT, WOOD_DARK);
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(i18n::localize_str("支持将存档、MOD 库与 JunimoBox config.json 一并同步至网盘、NAS 或 WebDAV/FTP，异地换机即开即玩。").as_ref())
                    .size(12.0)
                    .color(INK_MUTED),
            );
            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                for proto in SyncProtocol::all() {
                    let sel = self.config.cloud_sync.protocol == proto;
                    if pixel_chip_button(
                        ui,
                        proto.label(),
                        if sel { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.config.cloud_sync.protocol = proto;
                        if let Some(def) = detect_default_cloud_dir(proto) {
                            self.config.cloud_sync.target_path_or_url = def.display().to_string();
                        }
                        self.config.save();
                    }
                }
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(i18n::localize_str("目标路径/URL:").as_ref());
                let w = (ui.available_width() - 180.0).max(200.0);
                ui.add_sized(
                    Vec2::new(w, 26.0),
                    egui::TextEdit::singleline(&mut self.config.cloud_sync.target_path_or_url),
                );
                if matches!(
                    self.config.cloud_sync.protocol,
                    SyncProtocol::ICloud | SyncProtocol::OneDrive | SyncProtocol::GoogleDrive | SyncProtocol::SmbFolder
                )
                    && pixel_chip_button(ui, "选择目录", PixelBtnStyle::Parchment).clicked() {
                        if let Some(dir) = rfd::FileDialog::new().set_title(crate::i18n::localize_str("选择云同步目录").as_ref()).pick_folder() {
                            self.config.cloud_sync.target_path_or_url = dir.display().to_string();
                            self.config.save();
                        }
                    }
            });

            if matches!(self.config.cloud_sync.protocol, SyncProtocol::WebDav | SyncProtocol::Ftp) {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(i18n::localize_str("账号:").as_ref());
                    ui.add_sized(Vec2::new(150.0, 26.0), egui::TextEdit::singleline(&mut self.config.cloud_sync.username));
                    ui.label(i18n::localize_str("密码/应用令牌:").as_ref());
                    ui.add_sized(Vec2::new(170.0, 26.0), egui::TextEdit::singleline(&mut self.config.cloud_sync.password).password(true));
                });
            }

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                pixel_checkbox(ui, &mut self.config.cloud_sync.sync_saves, "同步存档");
                pixel_checkbox(ui, &mut self.config.cloud_sync.sync_mods, "同步 MOD 库");
                pixel_checkbox(ui, &mut self.config.cloud_sync.sync_config, "同步 JunimoBox 配置");
                ui.add_space(8.0);
                let busy = self.cloud_sync_rx.is_some();
                let clicked = pixel_chip_button(ui, if busy { "同步中" } else { "⬆ 上传至云端" }, PixelBtnStyle::Green).clicked();
                if busy {
                    junimo_spinner(ui, 20.0);
                }
                if clicked && !busy {
                    self.config.save();
                    self.cloud_sync_rx = Some(spawn_cloud_sync(
                        self.config.cloud_sync.clone(),
                        SyncDirection::Upload,
                        stardew_saves_dir(),
                        self.library_dir.clone(),
                        AppConfig::data_root_dir(),
                    ));
                }
                if pixel_chip_button(ui, "⬇ 从云端拉取", PixelBtnStyle::Gold).clicked() && !busy {
                    self.config.save();
                    self.cloud_sync_rx = Some(spawn_cloud_sync(
                        self.config.cloud_sync.clone(),
                        SyncDirection::Download,
                        stardew_saves_dir(),
                        self.library_dir.clone(),
                        AppConfig::data_root_dir(),
                    ));
                }
            });
            if !self.cloud_sync_status.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(&self.cloud_sync_status).size(12.0).color(JUNIMO_GREEN));
            }
        });
    }

    /// Farm Growth Timelapse Generator & Branded UI-Free Game Screenshot Studio
    fn render_timelapse_studio_view(&mut self, ui: &mut egui::Ui) {
        if self.save_previews.is_empty() {
            self.save_previews = scan_save_previews(&self.config.all_save_roots());
        }
        if self.timelapse_selected_save.is_none() {
            if let Some(first) = self.save_previews.first() {
                self.timelapse_selected_save = Some((first.saves_root.clone(), first.save_folder.clone()));
            }
        }

        page_header_banner(
            ui,
            PixelIcon::Sparkle,
            "农场全景工坊 · 布局规划与延迟摄影",
            "交互式农场布局规划与洒水/稻草人覆盖预览 · 农场延迟摄影 GIF/MP4/MOV · 品牌相框截图",
            |ui| {
                if pixel_button(
                    ui,
                    "延迟摄影与截图",
                    if self.studio_sub_tab == 0 { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                {
                    self.studio_sub_tab = 0;
                }
                if pixel_button(
                    ui,
                    "全景布局工坊",
                    if self.studio_sub_tab == 1 { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                {
                    self.studio_sub_tab = 1;
                }
            },
        );
        if self.studio_sub_tab == 1 {
            self.render_farm_planner_subview(ui);
            return;
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            // Save picker + Auto Weekly/Seasonal Capture
            stardew_panel(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_bold_label(ui, "1. 选择农场存档", 15.0, INK_PRIMARY);
                    for card in self.save_previews.clone() {
                        let sel = self.timelapse_selected_save.as_ref().map(|(_, f)| f == &card.save_folder).unwrap_or(false);
                        if pixel_chip_button(
                            ui,
                            &truncate_ellipsis(&card.farm_name, 12),
                            if sel { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                        )
                        .clicked()
                        {
                            self.timelapse_selected_save = Some((card.saves_root, card.save_folder));
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, self.config.timelapse_auto_capture).clicked() {
                            self.config.timelapse_auto_capture = !self.config.timelapse_auto_capture;
                            self.config.save();
                        }
                        ui.label(RichText::new(i18n::localize_str("每周/换季自动拍快照:").as_ref()).size(12.0).color(INK_MUTED));
                    });
                });

                if let Some((root, folder)) = self.timelapse_selected_save.clone() {
                    let frames = list_timelapse_frames(&folder);
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        pixel_badge(ui, &format!("已累计 {} 帧带边框农场快照", frames.len()), JUNIMO_SOFT, JUNIMO_LO);
                        if pixel_button(ui, "📷 立即解析并拍摄当前农场", PixelBtnStyle::Green).clicked() {
                            match parse_farm_layout_from_xml(&root, &folder) {
                                Ok(snap) => {
                                    let out = timelapse_dir_for_save(&folder).join(format!(
                                        "y{:02}_{}_d{:02}.png",
                                        snap.year, snap.season, snap.day
                                    ));
                                    match render_farm_snapshot_png(&snap, &out) {
                                        Ok(p) => {
                                            self.last_timelapse_msg = format!(
                                                "✓ 已生成带 JunimoBox 边框的农场全景图（{} 栋建筑 · {} 块作物 · {} 只动物）：{}",
                                                snap.buildings.len(),
                                                snap.crops.len(),
                                                snap.animals.len(),
                                                p.display()
                                            );
                                            self.set_status("已拍摄当前农场俯视全景图", false);
                                        }
                                        Err(e) => self.set_status(e, true),
                                    }
                                }
                                Err(e) => self.set_status(e, true),
                            }
                        }
                        for (lbl, ext) in [("导出 GIF", "gif"), ("导出 MP4", "mp4"), ("导出 MOV", "mov")] {
                            if pixel_chip_button(ui, lbl, PixelBtnStyle::Gold).clicked() {
                                match export_timelapse_media_to(&folder, ext, self.config.default_save_dir.as_deref()) {
                                    Ok(out) => {
                                        Self::open_in_finder(&out);
                                        self.last_timelapse_msg = format!("✓ 已合成带 JunimoBox 边框的延迟摄影：{}", out.display());
                                        self.set_status(format!("延迟摄影 .{ext} 已导出到桌面"), false);
                                    }
                                    Err(e) => self.set_status(e, true),
                                }
                            }
                        }
                        if pixel_chip_button(ui, "打开快照目录", PixelBtnStyle::Parchment).clicked() {
                            Self::open_in_finder(&timelapse_dir_for_save(&folder));
                        }
                    });
                }
                if !self.last_timelapse_msg.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new(&self.last_timelapse_msg).size(12.0).color(JUNIMO_GREEN));
                }
            });

            ui.add_space(10.0);

            // Branded UI-Free In-Game Screenshot Panel
            stardew_panel(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_bold_label(ui, "2. 纯净游戏截图（无 UI 组件 · 自动加 JunimoBox 边框）", 15.0, INK_PRIMARY);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, self.timelapse_auto_frame_border).clicked() {
                            self.timelapse_auto_frame_border = !self.timelapse_auto_frame_border;
                        }
                        ui.label(RichText::new(i18n::localize_str("自动添加 JunimoBox 品牌边框:").as_ref()).size(12.0).color(INK_MUTED));
                    });
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if pixel_button(ui, "📸 立即通过伴生 MOD 截取纯净地图画面", PixelBtnStyle::Gold).clicked() {
                        if self.companion.is_live_save_loaded() {
                            self.trigger_save_action(PendingSaveAction::CompanionScreenshot);
                        } else {
                            self.set_status("请先启动游戏并进入存档，伴生 MOD 将自动屏蔽 UI 截取纯净画面", true);
                        }
                    }
                    if pixel_chip_button(ui, "给本地图片加 JunimoBox 边框", PixelBtnStyle::Parchment).clicked() {
                        if let Some(file) = rfd::FileDialog::new()
                            .set_title(crate::i18n::localize_str("选择要添加 JunimoBox 边框的图片").as_ref())
                            .add_filter(crate::i18n::localize_str("图片").as_ref(), &["png", "jpg", "jpeg"])
                            .pick_file()
                        {
                            match frame_existing_screenshot_to(&file, "STARDEW SNAP", self.config.default_save_dir.as_deref()) {
                                Ok(out) => {
                                    Self::open_in_finder(&out);
                                    self.set_status("已生成带 JunimoBox Logo 边框的图片", false);
                                }
                                Err(e) => self.set_status(e, true),
                            }
                        }
                    }
                });
            });
        });
    }

    /// Visual Interactive QWERTY Keyboard Keybind Heatmap (System + Vanilla + All Enabled Mods!)
    fn render_keybinds_heatmap_view(&mut self, ui: &mut egui::Ui) {
        if self.keybind_map.is_empty() {
            self.keybind_map = scan_all_keybinds(&self.mods);
        }

        let mut do_rescan = false;
        page_header_banner(
            ui,
            PixelIcon::Gear,
            "全站与 Mod 快捷键热力图",
            "一眼看清系统快捷键、星露谷原版键位与所有已启用 Mod 的按键占用和冲突",
            |ui| {
                if pixel_button(ui, "重新扫描快捷键", PixelBtnStyle::Gold).clicked() {
                    do_rescan = true;
                }
            },
        );
        if do_rescan {
            self.keybind_map = scan_all_keybinds(&self.mods);
            self.set_status("已重新扫描所有已启用 Mod 的 config.json 快捷键", false);
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            stardew_panel(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_badge(ui, "空闲", PARCHMENT_BG, INK_MUTED);
                    pixel_badge(ui, "系统/原版占用", HONEY_SOFT, WOOD_DARK);
                    pixel_badge(ui, "单 Mod 占用", JUNIMO_SOFT, JUNIMO_LO);
                    pixel_badge(ui, "🔥 多重冲突热区 (2+)", BERRY_WARN, Color32::WHITE);
                });
                ui.add_space(10.0);

                let rows: &[&[&str]] = &[
                    &["ESC", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"],
                    &["`", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
                    &["TAB", "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
                    &["A", "S", "D", "F", "G", "H", "J", "K", "L", "ENTER"],
                    &["SHIFT", "Z", "X", "C", "V", "B", "N", "M", "CTRL", "ALT", "SPACE"],
                ];

                for row in rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for cap in *row {
                            let entries = self.keybind_map.get(*cap);
                            let cnt = entries.map(|v| v.len()).unwrap_or(0);
                            let has_mod = entries
                                .map(|v| v.iter().any(|e| e.kind == KeybindOwnerKind::Mod))
                                .unwrap_or(false);
                            let (bg, fg) = if cnt >= 2 {
                                (BERRY_WARN, Color32::WHITE)
                            } else if cnt == 1 && has_mod {
                                (JUNIMO_GREEN, Color32::WHITE)
                            } else if cnt == 1 {
                                (HONEY_SOFT, WOOD_DARK)
                            } else {
                                (CREAM_CARD, INK_MUTED)
                            };
                            let w = match *cap {
                                "SPACE" => 92.0,
                                "SHIFT" | "ENTER" => 64.0,
                                "TAB" | "CTRL" | "ESC" => 52.0,
                                _ => 42.0,
                            };
                            let lbl = if cnt > 0 {
                                format!("{cap}\n({cnt})")
                            } else {
                                (*cap).to_string()
                            };
                            let btn = ui
                                .add_sized(
                                    Vec2::new(w, 42.0),
                                    egui::Button::new(RichText::new(lbl).size(11.5).strong().color(fg))
                                        .fill(bg)
                                        .stroke(Stroke::new(
                                            if self.selected_keybind_cap.as_deref() == Some(*cap) { 2.5_f32 } else { 1.5_f32 },
                                            WOOD_BORDER,
                                        )),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if btn.clicked() {
                                self.selected_keybind_cap = Some((*cap).to_string());
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            });

            ui.add_space(10.0);

            if let Some(cap) = self.selected_keybind_cap.clone() {
                stardew_panel(ui, |ui| {
                    pixel_bold_label(ui, &format!("按键 [{cap}] 占用详情"), 15.0, INK_PRIMARY);
                    ui.add_space(6.0);
                    if let Some(entries) = self.keybind_map.get(&cap) {
                        for e in entries {
                            let (tag, bg, fg) = match e.kind {
                                KeybindOwnerKind::System => ("系统", HONEY_SOFT, WOOD_DARK),
                                KeybindOwnerKind::Vanilla => ("原版", PARCHMENT_DIM, INK_PRIMARY),
                                KeybindOwnerKind::Mod => ("Mod", JUNIMO_SOFT, JUNIMO_LO),
                            };
                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    pixel_badge(ui, tag, bg, fg);
                                    pixel_bold_label(ui, &e.owner, 13.5, INK_PRIMARY);
                                    ui.label(RichText::new(format!("{}  (配置值: {})", e.action, e.key)).size(12.5).color(INK_MUTED));
                                });
                            });
                            ui.add_space(4.0);
                        }
                    } else {
                        ui.label(RichText::new(i18n::localize_str("该按键当前未被任何系统或 Mod 占用，可放心分配。").as_ref()).size(12.5).color(JUNIMO_GREEN));
                    }
                });
            }
        });
    }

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

    /// Visual Conflict Resolution Gallery Modal: side-by-side portrait/building preview to choose winner!
    fn render_conflict_gallery_modal(&mut self, ctx: &egui::Context) {
        let Some(idx) = self.conflict_gallery_idx else { return };
        let Some(c) = self.conflicts.get(idx).cloned() else {
            self.conflict_gallery_idx = None;
            return;
        };

        let mut close = stardew_modal_backdrop(ctx, "cg_dim", 185);
        let mut disable_name: Option<String> = None;
        let mut next_idx: Option<usize> = None;

        egui::Area::new(egui::Id::new("visual_conflict_gallery_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(720.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        pixel_badge(ui, &format!("冲突 {}/{}", idx + 1, self.conflicts.len()), BERRY_WARN, Color32::WHITE);
                        pixel_bold_label(ui, &format!("冲突目标：{}", c.target), 16.5, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                close = true;
                            }
                            if idx + 1 < self.conflicts.len() && pixel_chip_button(ui, "下一组 ▸", PixelBtnStyle::Gold).clicked() {
                                next_idx = Some(idx + 1);
                            }
                        });
                    });
                    ui.add_space(10.0);

                    let half_w = (ui.available_width() - 8.0) * 0.5;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        // Side A
                        metro_tile(ui, half_w, 290.0, CREAM_CARD, Some(JUNIMO_GREEN), |ui| {
                            pixel_bold_label(ui, &format!("方案 A：{}", truncate_ellipsis(&c.mod_a, 18)), 14.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            if self.conflict_gallery_a_textures.is_empty() {
                                ui.label(RichText::new(i18n::localize_str("（该 Mod 无可预览立绘/贴图，请按名称选择）").as_ref()).size(12.0).color(INK_MUTED));
                            } else {
                                ui.horizontal_wrapped(|ui| {
                                    for (lbl, tex) in &self.conflict_gallery_a_textures {
                                        ui.vertical(|ui| {
                                            ui.image((tex.id(), Vec2::new(88.0, 88.0)));
                                            ui.label(RichText::new(truncate_ellipsis(lbl, 10)).size(10.5).color(INK_MUTED));
                                        });
                                    }
                                });
                            }
                            ui.add_space(8.0);
                            if pixel_button(ui, "保留 A（停用 B）", PixelBtnStyle::Green).clicked() {
                                disable_name = Some(c.mod_b.clone());
                            }
                        });

                        // Side B
                        metro_tile(ui, half_w, 290.0, CREAM_CARD, Some(HONEY_GOLD), |ui| {
                            pixel_bold_label(ui, &format!("方案 B：{}", truncate_ellipsis(&c.mod_b, 18)), 14.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            if self.conflict_gallery_b_textures.is_empty() {
                                ui.label(RichText::new(i18n::localize_str("（该 Mod 无可预览立绘/贴图，请按名称选择）").as_ref()).size(12.0).color(INK_MUTED));
                            } else {
                                ui.horizontal_wrapped(|ui| {
                                    for (lbl, tex) in &self.conflict_gallery_b_textures {
                                        ui.vertical(|ui| {
                                            ui.image((tex.id(), Vec2::new(88.0, 88.0)));
                                            ui.label(RichText::new(truncate_ellipsis(lbl, 10)).size(10.5).color(INK_MUTED));
                                        });
                                    }
                                });
                            }
                            ui.add_space(8.0);
                            if pixel_button(ui, "保留 B（停用 A）", PixelBtnStyle::Gold).clicked() {
                                disable_name = Some(c.mod_a.clone());
                            }
                        });
                    });
                });
            });

        if close {
            self.conflict_gallery_idx = None;
            self.conflict_gallery_a_textures.clear();
            self.conflict_gallery_b_textures.clear();
        } else if let Some(ni) = next_idx {
            self.open_conflict_gallery(ni, ctx);
        }
        if let Some(dn) = disable_name {
            if let Ok(msg) = self.disable_in_active_profile_by_name(&dn) {
                self.set_status(msg, false);
            }
            self.conflict_gallery_idx = None;
            self.conflict_gallery_a_textures.clear();
            self.conflict_gallery_b_textures.clear();
        }
    }

    fn render_skin_preview_modal(&mut self, ctx: &egui::Context) {
        let Some(title) = self.skin_preview_title.clone() else {
            return;
        };
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
        egui::Area::new(egui::Id::new("skin_preview_backdrop"))
            .order(egui::Order::Foreground)
            .fixed_pos(egui::Pos2::ZERO)
            .show(ctx, |ui| {
                let screen = ctx.screen_rect();
                let resp = ui.allocate_rect(screen, egui::Sense::click());
                ui.painter().rect_filled(screen, 0.0, Color32::from_black_alpha(150));
                if resp.clicked() {
                    close = true;
                }
            });
        egui::Window::new(format!("皮肤预览 · {title}"))
            .collapsible(false)
            .resizable(true)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(640.0)
            .max_height(520.0)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    pixel_bold_label(ui, &format!("{title}（共 {} 张贴图）", self.skin_preview_textures.len()), 15.0, INK_PRIMARY);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                            close = true;
                        }
                    });
                });
                ui.add_space(6.0);
                if self.skin_preview_textures.is_empty() {
                    ui.label(RichText::new(crate::i18n::localize_str("该 Mod 中未找到可解码的 PNG/XNB 贴图。").as_ref()).color(INK_MUTED));
                } else {
                    egui::ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(10.0, 10.0);
                            for (label, target, tex) in &self.skin_preview_textures {
                                stardew_panel(ui, |ui| {
                                    ui.set_max_width(180.0);
                                    let sz = tex.size_vec2();
                                    let scale = (160.0 / sz.x.max(1.0)).min(160.0 / sz.y.max(1.0)).min(2.0);
                                    ui.image(egui::load::SizedTexture::new(tex.id(), sz * scale));
                                    ui.label(RichText::new(crate::theme::truncate_ellipsis(label, 24)).size(11.5).color(INK_PRIMARY));
                                    if !target.is_empty() {
                                        ui.label(RichText::new(crate::theme::truncate_ellipsis(target, 24)).size(10.5).color(INK_MUTED));
                                    }
                                });
                            }
                        });
                    });
                }
            });
        if close {
            self.skin_preview_title = None;
            self.skin_preview_textures.clear();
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

    fn render_config_bridge_conflict_modal(&mut self, ctx: &egui::Context) {
        let mut choice: Option<ConfigBridgeMode> = None;
        let mut snooze = false;
        let menu_present = !self.config_bridge_conflict.is_empty();
        let game_running = self.smapi_proc.is_some();

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            snooze = true;
        }
        egui::Window::new(i18n::localize_str("选择祝尼魔设置中心的工作方式").as_ref())
            .collapsible(false)
            .resizable(false)
            .default_width(580.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(i18n::localize_str("祝尼魔设置中心让你在 JunimoBox 里读写其他 Mod 的设置。请选择它和游戏内设置菜单的配合方式，之后可在「系统设置 › 伴生 MOD」里随时更改：").as_ref())
                        .size(13.0)
                        .color(INK_PRIMARY),
                );
                if menu_present {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(i18n::localize_str("当前方案已启用独立设置菜单。").as_ref())
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                }
                ui.add_space(10.0);

                if pixel_button(ui, "1. 同步模式（推荐）", PixelBtnStyle::Green).clicked() {
                    choice = Some(ConfigBridgeMode::Sync);
                }
                ui.label(
                    RichText::new(if menu_present {
                        "游戏内照常用已装的设置菜单；伴生 MOD 用自己的身份复制一份，JunimoBox 里也能读写同样的设置。"
                    } else {
                        "自动下载安装独立设置菜单，游戏内照常用它；伴生 MOD 用自己的身份复制一份，JunimoBox 里也能读写同样的设置。"
                    })
                    .size(12.0)
                    .color(INK_MUTED),
                );
                ui.add_space(8.0);

                if pixel_button(ui, "2. 独立模式", PixelBtnStyle::Wood).clicked() {
                    choice = Some(ConfigBridgeMode::Standalone);
                }
                ui.label(
                    RichText::new(i18n::localize_str("不装独立设置菜单，由伴生 MOD 直接接收其他 Mod 的设置，只在 JunimoBox 里调整。把设置菜单设为「必需前置」的 Mod 仍需要同步模式。").as_ref())
                        .size(12.0)
                        .color(INK_MUTED),
                );
                ui.add_space(8.0);

                if pixel_button(ui, "3. 关闭祝尼魔设置中心", PixelBtnStyle::Parchment).clicked() {
                    choice = Some(ConfigBridgeMode::Off);
                }
                ui.label(
                    RichText::new(i18n::localize_str("JunimoBox 不再读写其他 Mod 的设置。").as_ref())
                        .size(12.0)
                        .color(INK_MUTED),
                );

                if game_running {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(i18n::localize_str("游戏正在运行：所选方式会在下次启动游戏时生效。").as_ref())
                            .size(12.0)
                            .color(BERRY_WARN),
                    );
                }
                ui.add_space(10.0);
                ui.separator();
                if pixel_chip_button(ui, "稍后再说", PixelBtnStyle::Parchment).clicked() {
                    snooze = true;
                }
            });

        if let Some(mode) = choice {
            self.apply_config_bridge_choice(mode);
        } else if snooze {
            self.config_bridge_dialog_snoozed = true;
        }
    }

    fn render_web_log_parser_modal(&mut self, ctx: &egui::Context) {
        let mut open = self.show_web_log_modal;
        let mut trigger_fetch = false;
        let mut pending_fix: Option<AutoFix> = None;

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.show_web_log_modal = false;
            return;
        }
        egui::Window::new(i18n::localize_str("SMAPI 网页日志解析器 · smapi.io/log").as_ref())
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(680.0)
            .default_height(480.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(i18n::localize_str("粘贴任意 smapi.io/log/<id> 分享链接或日志 ID，即可在本地可视化评分、解析所有已加载/跳过 Mod 与报错并一键修复。").as_ref())
                        .size(12.5)
                        .color(INK_MUTED),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.web_log_url_input)
                            .desired_width(470.0)
                            .hint_text("https://smapi.io/log/xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        trigger_fetch = true;
                    }
                    let busy = self.web_log_rx.is_some();
                    let clicked = pixel_button(
                        ui,
                        if busy { "解析中" } else { "开始解析" },
                        PixelBtnStyle::Green,
                    )
                    .clicked();
                    if busy {
                        junimo_spinner(ui, 22.0);
                    }
                    if clicked && !busy {
                        trigger_fetch = true;
                    }
                });

                if let Some(err) = &self.web_log_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("解析失败：{err}")).size(12.5).color(BERRY_WARN));
                }

                if let Some(res) = self.web_log_result.clone() {
                    ui.add_space(8.0);
                    let score_col = if res.summary.health_score >= 85 {
                        JUNIMO_GREEN
                    } else if res.summary.health_score >= 60 {
                        HONEY_GOLD
                    } else {
                        BERRY_WARN
                    };
                    stardew_card(ui, CREAM_CARD, score_col, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            pixel_bold_label(ui, &format!("健康评分：{} 分", res.summary.health_score), 16.0, score_col);
                            pixel_badge(ui, &format!("已加载 {} Mod", res.summary.active_count), JUNIMO_SOFT, JUNIMO_LO);
                            pixel_badge(ui, &format!("异常/跳过 {} 项", res.summary.error_or_skipped_count), BERRY_SOFT, BERRY_LO);
                            pixel_badge(ui, &format!("共 {} 行", res.total_lines), PARCHMENT_BG, INK_MUTED);
                        });
                        ui.label(RichText::new(&res.summary.headline).size(12.5).color(INK_PRIMARY));
                    });

                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        if res.alerts.is_empty() {
                            ui.label(RichText::new(i18n::localize_str("未发现需要处理的报错或警告！").as_ref()).size(13.0).color(JUNIMO_GREEN));
                        } else {
                            for alert in &res.alerts {
                                let border = match alert.severity {
                                    AlertSeverity::Error => BERRY_WARN,
                                    AlertSeverity::Warning => HONEY_GOLD,
                                    AlertSeverity::Info => WOOD_BORDER,
                                };
                                stardew_card(ui, CREAM_CARD, border, |ui| {
                                    ui.horizontal(|ui| {
                                        pixel_bold_label(ui, &alert.title, 13.0, INK_PRIMARY);
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if alert.fix != AutoFix::None
                                                && pixel_chip_button(ui, "一键修复", PixelBtnStyle::Gold).clicked() {
                                                    pending_fix = Some(alert.fix.clone());
                                                }
                                        });
                                    });
                                    ui.label(RichText::new(&alert.suggestion).size(11.5).color(INK_MUTED));
                                });
                                ui.add_space(4.0);
                            }
                        }
                    });
                }
            });

        self.show_web_log_modal = open;
        if trigger_fetch && !self.web_log_url_input.trim().is_empty() {
            self.web_log_error = None;
            self.web_log_rx = Some(spawn_fetch_smapi_web_log(self.web_log_url_input.clone()));
        }
        if let Some(fix) = pending_fix {
            let idx = self.smart_alerts.len();
            self.smart_alerts.push(SmartAlert {
                severity: AlertSeverity::Warning,
                mod_name: String::new(),
                title: "来自 SMAPI 网页日志的一键修复".into(),
                suggestion: String::new(),
                fix,
                resolved: false,
                raw: String::new(),
            });
            self.apply_autofix(idx);
        }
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

    fn render_i18n_audit_subview(&mut self, ui: &mut egui::Ui) {
        let scanning = self.i18n_audit_rx.is_some();
        stardew_panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(ui, "Mod 多语言完整度与占位符校验器", 15.0, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let btn_lbl = if scanning { "扫描中…" } else { "重新扫描所有 Mod 多语言" };
                    if pixel_button(ui, btn_lbl, PixelBtnStyle::Gold).clicked() && !scanning {
                        self.start_i18n_audit_scan();
                    }
                });
            });
            ui.label(
                RichText::new(i18n::localize_str("自动对比每个 Mod 的 i18n/default.json 与 zh.json / zh-CN.json，精准定位漏译词条、过期词条、损坏的 {{变量}} 占位符与 JSON 语法错误。").as_ref())
                    .size(12.0)
                    .color(INK_MUTED),
            );
        });
        ui.add_space(8.0);

        if scanning {
            stardew_panel(ui, |ui| {
                ui.label(RichText::new(i18n::localize_str("正在后台扫描所有 Mod 的多语言文件…").as_ref()).size(13.0).color(INK_MUTED));
            });
            return;
        }

        if self.i18n_audit_reports.is_empty() {
            stardew_panel(ui, |ui| {
                ui.label(RichText::new(i18n::localize_str("当前 Mod 库中未发现包含 i18n/default.json 的 Mod。").as_ref()).size(13.0).color(INK_MUTED));
            });
            return;
        }

        egui::ScrollArea::vertical().id_salt("i18n_audit_scroll").show(ui, |ui| {
            for rep in &self.i18n_audit_reports {
                let pct = rep.coverage_pct();
                let col = if rep.syntax_error.is_some() || !rep.broken_token_keys.is_empty() {
                    BERRY_WARN
                } else if pct >= 99.9 {
                    JUNIMO_GREEN
                } else if pct >= 60.0 {
                    HONEY_GOLD
                } else {
                    BERRY_WARN
                };
                stardew_card(ui, CREAM_CARD, col, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_bold_label(ui, &rep.mod_name, 13.5, INK_PRIMARY);
                        pixel_badge(ui, &rep.target_file, PARCHMENT_BG, INK_MUTED);
                        pixel_badge(
                            ui,
                            &format!("{}/{} ({:.0}%)", rep.translated_keys, rep.total_default_keys, pct),
                            if pct >= 99.9 { JUNIMO_SOFT } else { HONEY_SOFT },
                            if pct >= 99.9 { JUNIMO_GREEN } else { WOOD_DARK },
                        );
                        if !rep.missing_keys.is_empty() {
                            pixel_badge(ui, &format!("缺 {} 词条", rep.missing_keys.len()), BERRY_SOFT, BERRY_LO);
                        }
                        if !rep.broken_token_keys.is_empty() {
                            pixel_badge(ui, &format!("占位符异常 {} 处", rep.broken_token_keys.len()), BERRY_WARN, Color32::WHITE);
                        }
                        if !rep.extra_keys.is_empty() {
                            pixel_badge(ui, &format!("冗余 {} 词条", rep.extra_keys.len()), PARCHMENT_DIM, INK_MUTED);
                        }
                    });
                    if let Some(err) = &rep.syntax_error {
                        ui.label(RichText::new(format!("语法异常：{err}")).size(11.5).color(BERRY_WARN));
                    }
                    if !rep.broken_token_keys.is_empty() {
                        let sample: Vec<&str> = rep.broken_token_keys.iter().take(6).map(|s| s.as_str()).collect();
                        ui.label(
                            RichText::new(format!("{{token}} 不一致词条：{}", sample.join(", ")))
                                .size(11.5)
                                .color(BERRY_WARN),
                        );
                    }
                    if !rep.missing_keys.is_empty() {
                        let sample: Vec<&str> = rep.missing_keys.iter().take(6).map(|s| s.as_str()).collect();
                        ui.label(
                            RichText::new(format!("缺失示例：{}", sample.join(", ")))
                                .size(11.5)
                                .color(INK_MUTED),
                        );
                    }
                });
                ui.add_space(5.0);
            }
        });
    }

    fn render_farm_planner_subview(&mut self, ui: &mut egui::Ui) {
        let (crops, watered, sprinklers, buildings) = self.farm_planner.stats();
        stardew_panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(ui, "画笔工具：", 13.5, INK_PRIMARY);
                for tool in PlannerTool::all() {
                    let st = if self.planner_tool == *tool { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment };
                    if pixel_chip_button(ui, tool.label_cn(), st).clicked() {
                        self.planner_tool = *tool;
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                pixel_checkbox(ui, &mut self.farm_planner.show_sprinkler_overlay, "显示洒水器灌溉区");
                pixel_checkbox(ui, &mut self.farm_planner.show_scarecrow_overlay, "显示稻草人防护区");
                pixel_checkbox(ui, &mut self.farm_planner.show_junimo_overlay, "显示祝尼魔收获区");
                ui.separator();
                pixel_badge(ui, &format!("农田 {crops}（已灌溉 {watered}）"), JUNIMO_SOFT, JUNIMO_LO);
                pixel_badge(ui, &format!("洒水器 {sprinklers} · 建筑 {buildings}"), HONEY_SOFT, WOOD_DARK);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_chip_button(ui, "导出蓝图 PNG", PixelBtnStyle::Gold).clicked() {
                        if let Some(save_to) = rfd::FileDialog::new()
                            .set_file_name("JunimoBox-Farm-Blueprint.png")
                            .add_filter(crate::i18n::localize_str("PNG 图片").as_ref(), &["png"])
                            .save_file()
                        {
                            match self.farm_planner.export_blueprint_png(&save_to) {
                                Ok(()) => self.set_status(format!("已导出农场布局蓝图：{}", save_to.display()), false),
                                Err(e) => self.set_status(e, true),
                            }
                        }
                    }
                    if pixel_chip_button(ui, "从当前存档导入", PixelBtnStyle::Parchment).clicked() {
                        if let Some((root, folder)) = self.timelapse_selected_save.clone() {
                            match parse_farm_layout_from_xml(&root, &folder) {
                                Ok(snap) => {
                                    self.farm_planner.import_from_snapshot(&snap);
                                    self.set_status("已从当前存档导入建筑与农田坐标到布局工坊", false);
                                }
                                Err(e) => self.set_status(e, true),
                            }
                        }
                    }
                    if pixel_chip_button(ui, "清空画布", PixelBtnStyle::Red).clicked() {
                        self.farm_planner.clear();
                    }
                });
            });
        });
        ui.add_space(6.0);

        // Interactive 42x26 Farm Grid Canvas
        egui::ScrollArea::both().id_salt("farm_planner_canvas_scroll").show(ui, |ui| {
            let cell_sz = 18.0_f32;
            let total_size = Vec2::new(PLANNER_W as f32 * cell_sz, PLANNER_H as f32 * cell_sz);
            let (rect, resp) = ui.allocate_exact_size(total_size, egui::Sense::click_and_drag());
            let painter = ui.painter_at(rect);

            if (resp.clicked() || resp.dragged()) && resp.interact_pointer_pos().is_some() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let gx = ((pos.x - rect.min.x) / cell_sz).floor() as isize;
                    let gy = ((pos.y - rect.min.y) / cell_sz).floor() as isize;
                    if gx >= 0 && gy >= 0 && (gx as usize) < PLANNER_W && (gy as usize) < PLANNER_H {
                        let tool = if ui.input(|i| i.pointer.secondary_down()) {
                            PlannerTool::Eraser
                        } else {
                            self.planner_tool
                        };
                        self.farm_planner.set(gx as usize, gy as usize, tool);
                    }
                }
            }

            for y in 0..PLANNER_H {
                for x in 0..PLANNER_W {
                    let cell_rect = egui::Rect::from_min_size(
                        rect.min + Vec2::new(x as f32 * cell_sz, y as f32 * cell_sz),
                        Vec2::splat(cell_sz),
                    );
                    let cell = self.farm_planner.get(x, y);
                    let mut c = cell.rgba();
                    if cell == PlannerTool::Eraser {
                        if self.farm_planner.show_sprinkler_overlay && self.farm_planner.is_watered(x, y) {
                            c = [104, 178, 188, 255];
                        } else if self.farm_planner.show_junimo_overlay && self.farm_planner.is_in_junimo_range(x, y) {
                            c = [110, 192, 118, 255];
                        } else if self.farm_planner.show_scarecrow_overlay && self.farm_planner.is_protected_by_scarecrow(x, y) {
                            c = [152, 188, 102, 255];
                        }
                    }
                    let fill = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
                    painter.rect_filled(cell_rect, 0.0, fill);
                    painter.rect_stroke(
                        cell_rect,
                        0.0,
                        Stroke::new(0.5_f32, Color32::from_rgba_unmultiplied(40, 28, 16, 55)),
                        egui::StrokeKind::Inside,
                    );
                    let tag = cell.short_tag();
                    if !tag.is_empty() {
                        painter.text(
                            cell_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            tag,
                            egui::FontId::proportional(10.0),
                            Color32::WHITE,
                        );
                    }
                }
            }
        });
    }
}


fn strip_md_block_prefix(line: &str) -> (&'static str, &str) {
    let t = line.trim();
    if let Some(rest) = t.strip_prefix("#### ") {
        return ("h4", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("### ") {
        return ("h3", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("## ") {
        return ("h2", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("# ") {
        return ("h1", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("> ") {
        return ("quote", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("• ")) {
        return ("bullet", rest.trim());
    }
    if let Some(dot_idx) = t.find(". ") {
        if dot_idx > 0 && dot_idx <= 3 && t[..dot_idx].chars().all(|c| c.is_ascii_digit()) {
            return ("num", t[dot_idx + 2..].trim());
        }
    }
    ("p", t)
}

fn is_md_divider(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 3 && (t.chars().all(|c| c == '-') || t.chars().all(|c| c == '*') || t.chars().all(|c| c == '_'))
}

fn extract_markdown_translatable_lines(md: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_code = false;
    for raw in md.lines() {
        let t = raw.trim();
        if t.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || t.is_empty() || is_md_divider(t) {
            continue;
        }
        let (_, clean) = strip_md_block_prefix(t);
        if !clean.is_empty() {
            out.push(clean.to_string());
        }
    }
    out
}

fn build_inline_rich_job(text: &str, base_size: f32, base_color: Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut i = 0usize;
    let mut buf = String::new();

    let flush = |job: &mut egui::text::LayoutJob, buf: &mut String, fmt: egui::TextFormat| {
        if !buf.is_empty() {
            job.append(buf, 0.0, fmt);
            buf.clear();
        }
    };

    let base_fmt = || egui::TextFormat {
        font_id: egui::FontId::new(base_size, egui::FontFamily::Proportional),
        color: base_color,
        ..Default::default()
    };

    while i < n {
        // Inline code: `...`
        if chars[i] == '`' {
            if let Some(end) = (i + 1..n).find(|&j| chars[j] == '`') {
                flush(&mut job, &mut buf, base_fmt());
                let code: String = chars[i + 1..end].iter().collect();
                job.append(
                    &format!(" {code} "),
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::new((base_size - 1.0).max(10.5), egui::FontFamily::Monospace),
                        color: WOOD_DARK,
                        background: PARCHMENT_DIM,
                        ..Default::default()
                    },
                );
                i = end + 1;
                continue;
            }
        }
        // Bold: **...**
        if i + 1 < n && chars[i] == '*' && chars[i + 1] == '*' {
            if let Some(end) = (i + 2..n.saturating_sub(1)).find(|&j| chars[j] == '*' && chars[j + 1] == '*') {
                flush(&mut job, &mut buf, base_fmt());
                let bold_txt: String = chars[i + 2..end].iter().collect();
                job.append(
                    &bold_txt,
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::new(base_size + 0.5, egui::FontFamily::Proportional),
                        color: WOOD_DARK,
                        ..Default::default()
                    },
                );
                i = end + 2;
                continue;
            }
        }
        // Italic: *...*
        if chars[i] == '*' {
            if let Some(end) = (i + 1..n).find(|&j| chars[j] == '*') {
                flush(&mut job, &mut buf, base_fmt());
                let it_txt: String = chars[i + 1..end].iter().collect();
                job.append(
                    &it_txt,
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::new(base_size, egui::FontFamily::Proportional),
                        color: INK_MUTED,
                        italics: true,
                        ..Default::default()
                    },
                );
                i = end + 1;
                continue;
            }
        }
        // Markdown link: [label](url) -> render clean underlined label
        if chars[i] == '[' {
            if let Some(close_br) = (i + 1..n).find(|&j| chars[j] == ']') {
                if close_br + 1 < n && chars[close_br + 1] == '(' {
                    if let Some(close_p) = (close_br + 2..n).find(|&j| chars[j] == ')') {
                        flush(&mut job, &mut buf, base_fmt());
                        let lbl: String = chars[i + 1..close_br].iter().collect();
                        job.append(
                            &lbl,
                            0.0,
                            egui::TextFormat {
                                font_id: egui::FontId::new(base_size, egui::FontFamily::Proportional),
                                color: JUNIMO_LO,
                                underline: egui::Stroke::new(1.0_f32, JUNIMO_LO),
                                ..Default::default()
                            },
                        );
                        i = close_p + 1;
                        continue;
                    }
                }
            }
        }
        buf.push(chars[i]);
        i += 1;
    }
    flush(&mut job, &mut buf, base_fmt());
    job
}

fn render_markdown_rich_text(
    ui: &mut egui::Ui,
    md: &str,
    translator: &mut TranslateManager,
    translate_enabled: bool,
) {
    let mut in_code = false;
    let mut code_buf: Vec<String> = Vec::new();
    let mut num_idx = 0usize;

    for raw in md.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with("```") {
            if in_code {
                if !code_buf.is_empty() {
                    let block = code_buf.join("\n");
                    egui::Frame::new()
                        .fill(PARCHMENT_DIM)
                        .stroke(egui::Stroke::new(1.0_f32, WOOD_BORDER))
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(block)
                                    .font(egui::FontId::new(11.5, egui::FontFamily::Monospace))
                                    .color(WOOD_DARK),
                            );
                        });
                    ui.add_space(4.0);
                    code_buf.clear();
                }
                in_code = false;
            } else {
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_buf.push(raw.to_string());
            continue;
        }
        if trimmed.is_empty() {
            num_idx = 0;
            ui.add_space(4.0);
            continue;
        }
        if is_md_divider(trimmed) {
            ui.add_space(4.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, WOOD_BORDER.gamma_multiply(0.45));
            ui.add_space(4.0);
            continue;
        }

        let (kind, clean) = strip_md_block_prefix(trimmed);
        let display = translator.get_or_request(clean, translate_enabled).to_string();

        match kind {
            "h1" => {
                num_idx = 0;
                ui.add_space(6.0);
                pixel_bold_label(ui, &display, 16.5, INK_PRIMARY);
                ui.add_space(2.0);
            }
            "h2" => {
                num_idx = 0;
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let (bar, _) = ui.allocate_exact_size(Vec2::new(4.0, 16.0), egui::Sense::hover());
                    ui.painter().rect_filled(bar, 1.0, JUNIMO_GREEN);
                    pixel_bold_label(ui, &display, 14.5, WOOD_DARK);
                });
                ui.add_space(2.0);
            }
            "h3" | "h4" => {
                num_idx = 0;
                ui.add_space(5.0);
                pixel_bold_label(ui, &display, 13.5, JUNIMO_LO);
                ui.add_space(1.0);
            }
            "quote" => {
                num_idx = 0;
                ui.horizontal(|ui| {
                    let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 16.0), egui::Sense::hover());
                    ui.painter().rect_filled(bar, 0.0, GOLD_COIN);
                    ui.label(build_inline_rich_job(&display, 12.0, INK_MUTED));
                });
            }
            "bullet" => {
                num_idx = 0;
                ui.horizontal_top(|ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new("▸").size(12.0).color(JUNIMO_GREEN));
                    ui.label(build_inline_rich_job(&display, 12.5, INK_PRIMARY));
                });
            }
            "num" => {
                num_idx += 1;
                ui.horizontal_top(|ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("{num_idx}.")).size(12.0).strong().color(WOOD_DARK));
                    ui.label(build_inline_rich_job(&display, 12.5, INK_PRIMARY));
                });
            }
            _ => {
                num_idx = 0;
                ui.label(build_inline_rich_job(&display, 12.5, INK_PRIMARY));
            }
        }
    }
}
