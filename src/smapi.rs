use crate::github_http::{self, Failure};
use serde::Deserialize;
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use zip::ZipArchive;

#[derive(Debug, Clone)]
pub struct SmapiRelease {
    pub version: String,
    pub download_url: String,
}

#[derive(Debug, Clone)]
pub enum InstallEvent {
    Progress { stage: String, ratio: f32 },
    Log(String),
    Done(String),
    Failed(Failure),
}

#[derive(Debug, Clone)]
pub enum RunnerEvent {
    Line(String),
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
}

pub fn fetch_latest_smapi_release() -> Result<SmapiRelease, Failure> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout_read(std::time::Duration::from_secs(20))
        .build();
    let resp = agent.get("https://api.github.com/repos/Pathoschild/SMAPI/releases/latest")
        .set("User-Agent", "JunimoBox/0.3")
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| github_http::request_error("SMAPI release request", "无法连接 GitHub 获取 SMAPI 版本", e))?;

    let gh: GhRelease = resp
        .into_json()
        .map_err(|e| github_http::response_error("SMAPI release response", "解析 GitHub 发布信息失败", e))?;

    let asset = gh
        .assets
        .into_iter()
        .find(|a| {
            let n = a.name.to_lowercase();
            n.ends_with("-installer.zip") && !n.contains("double-zipped")
        })
        .ok_or_else(|| "未找到官方 SMAPI 安装包资源".to_string())?;

    Ok(SmapiRelease {
        version: gh.tag_name.trim_start_matches('v').to_string(),
        download_url: asset.browser_download_url,
    })
}

pub fn detect_installed_smapi_version(game_dir: &Path) -> Option<String> {
    let candidates = [
        game_dir.join("StardewModdingAPI.deps.json"),
        game_dir.join("Contents/MacOS/StardewModdingAPI.deps.json"),
        game_dir.join("Stardew Valley.app/Contents/MacOS/StardewModdingAPI.deps.json"),
    ];
    for deps_json in &candidates {
        if let Ok(content) = fs::read_to_string(deps_json) {
            for needle in ["\"SMAPI/", "\"StardewModdingAPI/"] {
                if let Some(pos) = content.find(needle) {
                    let rest = &content[pos + needle.len()..];
                    if let Some(end) = rest.find('"') {
                        let ver = rest[..end].trim();
                        if !ver.is_empty() && ver.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                            return Some(ver.to_string());
                        }
                    }
                }
            }
        }
    }
    // Fallback: parse SMAPI-latest.txt header line ("SMAPI 4.1.10 with Stardew Valley ...")
    let mut log_paths = Vec::new();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        log_paths.push(home.join(".config/StardewValley/ErrorLogs/SMAPI-latest.txt"));
    }
    if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
        log_paths.push(appdata.join("StardewValley/ErrorLogs/SMAPI-latest.txt"));
    }
    for lp in log_paths {
        if let Ok(file) = File::open(&lp) {
            let reader = BufReader::new(file);
            for line in reader.lines().take(12).flatten() {
                if let Some(pos) = line.find("SMAPI ") {
                    let rest = &line[pos + 6..];
                    let ver: String = rest
                        .chars()
                        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || c.is_ascii_alphabetic())
                        .collect();
                    if ver.contains('.') && ver.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                        return Some(ver);
                    }
                }
            }
        }
    }
    None
}

pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let split = |s: &str| -> (Vec<u32>, Option<String>) {
        let trimmed = s.trim().trim_start_matches(['v', 'V']);
        let (core, pre) = match trimmed.split_once('-') {
            Some((c, p)) => (c, Some(p.to_ascii_lowercase())),
            None => (trimmed, None),
        };
        let nums: Vec<u32> = core
            .split('.')
            .filter_map(|p| p.parse::<u32>().ok())
            .collect();
        (nums, pre)
    };
    let (a, a_pre) = split(latest);
    let (b, b_pre) = split(current);
    let max_len = a.len().max(b.len());
    for i in 0..max_len {
        let av = a.get(i).copied().unwrap_or(0);
        let bv = b.get(i).copied().unwrap_or(0);
        if av != bv {
            return av > bv;
        }
    }
    match (a_pre, b_pre) {
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (Some(ap), Some(bp)) => {
            let mut ai = ap.split('.');
            let mut bi = bp.split('.');
            loop {
                match (ai.next(), bi.next()) {
                    (Some(x), Some(y)) => {
                        let ord = match (x.parse::<u64>(), y.parse::<u64>()) {
                            (Ok(xn), Ok(yn)) => xn.cmp(&yn),
                            _ => x.cmp(y),
                        };
                        if ord != std::cmp::Ordering::Equal {
                            return ord == std::cmp::Ordering::Greater;
                        }
                    }
                    (Some(_), None) => return true,
                    (None, Some(_)) => return false,
                    (None, None) => return false,
                }
            }
        }
        (None, None) => false,
    }
}

pub fn clear_macos_quarantine(game_dir: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let status = Command::new("xattr")
            .args(["-dr", "com.apple.quarantine"])
            .arg(game_dir)
            .status()
            .map_err(|e| format!("执行 xattr 失败: {e}"))?;
        if !status.success() {
            return Err("清除隔离属性返回非零状态".into());
        }
    }
    #[cfg(not(target_os = "macos"))]
    let _ = game_dir;
    Ok(())
}

pub fn spawn_smapi_installer(game_dir: PathBuf) -> Receiver<InstallEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        if let Err(err) = run_install_flow(&game_dir, &tx) {
            let _ = tx.send(InstallEvent::Failed(err));
        }
    });
    rx
}

