use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
#[cfg(not(target_os = "windows"))]
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueSeverity {
    Warning,
    Critical,
}

#[derive(Debug, Clone)]
pub struct EnvBottleneck {
    pub severity: IssueSeverity,
    pub title: String,
    pub detail: String,
    pub suggestion: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct StorageReport {
    pub target_path: PathBuf,
    pub is_external: bool,
    pub protocol: String,
    pub link_speed_label: String,
    pub is_hdd: bool,
    pub read_mb_s: Option<f64>,
    pub write_mb_s: Option<f64>,
    pub free_gb: Option<f64>,
}

#[derive(Debug, Clone)]
pub struct EnvCheckReport {
    pub cpu_cores: usize,
    pub total_ram_gb: Option<f64>,
    pub storage: Option<StorageReport>,
    pub bottlenecks: Vec<EnvBottleneck>,
}

impl EnvCheckReport {
    pub fn is_healthy(&self) -> bool {
        self.bottlenecks.is_empty()
    }
}

/// Returns `true` when running on Valve Steam Deck hardware or SteamOS.
pub fn is_steam_deck() -> bool {
    #[cfg(target_os = "linux")]
    {
        let steam_deck_env = std::env::var("SteamDeck").ok();
        let dmi_board = fs::read_to_string("/sys/devices/virtual/dmi/id/board_name").ok();
        let dmi_product = fs::read_to_string("/sys/devices/virtual/dmi/id/product_name").ok();
        let os_release = fs::read_to_string("/etc/os-release").ok();
        detect_steam_deck_from_signals(
            steam_deck_env.as_deref(),
            dmi_board.as_deref(),
            dmi_product.as_deref(),
            os_release.as_deref(),
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Returns `true` when running inside SteamOS Gaming Mode (Gamescope session).
pub fn is_steamos_gaming_mode() -> bool {
    #[cfg(target_os = "linux")]
    {
        let steam_gamepad_ui = std::env::var("SteamGamepadUI").ok();
        let xdg_current_desktop = std::env::var("XDG_CURRENT_DESKTOP").ok();
        let gamescope_wayland = std::env::var("GAMESCOPE_WAYLAND_DISPLAY").ok();
        let wayland_display = std::env::var("WAYLAND_DISPLAY").ok();
        detect_steamos_gaming_mode_from_env(
            steam_gamepad_ui.as_deref(),
            xdg_current_desktop.as_deref(),
            gamescope_wayland.as_deref(),
            wayland_display.as_deref(),
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Detects how JunimoBOX is packaged on Linux: `"AppImage"`, `"Flatpak"`, or `"Native"`.
pub fn detect_linux_package_format() -> &'static str {
    let appimage = std::env::var("APPIMAGE").ok();
    let flatpak_id = std::env::var("FLATPAK_ID").ok();
    detect_package_format_from_env(appimage.as_deref(), flatpak_id.as_deref())
}

/// Returns `true` if `systemd-inhibit` is available on Linux for AFK sleep prevention.
pub fn has_systemd_inhibit() -> bool {
    #[cfg(target_os = "linux")]
    {
        if Path::new("/usr/bin/systemd-inhibit").is_file()
            || Path::new("/bin/systemd-inhibit").is_file()
        {
            return true;
        }
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                if dir.join("systemd-inhibit").is_file() {
                    return true;
                }
            }
        }
        false
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

/// Scans standard Steam Deck microSD, SteamOS internal Steam, and Flatpak Steam locations
/// for existing `Stardew Valley` installations.
pub fn detect_steam_deck_stardew_paths() -> Vec<PathBuf> {
    #[cfg(target_os = "linux")]
    {
        let user_home = std::env::var_os("HOME").map(PathBuf::from);
        collect_steam_deck_stardew_paths(
            Path::new("/run/media"),
            Path::new("/home/deck"),
            user_home.as_deref(),
        )
    }
    #[cfg(not(target_os = "linux"))]
    {
        Vec::new()
    }
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn detect_steam_deck_from_signals(
    steam_deck_env: Option<&str>,
    dmi_board: Option<&str>,
    dmi_product: Option<&str>,
    os_release: Option<&str>,
) -> bool {
    if let Some(v) = steam_deck_env {
        let t = v.trim();
        if t == "1" || t.eq_ignore_ascii_case("true") {
            return true;
        }
    }
    if let Some(board) = dmi_board {
        let b = board.trim();
        if b.eq_ignore_ascii_case("Jupiter") || b.eq_ignore_ascii_case("Galileo") {
            return true;
        }
    }
    if let Some(product) = dmi_product {
        let p = product.trim().to_ascii_lowercase();
        if p.contains("steam deck") || p == "jupiter" || p == "galileo" {
            return true;
        }
    }
    if let Some(osr) = os_release {
        for line in osr.lines() {
            let trimmed = line.trim();
            if let Some(val) = trimmed.strip_prefix("ID=") {
                let id = val.trim().trim_matches('"');
                if id.eq_ignore_ascii_case("steamos") {
                    return true;
                }
            } else if let Some(val) = trimmed.strip_prefix("VARIANT_ID=") {
                let vid = val.trim().trim_matches('"');
                if vid.eq_ignore_ascii_case("steamdeck") {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn detect_steamos_gaming_mode_from_env(
    steam_gamepad_ui: Option<&str>,
    xdg_current_desktop: Option<&str>,
    gamescope_wayland: Option<&str>,
    wayland_display: Option<&str>,
) -> bool {
    if let Some(v) = steam_gamepad_ui {
        let t = v.trim();
        if t == "1" || t.eq_ignore_ascii_case("true") {
            return true;
        }
    }
    if let Some(desk) = xdg_current_desktop {
        if desk.to_ascii_lowercase().contains("gamescope") {
            return true;
        }
    }
    if let Some(gs) = gamescope_wayland {
        if !gs.trim().is_empty() {
            return true;
        }
    }
    if let Some(wd) = wayland_display {
        if wd.trim().to_ascii_lowercase().starts_with("gamescope") {
            return true;
        }
    }
    false
}

fn detect_package_format_from_env(
    appimage: Option<&str>,
    flatpak_id: Option<&str>,
) -> &'static str {
    if appimage.map(|s| !s.trim().is_empty()).unwrap_or(false) {
        return "AppImage";
    }
    if flatpak_id.map(|s| !s.trim().is_empty()).unwrap_or(false) {
        return "Flatpak";
    }
    "Native"
}

#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn collect_steam_deck_stardew_paths(
    run_media_root: &Path,
    deck_home: &Path,
    user_home: Option<&Path>,
) -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    // 1. Legacy SteamOS microSD mount: /run/media/mmcblk0p1/steamapps/common/Stardew Valley
    candidates.push(run_media_root.join("mmcblk0p1/steamapps/common/Stardew Valley"));

    // 2. SteamOS 3.5+ per-user removable media mounts: /run/media/deck/*/steamapps/common/Stardew Valley
    let deck_media = run_media_root.join("deck");
    if let Ok(entries) = fs::read_dir(&deck_media) {
        let mut mounts: Vec<PathBuf> = entries
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        mounts.sort();
        for mount in mounts {
            candidates.push(mount.join("steamapps/common/Stardew Valley"));
            candidates.push(mount.join("SteamLibrary/steamapps/common/Stardew Valley"));
        }
    }

    // 3. Default SteamOS internal Steam library: /home/deck/.local/share/Steam/steamapps/common/Stardew Valley
    candidates.push(deck_home.join(".local/share/Steam/steamapps/common/Stardew Valley"));

    // 4. Flatpak Steam library: ~/.var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common/Stardew Valley
    if let Some(home) = user_home {
        candidates.push(
            home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common/Stardew Valley"),
        );
    }
    candidates.push(
        deck_home.join(".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common/Stardew Valley"),
    );

    let mut found = Vec::new();
    let mut seen_canon = Vec::new();
    for path in candidates {
        if !path.is_dir() {
            continue;
        }
        let canon = fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if !seen_canon.contains(&canon) {
            seen_canon.push(canon);
            found.push(path);
        }
    }
    found
}

/// Spawn a silent background environment & external-drive link speed check (zero UI blocking).
pub fn spawn_silent_env_check(
    game_dir: Option<PathBuf>,
    library_dir: PathBuf,
) -> Receiver<EnvCheckReport> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let report = run_env_check(game_dir.as_deref(), &library_dir);
        let _ = tx.send(report);
    });
    rx
}

pub fn run_env_check(game_dir: Option<&Path>, library_dir: &Path) -> EnvCheckReport {
    let cpu_cores = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let total_ram_gb = detect_total_ram_gb();

    let probe_target = game_dir
        .filter(|p| p.exists())
        .unwrap_or(library_dir);
    let storage = inspect_storage(probe_target);

    let mut bottlenecks = Vec::new();

    // 1. CPU check
    if cpu_cores < 4 {
        bottlenecks.push(EnvBottleneck {
            severity: IssueSeverity::Warning,
            title: format!("CPU 核心数偏少（{cpu_cores} 核）"),
            detail: "星露谷加载大型 Mod 整合包时，SMAPI 初始化与 Content Patcher 补丁编译依赖多核处理能力。".into(),
            suggestion: "建议游玩前关闭浏览器及后台高占用程序，避免同时开启过多大型地图扩展。".into(),
        });
    }

    // 2. RAM check (< 7.2 GB catches 4GB/6GB machines without false-warning 8GB MacBook Air)
    if let Some(ram) = total_ram_gb {
        if ram < 7.2 {
            bottlenecks.push(EnvBottleneck {
                severity: IssueSeverity::Critical,
                title: format!("物理内存偏低（{ram:.1} GB）"),
                detail: "星露谷原版 + SMAPI + 大型扩展整合包（如 SVE / RSV）常占用 3–6 GB 内存，低内存设备易出现卡顿或闪退。".into(),
                suggestion: "建议游玩前关闭其他占用内存的应用，并控制同时启用的大型内容扩展数量。".into(),
            });
        }
    }

    // 3. External drive link speed, media type, real I/O throughput & free space
    if let Some(ref st) = storage {
        let low_usb2 = st.link_speed_label.contains("480 Mb")
            || st.link_speed_label.contains("USB 2.0")
            || st.link_speed_label.contains("12 Mb");

        if st.is_external && low_usb2 {
            bottlenecks.push(EnvBottleneck {
                severity: IssueSeverity::Critical,
                title: format!("外置硬盘连接速率过低（{}）", st.link_speed_label),
                detail: "游戏目录位于外部硬盘，但当前协商速率仅停留在 USB 2.0 级别，加载多 Mod 贴图与进出场景切换会出现明显卡顿。".into(),
                suggestion: "请更换支持 USB 3.2 / 雷雳 (Thunderbolt) 的高速数据线，并插到电脑原生高速 USB-C / USB 3 接口（避免经由低速扩展坞转接）。".into(),
            });
        } else if st.is_hdd {
            bottlenecks.push(EnvBottleneck {
                severity: IssueSeverity::Warning,
                title: if st.is_external {
                    "游戏位于外置机械硬盘（HDD）".into()
                } else {
                    "游戏位于机械硬盘（HDD）".into()
                },
                detail: "SMAPI 启动时需要随机读取成百上千个 Mod 的 manifest 与贴图碎片文件，机械硬盘随机读写延迟较高。".into(),
                suggestion: "建议将星露谷游戏目录或中央 Mod 库迁移至固态硬盘（SSD），可显著缩短启动与过图时间。".into(),
            });
        }

        // Use fsync-flushed physical write speed (immune to OS RAM page-cache inflation!)
        if let Some(write_mb) = st.write_mb_s {
            let is_sd_card = st.protocol == "SD/MMC";
            if is_sd_card && write_mb < 55.0 {
                bottlenecks.push(EnvBottleneck {
                    severity: IssueSeverity::Warning,
                    title: format!("microSD 存储卡落盘速率偏低（实测 {:.0} MB/s）", write_mb),
                    detail: "当前游戏或 Mod 库位于 microSD 卡上，随机小文件读写速度较慢时，大型整合包启动与过图加载耗时可能偏长。".into(),
                    suggestion: "建议使用 A2 / U3 规格高速 microSD 卡，或将大型整合包与星露谷迁移至内置 NVMe SSD。".into(),
                });
            } else if write_mb < 45.0 && !low_usb2 {
                bottlenecks.push(EnvBottleneck {
                    severity: IssueSeverity::Warning,
                    title: format!("游戏所在磁盘实际落盘吞吐偏低（实测 {:.0} MB/s）", write_mb),
                    detail: if st.is_external {
                        "检测到外置硬盘同步落盘速率偏低，可能受限于 USB 2.0 线材、低速扩展坞带宽或磁盘介质性能。".into()
                    } else {
                        "当前磁盘同步落盘速率偏低，大型整合包启动、存档备份与 Mod 解压耗时可能较长。".into()
                    },
                    suggestion: if st.is_external {
                        "建议直连高速 USB-C / 雷雳口，并确认使用 USB 3.2 / 雷雳高速数据线。".into()
                    } else {
                        "建议确保磁盘未处于高负载状态，或将游戏移至速度更快的 SSD 分区。".into()
                    },
                });
            }
        }

        if let Some(free_gb) = st.free_gb {
            if free_gb < 5.0 {
                bottlenecks.push(EnvBottleneck {
                    severity: IssueSeverity::Critical,
                    title: format!("磁盘剩余空间不足（仅剩 {free_gb:.1} GB）"),
                    detail: "可用空间过低会导致存档自动备份失败、Mod 压缩包解压中断或系统虚拟内存受限。".into(),
                    suggestion: "建议至少预留 5–10 GB 可用空间，或在「系统设置」开启便携模式将数据存放至大容量磁盘。".into(),
                });
            }
        }
    }

    // 4. Steam Deck & Linux runtime checks (GameScope viewport + systemd-inhibit availability)
    #[cfg(target_os = "linux")]
    {
        if is_steam_deck() && is_steamos_gaming_mode() {
            bottlenecks.push(EnvBottleneck {
                severity: IssueSeverity::Warning,
                title: "检测到 Steam Deck 游戏模式（GameScope 1280×800）".into(),
                detail: "当前运行在 SteamOS 游戏模式 1280×800 视口下，部分多栏面板可能偏紧凑，且文件选择器体验不如桌面模式完整。".into(),
                suggestion: "建议在 Steam 属性中将分辨率设为「原生（Native）」并启用右触控板模拟鼠标；批量整理大型整合包时建议切回桌面模式。".into(),
            });
        }

        if detect_linux_package_format() != "Flatpak" && !has_systemd_inhibit() {
            bottlenecks.push(EnvBottleneck {
                severity: IssueSeverity::Warning,
                title: "未检测到 systemd-inhibit（挂机防休眠不可用）".into(),
                detail: "Linux 端后台挂机（AFK）防休眠依赖 systemd-inhibit，当前环境未找到该命令，长时间挂机时系统可能自动息屏休眠。".into(),
                suggestion: "请确认系统已安装 systemd，或在桌面电源管理中手动关闭挂机期间的自动休眠。".into(),
            });
        }
    }

    EnvCheckReport {
        cpu_cores,
        total_ram_gb,
        storage,
        bottlenecks,
    }
}

fn detect_total_ram_gb() -> Option<f64> {
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("sysctl").args(["-n", "hw.memsize"]).output().ok()?;
        let s = String::from_utf8_lossy(&out.stdout);
        let bytes: u64 = s.trim().parse().ok()?;
        return Some(bytes as f64 / (1024.0 * 1024.0 * 1024.0));
    }
    #[cfg(target_os = "windows")]
    {
        #[repr(C)]
        struct MEMORYSTATUSEX {
            dw_length: u32,
            dw_memory_load: u32,
            ull_total_phys: u64,
            ull_avail_phys: u64,
            ull_total_page_file: u64,
            ull_avail_page_file: u64,
            ull_total_virtual: u64,
            ull_avail_virtual: u64,
            ull_avail_extended_virtual: u64,
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn GlobalMemoryStatusEx(lp_buffer: *mut MEMORYSTATUSEX) -> i32;
        }
        let mut ms = MEMORYSTATUSEX {
            dw_length: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            dw_memory_load: 0,
            ull_total_phys: 0,
            ull_avail_phys: 0,
            ull_total_page_file: 0,
            ull_avail_page_file: 0,
            ull_total_virtual: 0,
            ull_avail_virtual: 0,
            ull_avail_extended_virtual: 0,
        };
        if unsafe { GlobalMemoryStatusEx(&mut ms) } != 0 && ms.ull_total_phys > 0 {
            return Some(ms.ull_total_phys as f64 / (1024.0 * 1024.0 * 1024.0));
        }
        return None;
    }
    #[cfg(target_os = "linux")]
    {
        let raw = fs::read_to_string("/proc/meminfo").ok()?;
        for line in raw.lines() {
            if let Some(rest) = line.strip_prefix("MemTotal:") {
                let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
                return Some(kb as f64 / (1024.0 * 1024.0));
            }
        }
        None
    }
}

fn inspect_storage(target: &Path) -> Option<StorageReport> {
    if !target.exists() {
        return None;
    }
    let (is_external, protocol, link_speed_label, is_hdd) = detect_drive_transport(target);
    let free_gb = detect_free_space_gb(target);
    let (write_mb_s, read_mb_s) = benchmark_dir_io_speed(target);

    Some(StorageReport {
        target_path: target.to_path_buf(),
        is_external,
        protocol,
        link_speed_label,
        is_hdd,
        read_mb_s,
        write_mb_s,
        free_gb,
    })
}

fn detect_drive_transport(target: &Path) -> (bool, String, String, bool) {
    #[cfg(target_os = "macos")]
    {
        let path_str = target.to_string_lossy();
        let is_vol = path_str.starts_with("/Volumes/");
        let vol_root = if is_vol {
            let mut comps = target.components();
            let _ = comps.next(); // /
            let _ = comps.next(); // Volumes
            comps
                .next()
                .map(|c| PathBuf::from("/Volumes").join(c.as_os_str()))
                .unwrap_or_else(|| target.to_path_buf())
        } else {
            PathBuf::from("/")
        };

        let mut is_external = is_vol;
        let mut protocol = if is_vol { "External".to_string() } else { "Internal NVMe/SSD".to_string() };
        let mut is_hdd = false;
        let mut bsd_id = String::new();

        if let Ok(out) = Command::new("diskutil").arg("info").arg(&vol_root).output() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                let l = line.trim();
                if let Some(v) = l.strip_prefix("Device Location:") {
                    is_external = v.trim().eq_ignore_ascii_case("External");
                } else if let Some(v) = l.strip_prefix("Protocol:") {
                    protocol = v.trim().to_string();
                } else if let Some(v) = l.strip_prefix("Device Identifier:") {
                    bsd_id = v.trim().to_string();
                } else if let Some(v) = l.strip_prefix("Solid State:") {
                    if v.trim().eq_ignore_ascii_case("No") {
                        is_hdd = true;
                    }
                }
            }
        }

        let mut link_speed = if is_external {
            format!("{protocol} 外置连接")
        } else {
            "内置高速总线".to_string()
        };

        // If external USB on macOS, inspect negotiated USB link speed via system_profiler (match Mount Point OR BSD Name)
        if is_external && protocol.to_ascii_uppercase().contains("USB") {
            if let Ok(out) = Command::new("system_profiler")
                .args(["SPUSBDataType"])
                .output()
            {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Some(spd) = parse_macos_usb_speed_for_volume(&text, &vol_root, &bsd_id) {
                    link_speed = spd;
                }
            }
        }

        return (is_external, protocol, link_speed, is_hdd);
    }

    #[cfg(target_os = "windows")]
    {
        let drive_letter = windows_drive_letter(target);
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDriveTypeW(lp_root_path_name: *const u16) -> u32;
        }
        let root_w: Vec<u16> = format!("{drive_letter}:\\\0").encode_utf16().collect();
        let dtype = unsafe { GetDriveTypeW(root_w.as_ptr()) };
        if dtype == 2 {
            return (true, "USB".into(), "USB 外置连接".into(), false);
        }
        return (false, "Local".into(), "内置磁盘".into(), false);
    }

    #[cfg(target_os = "linux")]
    {
        linux_detect_drive_transport(target)
    }
}

#[cfg(target_os = "windows")]
fn windows_drive_letter(path: &Path) -> char {
    if let Some(std::path::Component::Prefix(p)) = path.components().next() {
        match p.kind() {
            std::path::Prefix::Disk(d) | std::path::Prefix::VerbatimDisk(d) => {
                return (d as char).to_ascii_uppercase();
            }
            _ => {}
        }
    }
    let s = path.to_string_lossy();
    let stripped = s.strip_prefix(r"\\?\").unwrap_or(&s);
    stripped
        .chars()
        .next()
        .filter(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('C')
}

#[cfg(target_os = "macos")]
fn parse_macos_usb_speed_for_volume(
    profiler_text: &str,
    vol_root: &Path,
    bsd_id: &str,
) -> Option<String> {
    let vol_root_s = vol_root.to_string_lossy();
    let base_disk = bsd_id.split('s').next().unwrap_or(bsd_id);
    let mut last_speed: Option<String> = None;
    for line in profiler_text.lines() {
        let trimmed = line.trim();
        if let Some(spd) = trimmed.strip_prefix("Speed:") {
            last_speed = Some(spd.trim().to_string());
        }
        if let Some(mp) = trimmed.strip_prefix("Mount Point:") {
            if mp.trim() == vol_root_s.as_ref() {
                return last_speed;
            }
        }
        if !bsd_id.is_empty() {
            if let Some(bn) = trimmed.strip_prefix("BSD Name:") {
                let bn = bn.trim();
                if bn == bsd_id || (!base_disk.is_empty() && bn == base_disk) {
                    return last_speed;
                }
            }
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn linux_detect_drive_transport(target: &Path) -> (bool, String, String, bool) {
    use std::os::unix::fs::MetadataExt;

    fn resolve_base_block_dev(dev: u64) -> Option<PathBuf> {
        let major = ((dev >> 8) & 0xfff) | ((dev >> 32) & !0xfff);
        let minor = (dev & 0xff) | ((dev >> 12) & !0xff);
        let sys_dev = PathBuf::from(format!("/sys/dev/block/{major}:{minor}"));
        let mut cur = fs::canonicalize(&sys_dev).ok()?;
        // Unwrap partitions (parent has queue/) and device-mapper/LVM/RAID slaves.
        for _ in 0..4 {
            let slaves = cur.join("slaves");
            if let Some(first) = fs::read_dir(&slaves)
                .ok()
                .and_then(|mut it| it.find_map(Result::ok))
            {
                if let Ok(next) = fs::canonicalize(first.path()) {
                    cur = next;
                    continue;
                }
            }
            if !cur.join("queue").is_dir() {
                if let Some(parent) = cur.parent() {
                    if parent.join("queue").is_dir() {
                        cur = parent.to_path_buf();
                        continue;
                    }
                }
            }
            break;
        }
        Some(cur)
    }

    fn read_usb_speed_label(sys_path: &Path) -> Option<String> {
        for anc in sys_path.ancestors() {
            if let Ok(spd) = fs::read_to_string(anc.join("speed")) {
                let s = spd.trim();
                let label = match s {
                    "12" | "1.5" => "USB 1.1 (12 Mbps)",
                    "480" => "USB 2.0 (480 Mbps)",
                    "5000" => "USB 3.0 (5 Gbps)",
                    "10000" => "USB 3.1/3.2 (10 Gbps)",
                    "20000" => "USB 3.2x2 (20 Gbps)",
                    "40000" => "USB4 / Thunderbolt (40 Gbps)",
                    other if !other.is_empty() => return Some(format!("USB ({other} Mbps)")),
                    _ => continue,
                };
                return Some(label.to_string());
            }
        }
        None
    }

    let s = target.to_string_lossy();
    let mount_ext =
        s.starts_with("/media/") || s.starts_with("/mnt/") || s.starts_with("/run/media/");

    if let Ok(meta) = fs::metadata(target) {
        if let Some(block_dir) = resolve_base_block_dev(meta.dev()) {
            let is_hdd = fs::read_to_string(block_dir.join("queue/rotational"))
                .map(|v| v.trim() == "1")
                .unwrap_or(false);
            let removable = fs::read_to_string(block_dir.join("removable"))
                .map(|v| v.trim() == "1")
                .unwrap_or(false);
            let sys_str = block_dir.to_string_lossy().to_ascii_lowercase();

            if sys_str.contains("/usb") {
                let spd = read_usb_speed_label(&block_dir)
                    .unwrap_or_else(|| "USB 外置连接".to_string());
                return (true, "USB".into(), spd, is_hdd);
            }
            if sys_str.contains("/nvme") {
                return (
                    removable || mount_ext,
                    "NVMe".into(),
                    if removable || mount_ext { "外置 NVMe" } else { "内置 NVMe PCIe" }.into(),
                    false,
                );
            }
            if sys_str.contains("/mmc") {
                return (true, "SD/MMC".into(), "SD / microSD 存储卡".into(), false);
            }
            if sys_str.contains("/ata") || sys_str.contains("/sata") {
                let is_ext = removable || mount_ext;
                return (
                    is_ext,
                    "SATA".into(),
                    if is_ext { "外置 SATA" } else { "内置 SATA" }.into(),
                    is_hdd,
                );
            }
            let is_ext = removable || mount_ext;
            return (
                is_ext,
                if is_ext { "External" } else { "Internal" }.into(),
                if is_ext { "外置存储" } else { "内置存储" }.into(),
                is_hdd,
            );
        }
    }

    (
        mount_ext,
        if mount_ext { "External" } else { "Internal" }.into(),
        if mount_ext { "外置挂载卷" } else { "内置存储" }.into(),
        false,
    )
}

#[cfg(all(target_os = "linux", target_pointer_width = "64"))]
fn linux_statvfs_free_gb(target: &Path) -> Option<f64> {
    use std::ffi::CString;
    use std::os::raw::{c_char, c_int, c_ulong};
    use std::os::unix::ffi::OsStrExt;

    #[repr(C)]
    struct Statvfs {
        f_bsize: c_ulong,
        f_frsize: c_ulong,
        f_blocks: c_ulong,
        f_bfree: c_ulong,
        f_bavail: c_ulong,
        f_files: c_ulong,
        f_ffree: c_ulong,
        f_favail: c_ulong,
        f_fsid: c_ulong,
        f_flag: c_ulong,
        f_namemax: c_ulong,
        __f_spare: [c_int; 6],
    }

    extern "C" {
        fn statvfs(path: *const c_char, buf: *mut Statvfs) -> c_int;
    }

    let cpath = CString::new(target.as_os_str().as_bytes()).ok()?;
    let mut buf: Statvfs = unsafe { std::mem::zeroed() };
    let rc = unsafe { statvfs(cpath.as_ptr(), &mut buf) };
    if rc != 0 {
        return None;
    }
    let block_size = if buf.f_frsize > 0 { buf.f_frsize } else { buf.f_bsize };
    let free_bytes = (buf.f_bavail as f64) * (block_size as f64);
    Some(free_bytes / (1024.0 * 1024.0 * 1024.0))
}

fn detect_free_space_gb(target: &Path) -> Option<f64> {
    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    {
        if let Some(gb) = linux_statvfs_free_gb(target) {
            return Some(gb);
        }
    }
    #[cfg(unix)]
    {
        // POSIX `-P -k` guarantees single-line output; anchoring on the `%` capacity column handles spaces in volume/mount names.
        let out = Command::new("df").args(["-P", "-k"]).arg(target).output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let data_line = text.lines().nth(1)?;
        let cols: Vec<&str> = data_line.split_whitespace().collect();
        let pct_idx = cols.iter().position(|c| c.ends_with('%'))?;
        let avail_kb: u64 = cols.get(pct_idx.checked_sub(1)?)?.parse().ok()?;
        Some(avail_kb as f64 / (1024.0 * 1024.0))
    }
    #[cfg(target_os = "windows")]
    {
        let drive_letter = windows_drive_letter(target);
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(
                lp_directory_name: *const u16,
                lp_free_bytes_available_to_caller: *mut u64,
                lp_total_number_of_bytes: *mut u64,
                lp_total_number_of_free_bytes: *mut u64,
            ) -> i32;
        }
        let root_w: Vec<u16> = format!("{drive_letter}:\\\0").encode_utf16().collect();
        let (mut avail, mut total, mut free) = (0u64, 0u64, 0u64);
        if unsafe { GetDiskFreeSpaceExW(root_w.as_ptr(), &mut avail, &mut total, &mut free) } != 0 {
            return Some(avail as f64 / (1024.0 * 1024.0 * 1024.0));
        }
        return None;
    }
}

/// Lightweight, non-intrusive 4MB sequential write/read probe (auto-deleted immediately).
fn benchmark_dir_io_speed(target: &Path) -> (Option<f64>, Option<f64>) {
    let dir = if target.is_dir() {
        target.to_path_buf()
    } else if let Some(p) = target.parent() {
        p.to_path_buf()
    } else {
        return (None, None);
    };

    let probe_file = dir.join(format!(".junimobox_io_probe_{}_{}.tmp", std::process::id(), crate::util::next_unique_seq()));
    let _probe_guard = crate::util::TempPathGuard::new(probe_file.clone());
    const PROBE_BYTES: usize = 4 * 1024 * 1024; // 4 MB
    let payload = vec![0x5Au8; 256 * 1024];

    let t0 = Instant::now();
    let Ok(mut f) = File::create(&probe_file) else {
        return (None, None);
    };
    for _ in 0..(PROBE_BYTES / payload.len()) {
        if f.write_all(&payload).is_err() {
            let _ = fs::remove_file(&probe_file);
            return (None, None);
        }
    }
    let _ = f.sync_all();
    drop(f);
    let write_secs = t0.elapsed().as_secs_f64().max(0.001);
    let write_mb_s = (PROBE_BYTES as f64 / (1024.0 * 1024.0)) / write_secs;

    let t1 = Instant::now();
    let mut read_buf = vec![0u8; 256 * 1024];
    let mut total_read = 0usize;
    if let Ok(mut rf) = File::open(&probe_file) {
        while let Ok(n) = rf.read(&mut read_buf) {
            if n == 0 {
                break;
            }
            total_read += n;
        }
    }
    let read_secs = t1.elapsed().as_secs_f64().max(0.001);
    let _ = fs::remove_file(&probe_file);

    let read_mb_s = if total_read > 0 {
        Some((total_read as f64 / (1024.0 * 1024.0)) / read_secs)
    } else {
        None
    };

    (Some(write_mb_s), read_mb_s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_check_runs_silently_and_cleans_probe_file() {
        let tmp = std::env::temp_dir().join("junimobox_env_check_test");
        let _ = fs::create_dir_all(&tmp);
        let rep = run_env_check(Some(&tmp), &tmp);
        assert!(rep.cpu_cores >= 1);
        assert!(rep.storage.is_some());
        assert!(!tmp.join(".junimobox_io_probe.tmp").exists());
        let _ = fs::remove_dir_all(&tmp);
    }

    #[cfg(all(target_os = "linux", target_pointer_width = "64"))]
    #[test]
    fn linux_statvfs_reports_free_space() {
        let gb = linux_statvfs_free_gb(Path::new("/tmp")).expect("statvfs should succeed on /tmp");
        assert!(gb >= 0.0);
    }

    #[test]
    fn steam_deck_detection_parses_hardware_and_os_signals() {
        assert!(detect_steam_deck_from_signals(Some("1"), None, None, None));
        assert!(detect_steam_deck_from_signals(None, Some("Jupiter\n"), None, None));
        assert!(detect_steam_deck_from_signals(None, Some("Galileo"), None, None));
        assert!(detect_steam_deck_from_signals(None, None, Some("Steam Deck OLED"), None));
        assert!(detect_steam_deck_from_signals(
            None,
            None,
            None,
            Some("NAME=\"SteamOS\"\nID=steamos\nVARIANT_ID=steamdeck\n"),
        ));
        assert!(!detect_steam_deck_from_signals(
            Some("0"),
            Some("PRIME B550M-A"),
            Some("System Product Name"),
            Some("NAME=\"Ubuntu\"\nID=ubuntu\n"),
        ));
    }

    #[test]
    fn steamos_gaming_mode_detection_parses_env() {
        assert!(detect_steamos_gaming_mode_from_env(Some("1"), None, None, None));
        assert!(detect_steamos_gaming_mode_from_env(None, Some("gamescope"), None, None));
        assert!(detect_steamos_gaming_mode_from_env(None, None, Some("gamescope-0"), None));
        assert!(detect_steamos_gaming_mode_from_env(None, None, None, Some("gamescope-0")));
        assert!(!detect_steamos_gaming_mode_from_env(
            Some("0"),
            Some("KDE"),
            Some(""),
            Some("wayland-0"),
        ));
    }

    #[test]
    fn linux_package_format_detection_handles_appimage_flatpak_and_native() {
        assert_eq!(
            detect_package_format_from_env(Some("/home/deck/JunimoBOX-x86_64.AppImage"), None),
            "AppImage"
        );
        assert_eq!(
            detect_package_format_from_env(None, Some("io.github.williamwang1721.JunimoBox")),
            "Flatpak"
        );
        assert_eq!(detect_package_format_from_env(Some(""), Some("")), "Native");
        assert_eq!(detect_package_format_from_env(None, None), "Native");
    }

    #[test]
    fn steam_deck_stardew_paths_discovers_sd_internal_and_flatpak_libraries() {
        let base = std::env::temp_dir().join(format!(
            "junimobox_deck_paths_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let run_media = base.join("run_media");
        let deck_home = base.join("home_deck");
        let user_home = base.join("home_user");

        let p_legacy_sd = run_media.join("mmcblk0p1/steamapps/common/Stardew Valley");
        let p_deck_sd = run_media.join("deck/SDCard512/steamapps/common/Stardew Valley");
        let p_internal = deck_home.join(".local/share/Steam/steamapps/common/Stardew Valley");
        let p_flatpak = user_home
            .join(".var/app/com.valvesoftware.Steam/.local/share/Steam/steamapps/common/Stardew Valley");

        for p in [&p_legacy_sd, &p_deck_sd, &p_internal, &p_flatpak] {
            fs::create_dir_all(p).expect("create mock stardew dir");
        }

        let found = collect_steam_deck_stardew_paths(&run_media, &deck_home, Some(&user_home));
        assert_eq!(found.len(), 4);
        assert!(found.contains(&p_legacy_sd));
        assert!(found.contains(&p_deck_sd));
        assert!(found.contains(&p_internal));
        assert!(found.contains(&p_flatpak));

        // When user_home == deck_home, Flatpak path is deduplicated cleanly.
        let dedup = collect_steam_deck_stardew_paths(&run_media, &deck_home, Some(&deck_home));
        assert_eq!(dedup.len(), 3);

        let _ = fs::remove_dir_all(&base);
    }
}
