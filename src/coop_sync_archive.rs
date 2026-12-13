//! Bounded, deterministic archives for explicitly authorized co-op Mod sync.
//!
//! The wire fingerprint is deliberately separate from the regular Mod hash:
//! known local data (including config.json) is neither sent nor counted. A
//! matching hash is an integrity check, not a safety or trust assessment. The
//! caller must require consent and an authenticated host, then install only the
//! exact validated bytes via a private, exclusive staging location.

use crate::coop_crypto::{hex_encode, Sha256};
use crate::mods::RawManifest;
use crate::util::is_symlink_or_reparse_point;
use icu_normalizer::ComposingNormalizer;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use zip::{ZipArchive, ZipWriter};

/// Existing room transfer limit; installation must not allow more even if
/// a different transport can deliver a larger frame.
pub(crate) const MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_EXPANDED_BYTES: u64 = 256 * 1024 * 1024;
const MAX_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
const MAX_FILES: usize = 4096;
const MAX_DEPTH: usize = 32;
const MAX_PATH_BYTES: usize = 480;
const DOMAIN: &[u8] = b"JunimoBOX coop transferable Mod v1\0";

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ModFingerprint {
    /// SMAPI UniqueID, canonical ASCII lowercase.
    pub unique_id: String,
    /// Case-sensitive manifest version.
    pub version: String,
    /// Lowercase SHA-256 of the canonical transferable tree, not the ZIP bytes.
    pub sha256: String,
}

fn normalized_id(id: &str) -> Option<String> {
    let id = id.trim();
    if id.is_empty() || id.len() > 128
        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        || !id.as_bytes()[0].is_ascii_alphanumeric()
    {
        return None;
    }
    // IDs become the one ZIP root directory, so use the same portability check.
    safe_segment(id)?;
    Some(id.to_ascii_lowercase())
}

fn check_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 128
        && version.as_bytes()[0].is_ascii_digit()
        && version.bytes().all(|b| b.is_ascii_alphanumeric() || b".+_-".contains(&b))
}

impl ModFingerprint {
    fn check(&self) -> Result<(), String> {
        if normalized_id(&self.unique_id).as_deref() != Some(&self.unique_id)
            || !check_version(&self.version)
            || self.sha256.len() != 64
            || !self.sha256.bytes().all(|b| b.is_ascii_digit() || b"abcdef".contains(&b))
        {
            return Err("Invalid expected co-op Mod fingerprint.".into());
        }
        Ok(())
    }
}

fn manifest_identity(bytes: &[u8]) -> Result<(String, String), String> {
    let text = std::str::from_utf8(bytes).map_err(err)?;
    let manifest: RawManifest =
        json5::from_str(text.trim_start_matches('\u{feff}')).map_err(err)?;
    let id = manifest.unique_id.as_deref().and_then(normalized_id)
        .ok_or("The Mod manifest has no valid UniqueID.")?;
    let version = match manifest.version {
        Some(serde_json::Value::String(s)) => s.trim().to_owned(),
        Some(serde_json::Value::Object(m)) => {
            let n = |k| m.get(k).and_then(serde_json::Value::as_u64);
            format!("{}.{}.{}", n("MajorVersion").ok_or("Invalid major version.")?,
                n("MinorVersion").ok_or("Invalid minor version.")?,
                n("PatchVersion").ok_or("Invalid patch version.")?)
        }
        _ => return Err("The Mod manifest has no valid version.".into()),
    };
    if !check_version(&version) {
        return Err("The Mod manifest has no valid version.".into());
    }
    Ok((id, version))
}

fn err(error: impl std::fmt::Display) -> String { error.to_string() }

/// Local/private paths are skipped while packing, and rejected if a peer
/// puts them in an inbound ZIP. This list is not a content scanner: the
/// owner should still only share Mods they have permission to distribute.
fn private_segment(name: &str) -> bool {
    let name = ComposingNormalizer::new_nfkc().normalize(name).to_ascii_lowercase();
    name.starts_with('.')
        || matches!(name.as_str(),
            "__macosx" | "config" | "configs" | "config.json" | "config.local.json"
            | "settings.local.json" | "userdata" | "user_data" | "user-data"
            | "user data" | "private" | "secret" | "secrets" | "credentials"
            | "credentials.json" | "tokens" | "tokens.json" | "keys"
            | "cache" | "caches" | "temp" | "tmp" | "log" | "logs"
            | "backup" | "backups" | "save" | "saves" | "id_rsa" | "id_ed25519"
            | "thumbs.db" | "desktop.ini")
        || [".log", ".key", ".pem", ".pfx", ".p12", ".kdbx"].iter().any(|ext| name.ends_with(ext))
}

