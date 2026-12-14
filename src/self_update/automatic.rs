//! Opt-in application updates. A background job can only publish a receipt;
//! only a subsequent clean start, before the app owns any work, can consume it.
//! The receipt is an opaque fingerprint, never a path, command or trust root.
use super::{ReleaseInfo, UpdateChannel, UpdateCheckEvent, GITHUB_REPO};
use crate::config::{atomic_write_private, AppConfig};
use crate::util::is_symlink_or_reparse_point;
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, Write},
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

#[cfg(any(windows, target_os = "linux", test))]
mod handoff;
#[cfg(any(windows, target_os = "linux", test))]
mod recovery;
#[cfg(any(windows, target_os = "linux"))]
pub(crate) use handoff::acknowledge_frame;
#[cfg(windows)]
pub(super) use handoff::activate_checked;
#[cfg(target_os = "linux")]
pub(super) mod linux;

pub(super) struct Prepared<'a> {
    pub(super) file: File,
    pub(super) gate: &'a File,
    #[cfg(any(windows, target_os = "linux", test))]
    store: &'a Store,
    #[cfg(any(windows, target_os = "linux", test))]
    release: &'a ReleaseInfo,
    #[cfg(any(windows, target_os = "linux", test))]
    blocked: &'a std::cell::Cell<bool>,
}

const LIMIT: u64 = 512 * 1024 * 1024;
const QUEUED: &str = "pending";
const TRIED: &str = "attempted";
const CONSENT: &str = "enabled.json";
const PART: &str = "download.part";

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Consent {
    channel: UpdateChannel,
    // A quick disable/re-enable must invalidate an older download, even on A → B → A.
    generation: [u8; 16],
}

#[derive(Clone)]
struct Store {
    dir: PathBuf,
    target: PathBuf,
    anchor: std::sync::Arc<same_file::Handle>,
    package: &'static str,
}

fn sha256(bytes: &[u8]) -> String {
    hex(digest::digest(&digest::SHA256, bytes))
}

fn hex(hash: digest::Digest) -> String {
    hash.as_ref().iter().map(|b| format!("{b:02x}")).collect()
}

fn private_directory(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    let result = {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(dir)
    };
    #[cfg(not(unix))]
    let result = fs::create_dir(dir);
    if let Err(e) = result {
        if e.kind() != io::ErrorKind::AlreadyExists {
            return Err(e);
        }
    }
    validate_directory(dir)
}

