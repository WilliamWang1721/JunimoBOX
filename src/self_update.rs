//! GitHub Release auto-updater (Stable, Preview and opt-in Nightly channels) + safe data-preserving overwrite installer.

use crate::config::UpdateChannel;
use crate::github_http::{self, Failure};
use serde::Deserialize;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "linux"))]
use std::process::Command;
use std::sync::mpsc::{self, Receiver};
use std::thread;

pub(crate) mod automatic;

pub const GITHUB_REPO: &str = "WilliamWang1721/JunimoBOX";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseInfo {
    /// Which feed was checked, and what this release actually is. A Preview
    /// check can return a Stable release, but is stale after switching feeds.
    pub requested_channel: UpdateChannel,
    pub channel: UpdateChannel,
    pub version: String,
    pub body: String,
    pub html_url: String,
    pub prerelease: bool,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size: u64,
    /// Lower-case hex SHA-256 that GitHub reports for the asset (`digest` field), when present.
    pub asset_sha256: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UpdateCheckEvent {
    UpToDate {
        current: String,
        channel: UpdateChannel,
    },
    NoCompatibleRelease {
        channel: UpdateChannel,
    },
    UpdateAvailable(ReleaseInfo),
    CheckFailed {
        channel: UpdateChannel,
        error: Failure,
    },
    DownloadProgress {
        downloaded: u64,
        total: u64,
    },
    DownloadReady {
        path: PathBuf,
        release: ReleaseInfo,
    },
    DownloadFailed(Failure),
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    /// GitHub's own checksum for the uploaded file, e.g. `sha256:<hex>`.
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

fn accepts(requested: UpdateChannel, actual: UpdateChannel) -> bool {
    requested == actual || (requested == UpdateChannel::Preview && actual == UpdateChannel::Stable)
}

/// Match the release preflight's strict three-component versions. Never infer a
/// channel from substrings or a release title. Historic plain numeric GitHub
/// prereleases sort below any named prerelease of that same core version.
fn classify_release(raw: &str, prerelease: bool) -> Option<(semver::Version, UpdateChannel)> {
    let tag = raw.strip_prefix(['v', 'V']).unwrap_or(raw);
    let mut version = semver::Version::parse(tag).ok()?;
    if !version.build.is_empty() {
        return None;
    }
    let channel = if version.pre.is_empty() {
        if prerelease {
            version.pre = semver::Prerelease::new("0").ok()?;
            UpdateChannel::Preview
        } else {
            UpdateChannel::Stable
        }
    } else {
        let mut parts = version.pre.as_str().split('.');
        let channel = match parts.next()? {
            "alpha" | "beta" | "preview" | "rc" => UpdateChannel::Preview,
            "nightly" => UpdateChannel::Nightly,
            _ => return None,
        };
        if !parts.all(|part| part.bytes().all(|b| b.is_ascii_digit())) {
            return None;
        }
        channel
    };
    Some((version, channel))
}

pub fn is_remote_release_newer(current_ver: &str, remote_tag: &str, remote_prerelease: bool) -> bool {
    let Some((current, running)) = classify_release(current_ver, false) else { return false };
    let Some((remote, incoming)) = classify_release(remote_tag, remote_prerelease) else { return false };
    // Independent nightly and preview build counters are not comparable. A
    // higher core version or a promotion to Stable is still a genuine upgrade.
    if running != incoming && running != UpdateChannel::Stable && incoming != UpdateChannel::Stable
        && (remote.major, remote.minor, remote.patch) == (current.major, current.minor, current.patch)
    {
        return false;
    }
    remote > current
}

impl ReleaseInfo {
    pub(crate) fn is_eligible_for(&self, active: UpdateChannel) -> bool {
        self.requested_channel == active
            && accepts(active, self.channel)
            && classify_release(&self.version, self.prerelease).is_some_and(|(_, kind)| kind == self.channel)
            && is_remote_release_newer(env!("CARGO_PKG_VERSION"), &self.version, self.prerelease)
            && self.asset_size > 0
            && !self.asset_name.is_empty()
            && self.asset_url.starts_with("https://github.com/")
    }
}

#[cfg(any(target_os = "windows", test))]
fn is_windows_app_executable(name: &str) -> bool {
    name.eq_ignore_ascii_case("JunimoBox.exe")
}

#[cfg(any(target_os = "windows", test))]
fn select_windows_update_asset(assets: &[GhAsset]) -> Option<&GhAsset> {
    // Keep Setup.exe for new installs only. An in-place update replaces the
    // running app, so it must never select an installer executable.
    assets
        .iter()
        .find(|asset| asset.name.eq_ignore_ascii_case("JunimoBox-Windows-x64.zip"))
        .or_else(|| assets.iter().find(|asset| is_windows_app_executable(&asset.name)))
}

fn select_platform_asset(assets: &[GhAsset]) -> Option<&GhAsset> {
    #[cfg(target_os = "macos")]
    {
        // Only take a DMG built for this Mac's CPU (or a universal one): an Apple Silicon build
        // cannot run on an Intel Mac, so falling back to "any .dmg" would install a broken app.
        let want_arch = if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" };
        assets.iter().find(|a| {
            let low = a.name.to_lowercase();
            low.ends_with(".dmg") && (low.contains(want_arch) || low.contains("universal"))
        })
    }
    #[cfg(target_os = "windows")]
    {
        select_windows_update_asset(assets)
    }
    #[cfg(target_os = "linux")]
    {
        let want_arch = if cfg!(target_arch = "aarch64") {
            "aarch64"
        } else {
            "x86_64"
        };
        let alt_arch = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "amd64"
        };
        let is_appimage = std::env::var_os("APPIMAGE").is_some_and(|v| !v.is_empty());
        let arch_match = |low: &str| low.contains(want_arch) || low.contains(alt_arch);
        if is_appimage {
            if let Some(a) = assets
                .iter()
                .find(|a| {
                    let low = a.name.to_lowercase();
                    low.ends_with(".appimage") && arch_match(&low)
                })
            {
                return Some(a);
            }
        }
        assets
            .iter()
            .find(|a| {
                let low = a.name.to_lowercase();
                low.ends_with(".tar.gz") && low.contains("linux") && arch_match(&low)
            })
            .or_else(|| {
                assets.iter().find(|a| {
                    let low = a.name.to_lowercase();
                    low.ends_with(".appimage") && arch_match(&low)
                })
            })
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        assets.first()
    }
}

// Bound API traffic, but don't let a burst of Nightly builds on page one
// hide the most recent Stable or Preview package.
const RELEASES_PER_PAGE: usize = 100;
const MAX_RELEASE_PAGES: usize = 3;

fn fetch_release_page(page: usize) -> Result<Vec<GhRelease>, Failure> {
    let url = format!("https://api.github.com/repos/{GITHUB_REPO}/releases?per_page={RELEASES_PER_PAGE}&page={page}");
    // Release metadata is the trust root for unattended package hashes.
    // Never accept metadata redirected outside this exact repository endpoint.
    let response = ureq::AgentBuilder::new().https_only(true).redirects(0).build().get(&url)
        .set("User-Agent", concat!("JunimoBox/", env!("CARGO_PKG_VERSION")))
        .set("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(12))
        .call()
        .map_err(|e| github_http::request_error("update release request", "无法连接 GitHub 检查更新", e))?;
    if response.status() != 200 {
        return Err("无法连接 GitHub 检查更新".into());
    }
    response.into_json()
        .map_err(|e| github_http::response_error("update release response", "解析 GitHub Release 失败", e))
}

fn check_releases(
    requested: UpdateChannel,
    current: &str,
    mut fetch: impl FnMut(usize) -> Result<Vec<GhRelease>, Failure>,
) -> UpdateCheckEvent {
    let mut best: Option<(semver::Version, ReleaseInfo)> = None;
    let mut compatible = false;
    let mut newer_without_package = false;
    for page in 1..=MAX_RELEASE_PAGES {
        let releases = match fetch(page) {
            Ok(list) => list,
            Err(error) => return UpdateCheckEvent::CheckFailed { channel: requested, error },
        };
        let last = releases.len() < RELEASES_PER_PAGE;
        for mut rel in releases {
            if rel.draft { continue; }
            let Some((version, channel)) = classify_release(&rel.tag_name, rel.prerelease) else { continue };
            if !accepts(requested, channel) { continue; }
            let newer = is_remote_release_newer(current, &rel.tag_name, rel.prerelease);
            rel.assets.retain(|a| a.size > 0 && a.browser_download_url.starts_with("https://github.com/"));
            let Some(asset) = select_platform_asset(&rel.assets) else {
                newer_without_package |= newer;
                continue;
            };
            compatible = true;
            if !newer || best.as_ref().is_some_and(|(v, _)| *v >= version) {
                continue;
            }
            // Keep the original version for display, not the internal ordering
            // key used for plain numeric legacy prereleases.
            let info = ReleaseInfo {
                requested_channel: requested,
                channel,
                version: rel.tag_name.trim_start_matches(['v', 'V']).to_owned(),
                body: rel.body.unwrap_or_default(),
                html_url: rel.html_url,
                prerelease: channel != UpdateChannel::Stable,
                asset_name: asset.name.clone(),
                asset_url: asset.browser_download_url.clone(),
                asset_size: asset.size,
                asset_sha256: asset.digest.as_deref()
                    .and_then(|d| d.strip_prefix("sha256:"))
                    .map(|h| h.trim().to_ascii_lowercase()),
            };
            best = Some((version, info));
        }
        if last { break; }
    }
    if let Some((_, release)) = best {
        UpdateCheckEvent::UpdateAvailable(release)
    } else if compatible && !newer_without_package {
        UpdateCheckEvent::UpToDate { current: current.to_owned(), channel: requested }
    } else {
        UpdateCheckEvent::NoCompatibleRelease { channel: requested }
    }
}

pub fn spawn_check_github_release(channel: UpdateChannel) -> Receiver<UpdateCheckEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(check_releases(channel, env!("CARGO_PKG_VERSION"), fetch_release_page));
    });
    rx
}