/// Permit Unicode display assets, but reject paths interpreted specially by
/// Windows (devices, streams, trailing dot/space), even when built on Unix.
pub(crate) fn safe_segment(name: &str) -> Option<()> {
    fn unsafe_scalar(c: char) -> bool {
        // Reject Windows 8.3 alias spellings, device streams, and invisible
        // control/format characters whose treatment can vary by filesystem.
        c.is_control() || "/\\:<>|?*\"~".contains(c)
            || matches!(c, '\u{00ad}' | '\u{034f}' | '\u{061c}' | '\u{feff}'
                | '\u{115f}'..='\u{1160}' | '\u{17b4}'..='\u{17b5}' | '\u{180b}'..='\u{180f}'
                | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}'
                | '\u{fe00}'..='\u{fe0f}' | '\u{1bca0}'..='\u{1bca3}' | '\u{1d173}'..='\u{1d17a}'
                | '\u{e0000}'..='\u{e0fff}')
    }
    let compat = ComposingNormalizer::new_nfkc().normalize(name);
    if name.is_empty() || name.len() > 240 || compat.starts_with(['.', ' '])
        || compat.ends_with(['.', ' ']) || name.chars().any(unsafe_scalar)
        || compat.chars().any(unsafe_scalar)
    {
        return None;
    }
    let stem = compat.split('.').next()?.trim_end_matches(' ').to_ascii_lowercase();
    if matches!(stem.as_str(), "con" | "prn" | "aux" | "nul" | "clock$")
        || ["com", "lpt"].iter().any(|p| stem.strip_prefix(p)
            .is_some_and(|n| matches!(n, "0"|"1"|"2"|"3"|"4"|"5"|"6"|"7"|"8"|"9")))
    {
        return None;
    }
    Some(())
}

pub(crate) fn filesystem_alias_key(path: &str) -> String {
    let normalizer = ComposingNormalizer::new_nfkc();
    let uppercase = normalizer.normalize(path).to_uppercase();
    normalizer.normalize(&uppercase).into_owned()
}

#[derive(Default)]
struct PathLedger(HashMap<String, (String, bool)>);

impl PathLedger {
    fn record(&mut self, name: &str) -> Result<(), String> {
        if name.len() > MAX_PATH_BYTES {
            return Err("Mod archive path is too long.".into());
        }
        let mut parts = name.split('/').peekable();
        let mut prefix = String::new();
        let mut depth = 0;
        while let Some(segment) = parts.next() {
            depth += 1;
            if depth > MAX_DEPTH || safe_segment(segment).is_none() || private_segment(segment) {
                return Err("Mod archive contains an unsupported or private path.".into());
            }
            if depth > 1 { prefix.push('/'); }
            prefix.push_str(segment);
            let is_file = parts.peek().is_none();
            let key = filesystem_alias_key(&prefix);
            match self.0.get(&key) {
                None => { self.0.insert(key, (prefix.clone(), is_file)); }
                Some((old_path, false)) if !is_file && old_path == &prefix => {},
                _ => return Err("Mod archive contains duplicate, conflicting, or case-aliased paths.".into()),
            }
        }
        Ok(())
    }
}

struct InputFile { name: String, path: PathBuf }