fn validate_directory(dir: &Path) -> io::Result<()> {
    let meta = dir.symlink_metadata()?;
    if !meta.is_dir() || is_symlink_or_reparse_point(&meta) {
        return Err(io::Error::other("unsafe update directory"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: geteuid has no arguments or memory preconditions.
        if meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o077 != 0 {
            return Err(io::Error::other("update directory must be private"));
        }
    }
    Ok(())
}

fn plain_file(path: &Path) -> bool {
    path.symlink_metadata()
        .is_ok_and(|m| m.is_file() && !is_symlink_or_reparse_point(&m))
}

// A TAR install can be spread over a shared bin directory and a separate
// data root. Until the installer records exactly which files it owns, never
// auto-replace a subset of them. Keep recognizing it in for_launch(): older
// handoffs, running-session leases and interrupted swaps must still be safe.
fn unattended_package(package: &str) -> bool {
    matches!(
        package,
        "JunimoBox-Windows-x64.zip"
            | "JunimoBOX-arm64.dmg"
            | "JunimoBOX-x86_64.dmg"
            | "JunimoBOX-x86_64.AppImage"
            | "JunimoBOX-aarch64.AppImage"
    )
}

// Never use the shared system temp folder, a cloud-synced config field, or a
// location inside the macOS bundle being swapped. Bind consent to one install.
impl Store {
    fn current() -> Option<Self> {
        let store = Self::for_launch()?;
        // Gate lookup must also work during the short Companion directory
        // swap, when a second ordinary launch must not be allowed through.
        #[cfg(any(windows, target_os = "linux"))]
        if !store.package.ends_with(".AppImage")
            && !plain_file(&store.target.parent()?.join("Companion/manifest.json"))
        {
            return None;
        }
        Some(store)
    }

    fn for_launch() -> Option<Self> {
        #[cfg(windows)]
        let home = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
        #[cfg(not(windows))]
        let home = crate::config::user_home_dir()?;
        if !home.is_absolute() {
            return None;
        }
        let (target, package) = install_target()?;
        // Never lossy-convert an install path while selecting a target.
        if !target.is_absolute() || target.to_str().is_none() {
            return None;
        }
        let dir = home.join(".junimobox-updates");
        private_directory(&dir).ok()?;
        let dir = dir.join(sha256(target.as_os_str().as_encoded_bytes()));
        Self::open_at(dir, package, target).ok()
    }

    #[cfg(test)]
    fn open(dir: PathBuf, package: &'static str) -> io::Result<Self> {
        let target = dir.join("JunimoBox.exe");
        Self::open_at(dir, package, target)
    }

    fn open_at(dir: PathBuf, package: &'static str, target: PathBuf) -> io::Result<Self> {
        private_directory(&dir)?;
        let anchor = std::sync::Arc::new(same_file::Handle::from_path(&dir)?);
        Ok(Self {
            dir,
            target,
            anchor,
            package,
        })
    }

    fn validate(&self) -> io::Result<()> {
        // Keep the original directory open. Never sweep a replacement tree,
        // even if it is another real, owner-only directory rather than a link.
        validate_directory(&self.dir)?;
        if same_file::Handle::from_path(&self.dir)? != *self.anchor {
            return Err(io::Error::other("update directory changed"));
        }
        Ok(())
    }

    fn lock_file(&self, name: &str) -> io::Result<File> {
        self.validate()?;
        let path = self.dir.join(name);
        if path.symlink_metadata().is_ok() && !plain_file(&path) {
            return Err(io::Error::other("unsafe update lock"));
        }
        let mut opts = OpenOptions::new();
        opts.create(true).truncate(false).read(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.custom_flags(libc::O_NOFOLLOW).mode(0o600);
        }
        opts.open(path)
    }

    fn read(&self, name: &str) -> Option<Vec<u8>> {
        self.validate().ok()?;
        let path = self.dir.join(name);
        if !plain_file(&path) {
            return None;
        }
        let mut data = Vec::new();
        let mut opts = OpenOptions::new();
        opts.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        opts.open(path)
            .ok()?
            .take(1025)
            .read_to_end(&mut data)
            .ok()?;
        (data.len() <= 1024).then_some(data)
    }

    fn remove(&self, name: &str) -> io::Result<()> {
        self.validate()?;
        let path = self.dir.join(name);
        match path.symlink_metadata() {
            Ok(m) if m.is_file() && !is_symlink_or_reparse_point(&m) => fs::remove_file(path),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            _ => Err(io::Error::other("unsafe update file")),
        }
    }

    fn consent(&self) -> Option<Consent> {
        serde_json::from_slice(&self.read(CONSENT)?).ok()
    }

    fn enroll(&self, channel: UpdateChannel) -> io::Result<Consent> {
        if !unattended_package(self.package) {
            return Err(io::Error::other("manual installation required"));
        }
        self.validate()?;
        let mut generation = [0; 16];
        SystemRandom::new()
            .fill(&mut generation)
            .map_err(|_| io::Error::other("randomness unavailable"))?;
        let consent = Consent {
            channel,
            generation,
        };
        atomic_write_private(&self.dir.join(CONSENT), serde_json::to_vec(&consent)?)?;
        Ok(consent)
    }

    fn revoke(&self) -> io::Result<()> {
        self.remove(CONSENT)?;
        // Revocation takes priority over reclaiming space. A worker may still
        // have a file open, but its receipt can no longer authorize anything.
        if let Ok(guard) = self.lock_file("transfer.lock") {
            if guard.try_lock().is_ok() {
                for name in [QUEUED, TRIED, PART, self.package] {
                    let _ = self.remove(name);
                }
            }
        }
        Ok(())
    }

    fn stage(
        &self,
        consent: Consent,
        release: &ReleaseInfo,
        fetch: impl FnOnce(&ReleaseInfo) -> io::Result<Box<dyn Read>>,
        mut progress: impl FnMut(u64, u64) -> bool,
    ) -> io::Result<()> {
        let receipt = identity(consent, self.package, release)?;
        let transfer = self.lock_file("transfer.lock")?;
        transfer
            .try_lock()
            .map_err(|_| io::Error::other("update in progress"))?;
        if self.consent() != Some(consent)
            || self.read(TRIED).as_deref() == Some(receipt.as_bytes())
        {
            return Err(io::Error::other("not approved or already attempted"));
        }
        if self.read(QUEUED).as_deref() == Some(receipt.as_bytes())
            && self.verified_file(release).is_ok()
        {
            return Ok(());
        }
        self.remove(QUEUED)?;
        self.remove(PART)?;
        let mut input = fetch(release)?;
        if self.consent() != Some(consent) {
            return Err(io::Error::other("cancelled"));
        }
        let path = self.dir.join(PART);
        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&path)?;
        let result = (|| {
            copy_verified(&mut input, &mut file, release, &mut progress)?;
            file.sync_all()?;
            let anchor = same_file::Handle::from_file(file)?;
            if !progress(release.asset_size, release.asset_size)
                || self.consent() != Some(consent)
                || !plain_file(&path)
                || same_file::Handle::from_path(&path)? != anchor
            {
                return Err(io::Error::other("cancelled or changed"));
            }
            drop(anchor);
            self.remove(self.package)?;
            fs::rename(&path, self.dir.join(self.package))?;
            // Commit last. A power loss before this point leaves no executable offer.
            self.validate()?;
            atomic_write_private(&self.dir.join(QUEUED), receipt)
        })();
        if result.is_err() {
            // The download slot is a file. Never recursively clean a directory
            // someone put in its place while the network request was in flight.
            let _ = self.remove(PART);
        }
        result
    }

    fn verified_file(&self, release: &ReleaseInfo) -> io::Result<File> {
        self.validate()?;
        let path = self.dir.join(self.package);
        if !plain_file(&path) {
            return Err(io::Error::other("invalid cached package"));
        }
        let mut open = OpenOptions::new();
        open.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            open.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            open.share_mode(1); // FILE_SHARE_READ only, until ZIP extraction finishes.
        }
        let mut file = open.open(path)?;
        if file.metadata()?.len() != release.asset_size {
            return Err(io::Error::other("wrong package size"));
        }
        copy_verified(&mut file, &mut io::sink(), release, |_, _| true)?;
        file.rewind()?;
        Ok(file)
    }

    // hdiutil requires a pathname. Never let it reopen a swappable cache name:
    // copy the verified handle to a random owner-only file, checking every
    // byte of the actual copy as well. Attaching it read-only pins the image.
    #[cfg(any(target_os = "macos", all(test, unix)))]
    fn image_for_mount(&self, mut file: File, release: &ReleaseInfo) -> io::Result<MountImage> {
        use std::os::unix::fs::OpenOptionsExt;
        self.validate()?;
        let mut nonce = [0u8; 16];
        SystemRandom::new()
            .fill(&mut nonce)
            .map_err(|_| io::Error::other("randomness unavailable"))?;
        let path = self.dir.join(format!("mount-{}.dmg", sha256(&nonce)));
        let image = OpenOptions::new()
            .create_new(true)
            .write(true)
            .mode(0o400)
            .open(&path)?;
        let guard = MountImage(path);
        copy_verified(&mut file, &image, release, |_, _| true)?;
        image.sync_all()?;
        Ok(guard)
    }

    // The untrusted local receipt never supplies the release, approval, path or
    // expected hash. Derive all of those independently before touching the app.
    fn consume(
        &self,
        consent: Consent,
        release: &ReleaseInfo,
        safe: impl Fn() -> bool,
        apply: impl FnOnce(&Path, File, &ReleaseInfo) -> bool,
    ) -> bool {
        let Ok(receipt) = identity(consent, self.package, release) else {
            return false;
        };
        let Ok(transfer) = self.lock_file("transfer.lock") else {
            return false;
        };
        if transfer.try_lock().is_err()
            || self.read(QUEUED).as_deref() != Some(receipt.as_bytes())
            || self.read(TRIED).as_deref() == Some(receipt.as_bytes())
            || self.consent() != Some(consent)
            || !safe()
        {
            return false;
        }
        let Ok(file) = self.verified_file(release) else {
            let _ = self.remove(QUEUED);
            return false;
        };
        // On macOS first materialize a private snapshot from this descriptor.
        let path = self.dir.join(self.package);
        #[cfg(target_os = "macos")]
        let mounted = if self.package.ends_with(".dmg") {
            let Ok(image) = file
                .try_clone()
                .and_then(|fd| self.image_for_mount(fd, release))
            else {
                return false;
            };
            Some(image)
        } else {
            None
        };
        #[cfg(target_os = "macos")]
        let path = mounted.as_ref().map_or(path, |image| image.0.clone());
        if !safe() || self.consent() != Some(consent) {
            return false;
        }
        // Consume before handing off, even if the installer fails or rolls back:
        // a failed self-update must never turn into an endless restart cycle.
        if atomic_write_private(&self.dir.join(TRIED), receipt).is_err()
            || self.remove(QUEUED).is_err()
        {
            return false;
        }
        let applied = apply(&path, file, release);
        let _ = self.remove(self.package);
        applied
    }
}

