//! Portable copy of one explicitly selected, offline Stardew save. The caller
//! gates both ends on consent + game state. No paths or executable attachments
//! in the wire format. Integrity is NOT authentication: require a trusted peer.
use crate::coop_sync_archive::{filesystem_alias_key as alias, safe_segment};
use crate::util::is_symlink_or_reparse_point as link;
use flate2::{write::ZlibEncoder, Compression, Decompress, FlushDecompress, Status};
use quick_xml::{events::Event, Reader};
use ring::digest::{digest, SHA256};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Component, Path, PathBuf},
};

pub(crate) const MAX_BYTES: usize = 16 * 1024 * 1024;
const EXPANDED: usize = 96 * 1024 * 1024;
const HEADER: usize = 128 * 1024;
const MAGIC: &[u8] = b"JBOXSV01";
const BAD: &str = "invalid-save-bundle";
const IO: &str = "save-io";
const CLASH: &str = "save-exists";

#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ModRef {
    pub id: String,
    pub version: String,
}
#[derive(Debug, Clone, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Summary {
    pub folder: String,
    pub mods: Vec<ModRef>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    summary: Summary,
    sizes: Vec<usize>,
}

fn identity(s: &Summary) -> Result<u64, String> {
    let f = &s.folder;
    safe_segment(f).ok_or(BAD)?;
    let (name, id) = f.rsplit_once('_').ok_or(BAD)?;
    let n = id.parse::<u64>().map_err(|_| BAD)?;
    if name.is_empty() || n == 0 || n.to_string() != id || s.mods.len() > 512 {
        return Err(BAD.into());
    }
    let mut seen = HashSet::new();
    for m in &s.mods {
        if m.id.len() > 128
            || !m
                .id
                .as_bytes()
                .first()
                .is_some_and(u8::is_ascii_alphanumeric)
            || !m
                .id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            || !seen.insert(m.id.to_ascii_lowercase())
            || m.version.len() > 128
            || !m.version.as_bytes().first().is_some_and(u8::is_ascii_digit)
            || !m
                .version
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".+-_".contains(&b))
        {
            return Err(BAD.into());
        }
    }
    Ok(n)
}
fn names(f: &str) -> [String; 4] {
    [
        f.into(),
        "SaveGameInfo".into(),
        format!("{f}_old"),
        "SaveGameInfo_old".into(),
    ]
}

