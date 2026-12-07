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
use crate::config::{AppConfig, BackupTier, ConfigBridgeMode, GameKind};
use crate::cp_preview::{load_cp_skin_previews, mod_has_previewable_skins};
use crate::diagnostics::{all_preset_bug_solutions, export_full_error_report, match_bug_solution, BugFixAction, BugSolution};
use crate::macos_menu::{drain_menu_actions, install_native_macos_menu, switch_to_english_ime, MenuAction};
use crate::companion::{
    companion_cache_dir, compute_derived, ensure_companion_in_profile, inspect_companion_status,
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
    export_timelapse_media, frame_existing_screenshot, list_timelapse_frames,
    parse_farm_layout_from_xml, render_farm_snapshot_png, timelapse_dir_for_save,
};
use crate::perf::{spawn_perf_sample, PerfHistory, PerfSample};
use crate::self_update::apply_overwrite_update;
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
use crate::p2p::{
    compute_mod_diff, decode_peer_code, start_p2p_session, NatType, P2pEvent, P2pRole,
    P2pTunnelHandle, PeerModSummary,
};
use crate::app_log;
use crate::profiler_debug::{
    ensure_debug_mode_injected, ensure_profiler_injected, estimate_mod_load_weights, ModProfilerData,
};
use crate::pixel_icons::{draw_pixel_farmer, draw_pixel_icon, PixelIcon};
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
use crate::vfs::{sync_vfs_overwrite_on_exit, VfsSummary};
use crate::theme::{
    draw_pixel_junimo, metro_tile, page_header_banner, paint_desk_pattern, paint_sidebar_wood_grain,
    pixel_badge, pixel_bold_label, pixel_button, pixel_button_sized, pixel_chip_button,
    pixel_kpi_card, pixel_perf_bars, pixel_pie_chart, pixel_progress_bar, format_gold_compact, pixel_search_box, truncate_ellipsis,
    show_pixel_toast, sidebar_calendar_hud, sidebar_garden_strip, sidebar_pixel_tab_with_icon, stardew_card, stardew_gold_coin_bar,
    stardew_hero_button, stardew_mod_card, stardew_panel, stardew_stage_flowchart, toggle_switch, PixelBtnStyle, BERRY_SOFT, BERRY_WARN,
    DESK_BG, GOLD_COIN as HONEY_GOLD, HONEY_SOFT, INK_MUTED, INK_PRIMARY, JUNIMO_GREEN,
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
use crate::wiki::{WikiBlock, WikiInline, WikiLang, WikiManager};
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

const JUNIMOBOX_NEXUS_MOD_URL: &str = "https://www.nexusmods.com/stardewvalley/mods/56529";

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveView {
    Home,
    Dashboard,
    Mods,
    Presets,
    P2p,
    Backup,
    Editor,
    Checkup,
    Studio,
    Keybinds,
    Wiki,
    Guide,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FilterTab {
    All,
    Enabled,
    Disabled,
    Issues,
    Updatable,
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
    show_terminal_drawer: bool,
    important_modal: Option<(String, String, bool)>,
    pending_nxm_after_key: Option<String>,
    expanded_chain_dir: Option<String>,
    confirm_delete: Option<String>,
    status_msg: Option<(String, bool)>,
    toast_expires_at: Option<Instant>,

    // Home Bento visibility customization
    home_show_smapi: bool,
    home_show_mods: bool,
    home_show_backup: bool,
    home_show_p2p: bool,

    // Onboarding (mandatory unless importing backup)
    show_onboarding: bool,
    onboarding_step: usize,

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

    // Embedded SMAPI dual-instance terminal & diagnostics
    smapi_proc: Option<SmapiProcess>,
    smapi_proc_second: Option<SmapiProcess>,
    pending_second_launch_at: Option<(Instant, PathBuf, PathBuf)>,
    runtime_status: RuntimeModStatus,
    show_active_mod_list: bool,
    console_logs: Vec<LogLine>,
    smart_alerts: Vec<SmartAlert>,
    only_problem_alerts: bool,
    auto_scroll: bool,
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
    show_link_import_bar: bool,
    link_import_input: String,
    last_nxm_poll: Instant,
    thumb_mgr: ThumbManager,
    thumb_textures: HashMap<u64, egui::TextureHandle>,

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

    // Guided P2P Co-op
    p2p_role: Option<P2pRole>,
    p2p_handle: Option<P2pTunnelHandle>,
    p2p_my_code: String,
    p2p_nat_label: String,
    p2p_nat_hard: bool,
    p2p_peer_input: String,
    p2p_status: String,
    p2p_connected_hint: Option<String>,

    // Live Embedded GMCM Controller
    gmcm_mods: Vec<GmcmModSchema>,
    gmcm_selected_mod_id: Option<String>,
    gmcm_rx: Option<Receiver<Result<Vec<GmcmModSchema>, String>>>,
    gmcm_last_poll: Instant,
    gmcm_connected: bool,

    // Unified Mod Settings Modal (GMCM live OR config.json fallback) inside MOD Library
    mod_settings_dir: Option<String>,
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

    // File-Level Virtual File Tree (VFS Beta)
    last_vfs_summary: Option<VfsSummary>,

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
    dashboard_always_on_top: bool,
    live_god_time_of_day: i32,
    live_god_qi_gems: i64,
    live_god_weather_tomorrow: String,
    live_god_freeze_time: bool,
    live_god_synced_once: bool,
    show_bug_solutions_modal: bool,
    bug_solution_search: String,
    mods_sub_tab: usize,
    nxm_pending_queue: VecDeque<String>,
    external_import_modal: Option<ExternalImportDialog>,
    // Translation drawer
    show_unmatched_tr_drawer: bool,
    // P2P UDP mutual-consent mod sync & transfer state
    p2p_incoming_sync_req: Option<Vec<String>>,
    p2p_transfer_progress: Option<(String, f32, bool)>,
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
    // Multi-protocol Cloud Sync
    cloud_sync_rx: Option<Receiver<Result<String, String>>>,
    cloud_sync_status: String,
    // Freeze Mode (0% CPU) & Timed AFK Mode
    game_frozen: bool,
    freeze_started_at: Option<Instant>,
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
        let installed_themes = list_all_themes();
        // Default opening theme is ALWAYS Stardew Native unless user explicitly saved a custom native token theme.
        if config.active_theme_id.is_empty() {
            config.active_theme_id = DEFAULT_THEME_ID.to_string();
        }
        let active_theme_meta = find_theme(&config.active_theme_id);
        if active_theme_meta.manifest.engine == ThemeEngine::NativeEgui {
            crate::theme::apply_native_theme_tokens(&cc.egui_ctx, active_theme_meta.manifest.native_tokens.as_ref());
        }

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
            show_terminal_drawer: false,
            important_modal: None,
            pending_nxm_after_key: None,
            expanded_chain_dir: None,
            confirm_delete: None,
            status_msg: None,
            toast_expires_at: None,
            home_show_smapi: true,
            home_show_mods: true,
            home_show_backup: true,
            home_show_p2p: true,
            show_onboarding,
            onboarding_step: 0,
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
            smapi_proc: None,
            smapi_proc_second: None,
            pending_second_launch_at: None,
            runtime_status: RuntimeModStatus::default(),
            show_active_mod_list: true,
            console_logs: Vec::new(),
            smart_alerts: Vec::new(),
            only_problem_alerts: false,
            auto_scroll: true,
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
            show_link_import_bar: false,
            link_import_input: String::new(),
            last_nxm_poll: Instant::now() - Duration::from_secs(5),
            thumb_mgr: ThumbManager::new(),
            thumb_textures: HashMap::new(),
            skin_preview_title: None,
            skin_preview_textures: Vec::new(),
            preset_store: PresetStore::load(),
            preset_selected_dirs: HashSet::new(),
            new_preset_name: String::new(),
            new_preset_desc: String::new(),
            preset_import_code: String::new(),
            last_exported_preset_code: String::new(),
            preset_missing_mods: Vec::new(),
            p2p_role: None,
            p2p_handle: None,
            p2p_my_code: String::new(),
            p2p_nat_label: String::new(),
            p2p_nat_hard: false,
            p2p_peer_input: String::new(),
            p2p_status: String::new(),
            p2p_connected_hint: None,
            gmcm_mods: Vec::new(),
            gmcm_selected_mod_id: None,
            gmcm_rx: None,
            gmcm_last_poll: Instant::now() - Duration::from_secs(5),
            gmcm_connected: false,
            mod_settings_dir: None,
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
            wiki: WikiManager::new(initial_wiki_lang),
            installed_themes,
            theme_bridge: None,
            bridge_last_sync: Instant::now() - Duration::from_secs(5),
            shortlink_rx: None,
            last_shortlink: None,
            last_vfs_summary: None,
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
            dashboard_always_on_top: false,
            live_god_time_of_day: 900,
            live_god_qi_gems: 0,
            live_god_weather_tomorrow: "Sun".to_string(),
            live_god_freeze_time: false,
            live_god_synced_once: false,
            show_bug_solutions_modal: false,
            bug_solution_search: String::new(),
            mods_sub_tab: 0,
            nxm_pending_queue: VecDeque::new(),
            external_import_modal: None,
            show_unmatched_tr_drawer: false,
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
            cloud_sync_rx: None,
            cloud_sync_status: String::new(),
            game_frozen: false,
            freeze_started_at: None,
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
        };
        if app.config.enable_companion_mod {
            if let Some(gd) = app.paths.game_dir.clone() {
                if matches!(inspect_companion_status(Some(&gd)), CompanionInstallStatus::NotInstalled { .. }) {
                    let _ = install_companion_to_game_dir(&gd, app.config.config_bridge_mode);
                }
            }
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

    fn reload_mods(&mut self) {
        self.paths.refresh();
        self.library_dir = self.config.active_library_path();
        self.mods = scan_library_mods(&self.library_dir, &self.profiles.active().enabled_mods);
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

    fn open_add_mod_entry(&mut self) {
        if self.config.import_prefer_file_tree {
            self.pick_and_install_archive();
        } else {
            self.show_add_mod_popup = true;
        }
    }

    fn add_game_folder_dialog(&mut self, kind: GameKind) {
        if let Some(folder) = rfd::FileDialog::new()
            .set_title("选择 Stardew Valley.app 或游戏目录")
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
            .set_title("选择额外的星露谷存档目录（Saves）")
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
            .set_title("选择或新建 MOD 文档库目录")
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

        let isolated_mods_dir = match self.profiles.materialize_active_profile_with_mode(&self.library_dir, self.config.enable_vfs_beta).map(|(dir, sum)| { self.last_vfs_summary = sum; dir }) {
            Ok(dir) => dir,
            Err(err) => {
                self.set_status(err, true);
                return;
            }
        };
        let _ = ensure_companion_in_profile(
            &game_dir,
            &isolated_mods_dir,
            self.config.enable_companion_mod,
            self.config.config_bridge_mode,
        );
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
        if self.config.nexus_api_key.trim().is_empty() {
            self.pending_nxm_after_key = Some(url.to_string());
            self.open_nxm_import_modal(url);
            return;
        }
        self.maybe_backup_on_action("安装Mod前");
        self.nexus_stage = format!("从 Nexus 下载 Mod #{}…", link.mod_id);
        self.nexus_progress = 0.05;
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
                AutoFix::DisableMod(_) | AutoFix::DeduplicateMod(_) | AutoFix::FixPermissions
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
                MenuAction::SwitchPresets => { self.view = ActiveView::Presets; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchCoop => { self.view = ActiveView::P2p; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchBackup => { self.refresh_backups(); self.view = ActiveView::Backup; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchEditor => { self.refresh_backups(); self.view = ActiveView::Editor; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchSettings => { self.view = ActiveView::Guide; self.view_switched_at = Instant::now(); }
                MenuAction::OpenOnboarding => { self.onboarding_step = 0; self.show_onboarding = true; }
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
            if self.thumb_textures.len() >= 96 {
                if let Some(&evict_id) = self.thumb_textures.keys().next() {
                    self.thumb_textures.remove(&evict_id);
                }
            }
            let tex = ctx.load_texture(
                format!("nexus_thumb_{}", fetched.nexus_id),
                fetched.to_color_image(),
                egui::TextureOptions::LINEAR,
            );
            self.thumb_textures.insert(fetched.nexus_id, tex);
        }

        if let Some(rx) = &self.env_check_rx {
            if let Ok(report) = rx.try_recv() {
                self.env_check_rx = None;
                self.env_report = Some(report);
                ctx.request_repaint();
            }
        }

        if let Some(rx) = &self.compat_sync_rx {
            if let Ok(res) = rx.try_recv() {
                self.compat_sync_rx = None;
                match res {
                    Ok(db) => {
                        let cnt = db.fetched_count;
                        self.compat_db = db;
                        self.set_status(format!("已同步 SMAPI 官方兼容性数据库（收录 {cnt} 条预警）"), false);
                    }
                    Err(e) => self.set_status(e, true),
                }
            }
        }
        if let Some(rx) = &self.web_log_rx {
            if let Ok(res) = rx.try_recv() {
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
        }
        if let Some(rx) = &self.shortlink_rx {
            if let Ok(res) = rx.try_recv() {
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
            if let Ok(res) = rx.try_recv() {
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
        if self.nexus_rx.is_none() && self.external_import_modal.is_none() {
            if let Some(next_nxm) = self.nxm_pending_queue.pop_front() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                self.open_nxm_import_modal(&next_nxm);
            }
        }

        if let Some(rx) = &self.release_rx {
            if let Ok(res) = rx.try_recv() {
                if let Ok(rel) = res {
                    self.latest_smapi = Some(rel);
                }
                self.release_rx = None;
            }
        }

        if let Some(rx) = &self.update_check_rx {
            if let Ok(res) = rx.try_recv() {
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
            for ev in events {
                match ev {
                    NexusEvent::Progress { label, ratio } => {
                        self.nexus_stage = label;
                        self.nexus_progress = ratio;
                    }
                    NexusEvent::Installed { mod_name } => {
                        self.nexus_progress = 1.0;
                        self.nexus_stage.clear();
                        self.profiles.set_enabled_in_active(&mod_name, true);
                        self.available_updates.remove(&mod_name);
                        self.set_status(format!("已入库并启用「{mod_name}」"), false);
                        finished = true;
                    }
                    NexusEvent::OpenBrowserFallback { url, reason } => {
                        open_url_in_browser(&url);
                        self.nexus_stage.clear();
                        self.set_status(reason, false);
                        finished = true;
                    }
                    NexusEvent::Failed(err) => {
                        self.nexus_stage.clear();
                        self.set_status(err, true);
                        finished = true;
                    }
                }
            }
            if finished {
                self.nexus_rx = None;
                self.reload_mods();
                self.pump_batch_update_queue();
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
            if self.config.enable_vfs_beta {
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

        if let Some(handle) = &self.p2p_handle {
            let events: Vec<P2pEvent> = std::iter::from_fn(|| handle.rx.try_recv().ok()).collect();
            let mut failed = false;
            for ev in events {
                match ev {
                    P2pEvent::StunReady {
                        public_addr,
                        share_code,
                        nat_type,
                        local_game_port,
                    } => {
                        self.p2p_my_code = share_code;
                        self.p2p_nat_label = format!("{} ({public_addr})", nat_type.label());
                        self.p2p_nat_hard = nat_type == NatType::SymmetricHard;
                        self.p2p_status = match self.p2p_role {
                            Some(P2pRole::Host) => "已生成房主码，发给好友并填入对方回传码".into(),
                            _ => format!("已生成好友码（本地端口 {local_game_port}），互换后点打洞"),
                        };
                    }
                    P2pEvent::Status(s) => self.p2p_status = s,
                    P2pEvent::Connected {
                        peer,
                        rtt_ms,
                        local_join_hint,
                    } => {
                        self.p2p_status = format!("✓ 直连成功 · {peer} ({rtt_ms} ms)");
                        self.p2p_connected_hint = Some(local_join_hint);
                    }
                    P2pEvent::PeerModsReceived(mods) => {
                        let cnt = mods.len();
                        self.peer_mods = Some(mods);
                        self.set_status(format!("已收到对方 JunimoBox 同步的 {cnt} 个 Mod 清单"), false);
                    }
                    P2pEvent::SyncRequestedByPeer(ids) => {
                        let cnt = ids.len();
                        self.p2p_incoming_sync_req = Some(ids);
                        self.set_status(format!("好友请求通过 P2P 直连同步 {cnt} 个缺失 Mod，请在「联机」页确认"), false);
                    }
                    P2pEvent::SyncRejectedByPeer => {
                        self.p2p_transfer_progress = None;
                        self.set_status("对方拒绝了本次 Mod 传输请求", true);
                    }
                    P2pEvent::ModTransferProgress { mod_name, ratio, sending } => {
                        self.p2p_transfer_progress = Some((mod_name, ratio, sending));
                    }
                    P2pEvent::ModTransferReceived { mod_name, zip_bytes } => {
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
                                    self.set_status(format!("✓ 已通过 P2P 直连接收并自动安装启用：{mod_name}"), false);
                                }
                                Err(e) => self.set_status(format!("P2P 解压安装 {mod_name} 失败: {e}"), true),
                            }
                            let _ = fs::remove_file(&tmp_zip);
                        }
                    }
                    P2pEvent::Failed(err) => {
                        self.p2p_status = format!("✕ {err}");
                        self.p2p_connected_hint = None;
                        failed = true;
                    }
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
        let comp_events = self.companion.drain_events();
        for evt in comp_events {
            match evt {
                CompanionEvent::StateUpdated { state, .. } => {
                    if state.is_loaded && !state.save_folder.is_empty() {
                        if state.snapshot_seq != self.companion.last_cached_seq {
                            self.companion.last_cached_seq = state.snapshot_seq;
                            let roots = self.config.all_save_roots();
                            let _ = save_cached_state(&companion_cache_dir(), &roots, &state);
                            self.cached_dashboards = load_all_cached_states(&companion_cache_dir(), &roots);
                        }
                        if !self.live_god_synced_once {
                            self.sync_god_fields_from_live(&state);
                            self.live_god_synced_once = true;
                        }
                        self.live_god_freeze_time = state.time_frozen;
                    }
                    ctx.request_repaint();
                }
                CompanionEvent::Disconnected => {
                    self.gmcm_connected = false;
                    self.live_god_synced_once = false;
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
                CompanionEvent::ScreenshotDone(res) => match res {
                    Ok(path) => {
                        if self.timelapse_auto_frame_border {
                            match frame_existing_screenshot(Path::new(&path), "IN-GAME SHOT") {
                                Ok(framed) => self.set_status(format!("已保存带 JunimoBox 边框的纯净截图：{}", framed.display()), false),
                                Err(_) => self.set_status(format!("游戏截图已保存：{path}"), false),
                            }
                        } else {
                            self.set_status(format!("游戏截图已保存：{path}"), false);
                        }
                    }
                    Err(err) => self.set_status(err, true),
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
                CompanionEvent::TestResult(res) => match res {
                    Ok(msg) => {
                        self.set_status(msg, false);
                        self.companion.force_poll();
                    }
                    Err(err) => {
                        let has_dll = matches!(
                            self.companion_install_status,
                            CompanionInstallStatus::Installed { has_dll: true, .. }
                        );
                        let reason = if !has_dll {
                            "检测失败：游戏目录中缺少编译后的 JunimoBox.Companion.dll（当前仅有 manifest.json）。请确保本机已安装 .NET 6 SDK 后重新构建或点击「安装/修复伴生 MOD」。".to_string()
                        } else if self.smapi_proc.is_some() {
                            format!("检测失败：游戏进程正在运行，但 127.0.0.1:24649 无响应（{err}）。请展开 SMAPI 终端确认是否已加载 JunimoBox Companion。")
                        } else {
                            format!("检测失败：127.0.0.1:24649 未监听（{err}）。请确认游戏已通过 SMAPI 启动。")
                        };
                        self.show_important_notice("伴生网关连接检测结果", reason, true);
                    }
                }
                CompanionEvent::PollUnchanged { .. } => {}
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
            if let Ok(sample) = rx.try_recv() {
                if !running_pids.is_empty() {
                    self.perf_history.push(sample);
                }
                self.perf_rx = None;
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
            match install_archive(path, &self.library_dir) {
                Ok(name) => {
                    self.profiles.set_enabled_in_active(&name, true);
                    installed.push(name);
                }
                Err(err) => {
                    self.set_status(err, true);
                    return;
                }
            }
        }
        if !installed.is_empty() {
            self.reload_mods();
            self.set_status(format!("已入库并开启: {}", installed.join(", ")), false);
        }
    }

    fn pick_and_install_archive(&mut self) {
        if let Some(files) = rfd::FileDialog::new()
            .set_title("选择 Mod 压缩包")
            .add_filter("Mod 压缩包", &["zip", "7z", "rar", "gz", "tgz", "xz", "tar"])
            .pick_files()
        {
            self.install_paths(&files);
        }
    }

    fn pick_and_install_folder(&mut self) {
        if let Some(folders) = rfd::FileDialog::new()
            .set_title("选择已解压的 Mod 文件夹")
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
        let _ = Command::new("open").arg(path).spawn();
        #[cfg(target_os = "windows")]
        let _ = Command::new("explorer").arg(path).spawn();
        #[cfg(target_os = "linux")]
        let _ = Command::new("xdg-open").arg(path).spawn();
    }

    fn open_unified_mod_settings(&mut self, dir_name: &str) {
        self.mod_settings_dir = Some(dir_name.to_string());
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
            }
        } else {
            self.mod_settings_dir = None;
            return;
        };

        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("mod_settings_dim")))
            .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(30, 12, 6, 175));

        let mut close_modal = false;
        let mut pending_gmcm_sets: Vec<(String, String, Value)> = Vec::new();
        let mut reset_gmcm_id: Option<String> = None;
        let mut save_cfg_now = false;
        let auto_tr = self.config.auto_translate_zh;

        egui::Area::new(egui::Id::new("unified_mod_settings_modal"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(600.0);
                stardew_panel(ui, |ui| {
                    let title_zh = self.translator.get_or_request(&mod_entry.name, auto_tr).to_string();
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Gear, 2.4);
                        pixel_bold_label(ui, &format!("模组设置 · {title_zh}"), 17.5, INK_PRIMARY);
                        if live_gmcm_idx.is_some() {
                            pixel_badge(ui, "● 游戏运行中 · 实时生效", JUNIMO_SOFT, JUNIMO_GREEN);
                        } else if self.mod_settings_cfg_path.is_some() {
                            pixel_badge(ui, "config.json 本地配置", HONEY_SOFT, WOOD_DARK);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                close_modal = true;
                            }
                        });
                    });

                    ui.add_space(10.0);

                    if let Some(g_idx) = live_gmcm_idx {
                        let m = &mut self.gmcm_mods[g_idx];
                        let mid = m.mod_id.clone();
                        egui::ScrollArea::vertical()
                            .id_salt("modal_gmcm_sc")
                            .max_height(410.0)
                            .show(ui, |ui| {
                                for opt in &mut m.options {
                                    let opt_label = self
                                        .translator
                                        .get_or_request(&opt.name, auto_tr)
                                        .to_string();
                                    let tip = if opt.tooltip.is_empty() {
                                        opt.name.clone()
                                    } else {
                                        format!("{}
{}", opt.name, opt.tooltip)
                                    };
                                    match opt.kind.as_str() {
                                        "section" => {
                                            ui.add_space(6.0);
                                            pixel_bold_label(ui, &opt_label, 15.0, WOOD_DARK);
                                        }
                                        "paragraph" => {
                                            ui.label(RichText::new(&opt_label).size(12.5).color(INK_MUTED));
                                        }
                                        "bool" => {
                                            let mut cur = opt.value.as_ref().and_then(|v| v.as_bool()).unwrap_or(false);
                                            ui.horizontal(|ui| {
                                                if toggle_switch(ui, cur).clicked() {
                                                    cur = !cur;
                                                    opt.value = Some(Value::Bool(cur));
                                                    pending_gmcm_sets.push((mid.clone(), opt.field_id.clone(), Value::Bool(cur)));
                                                }
                                                ui.label(&opt_label).on_hover_text(&tip);
                                            });
                                        }
                                        "int" => {
                                            let mut cur = opt.value.as_ref().and_then(|v| v.as_i64()).unwrap_or(0);
                                            let min = opt.min.unwrap_or(-9999.0) as i64;
                                            let max = opt.max.unwrap_or(9999.0) as i64;
                                            ui.horizontal(|ui| {
                                                ui.label(&opt_label).on_hover_text(&tip);
                                                let ch = if opt.min.is_some() && opt.max.is_some() {
                                                    ui.add(egui::Slider::new(&mut cur, min..=max)).changed()
                                                } else {
                                                    ui.add(egui::DragValue::new(&mut cur)).changed()
                                                };
                                                if ch {
                                                    opt.value = Some(Value::from(cur));
                                                    pending_gmcm_sets.push((mid.clone(), opt.field_id.clone(), Value::from(cur)));
                                                }
                                            });
                                        }
                                        "float" => {
                                            let mut cur = opt.value.as_ref().and_then(|v| v.as_f64()).unwrap_or(0.0);
                                            let min = opt.min.unwrap_or(-999.0);
                                            let max = opt.max.unwrap_or(999.0);
                                            ui.horizontal(|ui| {
                                                ui.label(&opt_label).on_hover_text(&tip);
                                                let ch = if opt.min.is_some() && opt.max.is_some() {
                                                    ui.add(egui::Slider::new(&mut cur, min..=max)).changed()
                                                } else {
                                                    ui.add(egui::DragValue::new(&mut cur).speed(0.1)).changed()
                                                };
                                                if ch {
                                                    if let Some(num) = serde_json::Number::from_f64(cur) {
                                                        opt.value = Some(Value::Number(num.clone()));
                                                        pending_gmcm_sets.push((mid.clone(), opt.field_id.clone(), Value::Number(num)));
                                                    }
                                                }
                                            });
                                        }
                                        "text" | "keybind" => {
                                            let mut cur = opt.value.as_ref().and_then(|v| v.as_str()).unwrap_or("").to_string();
                                            ui.horizontal(|ui| {
                                                ui.label(&opt_label).on_hover_text(&tip);
                                                if let Some(allowed) = &opt.allowed_values {
                                                    egui::ComboBox::from_id_salt(("m_gmcm", &mid, &opt.field_id))
                                                        .selected_text(&cur)
                                                        .show_ui(ui, |ui| {
                                                            for choice in allowed {
                                                                if ui.selectable_label(&cur == choice, choice).clicked() {
                                                                    cur = choice.clone();
                                                                    opt.value = Some(Value::String(cur.clone()));
                                                                    pending_gmcm_sets.push((mid.clone(), opt.field_id.clone(), Value::String(cur.clone())));
                                                                }
                                                            }
                                                        });
                                                } else if ui.text_edit_singleline(&mut cur).lost_focus() {
                                                    opt.value = Some(Value::String(cur.clone()));
                                                    pending_gmcm_sets.push((mid.clone(), opt.field_id.clone(), Value::String(cur)));
                                                }
                                            });
                                        }
                                        _ => {}
                                    }
                                }
                            });
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if pixel_button(ui, "恢复默认设置", PixelBtnStyle::Red).clicked() {
                                reset_gmcm_id = Some(mid);
                            }
                        });
                    } else if let Some(mut val) = self.mod_settings_cfg_val.clone() {
                        // Non-GMCM Mod or Offline Editing: Automatic config.json visual form!
                        egui::ScrollArea::vertical()
                            .id_salt("modal_cfg_sc")
                            .max_height(400.0)
                            .show(ui, |ui| {
                                render_json_visual_fields_translated(ui, &mut val, "", &mut self.translator, auto_tr);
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
                        });
                    } else {
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            ui.label("该 Mod 暂无 config.json，且尚未在运行中的游戏注册设置选项。");
                            ui.label(RichText::new("提示：首次启动游戏后，支持配置的 Mod 会自动生成 config.json 或接入祝尼魔设置中心。").size(12.5).color(INK_MUTED));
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
        if self.show_onboarding {
            return;
        }
        ctx.input(|i| {
            if i.modifiers.command {
                if i.key_pressed(Key::Num1) {
                    self.view = ActiveView::Home;
                } else if i.key_pressed(Key::Num2) {
                    self.view = ActiveView::Mods;
                } else if i.key_pressed(Key::Num3) {
                    self.view = ActiveView::Mods;
                    self.mods_sub_tab = 1;
                } else if i.key_pressed(Key::Num4) {
                    self.view = ActiveView::P2p;
                } else if i.key_pressed(Key::Num5) {
                    self.view = ActiveView::Home;
                } else if i.key_pressed(Key::Num6) {
                    self.view = ActiveView::Backup;
                } else if i.key_pressed(Key::Num7) {
                    self.view = ActiveView::Editor;
                }
            }
        });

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

impl eframe::App for JunimoApp {
    /// Fixes macOS window-resize white-flash bug by clearing framebuffer directly to warm desk wood!
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        DESK_BG.to_normalized_gamma_f32()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.poll_background_tasks(ctx);
        self.wiki.poll(ctx);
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

        // Native Windows in-window Top Menu Bar (macOS uses native system NSMenu instead!)
        #[cfg(target_os = "windows")]
        egui::TopBottomPanel::top("win_top_menu_bar")
            .frame(
                Frame::new()
                    .fill(WOOD_BAR_BG)
                    .inner_margin(Margin::symmetric(10, 3))
                    .stroke(Stroke::new(2.0_f32, WOOD_BORDER)),
            )
            .show(ctx, |ui| {
                egui::menu::bar(ui, |ui| {
                    ui.visuals_mut().override_text_color = Some(PARCHMENT_HI);
                    ui.menu_button("文件", |ui| {
                        ui.visuals_mut().override_text_color = Some(INK_PRIMARY);
                        if ui.button("添加 Mod 压缩包… (Ctrl+I)").clicked() {
                            self.pick_and_install_archive();
                            ui.close_menu();
                        }
                        if ui.button("添加 Mod 文件夹…").clicked() {
                            self.pick_and_install_folder();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("立即备份存档 (Ctrl+B)").clicked() {
                            self.run_save_backup("菜单备份");
                            ui.close_menu();
                        }
                        if ui.button("打开 MOD 库目录").clicked() {
                            Self::open_in_finder(&self.library_dir);
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("操作", |ui| {
                        ui.visuals_mut().override_text_color = Some(INK_PRIMARY);
                        if ui.button("启动星露谷 (Ctrl+Enter)").clicked() {
                            self.start_embedded_smapi();
                            ui.close_menu();
                        }
                        if ui.button("一键双开游戏").clicked() {
                            self.start_dual_embedded_smapi();
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("后台查更新 (Ctrl+R)").clicked() {
                            self.start_silent_batch_update_check();
                            ui.close_menu();
                        }
                    });
                    ui.menu_button("视图", |ui| {
                        ui.visuals_mut().override_text_color = Some(INK_PRIMARY);
                        for (v, lbl) in [
                            (ActiveView::Home, "首页 (Ctrl+1)"),
                            (ActiveView::Dashboard, "实时看板"),
                            (ActiveView::Mods, "MOD 库 (Ctrl+2)"),
                            (ActiveView::P2p, "联机 (Ctrl+4)"),
                            (ActiveView::Backup, "存档备份 (Ctrl+5)"),
                            (ActiveView::Editor, "上帝编辑 (Ctrl+6)"),
                            (ActiveView::Checkup, "存档体检 (Checkup)"),
                            (ActiveView::Wiki, "星露谷百科 (Ctrl+7)"),
                            (ActiveView::Guide, "系统设置 (Ctrl+8)"),
                        ] {
                            if ui.button(lbl).clicked() {
                                self.view = v;
                                self.view_switched_at = Instant::now();
                                ui.close_menu();
                            }
                        }
                    });
                    ui.menu_button("帮助", |ui| {
                        ui.visuals_mut().override_text_color = Some(INK_PRIMARY);
                        if ui.button("重新打开开机引导").clicked() {
                            self.onboarding_step = 0;
                            self.show_onboarding = true;
                            ui.close_menu();
                        }
                        if ui.button("导出全量诊断报告").clicked() {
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

                ui.horizontal(|ui| {
                    draw_pixel_junimo(ui, 3.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        pixel_bold_label(ui, "JunimoBox", 16.5, PARCHMENT_HI);
                        ui.label(RichText::new("星露谷助手").size(11.5).color(WARM_SURFACE));
                    });
                });

                // Seasonal calendar & clock HUD (hidden on short windows so nav tabs never overlap)
                if ctx.screen_rect().height() >= 700.0 {
                    ui.add_space(8.0);
                    sidebar_calendar_hud(ui);
                    ui.add_space(10.0);
                } else {
                    ui.add_space(12.0);
                }

                let unresolved_cnt = self
                    .smart_alerts
                    .iter()
                    .filter(|a| !a.resolved && a.severity != AlertSeverity::Info)
                    .count();

                let home_lbl = if self.smapi_proc.is_some() {
                    if unresolved_cnt > 0 {
                        format!("● 首页 ({unresolved_cnt})")
                    } else {
                        "● 首页".into()
                    }
                } else {
                    "首页".into()
                };
                self.nav_tab(ui, ActiveView::Home, PixelIcon::Home, home_lbl);
                ui.add_space(3.0);
                let dash_lbl = if self.companion.is_live_save_loaded() {
                    "● 实时看板".to_string()
                } else if !self.cached_dashboards.is_empty() {
                    "实时看板".to_string()
                } else {
                    "实时看板".to_string()
                };
                self.nav_tab(ui, ActiveView::Dashboard, PixelIcon::Calendar, dash_lbl);
                ui.add_space(3.0);
                let main_mod_cnt = self.mods.iter().filter(|m| !is_smapi_builtin_mod(m) && m.category != ModCategory::Framework).count();
                self.nav_tab(ui, ActiveView::Mods, PixelIcon::Chest, format!("MOD 库 ({main_mod_cnt})"));
                ui.add_space(3.0);
                let p2p_lbl = if self.p2p_connected_hint.is_some() {
                    "● 联机"
                } else {
                    "联机"
                };
                self.nav_tab(ui, ActiveView::P2p, PixelIcon::Coop, p2p_lbl.into());
                ui.add_space(3.0);

                self.nav_tab(ui, ActiveView::Backup, PixelIcon::SaveBox, "存档备份".into());
                ui.add_space(3.0);
                self.nav_tab(ui, ActiveView::Editor, PixelIcon::Coin, "上帝编辑".into());
                ui.add_space(3.0);
                self.nav_tab(ui, ActiveView::Checkup, PixelIcon::Heart, "存档体检".into());
                ui.add_space(3.0);
                self.nav_tab(ui, ActiveView::Studio, PixelIcon::Camera, "延迟摄影".into());
                ui.add_space(3.0);
                self.nav_tab(ui, ActiveView::Keybinds, PixelIcon::Keyboard, "快捷键".into());
                ui.add_space(3.0);
                self.nav_tab(ui, ActiveView::Wiki, PixelIcon::Book, "百科".into());
                ui.add_space(3.0);
                self.nav_tab(ui, ActiveView::Guide, PixelIcon::Gear, "系统设置".into());

                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    let full_w = ui.available_width();
                    let active_prof = self.profiles.active().name.clone();
                    pixel_badge(ui, &format!("方案: {active_prof}"), WOOD_SHADOW, PARCHMENT_HI);
                    ui.add_space(6.0);

                    let any_running = self.smapi_proc.is_some()
                        || self.smapi_proc_second.is_some()
                        || self.pending_second_launch_at.is_some();

                    if any_running {
                        if self.smapi_proc_second.is_none() && self.pending_second_launch_at.is_none() {
                            if pixel_button_sized(ui, "+ 第 2 窗口", PixelBtnStyle::Gold, Vec2::new(full_w, 30.0)).clicked() {
                                self.start_dual_embedded_smapi();
                            }
                            ui.add_space(6.0);
                        }
                        let stop_lbl = if self.smapi_proc_second.is_some() || self.pending_second_launch_at.is_some() {
                            "■ 停止双开"
                        } else {
                            "■ 停止游戏"
                        };
                        if stardew_hero_button(ui, stop_lbl, PixelBtnStyle::Red, Vec2::new(full_w, 48.0)).clicked() {
                            self.stop_embedded_smapi();
                        }
                    } else {
                        if pixel_button_sized(ui, "一键双开", PixelBtnStyle::Gold, Vec2::new(full_w, 30.0)).clicked() {
                            self.start_dual_embedded_smapi();
                        }
                        ui.add_space(8.0);
                        if stardew_hero_button(ui, "▶ 启动游戏", PixelBtnStyle::Green, Vec2::new(full_w, 50.0)).clicked() {
                            self.start_embedded_smapi();
                        }
                    }

                    // Seasonal mini farm plot (only when there is spare height above the launch buttons)
                    if ui.available_height() > 38.0 {
                        ui.add_space(4.0);
                        sidebar_garden_strip(ui, full_w);
                    }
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
                    pixel_progress_bar(ui, self.nexus_progress, &self.nexus_stage, JUNIMO_GREEN);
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
                    ActiveView::Dashboard => self.render_dashboard_view(ui, ctx),
                    ActiveView::Mods => self.render_mods_view(ui),
                    ActiveView::Presets => { self.mods_sub_tab = 1; self.render_mods_view(ui); }
                    ActiveView::P2p => self.render_p2p_view(ui),
                    ActiveView::Backup => self.render_backup_view(ui),
                    ActiveView::Editor => self.render_editor_view(ui),
                    ActiveView::Checkup => self.render_checkup_view(ui),
                    ActiveView::Studio => self.render_timelapse_studio_view(ui),
                    ActiveView::Keybinds => self.render_keybinds_heatmap_view(ui),
                    ActiveView::Wiki => self.render_wiki_view(ui),
                    ActiveView::Guide => self.render_guide_view(ui),
                }
            });

        // Unified Add Mod Modal (Dimmed backdrop + Drag Zone + Smart Import + Bottom File Picker Bar!)
        if self.show_add_mod_popup {
            let screen = ctx.screen_rect();
            ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("add_mod_dim")))
                .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(30, 12, 6, 175));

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
                                    RichText::new("自动识别 .zip / .7z / .rar / .tar.gz 及已解压文件夹")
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
                                        .hint_text("输入 Nexus ID（如 1915）、GitHub 仓库、nxm:// 或直链…"),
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
            let screen = ctx.screen_rect();
            ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("vortex_guide_dim")))
                .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(30, 12, 6, 175));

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
                                    Ok(m) => self.show_important_notice("NXM 协议注册成功", m, false),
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

        // Important Dimmed-Backdrop Big Notice Modal (for Portable Mode, missing Nexus API Key, NXM registration!)
        if let Some((title, body, is_err)) = self.important_modal.clone() {
            let screen = ctx.screen_rect();
            ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("important_notice_dim")))
                .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(30, 12, 6, 185));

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
                        ui.label(RichText::new(&body).size(14.5).color(INK_PRIMARY));

                        // If triggered by an incoming nxm:// with missing API Key, allow pasting Key right here!
                        if self.pending_nxm_after_key.is_some() {
                            ui.add_space(10.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    Vec2::new(290.0, 28.0),
                                    egui::TextEdit::singleline(&mut self.config.nexus_api_key)
                                        .password(true)
                                        .hint_text("粘贴 Nexus Personal API Key…"),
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
            let screen = ctx.screen_rect();
            ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("save_picker_dim")))
                .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(30, 12, 6, 180));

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
                                ui.label("未找到本地存档，可在「系统设置」中添加额外存档目录。");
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

        if self.show_web_log_modal {
            self.render_web_log_parser_modal(ctx);
        }

        if self.config_bridge_dialog_needed() {
            self.render_config_bridge_conflict_modal(ctx);
        }

        if self.external_import_modal.is_some() {
            self.render_external_import_modal(ctx);
        }

        if self.show_god_mode_confirm_modal {
            self.render_god_mode_confirm_modal(ctx);
        }

        if self.conflict_gallery_idx.is_some() {
            self.render_conflict_gallery_modal(ctx);
        }

        if self.show_essentials_modal {
            self.render_essentials_modal(ctx);
        }

        if self.show_onboarding {
            self.render_onboarding_overlay(ctx);
        }

        if let Some((msg, is_err)) = self.status_msg.clone() {
            if let Some(exp) = self.toast_expires_at {
                if Instant::now() < exp {
                    if show_pixel_toast(ctx, &msg, is_err) {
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
    fn nav_tab(&mut self, ui: &mut egui::Ui, target: ActiveView, icon: PixelIcon, label: String) {
        let active = self.view == target;
        if sidebar_pixel_tab_with_icon(ui, icon, &label, active).clicked() {
            if target == ActiveView::Backup || target == ActiveView::Editor {
                self.refresh_backups();
            }
            if self.view != target {
                self.view = target;
                self.view_switched_at = Instant::now();
            }
        }
    }

    /// Unified Home + Visual Runtime Diagnostics Dashboard (Waterfall Bento + Stage Flowchart + Vertical Todo Mod List + Hidden Terminal!)
    fn render_home_bento_view(&mut self, ui: &mut egui::Ui) {
        let is_running = self.smapi_proc.is_some();
        let active_cnt = self.runtime_status.active_mods.len();
        let skipped_cnt = self.runtime_status.skipped_mods.len();
        let err_cnt = self
            .smart_alerts
            .iter()
            .filter(|a| !a.resolved && a.severity == AlertSeverity::Error)
            .count();

        let stage: usize = if !is_running && !self.runtime_status.game_ready && active_cnt == 0 {
            0
        } else if self.runtime_status.game_ready {
            3
        } else if active_cnt > 0 || skipped_cnt > 0 {
            2
        } else {
            1
        };

        let mut fix_idx: Option<usize> = None;
        let mut fix_all = false;
        let mut clicked_gmcm: Option<(String, String)> = None;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let total_w = ui.available_width().max(520.0);
                let gap = 8.0;

                // ROW 1: Creative Hero Command Deck (64% : 36% golden ratio, oversized 74px Hero Launch Button!)
                let r1_ratio = ui.ctx().animate_value_with_time(
                    egui::Id::new("home_r1_ratio"),
                    if is_running { 0.62 } else { 0.64 },
                    0.26,
                );
                let r1_left = (total_w - gap) * r1_ratio;
                let r1_right = total_w - gap - r1_left;
                let r1_h = 122.0;

                let enabled_mods_cnt = self
                    .mods
                    .iter()
                    .filter(|m| m.enabled && !is_smapi_builtin_mod(m) && m.category != ModCategory::Framework)
                    .count();
                let total_mods_cnt = self
                    .mods
                    .iter()
                    .filter(|m| !is_smapi_builtin_mod(m) && m.category != ModCategory::Framework)
                    .count();
                let upd_mods_cnt = self
                    .mods
                    .iter()
                    .filter(|m| !is_smapi_builtin_mod(m) && self.available_updates.contains_key(&m.dir_name))
                    .count();

                let home_snap: Option<(RawGameState, bool)> = if self.companion.is_live_save_loaded() {
                    self.companion.live_state.clone().map(|st| (st, true))
                } else {
                    self.cached_dashboards.first().map(|(rec, _)| (rec.state.clone(), false))
                };

                let (st_bg, st_fg, st_title, st_badge, st_accent) = if err_cnt > 0 || skipped_cnt > 0 {
                    (BERRY_SOFT, BERRY_WARN, "发现运行异常", "需处理", BERRY_WARN)
                } else if is_running && self.runtime_status.game_ready {
                    (JUNIMO_SOFT, JUNIMO_GREEN, "星露谷运行正常", "运行中", JUNIMO_GREEN)
                } else if is_running {
                    (HONEY_SOFT, WOOD_DARK, "正在启动星露谷…", "加载中", HONEY_GOLD)
                } else {
                    (JUNIMO_SOFT, JUNIMO_GREEN, "鹈鹕镇已就绪", "待机", JUNIMO_GREEN)
                };

                // Standalone Frameless Big Title Bar (directly on desk canvas, not boxed!)
                ui.horizontal(|ui| {
                    draw_pixel_icon(ui, PixelIcon::Junimo, 3.6);
                    ui.add_space(6.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.horizontal(|ui| {
                            pixel_bold_label(ui, st_title, 24.0, INK_PRIMARY);
                            pixel_badge(ui, st_badge, st_bg, st_fg);
                            if let Some(ver) = &self.paths.smapi_version {
                                pixel_badge(ui, &format!("SMAPI {ver}"), HONEY_SOFT, WOOD_DARK);
                            }
                        });
                        let prof = &self.profiles.active().name;
                        ui.label(
                            RichText::new(format!("当前方案：{prof}  ·  已启用 {enabled_mods_cnt} / {total_mods_cnt} 个 Mod"))
                                .size(12.5)
                                .color(INK_PRIMARY),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        // Single consolidated Tools dropdown button (no cluttered utility row!)
                        ui.menu_button(
                            RichText::new("工具箱 ▾").size(14.0).strong().color(INK_PRIMARY),
                            |ui| {
                                ui.set_min_width(170.0);
                                let term_lbl = if self.show_terminal_drawer { "收起 SMAPI 终端" } else { "展开 SMAPI 终端" };
                                if ui.button(term_lbl).clicked() {
                                    self.show_terminal_drawer = !self.show_terminal_drawer;
                                    ui.close_menu();
                                }
                                let sl_lbl = if self.shortlink_rx.is_some() { "正在上传日志短链…" } else { "生成 SMAPI 日志短链" };
                                if ui.button(sl_lbl).clicked() && self.shortlink_rx.is_none() {
                                    let fallback_txt: String = self
                                        .console_logs
                                        .iter()
                                        .map(|l| l.raw.as_str())
                                        .collect::<Vec<_>>()
                                        .join("\n");
                                    self.shortlink_rx = Some(spawn_generate_smapi_shortlink(fallback_txt));
                                    ui.close_menu();
                                }
                                if ui.button("解析 SMAPI 网页日志").clicked() {
                                    self.show_web_log_modal = true;
                                    ui.close_menu();
                                }
                                if ui.button("常见故障方案库").clicked() {
                                    self.show_bug_solutions_modal = true;
                                    ui.close_menu();
                                }
                                if ui.button("导出开发者日志包").clicked() {
                                    self.export_dev_logs_now();
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Nexus 主页 (#56529) ↗").clicked() {
                                    open_url_in_browser(JUNIMOBOX_NEXUS_MOD_URL);
                                    ui.close_menu();
                                }
                            },
                        );
                        ui.add_space(6.0);
                        if pixel_chip_button(ui, "Nexus 主页 ↗", PixelBtnStyle::Gold)
                            .on_hover_text("在浏览器打开 JunimoBox Nexus Mods 页面 (#56529)")
                            .clicked()
                        {
                            open_url_in_browser(JUNIMOBOX_NEXUS_MOD_URL);
                        }
                    });
                });
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;

                    // Tile 1A: Clean, Bold Hero Launchpad
                    metro_tile(ui, r1_left, r1_h, PARCHMENT_BG, Some(st_accent), |ui| {
                        let btn_row_w = ui.available_width();
                        let side_w = 136.0;
                        let hero_w = (btn_row_w - side_w - 8.0).max(180.0);
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if is_running {
                                if stardew_hero_button(ui, "■  停止星露谷物语", PixelBtnStyle::Red, Vec2::new(hero_w, 86.0)).clicked() {
                                    self.stop_embedded_smapi();
                                }
                            } else {
                                if stardew_hero_button(ui, "▶  启动星露谷物语", PixelBtnStyle::Green, Vec2::new(hero_w, 86.0)).clicked() {
                                    self.start_embedded_smapi();
                                }
                            }
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 8.0;
                                if pixel_button_sized(ui, "一键双开", PixelBtnStyle::Gold, Vec2::new(side_w, 39.0)).clicked() {
                                    self.start_dual_embedded_smapi();
                                }
                                if pixel_button_sized(ui, "打开实时看板", PixelBtnStyle::Wood, Vec2::new(side_w, 39.0)).clicked() {
                                    self.view = ActiveView::Dashboard;
                                    self.view_switched_at = Instant::now();
                                }
                            });
                        });
                    });

                    // Tile 1B: Live/Cached Valley Digest OR Live Activated Mods Checklist
                    metro_tile(ui, r1_right, r1_h, PARCHMENT_BG, Some(WOOD_DARK), |ui| {
                        if is_running && (active_cnt > 0 || skipped_cnt > 0) {
                            ui.horizontal(|ui| {
                                draw_pixel_icon(ui, PixelIcon::Chest, 2.0);
                                pixel_bold_label(ui, &format!("本次激活清单 ({active_cnt})"), 15.0, INK_PRIMARY);
                            });
                            ui.add_space(4.0);
                            egui::ScrollArea::vertical()
                                .id_salt("home_todo_mods")
                                .max_height(r1_h - 46.0)
                                .show(ui, |ui| {
                                    for s in &self.runtime_status.skipped_mods {
                                        ui.add(egui::Label::new(RichText::new(format!("☒ {}", s.name)).size(12.5).color(BERRY_WARN)).truncate());
                                    }
                                    for m in &self.runtime_status.active_mods {
                                        ui.add(egui::Label::new(RichText::new(format!("☑ {}", m.name)).size(12.5).color(JUNIMO_GREEN)).truncate());
                                    }
                                });
                        } else if let Some((st, live_flag)) = home_snap {
                            let d = compute_derived(&st);
                            ui.horizontal(|ui| {
                                draw_pixel_icon(ui, PixelIcon::Sparkle, 2.0);
                                pixel_bold_label(ui, "今日谷内速报", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    pixel_badge(
                                        ui,
                                        if live_flag { "● 实时" } else { "离线缓存" },
                                        if live_flag { JUNIMO_GREEN } else { HONEY_SOFT },
                                        if live_flag { Color32::WHITE } else { WOOD_DARK },
                                    );
                                });
                            });
                            ui.add_space(6.0);
                            ui.label(RichText::new(format!("{}农场 · {}", st.farm_name, d.calendar_label)).size(12.5).color(INK_PRIMARY));
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                pixel_badge(ui, &format!("运势 {}", d.luck_percent_label), JUNIMO_SOFT, JUNIMO_GREEN);
                                pixel_badge(ui, &format!("明日{}", d.weather_tomorrow_label), HONEY_SOFT, WOOD_DARK);
                                pixel_badge(ui, &format!("待办 {}", d.farm_todo_count), CREAM_CARD, INK_PRIMARY);
                            });
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(format!(
                                    "资金 {}  ·  出货箱 +{}",
                                    format_gold_compact(st.money),
                                    format_gold_compact(st.shipping_bin_value)
                                ))
                                .size(12.5)
                                .color(WOOD_DARK),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "献祭进度：{}/{} 收集包",
                                    d.completed_bundles, d.total_bundles
                                ))
                                .size(12.0)
                                .color(INK_MUTED),
                            );
                        } else {
                            ui.horizontal(|ui| {
                                draw_pixel_icon(ui, PixelIcon::Sparkle, 2.0);
                                pixel_bold_label(ui, "今日谷内速报", 15.5, INK_PRIMARY);
                            });
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new("进入一次星露谷存档后，伴生 MOD 会自动记录运势、明日天气、收益、NPC 与献祭进度并本地缓存。")
                                    .size(12.5)
                                    .color(INK_MUTED),
                            );
                            ui.add_space(10.0);
                            if pixel_chip_button(ui, "查看伴生 MOD 设置", PixelBtnStyle::Gold).clicked() {
                                self.view = ActiveView::Guide;
                                self.view_switched_at = Instant::now();
                            }
                        }
                    });
                });

                ui.add_space(gap);

                if is_running {
                    let frozen_now = self
                        .freeze_started_at
                        .map(|t| t.elapsed().as_secs())
                        .unwrap_or(0);
                    let total_frozen = self.total_frozen_secs + if self.game_frozen { frozen_now } else { 0 };
                    let afk_elapsed = if self.afk_active {
                        self.afk_started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0)
                    } else {
                        0
                    };
                    metro_tile(ui, total_w, 52.0, CREAM_CARD, Some(if self.game_frozen { Color32::from_rgb(64, 142, 204) } else { JUNIMO_GREEN }), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if self.game_frozen {
                                if pixel_chip_button(ui, "▶ 恢复运行 (解冻)", PixelBtnStyle::Green).clicked() {
                                    if let Some(proc) = &self.smapi_proc {
                                        if resume_game_process(proc.pid(), true).is_ok() {
                                            self.total_frozen_secs += self.freeze_started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                                            self.freeze_started_at = None;
                                            self.game_frozen = false;
                                            self.set_status("已恢复星露谷运行与窗口", false);
                                        }
                                    }
                                }
                                pixel_badge(ui, "❄ 已冻结 · CPU 归零", Color32::from_rgb(64, 142, 204), Color32::WHITE);
                            } else {
                                if pixel_chip_button(ui, "❄ 冻结省电 (CPU 归零)", PixelBtnStyle::Gold).clicked() {
                                    if let Some(proc) = &self.smapi_proc {
                                        if freeze_game_process(proc.pid(), true).is_ok() {
                                            self.game_frozen = true;
                                            self.freeze_started_at = Some(Instant::now());
                                            self.afk_active = false;
                                            self.set_status("已冻结星露谷并隐藏窗口（CPU 归零）", false);
                                        }
                                    }
                                }
                            }
                            if !self.afk_active && !self.game_frozen {
                                ui.label("定时挂机(分):");
                                ui.add(egui::DragValue::new(&mut self.afk_target_minutes).range(1..=600));
                                if pixel_chip_button(ui, "⏱ 开启后台挂机", PixelBtnStyle::Parchment).clicked() {
                                    set_game_window_visible(false);
                                    self.afk_active = true;
                                    self.afk_started_at = Some(Instant::now());
                                    self.set_status(format!("已开启后台挂机（{} 分钟后自动冻结提醒）", self.afk_target_minutes), false);
                                }
                            } else if self.afk_active {
                                if pixel_chip_button(ui, "停止挂机并显示窗口", PixelBtnStyle::Red).clicked() {
                                    set_game_window_visible(true);
                                    self.afk_active = false;
                                }
                                pixel_badge(ui, &format!("⏱ 挂机中 {} / {}分", format_duration_hms(afk_elapsed), self.afk_target_minutes), JUNIMO_SOFT, JUNIMO_GREEN);
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                pixel_badge(ui, &format!("累计冻结 {}", format_duration_hms(total_frozen)), HONEY_SOFT, WOOD_DARK);
                            });
                        });
                    });
                    ui.add_space(gap);
                }

                // ROW 2: Creative 4-Tile Oversized Tactile Launcher Dock (100% flush width, exact equal heights!)
                let dock_w = (total_w - gap * 3.0) / 4.0;
                let dock_h = 64.0;
                let mut jump_view: Option<ActiveView> = None;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    let dock_items = [
                        (
                            ActiveView::Mods,
                            PixelIcon::Chest,
                            "MOD 库",
                            if upd_mods_cnt > 0 {
                                format!("已开 {enabled_mods_cnt} · {upd_mods_cnt} 可更新")
                            } else {
                                format!("已开启 {enabled_mods_cnt} / {total_mods_cnt}")
                            },
                            JUNIMO_GREEN,
                        ),
                        (
                            ActiveView::Editor,
                            PixelIcon::Coin,
                            "上帝编辑",
                            if self.companion.is_live_save_loaded() {
                                "● 实时修改已就绪".to_string()
                            } else {
                                "离线存档可视化编辑".to_string()
                            },
                            HONEY_GOLD,
                        ),
                        (
                            ActiveView::Backup,
                            PixelIcon::SaveBox,
                            "存档备份",
                            format!("已存 {} 份安全快照", self.backups.len()),
                            WOOD_BORDER,
                        ),
                        (
                            ActiveView::P2p,
                            PixelIcon::Coop,
                            "联机大厅",
                            if self.p2p_connected_hint.is_some() {
                                "● 联机通道已连通".to_string()
                            } else {
                                "直连校验 · 好友同玩".to_string()
                            },
                            Color32::from_rgb(64, 142, 204),
                        ),
                    ];
                    for (target, icon, title, sub, accent) in dock_items {
                        let min_pos = ui.cursor().min;
                        metro_tile(ui, dock_w, dock_h, CREAM_CARD, Some(accent), |ui| {
                            ui.horizontal_centered(|ui| {
                                draw_pixel_icon(ui, icon, 3.0);
                                ui.add_space(6.0);
                                ui.vertical(|ui| {
                                    pixel_bold_label(ui, title, 16.0, INK_PRIMARY);
                                    ui.add(egui::Label::new(RichText::new(sub).size(12.0).color(INK_MUTED)).truncate());
                                });
                            });
                        });
                        let resp = ui
                            .interact(
                                egui::Rect::from_min_size(min_pos, Vec2::new(dock_w, dock_h)),
                                egui::Id::new(("home_dock_tile", title)),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            jump_view = Some(target);
                        }
                    }
                });
                if let Some(target) = jump_view {
                    if target == ActiveView::Backup || target == ActiveView::Editor {
                        self.refresh_backups();
                    }
                    self.view = target;
                    self.view_switched_at = Instant::now();
                }

                ui.add_space(gap);

                // ROW 2 (Full 100% Width): Richly Illustrated Stardew Pixel-Art Launch Pipeline Flowchart!
                stardew_stage_flowchart(ui, total_w, stage, is_running, active_cnt, skipped_cnt, err_cnt);
                if is_running || !self.smart_alerts.is_empty() || !self.runtime_status.skipped_mods.is_empty() {
                    ui.add_space(gap);
                    let health = summarize_smapi_health(&self.runtime_status, &self.smart_alerts);
                    let h_col = if health.health_score >= 85 {
                        JUNIMO_GREEN
                    } else if health.health_score >= 60 {
                        HONEY_GOLD
                    } else {
                        BERRY_WARN
                    };
                    metro_tile(ui, total_w, 72.0, CREAM_CARD, Some(h_col), |ui| {
                        ui.horizontal(|ui| {
                            pixel_badge(ui, &format!("SMAPI 健康度 {}分", health.health_score), h_col, Color32::WHITE);
                            pixel_bold_label(ui, &health.headline, 13.5, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                pixel_badge(ui, &format!("正常 {}", health.active_count), JUNIMO_SOFT, JUNIMO_GREEN);
                                pixel_badge(ui, &format!("警告 {}", health.warning_count), HONEY_SOFT, WOOD_DARK);
                                pixel_badge(ui, &format!("异常/跳过 {}", health.error_or_skipped_count), BERRY_SOFT, BERRY_WARN);
                            });
                        });
                        ui.add_space(4.0);
                        let sum_n = (health.active_count + health.warning_count + health.error_or_skipped_count).max(1) as f32;
                        let ratio = (health.active_count as f32 / sum_n).clamp(0.0, 1.0);
                        pixel_progress_bar(ui, ratio, &format!("SMAPI 正常加载率 {:.0}%", ratio * 100.0), h_col);
                    });
                }

                // ROW 3 (Shown while running — Asymmetric Metro 3:2 ratio for Live Perf + Profiler/GMCM!)
                if is_running {
                    ui.add_space(gap);
                    let r3_left = (total_w - gap) * 0.60;
                    let r3_right = total_w - gap - r3_left;
                    let r3_h = 144.0;

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;

                        // Tile 3A (3/5): Live CPU% & RAM MB Telemetry
                        metro_tile(ui, r3_left, r3_h, PARCHMENT_BG, Some(Color32::from_rgb(64, 142, 204)), |ui| {
                            let cpu = self.perf_history.latest.cpu_percent;
                            let mem = self.perf_history.latest.mem_mb;
                            let peak_mem = self.perf_history.peak_mem_mb.max(mem);
                            let proc_cnt = self.perf_history.latest.process_count.max(1);
                            let cpu_color = if cpu >= 140.0 { BERRY_WARN } else if cpu >= 75.0 { HONEY_GOLD } else { JUNIMO_GREEN };
                            let mem_color = Color32::from_rgb(64, 142, 204);

                            ui.horizontal(|ui| {
                                draw_pixel_icon(ui, PixelIcon::Gear, 2.0);
                                pixel_bold_label(ui, "实时性能占用", 15.0, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let proc_lbl = if self.smapi_proc_second.is_some() {
                                        format!("双开 · {proc_cnt} 进程")
                                    } else {
                                        format!("{proc_cnt} 进程")
                                    };
                                    pixel_badge(ui, &proc_lbl, HONEY_SOFT, WOOD_DARK);
                                });
                            });
                            ui.add_space(6.0);
                            let meter_w = ((ui.available_width() - 8.0) / 2.0).max(110.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 8.0;
                                metro_tile(ui, meter_w, 90.0, CREAM_CARD, None, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("CPU").size(12.0).color(INK_MUTED));
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            pixel_bold_label(ui, &format!("{cpu:.1}%"), 18.0, cpu_color);
                                        });
                                    });
                                    let max_cpu = self.perf_history.cpu_points.iter().copied().fold(100.0_f32, f32::max);
                                    pixel_perf_bars(ui, &self.perf_history.cpu_points, max_cpu, cpu_color, 52.0);
                                });
                                metro_tile(ui, meter_w, 90.0, CREAM_CARD, None, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("内存").size(12.0).color(INK_MUTED));
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            let mem_txt = if mem >= 1024.0 {
                                                format!("{:.2} GB", mem / 1024.0)
                                            } else {
                                                format!("{mem:.0} MB")
                                            };
                                            pixel_bold_label(ui, &mem_txt, 18.0, mem_color);
                                        });
                                    });
                                    let max_mem = (peak_mem * 1.15).max(512.0);
                                    pixel_perf_bars(ui, &self.perf_history.mem_points, max_mem, mem_color, 52.0);
                                });
                            });
                        });

                        // Tile 3B (2/5): Visual Mod Profiler (when enabled) or Quick GMCM
                        metro_tile(ui, r3_right, r3_h, PARCHMENT_BG, Some(HONEY_GOLD), |ui| {
                            if self.config.show_mod_profiler {
                                let (live_rows, src_tag) = self.profiler_data.best_live_metrics(4);
                                let (rows, is_weight_mode, badge_txt) = if !live_rows.is_empty() {
                                    (live_rows, false, src_tag)
                                } else {
                                    (estimate_mod_load_weights(&self.mods, 4), true, "负载权重分析")
                                };
                                ui.horizontal(|ui| {
                                    draw_pixel_icon(ui, PixelIcon::Scroll, 1.9);
                                    pixel_bold_label(ui, "Mod 耗时与负载", 14.5, INK_PRIMARY);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        pixel_badge(ui, badge_txt, HONEY_SOFT, WOOD_DARK);
                                    });
                                });
                                ui.add_space(4.0);
                                if rows.is_empty() {
                                    ui.label(RichText::new("当前方案暂无已开启 Mod。").size(12.0).color(INK_MUTED));
                                } else {
                                    let sum_val: f64 = rows.iter().map(|(_, v)| *v).sum::<f64>().max(1.0);
                                    let max_val = rows.first().map(|(_, m)| *m).unwrap_or(1.0).max(0.1);
                                    for (mid, val) in &rows {
                                        let pct = (*val / sum_val * 100.0).min(100.0);
                                        let short_name = truncate_ellipsis(mid.rsplit('.').next().unwrap_or(mid), 14);
                                        let bar_col = if pct >= 40.0 { BERRY_WARN } else if pct >= 22.0 { HONEY_GOLD } else { JUNIMO_GREEN };
                                        let lbl = if is_weight_mode {
                                            format!("{short_name} · {:.1}MB", val)
                                        } else {
                                            format!("{short_name} · {:.0}ms", val)
                                        };
                                        pixel_progress_bar(ui, (*val / max_val) as f32, &lbl, bar_col);
                                        ui.add_space(3.0);
                                    }
                                }
                            } else {
                                pixel_bold_label(ui, "游戏内模组设置", 15.0, INK_PRIMARY);
                                ui.label(RichText::new("已在设置中隐藏 Profiler 图表。").size(12.0).color(INK_MUTED));
                            }
                        });
                    });

                    // Full-width Quick GMCM / Config Mod Picker Bar while running!
                    ui.add_space(gap);
                    let in_game_ready = self.companion.connected || self.runtime_status.game_ready;
                    let mut clicked_cfg_dir: Option<String> = None;
                    metro_tile(ui, total_w, 90.0, PARCHMENT_BG, Some(JUNIMO_GREEN), |ui| {
                        ui.horizontal(|ui| {
                            draw_pixel_icon(ui, PixelIcon::Gear, 2.0);
                            pixel_bold_label(ui, "运行中 · 祝尼魔设置中心", 14.5, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "刷新", PixelBtnStyle::Parchment).clicked() {
                                    self.companion.request_gmcm_mods();
                                    self.companion.force_poll();
                                }
                                if self.gmcm_connected && !self.gmcm_mods.is_empty() {
                                    pixel_badge(ui, &format!("实时同步 · {} 个", self.gmcm_mods.len()), JUNIMO_SOFT, JUNIMO_GREEN);
                                } else if in_game_ready {
                                    pixel_badge(ui, "游戏已就绪 · config.json 快捷调参", JUNIMO_SOFT, JUNIMO_GREEN);
                                } else {
                                    pixel_badge(ui, "等待游戏加载…", HONEY_SOFT, WOOD_DARK);
                                }
                            });
                        });
                        ui.add_space(5.0);
                        if self.gmcm_connected && !self.gmcm_mods.is_empty() {
                            let auto_tr = self.config.auto_translate_zh;
                            egui::ScrollArea::horizontal().id_salt("home_gmcm_h").show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    for gm in &self.gmcm_mods {
                                        let (disp, orig) = self.translator.get_pair(&gm.name, auto_tr);
                                        let btn_txt = match orig {
                                            Some(o) => format!("{disp} ({o})"),
                                            None => disp,
                                        };
                                        if pixel_chip_button(ui, &btn_txt, PixelBtnStyle::Gold).clicked() {
                                            clicked_gmcm = Some((gm.mod_id.clone(), gm.name.clone()));
                                        }
                                    }
                                });
                            });
                        } else if in_game_ready {
                            let cfg_mods: Vec<(String, String)> = self
                                .mods
                                .iter()
                                .filter(|m| m.enabled && !is_smapi_builtin_mod(m) && m.path.join("config.json").is_file())
                                .take(16)
                                .map(|m| (m.dir_name.clone(), m.name.clone()))
                                .collect();
                            if cfg_mods.is_empty() {
                                ui.label(RichText::new("已进入游戏；当前已开启的 Mod 暂无可调参数（若安装了独立设置菜单，可直接在游戏内设置）。").size(12.0).color(INK_MUTED));
                            } else {
                                egui::ScrollArea::horizontal().id_salt("home_gmcm_cfg_fallback").show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        for (dir, name) in cfg_mods {
                                            if pixel_chip_button(ui, &truncate_ellipsis(&name, 16), PixelBtnStyle::Gold).clicked() {
                                                clicked_cfg_dir = Some(dir);
                                            }
                                        }
                                    });
                                });
                            }
                        } else {
                            ui.label(RichText::new("游戏加载完成后，接入祝尼魔设置中心或含 config.json 的 Mod 将立即出现在这里。").size(12.0).color(INK_MUTED));
                        }
                    });
                    if let Some(dir) = clicked_cfg_dir {
                        self.open_unified_mod_settings(&dir);
                    }
                }

                // ROW 4 (Asymmetric Metro 2:3 ratio — SMAPI Core + Save Security, flush 100% width!)
                ui.add_space(gap);
                let r4_left = (total_w - gap) * 0.40;
                let r4_right = total_w - gap - r4_left;
                let r4_h = 98.0;

                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;

                    metro_tile(ui, r4_left, r4_h, PARCHMENT_BG, Some(WOOD_DARK), |ui| {
                        ui.horizontal(|ui| {
                            draw_pixel_icon(ui, PixelIcon::Scroll, 2.0);
                            pixel_bold_label(ui, "SMAPI 核心", 15.0, INK_PRIMARY);
                        });
                        ui.add_space(4.0);
                        let cur = self.paths.smapi_version.as_deref().unwrap_or("未安装");
                        let latest = self.latest_smapi.as_ref().map(|r| r.version.as_str()).unwrap_or("…");
                        ui.label(RichText::new(format!("当前 {cur} · 最新 {latest}")).size(12.5).color(INK_MUTED));
                        ui.add_space(6.0);
                        if self.paths.smapi_bin.is_none() {
                            if pixel_chip_button(ui, "一键安装 SMAPI", PixelBtnStyle::Green).clicked() {
                                self.start_smapi_install();
                            }
                        } else if self.smapi_has_update() {
                            if pixel_chip_button(ui, "一键更新 SMAPI", PixelBtnStyle::Gold).clicked() {
                                self.start_smapi_install();
                            }
                        } else {
                            pixel_badge(ui, "已是最新版 ✓", JUNIMO_SOFT, JUNIMO_GREEN);
                        }
                    });

                    metro_tile(ui, r4_right, r4_h, PARCHMENT_BG, Some(JUNIMO_GREEN), |ui| {
                        ui.horizontal(|ui| {
                            draw_pixel_icon(ui, PixelIcon::SaveBox, 2.0);
                            pixel_bold_label(ui, "存档安全与快照", 15.0, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "立即备份", PixelBtnStyle::Green).clicked() {
                                    self.run_save_backup("首页备份");
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "当前方案：{}  ·  已保存 {} 份本地安全快照（总计 {}）",
                                self.config.backup.tier.label(),
                                self.backups.len(),
                                format_bytes(self.saves_size_bytes)
                            ))
                            .size(12.5)
                            .color(INK_MUTED),
                        );
                    });
                });

                // Smart Alerts Tile (only when alerts exist, full 100% width!)
                let fixable_cnt = self.smart_alerts.iter().filter(|a| !a.resolved && a.fix != AutoFix::None).count();
                if !self.smart_alerts.is_empty() {
                    ui.add_space(gap);
                    stardew_panel(ui, |ui| {
                        ui.set_width(total_w - 28.0);
                        ui.horizontal(|ui| {
                            pixel_bold_label(ui, "诊断提醒", 15.5, INK_PRIMARY);
                            if fixable_cnt > 0
                                && pixel_chip_button(ui, &format!("一键修复 ({fixable_cnt})"), PixelBtnStyle::Green).clicked()
                            {
                                fix_all = true;
                            }
                        });
                        ui.add_space(6.0);
                        for (idx, a) in self.smart_alerts.iter().enumerate().rev().take(5) {
                            ui.horizontal(|ui| {
                                pixel_badge(
                                    ui,
                                    if a.resolved { "已修" } else if a.severity == AlertSeverity::Error { "报错" } else { "提示" },
                                    if a.resolved { JUNIMO_SOFT } else if a.severity == AlertSeverity::Error { BERRY_SOFT } else { HONEY_SOFT },
                                    INK_PRIMARY,
                                );
                                ui.label(&a.title);
                                if !a.resolved && a.fix != AutoFix::None && pixel_chip_button(ui, "修复", PixelBtnStyle::Green).clicked() {
                                    fix_idx = Some(idx);
                                }
                            });
                        }
                    });
                }

                // Animated Terminal Drawer (hidden by default, full 100% width when expanded!)
                let term_h = ui.ctx().animate_value_with_time(
                    egui::Id::new("home_term_drawer_h"),
                    if self.show_terminal_drawer { 215.0 } else { 0.0 },
                    0.24,
                );
                if term_h > 6.0 {
                    ui.add_space(gap);
                    Frame::new()
                        .fill(TERM_BG)
                        .stroke(Stroke::new(2.0_f32, WOOD_BORDER))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(total_w - 24.0);
                            egui::ScrollArea::vertical()
                                .id_salt("home_term_sc")
                                .max_height(term_h)
                                .stick_to_bottom(self.auto_scroll)
                                .show(ui, |ui| {
                                    if self.console_logs.is_empty() {
                                        ui.label(RichText::new("尚未启动游戏").monospace().color(TERM_DIM));
                                    } else {
                                        for line in &self.console_logs {
                                            let c = match line.level {
                                                LogLevel::Error => TERM_RED,
                                                LogLevel::Warn => TERM_GOLD,
                                                LogLevel::Alert => TERM_GREEN,
                                                LogLevel::Trace | LogLevel::Debug => TERM_DIM,
                                                LogLevel::Info => TERM_TEXT,
                                            };
                                            ui.label(RichText::new(&line.raw).monospace().size(12.0).color(c));
                                        }
                                    }
                                });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                pixel_badge(
                                    ui,
                                    if self.config.enable_debug_mode { "Debug Mode 已开启" } else { "Debug Mode 未开启" },
                                    if self.config.enable_debug_mode { JUNIMO_SOFT } else { WARM_SURFACE },
                                    if self.config.enable_debug_mode { JUNIMO_GREEN } else { INK_MUTED },
                                );
                                for (lbl, cmd) in [("补丁诊断", "patch summary"), ("事件列表", "list_items"), ("帮助指令", "help")] {
                                    if pixel_chip_button(ui, lbl, PixelBtnStyle::Parchment).clicked() {
                                        if let Some(p) = self.smapi_proc.as_mut() {
                                            if p.send_command(cmd).is_ok() {
                                                self.push_console_line(&format!("> {cmd}"));
                                            }
                                        }
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                let resp = ui.add_sized(
                                    Vec2::new((ui.available_width() - 80.0).max(140.0), 26.0),
                                    egui::TextEdit::singleline(&mut self.cmd_input).hint_text("SMAPI / Debug 指令…"),
                                );
                                let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                                if (pixel_chip_button(ui, "发送", PixelBtnStyle::Green).clicked() || enter)
                                    && !self.cmd_input.trim().is_empty()
                                {
                                    let cmd = self.cmd_input.trim().to_string();
                                    self.cmd_input.clear();
                                    if let Some(p) = self.smapi_proc.as_mut() {
                                        if p.send_command(&cmd).is_ok() {
                                            self.push_console_line(&format!("> {cmd}"));
                                        }
                                    }
                                }
                            });
                        });
                }
            });

        if let Some((gid, gname)) = clicked_gmcm {
            self.open_unified_mod_settings_by_gmcm_id(&gid, &gname);
        }
        if fix_all {
            self.auto_fix_all_local();
        } else if let Some(i) = fix_idx {
            self.apply_autofix(i);
        }
    }

    /// Mandatory Onboarding Wizard (no skip button, supports importing JunimoBox backup!)
    fn render_onboarding_overlay(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("onboard_bg")))
            .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(36, 16, 8, 185));

        egui::Area::new(egui::Id::new("onboarding_wizard_card"))
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(720.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Junimo, 3.8);
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            pixel_bold_label(ui, "欢迎来到 JunimoBox", 20.0, INK_PRIMARY);
                            ui.label(RichText::new("星露谷物语助手 · 首次配置").size(13.0).color(INK_MUTED));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "导入 JunimoBox 备份", PixelBtnStyle::Gold)
                                .on_hover_text("直接导入之前备份的 config.json，免去重新配置")
                                .clicked()
                            {
                                if let Some(file) = rfd::FileDialog::new()
                                    .set_title("选择 JunimoBox 备份配置 (config.json)")
                                    .add_filter("配置文件", &["json"])
                                    .pick_file()
                                {
                                    match AppConfig::import_from_backup_file(&file) {
                                        Ok(cfg) => {
                                            self.config = cfg;
                                            if let Some(g) = self.config.active_game_dir() {
                                                self.paths = GamePaths::from_game_dir(g);
                                            }
                                            self.reload_mods();
                                            self.refresh_backups();
                                            self.show_onboarding = false;
                                            self.set_status("已成功恢复 JunimoBox 备份配置", false);
                                        }
                                        Err(e) => self.set_status(e, true),
                                    }
                                }
                            }
                        });
                    });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Language / 语言:").size(12.0).color(INK_MUTED));
                        let cur_lang = i18n::active_lang();
                        for lang in AppLang::all() {
                            if pixel_chip_button(
                                ui,
                                lang.label(),
                                if cur_lang == lang { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                            )
                            .clicked()
                            {
                                i18n::set_active_lang(lang);
                                self.config.ui_lang = lang.code().to_string();
                                self.config.save();
                            }
                        }
                    });
                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        for (i, label) in [
                            (0, "1. 游戏与存档"),
                            (1, "2. SMAPI与伴生"),
                            (2, "3. 基础前置 Mod"),
                            (3, "4. 备份与 Nexus"),
                            (4, "5. 性能体检"),
                        ] {
                            let st = if self.onboarding_step == i {
                                PixelBtnStyle::Gold
                            } else if self.onboarding_step > i {
                                PixelBtnStyle::Green
                            } else {
                                PixelBtnStyle::Parchment
                            };
                            if pixel_button_sized(ui, label, st, Vec2::new(131.0, 32.0)).clicked() {
                                self.onboarding_step = i;
                            }
                        }
                    });

                    ui.add_space(10.0);

                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        ui.set_min_height(195.0);
                        match self.onboarding_step {
                            0 => {
                                pixel_bold_label(ui, "确认星露谷游戏与存档目录", 16.0, INK_PRIMARY);
                                ui.add_space(6.0);
                                if let Some(dir) = &self.paths.game_dir {
                                    pixel_badge(ui, "已检测到游戏", JUNIMO_SOFT, JUNIMO_GREEN);
                                    ui.label(dir.display().to_string());
                                } else {
                                    pixel_badge(ui, "未检测到游戏", BERRY_SOFT, BERRY_WARN);
                                }
                                ui.add_space(8.0);
                                ui.horizontal_wrapped(|ui| {
                                    if pixel_button(ui, "+ 添加 Steam 游戏", PixelBtnStyle::Parchment).clicked() {
                                        self.add_game_folder_dialog(GameKind::Steam);
                                        self.env_check_rx = Some(spawn_silent_env_check(
                                            self.paths.game_dir.clone(),
                                            self.library_dir.clone(),
                                        ));
                                    }
                                    if pixel_button(ui, "+ 添加非 Steam 游戏", PixelBtnStyle::Parchment).clicked() {
                                        self.add_game_folder_dialog(GameKind::Standalone);
                                        self.env_check_rx = Some(spawn_silent_env_check(
                                            self.paths.game_dir.clone(),
                                            self.library_dir.clone(),
                                        ));
                                    }
                                    if pixel_button(ui, "+ 添加其他存档位置", PixelBtnStyle::Gold).clicked() {
                                        self.add_extra_save_dir_dialog();
                                    }
                                });
                                if !self.config.extra_save_dirs.is_empty() {
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new(format!(
                                            "已挂载 {} 个额外存档目录",
                                            self.config.extra_save_dirs.len()
                                        ))
                                        .size(12.5)
                                        .color(JUNIMO_GREEN),
                                    );
                                }
                            }
                            1 => {
                                // Auto-detected SMAPI installation & latest version — no manual check needed!
                                pixel_bold_label(ui, "SMAPI 自动检测结果", 16.0, INK_PRIMARY);
                                ui.add_space(8.0);
                                let installed = self.paths.smapi_bin.is_some();
                                let cur = self.paths.smapi_version.as_deref().unwrap_or("未安装");
                                let latest = self
                                    .latest_smapi
                                    .as_ref()
                                    .map(|r| r.version.as_str())
                                    .unwrap_or("自动检测中…");
                                if installed && self.smapi_has_update() {
                                    pixel_badge(ui, &format!("检测到新版本：{cur} → {latest}"), HONEY_SOFT, WOOD_DARK);
                                    ui.add_space(8.0);
                                    if pixel_button(ui, "立即更新 SMAPI", PixelBtnStyle::Green).clicked() {
                                        self.start_smapi_install();
                                    }
                                } else if installed {
                                    let badge_txt = if self.latest_smapi.is_some() {
                                        format!("已安装最新版 SMAPI {cur} ✓")
                                    } else {
                                        format!("已安装 SMAPI {cur} ✓（正在检查更新…）")
                                    };
                                    pixel_badge(ui, &badge_txt, JUNIMO_SOFT, JUNIMO_GREEN);
                                } else {
                                    pixel_badge(ui, &format!("尚未安装 SMAPI（最新 {latest}）"), BERRY_SOFT, BERRY_WARN);
                                    ui.add_space(8.0);
                                    if pixel_button(ui, "一键安装 SMAPI", PixelBtnStyle::Green).clicked() {
                                        self.start_smapi_install();
                                    }
                                }
                                if self.install_rx.is_some() || !self.install_stage.is_empty() {
                                    ui.add_space(8.0);
                                    pixel_progress_bar(ui, self.install_progress, &self.install_stage, JUNIMO_GREEN);
                                }
                                ui.add_space(10.0);
                                stardew_card(ui, HONEY_SOFT, WOOD_BORDER, |ui| {
                                    ui.horizontal(|ui| {
                                        pixel_bold_label(ui, "JunimoBox 伴生 MOD（唯一内置网关）", 14.0, INK_PRIMARY);
                                        match &self.companion_install_status {
                                            CompanionInstallStatus::Installed { has_dll, .. } => {
                                                pixel_badge(
                                                    ui,
                                                    if *has_dll { "已安装至游戏目录 ✓" } else { "已写入清单（待构建 DLL）" },
                                                    JUNIMO_SOFT,
                                                    JUNIMO_GREEN,
                                                );
                                            }
                                            CompanionInstallStatus::NotInstalled { .. } => {
                                                pixel_badge(ui, "未安装", BERRY_SOFT, BERRY_WARN);
                                            }
                                            CompanionInstallStatus::NoGameDir => {
                                                pixel_badge(ui, "请先选择游戏目录", PARCHMENT_DIM, INK_MUTED);
                                            }
                                        }
                                    });
                                    ui.add_space(4.0);
                                    ui.label(
                                        RichText::new("JunimoBox 会同步在所使用的星露谷游戏目录（Mods/JunimoBox.Companion）中直接安装唯一一个伴生 MOD，用于统一承载实时看板、游戏内浮屏、祝尼魔设置中心、截图与实时上帝编辑。此 MOD 不会出现在「MOD 库」管理界面，可随时在「系统设置」中开关或卸载。")
                                            .size(12.0)
                                            .color(INK_PRIMARY),
                                    );
                                    ui.add_space(6.0);
                                    ui.horizontal(|ui| {
                                        if toggle_switch(ui, self.config.enable_companion_mod).clicked() {
                                            self.config.enable_companion_mod = !self.config.enable_companion_mod;
                                            self.config.save();
                                            self.apply_companion_install_toggle();
                                        }
                                        ui.label(
                                            RichText::new(if self.config.enable_companion_mod {
                                                "同步安装伴生 MOD（推荐）"
                                            } else {
                                                "暂不安装伴生 MOD"
                                            })
                                            .size(12.5)
                                            .color(INK_MUTED),
                                        );
                                        if self.config.enable_companion_mod && self.paths.game_dir.is_some() {
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if pixel_chip_button(ui, "立即安装 / 校验", PixelBtnStyle::Green).clicked() {
                                                    self.apply_companion_install_toggle();
                                                }
                                            });
                                        }
                                    });
                                });
                            }
                            2 => {
                                self.render_essentials_checklist_ui(ui, 235.0);
                            }
                            3 => {
                                pixel_bold_label(ui, "备份方案与 Nexus 绑定", 16.0, INK_PRIMARY);
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    for (tier, lbl) in [
                                        (BackupTier::Breeze, "轻量"),
                                        (BackupTier::Harvest, "标准（推荐）"),
                                        (BackupTier::Iridium, "高频"),
                                    ] {
                                        let st = if self.config.backup.tier == tier {
                                            PixelBtnStyle::Green
                                        } else {
                                            PixelBtnStyle::Parchment
                                        };
                                        if pixel_button(ui, lbl, st).clicked() {
                                            self.config.backup.apply_tier(tier);
                                            self.config.save();
                                        }
                                    }
                                });
                                ui.add_space(10.0);
                                ui.horizontal(|ui| {
                                    ui.add_sized(
                                        Vec2::new(280.0, 28.0),
                                        egui::TextEdit::singleline(&mut self.config.nexus_api_key)
                                            .password(true)
                                            .hint_text("可选：Nexus Personal API Key"),
                                    );
                                    if pixel_chip_button(ui, "获取 Key", PixelBtnStyle::Gold).clicked() {
                                        open_url_in_browser("https://www.nexusmods.com/users/myaccount?tab=api");
                                    }
                                    if pixel_chip_button(ui, "注册 NXM ?", PixelBtnStyle::Wood)
                                        .on_hover_text("什么是注册 NXM？\nNXM 是 Nexus Mods 的一键下载协议（nxm://）。\n注册后，在浏览器点击网站上的「Mod Manager Download」即可自动唤起 JunimoBox 下载并安装 Mod，无需手动下载解压。")
                                        .clicked()
                                    {
                                        match register_nxm_protocol() {
                                            Ok(msg) => self.set_status(msg, false),
                                            Err(err) => self.set_status(err, true),
                                        }
                                    }
                                });
                            }
                            _ => {
                                ui.horizontal(|ui| {
                                    pixel_bold_label(ui, "运行环境与磁盘速率体检", 16.0, INK_PRIMARY);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if pixel_chip_button(
                                            ui,
                                            if self.env_check_rx.is_some() { "检测中…" } else { "重新检测" },
                                            PixelBtnStyle::Parchment,
                                        )
                                        .clicked()
                                            && self.env_check_rx.is_none()
                                        {
                                            self.env_report = None;
                                            self.env_check_rx = Some(spawn_silent_env_check(
                                                self.paths.game_dir.clone(),
                                                self.library_dir.clone(),
                                            ));
                                        }
                                    });
                                });
                                ui.add_space(8.0);

                                if let Some(rep) = &self.env_report {
                                    if rep.is_healthy() {
                                        stardew_card(ui, JUNIMO_SOFT, JUNIMO_GREEN, |ui| {
                                            ui.horizontal(|ui| {
                                                pixel_badge(ui, "检测通过 ✓", JUNIMO_GREEN, Color32::WHITE);
                                                pixel_bold_label(ui, "你的电脑性能没有问题", 17.5, JUNIMO_GREEN);
                                            });
                                            ui.add_space(4.0);
                                            ui.label(
                                                RichText::new("本机算力、内存与游戏磁盘连接速率均满足流畅运行星露谷及大型 Mod 整合包的要求。")
                                                    .size(12.5)
                                                    .color(INK_PRIMARY),
                                            );
                                        });
                                    } else {
                                        stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                                            ui.horizontal(|ui| {
                                                pixel_badge(
                                                    ui,
                                                    &format!("发现 {} 项瓶颈", rep.bottlenecks.len()),
                                                    BERRY_WARN,
                                                    Color32::WHITE,
                                                );
                                                pixel_bold_label(
                                                    ui,
                                                    "检测到可能影响游戏体验的环境瓶颈，建议按下方说明优化",
                                                    14.0,
                                                    BERRY_WARN,
                                                );
                                            });
                                        });
                                        ui.add_space(6.0);
                                        egui::ScrollArea::vertical()
                                            .id_salt("onboard_env_issues")
                                            .max_height(145.0)
                                            .show(ui, |ui| {
                                                for issue in &rep.bottlenecks {
                                                    let (bg, border, badge_lbl) = match issue.severity {
                                                        IssueSeverity::Critical => (BERRY_SOFT, BERRY_WARN, "明显瓶颈"),
                                                        IssueSeverity::Warning => (HONEY_SOFT, WOOD_DARK, "建议优化"),
                                                    };
                                                    stardew_card(ui, bg, border, |ui| {
                                                        ui.horizontal(|ui| {
                                                            pixel_badge(ui, badge_lbl, border, Color32::WHITE);
                                                            pixel_bold_label(ui, &issue.title, 13.5, INK_PRIMARY);
                                                        });
                                                        ui.label(RichText::new(&issue.detail).size(12.0).color(INK_MUTED));
                                                        ui.label(
                                                            RichText::new(format!("优化建议：{}", issue.suggestion))
                                                                .size(12.0)
                                                                .color(INK_PRIMARY),
                                                        );
                                                    });
                                                    ui.add_space(4.0);
                                                }
                                            });
                                    }

                                    ui.add_space(8.0);
                                    let ram_str = rep
                                        .total_ram_gb
                                        .map(|g| format!("{g:.1} GB"))
                                        .unwrap_or_else(|| "未知".into());
                                    let storage_str = if let Some(st) = &rep.storage {
                                        let io_part = match (st.read_mb_s, st.write_mb_s) {
                                            (Some(r), Some(w)) => format!("读取 {r:.0} MB/s · 写入 {w:.0} MB/s"),
                                            (Some(r), None) => format!("读取 {r:.0} MB/s"),
                                            _ => "只读卷".into(),
                                        };
                                        let free_part = st
                                            .free_gb
                                            .map(|f| format!("剩余 {f:.1} GB"))
                                            .unwrap_or_default();
                                        format!("{} · {} · {}", st.link_speed_label, io_part, free_part)
                                    } else {
                                        "未检测到磁盘信息".into()
                                    };
                                    ui.label(
                                        RichText::new(format!(
                                            "硬件概况：{} 核 CPU · {} 内存 · {}",
                                            rep.cpu_cores, ram_str, storage_str
                                        ))
                                        .size(12.0)
                                        .color(INK_MUTED),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new("正在后台静默检测本机性能与游戏磁盘连接速率，请稍候…")
                                            .size(13.5)
                                            .color(INK_MUTED),
                                    );
                                }
                            }
                        }
                    });

                    ui.add_space(10.0);

                    // Mandatory progression (no skip button!)
                    ui.horizontal(|ui| {
                        if self.onboarding_step > 0
                            && pixel_button(ui, "← 上一步", PixelBtnStyle::Parchment).clicked()
                        {
                            self.onboarding_step -= 1;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if self.onboarding_step < 4 {
                                if pixel_button(ui, "下一步 →", PixelBtnStyle::Green).clicked() {
                                    self.onboarding_step += 1;
                                }
                            } else if pixel_button(ui, "完成配置", PixelBtnStyle::Green).clicked() {
                                self.config.onboarding_dismissed = true;
                                self.config.save();
                                self.apply_companion_install_toggle();
                                self.show_onboarding = false;
                            }
                        });
                    });
                });
            });
    }

    /// Compressed, high-density-content MOD Library with Grid/List mode, Nexus thumbnails, categories,
    /// merged Chinese translations, custom search box, square "查更新" & "添加" buttons, and inline flowchart chain!
    fn render_mods_view(&mut self, ui: &mut egui::Ui) {
        let visible_mods_iter = || {
            self.mods
                .iter()
                .filter(|m| !is_smapi_builtin_mod(m))
        };
        let main_mods_iter = || {
            visible_mods_iter().filter(|m| m.category != ModCategory::Framework && !m.is_unmatched_translation)
        };
        let total = main_mods_iter().count();
        let enabled_cnt = main_mods_iter().filter(|m| m.enabled).count();
        let issue_cnt = visible_mods_iter().filter(|m| !m.missing_deps.is_empty()).count();
        let upd_cnt = visible_mods_iter()
            .filter(|m| self.available_updates.contains_key(&m.dir_name))
            .count();

        let _gap = 8.0;

        // ROW 1: Unified Page Header Banner (1:1 identical title style across all views!)
        let mut do_check_upd = false;
        let mut do_open_add = false;
        page_header_banner(
            ui,
            PixelIcon::Chest,
            "MOD 库",
            "磁贴管理 · 汉化合并 · 依赖检查",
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
            self.set_status("正在后台静默查更新…", false);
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
                "汉化校验 (i18n)",
                if self.mods_sub_tab == 2 { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
            )
            .clicked()
            {
                self.mods_sub_tab = 2;
                if !self.i18n_audit_scanned {
                    let pairs: Vec<(String, PathBuf)> = self.mods.iter().map(|m| (m.name.clone(), m.path.clone())).collect();
                    self.i18n_audit_reports = scan_all_mods_i18n(&pairs);
                    self.i18n_audit_scanned = true;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let syncing = self.compat_sync_rx.is_some();
                if pixel_chip_button(
                    ui,
                    if syncing { "同步兼容性库…" } else { "同步 SMAPI 兼容性库" },
                    PixelBtnStyle::Gold,
                )
                .clicked()
                    && !syncing
                {
                    self.compat_sync_rx = Some(spawn_sync_compat_db());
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

        // SMAPI Compatibility List Alert Banner
        let compat_flagged: usize = self
            .mods
            .iter()
            .filter(|m| self.compat_db.lookup_any(&m.unique_ids).is_some())
            .count();
        if compat_flagged > 0 {
            stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_badge(ui, "SMAPI 兼容性预警", BERRY_WARN, Color32::WHITE);
                    ui.label(
                        RichText::new(format!(
                            "检测到 {compat_flagged} 个 Mod 在兼容性数据库中被标记为「已失效 / 已废弃 / 需非官方更新」，已在下方卡片标出。"
                        ))
                        .size(12.0)
                        .color(INK_PRIMARY),
                    );
                });
            });
            ui.add_space(6.0);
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
                    ui.label("文档库:");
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

                    ui.label("隔离方案:");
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
                    if pixel_chip_button(ui, "全开", PixelBtnStyle::Green).clicked() {
                        self.profiles.active_mut().enabled_mods =
                            self.mods.iter().map(|m| m.dir_name.clone()).collect();
                        self.profiles.save();
                        need_reload = true;
                    }
                    if pixel_chip_button(ui, "全关", PixelBtnStyle::Parchment).clicked() {
                        self.profiles.active_mut().enabled_mods.clear();
                        self.profiles.save();
                        need_reload = true;
                    }
                });

                if self.show_new_profile_bar {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            Vec2::new(190.0, 26.0),
                            egui::TextEdit::singleline(&mut self.new_profile_name).hint_text("新方案名称"),
                        );
                        ui.checkbox(&mut self.new_profile_copy_current, "复制当前启用项");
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

        ui.add_space(8.0);

        // 4 Big-Number KPI Cards (Title Top-Left, Big 26px Number Bottom-Right!)
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let kpi_w = ((ui.available_width() - 24.0) / 4.0).max(110.0);
            if pixel_kpi_card(ui, "Mod 总数", &format!("{total}"), WOOD_DARK, self.filter == FilterTab::All, kpi_w).clicked() {
                self.filter = FilterTab::All;
            }
            if pixel_kpi_card(ui, "已开启", &format!("{enabled_cnt}"), JUNIMO_GREEN, self.filter == FilterTab::Enabled, kpi_w).clicked() {
                self.filter = FilterTab::Enabled;
            }
            if pixel_kpi_card(
                ui,
                "异常/冲突",
                &format!("{}", issue_cnt + self.conflicts.len()),
                if issue_cnt + self.conflicts.len() > 0 { BERRY_WARN } else { WOOD_DARK },
                self.filter == FilterTab::Issues,
                kpi_w,
            )
            .clicked()
            {
                self.filter = FilterTab::Issues;
            }
            if pixel_kpi_card(
                ui,
                "可更新",
                &format!("{upd_cnt}"),
                if upd_cnt > 0 { HONEY_GOLD } else { WOOD_DARK },
                self.filter == FilterTab::Updatable,
                kpi_w,
            )
            .clicked()
            {
                self.filter = FilterTab::Updatable;
            }
        });

        if !self.conflicts.is_empty() {
            ui.add_space(6.0);
            stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                ui.label(
                    RichText::new(format!("⚠ 检测到 {} 处 Mod 排斥冲突（{} ⇄ {}）", self.conflicts.len(), self.conflicts[0].mod_a, self.conflicts[0].mod_b))
                        .size(12.5)
                        .color(BERRY_WARN),
                );
            });
        }

        ui.add_space(8.0);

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
                    FilterTab::Disabled => !m.enabled,
                    FilterTab::Issues => !m.missing_deps.is_empty(),
                    FilterTab::Updatable => self.available_updates.contains_key(&m.dir_name),
                };
                let cat_ok = self.category_filter.map(|c| m.category == c).unwrap_or(true);
                let q_ok = query.is_empty()
                    || m.name.to_lowercase().contains(&query)
                    || m.author.to_lowercase().contains(&query)
                    || m.dir_name.to_lowercase().contains(&query);
                tab_ok && cat_ok && q_ok
            })
            .map(|(i, _)| i)
            .collect();

        // System / Core Framework Mods (placed in discreet bottom collapsible area)
        let framework_indices: Vec<usize> = self
            .mods
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                !is_smapi_builtin_mod(m)
                    && m.category == ModCategory::Framework
                    && (query.is_empty()
                        || m.name.to_lowercase().contains(&query)
                        || m.author.to_lowercase().contains(&query)
                        || m.dir_name.to_lowercase().contains(&query))
            })
            .map(|(i, _)| i)
            .collect();

        let mut action_toggle: Option<usize> = None;
        let mut action_delete: Option<usize> = None;
        let mut action_update: Option<(String, Option<u64>)> = None;
        let mut action_skin: Option<(String, PathBuf)> = None;
        let action_config: Option<String> = None;
        let mut action_mod_settings: Option<String> = None;
        let mut chain_enable_dir: Option<String> = None;
        let mut chain_install_dep: Option<(String, Option<u64>)> = None;

        let total_filtered = filtered.len();
        egui::ScrollArea::vertical()
            .id_salt("mods_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if filtered.is_empty() {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new("暂无匹配 Mod，点击右上角「添加」或直接拖入文件").color(INK_MUTED));
                    });
                    return;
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
                        let est_row_h = if any_thumb_in_row { 206.0 } else { 134.0 };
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
                                let has_upd = self.available_updates.get(&m.dir_name).is_some();
                                let cat_color = category_color(m.category);
                                let fill = if m.enabled { CREAM_CARD } else { PARCHMENT_DIM };
                                let (disp_name, orig_name) = self.translator.get_pair(&m.name, self.config.auto_translate_zh);

                                metro_tile(ui, tile_w, tile_h, fill, Some(cat_color), |ui| {
                                    // Optional Nexus Cover Art Banner
                                    if let Some(tex) = m.nexus_id.and_then(|id| self.thumb_textures.get(&id)) {
                                        let img_w = ui.available_width();
                                        ui.image((tex.id(), Vec2::new(img_w, 72.0)));
                                        ui.add_space(4.0);
                                    }

                                    // Zone 1: Toggle + Category + Status Badges
                                    ui.horizontal(|ui| {
                                        if toggle_switch(ui, m.enabled).clicked() {
                                            action_toggle = Some(idx);
                                        }
                                        pixel_badge(ui, m.category.label(), cat_color, Color32::WHITE);
                                        if !m.translations.is_empty() {
                                            pixel_badge(ui, "含汉化", JUNIMO_SOFT, JUNIMO_GREEN);
                                        }
                                        if has_upd {
                                            pixel_badge(ui, "可更新", HONEY_SOFT, WOOD_DARK);
                                        }
                                        if !m.missing_deps.is_empty() {
                                            pixel_badge(ui, "缺前置", BERRY_SOFT, BERRY_WARN);
                                        }
                                        if let Some(ce) = self.compat_db.lookup_any(&m.unique_ids) {
                                            let (bg, fg) = match ce.status {
                                                CompatStatus::Broken => (BERRY_WARN, Color32::WHITE),
                                                CompatStatus::Obsolete => (HONEY_SOFT, WOOD_DARK),
                                                CompatStatus::UnofficialUpdate => (Color32::from_rgb(218, 232, 250), Color32::from_rgb(28, 72, 148)),
                                                CompatStatus::Ok => (JUNIMO_SOFT, JUNIMO_GREEN),
                                            };
                                            pixel_badge(ui, ce.status.label_cn(), bg, fg)
                                                .on_hover_text(format!("{}
{}", ce.name, ce.summary));
                                        }
                                    });

                                    ui.add_space(4.0);

                                    // Zone 2: Bold Title (truncated cleanly) + Distinct-Color Original English Name + Version/Author
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(&disp_name)
                                                .size(14.5)
                                                .strong()
                                                .color(if m.enabled { INK_PRIMARY } else { INK_MUTED }),
                                        )
                                        .truncate(),
                                    )
                                    .on_hover_text(&m.name);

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

                                    // Zone 3: Action Chips pinned cleanly at bottom (explicit spacer keeps the
                                    // 28px chip row fully inside the tile's clip rect).
                                    let chip_row_h = 28.0;
                                    let spare = ui.available_height() - chip_row_h;
                                    if spare > 0.0 {
                                        ui.add_space(spare);
                                    }
                                    {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 4.0;
                                            if pixel_chip_button(ui, "设置", PixelBtnStyle::Wood).clicked() {
                                                action_mod_settings = Some(m.dir_name.clone());
                                            }
                                            let chain_open = self.expanded_chain_dir.as_deref() == Some(m.dir_name.as_str());
                                            if pixel_chip_button(ui, if chain_open { "收起" } else { "链条" }, PixelBtnStyle::Parchment).clicked() {
                                                self.expanded_chain_dir = if chain_open { None } else { Some(m.dir_name.clone()) };
                                            }
                                            if mod_has_previewable_skins(&m.path)
                                                && pixel_chip_button(ui, "皮肤", PixelBtnStyle::Gold).clicked()
                                            {
                                                action_skin = Some((m.name.clone(), m.path.clone()));
                                            }
                                            if let Some(nid) = m.nexus_id {
                                                if pixel_chip_button(ui, "更新", PixelBtnStyle::Green).clicked() {
                                                    action_update = Some((m.name.clone(), Some(nid)));
                                                }
                                            }
                                            if self.confirm_delete.as_deref() == Some(m.dir_name.as_str()) {
                                                if pixel_chip_button(ui, "确认", PixelBtnStyle::Red).clicked() {
                                                    action_delete = Some(idx);
                                                }
                                            } else if pixel_chip_button(ui, "删", PixelBtnStyle::Red).clicked() {
                                                self.confirm_delete = Some(m.dir_name.clone());
                                            }
                                        });
                                    }
                                });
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
                        let fill = if m.enabled { CREAM_CARD } else { PARCHMENT_DIM };

                        stardew_mod_card(ui, fill, WOOD_BORDER, cat_color, |ui| {
                            ui.horizontal(|ui| {
                                if toggle_switch(ui, m.enabled).clicked() {
                                    action_toggle = Some(idx);
                                }
                                ui.add_space(4.0);
                                ui.vertical(|ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        let (display_name, orig_name) = self.translator.get_pair(&m.name, self.config.auto_translate_zh);
                                        pixel_bold_label(ui, &display_name, 14.5, if m.enabled { INK_PRIMARY } else { INK_MUTED });
                                        if let Some(orig) = orig_name {
                                            ui.label(RichText::new(orig).size(11.5).color(Color32::from_rgb(138, 96, 56)));
                                        }
                                        pixel_badge(ui, m.category.label(), cat_color, Color32::WHITE);
                                        if !m.translations.is_empty() {
                                            pixel_badge(ui, "含汉化", JUNIMO_SOFT, JUNIMO_GREEN);
                                        }
                                        if !m.missing_deps.is_empty() {
                                            pixel_badge(ui, "缺前置", BERRY_SOFT, BERRY_WARN);
                                        }
                                    });
                                    ui.label(RichText::new(format!("v{} · {}", m.version, m.author)).size(12.0).color(INK_MUTED));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if self.confirm_delete.as_deref() == Some(m.dir_name.as_str()) {
                                        if pixel_chip_button(ui, "确认删", PixelBtnStyle::Red).clicked() {
                                            action_delete = Some(idx);
                                        }
                                    } else if pixel_chip_button(ui, "删除", PixelBtnStyle::Red).clicked() {
                                        self.confirm_delete = Some(m.dir_name.clone());
                                    }
                                    if pixel_chip_button(ui, "设置", PixelBtnStyle::Wood).clicked() {
                                        action_mod_settings = Some(m.dir_name.clone());
                                    }
                                    let chain_open = self.expanded_chain_dir.as_deref() == Some(m.dir_name.as_str());
                                    if pixel_chip_button(ui, if chain_open { "收起链条" } else { "链条" }, PixelBtnStyle::Parchment).clicked() {
                                        self.expanded_chain_dir = if chain_open { None } else { Some(m.dir_name.clone()) };
                                    }
                                    if mod_has_previewable_skins(&m.path)
                                        && pixel_chip_button(ui, "皮肤", PixelBtnStyle::Gold).clicked()
                                    {
                                        action_skin = Some((m.name.clone(), m.path.clone()));
                                    }
                                });
                            });
                        });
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
                                    .on_hover_text("一键检查并安装 Content Patcher、SpaceCore、FTM、AT、FS、MEEP 等常用底层前置")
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
                                    RichText::new("当前尚未安装底层前置框架，可点击右侧「基础前置安装」一键补齐。")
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
                                                if self.confirm_delete.as_deref() == Some(m.dir_name.as_str()) {
                                                    if pixel_chip_button(ui, "确认删", PixelBtnStyle::Red).clicked() {
                                                        action_delete = Some(idx);
                                                    }
                                                } else if pixel_chip_button(ui, "删除", PixelBtnStyle::Red).clicked() {
                                                    self.confirm_delete = Some(m.dir_name.clone());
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
        if let Some(dir) = action_mod_settings {
            self.open_unified_mod_settings(&dir);
        }
        if let Some(dir) = action_config {
            self.open_mod_in_editor(&dir);
        }
        if let Some((name, nid)) = action_update {
            self.trigger_mod_update(name, nid);
        }
        if let Some(idx) = action_toggle {
            let dir = self.mods[idx].dir_name.clone();
            let next = !self.mods[idx].enabled;
            self.profiles.set_enabled_in_active(&dir, next);
            self.reload_mods();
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
                        pixel_badge(ui, "自动保护今日存档", JUNIMO_SOFT, JUNIMO_GREEN);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "刷新检测", PixelBtnStyle::Parchment).clicked() {
                                self.refresh_backups();
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("直接利用星露谷原生 _old 昨日存档，一键回到昨天（回档前会自动备份今日存档，随时可恢复）。")
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                    ui.add_space(6.0);
                    if self.yesterday_saves.is_empty() {
                        ui.label(RichText::new("当前未检测到含 _old 昨日记录的本地存档。").size(12.5).color(INK_MUTED));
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
                        pixel_badge(ui, "瘦身前自动备份", JUNIMO_SOFT, JUNIMO_GREEN);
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
                                changed |= ui.checkbox(&mut self.config.backup.on_launch, "启动前").changed();
                                changed |= ui.checkbox(&mut self.config.backup.on_mod_action, "Mod变动前").changed();
                                changed |= ui.checkbox(&mut self.config.backup.periodic_enabled, "定时").changed();
                                if self.config.backup.periodic_enabled {
                                    changed |= ui
                                        .add(egui::DragValue::new(&mut self.config.backup.periodic_minutes).range(5..=60).suffix("分"))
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
                            if ui.add(egui::Slider::new(&mut keep, 3..=30).suffix(" 份")).changed() {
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
                    let is_mod = p.file_name().and_then(|s| s.to_str()).map(|n| n.starts_with("ModData_")).unwrap_or(false);
                    if is_mod {
                        if let Ok(cnt) = restore_mod_data_backup(&p, &self.library_dir) {
                            self.reload_mods();
                            self.set_status(format!("已还原 {cnt} 个 Mod 文件"), false);
                        }
                    } else if let Some(saves_dir) = stardew_saves_dir() {
                        let r = self.config.backup_root_dir();
                        if restore_save_backup(&p, &saves_dir, &r, &self.config.backup).is_ok() {
                            self.refresh_backups();
                            self.set_status("存档已回滚", false);
                        }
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
                if self.config.god_mode_enabled {
                    if pixel_button(ui, "关闭上帝模式", PixelBtnStyle::Red).clicked() {
                        self.config.god_mode_enabled = false;
                        self.config.save();
                        self.set_status("已关闭上帝模式", false);
                    }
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
                        RichText::new("为保护原版探索与农场养成乐趣，上帝模式默认关闭。开启后可实时修改金币、技能、时间，并通过伴生 MOD 直接向游戏背包发放任意物品。")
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
                            RichText::new("无需关闭游戏，修改通过统一网关在下一帧游戏循环直接生效。")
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
                            RichText::new("游戏未载入存档，当前编辑将写入本地存档 XML；启动游戏进入存档后将自动切换为实时修改。")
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
                        for (lbl, val) in [
                            ("耕种", &mut fields.farming_level),
                            ("采矿", &mut fields.mining_level),
                            ("采集", &mut fields.foraging_level),
                            ("钓鱼", &mut fields.fishing_level),
                            ("战斗", &mut fields.combat_level),
                        ] {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(lbl).size(14.0));
                                if pixel_chip_button(ui, "-", PixelBtnStyle::Parchment).clicked() {
                                    *val = (*val - 1).clamp(0, 10);
                                }
                                pixel_badge(ui, &format!("Lv.{val}"), HONEY_SOFT, INK_PRIMARY);
                                if pixel_chip_button(ui, "+", PixelBtnStyle::Green).clicked() {
                                    *val = (*val + 1).clamp(0, 10);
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
                            ui.label("主角:");
                            ui.text_edit_singleline(&mut fields.player_name);
                        });
                        ui.horizontal(|ui| {
                            ui.label("农场:");
                            ui.text_edit_singleline(&mut fields.farm_name);
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("体力上限:");
                            ui.add(egui::DragValue::new(&mut fields.max_stamina).range(100..=2000));
                            ui.label("生命上限:");
                            ui.add(egui::DragValue::new(&mut fields.max_health).range(100..=2000));
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("背包:");
                            for n in [12, 24, 36] {
                                let st = if fields.max_items == n { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment };
                                if pixel_chip_button(ui, &format!("{n}格"), st).clicked() {
                                    fields.max_items = n;
                                    if is_live {
                                        quick_live_payload = Some(GodEditPayload {
                                            max_items: Some(n),
                                            ..Default::default()
                                        });
                                    }
                                }
                            }
                        });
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
                                pixel_badge(ui, "自动备份", JUNIMO_SOFT, JUNIMO_GREEN);
                            }
                        });
                    });

                    if is_live {
                        ui.add_space(10.0);
                        stardew_panel(ui, |ui| {
                            pixel_bold_label(ui, "实时世界控制（UpdateTicked）", 15.0, INK_PRIMARY);
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label("冻结时间:");
                                if toggle_switch(ui, self.live_god_freeze_time).clicked() {
                                    self.live_god_freeze_time = !self.live_god_freeze_time;
                                    self.companion
                                        .send_command("set_freeze_time", Some(self.live_god_freeze_time));
                                }
                                ui.add_space(8.0);
                                ui.label("齐钻:");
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
                                ui.label("跳转时间:");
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
                                ui.label("明日天气:");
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
                ui.label("选择 Mod:");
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
                    render_json_visual_fields(ui, &mut val, "");
                });
                ui.add_space(8.0);
                if pixel_button(ui, "保存配置", PixelBtnStyle::Green).clicked() {
                    if save_mod_config_json(&path, &val).is_ok() {
                        self.set_status("config.json 已保存", false);
                    }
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

    /// Guided, Minimal-Text P2P Co-op Flow (no boring form!)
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
            })
            .collect()
    }

    fn render_p2p_view(&mut self, ui: &mut egui::Ui) {
        page_header_banner(
            ui,
            PixelIcon::Coop,
            "联机",
            "JunimoBox 专属直连 · 自动交换双方 Mod 清单校验差异",
            |_| {},
        );

        egui::ScrollArea::vertical().show(ui, |ui| {
            let full_w = ui.available_width().max(480.0);
            let gap = 8.0;

            metro_tile(ui, full_w, 46.0, HONEY_SOFT, Some(WOOD_BORDER), |ui| {
                ui.horizontal_centered(|ui| {
                    ui.label(
                        RichText::new("★ 双方均需打开 JunimoBox「联机」：连接建立时自动交换已启用 Mod 清单校验差异，无需游戏内二次插件检查。")
                            .size(12.5)
                            .color(WOOD_DARK),
                    );
                });
            });
            ui.add_space(gap);

            if self.p2p_role.is_none() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    let half = (full_w - gap) * 0.5;
                    for (role, title, sub) in [
                        (P2pRole::Host, "我要建房（房主）", "生成 JunimoBox 联机码发给好友"),
                        (P2pRole::Guest, "我要加入（好友）", "填入房主 JunimoBox 联机码直连"),
                    ] {
                        let tile_min = ui.cursor().min;
                        metro_tile(ui, half, 152.0, CREAM_CARD, Some(WOOD_BORDER), |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add_space(12.0);
                                draw_pixel_icon(ui, PixelIcon::Coop, 3.8);
                                ui.add_space(8.0);
                                pixel_bold_label(ui, title, 18.0, INK_PRIMARY);
                                ui.add_space(4.0);
                                ui.label(RichText::new(sub).size(13.0).color(INK_MUTED));
                            });
                        });
                        let resp = ui.interact(
                            egui::Rect::from_min_size(tile_min, Vec2::new(half, 152.0)),
                            egui::Id::new(("p2p_role_card", title)),
                            egui::Sense::click(),
                        ).on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            let local_mods = self.build_local_peer_mods();
                            self.p2p_role = Some(role);
                            self.p2p_my_code.clear();
                            self.p2p_connected_hint = None;
                            self.peer_mods = None;
                            self.p2p_status = "正在探测公网地址…".into();
                            self.p2p_handle = Some(start_p2p_session(role, None, local_mods));
                        }
                    }
                });
                return;
            }

            stardew_panel(ui, |ui| {
                ui.horizontal(|ui| {
                    let role_txt = if self.p2p_role == Some(P2pRole::Host) { "房主模式" } else { "好友模式" };
                    pixel_bold_label(ui, role_txt, 17.0, INK_PRIMARY);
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
                        }
                    });
                });

                ui.add_space(12.0);

                if !self.p2p_my_code.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label("1. 发给对方:");
                        ui.add_sized(Vec2::new(260.0, 28.0), egui::TextEdit::singleline(&mut self.p2p_my_code));
                        if pixel_button(ui, "复制联机码", PixelBtnStyle::Gold).clicked() {
                            ui.ctx().copy_text(self.p2p_my_code.clone());
                            self.set_status("已复制 JunimoBox 联机码", false);
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label("2. 填入对方:");
                        ui.add_sized(
                            Vec2::new(260.0, 28.0),
                            egui::TextEdit::singleline(&mut self.p2p_peer_input).hint_text("粘贴对方 JunimoBox 联机码…"),
                        );
                        if pixel_button(ui, "开始直连", PixelBtnStyle::Green).clicked() {
                            if let Some(addr) = decode_peer_code(&self.p2p_peer_input) {
                                if let Some(h) = &self.p2p_handle {
                                    h.set_peer(addr);
                                }
                            } else {
                                self.set_status("联机码格式无效", true);
                            }
                        }
                    });
                }

                ui.add_space(12.0);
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

            // Host Mutual-Consent Banner for Incoming P2P UDP Mod Transfer Request
            if let Some(req_ids) = self.p2p_incoming_sync_req.clone() {
                ui.add_space(10.0);
                stardew_card(ui, HONEY_SOFT, JUNIMO_GREEN, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_badge(ui, "P2P 直连同步请求", JUNIMO_GREEN, Color32::WHITE);
                        pixel_bold_label(
                            ui,
                            &format!("对方请求通过 P2P UDP 直连获取 {} 个缺失 Mod，是否同意发送？", req_ids.len()),
                            14.0,
                            INK_PRIMARY,
                        );
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if pixel_button(ui, "同意并 P2P 直连发送", PixelBtnStyle::Green).clicked() {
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
                                h.approve_mod_sync(to_send);
                            }
                            self.p2p_incoming_sync_req = None;
                        }
                        if pixel_button(ui, "拒绝", PixelBtnStyle::Red).clicked() {
                            if let Some(h) = &self.p2p_handle {
                                h.reject_mod_sync();
                            }
                            self.p2p_incoming_sync_req = None;
                        }
                    });
                });
            }

            if let Some((ref mname, ratio, sending)) = self.p2p_transfer_progress.clone() {
                ui.add_space(8.0);
                let dir_txt = if sending { "P2P 直连发送中" } else { "P2P 直连接收中" };
                pixel_progress_bar(ui, ratio, &format!("{dir_txt}：{mname} ({:.0}%)", ratio * 100.0), JUNIMO_GREEN);
            }

            // Clean-room JunimoBox-to-JunimoBox Mod Consistency Checker!
            if let Some(remote_mods) = self.peer_mods.clone() {
                ui.add_space(12.0);
                let local_mods = self.build_local_peer_mods();
                let diff = compute_mod_diff(&local_mods, &remote_mods);

                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Chest, 2.2);
                        pixel_bold_label(ui, "双方 Mod 一致性校验", 16.0, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if diff.is_identical() {
                                pixel_badge(ui, &format!("✓ 完全一致 ({} 个)", local_mods.len()), JUNIMO_SOFT, JUNIMO_GREEN);
                            } else {
                                if pixel_chip_button(ui, "一键对齐本地开关", PixelBtnStyle::Gold).clicked() {
                                    self.align_local_profile_to_remote(&remote_mods);
                                }
                                if !diff.missing_locally.is_empty() {
                                    if pixel_chip_button(
                                        ui,
                                        &format!("P2P 直连拉取缺失 ({})", diff.missing_locally.len()),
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
                                            h.request_mod_sync(req_ids);
                                        }
                                    }
                                }
                                pixel_badge(
                                    ui,
                                    &format!(
                                        "缺 {} · 多 {} · 版本差 {}",
                                        diff.missing_locally.len(),
                                        diff.extra_locally.len(),
                                        diff.version_mismatch.len()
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
                            RichText::new("双方 JunimoBox 已启用的 Mod 清单完全一致，现在可以直接进游戏联机。")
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
                                        self.set_status("缺失 Mod 未包含 Nexus ID，请让对方导出预设包导入", true);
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
                    ui.add_sized(Vec2::new(190.0, 28.0), egui::TextEdit::singleline(&mut self.new_preset_name).hint_text("预设名称"));
                    ui.add_sized(Vec2::new(200.0, 28.0), egui::TextEdit::singleline(&mut self.new_preset_desc).hint_text("简短备注"));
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
                            if ui.checkbox(&mut c, &m.name).changed() {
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
                    ui.add_sized(Vec2::new(ui.available_width() - 220.0, 28.0), egui::TextEdit::singleline(&mut self.preset_import_code).hint_text("粘贴分享码导入…"));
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

    fn render_guide_view(&mut self, ui: &mut egui::Ui) {
        page_header_banner(
            ui,
            PixelIcon::Gear,
            "系统设置",
            "便携模式 · 多游戏与存档路径 · Nexus 协议",
            |ui| {
                if pixel_button(ui, "Nexus 主页 ↗", PixelBtnStyle::Parchment)
                    .on_hover_text("打开 JunimoBox Nexus Mods 官方页面 (#56529)")
                    .clicked()
                {
                    open_url_in_browser(JUNIMOBOX_NEXUS_MOD_URL);
                }
                if pixel_button(ui, "重新打开开机引导", PixelBtnStyle::Gold).clicked() {
                    self.onboarding_step = 0;
                    self.show_onboarding = true;
                }
            },
        );
        egui::ScrollArea::vertical().show(ui, |ui| {
            stardew_panel(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_bold_label(ui, "界面语言 (Language)", 15.5, INK_PRIMARY);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let cur_lang = i18n::active_lang();
                        for lang in [AppLang::En, AppLang::ZhHant, AppLang::ZhHans] {
                            if pixel_chip_button(
                                ui,
                                lang.label(),
                                if cur_lang == lang { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                            )
                            .clicked()
                            {
                                i18n::set_active_lang(lang);
                                self.config.ui_lang = lang.code().to_string();
                                if lang == AppLang::En {
                                    self.wiki.lang = WikiLang::En;
                                    self.config.wiki_lang = "en".to_string();
                                } else {
                                    self.wiki.lang = WikiLang::Zh;
                                    self.config.wiki_lang = "zh".to_string();
                                }
                                self.config.save();
                            }
                        }
                    });
                });
            });
            ui.add_space(10.0);
            self.render_companion_settings_panel(ui);
            ui.add_space(10.0);
            self.render_theme_settings_panel(ui);
            ui.add_space(10.0);
            self.render_vfs_and_shortlink_panel(ui);
            ui.add_space(10.0);
            self.render_app_log_and_rollback_panel(ui);
            ui.add_space(10.0);
            self.render_cloud_sync_panel(ui);
            ui.add_space(10.0);
            stardew_panel(ui, |ui| {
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
                                        format!("配置、方案与备份已优雅保存在应用包内部：\n{}\n在 macOS 上无需新建外部文件夹，直接拷贝 JunimoBox.app 即可随插随玩。", dir.display()),
                                        false,
                                    );
                                }
                                Err(e) => self.show_important_notice("开启便携模式失败", e, true),
                            }
                        }
                    });
                });
            });
            ui.add_space(10.0);
            stardew_panel(ui, |ui| {
                ui.horizontal(|ui| {
                    pixel_bold_label(ui, "启动游戏自动切换英文输入法", 15.5, INK_PRIMARY);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, self.config.auto_switch_english_ime).clicked() {
                            self.config.auto_switch_english_ime = !self.config.auto_switch_english_ime;
                            self.config.save();
                        }
                        ui.label(
                            RichText::new(if self.config.auto_switch_english_ime {
                                "已开启（启动时自动切回 ABC / 英文，防拼音误触）"
                            } else {
                                "已关闭（保持当前输入法）"
                            })
                            .size(12.5)
                            .color(INK_MUTED),
                        );
                    });
                });
            });
            ui.add_space(10.0);
            stardew_panel(ui, |ui| {
                ui.horizontal(|ui| {
                    pixel_bold_label(ui, "Mod 性能分析图表（Profiler）", 15.5, INK_PRIMARY);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, self.config.show_mod_profiler).clicked() {
                            self.config.show_mod_profiler = !self.config.show_mod_profiler;
                            self.config.save();
                        }
                        ui.label(
                            RichText::new(if self.config.show_mod_profiler {
                                "已开启（首页简洁图表展示）"
                            } else {
                                "已隐藏（启动时不加载 Profiler）"
                            })
                            .size(12.5)
                            .color(INK_MUTED),
                        );
                    });
                });
            });
            ui.add_space(10.0);
            stardew_panel(ui, |ui| {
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
                        ui.label(
                            RichText::new(if self.config.god_mode_enabled {
                                "已开启（可在上帝编辑页实时发放任意物品）"
                            } else {
                                "默认关闭（开启前会弹出作弊提示）"
                            })
                            .size(12.5)
                            .color(INK_MUTED),
                        );
                    });
                });
            });
            ui.add_space(10.0);
            stardew_panel(ui, |ui| {
                ui.horizontal(|ui| {
                    pixel_bold_label(ui, "内置调试模式（Debug Mode）", 15.5, INK_PRIMARY);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, self.config.enable_debug_mode).clicked() {
                            self.config.enable_debug_mode = !self.config.enable_debug_mode;
                            self.config.save();
                        }
                        ui.label(
                            RichText::new(if self.config.enable_debug_mode {
                                "已开启（与 SMAPI 终端联动并写入技术报告）"
                            } else {
                                "默认关闭（按需开启）"
                            })
                            .size(12.5)
                            .color(INK_MUTED),
                        );
                    });
                });
            });
            ui.add_space(10.0);
            stardew_panel(ui, |ui| {
                ui.horizontal(|ui| {
                    pixel_bold_label(ui, "Mod 名称与设置项中文翻译（可选）", 15.5, INK_PRIMARY);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, self.config.auto_translate_zh).clicked() {
                            self.config.auto_translate_zh = !self.config.auto_translate_zh;
                            self.config.save();
                        }
                        ui.label(
                            RichText::new(if self.config.auto_translate_zh {
                                "已开启 (Google / 微软翻译自动回退 · 保留原文)"
                            } else {
                                "默认关闭（保持原文）"
                            })
                            .size(12.5)
                            .color(INK_MUTED),
                        );
                    });
                });
            });
            ui.add_space(10.0);
            stardew_panel(ui, |ui| {
                ui.horizontal(|ui| {
                    pixel_bold_label(ui, "导入 Mod 默认方式", 15.5, INK_PRIMARY);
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
            });
            ui.add_space(10.0);
            stardew_panel(ui, |ui| {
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
            ui.add_space(10.0);
            stardew_panel(ui, |ui| {
                pixel_bold_label(ui, "Nexus 与 NXM 协议", 15.5, INK_PRIMARY);
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.add_sized(Vec2::new(300.0, 28.0), egui::TextEdit::singleline(&mut self.config.nexus_api_key).password(true).hint_text("Nexus API Key"));
                    if pixel_chip_button(ui, "验证保存", PixelBtnStyle::Green).clicked() {
                        self.config.save();
                        match validate_api_key(&self.config.nexus_api_key) {
                            Ok(u) => {
                                self.set_status(format!("已登录 Nexus: {}", u.name), false);
                                self.nexus_user = Some(u);
                            }
                            Err(e) => self.set_status(e, true),
                        }
                    }
                    if pixel_chip_button(ui, "注册 NXM ?", PixelBtnStyle::Wood)
                        .on_hover_text("什么是注册 NXM？\n注册后可在 Nexus 网页点「Mod Manager Download」直接跳回 JunimoBox 自动下载并安装。")
                        .clicked()
                    {
                        match register_nxm_protocol() {
                            Ok(m) => self.set_status(m, false),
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
                            .hint_text("可选：Nexus 浏览器 Cookie（免费账号免手动点击直链）"),
                    );
                    if pixel_chip_button(ui, "保存 Cookie", PixelBtnStyle::Parchment).clicked() {
                        self.config.save();
                        self.set_status("已保存 Nexus 免点击会话 Cookie", false);
                    }
                });
            });
            ui.add_space(10.0);
            stardew_panel(ui, |ui| {
                ui.horizontal(|ui| {
                    pixel_bold_label(ui, "应用更新（覆盖式升级）", 15.5, INK_PRIMARY);
                    pixel_badge(ui, concat!("当前 v", env!("CARGO_PKG_VERSION")), HONEY_SOFT, WOOD_DARK);
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("导入新版 JunimoBox 的 .dmg 安装镜像或 .app 应用包，自动覆盖旧版并重启，保留全部 Mod 与配置。")
                        .size(12.5)
                        .color(INK_MUTED),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    #[cfg(target_os = "windows")]
                    {
                        if pixel_button(ui, "导入 .exe 覆盖更新", PixelBtnStyle::Green).clicked() {
                            if let Some(exe) = rfd::FileDialog::new()
                                .set_title("选择新版 JunimoBox.exe")
                                .add_filter("Windows 可执行文件", &["exe"])
                                .pick_file()
                            {
                                if let Err(e) = apply_overwrite_update(&exe) {
                                    self.show_important_notice("覆盖更新失败", e, true);
                                }
                            }
                        }
                        if pixel_button(ui, "导入 .zip 便携包覆盖更新", PixelBtnStyle::Gold).clicked() {
                            if let Some(zip_pkg) = rfd::FileDialog::new()
                                .set_title("选择新版 JunimoBox Windows 便携压缩包 (.zip)")
                                .add_filter("ZIP 压缩包", &["zip"])
                                .pick_file()
                            {
                                if let Err(e) = apply_overwrite_update(&zip_pkg) {
                                    self.show_important_notice("覆盖更新失败", e, true);
                                }
                            }
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        if pixel_button(ui, "导入 .dmg 覆盖更新", PixelBtnStyle::Green).clicked() {
                            if let Some(dmg) = rfd::FileDialog::new()
                                .set_title("选择新版 JunimoBox (.dmg)")
                                .add_filter("macOS 磁盘镜像", &["dmg"])
                                .pick_file()
                            {
                                if let Err(e) = apply_overwrite_update(&dmg) {
                                    self.show_important_notice("覆盖更新失败", e, true);
                                }
                            }
                        }
                        if pixel_button(ui, "导入 .app 应用包覆盖更新", PixelBtnStyle::Gold).clicked() {
                            if let Some(app_pkg) = rfd::FileDialog::new()
                                .set_title("选择新版 JunimoBox.app")
                                .pick_folder()
                            {
                                if let Err(e) = apply_overwrite_update(&app_pkg) {
                                    self.show_important_notice("覆盖更新失败", e, true);
                                }
                            }
                        }
                    }
                });
            });
            ui.add_space(10.0);
            stardew_panel(ui, |ui| {
                ui.horizontal(|ui| {
                    pixel_bold_label(ui, "Nexus 官方页面与开源致谢", 15.5, INK_PRIMARY);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pixel_chip_button(ui, "查看开源协议", PixelBtnStyle::Parchment).clicked() {
                            self.show_licenses_modal = true;
                        }
                        if pixel_chip_button(ui, "前往 Nexus Mods (#56529) ↗", PixelBtnStyle::Gold).clicked() {
                            open_url_in_browser(JUNIMOBOX_NEXUS_MOD_URL);
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("官方发布页：")
                            .size(12.5)
                            .color(INK_MUTED),
                    );
                    if ui.link(RichText::new(JUNIMOBOX_NEXUS_MOD_URL).size(12.5).color(JUNIMO_GREEN)).clicked() {
                        open_url_in_browser(JUNIMOBOX_NEXUS_MOD_URL);
                    }
                });
                ui.label(
                    RichText::new("JunimoBox 基于 Rust / egui 与多个开源项目构建，点击右上角查看完整许可声明。")
                        .size(12.0)
                        .color(INK_MUTED),
                );
            });
        });
    }

    fn render_licenses_modal(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("licenses_dim")))
            .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(30, 12, 6, 175));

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
                                            pixel_badge(ui, lic, JUNIMO_SOFT, JUNIMO_GREEN);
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
        pixel_bold_label(ui, "常用基础前置 Mod（可选一键安装）", 15.5, INK_PRIMARY);
        ui.label(
            RichText::new("以下为星露谷大多数美化与大型扩展的底层前置框架，勾选你需要的即可批量下载安装。")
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
                                pixel_badge(ui, "已安装 ✓", JUNIMO_SOFT, JUNIMO_GREEN);
                            } else {
                                let mut checked = self.essential_selected.contains(&def.nexus_id);
                                if ui.checkbox(&mut checked, "").changed() {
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
                                ui.label(RichText::new(def.role_zh).size(12.0).color(INK_MUTED));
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
            if pixel_chip_button(ui, "全选未装", PixelBtnStyle::Parchment).clicked() {
                for (def, &inst) in ESSENTIAL_BASE_MODS.iter().zip(installed_flags.iter()) {
                    if !inst {
                        self.essential_selected.insert(def.nexus_id);
                    }
                }
            }
            if pixel_chip_button(ui, "清空", PixelBtnStyle::Parchment).clicked() {
                self.essential_selected.clear();
            }
            let btn_lbl = if pending.is_empty() {
                "请选择要安装的前置".to_string()
            } else {
                format!("一键安装所选 ({})", pending.len())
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
                self.set_status(format!("已加入 {cnt} 个基础前置到下载安装队列"), false);
            }
        });
    }

    fn render_essentials_modal(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("essentials_dim")))
            .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(30, 12, 6, 175));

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
                        DepNodeState::Enabled => (JUNIMO_SOFT, JUNIMO_GREEN),
                        DepNodeState::DisabledInLibrary => (HONEY_SOFT, WOOD_DARK),
                        DepNodeState::Missing => (BERRY_SOFT, BERRY_WARN),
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

