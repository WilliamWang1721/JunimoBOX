//! Zero-dependency Stardew-style UI sound effect player for JunimoBox.
//! - macOS: caches embedded WAVs once in temp dir and plays non-blockingly via `/usr/bin/afplay`.
//! - Windows: plays directly from memory via Win32 `winmm::PlaySoundW(SND_MEMORY | SND_ASYNC)` (zero temp files).

use std::sync::atomic::{AtomicBool, Ordering};

static SFX_ENABLED: AtomicBool = AtomicBool::new(true);

pub fn set_sfx_enabled(enabled: bool) {
    SFX_ENABLED.store(enabled, Ordering::Relaxed);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sfx {
    UiClick,
    UiTab,
    ModToggleOn,
    ModToggleOff,
    JunimoChirp,
    LaunchGame,
    SuccessChime,
    CoopConnect,
    SleepSave,
    ErrorThud,
}

impl Sfx {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::UiClick => include_bytes!("../assets/sfx/ui_click.wav"),
            Self::UiTab => include_bytes!("../assets/sfx/ui_tab.wav"),
            Self::ModToggleOn => include_bytes!("../assets/sfx/mod_toggle_on.wav"),
            Self::ModToggleOff => include_bytes!("../assets/sfx/mod_toggle_off.wav"),
            Self::JunimoChirp => include_bytes!("../assets/sfx/junimo_chirp.wav"),
            Self::LaunchGame => include_bytes!("../assets/sfx/launch_game.wav"),
            Self::SuccessChime => include_bytes!("../assets/sfx/success_chime.wav"),
            Self::CoopConnect => include_bytes!("../assets/sfx/coop_connect.wav"),
            Self::SleepSave => include_bytes!("../assets/sfx/sleep_save.wav"),
            Self::ErrorThud => include_bytes!("../assets/sfx/error_thud.wav"),
        }
    }

    #[cfg(target_os = "macos")]
    fn filename(self) -> &'static str {
        match self {
            Self::UiClick => "ui_click.wav",
            Self::UiTab => "ui_tab.wav",
            Self::ModToggleOn => "mod_toggle_on.wav",
            Self::ModToggleOff => "mod_toggle_off.wav",
            Self::JunimoChirp => "junimo_chirp.wav",
            Self::LaunchGame => "launch_game.wav",
            Self::SuccessChime => "success_chime.wav",
            Self::CoopConnect => "coop_connect.wav",
            Self::SleepSave => "sleep_save.wav",
            Self::ErrorThud => "error_thud.wav",
        }
    }
}

pub fn play_sfx(sfx: Sfx) {
    if !SFX_ENABLED.load(Ordering::Relaxed) {
        return;
    }

    #[cfg(target_os = "macos")]
    {
        std::thread::spawn(move || {
            let dir = std::env::temp_dir().join("junimobox_sfx_cache");
            let _ = std::fs::create_dir_all(&dir);
            let p = dir.join(sfx.filename());
            if !p.is_file() {
                let _ = std::fs::write(&p, sfx.bytes());
            }
            let _ = std::process::Command::new("/usr/bin/afplay")
                .args(["-v", "0.65"])
                .arg(&p)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        });
    }

    #[cfg(target_os = "windows")]
    {
        #[link(name = "winmm")]
        extern "system" {
            fn PlaySoundW(psz_sound: *const u8, hmod: *mut core::ffi::c_void, fdw_sound: u32) -> i32;
        }
        const SND_ASYNC: u32 = 0x0001;
        const SND_NODEFAULT: u32 = 0x0002;
        const SND_MEMORY: u32 = 0x0004;
        let data = sfx.bytes();
        unsafe {
            PlaySoundW(data.as_ptr(), core::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
        }
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = sfx.bytes();
    }
}