// Read only direct identity fields. Pets, farmhands and nested Mod data may
// repeat these names. Never resolve external resources or deserialize objects.
fn farmer(bytes: &[u8], seed: Option<u64>) -> Result<[String; 2], String> {
    let text = std::str::from_utf8(bytes)
        .map_err(|_| BAD)?
        .trim_start_matches('\u{feff}');
    let mut r = Reader::from_str(text);
    r.config_mut().expand_empty_elements = true;
    let mut depth = 0usize;
    let mut started = false;
    let mut player = false;
    let mut seen = [false; 3];
    let mut fields = [String::new(), String::new(), String::new()];
    let mut collecting = None::<usize>;
    let base = if seed.is_some() { 2 } else { 1 };
    loop {
        match r.read_event().map_err(|_| BAD)? {
            Event::Start(e) => {
                let q = e.name();
                let tag = q.as_ref();
                if collecting.is_some() || depth >= 128 || tag.len() > 256 {
                    return Err(BAD.into());
                }
                if depth == 0 {
                    if started
                        || !(if seed.is_some() {
                            tag == b"SaveGame"
                        } else {
                            tag == b"Farmer"
                        })
                    {
                        return Err(BAD.into());
                    }
                    started = true;
                }
                if depth == 1 && seed.is_some() {
                    player = tag == b"player";
                }
                let field = if depth == 1 && seed.is_some() && tag == b"uniqueIDForThisGame" {
                    Some(2)
                } else if depth == base && (player || seed.is_none()) {
                    match tag {
                        b"name" => Some(0),
                        b"farmName" => Some(1),
                        _ => None,
                    }
                } else {
                    None
                };
                if let Some(i) = field {
                    if seen[i] {
                        return Err(BAD.into());
                    }
                    seen[i] = true;
                }
                collecting = field;
                depth += 1;
            }
            Event::End(_) => {
                depth = depth.checked_sub(1).ok_or(BAD)?;
                collecting = None;
            }
            Event::Text(t) => {
                if depth == 0 && !t.iter().all(u8::is_ascii_whitespace) {
                    return Err(BAD.into());
                }
                if let Some(i) = collecting {
                    fields[i].push_str(&t.decode().map_err(|_| BAD)?);
                }
            }
            Event::GeneralRef(g) if depth > 0 => {
                let v = g.decode().map_err(|_| BAD)?;
                let c = if let Some(c) = g.resolve_char_ref().map_err(|_| BAD)? {
                    c
                } else {
                    match v.as_ref() {
                        "amp" => '&',
                        "lt" => '<',
                        "gt" => '>',
                        "apos" => '\'',
                        "quot" => '"',
                        _ => return Err(BAD.into()),
                    }
                };
                if let Some(i) = collecting {
                    fields[i].push(c)
                }
            }
            Event::Eof => break,
            Event::Decl(_) if !started => (),
            Event::Comment(_) => (),
            Event::CData(_) if depth > 0 && collecting.is_none() => (),
            _ => return Err(BAD.into()),
        }
        if collecting.is_some_and(|i| fields[i].len() > 1024) {
            return Err(BAD.into());
        }
    }
    let [name, farm, id] = fields;
    if depth != 0
        || name.trim().is_empty()
        || farm.trim().is_empty()
        || seed.is_some_and(|n| id.trim() != n.to_string())
    {
        return Err(BAD.into());
    }
    Ok([name, farm])
}
fn validate(s: &Summary, files: &[Vec<u8>]) -> Result<(), String> {
    let n = identity(s)?;
    if !matches!(files.len(), 2 | 4) {
        return Err(BAD.into());
    }
    for pair in files.chunks_exact(2) {
        if farmer(&pair[0], Some(n))? != farmer(&pair[1], None)? {
            return Err(BAD.into());
        }
    }
    Ok(())
}
// Frame: magic, little-endian header length, JSON, one zlib stream in fixed
// order (main, info, optional previous pair), SHA-256 over the preceding bytes.
fn encode(summary: Summary, files: &[Vec<u8>]) -> Result<Vec<u8>, String> {
    validate(&summary, files)?;
    let header = serde_json::to_vec(&Manifest {
        summary,
        sizes: files.iter().map(Vec::len).collect(),
    })
    .map_err(|_| BAD)?;
    if header.len() > HEADER {
        return Err(BAD.into());
    }
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&(header.len() as u32).to_le_bytes());
    out.extend(header);
    let start = out.len();
    let mut z = ZlibEncoder::new(out, Compression::fast());
    let mut size = 0;
    for file in files {
        size += file.len();
        if size > EXPANDED {
            return Err(BAD.into());
        }
        z.write_all(file).map_err(|_| IO)?;
    }
    let mut out = z.finish().map_err(|_| IO)?;
    if out.len() + 32 > MAX_BYTES || size > (out.len() - start) * 256 {
        return Err(BAD.into());
    }
    let hash = digest(&SHA256, &out);
    out.extend_from_slice(hash.as_ref());
    Ok(out)
}
fn decode(bytes: &[u8]) -> Result<(Summary, Vec<Vec<u8>>), String> {
    if !(45..=MAX_BYTES).contains(&bytes.len()) || !bytes.starts_with(MAGIC) {
        return Err(BAD.into());
    }
    let (data, hash) = bytes.split_at(bytes.len() - 32);
    if digest(&SHA256, data).as_ref() != hash {
        return Err(BAD.into());
    }
    let n = u32::from_le_bytes(data[8..12].try_into().map_err(|_| BAD)?) as usize;
    if n > HEADER || 12 + n >= data.len() {
        return Err(BAD.into());
    }
    let m: Manifest = serde_json::from_slice(&data[12..12 + n]).map_err(|_| BAD)?;
    identity(&m.summary)?;
    let payload = &data[12 + n..];
    if !matches!(m.sizes.len(), 2 | 4) || m.sizes.iter().any(|&n| n == 0 || n > EXPANDED) {
        return Err(BAD.into());
    }
    let total = m.sizes.iter().sum::<usize>();
    if total > EXPANDED || total > payload.len() * 256 {
        return Err(BAD.into());
    }
    let mut z = Decompress::new(true);
    let mut files = vec![];
    let mut status = Status::Ok;
    for size in m.sizes {
        let mut f = vec![0; size];
        let start = z.total_out();
        status = z
            .decompress(
                &payload[z.total_in() as usize..],
                &mut f,
                FlushDecompress::None,
            )
            .map_err(|_| BAD)?;
        if z.total_out() - start != size as u64 {
            return Err(BAD.into());
        }
        files.push(f);
    }
    if status != Status::StreamEnd {
        status = z
            .decompress(
                &payload[z.total_in() as usize..],
                &mut [0],
                FlushDecompress::Finish,
            )
            .map_err(|_| BAD)?;
    }
    if status != Status::StreamEnd
        || z.total_in() != payload.len() as u64
        || z.total_out() != total as u64
    {
        return Err(BAD.into());
    }
    validate(&m.summary, &files)?;
    Ok((m.summary, files))
}
pub(crate) fn inspect(bytes: &[u8]) -> Result<Summary, String> {
    Ok(decode(bytes)?.0)
}
fn directory(path: &Path) -> Result<(), String> {
    let meta = fs::symlink_metadata(path).map_err(|_| IO)?;
    if !meta.is_dir() || link(&meta) {
        return Err(BAD.into());
    }
    Ok(())
}
fn approved(roots: &[PathBuf], root: &Path) -> Result<PathBuf, String> {
    if !root.is_absolute()
        || !roots.iter().any(|p| p == root)
        || root.components().any(|c| matches!(c, Component::ParentDir))
    {
        return Err(BAD.into());
    }
    for p in root.ancestors() {
        directory(p)?;
    }
    root.canonicalize().map_err(|_| IO.into())
}
fn same_spelling(a: &str, b: &str) -> bool {
    // macOS can return decomposed Unicode for an NFC folder.
    let n = icu_normalizer::ComposingNormalizer::new_nfc();
    n.normalize(a) == n.normalize(b)
}
fn collision(root: &Path, folder: &str, source: bool) -> Result<(), String> {
    let key = alias(folder);
    let mut matched = false;
    for ent in fs::read_dir(root).map_err(|_| IO)? {
        let name = ent.map_err(|_| IO)?.file_name();
        let Some(name) = name.to_str() else { continue };
        if alias(name).trim_end_matches(['.', ' ']) == key {
            if !source || matched || !same_spelling(name, folder) {
                return Err(CLASH.into());
            }
            matched = true;
        }
    }
    if source && !matched {
        return Err(BAD.into());
    }
    Ok(())
}
fn snapshot(root: &Path, f: &str) -> Result<Vec<Vec<u8>>, String> {
    collision(root, f, true)?;
    let dir = root.join(f);
    directory(&dir)?;
    let wanted = names(f);
    let mut found = [false; 4];
    for item in fs::read_dir(&dir).map_err(|_| IO)? {
        let file = item.map_err(|_| IO)?.file_name();
        let Some(file) = file.to_str() else { continue };
        let k = alias(file);
        if let Some(i) = wanted
            .iter()
            .position(|n| alias(n) == k.trim_end_matches(['.', ' ']))
        {
            if found[i] || !same_spelling(file, &wanted[i]) {
                return Err(BAD.into());
            }
            found[i] = true;
        }
    }
    if !found[0] || !found[1] || found[2] != found[3] {
        return Err(BAD.into());
    }
    let canonical_dir = dir.canonicalize().map_err(|_| IO)?;
    if canonical_dir.parent() != Some(root) {
        return Err(BAD.into());
    }
    let mut left = EXPANDED as u64;
    let mut files = vec![];
    for n in wanted.iter().take(if found[2] { 4 } else { 2 }) {
        let file =
            crate::coop_sync_archive::open_file(&canonical_dir, &dir.join(n)).map_err(|_| IO)?;
        let before = file.metadata().map_err(|_| IO)?;
        if before.len() == 0 || before.len() > left {
            return Err(BAD.into());
        }
        let mut data = vec![];
        (&file)
            .take(before.len() + 1)
            .read_to_end(&mut data)
            .map_err(|_| IO)?;
        let after = file.metadata().map_err(|_| IO)?;
        if data.len() as u64 != before.len()
            || after.len() != before.len()
            || before.modified().map_err(|_| IO)? != after.modified().map_err(|_| IO)?
        {
            return Err(IO.into());
        }
        left -= before.len();
        files.push(data);
    }
    Ok(files)
}
pub(crate) fn export(
    roots: &[PathBuf],
    root: &Path,
    folder: &str,
    mods: &[ModRef],
) -> Result<Vec<u8>, String> {
    if mods.len() > 512 {
        return Err(BAD.into());
    }
    let summary = Summary {
        folder: folder.into(),
        mods: mods.into(),
    };
    identity(&summary)?;
    let root = approved(roots, root)?;
    let files = snapshot(&root, folder)?;
    let result = encode(summary, &files)?;
    if snapshot(&root, folder)? != files {
        return Err(IO.into());
    }
    Ok(result)
}

