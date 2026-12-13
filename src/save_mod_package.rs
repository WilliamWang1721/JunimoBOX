//! Optional, separate single-Mod messages. Never append bytes to a save or
//! derive files to send from the active profile. Caller supplies the digest and
//! selected references of the independently inspected save, on the same trusted
//! encrypted connection. Authenticate/recheck the peer and enforce the size cap
//! before buffering. Keep one pending package at a time and discard on disconnect.
//! Source must be a separately obtained clean, redistributable distribution,
//! never a live install. Rights and publisher trust cannot be inferred from hashes.
use crate::coop_sync_archive::{fingerprint_mod, pack_mod, validate_mod_archive, ModFingerprint};
use crate::mods::{install_verified_coop_folders, VerifiedCoopFolder};
use crate::util::{unique_temp_path, TempPathGuard};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

pub(crate) const LIMIT: usize = 16 * 1024 * 1024;
const MAGIC: &[u8; 8] = b"JBOXMD01";
const BAD: &str = "invalid-migration-mod";

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    save: [u8; 32],
    id: String,
    version: String,
    tree: String,
}

/// Construct from local save_bundle::inspect + SHA256, not peer-supplied labels.
pub(crate) struct Selection<'a> {
    pub digest: [u8; 32],
    pub refs: &'a [(&'a str, &'a str)],
}
impl Selection<'_> {
    fn contains(&self, fp: &ModFingerprint) -> bool {
        let mut hits = self
            .refs
            .iter()
            .filter(|(id, _)| id.eq_ignore_ascii_case(&fp.unique_id));
        self.refs.len() <= 512
            && hits.next().is_some_and(|(_, v)| *v == fp.version)
            && hits.next().is_none()
    }
}

/// 'approved' must be the sender-confirmed fingerprint of the clean copy.
/// Recheck against the actual associated Mod but never package the installed tree.
pub(crate) fn prepare(
    save: &Selection<'_>,
    installed: &Path,
    clean: &Path,
    approved: &ModFingerprint,
    redistribution_confirmed: bool,
) -> Result<Vec<u8>, String> {
    if !redistribution_confirmed || !save.contains(approved) {
        return Err(BAD.into());
    }
    let a = installed.canonicalize().map_err(|_| BAD)?;
    let b = clean.canonicalize().map_err(|_| BAD)?;
    let library = a.parent().ok_or(BAD)?;
    if b.starts_with(library) || a.starts_with(&b) || fingerprint_mod(installed)? != *approved {
        return Err(BAD.into());
    }
    let zip = pack_mod(clean, approved)?;
    let meta = serde_json::to_vec(&Header {
        save: save.digest,
        id: approved.unique_id.clone(),
        version: approved.version.clone(),
        tree: approved.sha256.clone(),
    })
    .map_err(|_| BAD)?;
    if meta.len() > 1024 || 10 + meta.len() + zip.len() > LIMIT {
        return Err(BAD.into());
    }
    let mut bytes = Vec::with_capacity(10 + meta.len() + zip.len());
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&(meta.len() as u16).to_le_bytes());
    bytes.extend(meta);
    bytes.extend(zip);
    Ok(bytes)
}

/// Immutable preview; no files written or code executed by inspection.
pub(crate) struct Preview {
    save: [u8; 32],
    identity: ModFingerprint,
    bytes: Vec<u8>,
    start: usize,
}
pub(crate) fn inspect(save: &Selection<'_>, bytes: Vec<u8>) -> Result<Preview, String> {
    if bytes.len() > LIMIT || bytes.len() < 10 || !bytes.starts_with(MAGIC) {
        return Err(BAD.into());
    }
    let start = 10 + u16::from_le_bytes([bytes[8], bytes[9]]) as usize;
    if start > 1034 || start >= bytes.len() {
        return Err(BAD.into());
    }
    let h: Header = serde_json::from_slice(&bytes[10..start]).map_err(|_| BAD)?;
    let identity = ModFingerprint {
        unique_id: h.id,
        version: h.version,
        sha256: h.tree,
    };
    if h.save != save.digest || !save.contains(&identity) {
        return Err(BAD.into());
    }
    validate_mod_archive(&bytes[start..], &identity)?;
    Ok(Preview {
        save: h.save,
        identity,
        bytes,
        start,
    })
}
impl Preview {
    pub(crate) fn identity(&self) -> &ModFingerprint {
        &self.identity
    }

