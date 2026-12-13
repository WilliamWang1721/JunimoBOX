use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum MenuAction {
    ImportArchive,
    ImportFolder,
    BackupNow,
    OpenLibraryDir,
    LaunchGame,
    DualLaunch,
    CheckUpdates,
    SwitchHome,
    SwitchMods,
    SwitchPresets,
    SwitchCoop,
    SwitchBackup,
    SwitchEditor,
    SwitchSettings,
    OpenOnboarding,
    OpenFeatureTour,
    ExportReport,
}

static MENU_QUEUE: OnceLock<Mutex<VecDeque<MenuAction>>> = OnceLock::new();

fn queue() -> &'static Mutex<VecDeque<MenuAction>> {
    MENU_QUEUE.get_or_init(|| Mutex::new(VecDeque::new()))
}

pub fn drain_menu_actions() -> Vec<MenuAction> {
    let Ok(mut q) = queue().lock() else {
        return Vec::new();
    };
    q.drain(..).collect()
}

#[cfg(target_os = "macos")]
mod quit_bridge {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::OnceLock;

    pub static CONTEXT: OnceLock<egui::Context> = OnceLock::new();
    pub static MANAGED_GAME: AtomicBool = AtomicBool::new(false);
    pub static QUIT_REQUESTED: AtomicBool = AtomicBool::new(false);

    pub fn request_quit() {
        QUIT_REQUESTED.store(true, Ordering::Release);
        if let Some(ctx) = CONTEXT.get() {
            ctx.request_repaint();
        }
    }
}

pub fn bind_quit_ui(_ctx: &egui::Context) {
    #[cfg(target_os = "macos")]
    let _ = quit_bridge::CONTEXT.set(_ctx.clone());
}

pub fn set_managed_game_running(_running: bool) {
    #[cfg(target_os = "macos")]
    quit_bridge::MANAGED_GAME.store(_running, std::sync::atomic::Ordering::Release);
}

pub fn take_native_quit() -> bool {
    #[cfg(target_os = "macos")]
    return quit_bridge::QUIT_REQUESTED.swap(false, std::sync::atomic::Ordering::AcqRel);
    #[cfg(not(target_os = "macos"))]
    false
}

#[cfg(not(target_os = "macos"))]
pub fn install_native_macos_menu() {}