#[cfg(any(target_os = "macos", all(test, unix)))]
struct MountImage(PathBuf);

#[cfg(any(target_os = "macos", all(test, unix)))]
impl Drop for MountImage {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

fn identity(consent: Consent, package: &str, release: &ReleaseInfo) -> io::Result<String> {
    let expected_url = format!(
        "https://github.com/{GITHUB_REPO}/releases/download/v{}/{package}",
        release.version
    );
    if !unattended_package(package)
        || !release.is_eligible_for(consent.channel)
        || release.asset_size > LIMIT
        || release.asset_name != package
        || release.asset_url != expected_url
        || !release
            .asset_sha256
            .as_deref()
            .is_some_and(|sha| sha.len() == 64 && sha.bytes().all(|c| c.is_ascii_hexdigit()))
    {
        return Err(io::Error::other("unverified release"));
    }
    Ok(sha256(&serde_json::to_vec(&(
        consent,
        env!("CARGO_PKG_VERSION"),
        release.channel,
        &release.version,
        package,
        release.asset_size,
        &release.asset_sha256,
    ))?))
}

// Bound writes while streaming, including chunked responses without Content-Length.
fn copy_verified(
    mut input: impl Read,
    mut output: impl Write,
    release: &ReleaseInfo,
    mut progress: impl FnMut(u64, u64) -> bool,
) -> io::Result<()> {
    let mut hash = digest::Context::new(&digest::SHA256);
    let mut buf = [0u8; 64 * 1024];
    let mut count = 0u64;
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        count += n as u64;
        if count > release.asset_size || !progress(count, release.asset_size) {
            return Err(io::Error::other("oversize or cancelled"));
        }
        output.write_all(&buf[..n])?;
        hash.update(&buf[..n]);
    }
    if count != release.asset_size || release.asset_sha256.as_ref() != Some(&hex(hash.finish())) {
        return Err(io::Error::other("package verification failed"));
    }
    Ok(())
}