fn gather(root: &Path) -> Result<Vec<InputFile>, String> {
    let root_meta = fs::symlink_metadata(root).map_err(err)?;
    if !root_meta.is_dir() || is_symlink_or_reparse_point(&root_meta) {
        return Err("The Mod root is not an ordinary directory.".into());
    }
    fn visit(root: &Path, dir: &Path, prefix: &str, depth: usize,
             files: &mut Vec<InputFile>, ledger: &mut PathLedger,
             entries_seen: &mut usize) -> Result<(), String> {
        if depth >= MAX_DEPTH
            || !dir.canonicalize().map_err(err)?.starts_with(root)
        {
            return Err("The Mod folder goes outside its root or is too deep.".into());
        }
        for entry in fs::read_dir(dir).map_err(err)? {
            let entry = entry.map_err(err)?;
            *entries_seen += 1;
            if *entries_seen > MAX_FILES * 2 {
                return Err("The Mod has too many entries to share automatically.".into());
            }
            let name = entry.file_name().into_string().map_err(|_| "Non-Unicode Mod path.")?;
            let path = entry.path();
            let meta = fs::symlink_metadata(&path).map_err(err)?;
            if is_symlink_or_reparse_point(&meta) {
                return Err("The Mod has a linked file or directory.".into());
            }
            if private_segment(&name) { continue; }
            if safe_segment(&name).is_none() {
                return Err("The Mod contains a file name that is not portable.".into());
            }
            let relative = if prefix.is_empty() { name } else { format!("{prefix}/{name}") };
            if meta.is_dir() {
                visit(root, &path, &relative, depth + 1, files, ledger, entries_seen)?;
            } else if meta.is_file() {
                if files.len() == MAX_FILES {
                    return Err("The Mod has too many files to share automatically.".into());
                }
                ledger.record(&relative)?;
                files.push(InputFile { name: relative, path });
            } else {
                return Err("The Mod has a non-regular file.".into());
            }
        }
        Ok(())
    }
    let root = root.canonicalize().map_err(err)?;
    let mut files = Vec::new();
    let mut ledger = PathLedger::default();
    let mut entries_seen = 0;
    visit(&root, &root, "", 0, &mut files, &mut ledger, &mut entries_seen)?;
    files.sort_unstable_by(|a,b| a.name.cmp(&b.name));
    Ok(files)
}

#[cfg(unix)]
fn has_one_link(file: &File) -> io::Result<bool> {
    use std::os::unix::fs::MetadataExt;
    Ok(file.metadata()?.nlink() == 1)
}

#[cfg(windows)]
fn has_one_link(file: &File) -> io::Result<bool> {
    use std::os::windows::io::AsRawHandle;
    #[repr(C)]
    struct FileInformation {
        attributes: u32,
        creation: [u32; 2],
        access: [u32; 2],
        write: [u32; 2],
        volume_serial: u32,
        size_high: u32,
        size_low: u32,
        links: u32,
        index_high: u32,
        index_low: u32,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetFileInformationByHandle(
            handle: *mut std::ffi::c_void,
            information: *mut FileInformation,
        ) -> i32;
    }
    let mut info = std::mem::MaybeUninit::<FileInformation>::uninit();
    // SAFETY: the borrowed File keeps the handle live, and the Win32 API
    // initializes all of BY_HANDLE_FILE_INFORMATION on nonzero return.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { info.assume_init() }.links == 1)
}

#[cfg(not(any(unix, windows)))]
fn has_one_link(_file: &File) -> io::Result<bool> {
    Err(io::Error::other("Cannot verify Mod file identity on this platform."))
}

pub(crate) fn open_file(root: &Path, path: &Path) -> Result<File, String> {
    if !path.canonicalize().map_err(err)?.starts_with(root) {
        return Err("A Mod file goes outside its folder.".into());
    }
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_OPEN_REPARSE_POINT: open the node itself, not its target.
        opts.custom_flags(0x0020_0000);
    }
    let before = fs::symlink_metadata(path).map_err(err)?;
    if !before.is_file() || is_symlink_or_reparse_point(&before) {
        return Err("A Mod file changed or is not an ordinary file.".into());
    }
    let file = opts.open(path).map_err(err)?;
    let actual = file.metadata().map_err(err)?;
    if !actual.is_file() || is_symlink_or_reparse_point(&actual) || !has_one_link(&file).map_err(err)? {
        return Err("A Mod file changed or is not an ordinary file.".into());
    }
    Ok(file)
}

fn check_manifest_path(path: &str) -> Result<bool, String> {
    if path.rsplit('/').next().is_some_and(|s| s.eq_ignore_ascii_case("manifest.json")) {
        if path != "manifest.json" {
            return Err("Automatic sync requires one root manifest.json, not a multi-Mod bundle.".into());
        }
        return Ok(true);
    }
    Ok(false)
}

struct Tree {
    manifest: Option<(String, String)>,
    records: BTreeMap<String, (u64, [u8; 32])>,
    expanded: u64,
}

impl Tree {
    fn new() -> Self { Self { manifest: None, records: BTreeMap::new(), expanded: 0 } }