/// Installs real native macOS system top menu bar items (`文件` / `操作` / `视图` / `帮助`)
/// directly into `NSApplication.sharedApplication.mainMenu` via Objective-C runtime FFI
/// with zero external crate dependencies.
#[cfg(target_os = "macos")]
pub fn install_native_macos_menu() {
    use std::sync::Once;

    static INIT: Once = Once::new();
    INIT.call_once(|| unsafe {
        macos_impl::setup_menu();
    });

    mod macos_impl {
        use super::{queue, quit_bridge, MenuAction};
        use std::ffi::{c_char, c_void, CString};

        type Id = *mut c_void;
        type Sel = *mut c_void;
        type Class = *mut c_void;

        #[link(name = "objc")]
        extern "C" {
            fn objc_getClass(name: *const c_char) -> Class;
            fn object_getClass(obj: Id) -> Class;
            fn class_getInstanceMethod(cls: Class, name: Sel) -> *mut c_void;
            fn sel_registerName(name: *const c_char) -> Sel;
            fn objc_allocateClassPair(superclass: Class, name: *const c_char, extra_bytes: usize) -> Class;
            fn objc_registerClassPair(cls: Class);
            fn class_addMethod(cls: Class, name: Sel, imp: *const c_void, types: *const c_char) -> c_char;
            fn objc_msgSend();
        }

        const NSEVENT_MODIFIER_FLAG_COMMAND: usize = 1 << 20;

        unsafe fn sel(name: &str) -> Sel {
            let Ok(c) = CString::new(name) else {
                return std::ptr::null_mut();
            };
            sel_registerName(c.as_ptr())
        }

        unsafe fn cls(name: &str) -> Class {
            let Ok(c) = CString::new(name) else {
                return std::ptr::null_mut();
            };
            objc_getClass(c.as_ptr())
        }

        unsafe fn msg0(obj: Id, s: Sel) -> Id {
            if obj.is_null() || s.is_null() {
                return std::ptr::null_mut();
            }
            let f: extern "C" fn(Id, Sel) -> Id = std::mem::transmute(objc_msgSend as *const ());
            f(obj, s)
        }

        unsafe fn msg1_id(obj: Id, s: Sel, a: Id) -> Id {
            if obj.is_null() || s.is_null() {
                return std::ptr::null_mut();
            }
            let f: extern "C" fn(Id, Sel, Id) -> Id = std::mem::transmute(objc_msgSend as *const ());
            f(obj, s, a)
        }

        unsafe fn msg1_void(obj: Id, s: Sel, a: Id) {
            if obj.is_null() || s.is_null() {
                return;
            }
            let f: extern "C" fn(Id, Sel, Id) = std::mem::transmute(objc_msgSend as *const ());
            f(obj, s, a);
        }

        unsafe fn msg1_isize(obj: Id, s: Sel, a: isize) {
            let f: extern "C" fn(Id, Sel, isize) = std::mem::transmute(objc_msgSend as *const ());
            f(obj, s, a)
        }

        unsafe fn msg1_usize(obj: Id, s: Sel, a: usize) {
            let f: extern "C" fn(Id, Sel, usize) = std::mem::transmute(objc_msgSend as *const ());
            f(obj, s, a)
        }

        unsafe fn msg0_isize(obj: Id, s: Sel) -> isize {
            let f: extern "C" fn(Id, Sel) -> isize = std::mem::transmute(objc_msgSend as *const ());
            f(obj, s)
        }

        unsafe fn set_dock_icon(ns_app: Id) {
            if ns_app.is_null() {
                return;
            }
            let png = include_bytes!("../assets/AppIcon.png");
            let data_cls = cls("NSData");
            let img_cls = cls("NSImage");
            if data_cls.is_null() || img_cls.is_null() {
                return;
            }
            let f_data: extern "C" fn(Id, Sel, *const c_void, usize) -> Id =
                std::mem::transmute(objc_msgSend as *const ());
            let ns_data = f_data(
                data_cls,
                sel("dataWithBytes:length:"),
                png.as_ptr() as *const c_void,
                png.len(),
            );
            if ns_data.is_null() {
                return;
            }
            let alloc = msg0(img_cls, sel("alloc"));
            let ns_img = msg1_id(alloc, sel("initWithData:"), ns_data);
            if !ns_img.is_null() {
                msg1_void(ns_app, sel("setApplicationIconImage:"), ns_img);
            }
        }

        unsafe fn nsstring(text: &str) -> Id {
            let ns_str_cls = cls("NSString");
            if ns_str_cls.is_null() {
                return std::ptr::null_mut();
            }
            let clean;
            let ptr = match CString::new(text) {
                Ok(c) => {
                    clean = c;
                    clean.as_ptr()
                }
                Err(_) => b"\0".as_ptr() as *const c_char,
            };
            let f: extern "C" fn(Class, Sel, *const c_char) -> Id =
                std::mem::transmute(objc_msgSend as *const ());
            f(ns_str_cls, sel("stringWithUTF8String:"), ptr)
        }

        extern "C" fn on_menu_item(_this: Id, _cmd: Sel, sender: Id) {
            let tag = unsafe { msg0_isize(sender, sel("tag")) };
            if tag == 24 {
                quit_bridge::request_quit();
                return;
            }
            let action = match tag {
                1 => Some(MenuAction::ImportArchive),
                2 => Some(MenuAction::ImportFolder),
                3 => Some(MenuAction::BackupNow),
                4 => Some(MenuAction::OpenLibraryDir),
                5 => Some(MenuAction::LaunchGame),
                6 => Some(MenuAction::DualLaunch),
                7 => Some(MenuAction::CheckUpdates),
                11 => Some(MenuAction::SwitchHome),
                12 => Some(MenuAction::SwitchMods),
                13 => Some(MenuAction::SwitchPresets),
                14 => Some(MenuAction::SwitchCoop),
                15 => Some(MenuAction::SwitchBackup),
                16 => Some(MenuAction::SwitchEditor),
                17 => Some(MenuAction::SwitchSettings),
                21 => Some(MenuAction::OpenOnboarding),
                22 => Some(MenuAction::ExportReport),
                23 => Some(MenuAction::OpenFeatureTour),
                _ => None,
            };
            if let Some(act) = action {
                if let Ok(mut q) = queue().lock() {
                    q.push_back(act);
                }
            }
        }

        unsafe fn make_target() -> Id {
            let existing = cls("JunimoBoxMenuTarget");
            let target_cls = if !existing.is_null() {
                existing
            } else {
                let ns_obj = cls("NSObject");
                if ns_obj.is_null() {
                    return std::ptr::null_mut();
                }
                let Ok(name) = CString::new("JunimoBoxMenuTarget") else {
                    return std::ptr::null_mut();
                };
                let new_cls = objc_allocateClassPair(ns_obj, name.as_ptr(), 0);
                if new_cls.is_null() {
                    return std::ptr::null_mut();
                }
                let Ok(types) = CString::new("v@:@") else {
                    return std::ptr::null_mut();
                };
                let _ = class_addMethod(
                    new_cls,
                    sel("onMenuAction:"),
                    on_menu_item as *const c_void,
                    types.as_ptr(),
                );
                objc_registerClassPair(new_cls);
                new_cls
            };
            let alloc = msg0(target_cls, sel("alloc"));
            msg0(alloc, sel("init"))
        }

        unsafe fn add_item(menu: Id, target: Id, title: &str, key: &str, tag: isize) {
            if menu.is_null() || target.is_null() {
                return;
            }
            let item_cls = cls("NSMenuItem");
            let alloc = msg0(item_cls, sel("alloc"));
            if alloc.is_null() {
                return;
            }
            let f: extern "C" fn(Id, Sel, Id, Sel, Id) -> Id =
                std::mem::transmute(objc_msgSend as *const ());
            let item = f(
                alloc,
                sel("initWithTitle:action:keyEquivalent:"),
                nsstring(&crate::i18n::localize_str(title)),
                sel("onMenuAction:"),
                nsstring(key),
            );
            if item.is_null() {
                return;
            }
            msg1_void(item, sel("setTarget:"), target);
            msg1_isize(item, sel("setTag:"), tag);
            if !key.is_empty() {
                msg1_usize(item, sel("setKeyEquivalentModifierMask:"), NSEVENT_MODIFIER_FLAG_COMMAND);
            }
            msg1_void(menu, sel("addItem:"), item);
        }

        unsafe fn add_sep(menu: Id) {
            if menu.is_null() {
                return;
            }
            let sep = msg0(cls("NSMenuItem"), sel("separatorItem"));
            if !sep.is_null() {
                msg1_void(menu, sel("addItem:"), sep);
            }
        }

        unsafe fn add_submenu(main_menu: Id, title: &str) -> Id {
            if main_menu.is_null() {
                return std::ptr::null_mut();
            }
            let item_cls = cls("NSMenuItem");
            let holder = msg0(msg0(item_cls, sel("alloc")), sel("init"));
            let menu_cls = cls("NSMenu");
            let sub = msg1_id(
                msg0(menu_cls, sel("alloc")),
                sel("initWithTitle:"),
                nsstring(&crate::i18n::localize_str(title)),
            );
            if holder.is_null() || sub.is_null() {
                return std::ptr::null_mut();
            }
            msg1_void(holder, sel("setSubmenu:"), sub);
            msg1_void(main_menu, sel("addItem:"), holder);
            sub
        }

        // AppKit's terminate: (including Dock Quit and Apple events) is not a
        // Winit CloseRequested event. Ask the Rust guard first if we own a game.
        // NSApplicationTerminateReply is NSUInteger (64-bit on supported Macs).
        extern "C" fn should_terminate(_this: Id, _cmd: Sel, _app: Id) -> usize {
            use std::sync::atomic::Ordering;
            if quit_bridge::MANAGED_GAME.load(Ordering::Acquire) && quit_bridge::CONTEXT.get().is_some() {
                quit_bridge::request_quit();
                0 // NSTerminateCancel: app closes itself only after a confirmed exit.
            } else {
                1 // NSTerminateNow: normal AppKit behavior.
            }
        }

        unsafe fn install_termination_check(ns_app: Id) {
            let delegate = msg0(ns_app, sel("delegate"));
            if delegate.is_null() {
                return;
            }
            let class = object_getClass(delegate);
            let selector = sel("applicationShouldTerminate:");
            if !class.is_null() && class_getInstanceMethod(class, selector).is_null() {
                // Extend the existing Winit delegate without replacing it or
                // changing any of its existing methods.
                let added = class_addMethod(class, selector, should_terminate as *const c_void, c"Q@:@".as_ptr());
                if added != 0 {
                    // AppKit can cache which optional methods the delegate
                    // implements when it is assigned. Re-register that same
                    // object after adding the method, retaining it across nil.
                    let retained = msg0(delegate, sel("retain"));
                    msg1_void(ns_app, sel("setDelegate:"), std::ptr::null_mut());
                    msg1_void(ns_app, sel("setDelegate:"), retained);
                    let release: extern "C" fn(Id, Sel) =
                        std::mem::transmute(objc_msgSend as *const ());
                    release(retained, sel("release"));
                }
            }
        }

        unsafe fn route_application_quit_menu(main_menu: Id, target: Id) {
            if target.is_null() || msg0_isize(main_menu, sel("numberOfItems")) == 0 {
                return;
            }
            let item_at: extern "C" fn(Id, Sel, isize) -> Id =
                std::mem::transmute(objc_msgSend as *const ());
            let heading = item_at(main_menu, sel("itemAtIndex:"), 0);
            let app_menu = msg0(heading, sel("submenu"));
            for i in 0..msg0_isize(app_menu, sel("numberOfItems")) {
                let item = item_at(app_menu, sel("itemAtIndex:"), i);
                if msg0(item, sel("action")) == sel("terminate:") {
                    msg1_isize(item, sel("setTag:"), 24);
                    msg1_void(item, sel("setTarget:"), target);
                    msg1_void(item, sel("setAction:"), sel("onMenuAction:"));
                    break;
                }
            }
        }

        pub unsafe fn setup_menu() {
            let ns_app = msg0(cls("NSApplication"), sel("sharedApplication"));
            set_dock_icon(ns_app);
            if ns_app.is_null() {
                return;
            }
            install_termination_check(ns_app);
            let main_menu = msg0(ns_app, sel("mainMenu"));
            if main_menu.is_null() {
                return;
            }
            let target = make_target();
            route_application_quit_menu(main_menu, target);

            let file_menu = add_submenu(main_menu, "文件");
            add_item(file_menu, target, "添加 Mod 压缩包…", "i", 1);
            add_item(file_menu, target, "添加 Mod 文件夹…", "", 2);
            add_sep(file_menu);
            add_item(file_menu, target, "立即备份存档", "b", 3);
            add_item(file_menu, target, "打开 MOD 库目录", "", 4);

            let act_menu = add_submenu(main_menu, "操作");
            add_item(act_menu, target, "启动星露谷", "\r", 5);
            add_item(act_menu, target, "一键双开游戏", "", 6);
            add_sep(act_menu);
            add_item(act_menu, target, "后台查更新", "r", 7);

            let view_menu = add_submenu(main_menu, "视图");
            add_item(view_menu, target, "首页", "1", 11);
            add_item(view_menu, target, "MOD 库", "2", 12);
            add_item(view_menu, target, "MOD 预设", "3", 13);
            add_item(view_menu, target, "联机", "4", 14);
            add_item(view_menu, target, "存档备份", "5", 15);
            add_item(view_menu, target, "上帝编辑", "6", 16);
            add_item(view_menu, target, "系统设置", "7", 17);

            let help_menu = add_submenu(main_menu, "帮助");
            add_item(help_menu, target, "重新打开开机引导", "", 21);
            add_item(help_menu, target, "功能导览", "", 23);
            add_item(help_menu, target, "导出全量诊断报告", "", 22);
        }
    }
}