fn allowed_redirect(url: &str) -> bool {
    // Match the repository's numeric ID as well as the HTTPS host. Never
    // follow a second redirect, or print the temporary signed URL in logs.
    [
        "release-assets.githubusercontent.com",
        "objects.githubusercontent.com",
    ]
    .iter()
    .any(|host| {
        let prefix = format!("https://{host}/github-production-release-asset/1486546543/");
        let Some(tail) = url.strip_prefix(&prefix) else {
            return false;
        };
        let id = tail.split('?').next().unwrap_or_default();
        !id.is_empty()
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    })
}

fn download(release: &ReleaseInfo) -> io::Result<Box<dyn Read>> {
    let agent = ureq::AgentBuilder::new()
        .https_only(true)
        .redirects(0)
        .timeout_connect(Duration::from_secs(15))
        .timeout_read(Duration::from_secs(45))
        .build();
    let get = |url: &str| {
        agent
            .get(url)
            .set("User-Agent", crate::util::APP_USER_AGENT)
            .call()
            .map_err(|_| io::Error::other("update request failed"))
    };
    download_response(release, get)
}

fn download_response(
    release: &ReleaseInfo,
    mut get: impl FnMut(&str) -> io::Result<ureq::Response>,
) -> io::Result<Box<dyn Read>> {
    let mut response = get(&release.asset_url)?;
    if matches!(response.status(), 301 | 302 | 303 | 307 | 308) {
        let url = response
            .header("Location")
            .filter(|url| allowed_redirect(url))
            .ok_or_else(|| io::Error::other("untrusted update redirect"))?;
        response = get(url)?;
    }
    if response.status() != 200
        || response
            .header("Content-Length")
            .is_some_and(|n| n.parse::<u64>().ok() != Some(release.asset_size))
    {
        return Err(io::Error::other("incomplete release asset"));
    }
    Ok(response.into_reader())
}

