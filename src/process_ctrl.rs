//! Clean-room cross-platform single-process suspend/resume & window visibility controller.
//! Uses standard documented OS APIs directly (Unix SIGSTOP/SIGCONT, Windows kernel32 SuspendThread/ResumeThread)
//! with ZERO PowerShell scripts, ZERO `Add-Type`, and ZERO undocumented `ntdll` shell strings
//! so antivirus & Nexus Mods automated scanners stay clean!

#[cfg(unix)]
use std::process::Command;

#[cfg(target_os = "windows")]
mod win_native {
    use std::ffi::c_void;

    pub type HANDLE = *mut c_void;
    pub type DWORD = u32;
    pub type BOOL = i32;
    pub type HWND = *mut c_void;
    pub type LPARAM = isize;

    pub const TH32CS_SNAPTHREAD: DWORD = 0x0000_0004;
    pub const THREAD_SUSPEND_RESUME: DWORD = 0x0002;
    pub const SW_MINIMIZE: i32 = 6;
    pub const SW_RESTORE: i32 = 9;

    #[repr(C)]
    pub struct THREADENTRY32 {
        pub dw_size: DWORD,
        pub cnt_usage: DWORD,
        pub th32_thread_id: DWORD,
        pub th32_owner_process_id: DWORD,
        pub tp_base_pri: i32,
        pub tp_delta_pri: i32,
        pub dw_flags: DWORD,
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn CreateToolhelp32Snapshot(dw_flags: DWORD, th32_process_id: DWORD) -> HANDLE;
        pub fn Thread32First(h_snapshot: HANDLE, lpte: *mut THREADENTRY32) -> BOOL;
        pub fn Thread32Next(h_snapshot: HANDLE, lpte: *mut THREADENTRY32) -> BOOL;
        pub fn OpenThread(dw_desired_access: DWORD, b_inherit_handle: BOOL, dw_thread_id: DWORD) -> HANDLE;
        pub fn SuspendThread(h_thread: HANDLE) -> DWORD;
        pub fn ResumeThread(h_thread: HANDLE) -> DWORD;
        pub fn CloseHandle(h_object: HANDLE) -> BOOL;
    }

    const GW_OWNER: u32 = 4;

    #[link(name = "user32")]
    extern "system" {
        pub fn EnumWindows(lp_enum_func: extern "system" fn(HWND, LPARAM) -> BOOL, l_param: LPARAM) -> BOOL;
        pub fn GetWindowThreadProcessId(h_wnd: HWND, lpdw_process_id: *mut DWORD) -> DWORD;
        pub fn IsWindowVisible(h_wnd: HWND) -> BOOL;
        pub fn GetWindow(h_wnd: HWND, u_cmd: u32) -> HWND;
        pub fn ShowWindow(h_wnd: HWND, n_cmd_show: i32) -> BOOL;
    }

    struct EnumCtx {
        target_pid: DWORD,
        cmd_show: i32,
        only_visible: bool,
    }

    extern "system" fn enum_window_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &*(lparam as *const EnumCtx);
            let mut pid: DWORD = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == ctx.target_pid
                && GetWindow(hwnd, GW_OWNER).is_null()
                && (!ctx.only_visible || IsWindowVisible(hwnd) != 0)
            {
                ShowWindow(hwnd, ctx.cmd_show);
            }
        }
        1
    }

    pub fn set_process_threads_suspended(target_pid: u32, suspend: bool) -> Result<(), String> {
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
            if snap.is_null() || (snap as isize) == -1 {
                return Err("无法创建线程快照".into());
            }
            let mut te: THREADENTRY32 = std::mem::zeroed();
            te.dw_size = std::mem::size_of::<THREADENTRY32>() as DWORD;
            if Thread32First(snap, &mut te) != 0 {
                loop {
                    if te.th32_owner_process_id == target_pid {
                        let ht = OpenThread(THREAD_SUSPEND_RESUME, 0, te.th32_thread_id);
                        if !ht.is_null() {
                            if suspend {
                                SuspendThread(ht);
                            } else {
                                ResumeThread(ht);
                            }
                            CloseHandle(ht);
                        }
                    }
                    if Thread32Next(snap, &mut te) == 0 {
                        break;
                    }
                }
            }
            CloseHandle(snap);
        }
        Ok(())
    }

    pub fn show_process_windows(target_pid: u32, visible: bool) {
        let ctx = EnumCtx {
            target_pid,
            cmd_show: if visible { SW_RESTORE } else { SW_MINIMIZE },
            only_visible: !visible,
        };
        unsafe {
            EnumWindows(enum_window_cb, (&ctx as *const EnumCtx) as LPARAM);
        }
    }
}