/// Switches the macOS system input source to the active ASCII-capable (English/ABC) keyboard layout
/// via native Carbon Text Input Source Services (zero permissions or external tools required).
#[cfg(target_os = "windows")]
pub fn switch_to_english_ime() {
    use std::ffi::c_void;
    const KLF_ACTIVATE: u32 = 0x0000_0001;
    const WM_INPUTLANGCHANGEREQUEST: u32 = 0x0050;

    #[link(name = "user32")]
    extern "system" {
        fn LoadKeyboardLayoutW(pwsz_klid: *const u16, flags: u32) -> *mut c_void;
        fn ActivateKeyboardLayout(hkl: *mut c_void, flags: u32) -> *mut c_void;
        fn GetForegroundWindow() -> *mut c_void;
        fn PostMessageW(hwnd: *mut c_void, msg: u32, wparam: usize, lparam: isize) -> i32;
    }

    // "00000409\0" = EN-US English keyboard layout
    let klid: Vec<u16> = "00000409\0".encode_utf16().collect();
    unsafe {
        let hkl = LoadKeyboardLayoutW(klid.as_ptr(), KLF_ACTIVATE);
        if !hkl.is_null() {
            let _ = ActivateKeyboardLayout(hkl, 0);
            let hwnd = GetForegroundWindow();
            if !hwnd.is_null() {
                let _ = PostMessageW(hwnd, WM_INPUTLANGCHANGEREQUEST, 0, hkl as isize);
            }
        }
    }
}

