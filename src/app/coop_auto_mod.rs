//! Room-scoped, consensual host-authoritative Mod preparation.
use super::*;
use crate::coop_sync::{self, LocalModEvidence, ReadinessInput, SyncAction, SyncPlan};
use crate::coop_sync_archive::{self, ModFingerprint};
use crate::p2p::{AutoModOffer, CoopStartConfig};
use crate::util::TempPathGuard;
use std::collections::{BTreeMap, VecDeque};
use std::net::SocketAddr;
use egui::{Align2, Sense};

const MAX_ROOM_MODS: usize = 256;
const MAX_PACK_WORKERS: usize = 2;
const MAX_STAGED_BYTES: u64 = 1024 * 1024 * 1024;

#[derive(Clone)]
struct LocalPackage {
    id: String,
    version: String,
    path: PathBuf,
    folder: String,
    enabled: bool,
    modifiable: bool,
}

struct LocalScan {
    entries: Vec<LocalPackage>,
    fingerprints: Vec<Option<ModFingerprint>>,
    captured_ui_inventory: Vec<(String, bool, String, u64)>,
    plan: SyncPlan,
}

struct StagedPackage {
    _scratch: TempPathGuard,
    dir: PathBuf,
    offer: AutoModOffer,
    unpacked_bytes: u64,
}

#[derive(Clone, PartialEq, Eq)]
struct ProfileScope {
    profile: String,
    library: PathBuf,
}

struct GuestAutoSync {
    peer: SocketAddr,
    offers: Vec<AutoModOffer>,
    consent: Option<ProfileScope>,
    trust_input: String,
    trust_confirmed: Option<String>,
    hidden: bool,
    failed: bool,
    failure_detail: Option<String>,
    verified: Option<SyncPlan>,
    scan: Option<mpsc::Receiver<LocalScan>>,
    scanned: Option<LocalScan>,
    stage: Option<mpsc::Receiver<Result<StagedPackage, String>>>,
    requested: Option<(AutoModOffer, Instant)>,
    remaining: VecDeque<AutoModOffer>,
    staged: Vec<StagedPackage>,
    enable_only: Vec<String>,
    last_progress: Option<u8>,
    verified_library: Option<Vec<(String, bool, String, u64)>>,
    next_review: Instant,
    next_disk_check: Instant,
}

impl GuestAutoSync {
    fn new(peer: SocketAddr, offers: Vec<AutoModOffer>) -> Self {
        Self {
            peer, offers, consent: None, trust_input: String::new(), trust_confirmed: None, hidden: false, failed: false, failure_detail: None, verified: None,
            scan: None, scanned: None, stage: None, requested: None,
            remaining: VecDeque::new(), staged: Vec::new(), enable_only: Vec::new(),
            last_progress: None, verified_library: None, next_review: Instant::now(),
            next_disk_check: Instant::now() + Duration::from_secs(15),
        }
    }

    fn abort(&mut self) {
        self.failed = true;
        self.scan = None;
        self.scanned = None;
        self.stage = None;
        self.requested = None;
        self.remaining.clear();
        self.staged.clear();
        self.enable_only.clear();
    }
}

type PackResult = (SocketAddr, AutoModOffer, Result<Vec<u8>, String>);

#[derive(Default)]
pub(super) struct CoopAutoMods {
    host_paths: BTreeMap<String, PathBuf>,
    host_scope: Option<ProfileScope>,
    outgoing: Vec<mpsc::Receiver<PackResult>>,
    guest: Option<GuestAutoSync>,
    progress: BTreeMap<SocketAddr, (u8, Instant, String)>,
    opening_inventory: Option<Vec<(String, bool, String, u64)>>,
    opening_inventory_changed: bool,
}

impl CoopAutoMods {
    pub(super) fn reset_room(&mut self) {
        *self = Self::default();
    }
}

fn normalized_trust_code(text: &str) -> Option<String> {
    if text.len() > 80 { return None; }
    let plain: String = text.chars().filter(|c| !c.is_ascii_whitespace() && *c != '-').collect();
    (plain.len() == 32 && plain.bytes().all(|c| c.is_ascii_hexdigit())).then(|| plain.to_ascii_uppercase())
}

fn fingerprint(offer: &AutoModOffer) -> ModFingerprint {
    ModFingerprint { unique_id: offer.unique_id.clone(), version: offer.version.clone(), sha256: offer.sha256.clone() }
}

fn to_summary(offer: &AutoModOffer) -> PeerModSummary {
    PeerModSummary {
        unique_id: offer.unique_id.clone(), name: offer.unique_id.clone(), version: offer.version.clone(),
        nexus_id: None, content_hash: offer.sha256.clone(),
    }
}

