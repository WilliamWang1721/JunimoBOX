//! Zero-dependency Stardew-style UI sound effect player for JunimoBox.
//! - macOS: caches embedded WAVs once in temp dir and plays non-blockingly via `/usr/bin/afplay`.
//! - Windows: plays directly from memory via Win32 `winmm::PlaySoundW(SND_MEMORY | SND_ASYNC)` (zero temp files).
//! - Linux: caches WAVs once in RAM-backed `$XDG_RUNTIME_DIR` and plays via PipeWire (`pw-play`), PulseAudio (`paplay`), or ALSA (`aplay`).

use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(any(target_os = "macos", target_os = "linux"))]
use std::sync::atomic::AtomicUsize;

static SFX_ENABLED: AtomicBool = AtomicBool::new(true);
#[cfg(any(target_os = "macos", target_os = "linux"))]
static ACTIVE_PLAYERS: AtomicUsize = AtomicUsize::new(0);
#[cfg(any(target_os = "macos", target_os = "linux"))]
const MAX_CONCURRENT_SFX: usize = 4;

pub fn set_sfx_enabled(enabled: bool) {
    SFX_ENABLED.store(enabled, Ordering::Relaxed);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sfx {
    JunimoChirp,
    SuccessChime,
    CoopConnect,
    SleepSave,
}

impl Sfx {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::JunimoChirp => include_bytes!("../assets/sfx/junimo_chirp.wav"),
            Self::SuccessChime => include_bytes!("../assets/sfx/success_chime.wav"),
            Self::CoopConnect => include_bytes!("../assets/sfx/coop_connect.wav"),
            Self::SleepSave => include_bytes!("../assets/sfx/sleep_save.wav"),
        }
    }

    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn filename(self) -> &'static str {
        match self {
            Self::JunimoChirp => "junimo_chirp.wav",
            Self::SuccessChime => "success_chime.wav",
            Self::CoopConnect => "coop_connect.wav",
            Self::SleepSave => "sleep_save.wav",
        }
    }
}

#[cfg(target_os = "linux")]
fn detect_linux_audio_player() -> Option<&'static str> {
    use std::process::{Command, Stdio};
    use std::sync::OnceLock;
    static PLAYER: OnceLock<Option<&'static str>> = OnceLock::new();
    *PLAYER.get_or_init(|| {
        ["pw-play", "paplay", "aplay"].into_iter().find(|&bin| {
            Command::new(bin)
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok()
        })
    })
}

pub fn play_sfx(sfx: Sfx) {
    if !SFX_ENABLED.load(Ordering::Relaxed) {
        return;
    }

    #[cfg(target_os = "macos")]
    {
        if ACTIVE_PLAYERS.fetch_add(1, Ordering::AcqRel) >= MAX_CONCURRENT_SFX {
            ACTIVE_PLAYERS.fetch_sub(1, Ordering::AcqRel);
            return;
        }
        std::thread::spawn(move || {
            struct Guard;
            impl Drop for Guard {
                fn drop(&mut self) {
                    ACTIVE_PLAYERS.fetch_sub(1, Ordering::AcqRel);
                }
            }
            let _g = Guard;
            let dir = std::env::temp_dir().join("junimobox_sfx_cache");
            let p = dir.join(sfx.filename());
            if !p.is_file() {
                let _ = crate::config::atomic_write(&p, sfx.bytes());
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

    #[cfg(target_os = "linux")]
    {
        let Some(player) = detect_linux_audio_player() else {
            return;
        };
        if ACTIVE_PLAYERS.fetch_add(1, Ordering::AcqRel) >= MAX_CONCURRENT_SFX {
            ACTIVE_PLAYERS.fetch_sub(1, Ordering::AcqRel);
            return;
        }
        std::thread::spawn(move || {
            struct Guard;
            impl Drop for Guard {
                fn drop(&mut self) {
                    ACTIVE_PLAYERS.fetch_sub(1, Ordering::AcqRel);
                }
            }
            let _g = Guard;
            let base = std::env::var_os("XDG_RUNTIME_DIR")
                .filter(|v| !v.is_empty())
                .map(std::path::PathBuf::from)
                .unwrap_or_else(std::env::temp_dir);
            let dir = base.join("junimobox_sfx_cache");
            let p = dir.join(sfx.filename());
            if !p.is_file() {
                let _ = crate::config::atomic_write(&p, sfx.bytes());
            }
            let mut cmd = std::process::Command::new(player);
            if player == "pw-play" {
                cmd.args(["--volume", "0.65"]);
            } else if player == "aplay" {
                cmd.arg("-q");
            }
            let _ = cmd
                .arg(&p)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        });
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = sfx.bytes();
    }
}