#[cfg(target_os = "linux")]
fn install_target() -> Option<(PathBuf, &'static str)> {
    let exe = std::env::current_exe().ok()?;
    if let Some(image) = std::env::var_os("APPIMAGE").filter(|v| !v.is_empty()) {
        let path = PathBuf::from(image);
        let dir = PathBuf::from(std::env::var_os("APPDIR")?);
        if !path.is_absolute()
            || !plain_file(&path)
            || !same_file::is_same_file(dir.join("usr/bin/JunimoBOX"), exe).ok()?
        {
            return None;
        }
        let mut header = [0; 11];
        File::open(&path).ok()?.read_exact(&mut header).ok()?;
        if !header.starts_with(b"\x7fELF") || &header[8..] != b"AI\x02" {
            return None;
        }
        let name = match std::env::consts::ARCH {
            "x86_64" => "JunimoBOX-x86_64.AppImage",
            "aarch64" => "JunimoBOX-aarch64.AppImage",
            _ => return None,
        };
        return Some((path, name));
    }
    // Do not let a development build overwrite another installation.
    if exe.file_name()? != "JunimoBOX" {
        return None;
    }
    let name = match std::env::consts::ARCH {
        "x86_64" => "JunimoBOX-Linux-x86_64.tar.gz",
        "aarch64" => "JunimoBOX-Linux-aarch64.tar.gz",
        _ => return None,
    };
    Some((exe, name))
}

#[cfg(target_os = "windows")]
fn install_target() -> Option<(PathBuf, &'static str)> {
    let exe = super::strip_windows_verbatim_prefix(&std::env::current_exe().ok()?);
    (cfg!(target_arch = "x86_64") && super::is_windows_app_executable(exe.file_name()?.to_str()?))
        .then_some((exe, "JunimoBox-Windows-x64.zip"))
}