#[cfg(target_os = "linux")]
pub fn switch_to_english_ime() {
    use std::process::{Command, Stdio};
    std::thread::spawn(|| {
        if Command::new("fcitx5-remote")
            .arg("-c")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return;
        }
        if Command::new("fcitx-remote")
            .arg("-c")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
        {
            return;
        }
        let _ = Command::new("ibus")
            .args(["engine", "xkb:us::eng"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
pub fn switch_to_english_ime() {}

/// On Windows, ensures that launching `JunimoBox.exe nxm://...` while an instance is already open
/// hands off the link to the existing window via queue and exits immediately without opening a duplicate window.
#[cfg(target_os = "windows")]
pub fn windows_single_instance_mutex_already_running() -> bool {
    use std::ffi::c_void;
    const ERROR_ALREADY_EXISTS: u32 = 183;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(attrs: *mut c_void, initial_owner: i32, name: *const u16) -> *mut c_void;
        fn GetLastError() -> u32;
    }

    let name: Vec<u16> = "Local\\JunimoBoxSingleInstanceMutex\0".encode_utf16().collect();
    unsafe {
        let h = CreateMutexW(std::ptr::null_mut(), 0, name.as_ptr());
        !h.is_null() && GetLastError() == ERROR_ALREADY_EXISTS
    }
}

#[cfg(target_os = "linux")]
pub fn linux_single_instance_handoff(nxm_urls: &[String]) -> bool {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;

    extern "C" {
        fn geteuid() -> u32;
    }
    let sock_path = match std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir).join("junimobox.sock"),
        None => {
            let uid = unsafe { geteuid() };
            std::env::temp_dir().join(format!("junimobox-{uid}.sock"))
        }
    };

    if let Ok(mut stream) = UnixStream::connect(&sock_path) {
        let _ = stream.set_write_timeout(Some(std::time::Duration::from_millis(500)));
        for url in nxm_urls {
            let _ = writeln!(stream, "{url}");
        }
        let _ = stream.flush();
        return true;
    }

    // Stale socket from a previous crash; remove before rebinding.
    let _ = std::fs::remove_file(&sock_path);
    if let Ok(listener) = UnixListener::bind(&sock_path) {
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(500)));
                let reader = BufReader::new(stream);
                for line in reader.lines().map_while(Result::ok) {
                    let trimmed = line.trim();
                    if trimmed.starts_with("nxm://") {
                        crate::nexus::enqueue_nxm_url(trimmed);
                    }
                }
            }
        });
    }
    false
}

#[cfg(not(target_os = "windows"))]
pub fn windows_single_instance_mutex_already_running() -> bool {
    false
}

#[cfg(target_os = "macos")]
pub fn switch_to_english_ime() {
    use std::ffi::c_void;

    #[link(name = "Carbon", kind = "framework")]
    extern "C" {
        fn TISCopyCurrentASCIICapableKeyboardInputSource() -> *mut c_void;
        fn TISSelectInputSource(input_source: *mut c_void) -> i32;
    }
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(cf: *mut c_void);
    }

    unsafe {
        let src = TISCopyCurrentASCIICapableKeyboardInputSource();
        if !src.is_null() {
            let _ = TISSelectInputSource(src);
            CFRelease(src);
        }
    }
}
