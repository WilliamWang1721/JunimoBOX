#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod app_log;
mod backup;
mod changelog;
mod mod_org;
mod mod_versions;
mod companion;
mod gift_guide;
mod github_http;
mod notifications;
mod checkup;
mod compat_db;
mod farm_planner;
mod i18n_audit;
mod cloud_sync;
mod hotkey_mapping;
mod keybinds;
mod predictor;
mod shopping_list;
mod right_now;
mod coop_hub;
mod process_ctrl;
mod save_bundle;
mod save_slimmer;
mod live_photo;
mod timelapse;
mod xnb;
mod config;
mod cp_preview;
mod diagnostics;
mod editor;
mod env_check;
mod gmcm;
mod i18n;
mod macos_menu;
mod mods;
mod collections;
mod fomod;
mod nexus;
mod nexus_thumbs;
mod coop_crypto;
mod coop_sync;
mod coop_sync_archive;
mod save_mod_package;
mod p2p;
mod tailscale;
mod perf;
mod profiler_debug;
mod self_update;
mod sfx;
mod pixel_icons;
mod presets;
mod seasons;
mod primary_save;
mod profiles;
mod smapi;
mod smapi_log;
mod smapi_shortlink;
mod bisect;
mod vfs;
mod theme;
mod theme_bridge;
mod theme_registry;
mod translate;
mod updates;
mod wiki;
mod wiki_webview;
#[cfg(any(windows, test))]
mod windows_renderer;
mod loading_anim;
mod util;

#[cfg(any(windows, target_os = "linux", test))]
fn show_update_recovery(target: &std::path::Path) {
    // Only the locale is needed; do not start a migration or load a game.
    #[derive(serde::Deserialize)]
    struct Language {
        ui_lang: String,
    }
    let locale = std::fs::read(config::AppConfig::data_root_dir().join("config.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Language>(&bytes).ok())
        .map(|cfg| i18n::AppLang::from_code(&cfg.ui_lang))
        .unwrap_or_else(i18n::detect_system_lang);
    i18n::set_active_lang(locale);
    let help = i18n::tr(
        "上次更新未完成。请保留以下文件夹，并将完整的 JunimoBOX 安装到新文件夹后再打开。",
        "上次更新未完成。請保留以下資料夾，並將完整的 JunimoBOX 安裝到新資料夾後再開啟。",
        "The last update did not finish. Keep the folder below and install a complete copy of JunimoBOX in a new folder before opening it.",
    );
    let message = format!("{help}\n\n{}", target.parent().unwrap_or(target).display());
    eprintln!("{message}");
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("JunimoBOX")
        .set_description(message)
        .show();
}

fn main() -> eframe::Result {
    let nxm_urls: Vec<String> = std::env::args()
        .skip(1)
        .filter(|arg| arg.starts_with("nxm://"))
        .collect();
    let got_nxm = !nxm_urls.is_empty();

    let existing = macos_menu::windows_single_instance_mutex_already_running();
    // Never consume an update during a link handoff, a launch with arguments,
    // or an active app session. No game or UI job is owned at this point.
    let normal = !existing && std::env::args_os().len() == 1;
    let _update_lease = match self_update::automatic::startup(normal) {
        self_update::automatic::Startup::HandedOff | self_update::automatic::Startup::Busy => return Ok(()),
        #[cfg(any(windows, target_os = "linux", test))]
        self_update::automatic::Startup::Recovery(target) => {
            show_update_recovery(&target);
            return Ok(());
        }
        self_update::automatic::Startup::Continue(lease) => lease,
    };

    // Neither forwarding nor persisting a link is safe during an unresolved
    // swap. Keep our lease while forwarding, even if this process exits early.
    #[cfg(target_os = "linux")]
    if macos_menu::linux_single_instance_handoff(&nxm_urls) && got_nxm {
        return Ok(());
    }
    for url in &nxm_urls {
        nexus::enqueue_nxm_url(url);
    }
    if existing && got_nxm {
        return Ok(());
    }
    if normal {
        self_update::cleanup_old_exe_backup();
    }

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("JunimoBOX")
        .with_inner_size([1120.0, 760.0])
        .with_min_inner_size([860.0, 580.0])
        .with_transparent(false)
        .with_drag_and_drop(true);
    #[cfg(target_os = "macos")]
    let startup_config = config::AppConfig::load();
    #[cfg(target_os = "macos")]
    {
        viewport = app::mac_chrome::configure(viewport, &startup_config);
    }
    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    #[cfg(windows)]
    return windows_renderer::run(options);

    #[cfg(not(windows))]
    eframe::run_native(
        "JunimoBOX",
        options,
        #[cfg(not(target_os = "macos"))]
        Box::new(|cc| Ok(Box::new(app::JunimoApp::new(cc)))),
        #[cfg(target_os = "macos")]
        Box::new(move |cc| Ok(Box::new(app::JunimoApp::with_config(cc, || startup_config)))),
    )
}

fn load_window_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../assets/AppIcon.png");
    let img = image::load_from_memory(bytes).ok()?.resize_exact(
        256,
        256,
        image::imageops::FilterType::Lanczos3,
    );
    let rgba = img.to_rgba8();
    Some(egui::IconData {
        rgba: rgba.into_raw(),
        width: 256,
        height: 256,
    })
}
