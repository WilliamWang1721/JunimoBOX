//! Per-user AppImage desktop integration. Never needs sudo and never moves user data.

use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const IMAGE: &str = "JunimoBOX.AppImage";
const LAUNCHER: &str = "start-junimobox";
const LAUNCHER_SCRIPT: &[u8] = br#"#!/bin/sh
exec "$(dirname -- "$0")/JunimoBOX.AppImage" "$@"
"#;
const DESKTOP: &str = "io.github.williamwang1721.JunimoBox.AppImage.desktop";
const ICON: &str = "io.github.williamwang1721.JunimoBox.AppImage.png";
const APP_ICON: &[u8] = include_bytes!("../../../assets/AppIcon.png");

pub(super) fn source() -> Option<&'static Path> {
    static IMAGE: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    IMAGE.get_or_init(|| {
        let path = PathBuf::from(std::env::var_os("APPIMAGE")?);
        (path.is_absolute() && is_appimage(&path).unwrap_or(false)).then_some(path)
    }).as_deref()
}

pub(super) fn installed() -> bool {
    data_home()
        .ok()
        .is_some_and(|root| root.join("applications").join(DESKTOP).is_file())
}

pub(super) fn install(source: &Path) -> io::Result<()> {
    install_at(
        source,
        &data_home()?,
        std::env::var_os("APPIMAGE_EXTRACT_AND_RUN").as_deref() == Some(OsStr::new("1")),
    )
}

fn data_home() -> io::Result<PathBuf> {
    if let Some(path) = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()) {
        return Ok(path);
    }
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .map(|p| p.join(".local/share"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no per-user data folder"))
}

fn is_appimage(path: &Path) -> io::Result<bool> {
    let mut header = [0u8; 11];
    if !fs::symlink_metadata(path)?.file_type().is_file() {
        return Ok(false);
    }
    File::open(path)?.read_exact(&mut header)?;
    Ok(header[..4] == *b"\x7fELF" && header[8..] == *b"AI\x02")
}

fn install_at(source: &Path, root: &Path, no_fuse: bool) -> io::Result<()> {
    if !source.is_absolute() || !root.is_absolute() || !is_appimage(source)? {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a local AppImage"));
    }
    let app = root.join("junimobox/app");
    let image = app.join(IMAGE);
    let launcher = app.join(LAUNCHER);
    let icon = root.join("icons/hicolor/256x256/apps").join(ICON);
    let desktop = root.join("applications").join(DESKTOP);
    // Validate and compose the desktop entry before writing anything.
    let entry = desktop_entry(&launcher, no_fuse)?;

    match fs::symlink_metadata(&image) {
        Ok(metadata) => {
            if !metadata.file_type().is_file()
                || !is_appimage(&image)?
                || metadata.permissions().mode() & 0o100 == 0
            {
                return Err(io::Error::new(io::ErrorKind::AlreadyExists, "existing install is not usable"));
            }
            // Keep an existing compatible installation, even if a user runs an older
            // downloaded copy. Only the update system may replace the installed image.
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            create_new(&image, 0o755, |out| {
                io::copy(&mut File::open(source)?, out)?;
                Ok(())
            })?;
        }
        Err(e) => return Err(e),
    }
    create_if_missing(&icon, 0o644, APP_ICON)?;
    create_if_missing(&launcher, 0o755, LAUNCHER_SCRIPT)?;
    // Last step: never make a menu entry point to a partially copied executable.
    create_if_missing(&desktop, 0o644, entry.as_bytes())
}

fn create_if_missing(path: &Path, mode: u32, data: &[u8]) -> io::Result<()> {
    match create_new(path, mode, |out| out.write_all(data)) {
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists
            && fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_file()) =>
        {
            Ok(())
        }
        res => res,
    }
}

/// Stage on the destination filesystem and publish with a no-replace atomic hard link.
fn create_new(
    path: &Path,
    mode: u32,
    writer: impl FnOnce(&mut File) -> io::Result<()>,
) -> io::Result<()> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    fs::create_dir_all(parent)?;
    let tmp = (0..128)
        .map(|n| parent.join(format!(".junimobox-install-{}-{n}", std::process::id())))
        .find_map(|dir| match fs::create_dir(&dir) {
            Ok(()) => Some(Ok(dir)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => None,
            Err(e) => Some(Err(e)),
        })
        .transpose()?
        .ok_or(io::ErrorKind::AlreadyExists)?;
    let result = (|| {
        let staged = tmp.join("part");
        let mut file = OpenOptions::new().write(true).create_new(true).open(&staged)?;
        writer(&mut file)?;
        file.set_permissions(fs::Permissions::from_mode(mode))?;
        file.sync_all()?;
        fs::hard_link(staged, path)
    })();
    let _ = fs::remove_dir_all(tmp);
    result
}

