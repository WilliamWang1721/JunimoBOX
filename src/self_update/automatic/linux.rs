//! On Linux the original executable remains mapped during an atomic rename.
//! Keep this process alive to supervise the replacement, rather than treating
//! a shell helper's successful spawn as a successful update.
use super::*;
use crate::self_update::{validate_update_companion_dir, UpdateTransaction};
use std::{
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    process::Command,
};

// Linux supports same-volume atomic exchange for files and directories. The
// current executable remains reachable by name even across an interruption;
// rollback restores the original inode, including /proc/self/exe. If the
// filesystem cannot exchange atomically, leave the originals untouched.
pub(in crate::self_update) fn exchange(a: &Path, b: &Path) -> Result<(), String> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let a = CString::new(a.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    let b = CString::new(b.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    // SAFETY: both paths are live NUL-terminated strings for this syscall.
    let result = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_EXCHANGE,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error().to_string())
    }
}

pub(in crate::self_update) fn apply(
    prepared: &Prepared<'_>,
    target: &Path,
    image: bool,
) -> Result<(), String> {
    if !image || !prepared.store.package.ends_with(".AppImage") {
        return Err("Unattended Linux updates require an AppImage".into());
    }
    let parent = target.parent().ok_or("Missing update directory")?;
    let mut txn = UpdateTransaction::new(parent)?;
    stage(prepared, &mut txn, target, image)?;
    let mv = |from: &Path, to: &Path| fs::rename(from, to).map_err(|e| e.to_string());
    super::handoff::activate_checked(prepared, &mut txn, target, &mv)
}

pub(super) fn stage(
    prepared: &Prepared<'_>,
    txn: &mut UpdateTransaction,
    target: &Path,
    image: bool,
) -> Result<(), String> {
    let parent = target.parent().ok_or("Missing update directory")?;
    txn.exchange = true;
    let payload = txn.dir.path().join("payload");
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&payload)
        .map_err(|e| e.to_string())?;
    // A cache pathname is not a capability. Copy only the original descriptor
    // and hash this exact stream again before handing it to an extractor.
    copy_verified(&prepared.file, &file, prepared.release, |_, _| true)
        .map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    drop(file);
    let binary = if image {
        payload
    } else {
        let archive = txn.dir.path().join("archive");
        fs::create_dir(&archive).map_err(|e| e.to_string())?;
        let status = Command::new("/usr/bin/tar")
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .args(["--no-same-owner", "--no-same-permissions", "-xzf"])
            .arg(&payload)
            .arg("-C")
            .arg(&archive)
            .status()
            .map_err(|e| e.to_string())?;
        if !status.success() {
            return Err("Could not extract the Linux update".into());
        }
        let root = archive.join(
            prepared
                .store
                .package
                .strip_suffix(".tar.gz")
                .ok_or("Invalid tar package")?,
        );
        if !root.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err("Invalid Linux package layout".into());
        }
        let companion = root.join("Companion");
        validate_update_companion_dir(&companion)?;
        txn.stage(&companion, &parent.join("Companion"))?;
        let ffmpeg = root.join("FFmpeg");
        if crate::self_update::update_path_exists(&ffmpeg)? {
            if !ffmpeg.symlink_metadata().is_ok_and(|m| m.is_dir())
                || !["ffmpeg", "NOTICE.txt"].iter().all(|name| {
                    ffmpeg
                        .join(name)
                        .symlink_metadata()
                        .is_ok_and(|m| m.is_file() && m.len() > 0)
                })
            {
                return Err("Invalid FFmpeg update".into());
            }
            let staged = txn.stage(&ffmpeg, &parent.join("FFmpeg"))?;
            fs::set_permissions(staged.join("ffmpeg"), fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
        root.join("JunimoBOX")
    };
    if !binary
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() > 0)
    {
        return Err("Missing executable in the Linux update".into());
    }
    let staged = txn.stage(&binary, target)?;
    fs::set_permissions(&staged, fs::Permissions::from_mode(0o755)).map_err(|e| e.to_string())?;
    Ok(())
}