#[cfg(target_os = "linux")]
mod linux_native {
    use std::os::raw::c_int;

    pub const SIGSTOP: c_int = 19;
    pub const SIGCONT: c_int = 18;

    extern "C" {
        fn kill(pid: i32, sig: c_int) -> c_int;
    }

    pub fn signal_tree(root_pid: u32, sig: c_int) -> Result<(), String> {
        let mut pids = crate::perf::linux_descendant_pids(&[root_pid]);
        if pids.is_empty() {
            pids.push(root_pid);
        }
        let mut ok_root = false;
        // Stop children before parent; resume parent before children.
        if sig == SIGSTOP {
            pids.reverse();
        }
        for p in pids {
            let rc = unsafe { kill(p as i32, sig) };
            if p == root_pid && rc == 0 {
                ok_root = true;
            }
        }
        if ok_root {
            Ok(())
        } else {
            Err("无法向游戏进程发送信号".into())
        }
    }
}

/// Freezes the running Stardew Valley / SMAPI process so CPU drops to 0.0% while preserving exact state.
pub fn freeze_game_process(pid: u32, hide_window: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        linux_native::signal_tree(pid, linux_native::SIGSTOP)?;
        if hide_window {
            set_game_window_visible(false);
        }
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        let pid_s = pid.to_string();
        let _ = Command::new("pkill").args(["-STOP", "-P", &pid_s]).status();
        let st = Command::new("kill")
            .args(["-STOP", &pid_s])
            .status()
            .map_err(|e| format!("冻结进程失败: {e}"))?;
        if !st.success() {
            return Err("无法向游戏进程发送冻结信号".into());
        }
        if hide_window {
            set_game_window_visible(false);
        }
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        if hide_window {
            win_native::show_process_windows(pid, false);
        }
        win_native::set_process_threads_suspended(pid, true)
    }
}

/// Resumes a frozen Stardew Valley / SMAPI process.
pub fn resume_game_process(pid: u32, show_window: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let _ = linux_native::signal_tree(pid, linux_native::SIGCONT);
        if show_window {
            set_game_window_visible(true);
        }
        Ok(())
    }
    #[cfg(all(unix, not(target_os = "linux")))]
    {
        let pid_s = pid.to_string();
        let _ = Command::new("kill").args(["-CONT", &pid_s]).status();
        let _ = Command::new("pkill").args(["-CONT", "-P", &pid_s]).status();
        if show_window {
            set_game_window_visible(true);
        }
        Ok(())
    }
    #[cfg(target_os = "windows")]
    {
        let res = win_native::set_process_threads_suspended(pid, false);
        if show_window {
            win_native::show_process_windows(pid, true);
        }
        res
    }
}

/// Hides or restores the Stardew Valley window (used by Freeze Mode & AFK Mode).
pub fn set_game_window_visible(visible: bool) {
    #[cfg(target_os = "macos")]
    {
        std::thread::spawn(move || {
            let v = if visible { "true" } else { "false" };
            let script = format!(
                "tell application \"System Events\" to repeat with p in (every process whose name contains \"Stardew\")\nset visible of p to {v}\nend repeat"
            );
            let _ = Command::new("osascript").args(["-e", &script]).status();
        });
    }
    #[cfg(target_os = "linux")]
    {
        std::thread::spawn(move || {
            if let Ok(out) = Command::new("xdotool")
                .args(["search", "--name", "Stardew Valley"])
                .output()
            {
                if out.status.success() {
                    let action = if visible { "windowactivate" } else { "windowminimize" };
                    for wid in String::from_utf8_lossy(&out.stdout).lines() {
                        let w = wid.trim();
                        if !w.is_empty() {
                            let _ = Command::new("xdotool").args([action, w]).status();
                        }
                    }
                    return;
                }
            }
            let wm_flag = if visible { "-a" } else { "-r" };
            let mut cmd = Command::new("wmctrl");
            if visible {
                cmd.args([wm_flag, "Stardew Valley"]);
            } else {
                cmd.args(["-r", "Stardew Valley", "-b", "add,hidden"]);
            }
            let _ = cmd
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
        });
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = visible;
    }
}