fn render_json_visual_fields(ui: &mut egui::Ui, val: &mut Value, prefix: &str) {
    if let Value::Object(map) = val {
        for (k, v) in map.iter_mut() {
            let label = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
            match v {
                Value::Bool(b) => {
                    ui.checkbox(b, &label);
                }
                Value::Number(n) => {
                    ui.horizontal(|ui| {
                        ui.label(&label);
                        if let Some(i) = n.as_i64() {
                            let mut tmp = i;
                            if ui.add(egui::DragValue::new(&mut tmp)).changed() {
                                *n = serde_json::Number::from(tmp);
                            }
                        }
                    });
                }
                Value::String(s) => {
                    ui.horizontal(|ui| {
                        ui.label(&label);
                        ui.text_edit_singleline(s);
                    });
                }
                Value::Object(_) => {
                    ui.collapsing(&label, |ui| render_json_visual_fields(ui, v, &label));
                }
                _ => {}
            }
        }
    }
}

fn render_json_visual_fields_translated(
    ui: &mut egui::Ui,
    val: &mut Value,
    prefix: &str,
    translator: &mut TranslateManager,
    auto_tr: bool,
) {
    if let Value::Object(map) = val {
        for (k, v) in map.iter_mut() {
            let full_key = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            let display = translator.get_or_request(k, auto_tr).to_string();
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
                        render_json_visual_fields_translated(ui, v, &full_key, translator, auto_tr);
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
                pixel_badge(ui, "支持自定义主题包", JUNIMO_SOFT, JUNIMO_GREEN);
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
                            .add_filter("JunimoBox 主题包", &["zip"])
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
                RichText::new(
                    "默认启动始终使用「星露谷主题（Rust 原生）」。切换为「简约主题」将保留原生界面并通过零 Electron 本地桥接打开基于 React + shadcn/ui 构建的极简页面；也支持按 JunimoBox Theme Standard v1.0 导入第三方主题。",
                )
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
        if self.wiki.current_page.is_none() && !self.wiki.loading_page && self.wiki.last_error.is_none() {
            let lang = self.wiki.lang;
            let initial_title = if lang == WikiLang::Zh {
                "铱锭".to_string()
            } else {
                "Iridium Bar".to_string()
            };
            self.wiki.open_page(lang, initial_title, false, true);
        }

        let lang_label = self.wiki.lang.label();
        let opp_label = match self.wiki.lang {
            WikiLang::Zh => "切至 English",
            WikiLang::En => "切至 中文",
        };
        let mut do_switch_lang = false;
        let mut do_back = false;
        let mut do_forward = false;
        let mut do_refresh = false;
        let mut open_ext_url: Option<String> = None;

        page_header_banner(
            ui,
            PixelIcon::Scroll,
            &format!("星露谷百科 · {lang_label}"),
            "MediaWiki API 原生直连 · 富文本/表格/图鉴本地缓存 · 零浏览器内核",
            |ui| {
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
                self.wiki.open_page(p.lang, p.title, true, false);
            }
        }

        // Row 1: Search bar + Quick Topics
        stardew_panel(ui, |ui| {
            let mut run_search = false;
            ui.horizontal(|ui| {
                let search_w = (ui.available_width() - 110.0).max(240.0);
                pixel_search_box(
                    ui,
                    &mut self.wiki.query,
                    "输入词条搜索（如：铱锭、潘妮、姜岛、社区中心…）按回车检索",
                    search_w,
                );
                if ui.input(|i| i.key_pressed(Key::Enter)) && !self.wiki.query.trim().is_empty() {
                    run_search = true;
                }
                if pixel_button(
                    ui,
                    if self.wiki.searching { "搜索中…" } else { "搜索" },
                    PixelBtnStyle::Green,
                )
                .clicked()
                {
                    run_search = true;
                }
            });
            if run_search {
                let q = self.wiki.query.trim().to_string();
                if !q.is_empty() {
                    self.config.wiki_recent_searches.retain(|x| x != &q);
                    self.config.wiki_recent_searches.insert(0, q);
                    self.config.wiki_recent_searches.truncate(10);
                    self.config.save();
                }
                self.wiki.trigger_search();
            }

            ui.add_space(6.0);
            let mut quick_pick: Option<String> = None;
            let mut clear_recent = false;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("最近搜索：").size(12.5).color(INK_MUTED));
                if self.config.wiki_recent_searches.is_empty() {
                    ui.label(RichText::new("暂无搜索记录，在上方输入词条按回车即可记录").size(12.0).color(INK_MUTED));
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
                self.wiki.search_hits.clear();
                let lang = self.wiki.lang;
                self.wiki.open_page(lang, t, false, true);
            }

            // Search hits list
            if !self.wiki.search_hits.is_empty() {
                ui.add_space(6.0);
                let hits = self.wiki.search_hits.clone();
                let mut picked_hit: Option<String> = None;
                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                    ui.horizontal(|ui| {
                        pixel_bold_label(ui, &format!("搜索结果（{} 条）", hits.len()), 13.5, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "收起", PixelBtnStyle::Parchment).clicked() {
                                self.wiki.search_hits.clear();
                            }
                        });
                    });
                    ui.add_space(4.0);
                    for hit in hits.iter().take(8) {
                        ui.horizontal_wrapped(|ui| {
                            if pixel_chip_button(ui, &hit.title, PixelBtnStyle::Gold).clicked() {
                                picked_hit = Some(hit.title.clone());
                            }
                            if !hit.snippet.is_empty() {
                                ui.label(RichText::new(&hit.snippet).size(12.0).color(INK_MUTED));
                            }
                        });
                    }
                });
                if let Some(t) = picked_hit {
                    self.wiki.search_hits.clear();
                    let lang = self.wiki.lang;
                    self.wiki.open_page(lang, t, false, true);
                }
            }
        });

        ui.add_space(8.0);

        if let Some(err) = self.wiki.last_error.clone() {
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

        if self.wiki.loading_page {
            stardew_panel(ui, |ui| {
                ui.label(
                    RichText::new("正在通过 MediaWiki API 拉取词条富文本与图片缓存…")
                        .size(14.5)
                        .color(INK_PRIMARY),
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
                                ui.horizontal_wrapped(|ui| {
                                    pixel_bold_label(ui, &page.display_title, 20.0, INK_PRIMARY);
                                    if page.from_cache {
                                        pixel_badge(ui, "本地离线缓存", JUNIMO_SOFT, JUNIMO_GREEN);
                                    } else {
                                        pixel_badge(ui, "实时 API 拉取", HONEY_SOFT, WOOD_DARK);
                                    }
                                });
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
                                                            ui.label(RichText::new(text).size(13.5).color(INK_PRIMARY));
                                                        }
                                                        WikiInline::Bold { text } => {
                                                            ui.label(RichText::new(text).strong().size(13.5).color(INK_PRIMARY));
                                                        }
                                                        WikiInline::Italic { text } => {
                                                            ui.label(RichText::new(text).italics().size(13.5).color(INK_MUTED));
                                                        }
                                                        WikiInline::Code { text } => {
                                                            ui.label(RichText::new(text).monospace().size(13.0).color(WOOD_DARK));
                                                        }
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
                                                        WikiInline::InlineImage { url, alt } => {
                                                            if let Some(tex) = self.wiki.textures.get(url) {
                                                                let sz = tex.size_vec2();
                                                                let scale = (20.0 / sz.y.max(1.0)).min(1.0);
                                                                ui.image((tex.id(), sz * scale));
                                                            } else if !alt.is_empty() {
                                                                ui.label(RichText::new(format!("[{alt}]")).size(11.5).color(INK_MUTED));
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
                                                                if let Some(tex) = self.wiki.textures.get(url) {
                                                                    let sz = tex.size_vec2();
                                                                    let scale = (18.0 / sz.y.max(1.0)).min(1.0);
                                                                    ui.image((tex.id(), sz * scale));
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
                                            if let Some(tex) = self.wiki.textures.get(url) {
                                                let sz = tex.size_vec2();
                                                let max_w = (left_w - 48.0).min(360.0);
                                                let scale = (max_w / sz.x.max(1.0)).min(1.0);
                                                ui.image((tex.id(), sz * scale));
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
                                            if let Some(tex) = self.wiki.textures.get(img_url) {
                                                let sz = tex.size_vec2();
                                                let scale = (96.0 / sz.x.max(sz.y).max(1.0)).min(2.0);
                                                ui.centered_and_justified(|ui| {
                                                    ui.image((tex.id(), sz * scale));
                                                });
                                                ui.add_space(6.0);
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
    fn render_vfs_and_shortlink_panel(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "文件级虚拟文件树 VFS（Beta）", 15.5, INK_PRIMARY);
                pixel_badge(ui, "Beta · 无 GPL · 跨平台", HONEY_SOFT, WOOD_DARK);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, self.config.enable_vfs_beta).clicked() {
                        self.config.enable_vfs_beta = !self.config.enable_vfs_beta;
                        self.config.save();
                        self.set_status(
                            if self.config.enable_vfs_beta {
                                "已开启文件级虚拟文件树 VFS (Beta)，下次启动游戏将按优先级逐文件零拷贝投影"
                            } else {
                                "已切回经典文件夹级隔离模式"
                            },
                            false,
                        );
                    }
                    if pixel_chip_button(ui, "立即预演文件树", PixelBtnStyle::Gold).clicked() {
                        let enabled = self.profiles.active().enabled_mods.clone();
                        let (entries, conflicts) =
                            crate::vfs::build_virtual_file_tree(&self.library_dir, &enabled);
                        self.last_vfs_summary = Some(VfsSummary {
                            total_mods: enabled.len(),
                            total_files: entries.len(),
                            hardlinked_files: 0,
                            symlinked_files: 0,
                            copied_files: 0,
                            conflicts,
                        });
                        self.set_status(
                            format!("VFS 预演完成：共索引 {} 个虚拟文件", entries.len()),
                            false,
                        );
                    }
                    if pixel_chip_button(ui, "打开 Overwrite 目录", PixelBtnStyle::Parchment).clicked() {
                        let ov = ProfileStore::profile_overwrite_dir(&self.profiles.active().id);
                        let _ = fs::create_dir_all(&ov);
                        Self::open_in_finder(&ov);
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "参考 Mod Organizer 2 优先级虚拟文件树理念纯自研实现：启动时按模组优先级通过硬链接/文件符号链接零拷贝投影到隔离 Mods 目录，退出游戏后自动将修改过的 config.json 回写至所属模组，并将运行期新生成文件统一收纳到 Overwrite 目录。",
                )
                .size(12.0)
                .color(INK_MUTED),
            );
            if let Some(sum) = &self.last_vfs_summary {
                ui.add_space(6.0);
                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "最近 VFS 索引：{} 个模组 · {} 个虚拟文件 · {} 处文件级覆写（硬链接 {} / 符号链接 {} / 独立配置 {}）",
                            sum.total_mods,
                            sum.total_files,
                            sum.conflicts.len(),
                            sum.hardlinked_files,
                            sum.symlinked_files,
                            sum.copied_files
                        ))
                        .size(12.5)
                        .color(INK_PRIMARY),
                    );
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

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "SMAPI 日志一键短链（smapi.io/log）", 15.5, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let lbl = if self.shortlink_rx.is_some() {
                        "正在上传生成…"
                    } else {
                        "一键生成短链"
                    };
                    if pixel_chip_button(ui, lbl, PixelBtnStyle::Green).clicked()
                        && self.shortlink_rx.is_none()
                    {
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
                    RichText::new(
                        "自动定位本机 SMAPI-crash.txt / SMAPI-latest.txt 并直传 smapi.io 生成官方短链，大崩溃日志自动截取最新 12MB 尾部防溢出。",
                    )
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
            save_folder: st.save_folder.clone(),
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
    fn render_companion_settings_panel(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "JunimoBox 伴生 MOD 与统一网关", 15.5, INK_PRIMARY);
                if self.companion.connected {
                    pixel_badge(
                        ui,
                        &format!("● 网关在线 · {}ms", self.companion.latency_ms),
                        JUNIMO_SOFT,
                        JUNIMO_GREEN,
                    );
                } else if self.smapi_proc.is_some() {
                    pixel_badge(ui, "游戏运行中 · 网关未连通", BERRY_SOFT, BERRY_WARN);
                } else {
                    pixel_badge(ui, "网关待机（游戏未运行）", PARCHMENT_DIM, INK_MUTED);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, self.config.enable_companion_mod).clicked() {
                        self.config.enable_companion_mod = !self.config.enable_companion_mod;
                        self.config.save();
                        self.apply_companion_install_toggle();
                    }
                    ui.label(
                        RichText::new(if self.config.enable_companion_mod {
                            "已启用"
                        } else {
                            "已禁用"
                        })
                        .size(12.5)
                        .color(INK_MUTED),
                    );
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new("唯一直接安装在星露谷游戏目录（Mods/JunimoBox.Companion）的伴生模组，不出现在「MOD 库」中；统一承载实时看板、游戏内浮屏、祝尼魔设置中心、截图与实时上帝编辑（全部计算在 Rust 端执行）。")
                    .size(12.0)
                    .color(INK_MUTED),
            );
            ui.add_space(6.0);

            match &self.companion_install_status {
                CompanionInstallStatus::Installed {
                    path,
                    version,
                    has_dll,
                    bridge_mode,
                } => {
                    ui.horizontal_wrapped(|ui| {
                        pixel_badge(
                            ui,
                            &format!(
                                "v{version} · {}",
                                if *has_dll { "DLL 就绪" } else { "仅清单（需 dotnet 构建）" }
                            ),
                            if *has_dll { JUNIMO_SOFT } else { HONEY_SOFT },
                            if *has_dll { JUNIMO_GREEN } else { WOOD_DARK },
                        );
                        let chosen = self.config.config_bridge_mode;
                        let bridge_label = match (chosen, bridge_mode.as_str()) {
                            (None, _) => "祝尼魔设置中心：待选择".to_string(),
                            (Some(ConfigBridgeMode::Standalone), "sync") => {
                                "祝尼魔设置中心：检测到独立设置菜单，已自动用同步模式".to_string()
                            }
                            (Some(m), _) => m.label().to_string(),
                        };
                        pixel_badge(
                            ui,
                            &bridge_label,
                            HONEY_SOFT,
                            WOOD_DARK,
                        );
                        pixel_badge(
                            ui,
                            &format!(
                                "单通道 {COMPANION_GATEWAY_BASE} · 推送 {}",
                                self.companion.push_events_count
                            ),
                            CREAM_CARD,
                            INK_MUTED,
                        );
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("安装位置：{}", path.display()))
                            .size(11.5)
                            .color(INK_MUTED),
                    );
                }
                CompanionInstallStatus::NotInstalled { target_path } => {
                    ui.label(
                        RichText::new(format!("尚未安装（目标位置：{}）", target_path.display()))
                            .size(12.0)
                            .color(BERRY_WARN),
                    );
                }
                CompanionInstallStatus::NoGameDir => {
                    ui.label(
                        RichText::new("请先在下方设置星露谷游戏目录后再安装伴生 MOD。")
                            .size(12.0)
                            .color(BERRY_WARN),
                    );
                }
            }

            // Junimo Config: sync with an installed config menu, run standalone, or off
            ui.add_space(8.0);
            let mut bridge_choice: Option<ConfigBridgeMode> = None;
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("祝尼魔设置中心：").size(12.5).color(INK_PRIMARY));
                let cur = self.config.config_bridge_mode;
                let pick = |m: ConfigBridgeMode| if cur == Some(m) { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment };
                if pixel_chip_button(ui, "同步模式", pick(ConfigBridgeMode::Sync)).clicked() {
                    bridge_choice = Some(ConfigBridgeMode::Sync);
                }
                if pixel_chip_button(ui, "独立模式", pick(ConfigBridgeMode::Standalone)).clicked() {
                    bridge_choice = Some(ConfigBridgeMode::Standalone);
                }
                if pixel_chip_button(ui, "关闭", pick(ConfigBridgeMode::Off)).clicked() {
                    bridge_choice = Some(ConfigBridgeMode::Off);
                }
            });
            ui.label(
                RichText::new("同步：安装独立设置菜单，游戏里照常用它，伴生 MOD 复制一份到 JunimoBox 读写。独立：不装独立设置菜单，由伴生 MOD 直接接收其他 Mod 的设置。")
                    .size(11.5)
                    .color(INK_MUTED),
            );
            if !self.config_bridge_conflict.is_empty()
                && self.config.config_bridge_mode == Some(ConfigBridgeMode::Standalone)
            {
                ui.label(
                    RichText::new("已启用独立设置菜单，独立模式会自动改用同步模式。")
                        .size(11.5)
                        .color(BERRY_WARN),
                );
            }
            if let Some(mode) = bridge_choice {
                self.apply_config_bridge_choice(mode);
            }

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if pixel_chip_button(ui, "安装 / 修复伴生 MOD", PixelBtnStyle::Green).clicked() {
                    self.config.enable_companion_mod = true;
                    self.config.save();
                    self.apply_companion_install_toggle();
                }
                if pixel_chip_button(ui, "检测网关连接", PixelBtnStyle::Parchment).clicked() {
                    self.refresh_companion_status_and_cache();
                    self.companion.test_connection();
                    self.set_status("正在检测伴生网关连接…", false);
                }
                if self.companion.connected {
                    if pixel_chip_button(ui, "游戏内截图", PixelBtnStyle::Gold).clicked() {
                        self.companion.request_screenshot();
                    }
                }
                ui.add_space(10.0);
                ui.label(RichText::new("游戏内实时浮屏 HUD（F7）:").size(12.5).color(INK_PRIMARY));
                if toggle_switch(ui, self.config.companion_ingame_hud).clicked() {
                    self.config.companion_ingame_hud = !self.config.companion_ingame_hud;
                    self.config.save();
                    self.companion
                        .send_command("set_hud", Some(self.config.companion_ingame_hud));
                }
            });
        });
    }

    /// Real-Time & Save-MTIME Cached Companion Dashboard (True Windows Metro Tile Grid).
    fn render_dashboard_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let is_live = self.companion.is_live_save_loaded();

        // Pick active state: live game takes priority unless user explicitly picked another cached save while offline
        let (active_state_opt, freshness): (Option<RawGameState>, CacheFreshness) = if is_live {
            (self.companion.live_state.clone(), CacheFreshness::Live)
        } else if let Some(sel) = &self.selected_dashboard_save {
            if let Some((rec, fresh)) = self
                .cached_dashboards
                .iter()
                .find(|(r, _)| &r.save_folder == sel)
            {
                (Some(rec.state.clone()), *fresh)
            } else if let Some((rec, fresh)) = self.cached_dashboards.first() {
                (Some(rec.state.clone()), *fresh)
            } else {
                (None, CacheFreshness::SaveMissing)
            }
        } else if let Some((rec, fresh)) = self.cached_dashboards.first() {
            (Some(rec.state.clone()), *fresh)
        } else {
            (None, CacheFreshness::SaveMissing)
        };

        page_header_banner(
            ui,
            PixelIcon::Sparkle,
            "游戏实时浮屏看板",
            "当天运势 · 明日天气 · 农场收益 · NPC 与献祭收集包 · 存档未变离线可读",
            |ui| {
                let top_lbl = if self.dashboard_always_on_top {
                    "取消置顶"
                } else {
                    "浮屏置顶"
                };
                if pixel_button(
                    ui,
                    top_lbl,
                    if self.dashboard_always_on_top {
                        PixelBtnStyle::Gold
                    } else {
                        PixelBtnStyle::Parchment
                    },
                )
                .clicked()
                {
                    self.dashboard_always_on_top = !self.dashboard_always_on_top;
                    ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(
                        if self.dashboard_always_on_top {
                            egui::WindowLevel::AlwaysOnTop
                        } else {
                            egui::WindowLevel::Normal
                        },
                    ));
                }
                if is_live {
                    if pixel_button(ui, "游戏截图", PixelBtnStyle::Parchment).clicked() {
                        self.companion.request_screenshot();
                    }
                    let hud_lbl = if self.config.companion_ingame_hud {
                        "游戏浮屏: 开"
                    } else {
                        "游戏浮屏: 关"
                    };
                    if pixel_button(
                        ui,
                        hud_lbl,
                        if self.config.companion_ingame_hud {
                            PixelBtnStyle::Green
                        } else {
                            PixelBtnStyle::Parchment
                        },
                    )
                    .clicked()
                    {
                        self.config.companion_ingame_hud = !self.config.companion_ingame_hud;
                        self.config.save();
                        self.companion
                            .send_command("set_hud", Some(self.config.companion_ingame_hud));
                    }
                }
                if pixel_button(ui, "刷新", PixelBtnStyle::Gold).clicked() {
                    self.refresh_companion_status_and_cache();
                    self.companion.force_poll();
                }
            },
        );

        // Save selector & Freshness bar
        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
            ui.horizontal_wrapped(|ui| {
                let (badge_bg, badge_fg) = match freshness {
                    CacheFreshness::Live => (JUNIMO_GREEN, Color32::WHITE),
                    CacheFreshness::ExactMatch => (JUNIMO_SOFT, JUNIMO_GREEN),
                    CacheFreshness::SaveUpdated => (HONEY_SOFT, WOOD_DARK),
                    CacheFreshness::SaveMissing => (PARCHMENT_DIM, INK_MUTED),
                };
                pixel_badge(ui, freshness.badge_label(), badge_bg, badge_fg);

                if !is_live && !self.cached_dashboards.is_empty() {
                    ui.label(RichText::new("切换已缓存存档:").size(12.5).color(INK_MUTED));
                    for (rec, _) in self.cached_dashboards.clone() {
                        let sel = self.selected_dashboard_save.as_deref() == Some(&rec.save_folder);
                        let lbl = format!("{} ({})", rec.state.farm_name, rec.state.player_name);
                        if pixel_chip_button(
                            ui,
                            &lbl,
                            if sel {
                                PixelBtnStyle::Green
                            } else {
                                PixelBtnStyle::Parchment
                            },
                        )
                        .clicked()
                        {
                            self.selected_dashboard_save = Some(rec.save_folder);
                        }
                    }
                } else if is_live {
                    ui.label(
                        RichText::new(format!(
                            "单通道网关延迟 {}ms · 累计推送 {} 次",
                            self.companion.latency_ms, self.companion.push_events_count
                        ))
                        .size(12.0)
                        .color(INK_MUTED),
                    );
                }
            });
        });
        ui.add_space(8.0);

        let Some(raw) = active_state_opt else {
            stardew_panel(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(28.0);
                    draw_pixel_icon(ui, PixelIcon::Junimo, 4.0);
                    ui.add_space(10.0);
                    pixel_bold_label(ui, "暂无实时数据或离线缓存记录", 17.0, INK_PRIMARY);
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("开启伴生 MOD 并进入一次星露谷存档后，看板会自动采集并缓存当前存档的运势、天气、收益、NPC 与献祭数据。此后只要存档最后修改时间未变，不开游戏也能秒查记录。")
                            .size(13.0)
                            .color(INK_MUTED),
                    );
                    ui.add_space(12.0);
                    if pixel_button(ui, "前往系统设置检查伴生 MOD", PixelBtnStyle::Gold).clicked() {
                        self.view = ActiveView::Guide;
                    }
                    ui.add_space(24.0);
                });
            });
            return;
        };

        let d = compute_derived(&raw);
        egui::ScrollArea::vertical()
            .id_salt("companion_dashboard_scroll")
            .show(ui, |ui| {
                let avail_w = ui.available_width();
                let gutter = 8.0;

                // ROW 1: 4 Equal KPI Metro Tiles (100% flush width)
                let kpi_w = ((avail_w - gutter * 3.0) / 4.0).max(150.0);
                let kpi_h = 96.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gutter;

                    // Tile 1: Calendar & Location
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(WOOD_BORDER), |ui| {
                        ui.label(RichText::new("日期与时间").size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format!("{}  {}", d.time_label, if raw.time_frozen { "⏸" } else { "" }), 20.0, INK_PRIMARY);
                        ui.label(RichText::new(&d.calendar_label).size(11.5).color(INK_PRIMARY));
                        ui.label(RichText::new(format!("{}农场 · {}", raw.farm_name, raw.current_location)).size(11.0).color(INK_MUTED));
                    });

                    // Tile 2: Daily Luck + Seed Forecast Link
                    let luck_color = match d.luck_tier {
                        4 => JUNIMO_GREEN,
                        3 => Color32::from_rgb(66, 138, 66),
                        2 => WOOD_DARK,
                        1 => Color32::from_rgb(184, 96, 36),
                        _ => BERRY_WARN,
                    };
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(luck_color), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("今日运势").size(11.5).color(INK_MUTED));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("未来预测 →").clicked() {
                                    self.view = ActiveView::Checkup;
                                    self.checkup_sub_tab = 3;
                                }
                            });
                        });
                        pixel_bold_label(ui, &d.luck_percent_label, 20.0, luck_color);
                        ui.label(RichText::new(d.luck_label).size(12.0).color(INK_PRIMARY));
                        if let Some(pred) = &self.predictor_report {
                            if let Some(tmr) = pred.upcoming_days.get(1) {
                                ui.label(
                                    RichText::new(format!(
                                        "明日种子运势：{} ({:+.1}%)",
                                        tmr.luck_label,
                                        tmr.daily_luck * 100.0
                                    ))
                                    .size(10.5)
                                    .color(INK_MUTED),
                                );
                            } else {
                                ui.label(RichText::new(format!("运气加成：+{}", raw.luck_level)).size(11.0).color(INK_MUTED));
                            }
                        } else {
                            ui.label(RichText::new(format!("运气加成：+{}", raw.luck_level)).size(11.0).color(INK_MUTED));
                        }
                    });

                    // Tile 3: Weather Today & Tomorrow
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(HONEY_GOLD), |ui| {
                        ui.label(RichText::new("明日天气预报").size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, d.weather_tomorrow_label, 20.0, INK_PRIMARY);
                        ui.label(RichText::new(format!("今日：{}", d.weather_today_label)).size(11.5).color(INK_MUTED));
                        ui.label(RichText::new(format!("姜岛明日：{}", d.weather_island_label)).size(11.5).color(INK_MUTED));
                    });

                    // Tile 4: Money & Shipping Bin Revenue
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(JUNIMO_GREEN), |ui| {
                        ui.label(RichText::new("资金与今日出货箱收益").size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format!("{} G", raw.money), 18.5, WOOD_DARK);
                        ui.label(
                            RichText::new(format!(
                                "出货箱：+{} G（{} 件）",
                                raw.shipping_bin_value, raw.shipping_bin_count
                            ))
                            .size(12.0)
                            .color(JUNIMO_GREEN),
                        );
                        ui.label(RichText::new(format!("累计收益：{} G", raw.total_money_earned)).size(11.0).color(INK_MUTED));
                    });
                });

                ui.add_space(8.0);

                // ROW 2: 3:2 Asymmetric Metro Tiles (Today Reminders + Farm Todos | Farmer Progress)
                let left_w = ((avail_w - gutter) * 0.60).max(260.0);
                let right_w = (avail_w - gutter - left_w).max(200.0);
                let row2_h = 128.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gutter;
                    metro_tile(ui, left_w, row2_h, CREAM_CARD, Some(WOOD_BORDER), |ui| {
                        ui.horizontal(|ui| {
                            pixel_bold_label(ui, "今日提醒与农场待办", 14.5, INK_PRIMARY);
                            pixel_badge(
                                ui,
                                &format!("待办 {}", d.farm_todo_count),
                                if d.farm_todo_count > 0 { HONEY_SOFT } else { JUNIMO_SOFT },
                                if d.farm_todo_count > 0 { WOOD_DARK } else { JUNIMO_GREEN },
                            );
                        });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            pixel_badge(ui, &format!("可收作物 {}", raw.farm_crops_ready + raw.greenhouse_crops_ready), JUNIMO_SOFT, JUNIMO_GREEN);
                            pixel_badge(ui, &format!("待浇水 {}", raw.farm_crops_need_water), HONEY_SOFT, WOOD_DARK);
                            pixel_badge(ui, &format!("机器就绪 {} / 运转 {}", raw.machines_ready, raw.machines_working), HONEY_SOFT, WOOD_DARK);
                            pixel_badge(ui, &format!("未抚摸动物 {}/{}", raw.animals_unpetted, raw.animals_total), if raw.animals_unpetted > 0 { BERRY_SOFT } else { JUNIMO_SOFT }, if raw.animals_unpetted > 0 { BERRY_WARN } else { JUNIMO_GREEN });
                        });
                        ui.add_space(5.0);
                        if d.today_reminders.is_empty() {
                            ui.label(RichText::new("今日无特殊节日、生日或流动商贩提醒。").size(12.0).color(INK_MUTED));
                        } else {
                            ui.label(
                                RichText::new(d.today_reminders.join("  ·  "))
                                    .size(12.5)
                                    .color(INK_PRIMARY),
                            );
                        }
                    });

                    metro_tile(ui, right_w, row2_h, CREAM_CARD, Some(WOOD_BORDER), |ui| {
                        pixel_bold_label(ui, "农夫状态与收集进度", 14.5, INK_PRIMARY);
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!(
                                "体力 {}/{}  ·  生命 {}/{}  ·  背包 {}格",
                                raw.stamina, raw.max_stamina, raw.health, raw.max_health, raw.max_items
                            ))
                            .size(12.0)
                            .color(INK_PRIMARY),
                        );
                        ui.label(
                            RichText::new(format!(
                                "耕{} 矿{} 采{} 钓{} 战{}  ·  矿井最深 {}层",
                                raw.farming_level, raw.mining_level, raw.foraging_level, raw.fishing_level, raw.combat_level, raw.deepest_mine_level
                            ))
                            .size(12.0)
                            .color(INK_MUTED),
                        );
                        ui.label(
                            RichText::new(format!(
                                "博物馆 {}  ·  金核桃 {}  ·  星之果实 {}  ·  齐钻 {}",
                                raw.museum_donations, raw.golden_walnuts, raw.stardrops_found, raw.qi_gems
                            ))
                            .size(12.0)
                            .color(INK_MUTED),
                        );
                    });
                });

                ui.add_space(10.0);

                // ROW 3: Detail Tabs (Community Center Bundles | NPC Friendships | Quests)
                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (idx, lbl) in [
                            (0, format!("献祭收集包 ({}/{})", d.completed_bundles, d.total_bundles)),
                            (1, format!("NPC 好感 ({} · 今日已聊 {})", d.npcs_sorted.len(), d.npc_talked_today)),
                            (2, format!("活跃任务 ({})", raw.quests.len())),
                        ] {
                            let st = if self.dashboard_sub_tab == idx {
                                PixelBtnStyle::Green
                            } else {
                                PixelBtnStyle::Parchment
                            };
                            if pixel_button(ui, &lbl, st).clicked() {
                                self.dashboard_sub_tab = idx;
                            }
                        }
                    });
                    ui.add_space(8.0);

                    match self.dashboard_sub_tab {
                        0 => {
                            if raw.is_joja_member {
                                pixel_badge(ui, "当前存档为 Joja 会员路线", HONEY_SOFT, WOOD_DARK);
                                ui.add_space(6.0);
                            }
                            ui.horizontal(|ui| {
                                if toggle_switch(ui, self.dashboard_only_incomplete_bundles).clicked() {
                                    self.dashboard_only_incomplete_bundles = !self.dashboard_only_incomplete_bundles;
                                }
                                ui.label(RichText::new("仅显示未完成收集包").size(12.5).color(INK_PRIMARY));
                                ui.add_space(12.0);
                                ui.label(
                                    RichText::new(format!("待提交缺口物品：{} 项", d.missing_bundle_items.len()))
                                        .size(12.5)
                                        .color(INK_MUTED),
                                );
                            });
                            ui.add_space(8.0);

                            if d.room_summaries.is_empty() {
                                ui.label(RichText::new("当前存档尚未解锁社区中心献祭或暂无收集包数据。").size(13.0).color(INK_MUTED));
                            } else {
                                for room in &d.room_summaries {
                                    if self.dashboard_only_incomplete_bundles && room.completed == room.total {
                                        continue;
                                    }
                                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                        ui.horizontal(|ui| {
                                            pixel_bold_label(ui, &room.room_label, 14.0, INK_PRIMARY);
                                            pixel_badge(
                                                ui,
                                                &format!("{}/{}", room.completed, room.total),
                                                if room.completed == room.total { JUNIMO_SOFT } else { HONEY_SOFT },
                                                if room.completed == room.total { JUNIMO_GREEN } else { WOOD_DARK },
                                            );
                                        });
                                        ui.add_space(4.0);
                                        for b in &room.bundles {
                                            if self.dashboard_only_incomplete_bundles && b.is_complete {
                                                continue;
                                            }
                                            let missing: Vec<String> = b
                                                .items
                                                .iter()
                                                .filter(|it| !it.submitted)
                                                .map(|it| {
                                                    let q = if it.quality > 0 {
                                                        format!("[{}]", crate::companion::quality_to_cn(it.quality))
                                                    } else {
                                                        String::new()
                                                    };
                                                    if it.count > 1 {
                                                        format!("{}{}×{}", it.display_name, q, it.count)
                                                    } else {
                                                        format!("{}{}", it.display_name, q)
                                                    }
                                                })
                                                .collect();
                                            ui.horizontal_wrapped(|ui| {
                                                let status_lbl = if b.is_complete {
                                                    "✓ 已完成".to_string()
                                                } else {
                                                    format!("{}/{}", b.completed_slots, b.required_count)
                                                };
                                                pixel_badge(
                                                    ui,
                                                    &status_lbl,
                                                    if b.is_complete { JUNIMO_SOFT } else { BERRY_SOFT },
                                                    if b.is_complete { JUNIMO_GREEN } else { BERRY_WARN },
                                                );
                                                pixel_bold_label(ui, &b.name, 13.0, INK_PRIMARY);
                                                if !b.is_complete && !missing.is_empty() {
                                                    ui.label(
                                                        RichText::new(format!("缺：{}", missing.join("、")))
                                                            .size(12.0)
                                                            .color(INK_MUTED),
                                                    );
                                                }
                                            });
                                        }
                                    });
                                    ui.add_space(6.0);
                                }
                            }
                        }
                        1 => {
                            ui.horizontal_wrapped(|ui| {
                                pixel_search_box(ui, &mut self.dashboard_npc_search, "搜索 NPC 名称或位置…", 220.0);
                                ui.add_space(8.0);
                                if toggle_switch(ui, self.dashboard_only_untalked_npcs).clicked() {
                                    self.dashboard_only_untalked_npcs = !self.dashboard_only_untalked_npcs;
                                }
                                ui.label(RichText::new("仅看今日未对话").size(12.5).color(INK_PRIMARY));
                                ui.add_space(8.0);
                                pixel_badge(ui, &format!("满心 {}", d.npc_maxed_hearts), JUNIMO_SOFT, JUNIMO_GREEN);
                                pixel_badge(ui, &format!("今日已送礼 {}", d.npc_gifted_today), HONEY_SOFT, WOOD_DARK);
                            });
                            ui.add_space(8.0);

                            let q = self.dashboard_npc_search.trim().to_lowercase();
                            for npc in &d.npcs_sorted {
                                if self.dashboard_only_untalked_npcs && npc.talked_today {
                                    continue;
                                }
                                if !q.is_empty()
                                    && !npc.display_name.to_lowercase().contains(&q)
                                    && !npc.name.to_lowercase().contains(&q)
                                    && !npc.location.to_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        if npc.is_birthday_today {
                                            pixel_badge(ui, "🎂 今日生日", HONEY_GOLD, INK_PRIMARY);
                                        }
                                        pixel_bold_label(ui, &npc.display_name, 13.5, INK_PRIMARY);
                                        pixel_badge(
                                            ui,
                                            &format!("♥ {}/{}", npc.hearts, npc.max_hearts),
                                            if npc.hearts >= npc.max_hearts && npc.max_hearts > 0 { JUNIMO_SOFT } else { HONEY_SOFT },
                                            if npc.hearts >= npc.max_hearts && npc.max_hearts > 0 { JUNIMO_GREEN } else { WOOD_DARK },
                                        );
                                        pixel_badge(
                                            ui,
                                            if npc.talked_today { "今日已聊 ✓" } else { "未对话" },
                                            if npc.talked_today { JUNIMO_SOFT } else { PARCHMENT_DIM },
                                            if npc.talked_today { JUNIMO_GREEN } else { INK_MUTED },
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "本周送礼 {}/2  ·  位置：{}",
                                                npc.gifts_this_week,
                                                if npc.location.is_empty() { "未知" } else { &npc.location }
                                            ))
                                            .size(12.0)
                                            .color(INK_MUTED),
                                        );
                                    });
                                });
                                ui.add_space(4.0);
                            }
                        }
                        _ => {
                            if raw.quests.is_empty() {
                                ui.label(RichText::new("当前没有进行中的任务。").size(13.0).color(INK_MUTED));
                            } else {
                                for q in &raw.quests {
                                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                        ui.horizontal(|ui| {
                                            pixel_bold_label(ui, &q.title, 14.0, INK_PRIMARY);
                                            if q.days_left > 0 {
                                                pixel_badge(ui, &format!("剩余 {} 天", q.days_left), HONEY_SOFT, WOOD_DARK);
                                            }
                                        });
                                        if !q.objective.is_empty() {
                                            ui.label(RichText::new(&q.objective).size(12.5).color(JUNIMO_GREEN));
                                        }
                                        if !q.description.is_empty() {
                                            ui.label(RichText::new(&q.description).size(12.0).color(INK_MUTED));
                                        }
                                    });
                                    ui.add_space(5.0);
                                }
                            }
                        }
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
                    clear_macos_quarantine(gd);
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
                self.onboarding_step = 4;
                self.show_onboarding = true;
            }
        }
    }

    fn render_bug_solutions_modal(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("bug_sol_dim")))
            .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(30, 12, 6, 180));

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
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("ext_import_dim")))
            .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(30, 12, 6, 180));

        let mut close_modal = false;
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
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                close_modal = true;
                            }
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
                            stardew_card(ui, JUNIMO_SOFT, JUNIMO_GREEN, |ui| {
                                pixel_bold_label(ui, "✓ 导入任务已处理完毕", 14.0, JUNIMO_GREEN);
                            });
                        }
                    }

                    if dlg.nxm_url.is_some() && self.config.nexus_api_key.trim().is_empty() {
                        ui.add_space(10.0);
                        stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                            ui.label(
                                RichText::new("检测到尚未填写 Nexus Personal API Key，填入后点击「立即下载并安装」即可自动完成：")
                                    .size(12.5)
                                    .color(BERRY_WARN),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    Vec2::new(340.0, 28.0),
                                    egui::TextEdit::singleline(&mut self.config.nexus_api_key)
                                        .password(true)
                                        .hint_text("粘贴 Nexus Personal API Key…"),
                                );
                                if pixel_chip_button(ui, "获取 Key", PixelBtnStyle::Gold).clicked() {
                                    open_url_in_browser("https://www.nexusmods.com/users/myaccount?tab=api");
                                }
                            });
                        });
                    }

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if let Some(ref u) = dlg.nxm_url {
                            if !dlg.started {
                                if pixel_button(ui, "立即下载并安装", PixelBtnStyle::Green).clicked()
                                    && !self.config.nexus_api_key.trim().is_empty()
                                {
                                    self.config.save();
                                    dlg.started = true;
                                    trigger_nxm = Some(u.clone());
                                }
                            } else if pixel_button(ui, "转入后台运行", PixelBtnStyle::Gold).clicked() {
                                close_modal = true;
                            }
                        } else if !dlg.paths.is_empty() && !dlg.started {
                            if pixel_button(ui, "确认导入至 MOD 库", PixelBtnStyle::Green).clicked() {
                                dlg.started = true;
                                trigger_paths = Some(dlg.paths.clone());
                            }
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
                RichText::new("JunimoBox 会自动将所有报错与回退动作记录到本地持久化日志（logs/junimobox.log），遇到异常可一键导出发给开发者，或直接使用下方故障回退修复。")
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
                    self.config.enable_vfs_beta = false;
                    self.config.save();
                    app_log::log_recovery("VFS", "已关闭 VFS Beta 并回退至标准符号链接模式");
                    self.set_status("已关闭 VFS Beta，回退至标准稳定隔离模式", false);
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
                            app_log::AppLogLevel::Warn => WOOD_DARK,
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
            "自动监听本地存档 · 1.6 完美度与精通 · 农场产值精算师 · 未来运势与矿层预报",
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
                pixel_badge(ui, "● 自动监听本地存档", JUNIMO_SOFT, JUNIMO_GREEN);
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
                    ui.label(RichText::new("可在「系统设置」中添加额外存档目录，点击右上角重新扫描即可。").size(12.5).color(INK_MUTED));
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
                        ui.label(RichText::new("100% 完美度总进度").size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format!("{:.1}%", rep.perfection_pct), 21.0, JUNIMO_GREEN);
                        ui.label(RichText::new(format!("{}农场 · 第{}年 {}季{}日", truncate_ellipsis(&rep.farm_name, 8), rep.year, rep.season_cn, rep.day)).size(11.0).color(INK_MUTED));
                    });
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(HONEY_GOLD), |ui| {
                        ui.label(RichText::new("爷爷的评价 (满分21)").size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format!("{} / 21 分", rep.grandpa_score), 20.0, WOOD_DARK);
                        ui.label(RichText::new(format!("点亮 {} 根蜡烛{}", rep.grandpa_candles, if rep.grandpa_candles >= 4 { " ✓ 完美雕像" } else { "" })).size(11.5).color(JUNIMO_GREEN));
                    });
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(WOOD_BORDER), |ui| {
                        ui.label(RichText::new("建筑与博物馆").size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format!("图腾 {}/4 · 馆 {}/95", rep.obelisks_built, rep.museum_donations), 15.0, INK_PRIMARY);
                        ui.label(RichText::new(if rep.has_gold_clock { "黄金时钟：已建造 ✓" } else { "黄金时钟：未建造" }).size(11.5).color(if rep.has_gold_clock { JUNIMO_GREEN } else { INK_MUTED }));
                    });
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(Color32::from_rgb(64, 142, 204)), |ui| {
                        ui.label(RichText::new("累计收益与时长").size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format_gold_compact(rep.total_money_earned), 17.5, WOOD_DARK);
                        ui.label(RichText::new(format!("游玩时长：{}", rep.play_hours_label())).size(11.5).color(INK_MUTED));
                    });
                });

                ui.add_space(10.0);

                // Sub-tabs
                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (idx, lbl) in [
                            (0, "100% 完美度与 1.6 精通"),
                            (1, "爷爷评价拆解"),
                            (2, "农场产值与加工精算师"),
                            (3, "未来运势与矿层预报"),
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
                        3 => {
                            if let Some(pred) = &self.predictor_report {
                                stardew_card(ui, CREAM_CARD, JUNIMO_GREEN, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        pixel_badge(ui, &format!("游戏种子 Seed: {}", pred.game_seed), JUNIMO_SOFT, JUNIMO_GREEN);
                                        pixel_badge(ui, &format!("已游玩 {} 天", pred.current_days_played), HONEY_SOFT, WOOD_DARK);
                                        ui.label(RichText::new("基于存档 uniqueIDForThisGame 的确定性未来 14 天预报").size(12.0).color(INK_MUTED));
                                    });
                                });
                                ui.add_space(6.0);
                                for day in &pred.upcoming_days {
                                    let lc = match day.luck_tier {
                                        4 => JUNIMO_GREEN,
                                        3 => Color32::from_rgb(66, 138, 66),
                                        2 => WOOD_DARK,
                                        1 => Color32::from_rgb(184, 96, 36),
                                        _ => BERRY_WARN,
                                    };
                                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            pixel_bold_label(
                                                ui,
                                                &format!("第{}年 {}月{}日 ({})", day.year, day.season_cn, day.day, day.weekday_cn),
                                                13.0,
                                                INK_PRIMARY,
                                            );
                                            pixel_badge(
                                                ui,
                                                &format!("{} ({:+.1}%)", day.luck_label, day.daily_luck * 100.0),
                                                PARCHMENT_BG,
                                                lc,
                                            );
                                            if !day.mushroom_floors.is_empty() {
                                                let mf: Vec<String> = day.mushroom_floors.iter().map(|l| format!("{l}层")).collect();
                                                pixel_badge(ui, &format!("蘑菇层: {}", mf.join("/")), JUNIMO_SOFT, JUNIMO_GREEN);
                                            }
                                            if !day.infested_floors.is_empty() {
                                                let inf: Vec<String> = day.infested_floors.iter().map(|l| format!("{l}层")).collect();
                                                pixel_badge(ui, &format!("怪物层: {}", inf.join("/")), BERRY_SOFT, BERRY_WARN);
                                            }
                                            if !day.special_note.is_empty() {
                                                ui.label(RichText::new(&day.special_note).size(11.5).color(INK_MUTED));
                                            }
                                        });
                                    });
                                    ui.add_space(4.0);
                                }
                            } else {
                                ui.label(RichText::new("正在读取存档游戏种子，请点击右上角「重新扫描存档」。").size(12.5).color(INK_MUTED));
                            }
                        }
                        _ => {
                            // JunimoBox Farm Profit & Artisan Actuary Engine
                            stardew_card(ui, CREAM_CARD, HONEY_GOLD, |ui| {
                                pixel_bold_label(ui, "农场产值与加工精算师（按单格日均净利排序）", 15.0, INK_PRIMARY);
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("季节:");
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
                                    ui.label("可用天数:");
                                    ui.add(egui::DragValue::new(&mut self.profit_days).range(1..=112));
                                });
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("肥料:");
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
                                    ui.label("加工方式:");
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
                                    ui.checkbox(&mut self.profit_tiller, "耕种者(+10%)");
                                    ui.checkbox(&mut self.calc_artisan, "工匠(+40%)");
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
                                    ui.label("避雷针数量:");
                                    ui.add(egui::DragValue::new(&mut self.calc_lightning_rods).range(0..=500));
                                    ui.label("太阳能板数量:");
                                    ui.add(egui::DragValue::new(&mut self.calc_solar_panels).range(0..=500));
                                    ui.label("单季雷雨天数:");
                                    ui.add(egui::DragValue::new(&mut self.calc_storm_days).range(0..=28));
                                    ui.label("目标电池组:");
                                    ui.add(egui::DragValue::new(&mut self.calc_target_batteries).range(1..=9999));
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    pixel_badge(ui, &format!("每周预计产出：{:.1} 块电池", bat.batteries_per_week), JUNIMO_SOFT, JUNIMO_GREEN);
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
                                    ui.label("小桶数量:");
                                    ui.add(egui::DragValue::new(&mut self.calc_kegs).range(1..=5000));
                                    ui.label("基础果价:");
                                    ui.add(egui::DragValue::new(&mut self.calc_fruit_price).range(10..=2000));
                                    if pixel_chip_button(ui, "上古水果(550G)", PixelBtnStyle::Parchment).clicked() {
                                        self.calc_fruit_price = 550;
                                    }
                                    if pixel_chip_button(ui, "杨桃(750G)", PixelBtnStyle::Parchment).clicked() {
                                        self.calc_fruit_price = 750;
                                    }
                                    ui.label("工匠(+40%):");
                                    if toggle_switch(ui, self.calc_artisan).clicked() {
                                        self.calc_artisan = !self.calc_artisan;
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    pixel_badge(ui, &format!("单瓶果酒：{} G", keg.wine_unit_price), HONEY_SOFT, WOOD_DARK);
                                    pixel_badge(ui, &format!("每周总收益：{}", format_gold_compact(keg.weekly_revenue)), JUNIMO_SOFT, JUNIMO_GREEN);
                                    let clock_lbl = if rep.has_gold_clock || keg.weeks_to_gold_clock == 0 {
                                        "黄金时钟资金已达标 ✓".to_string()
                                    } else {
                                        format!("距黄金时钟(1000万)还需 {} 周", keg.weeks_to_gold_clock)
                                    };
                                    pixel_badge(ui, &clock_lbl, BERRY_SOFT, BERRY_WARN);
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
        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("god_confirm_dim")))
            .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(30, 12, 6, 185));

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
                            RichText::new("上帝模式属于作弊模式：开启后可通过内置伴生 MOD 在游戏中实时修改金币、技能、时间，并向玩家背包直接发放任意原版或 Mod 物品。\n\n这可能会明显降低原版农场经营与收集乐趣，是否确认开启？")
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
                ui.label("数量:");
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
                ui.label("品质:");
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
                        .hint_text("自定义 ID 如 (O)74"),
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
                            ui.label(RichText::new("未找到匹配物品，可直接输入物品 ID 点击「按 ID 发放」。").size(12.5).color(INK_MUTED));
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
                RichText::new("支持将存档、MOD 库与 JunimoBox config.json 一并同步至网盘、NAS 或 WebDAV/FTP，异地换机即开即玩。")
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
                ui.label("目标路径/URL:");
                let w = (ui.available_width() - 180.0).max(200.0);
                ui.add_sized(
                    Vec2::new(w, 26.0),
                    egui::TextEdit::singleline(&mut self.config.cloud_sync.target_path_or_url),
                );
                if matches!(
                    self.config.cloud_sync.protocol,
                    SyncProtocol::ICloud | SyncProtocol::OneDrive | SyncProtocol::GoogleDrive | SyncProtocol::SmbFolder
                ) {
                    if pixel_chip_button(ui, "选择目录", PixelBtnStyle::Parchment).clicked() {
                        if let Some(dir) = rfd::FileDialog::new().set_title("选择云同步目录").pick_folder() {
                            self.config.cloud_sync.target_path_or_url = dir.display().to_string();
                            self.config.save();
                        }
                    }
                }
            });

            if matches!(self.config.cloud_sync.protocol, SyncProtocol::WebDav | SyncProtocol::Ftp) {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("账号:");
                    ui.add_sized(Vec2::new(150.0, 26.0), egui::TextEdit::singleline(&mut self.config.cloud_sync.username));
                    ui.label("密码/应用令牌:");
                    ui.add_sized(Vec2::new(170.0, 26.0), egui::TextEdit::singleline(&mut self.config.cloud_sync.password).password(true));
                });
            }

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.config.cloud_sync.sync_saves, "同步存档");
                ui.checkbox(&mut self.config.cloud_sync.sync_mods, "同步 MOD 库");
                ui.checkbox(&mut self.config.cloud_sync.sync_config, "同步 JunimoBox 配置");
                ui.add_space(8.0);
                let busy = self.cloud_sync_rx.is_some();
                if pixel_chip_button(ui, if busy { "同步中…" } else { "⬆ 上传至云端" }, PixelBtnStyle::Green).clicked() && !busy {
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
                        ui.label(RichText::new("每周/换季自动拍快照:").size(12.0).color(INK_MUTED));
                    });
                });

                if let Some((root, folder)) = self.timelapse_selected_save.clone() {
                    let frames = list_timelapse_frames(&folder);
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        pixel_badge(ui, &format!("已累计 {} 帧带边框农场快照", frames.len()), JUNIMO_SOFT, JUNIMO_GREEN);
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
                                match export_timelapse_media(&folder, ext) {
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
                        ui.label(RichText::new("自动添加 JunimoBox 品牌边框:").size(12.0).color(INK_MUTED));
                    });
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if pixel_button(ui, "📸 立即通过伴生 MOD 截取纯净地图画面", PixelBtnStyle::Gold).clicked() {
                        if self.companion.is_live_save_loaded() {
                            self.companion.request_screenshot();
                        } else {
                            self.set_status("请先启动游戏并进入存档，伴生 MOD 将自动屏蔽 UI 截取纯净画面", true);
                        }
                    }
                    if pixel_chip_button(ui, "给本地图片加 JunimoBox 边框", PixelBtnStyle::Parchment).clicked() {
                        if let Some(file) = rfd::FileDialog::new()
                            .set_title("选择要添加 JunimoBox 边框的图片")
                            .add_filter("图片", &["png", "jpg", "jpeg"])
                            .pick_file()
                        {
                            match frame_existing_screenshot(&file, "STARDEW SNAP") {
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
                    pixel_badge(ui, "单 Mod 占用", JUNIMO_SOFT, JUNIMO_GREEN);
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
                                            if self.selected_keybind_cap.as_deref() == Some(*cap) { 2.5 } else { 1.5 },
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
                                KeybindOwnerKind::Mod => ("Mod", JUNIMO_SOFT, JUNIMO_GREEN),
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
                        ui.label(RichText::new("该按键当前未被任何系统或 Mod 占用，可放心分配。").size(12.5).color(JUNIMO_GREEN));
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

        let screen = ctx.screen_rect();
        ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::new("cg_dim")))
            .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(30, 12, 6, 185));

        let mut close = false;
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
                                ui.label(RichText::new("（该 Mod 无可预览立绘/贴图，请按名称选择）").size(12.0).color(INK_MUTED));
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
                                ui.label(RichText::new("（该 Mod 无可预览立绘/贴图，请按名称选择）").size(12.0).color(INK_MUTED));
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
        } else if let Some(ni) = next_idx {
            self.open_conflict_gallery(ni, ctx);
        }
        if let Some(dn) = disable_name {
            if let Ok(msg) = self.disable_in_active_profile_by_name(&dn) {
                self.set_status(msg, false);
            }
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

    fn render_config_bridge_conflict_modal(&mut self, ctx: &egui::Context) {
        let mut choice: Option<ConfigBridgeMode> = None;
        let mut snooze = false;
        let menu_present = !self.config_bridge_conflict.is_empty();
        let game_running = self.smapi_proc.is_some();

        egui::Window::new("选择祝尼魔设置中心的工作方式")
            .collapsible(false)
            .resizable(false)
            .default_width(580.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("祝尼魔设置中心让你在 JunimoBox 里读写其他 Mod 的设置。请选择它和游戏内设置菜单的配合方式，之后可在「系统设置 › 伴生 MOD」里随时更改：")
                        .size(13.0)
                        .color(INK_PRIMARY),
                );
                if menu_present {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("当前方案已启用独立设置菜单。")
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
                    RichText::new("不装独立设置菜单，由伴生 MOD 直接接收其他 Mod 的设置，只在 JunimoBox 里调整。把设置菜单设为「必需前置」的 Mod 仍需要同步模式。")
                        .size(12.0)
                        .color(INK_MUTED),
                );
                ui.add_space(8.0);

                if pixel_button(ui, "3. 关闭祝尼魔设置中心", PixelBtnStyle::Parchment).clicked() {
                    choice = Some(ConfigBridgeMode::Off);
                }
                ui.label(
                    RichText::new("JunimoBox 不再读写其他 Mod 的设置。")
                        .size(12.0)
                        .color(INK_MUTED),
                );

                if game_running {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("游戏正在运行：所选方式会在下次启动游戏时生效。")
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

        egui::Window::new("SMAPI 网页日志解析器 · smapi.io/log")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(680.0)
            .default_height(480.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new("粘贴任意 smapi.io/log/<id> 分享链接或日志 ID，即可在本地可视化评分、解析所有已加载/跳过 Mod 与报错并一键修复。")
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
                    if pixel_button(
                        ui,
                        if busy { "解析中…" } else { "开始解析" },
                        PixelBtnStyle::Green,
                    )
                    .clicked()
                        && !busy
                    {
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
                            pixel_badge(ui, &format!("已加载 {} Mod", res.summary.active_count), JUNIMO_SOFT, JUNIMO_GREEN);
                            pixel_badge(ui, &format!("异常/跳过 {} 项", res.summary.error_or_skipped_count), BERRY_SOFT, BERRY_WARN);
                            pixel_badge(ui, &format!("共 {} 行", res.total_lines), PARCHMENT_BG, INK_MUTED);
                        });
                        ui.label(RichText::new(&res.summary.headline).size(12.5).color(INK_PRIMARY));
                    });

                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        if res.alerts.is_empty() {
                            ui.label(RichText::new("未发现需要处理的报错或警告！").size(13.0).color(JUNIMO_GREEN));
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
                                            if alert.fix != AutoFix::None {
                                                if pixel_chip_button(ui, "一键修复", PixelBtnStyle::Gold).clicked() {
                                                    pending_fix = Some(alert.fix.clone());
                                                }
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

    fn render_i18n_audit_subview(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(ui, "Mod 汉化完整度与占位符校验器", 15.0, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_button(ui, "重新扫描所有 Mod 汉化", PixelBtnStyle::Gold).clicked() {
                        let pairs: Vec<(String, PathBuf)> = self.mods.iter().map(|m| (m.name.clone(), m.path.clone())).collect();
                        self.i18n_audit_reports = scan_all_mods_i18n(&pairs);
                        self.i18n_audit_scanned = true;
                    }
                });
            });
            ui.label(
                RichText::new("自动对比每个 Mod 的 i18n/default.json 与 zh.json / zh-CN.json，精准定位漏译词条、过期词条、损坏的 {{变量}} 占位符与 JSON 语法错误。")
                    .size(12.0)
                    .color(INK_MUTED),
            );
        });
        ui.add_space(8.0);

        if self.i18n_audit_reports.is_empty() {
            stardew_panel(ui, |ui| {
                ui.label(RichText::new("当前 Mod 库中未发现包含 i18n/default.json 的 Mod。").size(13.0).color(INK_MUTED));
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
                            pixel_badge(ui, &format!("缺 {} 词条", rep.missing_keys.len()), BERRY_SOFT, BERRY_WARN);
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
                ui.checkbox(&mut self.farm_planner.show_sprinkler_overlay, "显示洒水器灌溉区");
                ui.checkbox(&mut self.farm_planner.show_scarecrow_overlay, "显示稻草人防护区");
                ui.checkbox(&mut self.farm_planner.show_junimo_overlay, "显示祝尼魔收获区");
                ui.separator();
                pixel_badge(ui, &format!("农田 {crops}（已灌溉 {watered}）"), JUNIMO_SOFT, JUNIMO_GREEN);
                pixel_badge(ui, &format!("洒水器 {sprinklers} · 建筑 {buildings}"), HONEY_SOFT, WOOD_DARK);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_chip_button(ui, "导出蓝图 PNG", PixelBtnStyle::Gold).clicked() {
                        if let Some(save_to) = rfd::FileDialog::new()
                            .set_file_name("JunimoBox-Farm-Blueprint.png")
                            .add_filter("PNG 图片", &["png"])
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
                        Stroke::new(0.5, Color32::from_rgba_unmultiplied(40, 28, 16, 55)),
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
