//! An unresolved swap must survive process death and cache cleanup. The
//! marker lives next to the installation, not in a user profile. It is a
//! stop sign only: its contents NEVER authorize a rename, execution or delete.
use super::*;
use crate::self_update::UpdateTransaction;
use crate::util::TempPathGuard;

fn marker(target: &Path) -> PathBuf {
    let name = target.file_name().unwrap_or_default();
    // The Windows launcher supports case-insensitive JunimoBox.exe aliases.
    #[cfg(windows)]
    let name = name.to_ascii_lowercase();
    let key = sha256(name.as_encoded_bytes());
    target.with_file_name(format!(".junimobox-recovery-{key}"))
}

pub(super) fn interrupted(target: &Path) -> Option<Startup> {
    // Missing is the only safe result. An unreadable, truncated, or replaced
    // marker cannot prove completion, and the path is never followed.
    match marker(target).symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        _ => Some(Startup::Recovery(target.to_path_buf())),
    }
}

pub(super) fn pending(target: &Path) -> bool {
    plain_file(&marker(target))
}

fn sync_directory(dir: &Path) -> io::Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

pub(super) struct Journal {
    path: PathBuf,
    file: same_file::Handle,
    transaction: same_file::Handle,
}

impl Journal {
    pub(super) fn begin(target: &Path, txn: &mut UpdateTransaction) -> io::Result<Self> {
        let dir = txn.dir.path();
        if dir.parent() != target.parent() || !txn.entries.iter().any(|e| e.target == target) {
            return Err(io::Error::other("unexpected update installation"));
        }
        let transaction = same_file::Handle::from_path(dir)?;
        let path = marker(target);
        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        // create_new is a second, installation-wide exclusion boundary even
        // for two different accounts or multiple home directories.
        let mut file = opts.open(&path)?;
        let leaf = dir
            .file_name()
            .ok_or_else(|| io::Error::other("no transaction name"))?;
        writeln!(file, "JunimoBOX recovery v1\n{}", leaf.to_string_lossy())?;
        file.sync_all()?;
        sync_directory(dir)?;
        sync_directory(dir.parent().unwrap())?;
        let journal = Self {
            path,
            transaction,
            file: same_file::Handle::from_file(file)?,
        };
        // Unwinding after the first rename must never delete the predecessor.
        txn.dir.disarm();
        Ok(journal)
    }

    pub(super) fn resolve(self, txn: &mut UpdateTransaction, committed: bool) -> io::Result<()> {
        if txn
            .entries
            .iter()
            .any(|e| e.installed != committed || (!committed && e.original_saved))
        {
            return Err(io::Error::other("incomplete update transaction"));
        }
        let dir = txn.dir.path().to_owned();
        if !plain_file(&self.path)
            || same_file::Handle::from_path(&self.path)? != self.file
            || same_file::Handle::from_path(&dir)? != self.transaction
        {
            return Err(io::Error::other("update journal changed"));
        }
        sync_directory(&dir)?;
        let parent = dir
            .parent()
            .ok_or_else(|| io::Error::other("missing update parent"))?;
        sync_directory(parent)?;
        drop(self.file);
        // One unlink after a rendered-frame commit or COMPLETE restoration.
        fs::remove_file(&self.path)?;
        sync_directory(parent)?;
        if !(cfg!(windows) && committed) {
            // A Windows predecessor can still be mapped, so Windows commit
            // retains it for the existing next-launch committed-only sweep.
            txn.dir = TempPathGuard::new(dir);
        }
        Ok(())
    }
}