fn scan_and_plan(offers: Vec<AutoModOffer>, entries: Vec<LocalPackage>) -> LocalScan {
    let wanted: HashSet<_> = offers.iter().map(|offer| offer.unique_id.to_ascii_lowercase()).collect();
    let fingerprints = entries.iter().map(|entry| {
        if !wanted.contains(&entry.id.to_ascii_lowercase()) { return None; }
        coop_sync_archive::fingerprint_mod(&entry.path).ok().filter(|wire| {
            wire.unique_id.eq_ignore_ascii_case(&entry.id)
                && crate::updates::compare_mod_versions(&wire.version, &entry.version) == Some(std::cmp::Ordering::Equal)
        })
    }).collect::<Vec<_>>();
    let local = entries.iter().zip(&fingerprints).map(|(entry, hash)| LocalModEvidence {
        unique_id: &entry.id, version: &entry.version, content_hash: hash.as_ref().map_or("", |value| value.sha256.as_str()),
        enabled: entry.enabled, automatic_allowed: entry.modifiable,
    }).collect::<Vec<_>>();
    let host: Vec<_> = offers.iter().map(to_summary).collect();
    let plan = coop_sync::plan_host_mods(&host, &local);
    LocalScan { entries, fingerprints, captured_ui_inventory: Vec::new(), plan }
}

fn host_offer_sources(mods: &[ModEntry]) -> Result<Vec<(String, PathBuf)>, String> {
    let mut seen = HashSet::new();
    let mut result = Vec::new();
    for entry in mods.iter().filter(|entry| entry.enabled && !is_smapi_builtin_mod(entry)) {
        let [id] = entry.unique_ids.as_slice() else {
            return Err("A bundled mod needs manual review.".into());
        };
        let key = coop_sync::canonical_mod_id(id).ok_or("A mod has no safe unique ID.")?;
        if !seen.insert(key.clone()) || result.len() >= MAX_ROOM_MODS {
            return Err("Too many mods or duplicate mod IDs.".into());
        }
        result.push((key, entry.path.clone()));
    }
    Ok(result)
}

fn prepare_host_offers(sources: Vec<(String, PathBuf)>) -> Result<Vec<AutoModOffer>, String> {
    sources.into_iter().map(|(id, path)| {
        let value = coop_sync_archive::fingerprint_mod(&path)?;
        if !value.unique_id.eq_ignore_ascii_case(&id) {
            return Err("The host Mod inventory changed.".into());
        }
        Ok(AutoModOffer { unique_id: value.unique_id, version: value.version, sha256: value.sha256 })
    }).collect()
}

fn prepare_received_package(offer: AutoModOffer, bytes: Vec<u8>) -> Result<StagedPackage, String> {
    coop_sync_archive::validate_mod_archive(&bytes, &fingerprint(&offer))?;
    let scratch = crate::util::unique_temp_path("junimobox_room_mod", "");
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        fs::DirBuilder::new().mode(0o700).create(&scratch).map_err(|e| e.to_string())?;
    }
    #[cfg(not(unix))]
    fs::create_dir(&scratch).map_err(|e| e.to_string())?;
    let guard = TempPathGuard::new(scratch);
    let zip = guard.path().join("source.zip");
    fs::write(&zip, bytes).map_err(|e| e.to_string())?;
    let unpacked = guard.path().join("unpacked");
    crate::mods::extract_archive_to_dir(&zip, &unpacked)?;
    let dir = if unpacked.join("manifest.json").is_file() {
        unpacked
    } else {
        let files = fs::read_dir(&unpacked).map_err(|e| e.to_string())?
            .collect::<std::io::Result<Vec<_>>>().map_err(|e| e.to_string())?;
        let [entry] = files.as_slice() else { return Err("Expected one Mod package.".into()) };
        entry.path()
    };
    if coop_sync_archive::fingerprint_mod(&dir)? != fingerprint(&offer) {
        return Err("The staged Mod does not match the host’s offer.".into());
    }
    let _ = fs::remove_file(zip);
    fn bytes_under(dir: &Path, depth: usize) -> Result<u64, String> {
        if depth > 64 { return Err("A Mod package is too deeply nested.".into()); }
        let mut total = 0u64;
        for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let metadata = fs::symlink_metadata(entry.path()).map_err(|e| e.to_string())?;
            if crate::util::is_symlink_or_reparse_point(&metadata) { return Err("A staged Mod contains a link.".into()); }
            total = total.checked_add(if metadata.is_dir() { bytes_under(&entry.path(), depth + 1)? } else { metadata.len() })
                .ok_or("A Mod package is too large.")?;
        }
        Ok(total)
    }
    let unpacked_bytes = bytes_under(&dir, 0)?;
    Ok(StagedPackage { _scratch: guard, dir, offer, unpacked_bytes })
}