    fn record(&mut self, name: &str, reader: impl Read, length: u64,
              mut output: impl Write) -> Result<(), String> {
        let is_manifest = check_manifest_path(name)?;
        let cap = if is_manifest { MAX_MANIFEST_BYTES } else { MAX_FILE_BYTES };
        let remaining = MAX_EXPANDED_BYTES - self.expanded;
        if length > cap.min(remaining) {
            return Err("The Mod exceeds the sharing size limit.".into());
        }
        let mut available = reader.take(length + 1);
        let mut hash = Sha256::new();
        let mut buf = [0; 32 * 1024];
        let mut read_total = 0u64;
        let mut manifest_bytes = Vec::new();
        loop {
            let read = available.read(&mut buf).map_err(err)?;
            if read == 0 { break; }
            read_total += read as u64;
            if read_total > length {
                return Err("A Mod file was larger than declared.".into());
            }
            let data = &buf[..read];
            if is_manifest { manifest_bytes.extend_from_slice(data); }
            hash.update(data);
            output.write_all(data).map_err(err)?;
        }
        if read_total != length {
            return Err("A Mod file ended before its declared size.".into());
        }
        if is_manifest {
            if self.manifest.is_some() {
                return Err("Duplicate Mod manifest.".into());
            }
            self.manifest = Some(manifest_identity(&manifest_bytes)?);
        }
        let stable_path = ComposingNormalizer::new_nfc().normalize(name).into_owned();
        if self.records.insert(stable_path, (length, hash.finalize())).is_some() {
            return Err("Duplicate Mod archive entry.".into());
        }
        self.expanded += length;
        Ok(())
    }

    fn finish(self) -> Result<ModFingerprint, String> {
        let (unique_id, version) = self.manifest.ok_or("No root manifest.json in the Mod.")?;
        let mut h = Sha256::new();
        h.update(DOMAIN);
        for (path, (size, hash)) in self.records {
            h.update(&(path.len() as u64).to_le_bytes());
            h.update(path.as_bytes());
            h.update(&size.to_le_bytes());
            h.update(&hash);
        }
        Ok(ModFingerprint { unique_id, version, sha256: hex_encode(&h.finalize()) })
    }
}

/// Compute the transferable identity of an ordinary Mod folder.
pub(crate) fn fingerprint_mod(dir: &Path) -> Result<ModFingerprint, String> {
    let files = gather(dir)?;
    let root = dir.canonicalize().map_err(err)?;
    let mut tree = Tree::new();
    for file in files {
        let reader = open_file(&root, &file.path)?;
        let len = reader.metadata().map_err(err)?.len();
        tree.record(&file.name, reader, len, io::sink())?;
    }
    tree.finish()
}

/// Bound memory used by the ZIP writer even when data is incompressible.
#[derive(Default)]
struct ArchiveBuffer(Cursor<Vec<u8>>);
impl Write for ArchiveBuffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.0.position().saturating_add(bytes.len() as u64) > MAX_ARCHIVE_BYTES {
            return Err(io::Error::other("The compressed Mod exceeds the sharing size limit."));
        }
        self.0.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> { self.0.flush() }
}
impl Seek for ArchiveBuffer {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> { self.0.seek(pos) }
}

/// Package precisely the previously advertised fingerprint. If the folder
/// changed after advertising, discard the archive instead of substituting it.
pub(crate) fn pack_mod(dir: &Path, expected: &ModFingerprint) -> Result<Vec<u8>, String> {
    expected.check()?;
    let files = gather(dir)?;
    let root = dir.canonicalize().map_err(err)?;
    let mut tree = Tree::new();
    let mut archive = ZipWriter::new(ArchiveBuffer::default());
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o644);
    for file in files {
        let reader = open_file(&root, &file.path)?;
        let len = reader.metadata().map_err(err)?.len();
        archive.start_file(format!("{}/{}", expected.unique_id, file.name), opts).map_err(err)?;
        tree.record(&file.name, reader, len, &mut archive)?;
    }
    if tree.finish()? != *expected {
        return Err("The Mod changed after the room advertised it.".into());
    }
    Ok(archive.finish().map_err(err)?.0.into_inner())
}