/// Downloads the GitHub Release installer asset to a temp directory with streaming progress.
pub fn spawn_download_release_asset(
    release: ReleaseInfo,
    active: UpdateChannel,
) -> Receiver<UpdateCheckEvent> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        if !release.is_eligible_for(active) {
            let _ = tx.send(UpdateCheckEvent::NoCompatibleRelease { channel: active });
            return;
        }
        if release.asset_url.is_empty() {
            let _ = tx.send(UpdateCheckEvent::DownloadFailed(
                "该 Release 未包含适配当前系统的安装包资产，请前往 GitHub 页面查看".into(),
            ));
            return;
        }

        // Only download from GitHub over HTTPS.
        if !release.asset_url.starts_with("https://github.com/") {
            let _ = tx.send(UpdateCheckEvent::DownloadFailed("更新包地址不是 GitHub 官方下载地址，已拒绝下载".into()));
            return;
        }

        // Per-read timeout instead of a whole-request deadline: a large DMG on a slow connection to
        // GitHub can legitimately take longer than a few minutes, but a stalled connection still fails.
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(20))
            .timeout_read(std::time::Duration::from_secs(60))
            .build();
        let resp = match agent
            .get(&release.asset_url)
            .set("User-Agent", concat!("JunimoBox/", env!("CARGO_PKG_VERSION")))
            .call()
        {
            Ok(r) => r,
            Err(e) => {
                let _ = tx.send(UpdateCheckEvent::DownloadFailed(github_http::request_error("update download request", "下载更新包失败", e)));
                return;
            }
        };

        let total = resp
            .header("Content-Length")
            .and_then(|s| s.parse::<u64>().ok())
            .unwrap_or(release.asset_size);

        let dl_dir = std::env::temp_dir().join("junimobox_auto_update");
        let _ = fs::create_dir_all(&dl_dir);
        let safe_name = Path::new(&release.asset_name)
            .file_name()
            .map(|n| n.to_owned())
            .unwrap_or_else(|| "junimobox_update.bin".into());
        let target_path = dl_dir.join(safe_name);

        let mut file = match fs::File::create(&target_path) {
            Ok(f) => f,
            Err(e) => {
                let _ = tx.send(UpdateCheckEvent::DownloadFailed(format!("创建临时文件失败: {e}").into()));
                return;
            }
        };

        let mut reader = resp.into_reader();
        let mut hasher = ring::digest::Context::new(&ring::digest::SHA256);
        let mut buf = [0u8; 32 * 1024];
        let mut partial_guard = crate::util::TempPathGuard::new(target_path.clone());
        let mut downloaded: u64 = 0;
        let mut last_emit: u64 = 0;

        loop {
            match reader.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    if let Err(e) = file.write_all(&buf[..n]) {
                        drop(file);
                        let _ = tx.send(UpdateCheckEvent::DownloadFailed(format!("写入更新包失败: {e}").into()));
                        return;
                    }
                    hasher.update(&buf[..n]);
                    downloaded += n as u64;
                    if downloaded - last_emit >= 128 * 1024 || (total > 0 && downloaded >= total) {
                        last_emit = downloaded;
                        let _ = tx.send(UpdateCheckEvent::DownloadProgress { downloaded, total });
                    }
                }
                Err(e) => {
                    drop(file);
                    let _ = tx.send(UpdateCheckEvent::DownloadFailed(github_http::response_error("update download response", "网络中断，下载失败", e)));
                    return;
                }
            }
        }

        if downloaded == 0 {
            drop(file);
            let _ = tx.send(UpdateCheckEvent::DownloadFailed("下载到的更新包为空".into()));
            return;
        }
        if let Err(e) = file.flush().and_then(|_| file.sync_all()) {
            drop(file);
            let _ = tx.send(UpdateCheckEvent::DownloadFailed(format!("写入更新包失败: {e}").into()));
            return;
        }
        drop(file);
        partial_guard.disarm();

        // Integrity: the file must be exactly the size GitHub reports, and match GitHub's SHA-256 when given.
        // A connection that closes early without an error would otherwise leave a truncated installer
        // (fatal for the Windows .exe path, which copies the file straight over the running program).
        if release.asset_size > 0 && downloaded != release.asset_size {
            let _ = fs::remove_file(&target_path);
            let _ = tx.send(UpdateCheckEvent::DownloadFailed(format!(
                "更新包大小不对（收到 {downloaded} 字节，应为 {} 字节），可能下载不完整，已删除，请重试",
                release.asset_size
            ).into()));
            return;
        }
        if let Some(expected) = &release.asset_sha256 {
            let actual: String = hasher
                .finish()
                .as_ref()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            if &actual != expected {
                let _ = fs::remove_file(&target_path);
                let _ = tx.send(UpdateCheckEvent::DownloadFailed(
                    "更新包校验失败（SHA-256 与 GitHub 记录不一致），已删除，请重试".into(),
                ));
                return;
            }
        }
        let _ = tx.send(UpdateCheckEvent::DownloadReady {
            path: target_path,
            release,
        });
    });
    rx
}

/// Update only the active bundle; a loose development binary must never
/// overwrite a different copy in Applications.
#[cfg(target_os = "macos")]
pub fn current_app_bundle_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let macos = exe.parent().filter(|p| p.ends_with("Contents/MacOS"))?;
    let app = macos.parent()?.parent()?;
    (app.extension().and_then(|e| e.to_str()) == Some("app")).then(|| app.to_path_buf())
}

#[cfg(target_os = "macos")]
fn macos_update_stage(app: &Path) -> Option<PathBuf> {
    let mut name = app.file_name()?.to_os_string();
    name.push(".junimobox-update");
    Some(app.with_file_name(name))
}

/// Acknowledge only the exact update helper that launched this copy, after
/// the app reached its first UI frame; plain Launch Services success is not enough.
#[cfg(target_os = "macos")]
pub(crate) fn acknowledge_macos_update_frame() {
    static ATTEMPT: std::sync::Once = std::sync::Once::new();
    ATTEMPT.call_once(|| {
        let Some(token) = std::env::args_os().find_map(|arg| {
            arg.to_str()?.strip_prefix("--junimobox-update-ready=").map(str::to_owned)
        }) else { return; };
        if token.len() != 8 || !token.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return;
        }
        let Some(stage) = current_app_bundle_path().and_then(|app| macos_update_stage(&app)) else {
            return;
        };
        if !fs::symlink_metadata(&stage).is_ok_and(|meta| meta.is_dir()) {
            return;
        }
        let Ok(expected) = fs::read_to_string(stage.join("launch-token")) else { return; };
        if expected.trim_end() == token {
            let _ = fs::OpenOptions::new().write(true).create_new(true).open(stage.join("ready"));
        }
    });
}