#[cfg(unix)]
mod stage {
    use super::*;
    use std::{
        ffi::CString,
        os::unix::{
            fs::OpenOptionsExt,
            io::{AsRawFd, FromRawFd},
        },
    };
    fn c(s: &str) -> Result<CString, String> {
        CString::new(s).map_err(|_| BAD.into())
    }
    pub(super) struct Stage {
        parent: File,
        name: CString,
        dir: File,
        written: Vec<CString>,
        done: bool,
    }
    impl Stage {
        pub(super) fn new(root: &Path, n: &str) -> Result<Self, String> {
            let parent = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW)
                .open(root)
                .map_err(|_| IO)?;
            let name = c(n)?;
            let fd = parent.as_raw_fd();
            // SAFETY: live directory handle and single validated NUL-terminated component.
            if unsafe { libc::mkdirat(fd, name.as_ptr(), 0o700) } != 0 {
                return Err(IO.into());
            }
            let raw = unsafe {
                libc::openat(
                    fd,
                    name.as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                )
            };
            if raw < 0 {
                return Err(IO.into());
            }
            let dir = unsafe { File::from_raw_fd(raw) };
            Ok(Self {
                parent,
                name,
                dir,
                written: vec![],
                done: false,
            })
        }
        pub(super) fn write(&mut self, n: &str, data: &[u8]) -> Result<(), String> {
            let n = c(n)?;
            // SAFETY: new regular files only, anchored at our private directory.
            let raw = unsafe {
                libc::openat(
                    self.dir.as_raw_fd(),
                    n.as_ptr(),
                    libc::O_WRONLY
                        | libc::O_CREAT
                        | libc::O_EXCL
                        | libc::O_NOFOLLOW
                        | libc::O_CLOEXEC,
                    0o600 as libc::c_int,
                )
            };
            if raw < 0 {
                return Err(IO.into());
            }
            self.written.push(n);
            let mut f = unsafe { File::from_raw_fd(raw) };
            f.write_all(data)
                .and_then(|_| f.sync_all())
                .map_err(|_| IO.into())
        }
        pub(super) fn commit(mut self, folder: &str) -> Result<(), String> {
            self.dir.sync_all().map_err(|_| IO)?;
            let to = c(folder)?;
            let fd = self.parent.as_raw_fd();
            // SAFETY: the two single-component names and directory fd stay live.
            #[cfg(target_os = "linux")]
            let rc = unsafe {
                libc::renameat2(
                    fd,
                    self.name.as_ptr(),
                    fd,
                    to.as_ptr(),
                    libc::RENAME_NOREPLACE,
                )
            };
            #[cfg(target_os = "macos")]
            let rc = unsafe {
                libc::renameatx_np(fd, self.name.as_ptr(), fd, to.as_ptr(), libc::RENAME_EXCL)
            };
            #[cfg(not(any(target_os = "linux", target_os = "macos")))]
            let rc = -1;
            if rc != 0 {
                return Err(IO.into());
            }
            self.done = true;
            let _ = self.parent.sync_all();
            Ok(())
        }
    }
    impl Drop for Stage {
        fn drop(&mut self) {
            if !self.done {
                // Only unlink our own known files. Never recursively traverse on abort.
                unsafe {
                    for n in &self.written {
                        libc::unlinkat(self.dir.as_raw_fd(), n.as_ptr(), 0);
                    }
                    libc::unlinkat(
                        self.parent.as_raw_fd(),
                        self.name.as_ptr(),
                        libc::AT_REMOVEDIR,
                    );
                }
            }
        }
    }
}
#[cfg(windows)]
mod stage {
    use super::*;
    use std::os::windows::{ffi::OsStrExt, fs::OpenOptionsExt};
    fn pin(path: &Path) -> Result<File, String> {
        let f = OpenOptions::new()
            .read(true)
            .share_mode(3)
            .custom_flags(0x02200000)
            .open(path)
            .map_err(|_| IO)?;
        let m = f.metadata().map_err(|_| IO)?;
        if link(&m) || !m.is_dir() {
            return Err(BAD.into());
        }
        Ok(f)
    }
    pub(super) struct Stage {
        _root: File,
        path: PathBuf,
        guard: Option<File>,
        written: Vec<PathBuf>,
        done: bool,
    }
    impl Stage {
        pub(super) fn new(root: &Path, n: &str) -> Result<Self, String> {
            let guard = pin(root)?;
            let path = root.join(n);
            fs::create_dir(&path).map_err(|_| IO)?;
            let dir = pin(&path)?;
            Ok(Self {
                _root: guard,
                path,
                guard: Some(dir),
                written: vec![],
                done: false,
            })
        }
        pub(super) fn write(&mut self, n: &str, data: &[u8]) -> Result<(), String> {
            let path = self.path.join(n);
            let mut f = OpenOptions::new()
                .write(true)
                .create_new(true)
                .share_mode(0)
                .open(&path)
                .map_err(|_| IO)?;
            self.written.push(path);
            f.write_all(data)
                .and_then(|_| f.sync_all())
                .map_err(|_| IO.into())
        }
        pub(super) fn commit(mut self, folder: &str) -> Result<(), String> {
            #[link(name = "kernel32")]
            unsafe extern "system" {
                fn MoveFileW(old: *const u16, new: *const u16) -> i32;
            }
            let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
            let from = wide(&self.path);
            let to = wide(&self.path.with_file_name(folder));
            drop(self.guard.take());
            // SAFETY: NUL-terminated UTF-16, same parent, no REPLACE_EXISTING.
            if unsafe { MoveFileW(from.as_ptr(), to.as_ptr()) } == 0 {
                return Err(IO.into());
            }
            self.done = true;
            Ok(())
        }
    }
    impl Drop for Stage {
        fn drop(&mut self) {
            if !self.done {
                for p in &self.written {
                    let _ = fs::remove_file(p);
                }
                drop(self.guard.take());
                let _ = fs::remove_dir(&self.path);
            }
        }
    }
}
pub(crate) fn import(roots: &[PathBuf], root: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    use ring::rand::{SecureRandom, SystemRandom};
    let root = approved(roots, root)?;
    let (s, files) = decode(bytes)?;
    collision(&root, &s.folder, false)?;
    let mut nonce = [0; 16];
    SystemRandom::new().fill(&mut nonce).map_err(|_| IO)?;
    let mut stage = stage::Stage::new(
        &root,
        &format!(".jbox-copy-{}", crate::coop_crypto::hex_encode(&nonce)),
    )?;
    for (n, data) in names(&s.folder).iter().zip(&files) {
        stage.write(n, data)?;
    }
    collision(&root, &s.folder, false)?;
    stage.commit(&s.folder)?;
    Ok(root.join(s.folder))
}