impl JunimoApp {
    pub(super) fn start_guided_coop_worker(&mut self, config: CoopStartConfig) {
        self.coop_auto.opening_inventory = Some(self.current_coop_inventory_key());
        let host_auto = config.role == P2pRole::Host && self.coop_auto_mod_sync;
        let source = if host_auto {
            let selected = host_offer_sources(&self.mods);
            if let Ok(paths) = &selected {
                self.coop_auto.host_paths = paths.iter().cloned().collect();
                self.coop_auto.host_scope = Some(self.auto_mod_scope());
            }
            Some(Box::new(move || selected.and_then(prepare_host_offers)) as crate::p2p::AutoSyncSource)
        } else { None };
        self.save_migration.reset_room();
        self.p2p_handle = Some(crate::p2p::start_coop_session_with_auto_sync_source(config, source));
    }

    fn auto_mod_scope(&self) -> ProfileScope {
        ProfileScope { profile: self.profiles.active_profile_id.clone(), library: self.library_dir.clone() }
    }

    fn mod_dirs_used_by_other_profiles(&self) -> HashSet<String> {
        self.profiles.profiles.iter()
            .filter(|profile| profile.id != self.profiles.active_profile_id)
            .flat_map(|profile| profile.enabled_mods.iter().map(|folder| folder.to_ascii_lowercase()))
            .collect()
    }

    fn auto_mod_local_inventory(mods: &[ModEntry], elsewhere: &HashSet<String>) -> Vec<LocalPackage> {
        mods.iter().filter(|entry| !is_smapi_builtin_mod(entry)).flat_map(|entry| {
            let owner_safe = !elsewhere.contains(&entry.dir_name.to_ascii_lowercase());
            let single = entry.unique_ids.len() == 1;
            let ids = if entry.unique_ids.is_empty() { vec![String::new()] } else { entry.unique_ids.clone() };
            ids.into_iter().map(move |id| LocalPackage {
                id, version: entry.version.clone(), path: entry.path.clone(), folder: entry.dir_name.clone(),
                enabled: entry.enabled, modifiable: single && owner_safe,
            })
        }).collect()
    }

    fn still_advertising_mod(&self, offer: &AutoModOffer) -> bool {
        self.coop_auto_mod_sync && self.coop_auto.host_scope.as_ref() == Some(&self.auto_mod_scope())
            && self.mods.iter().any(|m| m.enabled && !is_smapi_builtin_mod(m)
                && m.unique_ids.len() == 1 && m.unique_ids[0].eq_ignore_ascii_case(&offer.unique_id))
    }

    fn current_coop_inventory_key(&self) -> Vec<(String, bool, String, u64)> {
        let mut key = self.mods.iter().filter(|m| !is_smapi_builtin_mod(m)).map(|m| {
            (m.dir_name.clone(), m.enabled, m.version.clone(), m.modified_unix)
        }).collect::<Vec<_>>();
        key.sort_unstable();
        key
    }

    pub(super) fn mark_coop_inventory_changed(&mut self) {
        if !self.coop_auto.opening_inventory_changed
            && self.coop_auto.opening_inventory.as_ref().is_some_and(|key| key != &self.current_coop_inventory_key())
        {
            self.coop_auto.opening_inventory_changed = true;
        }
    }

    fn is_admitted_coop_peer(&self, addr: SocketAddr) -> bool {
        self.coop_peers.iter().any(|peer| peer.peer_addr == addr && peer.can_share_room())
    }

    pub(super) fn co_op_auto_offers(&mut self, peer: SocketAddr, offers: Vec<AutoModOffer>) {
        if self.p2p_role != Some(P2pRole::Guest) || offers.len() > MAX_ROOM_MODS { return; }
        if let Some(current) = &mut self.coop_auto.guest {
            if current.peer == peer && current.offers == offers { return; }
            // Changed offer sets invalidate any prior room-scoped consent.
            current.abort();
        }
        self.coop_auto.guest = Some(GuestAutoSync::new(peer, offers));
    }