fn run_install_flow(game_dir: &Path, tx: &Sender<InstallEvent>) -> Result<(), Failure> {
    let _ = tx.send(InstallEvent::Progress {
        stage: "正在查询 GitHub 最新 SMAPI 版本…".into(),
        ratio: 0.08,
    });
    let release = fetch_latest_smapi_release()?;
    let _ = tx.send(InstallEvent::Log(format!(
        "发现最新官方版本: SMAPI {}",
        release.version
    )));

    let work_guard = crate::util::TempPathGuard::new(crate::util::unique_temp_path("junimobox_smapi", ""));
    let work_dir = work_guard.path().to_path_buf();
    fs::create_dir_all(&work_dir).map_err(|e| format!("创建临时目录失败: {e}"))?;
    let zip_path = work_dir.join("smapi-installer.zip");

    let _ = tx.send(InstallEvent::Progress {
        stage: format!("正在下载 SMAPI {} 安装包…", release.version),
        ratio: 0.15,
    });

    let dl_agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(15))
        .timeout_read(std::time::Duration::from_secs(60))
        .build();
    let github = github_http::is_official_download(&release.download_url);
    let resp = dl_agent.get(&release.download_url)
        .set("User-Agent", "JunimoBox/0.3")
        .call()
        .map_err(|e| if github {
            github_http::request_error("SMAPI installer request", "下载 SMAPI 安装包失败", e)
        } else {
            format!("下载 SMAPI 安装包失败: {e}").into()
        })?;

    let total_bytes: u64 = resp
        .header("Content-Length")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);

    let mut reader = resp.into_reader();
    let mut out_file = File::create(&zip_path).map_err(|e| format!("创建临时文件失败: {e}"))?;
    let mut buf = [0u8; 32 * 1024];
    let mut downloaded: u64 = 0;

    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| if github {
                github_http::response_error("SMAPI installer response", "下载读取中断", e)
            } else {
                format!("下载读取中断: {e}").into()
            })?;
        if n == 0 {
            break;
        }
        out_file
            .write_all(&buf[..n])
            .map_err(|e| format!("写入安装包失败: {e}"))?;
        downloaded += n as u64;
        if total_bytes > 0 {
            let dl_ratio = (downloaded as f32 / total_bytes as f32).clamp(0.0, 1.0);
            let _ = tx.send(InstallEvent::Progress {
                stage: format!(
                    "正在下载 SMAPI {} ({:.1} / {:.1} MB)…",
                    release.version,
                    downloaded as f64 / 1_048_576.0,
                    total_bytes as f64 / 1_048_576.0
                ),
                ratio: 0.15 + dl_ratio * 0.50,
            });
        }
    }
    drop(out_file);

    let _ = tx.send(InstallEvent::Progress {
        stage: "正在解压官方安装器…".into(),
        ratio: 0.70,
    });
    let extract_dir = work_dir.join("extracted");
    extract_zip(&zip_path, &extract_dir)?;

    let installer_bin = find_smapi_installer(&extract_dir)
        .ok_or_else(|| "解压后未找到 SMAPI.Installer 可执行文件".to_string())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(&installer_bin) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&installer_bin, perms);
        }
    }

    let _ = clear_macos_quarantine(&extract_dir);

    let _ = tx.send(InstallEvent::Progress {
        stage: format!("正在静默安装 SMAPI {} 到星露谷目录…", release.version),
        ratio: 0.82,
    });

    let mut cmd = Command::new(&installer_bin);
    cmd.args(["--install", "--no-prompt", "--game-path"])
        .arg(game_dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(parent) = installer_bin.parent() {
        cmd.current_dir(parent);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("无法启动 SMAPI 安装器: {e}"))?;

    let stderr_handle = child.stderr.take().map(|stderr| {
        let tx_err = tx.clone();
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                let clean = crate::smapi_log::strip_ansi(&line);
                if !clean.trim().is_empty() {
                    let _ = tx_err.send(InstallEvent::Log(clean));
                }
            }
        })
    });

    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            let clean = crate::smapi_log::strip_ansi(&line);
            if !clean.trim().is_empty() {
                let _ = tx.send(InstallEvent::Log(clean));
            }
        }
    }
    if let Some(h) = stderr_handle {
        let _ = h.join();
    }

    let status = child
        .wait()
        .map_err(|e| format!("等待安装器完成失败: {e}"))?;

    if !status.success() {
        let dir_hint = if cfg!(target_os = "macos") {
            "星露谷 Contents/MacOS"
        } else {
            "星露谷游戏根目录"
        };
        return Err(format!(
            "SMAPI 安装器返回错误码 ({:?})，请确认所选目录为{dir_hint}",
            status.code()
        ).into());
    }

    let _ = clear_macos_quarantine(game_dir);
    let _ = tx.send(InstallEvent::Progress {
        stage: format!("SMAPI {} 安装完成！", release.version),
        ratio: 1.0,
    });
    let _ = tx.send(InstallEvent::Done(release.version));
    Ok(())
}

fn extract_zip(zip_path: &Path, dst: &Path) -> Result<(), String> {
    let file = File::open(zip_path).map_err(|e| format!("打开安装包失败: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("安装包损坏: {e}"))?;
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(|e| format!("读取压缩条目失败: {e}"))?;
        let Some(rel) = f.enclosed_name() else {
            continue;
        };
        let out_path = dst.join(rel);
        if f.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| format!("创建目录失败: {e}"))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
            }
            let mut out = File::create(&out_path).map_err(|e| format!("写入失败: {e}"))?;
            io::copy(&mut f, &mut out).map_err(|e| format!("解压失败: {e}"))?;
        }
    }
    Ok(())
}

fn find_smapi_installer(dir: &Path) -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let (preferred, target_name) = ("macOS", "SMAPI.Installer");
    #[cfg(target_os = "windows")]
    let (preferred, target_name) = ("windows", "SMAPI.Installer.exe");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let (preferred, target_name) = ("linux", "SMAPI.Installer");

    fn walk(dir: &Path, preferred: &str, target_name: &str, depth: usize) -> Option<PathBuf> {
        if depth > 5 {
            return None;
        }
        let entries = fs::read_dir(dir).ok()?;
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file()
                && p.file_name().and_then(|n| n.to_str()) == Some(target_name)
                && p.to_string_lossy().to_lowercase().contains(&preferred.to_lowercase())
            {
                return Some(p);
            }
            if p.is_dir() {
                if let Some(found) = walk(&p, preferred, target_name, depth + 1) {
                    return Some(found);
                }
            }
        }
        None
    }

    walk(dir, preferred, target_name, 0)
}