/// Check the compact, single-volume ZIP shape generated by our writer.
fn archive_directory(bytes: &[u8]) -> Option<(usize, usize)> {
    // These bounded archives never need ZIP64 records, a file comment, or a
    // caller-specific prefix. Check declared count separately: ZipArchive
    // deduplicates identical central-directory names internally.
    let end = bytes.len().checked_sub(22)?;
    let footer = &bytes[end..];
    if footer[..4] != *b"PK\x05\x06" || footer[4..8] != [0; 4] || footer[20..] != [0; 2] {
        return None;
    }
    let entries = u16::from_le_bytes(footer[10..12].try_into().ok()?) as usize;
    let size = u32::from_le_bytes(footer[12..16].try_into().ok()?) as usize;
    let offset = u32::from_le_bytes(footer[16..20].try_into().ok()?) as usize;
    (entries > 0 && entries <= MAX_FILES && footer[8..10] == footer[10..12]
        && offset.checked_add(size)? == end).then_some((entries, offset))
}

fn local_entry_range<R: Read>(bytes: &[u8], entry: &zip::read::ZipFile<'_, R>,
                     directory_offset: usize) -> Option<(usize, usize)> {
    let start = usize::try_from(entry.header_start()).ok()?;
    let header_end = start.checked_add(30)?;
    let header = bytes.get(start..header_end)?;
    if header[..4] != *b"PK\x03\x04" {
        return None;
    }
    // This protocol uses a regular seekable writer and never uses data
    // descriptors or encrypted ZIP entries.
    let flags = u16::from_le_bytes(header[6..8].try_into().ok()?);
    if flags & 9 != 0 {
        return None;
    }
    let compression = u16::from_le_bytes(header[8..10].try_into().ok()?);
    let expected_compression = match entry.compression() {
        zip::CompressionMethod::Stored => 0,
        zip::CompressionMethod::Deflated => 8,
        _ => return None,
    };
    if compression != expected_compression
        || u32::from_le_bytes(header[14..18].try_into().ok()?) != entry.crc32()
        || u32::from_le_bytes(header[18..22].try_into().ok()?) as u64 != entry.compressed_size()
        || u32::from_le_bytes(header[22..26].try_into().ok()?) as u64 != entry.size()
    {
        return None;
    }
    let name_end = header_end.checked_add(u16::from_le_bytes(header[26..28].try_into().ok()?) as usize)?;
    let data_start = name_end.checked_add(u16::from_le_bytes(header[28..30].try_into().ok()?) as usize)?;
    let end = data_start.checked_add(usize::try_from(entry.compressed_size()).ok()?)?;
    if entry.data_start() != data_start as u64 || end > directory_offset
        || entry.name_raw() != bytes.get(header_end..name_end)?
        || entry.name().as_bytes() != entry.name_raw()
    {
        return None;
    }
    Some((start, end))
}