    pub(super) fn co_op_auto_requested(&mut self, peer: SocketAddr, offer: AutoModOffer) {
        if self.p2p_role != Some(P2pRole::Host) || !self.is_admitted_coop_peer(peer) { return; }
        if !self.still_advertising_mod(&offer) {
            if let Some(handle) = &self.p2p_handle { handle.reject_auto_mod(peer, offer); }
            return;
        }
        let path = coop_sync::canonical_mod_id(&offer.unique_id)
            .and_then(|key| self.coop_auto.host_paths.get(&key)).cloned();
        if let Some(path) = path.filter(|_| self.coop_auto.outgoing.len() < MAX_PACK_WORKERS) {
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let packed = coop_sync_archive::pack_mod(&path, &fingerprint(&offer));
                let _ = tx.send((peer, offer, packed));
            });
            self.coop_auto.outgoing.push(rx);
        } else if let Some(handle) = &self.p2p_handle {
            handle.reject_auto_mod(peer, offer);
        }
    }

    pub(super) fn co_op_auto_received(&mut self, peer: SocketAddr, offer: AutoModOffer, bytes: Vec<u8>) {
        if !self.is_admitted_coop_peer(peer) { return; }
        let scope = self.auto_mod_scope();
        let Some(room) = &mut self.coop_auto.guest else { return; };
        if room.peer != peer || room.failed || room.consent.as_ref() != Some(&scope)
            || room.requested.as_ref().is_none_or(|(wanted, _)| wanted != &offer) || room.stage.is_some()
        {
            return;
        }
        room.requested = None;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(prepare_received_package(offer, bytes));
        });
        room.stage = Some(rx);
    }

    pub(super) fn co_op_auto_failed(&mut self, peer: SocketAddr, offer: &AutoModOffer) {
        if let Some(room) = &mut self.coop_auto.guest {
            if room.peer == peer && room.requested.as_ref().is_some_and(|(wanted, _)| wanted == offer) {
                room.abort();
            }
        }
    }

    pub(super) fn co_op_auto_peer_gone(&mut self, peer: SocketAddr) {
        self.coop_auto.progress.remove(&peer);
        if self.coop_auto.guest.as_ref().is_some_and(|guest| guest.peer == peer) {
            self.coop_auto.guest = None;
        }
    }

    fn cancel_guest_auto_request(&self, room: &GuestAutoSync) {
        if let (Some(handle), Some((offer, _))) = (&self.p2p_handle, &room.requested) {
            handle.cancel_auto_mod(room.peer, offer);
        }
    }

    fn active_mod_trust_code(&self, peer: SocketAddr) -> Option<&str> {
        self.coop_peers.iter().find(|candidate| candidate.peer_addr == peer && candidate.can_share_room())
            .map(|candidate| candidate.mod_trust_code.as_str()).filter(|code| !code.is_empty())
    }

    pub(super) fn co_op_auto_progress(&mut self, peer: SocketAddr, percent: u8) {
        if self.p2p_role == Some(P2pRole::Host) {
            if let Some(code) = self.active_mod_trust_code(peer).map(str::to_owned) {
                self.coop_auto.progress.insert(peer, (percent.min(100), Instant::now(), code));
            }
        }
    }

    fn start_coop_inventory_check(&self, room: &mut GuestAutoSync) {
        let captured = self.current_coop_inventory_key();
        let root = self.library_dir.clone();
        let enabled = self.profiles.active().enabled_mods.clone();
        let elsewhere = self.mod_dirs_used_by_other_profiles();
        let offers = room.offers.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let live = crate::mods::scan_library_mods(&root, &enabled);
            let input = Self::auto_mod_local_inventory(&live, &elsewhere);
            let mut scan = scan_and_plan(offers, input);
            scan.captured_ui_inventory = captured;
            let _ = tx.send(scan);
        });
        room.scan = Some(rx);
        room.next_disk_check = Instant::now() + Duration::from_secs(15);
    }

    fn split_coop_plan(room: &mut GuestAutoSync, scan: LocalScan) {
        for item in &scan.plan.items {
            match item.action {
                SyncAction::Enable { local_index } => room.enable_only.push(scan.entries[local_index].folder.clone()),
                SyncAction::Transfer { .. } => room.remaining.push_back(room.offers[item.host_index].clone()),
                _ => {}
            }
        }
        room.scanned = Some(scan);
    }

    fn activate_coop_packages(&mut self, room: &GuestAutoSync) -> Result<(), String> {
        let scan = room.scanned.as_ref().ok_or("No verified local Mod inventory.")?;
        if scan.captured_ui_inventory != self.current_coop_inventory_key() {
            return Err("The local Mod inventory changed during preparation.".into());
        }
        let elsewhere = self.mod_dirs_used_by_other_profiles();
        for item in &scan.plan.items {
            if let SyncAction::Enable { local_index } = item.action {
                let expected = &scan.entries[local_index];
                if elsewhere.contains(&expected.folder.to_ascii_lowercase()) {
                    return Err("A different profile now uses this Mod.".into());
                }
                if scan.fingerprints[local_index].as_ref() != Some(&coop_sync_archive::fingerprint_mod(&expected.path)?) {
                    return Err("The local Mod changed during preparation.".into());
                }
            }
        }
        let fingerprints = room.staged.iter().map(|entry| fingerprint(&entry.offer)).collect::<Vec<_>>();
        let mut folders = Vec::with_capacity(room.staged.len());
        for (entry, expected_source) in room.staged.iter().zip(&fingerprints) {
            let index = room.offers.iter().position(|offer| offer == &entry.offer)
                .ok_or("Unexpected Mod package.")?;
            let instruction = scan.plan.items.iter().find(|item| item.host_index == index)
                .ok_or("Unexpected Mod package.")?;
            let SyncAction::Transfer { replace_local_index, .. } = instruction.action else {
                return Err("Unexpected Mod action.".into());
            };
            if replace_local_index.is_none() && elsewhere.contains(expected_source.unique_id.as_str()) {
                return Err("Another profile already references this Mod folder.".into());
            }
            let expected_previous = replace_local_index.map(|index| {
                let prior = &scan.entries[index];
                if elsewhere.contains(&prior.folder.to_ascii_lowercase()) {
                    return Err("A different profile now uses this Mod.");
                }
                let fingerprint = scan.fingerprints[index].as_ref().ok_or("Missing original Mod fingerprint.")?;
                Ok((prior.path.as_path(), fingerprint))
            }).transpose()?;
            folders.push(crate::mods::VerifiedCoopFolder {
                source: &entry.dir,
                name: expected_source.unique_id.as_str(),
                expected_source,
                expected_previous,
            });
        }
        let installed = if folders.is_empty() { Vec::new() } else {
            crate::mods::install_verified_coop_folders(&folders, &self.library_dir)?
        };
        for name in room.enable_only.iter().chain(&installed) {
            self.profiles.set_enabled_in_active(name, true);
        }
        self.reload_mods();
        Ok(())
    }

    pub(super) fn poll_coop_auto_mods(&mut self) {
        let mut results = Vec::new();
        self.coop_auto.outgoing.retain(|rx| match rx.try_recv() {
            Ok(result) => { results.push(result); false }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => false,
        });
        for (peer, offer, result) in results {
            if !self.is_admitted_coop_peer(peer) { continue; }
            if let Some(handle) = &self.p2p_handle {
                match result {
                    Ok(bytes) if self.still_advertising_mod(&offer) => { handle.send_auto_mod(peer, offer, bytes); }
                    _ => { handle.reject_auto_mod(peer, offer); }
                }
            }
        }

        let Some(mut room) = self.coop_auto.guest.take() else { return; };
        if room.consent.is_some() && !room.failed {
            let valid_scope = room.consent.as_ref() == Some(&self.auto_mod_scope())
                && room.trust_confirmed.as_deref().is_some_and(|code| Some(code) == self.active_mod_trust_code(room.peer))
                && !self.profiles.active().protected;
            let is_preparing = room.verified.is_none() || room.scan.is_some();
            let changed_since_commit = if Instant::now() >= room.next_review {
                room.next_review = Instant::now() + Duration::from_secs(2);
                room.verified_library.as_ref().is_some_and(|before| before != &self.current_coop_inventory_key())
            } else { false };
            if !valid_scope || changed_since_commit || (is_preparing && self.is_game_running_any()) {
                self.cancel_guest_auto_request(&room);
                room.abort();
            }
        }
        if !room.failed && room.consent.is_some() {
            if let Some(rx) = &room.scan {
                match rx.try_recv() {
                    Ok(scan) => {
                        room.scan = None;
                        if scan.captured_ui_inventory != self.current_coop_inventory_key() {
                            room.abort();
                        } else if room.verified.is_some() {
                            room.verified_library = Some(scan.captured_ui_inventory);
                            let changed = scan.plan.catalog_issue.is_some()
                                || !scan.plan.enabled_extra_local_indices.is_empty()
                                || scan.plan.items.iter().any(|item| item.action != SyncAction::Matched);
                            room.verified = Some(scan.plan);
                            if changed { room.abort(); }
                        } else { Self::split_coop_plan(&mut room, scan); }
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                    Err(mpsc::TryRecvError::Disconnected) => room.abort(),
                }
            }
            if let Some(rx) = &room.stage {
                match rx.try_recv() {
                    Ok(Ok(staged)) => {
                        room.stage = None;
                        let total = room.staged.iter().fold(staged.unpacked_bytes, |sum, file| sum.saturating_add(file.unpacked_bytes));
                        if total > MAX_STAGED_BYTES { room.abort(); } else { room.staged.push(staged); }
                    }
                    Ok(Err(_)) | Err(mpsc::TryRecvError::Disconnected) => room.abort(),
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
            if room.requested.as_ref().is_some_and(|(_, since)| since.elapsed() > Duration::from_secs(615)) {
                self.cancel_guest_auto_request(&room);
                room.abort();
            }
            if !room.failed && room.scanned.is_some() && room.stage.is_none() && room.requested.is_none() {
                if let Some(next) = room.remaining.pop_front() {
                    if let Some(handle) = &self.p2p_handle {
                        if handle.request_auto_mod(room.peer, next.clone()) {
                            room.requested = Some((next, Instant::now()));
                        } else { room.abort(); }
                    } else { room.abort(); }
                } else {
                    let needs_commit = !room.staged.is_empty() || !room.enable_only.is_empty();
                    let commit = if needs_commit { self.activate_coop_packages(&room) } else { Ok(()) };
                    if let Err(error) = commit {
                        room.failure_detail = Some(error);
                        room.abort();
                    } else if let Some(scan) = room.scanned.take() {
                        room.staged.clear();
                        room.enable_only.clear();
                        room.verified = Some(scan.plan);
                        // Compute readiness only from the actually committed files.
                        if needs_commit { self.start_coop_inventory_check(&mut room); }
                        else { room.verified_library = Some(scan.captured_ui_inventory); }
                    }
                }
            }
        }
        if room.consent.is_some() && !room.failed && room.verified.is_some()
            && room.scan.is_none() && Instant::now() >= room.next_disk_check && !self.is_game_running_any()
        {
            self.start_coop_inventory_check(&mut room);
        }
        let readiness = self.guest_coop_readiness(&room);
        if self.is_admitted_coop_peer(room.peer) && room.last_progress != Some(readiness) {
            if let Some(handle) = &self.p2p_handle {
                if handle.send_auto_sync_progress(room.peer, readiness) { room.last_progress = Some(readiness); }
            }
        }
        self.coop_auto.guest = Some(room);
    }

    fn guest_coop_readiness(&self, room: &GuestAutoSync) -> u8 {
        let snap = self.coop_peers.iter().find(|peer| peer.peer_addr == room.peer);
        let prerequisites_ok = self.mods.iter().filter(|m| m.enabled).all(|m| m.missing_deps.is_empty());
        coop_sync::readiness(ReadinessInput {
            connected: snap.is_some(),
            authenticated: snap.is_some_and(|peer| peer.crypto_check.status == CheckStatus::Pass),
            admitted: snap.is_some_and(|peer| peer.can_share_room()),
            compatible: snap.is_some_and(|peer| peer.version_check.status == CheckStatus::Pass),
            host_manifest_verified: true,
            pending_apply: room.scan.is_some() || room.scanned.is_some(),
            failed_apply: room.failed || !prerequisites_ok,
            plan: room.verified.as_ref().or_else(|| room.scanned.as_ref().map(|scan| &scan.plan)),
        }).percent
    }

    pub(super) fn coop_launch_mods_verified_for_peer(&self, peer: &PeerHandshakeSnapshot) -> bool {
        if !self.is_admitted_coop_peer(peer.peer_addr) || peer.version_check.status != CheckStatus::Pass {
            return false;
        }
        let current = self.current_coop_inventory_key();
        // Locally verified post-sync hashes are useful, but a received
        // percentage is never evidence for launching without a warning.
        if let Some(room) = self.coop_auto.guest.as_ref().filter(|room| room.peer == peer.peer_addr) {
            if room.verified_library.as_ref() == Some(&current) && self.guest_coop_readiness(room) == 100 {
                return true;
            }
        }
        !self.coop_auto.opening_inventory_changed
            && self.coop_auto.opening_inventory.as_ref() == Some(&current)
            && peer.mods_check.status == CheckStatus::Pass && peer.remote_mods.is_some()
    }

    pub(super) fn render_coop_auto_sync(&mut self, ui: &mut egui::Ui) {
        let selected = self.coop_selected_peer.and_then(|addr| self.coop_peers.iter().find(|peer| peer.peer_addr == addr));
        let original = self.coop_auto.opening_inventory.is_some() && !self.coop_auto.opening_inventory_changed;
        let normal = selected.map(|peer| {
            if original && peer.encrypted && peer.can_share_room() && peer.version_check.status == CheckStatus::Pass
                && peer.mods_check.status == CheckStatus::Pass && peer.remote_mods.is_some()
            { 100 } else if peer.can_share_room() { 55 }
            else if peer.encrypted && peer.crypto_check.status == CheckStatus::Pass { 40 }
            else { 20 }
        });
        if self.p2p_role == Some(P2pRole::Host) {
            if let Some(peer) = self.coop_selected_peer {
                let code = self.active_mod_trust_code(peer);
                let reported = self.coop_auto.progress.get(&peer).and_then(|(percent, at, identity)| {
                    (at.elapsed() < Duration::from_secs(12) && code == Some(identity.as_str())).then_some(*percent)
                });
                if let Some(percent) = reported.or(normal) {
                    draw_coop_readiness(ui, if original { percent } else { percent.min(95) });
                    if reported.is_some() { ui.weak(i18n::localize_str("由好友报告")); }
                }
                if let Some(code) = code.filter(|_| self.coop_auto_mod_sync) {
                    egui::CollapsingHeader::new(i18n::localize_str("给好友的安全码").as_ref()).show(ui, |ui| {
                        ui.label(i18n::localize_str("请用你已信任的聊天方式把安全码单独发给好友。"));
                        ui.monospace(code);
                        if pixel_chip_button(ui, "复制安全码", PixelBtnStyle::Parchment).clicked() {
                            ui.ctx().copy_text(code.to_owned());
                        }
                    });
                }
            }
            return;
        }
        let Some(mut room) = self.coop_auto.guest.take() else {
            if self.p2p_role == Some(P2pRole::Guest) && self.p2p_handle.is_some() {
                draw_coop_readiness(ui, normal.unwrap_or(0));
            }
            return;
        };
        draw_coop_readiness(ui, self.guest_coop_readiness(&room));
        if !room.hidden && self.is_admitted_coop_peer(room.peer) {
            if room.consent.is_none() {
                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                    ui.label(i18n::localize_str("继续会安装缺少的模组，并替换版本不同的模组。只在你信任房主时继续。"));
                    ui.add(egui::TextEdit::singleline(&mut room.trust_input).char_limit(80)
                        .hint_text(i18n::localize_str("输入房主单独发给你的安全码。").as_ref()));
                    let trust = self.active_mod_trust_code(room.peer).map(str::to_owned);
                    let trusted = normalized_trust_code(&room.trust_input).zip(trust.as_deref().and_then(normalized_trust_code))
                        .is_some_and(|(entered, expected)| entered == expected);
                    ui.horizontal_wrapped(|ui| {
                        let allowed = trusted && !self.is_game_running_any() && !self.profiles.active().protected;
                        if ui.add_enabled_ui(allowed, |ui| pixel_button(ui, "同意并自动对齐", PixelBtnStyle::Green)).inner.clicked() {
                            room.trust_confirmed = trust;
                            room.trust_input.clear();
                            room.consent = Some(self.auto_mod_scope());
                            self.start_coop_inventory_check(&mut room);
                        }
                        if pixel_button(ui, "取消", PixelBtnStyle::Parchment).clicked() { room.hidden = true; }
                    });
                    if self.is_game_running_any() {
                        ui.weak(i18n::localize_str("请先退出游戏，再自动对齐模组。"));
                    }
                });
            } else {
                if room.failed {
                    if let Some(detail) = room.failure_detail.as_deref() {
                        egui::CollapsingHeader::new(i18n::localize_str("连接详情").as_ref()).show(ui, |ui| { ui.label(detail); });
                    }
                    ui.weak(i18n::localize_str("自动对齐未完成，可从模组列表手动处理。"));
                    let still_same = room.consent.as_ref() == Some(&self.auto_mod_scope())
                        && room.trust_confirmed.as_deref().is_some_and(|code| Some(code) == self.active_mod_trust_code(room.peer))
                        && !self.profiles.active().protected && !self.is_game_running_any();
                    if still_same && pixel_chip_button(ui, "重试", PixelBtnStyle::Parchment).clicked() {
                        room.failed = false;
                        room.verified = None;
                        room.verified_library = None;
                        room.failure_detail = None;
                        self.start_coop_inventory_check(&mut room);
                    }
                } else if (room.scan.is_some() || room.scanned.is_some())
                    && pixel_chip_button(ui, "取消", PixelBtnStyle::Parchment).clicked()
                {
                    self.cancel_guest_auto_request(&room);
                    room.abort();
                    room.hidden = true;
                    room.consent = None;
                    room.trust_confirmed = None;
                    room.trust_input.clear();
                }
            }
        }
        self.coop_auto.guest = Some(room);
    }
}