    /// Supply Some only after a separate explicit accept for this exact preview,
    /// with the game closed, no concurrent sync and the same authenticated peer.
    /// No replacements, profile changes, activation or launch.
    pub(crate) fn install_missing(
        self,
        save: &Selection<'_>,
        library: &Path,
        accepted: Option<&ModFingerprint>,
    ) -> Result<(), String> {
        if accepted != Some(&self.identity)
            || save.digest != self.save
            || !save.contains(&self.identity)
        {
            return Err(BAD.into());
        }
        let scratch = unique_temp_path("junimobox_save_mod", "");
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder.create(&scratch).map_err(|_| BAD)?;
        let guard = TempPathGuard::new(scratch);
        let zip = guard.path().join("package.zip");
        fs::write(&zip, &self.bytes[self.start..]).map_err(|_| BAD)?;
        let staging = guard.path().join("contents");
        crate::mods::extract_archive_to_dir(&zip, &staging)?;
        let source = staging.join(&self.identity.unique_id);
        install_verified_coop_folders(
            &[VerifiedCoopFolder {
                source: &source,
                name: &self.identity.unique_id,
                expected_source: &self.identity,
                expected_previous: None,
            }],
            library,
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAVE: Selection<'static> = Selection {
        digest: [42; 32],
        refs: &[("Farm.Pack", "1.2.0")],
    };
    fn fixture() -> (TempPathGuard, ModFingerprint, Vec<u8>) {
        let d = TempPathGuard::new(unique_temp_path("test_save_mod", ""));
        let installed = d.path().join("library/old");
        let clean = d.path().join("distribution");
        for dir in [&installed, &clean] {
            fs::create_dir_all(dir).unwrap();
            fs::write(
                dir.join("manifest.json"),
                br#"{"UniqueID":"Farm.Pack","Version":"1.2.0","Name":"Farm"}"#,
            )
            .unwrap();
            fs::write(dir.join("asset.png"), b"asset").unwrap();
        }
        fs::write(installed.join("config.json"), b"secret").unwrap();
        fs::write(installed.join("credentials.json"), b"private").unwrap();
        let fp = fingerprint_mod(&clean).unwrap();
        let bytes = prepare(&SAVE, &installed, &clean, &fp, true).unwrap();
        (d, fp, bytes)
    }
    #[test]
    fn opt_in_installs_actual_files_once_not_local_state() {
        let (d, fp, bytes) = fixture();
        let lib = d.path().join("destination");
        let preview = || inspect(&SAVE, bytes.clone()).unwrap();
        assert_eq!(preview().identity(), &fp);
        assert!(preview().install_missing(&SAVE, &lib, None).is_err());
        assert!(!lib.exists());
        preview().install_missing(&SAVE, &lib, Some(&fp)).unwrap();
        let dest = lib.join("farm.pack");
        assert_eq!(fs::read(dest.join("asset.png")).unwrap(), b"asset");
        assert!(!dest.join("config.json").exists() && !dest.join("credentials.json").exists());
        fs::write(dest.join("asset.png"), b"mine").unwrap();
        assert!(preview().install_missing(&SAVE, &lib, Some(&fp)).is_err());
        assert_eq!(fs::read(dest.join("asset.png")).unwrap(), b"mine");
    }
    #[test]
    fn refuses_replay_unrelated_and_corrupt_packages() {
        let (_d, fp, mut bytes) = fixture();
        for mismatch in [
            Selection {
                digest: [1; 32],
                ..SAVE
            },
            Selection {
                refs: &[("Farm.Other", "1.2.0")],
                ..SAVE
            },
            Selection {
                refs: &[("Farm.Pack", "1.2.0-beta")],
                ..SAVE
            },
            Selection {
                refs: &[("Farm.Pack", "1.2.0"), ("farm.pack", "1.2.0")],
                ..SAVE
            },
        ] {
            assert!(inspect(&mismatch, bytes.clone()).is_err());
        }
        bytes.pop();
        assert!(inspect(&SAVE, bytes).is_err());
        assert!(inspect(&SAVE, vec![0; LIMIT + 1]).is_err());
        assert!(SAVE.contains(&fp));
    }
    #[test]
    fn refuses_live_or_unapproved_or_changed_source() {
        let (d, fp, _) = fixture();
        let installed = d.path().join("library/old");
        let clean = d.path().join("distribution");
        assert!(prepare(&SAVE, &installed, &installed, &fp, true).is_err());
        assert!(prepare(&SAVE, &installed, &clean, &fp, false).is_err());
        fs::write(clean.join("asset.png"), b"changed").unwrap();
        assert!(prepare(&SAVE, &installed, &clean, &fp, true).is_err());
    }
}
