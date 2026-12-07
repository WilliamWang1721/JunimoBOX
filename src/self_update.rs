#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::fs;
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::process::Command;

/// Detects the currently running `.app` bundle path on macOS, falling back to `/Applications/JunimoBox.app`.
pub fn current_app_bundle_path() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(app) = exe
            .ancestors()
            .find(|p| p.extension().and_then(|e| e.to_str()) == Some("app"))
        {
            return Some(app.to_path_buf());
        }
    }
    let default_app = PathBuf::from("/Applications/JunimoBox.app");
    default_app.is_dir().then_some(default_app)
}

/// Applies an overwrite self-update:
/// - macOS: `.dmg` disk image or `.app` bundle
/// - Windows: `.exe` executable or `.zip` portable package (handles Windows file locking via detached `.bat` swapper)
pub fn apply_overwrite_update(source_path: &Path) -> Result<String, String> {
    #[cfg(target_os = "macos")]
    {
        let target_app = current_app_bundle_path()
            .ok_or_else(|| "请先将 JunimoBox.app 放入 /Applications 或从 .app 包启动后再执行覆盖更新".to_string())?;

        let ext = source_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        let (src_app, mount_point): (PathBuf, Option<PathBuf>) = if ext == "app" && source_path.is_dir() {
            (source_path.to_path_buf(), None)
        } else if ext == "dmg" && source_path.is_file() {
            let mnt = std::env::temp_dir().join(format!("junimobox_dmg_mnt_{}", std::process::id()));
            let _ = fs::remove_dir_all(&mnt);
            fs::create_dir_all(&mnt).map_err(|e| format!("创建临时挂载点失败: {e}"))?;
            let st = Command::new("hdiutil")
                .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
                .arg(&mnt)
                .arg(source_path)
                .status()
                .map_err(|e| format!("挂载 DMG 失败: {e}"))?;
            if !st.success() {
                return Err("挂载 DMG 镜像失败，请确认文件完整".into());
            }
            let found_app = fs::read_dir(&mnt)
                .ok()
                .and_then(|entries| {
                    entries
                        .flatten()
                        .map(|e| e.path())
                        .find(|p| p.is_dir() && p.extension().and_then(|e| e.to_str()) == Some("app"))
                })
                .ok_or_else(|| {
                    let _ = Command::new("hdiutil").args(["detach", "-quiet"]).arg(&mnt).status();
                    "DMG 镜像中未找到 .app 应用包".to_string()
                })?;
            (found_app, Some(mnt))
        } else {
            return Err("请选择有效的 .dmg 安装镜像或 .app 应用包".into());
        };

        let pid = std::process::id();
        let script_path = std::env::temp_dir().join(format!("junimobox_self_update_{pid}.sh"));
        let unmount_cmd = match &mount_point {
            Some(m) => format!("hdiutil detach -quiet {} || true\n", shell_quote(m)),
            None => String::new(),
        };

        let script = format!(
            "#!/bin/sh\nset -e\nsleep 1\nwhile kill -0 {pid} 2>/dev/null; do sleep 0.2; done\nrm -rf {target}\ncp -R {src} {target}\nxattr -dr com.apple.quarantine {target} 2>/dev/null || true\nLSREG=\"/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister\"\nif [ -x \"$LSREG\" ] && [ -d {target}/Contents/Helpers/JunimoBoxNxmHandler.app ]; then \"$LSREG\" -f {target}/Contents/Helpers/JunimoBoxNxmHandler.app || true; fi\n{unmount_cmd}open -a {target}\nrm -f {script_self}\n",
            pid = pid,
            target = shell_quote(&target_app),
            src = shell_quote(&src_app),
            unmount_cmd = unmount_cmd,
            script_self = shell_quote(&script_path),
        );

        fs::write(&script_path, script).map_err(|e| format!("写入更新脚本失败: {e}"))?;
        let _ = Command::new("chmod").arg("+x").arg(&script_path).status();
        Command::new("/bin/sh")
            .arg(&script_path)
            .spawn()
            .map_err(|e| format!("启动更新守护脚本失败: {e}"))?;

        std::process::exit(0);
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;

        let current_exe = std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {e}"))?;
        let app_dir = current_exe
            .parent()
            .ok_or_else(|| "无法定位 JunimoBox.exe 所在目录".to_string())?;
        let ext = source_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        if ext != "exe" && ext != "zip" {
            return Err("请选择新版 JunimoBox 的 .exe 可执行文件或 .zip 便携更新包".into());
        }

        let pid = std::process::id();
        let bat_path = std::env::temp_dir().join(format!("junimobox_self_update_{pid}.bat"));
        let exe_s = current_exe.display().to_string();
        let dir_s = app_dir.display().to_string();
        let src_s = source_path.display().to_string();

        let body = if ext == "exe" {
            format!(
                "@echo off\r\n:wait\r\ntasklist /FI \"PID eq {pid}\" 2>NUL | find /I \"{pid}\" >NUL\r\nif not errorlevel 1 (\r\n  timeout /t 1 /nobreak >NUL\r\n  goto wait\r\n)\r\ncopy /Y \"{src_s}\" \"{exe_s}\" >NUL\r\npowershell -NoProfile -WindowStyle Hidden -Command \"Unblock-File -LiteralPath '{exe_s}' -ErrorAction SilentlyContinue\"\r\nstart \"\" \"{exe_s}\"\r\ndel \"%~f0\"\r\n"
            )
        } else {
            format!(
                "@echo off\r\n:wait\r\ntasklist /FI \"PID eq {pid}\" 2>NUL | find /I \"{pid}\" >NUL\r\nif not errorlevel 1 (\r\n  timeout /t 1 /nobreak >NUL\r\n  goto wait\r\n)\r\npowershell -NoProfile -WindowStyle Hidden -Command \"Expand-Archive -LiteralPath '{src_s}' -DestinationPath '{dir_s}' -Force; Get-ChildItem -LiteralPath '{dir_s}' -Recurse | Unblock-File -ErrorAction SilentlyContinue\"\r\nstart \"\" \"{exe_s}\"\r\ndel \"%~f0\"\r\n"
            )
        };

        fs::write(&bat_path, body).map_err(|e| format!("写入 Windows 更新脚本失败: {e}"))?;
        Command::new("cmd")
            .args(["/C", "start", "", "/MIN"])
            .arg(&bat_path)
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("启动更新脚本失败: {e}"))?;

        std::process::exit(0);
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = source_path;
        Err("当前系统暂不支持自动覆盖更新".into())
    }
}

#[cfg(target_os = "macos")]
fn shell_quote(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\'', "'\\''");
    format!("'{s}'")
}