fn draw_coop_readiness(ui: &mut egui::Ui, percent: u8) {
    ui.horizontal_wrapped(|ui| {
        let (slot, response) = ui.allocate_exact_size(Vec2::splat(62.0), Sense::hover());
        let label = format!("{} {percent}%", i18n::localize_str("联机准备度"));
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, label.clone()));
        let center = slot.center();
        let radius = 25.0;
        ui.painter().circle_stroke(center, radius, Stroke::new(4.0_f32, WOOD_BORDER));
        let pct = percent.min(100);
        if pct > 0 {
            let arc = (0..=pct).map(|i| {
                let theta = std::f32::consts::TAU * f32::from(i) / 100.0 - std::f32::consts::FRAC_PI_2;
                center + radius * Vec2::new(theta.cos(), theta.sin())
            }).collect::<Vec<_>>();
            ui.painter().add(egui::Shape::line(arc, Stroke::new(4.0_f32, JUNIMO_GREEN)));
        }
        ui.painter().text(center, Align2::CENTER_CENTER, format!("{pct}%"), egui::FontId::proportional(15.0), INK_PRIMARY);
        ui.label(i18n::localize_str("联机准备度"));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mod_dir(root: &std::path::Path, name: &str, id: &str, version: &str) -> LocalPackage {
        let path = root.join(name);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("manifest.json"), serde_json::json!({
            "Name": name, "UniqueID": id, "Version": version
        }).to_string()).unwrap();
        fs::write(path.join("assets.data"), b"test package only").unwrap();
        LocalPackage { id: id.into(), version: version.into(), path, folder: name.into(), enabled: false, modifiable: true }
    }

    fn scratch_dir() -> TempPathGuard {
        let parent = crate::util::unique_temp_path("junimo_room_app_test", "");
        fs::create_dir(&parent).unwrap();
        TempPathGuard::new(parent)
    }

    #[test]
    fn room_package_verifies_exact_version_and_never_copies_host_config() {
        let folder = scratch_dir();
        let host = mod_dir(folder.path(), "HostMod", "Test.Auto", "1.2.3");
        fs::write(host.path.join("config.json"), b"host private settings").unwrap();
        let known = coop_sync_archive::fingerprint_mod(&host.path).unwrap();
        let bytes = coop_sync_archive::pack_mod(&host.path, &known).unwrap();
        let good = AutoModOffer { unique_id: known.unique_id, version: known.version, sha256: known.sha256 };
        let staged = prepare_received_package(good.clone(), bytes.clone()).unwrap();
        assert!(staged.dir.join("manifest.json").is_file());
        assert!(!staged.dir.join("config.json").exists());
        assert!(staged.unpacked_bytes > 0);
        assert!(prepare_received_package(AutoModOffer { version: "9.9.9".into(), ..good }, bytes).is_err());
    }

    #[test]
    fn exact_disabled_files_enable_but_replacement_and_extra_behave_differently() {
        let folder = scratch_dir();
        let host = mod_dir(folder.path(), "Host", "Test.First", "2.0.0");
        let exact = mod_dir(folder.path(), "Exact", "Test.First", "2.0.0");
        fs::copy(host.path.join("manifest.json"), exact.path.join("manifest.json")).unwrap();
        let old = mod_dir(folder.path(), "Old", "Test.First", "1.0.0");
        let mut extra = mod_dir(folder.path(), "Extra", "Test.Extra", "1.0.0");
        extra.enabled = true;
        let f = coop_sync_archive::fingerprint_mod(&host.path).unwrap();
        let offer = AutoModOffer { unique_id: f.unique_id, version: f.version, sha256: f.sha256 };
        let initial = scan_and_plan(vec![offer.clone()], vec![exact, extra]);
        assert_eq!(initial.plan.items[0].action, SyncAction::Enable { local_index: 0 });
        assert_eq!(initial.plan.enabled_extra_local_indices, vec![1]);
        let update = scan_and_plan(vec![offer], vec![old]);
        assert!(matches!(update.plan.items[0].action, SyncAction::Transfer {
            replace_local_index: Some(0), reason: coop_sync::TransferReason::VersionDiffers,
        }));
    }
}