#[cfg(test)]
mod tests {
    use super::*;
    const S: &str = "春É_314159265";
    fn summary() -> Summary {
        Summary {
            folder: S.into(),
            mods: vec![ModRef {
                id: "Pathoschild.Automate".into(),
                version: "2.6.1".into(),
            }],
        }
    }
    fn pair() -> Vec<Vec<u8>> {
        let fields="<pet><name>猫</name></pet><name>Jo &amp; Li</name><farmName>春天</farmName><items/><money>25</money>";
        vec![format!("<?xml version=\"1.0\"?><SaveGame><player>{fields}</player><uniqueIDForThisGame>314159265</uniqueIDForThisGame><year>2</year></SaveGame>").into_bytes(),format!("<Farmer>{fields}</Farmer>").into_bytes()]
    }
    struct Temp(PathBuf);
    impl Temp {
        fn new() -> Self {
            let p = std::env::temp_dir().canonicalize().unwrap().join(format!(
                "jbox-copy-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            fs::create_dir(&p).unwrap();
            Self(p)
        }
        fn set(&self) {
            let d = self.0.join(S);
            fs::create_dir(&d).unwrap();
            for (n, b) in names(S).iter().zip(pair().into_iter().chain(pair())) {
                fs::write(d.join(n), b).unwrap();
            }
        }
        fn send(&self) -> Result<Vec<u8>, String> {
            export(std::slice::from_ref(&self.0), &self.0, S, &summary().mods)
        }
        fn receive(&self, b: &[u8]) -> Result<PathBuf, String> {
            import(std::slice::from_ref(&self.0), &self.0, b)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn exact_copy_keeps_original_and_previous_pair_only() {
        let a = Temp::new();
        let b = Temp::new();
        a.set();
        fs::write(a.0.join(S).join("config.json"), "private").unwrap();
        let bytes = a.send().unwrap();
        assert_eq!(inspect(&bytes).unwrap(), summary());
        let dst = b.receive(&bytes).unwrap();
        assert_eq!(fs::read_dir(&dst).unwrap().count(), 4);
        assert_eq!(a.send().unwrap(), b.send().unwrap());
        assert_eq!(b.receive(&bytes).unwrap_err(), CLASH);
        assert!(import(&[], &b.0, &bytes).is_err());
    }
    #[test]
    fn mixed_pair_invalid_xml_and_incomplete_previous_are_rejected() {
        let mut files = pair();
        files[1] = b"<Farmer><name>other</name><farmName>X</farmName></Farmer>".to_vec();
        assert!(encode(summary(), &files).is_err());
        let mut s = summary();
        s.folder = "Bob_999".into();
        assert!(encode(s, &pair()).is_err());
        for x in [
            "<!DOCTYPE foo><Farmer/>",
            "<Farmer><name>A</name><farmName>Y</farmName>",
            "<Farmer/><Farmer/>",
        ] {
            assert!(farmer(x.as_bytes(), None).is_err())
        }
        let a = Temp::new();
        a.set();
        fs::remove_file(a.0.join(S).join("SaveGameInfo_old")).unwrap();
        assert!(a.send().is_err());
    }
    #[test]
    fn unsafe_names_mod_identifiers_and_aliases_are_rejected() {
        for name in [
            "../a_2",
            "D:\\farmer_2",
            "a:b_2",
            "a/child_2",
            "A~1_2",
            "CON.txt_2",
            "Ｘ／Ｙ_2",
            "A_002",
            "JBOXMD01-fixture-0_0",
            "A_22.",
        ] {
            let mut s = summary();
            s.folder = name.into();
            assert!(identity(&s).is_err(), "{name}")
        }
        let mut s = summary();
        s.mods[0].id = "file:///local".into();
        assert!(identity(&s).is_err());
        let b = Temp::new();
        fs::create_dir(b.0.join("春e\u{301}_314159265")).unwrap();
        assert_eq!(
            b.receive(&encode(summary(), &pair()).unwrap()).unwrap_err(),
            CLASH
        );
    }
    #[test]
    fn abort_and_racing_destination_never_replace_existing_directory() {
        let b = Temp::new();
        let mut stage = stage::Stage::new(&b.0, ".partial").unwrap();
        stage.write("SaveGameInfo", b"data").unwrap();
        assert!(stage.write("SaveGameInfo", b"other").is_err());
        fs::create_dir(b.0.join(S)).unwrap();
        assert!(stage.commit(S).is_err());
        assert!(!b.0.join(".partial").exists());
        assert_eq!(fs::read_dir(b.0.join(S)).unwrap().count(), 0);
    }
    #[test]
    fn tampered_and_truncated_streams_rejected_before_writing() {
        let b = Temp::new();
        let mut data = encode(summary(), &pair()).unwrap();
        data[22] ^= 1;
        assert!(b.receive(&data).is_err());
        data[22] ^= 1;
        data.truncate(data.len() - 33);
        let hash = digest(&SHA256, &data);
        data.extend_from_slice(hash.as_ref());
        assert!(b.receive(&data).is_err());
        assert_eq!(fs::read_dir(&b.0).unwrap().count(), 0);
    }
    #[cfg(unix)]
    #[test]
    fn linked_files_and_linked_roots_rejected() {
        use std::os::unix::fs::symlink;
        let a = Temp::new();
        a.set();
        let b = Temp::new();
        let src = a.0.join(S).join("SaveGameInfo");
        fs::hard_link(&src, b.0.join("copy")).unwrap();
        assert!(a.send().is_err());
        fs::remove_file(&src).unwrap();
        symlink(b.0.join("copy"), &src).unwrap();
        assert!(a.send().is_err());
        let fake = b.0.join("fake");
        symlink(&a.0, &fake).unwrap();
        assert!(approved(std::slice::from_ref(&fake), &fake).is_err());
    }
}