pub fn format_duration_hms(total_secs: u64) -> String {
    let h = total_secs / 3600;
    let m = (total_secs % 3600) / 60;
    let s = total_secs % 60;
    if h > 0 {
        format!("{h:02}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Holds an OS sleep-prevention handle while AFK mode is active so fullscreen/alt-tabbed
/// Stardew Valley keeps running without the OS suspending the system.
pub struct SleepInhibitor {
    #[cfg(unix)]
    child: Option<std::process::Child>,
}

impl SleepInhibitor {
    pub fn acquire() -> Self {
        #[cfg(target_os = "macos")]
        {
            let pid = std::process::id().to_string();
            let child = Command::new("caffeinate")
                .args(["-di", "-w", &pid])
                .spawn()
                .ok();
            return Self { child };
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            let child = Command::new("systemd-inhibit")
                .args(["--what=idle:sleep", "--who=JunimoBOX", "--why=Stardew AFK", "sleep", "infinity"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .ok();
            Self { child }
        }
        #[cfg(target_os = "windows")]
        {
            #[link(name = "kernel32")]
            extern "system" {
                fn SetThreadExecutionState(es_flags: u32) -> u32;
            }
            const ES_CONTINUOUS: u32 = 0x8000_0000;
            const ES_SYSTEM_REQUIRED: u32 = 0x0000_0001;
            const ES_DISPLAY_REQUIRED: u32 = 0x0000_0002;
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED);
            }
            Self {}
        }
    }

    pub fn release(&mut self) {
        #[cfg(unix)]
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        #[cfg(target_os = "windows")]
        {
            #[link(name = "kernel32")]
            extern "system" {
                fn SetThreadExecutionState(es_flags: u32) -> u32;
            }
            const ES_CONTINUOUS: u32 = 0x8000_0000;
            unsafe {
                SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
    }
}

impl Drop for SleepInhibitor {
    fn drop(&mut self) {
        self.release();
    }
}

#[cfg(target_os = "linux")]
mod linux_game {
    use std::{fs, io::Read, path::Path};

    fn game(name: &str) -> bool {
        matches!(
            name,
            "stardew valley" | "stardewvalley" | "stardewmoddingapi"
        )
    }

    fn leaf(arg: &[u8]) -> Option<String> {
        let arg = std::str::from_utf8(arg).ok()?;
        if arg.is_empty() || arg.starts_with('-') || arg.chars().any(char::is_control) {
            return None;
        }
        let name = arg.rsplit(['/', '\\']).next()?;
        (!name.is_empty()).then(|| name.to_ascii_lowercase())
    }

    // Only a real runtime or an exact executable name may identify a game.
    // A terminal, launcher or web browser mentioning a game path is not one.
    fn matches_game(
        pid: u32,
        own_pid: u32,
        exe: Option<&Path>,
        comm: &str,
        read_args: impl FnOnce() -> Vec<u8>,
    ) -> bool {
        if pid == 0 || pid == own_pid {
            return false;
        }
        let comm = comm.strip_suffix('\n').unwrap_or(comm).to_ascii_lowercase();
        let name = match exe {
            Some(path) => {
                if !path.is_absolute() {
                    return false;
                }
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    return false;
                };
                name.strip_suffix(" (deleted)")
                    .unwrap_or(name)
                    .to_ascii_lowercase()
            }
            None => {
                // If /proc/pid/exe is inaccessible, require corroboration:
                // Linux truncates the SMAPI comm label to 15 bytes.
                if !game(&comm) && comm != "stardewmoddinga" {
                    return false;
                }
                String::new()
            }
        };
        if game(&name) || name.strip_suffix(".exe").is_some_and(game) {
            return true;
        }
        if !matches!(
            name.as_str(),
            "" | "dotnet"
                | "mono"
                | "mono-sgen"
                | "wine"
                | "wine64"
                | "wine-preloader"
                | "wine64-preloader"
        ) {
            return false;
        }
        let bytes = read_args();
        // Ignore a truncated final argument; never infer a match from an incomplete prefix.
        let Some(last) = bytes.iter().rposition(|b| *b == 0) else {
            return false;
        };
        let mut args = bytes[..last].split(|b| *b == 0);
        let Some(first) = args.next().and_then(leaf) else {
            return false;
        };
        let second = args.next().and_then(leaf);
        let program = |arg: &str| arg.strip_suffix(".exe").is_some_and(game);
        match name.as_str() {
            "" => game(&first) && first.starts_with(&comm),
            "dotnet" if first == "dotnet" => {
                let target = match second.as_deref() {
                    Some("exec") => args.next().and_then(leaf),
                    _ => second,
                };
                target
                    .as_deref()
                    .and_then(|n| n.strip_suffix(".dll"))
                    .is_some_and(game)
            }
            "mono" | "mono-sgen" if matches!(first.as_str(), "mono" | "mono-sgen") => {
                second.as_deref().is_some_and(program)
            }
            "wine" | "wine64" | "wine-preloader" | "wine64-preloader" => {
                if program(&first) {
                    // Wine can replace argv[0] with its Windows executable.
                    first.get(..15) == Some(comm.as_str())
                        || comm == first
                        || first.strip_suffix(".exe") == Some(comm.as_str())
                } else {
                    matches!(first.as_str(), "wine" | "wine64")
                        && second.as_deref().is_some_and(program)
                }
            }
            _ => false,
        }
    }

    pub(super) fn running() -> Option<bool> {
        let own = std::process::id();
        let Ok(entries) = fs::read_dir("/proc") else {
            return None;
        };
        for entry in entries.flatten() {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            if pid == own {
                continue;
            }
            let p = entry.path();
            // Zombies have no exe or argv. An inaccessible exe is never
            // sufficient on its own, even with a plausible process label.
            let exe = fs::read_link(p.join("exe")).ok();
            let comm = if exe.is_none() || exe.as_ref()
                .and_then(|path| path.file_name())
                .is_some_and(|name| name.to_string_lossy().to_ascii_lowercase().starts_with("wine"))
            {
                fs::read_to_string(p.join("comm")).unwrap_or_default()
            } else {
                String::new()
            };
            if matches_game(pid, own, exe.as_deref(), &comm, || {
                let mut bytes = Vec::new();
                if fs::File::open(p.join("cmdline"))
                    .and_then(|f| f.take(8192).read_to_end(&mut bytes))
                    .is_err()
                {
                    return vec![];
                }
                bytes
            }) {
                return Some(true);
            }
        }
        Some(false)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        fn check(exe: &str, comm: &str, args: &str) -> bool {
            matches_game(2, 1, Some(Path::new(exe)), comm, || {
                args.as_bytes().to_vec()
            })
        }
        #[test]
        fn native_and_managed_game_only() {
            assert!(check("/game/Stardew Valley", "Main Thread", ""));
            assert!(check("/game/StardewValley", "StardewValley", ""));
            assert!(check(
                "/game/StardewModdingAPI (deleted)",
                "StardewModdingA\n",
                ""
            ));
            assert!(check(
                "/bin/dotnet",
                "dotnet",
                "dotnet\0/g/Stardew Valley.dll\0"
            ));
            assert!(check(
                "/bin/dotnet",
                "dotnet",
                "dotnet\0exec\0StardewModdingAPI.dll\0"
            ));
            assert!(check(
                "/bin/mono-sgen",
                "mono",
                "mono\0/g/StardewModdingAPI.exe\0"
            ));
            assert!(check(
                "/bin/wine64",
                "wine64",
                "wine64\0C:\\game\\Stardew Valley.exe\0"
            ));
            assert!(check(
                "/bin/wine64-preloader",
                "Stardew Valley.",
                "C:\\game\\Stardew Valley.exe\0"
            ));
            assert!(matches_game(2, 1, None, "StardewModdingA\n", || {
                b"/game/StardewModdingAPI\0".to_vec()
            }));
        }
        #[test]
        fn path_mentions_and_similar_names_are_not_games() {
            for exe in [
                "/bin/bash",
                "/bin/nautilus",
                "/opt/browser",
                "/app/junimobox",
                "/tmp/Stardew Valley Editor",
                "/tmp/StardewModdingAPI-helper",
            ] {
                assert!(!matches_game(
                    2,
                    1,
                    Some(Path::new(exe)),
                    "StardewModdingA",
                    || panic!("should not read unrelated argv")
                ));
            }
            assert!(!check(
                "/bin/dotnet",
                "dotnet",
                "dotnet\0manager.dll\0/g/Stardew Valley.dll\0"
            ));
            assert!(!check(
                "/bin/wine",
                "wine",
                "wine\0explorer.exe\0Stardew Valley.exe\0"
            ));
            assert!(!check(
                "/bin/mono",
                "mono",
                "mono\0/g/Stardew Valley/test.exe\0"
            ));
            assert!(!check(
                "/bin/dotnet",
                "dotnet",
                "dotnet\0Stardew Valley.dll"
            ));
            assert!(!matches_game(
                1,
                1,
                Some(Path::new("/g/StardewValley")),
                "",
                || unreachable!()
            ));
            assert!(!matches_game(2, 1, None, "StardewModdingA", || {
                b"StardewModdingAPI-helper\0".to_vec()
            }));
            assert!(!matches_game(2, 1, None, "Stardew Valley", Vec::new));
        }
    }
}

// pgrep -f also sees the argument strings of simultaneous pgrep invocations.
// Bracket the initial S so the expression still matches both game names,
// but the pattern itself is not a match (including in another process).
#[cfg(any(target_os = "macos", all(test, unix)))]
const MAC_GAME_PATTERN: &str = "[S]tardewModdingAPI|[S]tardew Valley";

#[cfg(all(test, unix))]
#[test]
fn mac_game_pattern_matches_games_but_not_a_concurrent_probe() {
    // Compare POSIX extended regex behavior without spawning a fake game or
    // depending on which processes happen to be active on the test machine.
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut grep = Command::new("grep")
        .args(["-E", "-i", MAC_GAME_PATTERN])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let games = "/Applications/Stardew Valley.app/Contents/MacOS/game\n./StardewModdingAPI --mods-path test\n./stardewmoddingapi.dll\n";
    let mut stdin = grep.stdin.take().unwrap();
    writeln!(stdin, "/usr/bin/pgrep -f -i {MAC_GAME_PATTERN}").unwrap();
    stdin.write_all(games.as_bytes()).unwrap();
    drop(stdin);
    let output = grep.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, games.as_bytes());
}

/// Returns true if a Stardew Valley or SMAPI process is currently running anywhere on the system.
pub fn is_stardew_process_running() -> bool {
    stardew_process_status().unwrap_or(false)
}

/// An unavailable process list is not proof that a silent upgrade is safe.
pub(crate) fn stardew_process_status() -> Option<bool> {
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("/usr/bin/pgrep")
            .args(["-f", "-i", MAC_GAME_PATTERN])
            .output().ok()?;
        match out.status.code() {
            Some(0) => {
                let my_pid = std::process::id().to_string();
                Some(String::from_utf8_lossy(&out.stdout).lines().any(|l| {
                    let t = l.trim();
                    !t.is_empty() && t != my_pid
                }))
            }
            Some(1) => Some(false),
            _ => None,
        }
    }
    #[cfg(target_os = "linux")]
    {
        linux_game::running()
    }
    #[cfg(target_os = "windows")]
    {
        use std::ffi::c_void;
        type HANDLE = *mut c_void;
        type DWORD = u32;
        type BOOL = i32;
        const TH32CS_SNAPPROCESS: DWORD = 0x0000_0002;
        #[repr(C)]
        struct PROCESSENTRY32W {
            dw_size: DWORD,
            cnt_usage: DWORD,
            th32_process_id: DWORD,
            th32_default_heap_id: usize,
            th32_module_id: DWORD,
            cnt_threads: DWORD,
            th32_parent_process_id: DWORD,
            pc_pri_class_base: i32,
            dw_flags: DWORD,
            sz_exe_file: [u16; 260],
        }
        #[link(name = "kernel32")]
        extern "system" {
            fn CreateToolhelp32Snapshot(dw_flags: DWORD, th32_process_id: DWORD) -> HANDLE;
            fn GetLastError() -> DWORD;
            fn Process32FirstW(h_snapshot: HANDLE, lppe: *mut PROCESSENTRY32W) -> BOOL;
            fn Process32NextW(h_snapshot: HANDLE, lppe: *mut PROCESSENTRY32W) -> BOOL;
            fn CloseHandle(h_object: HANDLE) -> BOOL;
        }
        unsafe {
            let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if snap.is_null() || snap as isize == -1 {
                return None;
            }
            let mut pe: PROCESSENTRY32W = std::mem::zeroed();
            pe.dw_size = std::mem::size_of::<PROCESSENTRY32W>() as DWORD;
            let mut found = None;
            if Process32FirstW(snap, &mut pe) != 0 {
                loop {
                    let len = pe.sz_exe_file.iter().position(|&c| c == 0).unwrap_or(260);
                    let name = String::from_utf16_lossy(&pe.sz_exe_file[..len]).to_lowercase();
                    if name == "stardew valley.exe"
                        || name == "stardewmoddingapi.exe"
                        || name == "stardewvalley.exe"
                    {
                        found = Some(true);
                        break;
                    }
                    if Process32NextW(snap, &mut pe) == 0 {
                        const ERROR_NO_MORE_FILES: DWORD = 18;
                        if GetLastError() == ERROR_NO_MORE_FILES { found = Some(false); }
                        break;
                    }
                }
            }
            CloseHandle(snap);
            found
        }
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        None
    }
}