#[cfg(target_os = "macos")]
fn install_target() -> Option<(PathBuf, &'static str)> {
    let app = super::current_app_bundle_path()?;
    let name = match std::env::consts::ARCH {
        "aarch64" => "JunimoBOX-arm64.dmg",
        "x86_64" => "JunimoBOX-x86_64.dmg",
        _ => return None,
    };
    Some((app, name))
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn install_target() -> Option<(PathBuf, &'static str)> {
    None
}

/// No user data migration or full app initialization before a possible swap.
/// A lost/corrupt local profile never falls back to consent from an older copy.
fn opted_in(channel: UpdateChannel) -> bool {
    let path = AppConfig::data_root_dir().join("config.json");
    config_allows(&path, channel)
}

fn config_allows(path: &Path, channel: UpdateChannel) -> bool {
    #[derive(Deserialize)]
    struct UpdateConfig {
        onboarding_dismissed: bool,
        auto_check_updates: bool,
        update_channel: UpdateChannel,
    }
    if !plain_file(path) {
        return false;
    }
    fs::read(path)
        .ok()
        .and_then(|json| serde_json::from_slice::<UpdateConfig>(&json).ok())
        .is_some_and(|cfg| {
            cfg.onboarding_dismissed && cfg.auto_check_updates && cfg.update_channel == channel
        })
}

fn refresh(channel: UpdateChannel) -> Option<UpdateCheckEvent> {
    // A blocked network should not stall startup. The worker may only read
    // metadata. It cannot install anything after the user starts interacting.
    let rx = super::spawn_check_github_release(channel);
    rx.recv_timeout(Duration::from_secs(3)).ok()
}

fn try_pending(
    store: &Store,
    safe: impl Fn(UpdateChannel) -> bool,
    refresh: impl FnOnce(UpdateChannel) -> Option<UpdateCheckEvent>,
    apply: impl FnOnce(&Path, File, &ReleaseInfo) -> bool,
) -> bool {
    let Some(consent) = store.consent() else {
        return false;
    };
    if store.read(QUEUED).is_none() || !safe(consent.channel) {
        return false;
    }
    match refresh(consent.channel) {
        Some(UpdateCheckEvent::UpdateAvailable(release)) => {
            store.consume(consent, &release, || safe(consent.channel), apply)
        }
        Some(
            UpdateCheckEvent::UpToDate { channel, .. }
            | UpdateCheckEvent::NoCompatibleRelease { channel },
        ) if channel == consent.channel => {
            // A withdrawn release, a manual update, or a changed platform may
            // leave a stale receipt. Do not pay a network delay at every launch.
            if let Ok(lock) = store.lock_file("transfer.lock") {
                if lock.try_lock().is_ok() && store.consent() == Some(consent) {
                    let _ = store.remove(QUEUED);
                    let _ = store.remove(store.package);
                }
            }
            false
        }
        // Offline, deadline exceeded, or malformed response: defer, never run.
        _ => false,
    }
}

/// A launch gate serializes writers; an independent shared lease tracks
/// running apps. Never wait inside an obsolete binary until after a swap.
pub(crate) enum Startup {
    Continue(Option<File>),
    HandedOff,
    Busy,
    #[cfg(any(windows, target_os = "linux", test))]
    Recovery(PathBuf),
}

pub(crate) fn startup(normal: bool) -> Startup {
    let store = Store::for_launch();
    #[cfg(any(windows, target_os = "linux"))]
    if let Some(replacement) = handoff::replacement_start(store.as_ref()) {
        return replacement;
    }
    let Some(store) = store else {
        // Recovery is installation-local, even when HOME or the cache is lost.
        #[cfg(any(windows, target_os = "linux"))]
        if let Some(status) =
            install_target().and_then(|(target, _)| recovery::interrupted(&target))
        {
            return status;
        }
        return Startup::Continue(None);
    };
    #[cfg(any(windows, target_os = "linux", test))]
    let blocked = std::cell::Cell::new(false);
    let startup = start_session(&store, normal, |gate| {
        try_pending(
            &store,
            |channel| {
                opted_in(channel) && crate::process_ctrl::stardew_process_status() == Some(false)
            },
            refresh,
            |path, file, _release| {
                let prepared = Prepared {
                    file,
                    gate,
                    #[cfg(any(windows, target_os = "linux", test))]
                    store: &store,
                    #[cfg(any(windows, target_os = "linux", test))]
                    release: _release,
                    #[cfg(any(windows, target_os = "linux", test))]
                    blocked: &blocked,
                };
                match super::apply_prepared_update(path, Some(prepared)) {
                    Ok(()) => true,
                    Err(e) => {
                        crate::app_log::log_error(
                            "UPDATE",
                            format!("Could not install staged release: {e}"),
                        );
                        false
                    }
                }
            },
        )
    });
    #[cfg(any(windows, target_os = "linux", test))]
    if blocked.get() {
        return Startup::Recovery(store.target);
    }
    startup
}

fn start_session(store: &Store, normal: bool, install: impl FnOnce(&File) -> bool) -> Startup {
    let Ok(gate) = store.lock_file("handoff.lock") else {
        #[cfg(any(windows, target_os = "linux", test))]
        if let Some(status) = recovery::interrupted(&store.target) {
            return status;
        }
        return Startup::Continue(None);
    };
    if gate.try_lock().is_err() {
        return Startup::Busy;
    }
    #[cfg(any(windows, target_os = "linux", test))]
    if let Some(status) = recovery::interrupted(&store.target) {
        return status;
    }
    let Ok(lease) = store.lock_file("running.lock") else {
        return Startup::Continue(None);
    };
    if normal
        && unattended_package(store.package)
        && store.read(QUEUED).is_some()
        && lease.try_lock().is_ok()
    {
        // The gate remains exclusive through acknowledgement/rollback.
        // Release the app lease so the intended child can bootstrap normally.
        if lease.unlock().is_err() {
            return Startup::Busy;
        }
        if install(&gate) {
            return Startup::HandedOff;
        }
        #[cfg(any(windows, target_os = "linux", test))]
        if let Some(status) = recovery::interrupted(&store.target) {
            return status;
        }
    }
    match lease.try_lock_shared() {
        Ok(()) => Startup::Continue(Some(lease)),
        Err(_) => Startup::Busy,
    }
}

#[derive(Debug)]
pub(crate) enum Stage {
    Progress(u64, u64),
    Queued,
    Failed,
}

#[derive(Default)]
pub(crate) struct Automatic {
    store: Option<Store>,
    consent: Option<Consent>,
    worker: Option<Receiver<Stage>>,
}

impl Automatic {
    pub(crate) fn load(channel: UpdateChannel, checks: bool) -> Self {
        Self::from_store(Store::current(), channel, checks)
    }

    #[cfg(test)]
    pub(crate) fn fixture(dir: &Path, channel: UpdateChannel, checks: bool) -> Self {
        Self::from_store(
            Some(Store::open(dir.to_path_buf(), "JunimoBox-Windows-x64.zip").unwrap()),
            channel,
            checks,
        )
    }

    #[cfg(test)]
    pub(crate) fn set_test_worker(&mut self, rx: Receiver<Stage>) {
        self.worker = Some(rx);
    }

    fn from_store(store: Option<Store>, channel: UpdateChannel, checks: bool) -> Self {
        let store = store.filter(|s| unattended_package(s.package));
        let consent = store
            .as_ref()
            .and_then(Store::consent)
            .filter(|c| checks && c.channel == channel);
        Self {
            store,
            consent,
            worker: None,
        }
    }

    pub(crate) fn supported(&self) -> bool {
        self.store.is_some()
    }

    pub(crate) fn enabled(&self, channel: UpdateChannel) -> bool {
        self.consent.is_some_and(|c| c.channel == channel)
    }

    pub(crate) fn set(&mut self, channel: UpdateChannel, enabled: bool) -> bool {
        let Some(store) = &self.store else {
            return false;
        };
        if enabled {
            let Ok(consent) = store.enroll(channel) else {
                return false;
            };
            self.consent = Some(consent);
        } else {
            if store.revoke().is_err() {
                return false;
            }
            self.consent = None;
            self.worker = None;
        }
        true
    }

    pub(crate) fn downloading(&self) -> bool {
        self.worker.is_some()
    }

    pub(crate) fn start(&mut self, release: ReleaseInfo) {
        self.start_with(release, download);
    }

    fn start_with(
        &mut self,
        release: ReleaseInfo,
        fetch: impl FnOnce(&ReleaseInfo) -> io::Result<Box<dyn Read>> + Send + 'static,
    ) {
        let (Some(store), Some(consent)) = (self.store.clone(), self.consent) else {
            return;
        };
        let (tx, rx) = mpsc::channel();
        self.worker = Some(rx);
        thread::spawn(move || {
            let mut last = 0;
            let result = store.stage(consent, &release, fetch, |done, total| {
                if done - last < 256 * 1024 && done != total {
                    return true;
                }
                last = done;
                tx.send(Stage::Progress(done, total)).is_ok()
            });
            let _ = tx.send(if result.is_ok() {
                Stage::Queued
            } else {
                Stage::Failed
            });
        });
    }

    pub(crate) fn poll(&mut self) -> Option<Stage> {
        let rx = self.worker.as_ref()?;
        let mut latest = None;
        loop {
            match rx.try_recv() {
                Ok(progress @ Stage::Progress(..)) => latest = Some(progress),
                Err(mpsc::TryRecvError::Empty) => return latest,
                done => {
                    self.worker = None;
                    return Some(done.unwrap_or(Stage::Failed));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