fn desktop_entry(launcher: &Path, no_fuse: bool) -> io::Result<String> {
    let path = launcher.to_str().ok_or(io::ErrorKind::InvalidData)?;
    let mut quoted = String::with_capacity(path.len() + 8);
    for c in path.chars() {
        match c {
            '%' => quoted.push_str("%%"),
            '\\' => quoted.push_str(r"\\\\"),
            '"' | '$' | '`' => {
                quoted.push_str(r"\\");
                quoted.push(c);
            }
            c if c.is_control() => return Err(io::ErrorKind::InvalidData.into()),
            c => quoted.push(c),
        }
    }
    // The fixed shell path is essential: env would read a direct AppImage path containing
    // an equals sign as an environment-variable assignment instead of a command.
    let fallback = if no_fuse { "APPIMAGE_EXTRACT_AND_RUN=1 " } else { "" };
    Ok(format!(
        "[Desktop Entry]\nVersion=1.0\nType=Application\nName=JunimoBOX\n\
         GenericName=Stardew Valley Mod Manager\nGenericName[zh_CN]=星露谷物语模组管理器\n\
         Exec=/usr/bin/env {fallback}/bin/sh \"{quoted}\" %u\n\
         Icon=io.github.williamwang1721.JunimoBox.AppImage\nTerminal=false\n\
         Categories=Game;\nMimeType=x-scheme-handler/nxm;\nStartupNotify=true\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static ID: AtomicUsize = AtomicUsize::new(0);

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "junimo-install-test-{}-{}",
                std::process::id(),
                ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn image(&self, name: &str, suffix: &[u8]) -> PathBuf {
            let image = self.0.join(name);
            let mut content = b"\x7fELF\0\0\0\0AI\x02".to_vec();
            content.extend_from_slice(suffix);
            fs::write(&image, content).unwrap();
            image
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn install_creates_portable_bytes_menu_and_icon_without_moving_data() {
        let f = Fixture::new();
        let source = f.image("下载.AppImage", b"from fixture");
        let root = f.0.join("自定义 XDG data = 100%");
        let config = f.0.join("config.json");
        fs::write(&config, b"existing settings").unwrap();
        install_at(&source, &root, true).unwrap();
        let installed = root.join("junimobox/app").join(IMAGE);
        assert_eq!(fs::read(&source).unwrap(), fs::read(&installed).unwrap());
        assert_eq!(fs::metadata(&installed).unwrap().permissions().mode() & 0o777, 0o755);
        let desktop = fs::read_to_string(root.join("applications").join(DESKTOP)).unwrap();
        assert!(desktop.contains("APPIMAGE_EXTRACT_AND_RUN=1 /bin/sh"));
        assert!(installed.parent().unwrap().join(LAUNCHER).is_file());
        assert!(desktop.contains("自定义 XDG data = 100%%"));
        assert!(root.join("icons/hicolor/256x256/apps").join(ICON).is_file());
        assert_eq!(fs::read(config).unwrap(), b"existing settings");
        assert!(!installed.parent().unwrap().join("JunimoBoxData").exists());
    }

    #[test]
    fn reinstallation_does_not_downgrade_or_rewrite_existing_files() {
        let f = Fixture::new();
        let current = f.image("current", b"keep this latest release");
        let older = f.image("older", b"downloaded old release");
        let root = f.0.join("xdg");
        install_at(&current, &root, false).unwrap();
        install_at(&older, &root, true).unwrap();
        assert_eq!(
            fs::read(root.join("junimobox/app").join(IMAGE)).unwrap(),
            fs::read(current).unwrap()
        );
        assert!(!fs::read_to_string(root.join("applications").join(DESKTOP))
            .unwrap()
            .contains("APPIMAGE_EXTRACT_AND_RUN=1"));
    }

    #[test]
    fn rejects_bad_source_destinations_and_directory_entry_injection() {
        let f = Fixture::new();
        let source = f.image("real", b"already complete");
        let alias = f.0.join("not-the-image");
        symlink(&source, &alias).unwrap();
        assert!(install_at(&alias, &f.0.join("untouched"), false).is_err());
        assert!(!f.0.join("untouched").exists());

        let unsafe_root = f.0.join("local\n[Desktop Entry]");
        assert!(install_at(&source, &unsafe_root, false).is_err());
        assert!(!unsafe_root.exists());

        let root = f.0.join("xdg");
        fs::create_dir_all(root.join("junimobox/app")).unwrap();
        symlink(&source, root.join("junimobox/app").join(IMAGE)).unwrap();
        assert!(install_at(&source, &root, false).is_err());
        assert!(!root.join("applications").join(DESKTOP).exists());
    }
}