/// Validate exactly one regular-file Mod tree rooted at its expected ID.
/// Never call an installer on validation failure; do not enable a Mod based
/// on the display name, a ZIP filename, or a transfer-only digest.
pub(crate) fn validate_mod_archive(bytes: &[u8], expected: &ModFingerprint) -> Result<(), String> {
    expected.check()?;
    if bytes.len() as u64 > MAX_ARCHIVE_BYTES {
        return Err("The compressed Mod exceeds the sharing size limit.".into());
    }
    let (declared_entries, directory_offset) =
        archive_directory(bytes).ok_or("Invalid Mod ZIP directory.")?;
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(err)?;
    if archive.len() != declared_entries || archive.central_directory_start() != directory_offset as u64 {
        return Err("The Mod archive has duplicate or invalid entries.".into());
    }
    let prefix = format!("{}/", expected.unique_id);
    let mut ledger = PathLedger::default();
    let mut tree = Tree::new();
    let mut ranges = Vec::with_capacity(declared_entries);
    for i in 0..archive.len() {
        let entry = archive.by_index(i).map_err(err)?;
        ranges.push(local_entry_range(bytes, &entry, directory_offset).ok_or("Invalid Mod ZIP entry header.")?);
        let name = std::str::from_utf8(entry.name_raw()).map_err(err)?;
        if !entry.is_file() || entry.unix_mode().is_some_and(|mode| {
            let kind = mode & 0o170000;
            kind != 0 && kind != 0o100000
        }) {
            return Err("The Mod archive contains a non-regular entry.".into());
        }
        let name = name.strip_prefix(&prefix).ok_or("Unexpected Mod archive root.")?.to_owned();
        ledger.record(&name)?;
        let len = entry.size();
        tree.record(&name, entry, len, io::sink())?;
    }
    ranges.sort_unstable();
    let mut cursor = 0;
    for (start, end) in ranges {
        if start != cursor {
            return Err("The Mod ZIP has overlapping or unexpected data.".into());
        }
        cursor = end;
    }
    if cursor != directory_offset {
        return Err("The Mod ZIP has unexpected trailing file data.".into());
    }
    if tree.finish()? != *expected {
        return Err("The received Mod does not match the host's ID, version, and file fingerprint.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::{unique_temp_path, TempPathGuard};

    const MANIFEST: &[u8] = br#"{"UniqueID":"Demo.Syncable","Version":"1.2.3"}"#;

    fn fixture() -> TempPathGuard {
        let guard = TempPathGuard::new(unique_temp_path("junimobox_coop_archive", ""));
        fs::create_dir(guard.path()).unwrap();
        fs::write(guard.path().join("manifest.json"), MANIFEST).unwrap();
        fs::create_dir(guard.path().join("assets")).unwrap();
        fs::write(guard.path().join("assets/地图.png"), b"fixture image").unwrap();
        guard
    }

    fn custom_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in entries {
            zip.start_file(*name, zip::write::SimpleFileOptions::default()).unwrap();
            zip.write_all(data).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn identical_transfer_fingerprint_ignores_only_filtered_local_files() {
        let f = fixture();
        let expected = fingerprint_mod(f.path()).unwrap();
        fs::write(f.path().join("config.json"), b"do not ship").unwrap();
        fs::write(f.path().join("assets/秘密.pem"), b"do not ship").unwrap();
        fs::create_dir(f.path().join("UserData")).unwrap();
        fs::write(f.path().join("UserData/progress.json"), b"private saves").unwrap();
        assert_eq!(fingerprint_mod(f.path()).unwrap(), expected);
        assert_eq!(expected.unique_id, "demo.syncable");
        assert_eq!(expected.version, "1.2.3");
        let archive = pack_mod(f.path(), &expected).unwrap();
        validate_mod_archive(&archive, &expected).unwrap();
        let read = ZipArchive::new(Cursor::new(&archive)).unwrap();
        assert_eq!(read.file_names().collect::<Vec<_>>(), [
            "demo.syncable/assets/地图.png", "demo.syncable/manifest.json",
        ]);
        fs::write(f.path().join("assets/地图.png"), b"modified asset").unwrap();
        assert!(pack_mod(f.path(), &expected).is_err());
    }

    #[test]
    fn content_id_version_and_noncanonical_zip_are_not_treated_as_authorized() {
        let f = fixture();
        let expected = fingerprint_mod(f.path()).unwrap();
        let bytes = pack_mod(f.path(), &expected).unwrap();
        let mut wrong = expected.clone();
        wrong.version = "2.2".to_owned();
        assert!(validate_mod_archive(&bytes, &wrong).is_err());
        wrong = expected.clone();
        wrong.unique_id = "other.mod".to_owned();
        assert!(validate_mod_archive(&bytes, &wrong).is_err());
        wrong = expected.clone();
        wrong.sha256 = "3".repeat(64);
        assert!(validate_mod_archive(&bytes, &wrong).is_err());
        let mut trailing = bytes.clone();
        trailing.extend_from_slice(b"unexpected trailer");
        assert!(validate_mod_archive(&trailing, &expected).is_err());
        assert!(validate_mod_archive(&bytes[..bytes.len()-1], &expected).is_err());
    }

    #[test]
    fn inbound_paths_and_local_data_are_rejected_before_any_install() {
        let f = fixture();
        let expected = fingerprint_mod(f.path()).unwrap();
        for extra in [
            "demo.syncable/config.json", "demo.syncable/LOGS/session.json",
            "demo.syncable/assets/second/manifest.json", "demo.syncable/../escape",
            "demo.syncable/assets/stream:alternate", "demo.syncable/LPT¹.txt",
            "demo.syncable/unsafe.", "another.mod/manifest.json",
            "demo.syncable/ALIAS~1.PNG", "demo.syncable/ｃｏｎｆｉｇ.json",
            "demo.syncable/assets\\bypass.txt", "demo.syncable/sub//branch",
        ] {
            let bytes = custom_zip(&[("demo.syncable/manifest.json",MANIFEST),(extra,b"extra")]);
            assert!(validate_mod_archive(&bytes, &expected).is_err(), "accepted {extra}");
        }
        let aliased = custom_zip(&[
            ("demo.syncable/manifest.json", MANIFEST),
            ("demo.syncable/assets/one", b"a"),
            ("demo.syncable/Assets/two", b"b"),
        ]);
        assert!(validate_mod_archive(&aliased, &expected).is_err());
    }

    #[test]
    fn unicode_forms_hash_equivalently_but_cannot_alias_in_one_archive() {
        let fixture = fixture();
        fs::write(fixture.path().join("café.png"), b"same asset").unwrap();
        let expected = fingerprint_mod(fixture.path()).unwrap();
        // Primary renderer on different filesystems can retain a different
        // Unicode form of the same path.
        let decomposed = custom_zip(&[
            ("demo.syncable/manifest.json", MANIFEST),
            ("demo.syncable/assets/地图.png", b"fixture image"),
            ("demo.syncable/cafe\u{0301}.png", b"same asset"),
        ]);
        validate_mod_archive(&decomposed, &expected).unwrap();
        let aliased = custom_zip(&[
            ("demo.syncable/manifest.json", MANIFEST),
            ("demo.syncable/CAFÉ.png", b"same asset"),
            ("demo.syncable/cafe\u{0301}.png", b"ambiguous asset"),
        ]);
        assert!(validate_mod_archive(&aliased, &expected).is_err());
    }

    #[cfg(any(unix, windows))]
    #[test]
    fn hardlinks_are_never_packaged() {
        let fixture = fixture();
        let expected = fingerprint_mod(fixture.path()).unwrap();
        let outside = TempPathGuard::new(unique_temp_path("junimobox_hardlinked_fixture", "txt"));
        fs::write(outside.path(), b"private fixture outside exported Mod").unwrap();
        fs::hard_link(outside.path(), fixture.path().join("regular-looking.txt")).unwrap();
        assert!(fingerprint_mod(fixture.path()).is_err());
        assert!(pack_mod(fixture.path(), &expected).is_err());
    }

    #[test]
    fn archive_duplicate_entry_cannot_disappear_in_ziparchive_map() {
        let f = fixture();
        let expected = fingerprint_mod(f.path()).unwrap();
        let mut bytes = custom_zip(&[
            ("demo.syncable/manifest.json",MANIFEST),
            ("demo.syncable/assets/one",b"first"),
            ("demo.syncable/assets/two",b"second"),
        ]);
        let old = b"demo.syncable/assets/one";
        let new = b"demo.syncable/assets/two";
        let matches = bytes.windows(old.len()).enumerate()
            .filter_map(|(i,v)| (v==old).then_some(i)).collect::<Vec<_>>();
        assert_eq!(matches.len(),2, "both ZIP headers have this name");
        for m in matches { bytes[m..m+old.len()].copy_from_slice(new); }
        assert_eq!(ZipArchive::new(Cursor::new(&bytes)).unwrap().len(), 2,
            "upstream reader silently collapsed the two entries");
        assert!(validate_mod_archive(&bytes, &expected).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn disk_links_and_zip_symlinks_are_not_shared() {
        let f = fixture();
        let expected = fingerprint_mod(f.path()).unwrap();
        std::os::unix::fs::symlink("manifest.json", f.path().join("alias.json")).unwrap();
        assert!(fingerprint_mod(f.path()).is_err());
        assert!(pack_mod(f.path(), &expected).is_err());
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("demo.syncable/manifest.json",zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(MANIFEST).unwrap();
        zip.add_symlink("demo.syncable/alias.json","manifest.json",zip::write::SimpleFileOptions::default()).unwrap();
        let bytes = zip.finish().unwrap().into_inner();
        assert!(validate_mod_archive(&bytes, &expected).is_err());
    }

    #[test]
    fn size_checks_fail_before_construction_or_expansion() {
        let mut tree = Tree::new();
        assert!(tree.record("manifest.json",io::empty(),MAX_MANIFEST_BYTES+1,io::sink()).is_err());
        assert!(tree.record("file",io::empty(),MAX_FILE_BYTES+1,io::sink()).is_err());
        tree.expanded = MAX_EXPANDED_BYTES;
        assert!(tree.record("file",io::empty(),1,io::sink()).is_err());
        let mut bounded = ArchiveBuffer::default();
        bounded.seek(SeekFrom::Start(MAX_ARCHIVE_BYTES)).unwrap();
        assert!(bounded.write_all(b"too large").is_err());
        assert!(bounded.0.get_ref().is_empty());
    }
}
