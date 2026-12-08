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

    #[link(name = "user32")]
    extern "system" {
        pub fn EnumWindows(lp_enum_func: extern "system" fn(HWND, LPARAM) -> BOOL, l_param: LPARAM) -> BOOL;
        pub fn GetWindowThreadProcessId(h_wnd: HWND, lpdw_process_id: *mut DWORD) -> DWORD;
        pub fn ShowWindow(h_wnd: HWND, n_cmd_show: i32) -> BOOL;
    }

    struct EnumCtx {
        target_pid: DWORD,
        cmd_show: i32,
    }

    extern "system" fn enum_window_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &*(lparam as *const EnumCtx);
            let mut pid: DWORD = 0;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == ctx.target_pid {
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
        };
        unsafe {
            EnumWindows(enum_window_cb, (&ctx as *const EnumCtx) as LPARAM);
        }
    }
}

/// Freezes the running Stardew Valley / SMAPI process so CPU drops to 0.0% while preserving exact state.
pub fn freeze_game_process(pid: u32, hide_window: bool) -> Result<(), String> {
    #[cfg(unix)]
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
    #[cfg(unix)]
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
        let v = if visible { "true" } else { "false" };
        let script = format!(
            "tell application \"System Events\" to repeat with p in (every process whose name contains \"Stardew\")\nset visible of p to {v}\nend repeat"
        );
        let _ = Command::new("osascript").args(["-e", &script]).status();
    }
    #[cfg(not(target_os = "macos"))]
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
                .args(["--what=idle:sleep", "--who=JunimoBOX", "--why=Stardew AFK", "sleep", "86400"])
                .spawn()
                .ok();
            return Self { child };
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