/// Applies an overwrite self-update while preserving all user data (including macOS Portable `JunimoBoxData`):
/// - macOS: `.dmg` disk image or `.app` bundle
/// - Windows: `.exe` executable or `.zip` portable package (pure-Rust in-place rename + restart, zero batch/PowerShell)
///
/// Returns once the replacement has been prepared; the app owns the guarded exit.
pub fn apply_overwrite_update(source_path: &Path) -> Result<(), String> {
    apply_prepared_update(source_path, None)
}

fn apply_prepared_update(
    source_path: &Path,
    verified: Option<automatic::Prepared<'_>>,
) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let target_app = current_app_bundle_path()
            .ok_or_else(|| "请先将 JunimoBox.app 放入 /Applications 或从 .app 包启动后再执行覆盖更新".to_string())?;

        let stage = macos_update_stage(&target_app).ok_or_else(|| "无法定位更新恢复目录".to_string())?;
        match fs::symlink_metadata(&stage) {
            Ok(_) => return Err(format!(
                "上一次更新仍保留恢复副本。请先检查此目录，再重试更新：{}",
                stage.display(),
            )),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("无法检查更新恢复目录：{error}")),
        }
        // Treat App Translocation as read-only even if a surrounding temp
        // directory is writable. Convert a permission error into a setup hint
        // before asking the UI to close and before mounting a source image.
        if target_app.components().any(|p| p.as_os_str() == "AppTranslocation") {
            return Err("请先把 JunimoBOX.app 拖到「应用程序」，再打开并更新。".into());
        }
        let parent = target_app.parent().ok_or_else(|| "无法定位 JunimoBOX.app 所在目录".to_string())?;
        let probe = parent.join(format!(
            ".JunimoBOX-write-test.{}-{}",
            std::process::id(), crate::util::next_unique_seq()
        ));
        fs::create_dir(&probe).map_err(|error| {
            format!("无法写入应用所在目录，请先将 JunimoBOX.app 复制到可写位置：{error}")
        })?;
        fs::remove_dir(&probe).map_err(|error| format!("无法清理升级检查目录：{error}"))?;

        let ext = source_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        let lease = verified.as_ref()
            .map(|prepared| prepared.gate.try_clone())
            .transpose().map_err(|e| format!("Cannot lease update: {e}"))?;
        let (src_app, mount_point): (PathBuf, Option<PathBuf>) = if ext == "app" && source_path.is_dir() {
            (source_path.to_path_buf(), None)
        } else if ext == "dmg" && source_path.is_file() {
            let mnt = crate::util::unique_temp_path("junimobox-dmg-mount", "");
            fs::create_dir(&mnt).map_err(|e| format!("创建临时挂载点失败: {e}"))?;
            let attach = Command::new("/usr/bin/hdiutil")
                .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
                .arg(&mnt)
                .arg(source_path)
                .status();
            match attach {
                Ok(status) if status.success() => {}
                other => {
                    let _ = fs::remove_dir(&mnt);
                    return Err(match other {
                        Err(error) => format!("挂载 DMG 失败: {error}"),
                        Ok(_) => "挂载 DMG 镜像失败，请确认文件完整".into(),
                    });
                }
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
                    let _ = Command::new("/usr/bin/hdiutil").args(["detach", "-quiet"]).arg(&mnt).status();
                    let _ = fs::remove_dir(&mnt);
                    "DMG 镜像中未找到 .app 应用包".to_string()
                })?;
            (found_app, Some(mnt))
        } else {
            return Err("请选择有效的 .dmg 安装镜像或 .app 应用包".into());
        };

        // Official DMGs currently use ad-hoc signing. This validates the
        // mounted bundle's seal, not an independent publisher identity.
        if verified.is_some() && (crate::process_ctrl::stardew_process_status() != Some(false)
            || !src_app.symlink_metadata().is_ok_and(|m| m.is_dir())
            || src_app.file_name().is_none_or(|name| name != "JunimoBOX.app")
            || !Command::new("/usr/bin/codesign").args(["--verify", "--deep", "--strict"])
                .arg(&src_app).status().is_ok_and(|s| s.success()))
        {
            if let Some(point) = &mount_point {
                let _ = Command::new("/usr/bin/hdiutil").args(["detach", "-quiet"]).arg(point).status();
                let _ = fs::remove_dir(point);
            }
            return Err("App bundle verification failed".into());
        }

        // The helper waits for the guarded app exit, then copies to a private
        // directory on the same volume before touching the installed bundle.
        let mut command = Command::new("/bin/sh");
        if let Some(lease) = lease {
            command.stdin(lease).env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin");
        }
        let spawn = command
            .args(["-c", include_str!("../scripts/apply_macos_update.sh"), "junimobox-macos-update"])
            .arg(std::process::id().to_string())
            .arg(&target_app)
            .arg(&src_app)
            .arg(mount_point.as_deref().unwrap_or_else(|| Path::new("")))
            .arg(if verified.is_some() { "automatic" } else { "manual" })
            .spawn();
        if let Err(error) = spawn {
            if let Some(point) = &mount_point {
                let _ = Command::new("/usr/bin/hdiutil").args(["detach", "-quiet"]).arg(point).status();
                let _ = fs::remove_dir(point);
            }
            return Err(format!("启动更新守护脚本失败: {error}"));
        }

        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        use std::time::Duration;

        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        const DETACHED_PROCESS: u32 = 0x0000_0008;

        let raw_exe = std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {e}"))?;
        let current_exe = strip_windows_verbatim_prefix(&raw_exe);
        let app_dir = current_exe
            .parent()
            .ok_or_else(|| "无法定位 JunimoBox.exe 所在目录".to_string())?;
        let ext = source_path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        if ext != "zip"
            && !source_path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_windows_app_executable)
        {
            return Err("请选择 Windows 更新 ZIP 或 JunimoBox.exe；Setup.exe 安装程序需单独运行。".into());
        }

        // Stage resources and the EXE on the installation volume. Backups live in a private
        // directory so startup cleanup in the new process cannot discard the old EXE early.
        let mut txn = UpdateTransaction::new(app_dir)?;
        let extract_root = txn.dir.path().join("archive");
        let new_exe_src = if ext == "exe" {
            source_path.to_path_buf()
        } else {
            fs::create_dir(&extract_root).map_err(|e| format!("创建临时解压目录失败: {e}"))?;
            let archive = match verified.as_ref() {
                Some(prepared) => prepared.file.try_clone().map_err(|e| format!("Cannot read verified archive: {e}"))?,
                None => fs::File::open(source_path).map_err(|e| format!("打开更新压缩包失败: {e}"))?,
            };
            extract_zip_safely(archive, &extract_root)?;
            let found = find_file_case_insensitive(&extract_root, "junimobox.exe")
                .ok_or_else(|| "更新压缩包中未找到 JunimoBox.exe".to_string())?;
            let package = found.parent().ok_or("无效的更新压缩包布局")?;
            let companion = package.join("Companion");
            validate_update_companion_dir(&companion)?;
            txn.stage(&companion, &app_dir.join("Companion"))?;
            let ffmpeg = package.join("FFmpeg");
            if update_path_exists(&ffmpeg)? {
                validate_update_ffmpeg_dir(&ffmpeg)?;
                txn.stage(&ffmpeg, &app_dir.join("FFmpeg"))?;
            }
            for name in ["LICENSE", "THIRD_PARTY_NOTICES.md"] {
                let src = package.join(name);
                if update_path_exists(&src)? {
                    txn.stage(&src, &app_dir.join(name))?;
                }
            }
            let bundled_theme = package.join("themes").join("minimal-shadcn");
            if update_path_exists(&bundled_theme)? {
                let target_parent = app_dir.join("themes");
                ensure_update_directory(&target_parent)?;
                txn.stage(&bundled_theme, &target_parent.join("minimal-shadcn"))?;
            }
            found
        };

        let expected_len = fs::metadata(&new_exe_src)
            .map_err(|e| format!("读取新版程序文件信息失败: {e}"))?
            .len();
        if expected_len == 0 {
            return Err("新版 JunimoBox.exe 文件大小为 0，更新包可能已损坏".into());
        }
        let staged_new = txn.stage(&new_exe_src, &current_exe)?;
        if fs::metadata(&staged_new).map(|m| m.len()).ok() != Some(expected_len) {
            return Err("暂存的新版程序大小不匹配，未更改已安装文件".into());
        }

        let move_file = |from: &Path, to: &Path| rename_with_retry(from, to, 10, Duration::from_millis(150));
        if let Some(prepared) = verified {
            return automatic::activate_checked(&prepared, &mut txn, &current_exe, &move_file);
        }
        // Manual installs may target older builds without the readiness protocol.
        if let Err(e) = txn.activate(&move_file) {
            return Err(txn.abort(format!("无法完成桌面程序与配套文件的更新: {e}"), &move_file));
        }
        if fs::metadata(&current_exe).map(|m| m.len()).ok() != Some(expected_len) {
            return Err(txn.abort("新版程序在写入后消失或被截断".into(), &move_file));
        }

        // Step 3: Spawn detached new process with retry (Defender real-time scan may hold a brief lock).
        let mut spawn_result = None;
        let mut last_err = None;
        for attempt in 0..6 {
            match Command::new(&current_exe)
                .current_dir(app_dir)
                .creation_flags(DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP)
                .spawn()
            {
                Ok(child) => {
                    spawn_result = Some(child);
                    break;
                }
                Err(e) => {
                    last_err = Some(e);
                    if attempt < 5 {
                        thread::sleep(Duration::from_millis(200));
                    }
                }
            }
        }

        let Some(mut child) = spawn_result else {
            let err_msg = last_err
                .map(|e| e.to_string())
                .unwrap_or_else(|| "未知错误".to_string());
            return Err(txn.abort(format!("启动新版 JunimoBox 失败: {err_msg}"), &move_file));
        };

        thread::sleep(Duration::from_millis(250));
        let vanished = !current_exe.is_file();
        let immediate_crash = matches!(child.try_wait(), Ok(Some(status)) if !status.success());
        if vanished || immediate_crash {
            let _ = child.kill();
            let _ = child.wait();
            return Err(txn.abort("新版程序启动后立即退出或文件被移除".into(), &move_file));
        }

        // This process may still hold the previous EXE open. Mark only successful transactions
        // for deletion on a later startup; never delete backups left by incomplete rollback.
        txn.commit();
        Ok(())
    }

    #[cfg(target_os = "linux")]
    {
        let low = source_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let is_appimage_src = low.ends_with(".appimage");
        let is_targz_src = low.ends_with(".tar.gz") || low.ends_with(".tgz");
        if !is_appimage_src && !is_targz_src {
            return Err("请选择新版 JunimoBOX 的 .AppImage 或 .tar.gz 更新包".into());
        }

        let appimage = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty());
        if appimage.is_some() && is_targz_src {
            return Err("当前为 AppImage 安装，必须使用 AppImage 更新包".into());
        }
        let target_exe = appimage.map(PathBuf::from).unwrap_or(
                std::env::current_exe().map_err(|e| format!("无法获取当前程序路径: {e}"))?,
            );
        if let Some(prepared) = verified {
            return automatic::linux::apply(&prepared, &target_exe, is_appimage_src);
        }
        let pid = std::process::id();
        // Keep the manual installer out of shared /tmp.
        let mut command = Command::new("/bin/sh");
        let script = if is_appimage_src {
            linux_image_update_script(pid, &target_exe, source_path)
        } else {
            linux_tar_update_script(pid, &target_exe, source_path)
        };
        command.args(["-c", &script, "junimobox-update"]);
        command.spawn().map_err(|e| format!("启动更新守护脚本失败: {e}"))?;

        Ok(())
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = source_path;
        Err("当前系统暂不支持自动覆盖更新".into())
    }
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn shell_quote(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\'', "'\\''");
    format!("'{s}'")
}