pub struct SmapiProcess {
    child: Child,
    stdin: Option<ChildStdin>,
    pub rx: Receiver<RunnerEvent>,
}

impl SmapiProcess {
    pub fn spawn(game_dir: &Path, custom_mods_path: Option<&Path>) -> Result<Self, String> {
        let smapi_bin = crate::mods::detect_smapi_binary(game_dir)
            .ok_or_else(|| "未找到 StardewModdingAPI，请先安装 SMAPI".to_string())?;

        let mut cmd = Command::new(&smapi_bin);
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        cmd.arg("--use-current-shell")
            .env("SMAPI_USE_CURRENT_SHELL", "true")
            .current_dir(game_dir);

        if let Some(mods_path) = custom_mods_path {
            cmd.arg("--mods-path")
                .arg(mods_path)
                .env("SMAPI_MODS_PATH", mods_path);
        }

        Self::spawn_piped(cmd)
    }

    #[cfg(all(test, unix))]
    pub(crate) fn spawn_test_child() -> Result<Self, String> {
        // A fake Stardew executable would interfere with concurrent tests
        // that use the real system-wide game process detector.
        Self::spawn_piped(Command::new("/bin/cat"))
    }

    #[cfg(all(test, unix))]
    pub(crate) fn spawn_bisect_fixture() -> Result<Self, String> {
        // Exercise both real reader pipes and the exit/EOF race, with no game files.
        let mut command = Command::new("/bin/sh");
        command.args(["-c", "echo '[Fixture] startup'; echo '[SMAPI] The game has crashed: fixture' >&2; exit 1"]);
        Self::spawn_piped(command)
    }

    fn spawn_piped(mut cmd: Command) -> Result<Self, String> {
        let mut child = cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("启动 SMAPI 失败: {e}"))?;

        let stdin = child.stdin.take();
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let (tx, rx) = mpsc::channel();

        if let Some(out) = stdout {
            let tx_out = tx.clone();
            thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    let _ = tx_out.send(RunnerEvent::Line(line));
                }
            });
        }

        if let Some(err) = stderr {
            let tx_err = tx.clone();
            thread::spawn(move || {
                for line in BufReader::new(err).lines().map_while(Result::ok) {
                    let _ = tx_err.send(RunnerEvent::Line(line));
                }
            });
        }

        Ok(Self { child, stdin, rx })
    }

    pub fn send_command(&mut self, cmd: &str) -> Result<(), String> {
        let Some(stdin) = self.stdin.as_mut() else {
            return Err("终端输入流不可用".into());
        };
        writeln!(stdin, "{cmd}").map_err(|e| format!("发送指令失败: {e}"))?;
        stdin.flush().map_err(|e| format!("刷新输入流失败: {e}"))
    }

    pub fn try_poll_exit(&mut self) -> Option<Option<i32>> {
        match self.child.try_wait() {
            Ok(Some(status)) => Some(status.code()),
            _ => None,
        }
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn stop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// Dropping the manager's handle is not an explicit stop request. Only stop()
// terminates the child; the two pipe readers keep draining until it exits.

#[cfg(test)]
mod semver_tests {
    use super::is_newer_version;

    #[test]
    fn semver_prerelease_comparison() {
        assert!(is_newer_version("4.1.0", "4.1.0-beta.1"));
        assert!(!is_newer_version("4.1.0-beta.1", "4.1.0"));
        assert!(is_newer_version("4.1.0-beta.10", "4.1.0-beta.2"));
        assert!(!is_newer_version("4.1.0-beta.2", "4.1.0-beta.10"));
        assert!(!is_newer_version("4.1.0", "4.1.0"));
        assert!(is_newer_version("4.2.0-alpha.1", "4.1.9"));
    }
}