#[cfg(target_os = "linux")]
fn linux_image_update_script(pid: u32, target: &Path, source: &Path) -> String {
    format!(
        r#"#!/bin/sh
while kill -0 {pid} 2>/dev/null; do sleep 0.2; done
TARGET={target}
SRC={source}
TXN=
finish() {{
  trap - HUP INT TERM
  if [ -n "$TXN" ]; then rm -rf -- "$TXN"; fi
  nohup "$TARGET" </dev/null >/dev/null 2>&1 &
  exit "$1"
}}
TXN=$(mktemp -d "${{TARGET%/*}}/.junimobox-update.XXXXXX") || finish 1
trap 'finish 1' HUP INT TERM
NEXT="$TXN/next"
cp -- "$SRC" "$NEXT" || finish 1
[ -f "$TARGET" ] && [ ! -L "$TARGET" ] && [ -s "$NEXT" ] || finish 1
chmod 755 "$NEXT" && mv -T -- "$NEXT" "$TARGET" || finish 1
finish 0
"#,
        target = shell_quote(target),
        source = shell_quote(source),
    )
}

#[cfg(target_os = "linux")]
fn linux_tar_update_script(pid: u32, target: &Path, source: &Path) -> String {
    format!(
        r#"#!/bin/sh
while kill -0 {pid} 2>/dev/null; do sleep 0.2; done
TARGET={target}
SRC={source}
APP_DIR=${{TARGET%/*}}
TXN=
PREPARED=0
HAS_FFMPEG=0
RECOVERY_FAILED=0

finish() {{
  if [ -x "$TARGET" ]; then nohup "$TARGET" </dev/null >/dev/null 2>&1 & fi
}}
fail() {{
  trap - HUP INT TERM
  if [ -n "$TXN" ]; then
    if [ "$PREPARED" = 1 ]; then
      # The paths themselves record rename completion even when a signal
      # interrupts the shell immediately after a filesystem operation.
      if [ ! -f "$TXN/next-bin" ] && [ -e "$TARGET" ] && ! mv -T -- "$TARGET" "$TXN/rejected-bin"; then
        RECOVERY_FAILED=1
      fi
      if [ -f "$TXN/previous-bin" ] && ! mv -T -- "$TXN/previous-bin" "$TARGET"; then
        RECOVERY_FAILED=1
      fi
      if [ ! -d "$TXN/next-companion" ] && [ -e "$APP_DIR/Companion" ] && ! mv -T -- "$APP_DIR/Companion" "$TXN/rejected-companion"; then
        RECOVERY_FAILED=1
      fi
      if [ -d "$TXN/previous-companion" ] && ! mv -T -- "$TXN/previous-companion" "$APP_DIR/Companion"; then
        RECOVERY_FAILED=1
      fi
      if [ "$HAS_FFMPEG" = 1 ]; then
        if [ ! -d "$TXN/next-ffmpeg" ] && [ -e "$APP_DIR/FFmpeg" ] && ! mv -T -- "$APP_DIR/FFmpeg" "$TXN/rejected-ffmpeg"; then
          RECOVERY_FAILED=1
        fi
        if [ -d "$TXN/previous-ffmpeg" ] && ! mv -T -- "$TXN/previous-ffmpeg" "$APP_DIR/FFmpeg"; then
          RECOVERY_FAILED=1
        fi
      fi
    fi
    if [ "$RECOVERY_FAILED" = 0 ]; then
      rm -rf -- "$TXN"
    else
      printf 'JunimoBOX rollback incomplete; recovery files in %s\n' "$TXN" >&2
    fi
  fi
  # Never relaunch a mixed version if a backup could not be restored.
  if [ "$RECOVERY_FAILED" = 0 ]; then finish; fi
  exit 1
}}
trap fail HUP INT TERM
TXN=$(mktemp -d "$APP_DIR/.junimobox-update.XXXXXX") || fail
mkdir -- "$TXN/archive" || fail
tar --no-same-owner --no-same-permissions -xzf "$SRC" -C "$TXN/archive" || fail
BAD_PATHS=$(find "$TXN/archive" ! -type f ! -type d -print) || fail
[ -z "$BAD_PATHS" ] || fail
BIN_PATH=$(find "$TXN/archive" -maxdepth 3 -type f \( -name "JunimoBOX" -o -name "junimobox" \) -print) || fail
[ -n "$BIN_PATH" ] && [ -f "$BIN_PATH" ] && [ -s "$BIN_PATH" ] || fail
COMPANION="${{BIN_PATH%/*}}/Companion"
[ -s "$COMPANION/JunimoBox.Companion.dll" ] && [ -s "$COMPANION/manifest.json" ] || fail
cp -R -- "$COMPANION" "$TXN/next-companion" || fail
FFMPEG="${{BIN_PATH%/*}}/FFmpeg"
if [ -e "$FFMPEG" ]; then
  [ -d "$FFMPEG" ] && [ -x "$FFMPEG/ffmpeg" ] && [ -s "$FFMPEG/ffmpeg" ] && [ -s "$FFMPEG/NOTICE.txt" ] || fail
  if [ -e "$APP_DIR/FFmpeg" ] || [ -L "$APP_DIR/FFmpeg" ]; then
    [ -d "$APP_DIR/FFmpeg" ] && [ ! -L "$APP_DIR/FFmpeg" ] || fail
  fi
  cp -R -- "$FFMPEG" "$TXN/next-ffmpeg" || fail
  HAS_FFMPEG=1
fi
cp -- "$BIN_PATH" "$TXN/next-bin" && chmod +x "$TXN/next-bin" || fail
[ -f "$TARGET" ] && [ ! -L "$TARGET" ] || fail
if [ -e "$APP_DIR/Companion" ] || [ -L "$APP_DIR/Companion" ]; then
  [ -d "$APP_DIR/Companion" ] && [ ! -L "$APP_DIR/Companion" ] || fail
fi
# Copy before PREPARED so a failed copy is never eligible for rollback.
# Keep the original executable in place until the atomic replacement.
cp -p -- "$TARGET" "$TXN/previous-bin" || fail
PREPARED=1
if [ -d "$APP_DIR/Companion" ]; then
  mv -T -- "$APP_DIR/Companion" "$TXN/previous-companion" || fail
fi
mv -T -- "$TXN/next-companion" "$APP_DIR/Companion" || fail
if [ "$HAS_FFMPEG" = 1 ]; then
  if [ -d "$APP_DIR/FFmpeg" ]; then
    mv -T -- "$APP_DIR/FFmpeg" "$TXN/previous-ffmpeg" || fail
  fi
  mv -T -- "$TXN/next-ffmpeg" "$APP_DIR/FFmpeg" || fail
fi
mv -T -- "$TXN/next-bin" "$TARGET" || fail
[ -x "$TARGET" ] && [ -s "$APP_DIR/Companion/JunimoBox.Companion.dll" ] || fail
trap - HUP INT TERM
rm -rf -- "$TXN"
finish
"#,
        pid = pid,
        target = shell_quote(target),
        source = shell_quote(source),
    )
}


/// Removes previous `.exe.old`, `.old.<pid>.exe`, and `.new.<pid>.exe` leftovers from
/// in-place Windows self-updates.
pub fn cleanup_old_exe_backup() {
    #[cfg(target_os = "windows")]
    {
        if let Ok(raw) = std::env::current_exe() {
            let cur = strip_windows_verbatim_prefix(&raw);
            let legacy_old = cur.with_extension("exe.old");
            if legacy_old.is_file() {
                let _ = fs::remove_file(&legacy_old);
            }
            if let (Some(dir), Some(stem)) = (
                cur.parent(),
                cur.file_stem().and_then(|s| s.to_str()),
            ) {
                let old_prefix = format!("{}.old.", stem.to_ascii_lowercase());
                let new_prefix = format!("{}.new.", stem.to_ascii_lowercase());
                if let Ok(rd) = fs::read_dir(dir) {
                    for ent in rd.flatten() {
                        let path = ent.path();
                        if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                            if name.starts_with(UPDATE_TXN_PREFIX)
                                && fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir() && !crate::util::is_symlink_or_reparse_point(&m))
                                && fs::read(path.join("committed")).is_ok_and(|value| value == b"JunimoBOX update committed")
                            {
                                let _ = fs::remove_dir_all(&path);
                                continue;
                            }
                        }
                        if !path.is_file() || path == cur {
                            continue;
                        }
                        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                            let low = name.to_ascii_lowercase();
                            if (low.starts_with(&old_prefix) || low.starts_with(&new_prefix))
                                && low.ends_with(".exe")
                            {
                                let _ = fs::remove_file(&path);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(any(target_os = "windows", test))]
fn strip_windows_verbatim_prefix(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        if !rest.is_empty() {
            return PathBuf::from(format!(r"\\{rest}"));
        }
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        if !rest.is_empty() {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

#[cfg(test)]
fn windows_update_stage_paths(current_exe: &Path, pid: u32) -> (PathBuf, PathBuf) {
    let parent = current_exe.parent().unwrap_or_else(|| Path::new("."));
    let stem = current_exe
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("JunimoBox");
    (
        parent.join(format!("{stem}.new.{pid}.exe")),
        parent.join(format!("{stem}.old.{pid}.exe")),
    )
}

#[cfg(any(target_os = "windows", target_os = "linux", test))]
fn copy_and_sync_file(src: &Path, dst: &Path) -> Result<(), String> {
    let mut reader = fs::File::open(src).map_err(|e| format!("打开源文件失败: {e}"))?;
    let mut writer = fs::OpenOptions::new().write(true).create_new(true).open(dst).map_err(|e| format!("创建目标文件失败: {e}"))?;
    std::io::copy(&mut reader, &mut writer).map_err(|e| format!("复制文件失败: {e}"))?;
    writer.sync_all().map_err(|e| format!("刷新磁盘缓存失败: {e}"))?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn rename_with_retry(
    from: &Path,
    to: &Path,
    attempts: usize,
    delay: std::time::Duration,
) -> Result<(), String> {
    let mut last_err = None;
    for i in 0..attempts.max(1) {
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                last_err = Some(e);
                if i + 1 < attempts {
                    thread::sleep(delay);
                }
            }
        }
    }
    Err(last_err
        .map(|e| e.to_string())
        .unwrap_or_else(|| "重命名失败".to_string()))
}

#[cfg(target_os = "windows")]
fn extract_zip_safely(file: fs::File, dst_dir: &Path) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("解析更新压缩包失败: {e}"))?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).map_err(|e| format!("读取压缩条目失败: {e}"))?;
        let Some(rel) = entry.enclosed_name().map(|p| p.to_path_buf()) else {
            return Err("更新压缩包包含不安全的路径".into());
        };
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err("更新压缩包不允许包含符号链接".into());
        }
        let out_path = dst_dir.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| format!("创建更新目录失败: {e}"))?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("创建更新目录失败: {e}"))?;
            }
            let mut out_file = fs::OpenOptions::new().write(true).create_new(true).open(&out_path)
                .map_err(|e| format!("写出更新文件失败: {e}"))?;
            std::io::copy(&mut entry, &mut out_file)
                .map_err(|e| format!("解压更新文件失败: {e}"))?;
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn find_file_case_insensitive(dir: &Path, target_lower: &str) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    for ent in rd.flatten() {
        let path = ent.path();
        if path.is_dir() {
            if let Some(found) = find_file_case_insensitive(&path, target_lower) {
                return Some(found);
            }
        } else if path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case(target_lower))
        {
            return Some(path);
        }
    }
    None
}

#[cfg(any(target_os = "windows", target_os = "linux", test))]
const UPDATE_TXN_PREFIX: &str = ".junimobox-update-";

#[cfg(any(target_os = "windows", target_os = "linux", test))]
struct UpdateSwap {
    staged: PathBuf,
    target: PathBuf,
    backup: PathBuf,
    rejected: PathBuf,
    original_saved: bool,
    installed: bool,
}

#[cfg(any(target_os = "windows", target_os = "linux", test))]
struct UpdateTransaction {
    dir: crate::util::TempPathGuard,
    entries: Vec<UpdateSwap>,
    #[cfg(target_os = "linux")]
    exchange: bool,
}

#[cfg(any(target_os = "windows", target_os = "linux", test))]
impl UpdateTransaction {
    fn new(parent: &Path) -> Result<Self, String> {
        let name = format!("{UPDATE_TXN_PREFIX}{}-{}-{}", std::process::id(), crate::util::now_unix_secs(), crate::util::next_unique_seq());
        let dir = parent.join(name);
        #[cfg(unix)]
        let create = {
            use std::os::unix::fs::DirBuilderExt;
            fs::DirBuilder::new().mode(0o700).create(&dir)
        };
        #[cfg(not(unix))]
        let create = fs::create_dir(&dir);
        create.map_err(|e| format!("创建更新事务目录失败: {e}"))?;
        Ok(Self {
            dir: crate::util::TempPathGuard::new(dir),
            entries: Vec::new(),
            #[cfg(target_os = "linux")]
            exchange: false,
        })
    }

    fn stage(&mut self, source: &Path, target: &Path) -> Result<PathBuf, String> {
        if self.entries.iter().any(|e| e.target == target) {
            return Err(format!("重复的更新目标: {}", target.display()));
        }
        let n = self.entries.len();
        let staged = self.dir.path().join(format!("next-{n}"));
        copy_update_entry(source, &staged)?;
        self.entries.push(UpdateSwap {
            staged: staged.clone(),
            target: target.to_path_buf(),
            backup: self.dir.path().join(format!("previous-{n}")),
            rejected: self.dir.path().join(format!("rejected-{n}")),
            original_saved: false,
            installed: false,
        });
        Ok(staged)
    }

    fn activate(&mut self, mv: &impl Fn(&Path, &Path) -> Result<(), String>) -> Result<(), String> {
        for e in &mut self.entries {
            match fs::symlink_metadata(&e.target) {
                Ok(meta) => {
                    let staged = fs::symlink_metadata(&e.staged).map_err(|e| e.to_string())?;
                    if crate::util::is_symlink_or_reparse_point(&meta)
                        || (!meta.is_file() && !meta.is_dir())
                        || meta.is_dir() != staged.is_dir()
                    {
                        return Err(format!("更新目标的类型不安全: {}", e.target.display()));
                    }
                    #[cfg(target_os = "linux")]
                    if self.exchange {
                        mv(&e.staged, &e.backup)?;
                        automatic::linux::exchange(&e.backup, &e.target)?;
                        e.original_saved = true;
                        e.installed = true;
                        continue;
                    }
                    mv(&e.target, &e.backup)?;
                    e.original_saved = true;
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(error.to_string()),
            }
            mv(&e.staged, &e.target)?;
            e.installed = true;
        }
        Ok(())
    }

    fn abort(&mut self, cause: String, mv: &impl Fn(&Path, &Path) -> Result<(), String>) -> String {
        let mut errors = Vec::new();
        for e in self.entries.iter_mut().rev() {
            #[cfg(target_os = "linux")]
            if self.exchange && e.installed && e.original_saved && e.target.symlink_metadata().is_ok() {
                match automatic::linux::exchange(&e.backup, &e.target) {
                    Ok(()) => {
                        e.original_saved = false;
                        e.installed = false;
                    }
                    Err(err) => errors.push(format!("{}: {err}", e.target.display())),
                }
                continue;
            }
            if e.installed {
                let result = update_path_exists(&e.target)
                    .and_then(|present| if present { mv(&e.target, &e.rejected) } else { Ok(()) });
                if let Err(err) = result {
                    errors.push(format!("{}: {err}", e.target.display()));
                    continue;
                }
                e.installed = false;
            }
            if e.original_saved {
                if let Err(err) = mv(&e.backup, &e.target) {
                    errors.push(format!("{}: {err}", e.target.display()));
                    continue;
                }
                e.original_saved = false;
            }
        }
        if errors.is_empty() {
            format!("{cause}；旧版本文件已保留或恢复。")
        } else {
            let recovery = self.dir.path().display().to_string();
            self.dir.disarm();
            format!("{cause}；回滚未完成，恢复文件保留在 {recovery}：{}", errors.join("；"))
        }
    }

    #[cfg(target_os = "windows")]
    fn commit(&mut self) {
        self.dir.disarm();
        let _ = fs::write(self.dir.path().join("committed"), b"JunimoBOX update committed");
    }
}

#[cfg(any(target_os = "windows", target_os = "linux", test))]
fn update_path_exists(path: &Path) -> Result<bool, String> {
    match fs::symlink_metadata(path) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("无法检查 {}: {e}", path.display())),
    }
}

#[cfg(target_os = "windows")]
fn ensure_update_directory(path: &Path) -> Result<(), String> {
    if !update_path_exists(path)? {
        fs::create_dir(path).map_err(|e| format!("创建更新目录失败: {e}"))?;
    }
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_dir() || crate::util::is_symlink_or_reparse_point(&meta) {
        return Err(format!("更新目录的类型不安全: {}", path.display()));
    }
    Ok(())
}

#[cfg(any(target_os = "windows", target_os = "linux"))]
fn validate_update_companion_dir(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|_| "更新包缺少伴生模组目录".to_string())?;
    if !meta.is_dir() || crate::util::is_symlink_or_reparse_point(&meta) {
        return Err("更新包中的伴生模组目录无效".into());
    }
    for file in ["JunimoBox.Companion.dll", "manifest.json"] {
        let meta = fs::symlink_metadata(path.join(file)).map_err(|_| format!("更新包缺少伴生模组文件 {file}"))?;
        if !meta.is_file() || meta.len() == 0 || crate::util::is_symlink_or_reparse_point(&meta) {
            return Err(format!("更新包中的伴生模组文件无效: {file}"));
        }
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn validate_update_ffmpeg_dir(path: &Path) -> Result<(), String> {
    if !fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_dir()) {
        return Err("更新包的 FFmpeg 目录无效".into());
    }
    for name in ["ffmpeg.exe", "NOTICE.txt"] {
        if !fs::symlink_metadata(path.join(name))
            .is_ok_and(|meta| meta.file_type().is_file() && meta.len() != 0)
        {
            return Err(format!("更新包缺少 FFmpeg 文件：{name}"));
        }
    }
    Ok(())
}

#[cfg(any(target_os = "windows", target_os = "linux", test))]
fn copy_update_entry(src: &Path, dst: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(src).map_err(|e| e.to_string())?;
    if crate::util::is_symlink_or_reparse_point(&meta) {
        return Err(format!("不允许更新中的符号链接：{}", src.display()));
    }
    if meta.is_dir() {
        fs::create_dir(dst).map_err(|e| e.to_string())?;
        for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            copy_update_entry(&entry.path(), &dst.join(entry.file_name()))?;
        }
        Ok(())
    } else if meta.is_file() {
        copy_and_sync_file(src, dst)
    } else {
        Err(format!("无效的更新资源类型：{}", src.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(tag: &str, prerelease: bool) -> GhRelease {
        let assets = [
            "JunimoBOX-universal.dmg",
            "JunimoBox-Windows-x64.zip",
            "JunimoBOX-Linux-x86_64.tar.gz",
            "JunimoBOX-Linux-aarch64.tar.gz",
        ].map(|name| serde_json::json!({
            "name":name,
            "browser_download_url": format!("https://github.com/{GITHUB_REPO}/releases/download/{tag}/{name}"),
            "size":123,
            "digest":"sha256:ABCD",
        }));
        serde_json::from_value(serde_json::json!({
            "tag_name":tag, "prerelease":prerelease, "assets":assets,
        })).unwrap()
    }

    #[test]
    fn windows_updater_does_not_pick_installers_or_foreign_architectures() {
        let asset = |name: &str| -> GhAsset {
            serde_json::from_value(serde_json::json!({
                "name": name,
                "browser_download_url": format!("https://github.com/{GITHUB_REPO}/releases/download/v9.0.0/{name}"),
                "size": 42,
                "digest": null,
            })).unwrap()
        };
        let setup = "JunimoBOX-Setup.exe";
        assert!(select_windows_update_asset(&[
            asset(setup), asset("JunimoBOX-Windows-arm64.zip"), asset("Package.exe"),
        ]).is_none());
        assert_eq!(
            select_windows_update_asset(&[asset(setup), asset("JunimoBox.exe")]).unwrap().name,
            "JunimoBox.exe"
        );
        assert_eq!(
            select_windows_update_asset(&[
                asset(setup), asset("JunimoBox.exe"), asset("JunimoBox-Windows-x64.zip"),
            ]).unwrap().name,
            "JunimoBox-Windows-x64.zip"
        );
    }

    fn check(channel: UpdateChannel, current: &str, list: Vec<GhRelease>) -> UpdateCheckEvent {
        let mut page = Some(list);
        check_releases(channel, current, |_| Ok(page.take().unwrap()))
    }

    #[test]
    fn update_channels_are_isolated_even_when_github_flags_disagree() {
        use UpdateChannel::*;
        for (tag, flag, actual) in [
            ("v5.0.0", false, Stable),
            ("5.0.0", true, Preview),
            ("v5.0.0-preview.1", false, Preview),
            ("v5.0.0-rc.3", true, Preview),
            ("v5.0.0-alpha", true, Preview),
            ("v5.0.0-beta.2", true, Preview),
            ("v5.0.0-nightly.20261213.2", false, Nightly),
            ("v5.0.0-nightly", true, Nightly),
        ] {
            for requested in [Stable, Preview, Nightly] {
                let event = check(requested, "4.3.2", vec![fixture(tag, flag)]);
                if requested == actual || (requested == Preview && actual == Stable) {
                    let UpdateCheckEvent::UpdateAvailable(rel) = event else { panic!("{tag} {requested:?}") };
                    assert_eq!(rel.requested_channel, requested);
                    assert_eq!(rel.channel, actual);
                    assert_eq!(rel.version, tag.trim_start_matches('v'));
                    assert_eq!(rel.asset_sha256.as_deref(), Some("abcd"));
                } else {
                    assert!(matches!(event, UpdateCheckEvent::NoCompatibleRelease { channel } if channel == requested));
                }
            }
        }
    }

    #[test]
    fn update_channels_refuse_ambiguous_tags_repeats_and_downgrades() {
        for bad in [
            "vv9.1.0", "v9.0", "9.0.0.1", "v9.01.0", "9.0.0-dev.5", "9.0.0-nightlyish",
            "9.0.0-rc.nightly", "v9.0.0-nightly.01", "v9.0.0+nightly.2", "v9.0.0-rc.1 ",
        ] {
            assert!(classify_release(bad, false).is_none(), "{bad}");
            assert!(classify_release(bad, true).is_none(), "{bad}");
        }
        assert!(!is_remote_release_newer("4.3.1", "v4.3.1", true));
        assert!(!is_remote_release_newer("4.3.1-preview.1", "v4.3.1", true));
        assert!(!is_remote_release_newer("4.3.1", "v4.3.1-nightly.99", false));
        assert!(!is_remote_release_newer("4.3.1-beta.7", "v4.3.1-nightly.99", true));
        assert!(!is_remote_release_newer("4.3.1-nightly.3", "v4.3.1-rc.5", true));
        assert!(is_remote_release_newer("4.3.1-nightly.3", "v4.3.1", false));
        assert!(is_remote_release_newer("4.3.1-nightly.9", "v4.3.1-nightly.10", true));
        assert!(is_remote_release_newer("4.3.1", "v4.3.2", true));
        assert!(matches!(check(UpdateChannel::Nightly, "4.3.1-nightly.9",
            vec![fixture("v4.3.1-nightly.9", true)]), UpdateCheckEvent::UpToDate { .. }));
    }

    #[test]
    fn update_selection_ranks_compatible_releases_instead_of_using_api_order() {
        use UpdateChannel::*;
        let mut draft = fixture("v8.0.0", false);
        draft.draft = true;
        let mut missing = fixture("v7.0.0", false);
        missing.assets.clear();
        let mut wrong = fixture("v6.0.0", false);
        for asset in &mut wrong.assets { asset.name = "Sources.txt".into(); }
        let list = vec![draft, missing, wrong, fixture("v5.0.0-nightly.12", true),
            fixture("v4.4.0-preview.2", true), fixture("v4.4.0-preview.10", true),
            fixture("v4.4.0", true), fixture("v4.3.4", false)];
        let UpdateCheckEvent::UpdateAvailable(rel) = check(Preview, "4.3.2", list) else { panic!() };
        assert_eq!(rel.version, "4.4.0-preview.10");
        assert!(matches!(check(Nightly, "4.3.2", vec![]),
            UpdateCheckEvent::NoCompatibleRelease { channel: Nightly }));
        let mut no_package = fixture("v4.4.0-nightly.1", true);
        no_package.assets.clear();
        assert!(matches!(check(Nightly, "4.3.2", vec![no_package]),
            UpdateCheckEvent::NoCompatibleRelease { channel: Nightly }));
    }

    #[test]
    fn stable_search_can_pass_a_full_page_of_nightlies_and_is_bounded() {
        let event = check_releases(UpdateChannel::Stable, "4.3.2", |page| match page {
            1 => Ok((0..RELEASES_PER_PAGE).map(|_| fixture("v5.0.0-nightly.1", true)).collect()),
            2 => Ok(vec![fixture("v4.3.3", false)]),
            _ => panic!("unexpected fetch after last page"),
        });
        assert!(matches!(event, UpdateCheckEvent::UpdateAvailable(rel) if rel.version == "4.3.3"));
        let mut last = 0;
        let event = check_releases(UpdateChannel::Nightly, "4.3.2", |page| {
            last = page;
            Ok((0..RELEASES_PER_PAGE).map(|_| fixture("v5.0.0", false)).collect())
        });
        assert_eq!(last, MAX_RELEASE_PAGES);
        assert!(matches!(event, UpdateCheckEvent::NoCompatibleRelease { .. }));
        assert!(matches!(check_releases(UpdateChannel::Stable, "4.3.2", |_| Err("offline".into())),
            UpdateCheckEvent::CheckFailed { channel: UpdateChannel::Stable, .. }));
    }

    #[test]
    fn timeout_after_a_partial_release_listing_is_still_a_failure() {
        let result = check_releases(UpdateChannel::Stable, "4.3.2", |page| match page {
            1 => Ok((0..RELEASES_PER_PAGE).map(|_| fixture("v4.3.2", false)).collect()),
            2 => Err(Failure::Timeout),
            _ => panic!("fetch continued after timeout"),
        });
        assert!(matches!(result, UpdateCheckEvent::CheckFailed {
            channel: UpdateChannel::Stable, error: Failure::Timeout
        }));
    }

    #[test]
    fn download_rejects_stale_origin_even_for_an_otherwise_allowed_release() {
        use UpdateChannel::*;
        let UpdateCheckEvent::UpdateAvailable(mut release) =
            check(Preview, "4.3.2", vec![fixture("v999.0.0", false)]) else { panic!() };
        assert!(release.is_eligible_for(Preview));
        assert!(!release.is_eligible_for(Stable));
        assert!(!release.is_eligible_for(Nightly));
        let rejected = spawn_download_release_asset(release.clone(), Stable);
        assert!(matches!(rejected.recv_timeout(std::time::Duration::from_secs(2)),
            Ok(UpdateCheckEvent::NoCompatibleRelease { channel: Stable })));
        release.version = "999.0.0-nightly.2".into();
        assert!(!release.is_eligible_for(Preview));
    }

    #[test]
    fn compares_stable_and_preview_versions() {
        assert!(is_remote_release_newer("4.1.0", "v4.1.1", false));
        assert!(is_remote_release_newer("4.1.0", "v4.2.0-preview.1", true));
        assert!(is_remote_release_newer("4.2.0-preview.1", "v4.2.0-preview.2", true));
        assert!(is_remote_release_newer("4.2.0-preview.2", "v4.2.0", false));
        assert!(!is_remote_release_newer("4.1.0", "v4.1.0", false));
        assert!(!is_remote_release_newer("4.2.0", "v4.1.9", false));
        assert!(is_remote_release_newer("4.2.0-preview.9", "v4.2.0-preview.10", true));
        assert!(!is_remote_release_newer("4.2.0-preview.10", "v4.2.0-preview.9", true));
        assert!(!is_remote_release_newer("4.2.0", "v4.2.0-preview.1", true));
    }

    #[test]
    fn strips_windows_verbatim_prefixes_and_builds_unique_stage_paths() {
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\C:\Users\Test\JunimoBox.exe")),
            PathBuf::from(r"C:\Users\Test\JunimoBox.exe")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"\\?\UNC\server\share\JunimoBox.exe")),
            PathBuf::from(r"\\server\share\JunimoBox.exe")
        );
        assert_eq!(
            strip_windows_verbatim_prefix(Path::new(r"C:\Apps\JunimoBox.exe")),
            PathBuf::from(r"C:\Apps\JunimoBox.exe")
        );

        let (staged_new, old_backup) =
            windows_update_stage_paths(Path::new("/apps/JunimoBox.exe"), 4242);
        assert_eq!(staged_new, PathBuf::from("/apps/JunimoBox.new.4242.exe"));
        assert_eq!(old_backup, PathBuf::from("/apps/JunimoBox.old.4242.exe"));
    }
    fn make_update_fixture() -> (crate::util::TempPathGuard, PathBuf, PathBuf) {
        let path = crate::util::unique_temp_path("junimo-updater-test", "");
        fs::create_dir(&path).unwrap();
        let original = path.join("original");
        let package = path.join("package");
        for (root, marker) in [(&original, "old"), (&package, "new")] {
            fs::create_dir_all(root.join("Companion")).unwrap();
            fs::write(root.join("JunimoBox.exe"), format!("{marker}-exe")).unwrap();
            fs::write(root.join("Companion/JunimoBox.Companion.dll"), format!("{marker}-dll")).unwrap();
            fs::write(root.join("Companion/manifest.json"), format!("{marker}-manifest")).unwrap();
        }
        fs::write(original.join("custom-user-file"), "keep").unwrap();
        (crate::util::TempPathGuard::new(path), original, package)
    }

    fn assert_update_pair(root: &Path, marker: &str) {
        assert_eq!(fs::read_to_string(root.join("JunimoBox.exe")).unwrap(), format!("{marker}-exe"));
        assert_eq!(fs::read_to_string(root.join("Companion/JunimoBox.Companion.dll")).unwrap(), format!("{marker}-dll"));
        assert_eq!(fs::read_to_string(root.join("Companion/manifest.json")).unwrap(), format!("{marker}-manifest"));
        assert_eq!(fs::read_to_string(root.join("custom-user-file")).unwrap(), "keep");
    }

    #[test]
    fn windows_update_stages_pair_and_rolls_back_both_variants_of_failure() {
        for fail_in_move in 1..=4 {
            let (_root, installed, source) = make_update_fixture();
            let mut txn = UpdateTransaction::new(&installed).unwrap();
            txn.stage(&source.join("Companion"), &installed.join("Companion")).unwrap();
            txn.stage(&source.join("JunimoBox.exe"), &installed.join("JunimoBox.exe")).unwrap();
            assert_update_pair(&installed, "old");
            let moves = std::cell::Cell::new(0);
            let mv = |from: &Path, to: &Path| {
                let n = moves.get() + 1;
                moves.set(n);
                if n == fail_in_move {
                    Err("injected update rename failure".into())
                } else {
                    fs::rename(from, to).map_err(|e| e.to_string())
                }
            };
            let failure = txn.activate(&mv).unwrap_err();
            let status = txn.abort(failure, &mv);
            assert!(status.contains("旧版本文件已保留或恢复"), "{status}");
            assert_update_pair(&installed, "old");
        }
        let (_root, installed, source) = make_update_fixture();
        let mut txn = UpdateTransaction::new(&installed).unwrap();
        txn.stage(&source.join("Companion"), &installed.join("Companion")).unwrap();
        txn.stage(&source.join("JunimoBox.exe"), &installed.join("JunimoBox.exe")).unwrap();
        let mv = |from: &Path, to: &Path| fs::rename(from, to).map_err(|e| e.to_string());
        txn.activate(&mv).unwrap();
        assert_update_pair(&installed, "new");
        // Exercise the same recovery path as a failed child start or quarantine.
        fs::remove_file(installed.join("JunimoBox.exe")).unwrap();
        let status = txn.abort("injected process start failure".into(), &mv);
        assert!(status.contains("旧版本文件已保留或恢复"), "{status}");
        assert_update_pair(&installed, "old");
    }

    #[test]
    fn windows_update_keeps_backups_if_rollback_cannot_restore() {
        let (_root, installed, source) = make_update_fixture();
        let mut txn = UpdateTransaction::new(&installed).unwrap();
        txn.stage(&source.join("Companion"), &installed.join("Companion")).unwrap();
        txn.stage(&source.join("JunimoBox.exe"), &installed.join("JunimoBox.exe")).unwrap();
        let mv = |from: &Path, to: &Path| fs::rename(from, to).map_err(|e| e.to_string());
        txn.activate(&mv).unwrap();
        let mv_with_failure = |from: &Path, to: &Path| {
            if from.file_name().unwrap() == "previous-1" {
                Err("injected restoration failure".into())
            } else {
                mv(from, to)
            }
        };
        let status = txn.abort("injected crash".into(), &mv_with_failure);
        assert!(status.contains("回滚未完成"), "{status}");
        let saved = txn.dir.path().join("previous-1");
        drop(txn);
        assert_eq!(fs::read_to_string(saved).unwrap(), "old-exe");
        assert_eq!(fs::read_to_string(installed.join("Companion/JunimoBox.Companion.dll")).unwrap(), "old-dll");
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn actual_linux_tar_script_switches_companion_or_restores_old_pair() {
        use std::os::unix::fs::PermissionsExt;

        for injected in ["none", "move", "signal"] {
            let (root, installed, source) = make_update_fixture();
            let new_bin = source.join("JunimoBOX");
            let old_bin = installed.join("JunimoBOX");
            for (target, marker) in [(&old_bin, "old"), (&new_bin, "new")] {
                fs::write(target, format!("#!/bin/sh\n# {marker}-bin\nexit 0\n")).unwrap();
                fs::set_permissions(target, fs::Permissions::from_mode(0o755)).unwrap();
                let ffmpeg_dir = target.parent().unwrap().join("FFmpeg");
                fs::create_dir(&ffmpeg_dir).unwrap();
                let ffmpeg_bin = ffmpeg_dir.join("ffmpeg");
                fs::write(&ffmpeg_bin, format!("{marker}-ffmpeg")).unwrap();
                fs::set_permissions(ffmpeg_bin, fs::Permissions::from_mode(0o755)).unwrap();
                fs::write(ffmpeg_dir.join("NOTICE.txt"), "fixture").unwrap();
            }
            let archive = root.path().join("update.tar.gz");
            assert!(Command::new("tar").arg("-czf").arg(&archive).arg("-C").arg(&source).arg(".").status().unwrap().success());
            let script = root.path().join("apply.sh");
            fs::write(&script, linux_tar_update_script(u32::MAX, &old_bin, &archive)).unwrap();
            let mut executor = Command::new("sh");
            executor.arg(&script);
            if injected != "none" {
                let fake_tools = root.path().join("fake tools");
                fs::create_dir(&fake_tools).unwrap();
                let fake_move = fake_tools.join("mv");
                let original_path = std::env::var_os("PATH").unwrap();
                let original_mv = std::env::split_paths(&original_path)
                    .map(|p| p.join("mv")).find(|p| p.is_file()).unwrap();
                let move_command = shell_quote(&original_mv);
                let fault = if injected == "signal" {
                    format!("case \"$3\" in */next-bin) {move_command} \"$@\" || exit $?; kill -TERM \"$PPID\"; exit 0;; esac")
                } else {
                    "case \"$3\" in */next-bin) exit 9;; esac".into()
                };
                fs::write(&fake_move, format!("#!/bin/sh\n{fault}\nexec {move_command} \"$@\"\n")).unwrap();
                fs::set_permissions(&fake_move, fs::Permissions::from_mode(0o755)).unwrap();
                executor.env("PATH", std::env::join_paths(std::iter::once(fake_tools).chain(std::env::split_paths(&original_path))).unwrap());
            }
            assert_eq!(executor.status().unwrap().success(), injected == "none");
            let expected = if injected == "none" { "new" } else { "old" };
            assert!(fs::read_to_string(&old_bin).unwrap().contains(&format!("{expected}-bin")));
            assert_eq!(fs::read_to_string(installed.join("Companion/JunimoBox.Companion.dll")).unwrap(), format!("{expected}-dll"));
            assert_eq!(fs::read_to_string(installed.join("Companion/manifest.json")).unwrap(), format!("{expected}-manifest"));
            assert_eq!(fs::read_to_string(installed.join("FFmpeg/ffmpeg")).unwrap(), format!("{expected}-ffmpeg"));
            assert_eq!(fs::read_to_string(installed.join("custom-user-file")).unwrap(), "keep");
            assert!(!fs::read_dir(&installed).unwrap().flatten().any(|entry| entry.file_name().to_string_lossy().starts_with(".junimobox-update.")));
        }
    }
}
