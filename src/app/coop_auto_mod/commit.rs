//! One owned transaction outlives the room that requested it. The UI never
//! waits on the install lock. Only the UI may grant the one-shot final permit.
use super::*;
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};

const CANCELLED: &str = "Room Mod preparation cancelled.";

struct LibraryUpdate {
    enabled: Vec<String>,
    mods: Vec<ModEntry>,
    weights: Vec<(String, f64)>,
    conflicts: Vec<ModConflict>,
    directory_key: u64,
}

enum Event {
    Publish(mpsc::Sender<()>),
    Finished(Result<Box<LibraryUpdate>, String>),
}

pub(super) struct Pending {
    peer: SocketAddr,
    code: String,
    scope: ProfileScope,
    profiles: ProfileStore,
    inventory: Vec<(String, bool, String, u64)>,
    pub(super) plan: SyncPlan,
    last_report: Instant,
    rx: Receiver<Event>,
    cancelled: Arc<AtomicBool>,
    pub(super) publishing: bool,
}

impl Pending {
    pub(super) fn cancel(&self) {
        if !self.publishing {
            self.cancelled.store(true, Ordering::Release);
        }
    }

    fn local_scope_matches(&self, app: &JunimoApp) -> bool {
        self.scope == app.auto_mod_scope() && self.profiles == app.profiles
            && !app.profiles.active().protected
    }

    fn same_room(&self, app: &JunimoApp) -> bool {
        app.p2p_handle.is_some()
            && app.p2p_role == Some(P2pRole::Guest)
            && app.active_mod_trust_code(self.peer) == Some(self.code.as_str())
            && app.coop_auto.guest.as_ref().is_some_and(|room| {
                !room.failed && room.peer == self.peer
                    && room.consent.as_ref() == Some(&self.scope)
                    && room.trust_confirmed.as_ref() == Some(&self.code)
            })
    }
}

struct Work {
    library: PathBuf,
    profile_file: PathBuf,
    profiles: ProfileStore,
    elsewhere: HashSet<String>,
    items: Vec<coop_sync::SyncItem>,
    entries: Vec<LocalPackage>,
    original: Vec<Option<ModFingerprint>>,
    staged: Vec<StagedPackage>,
    offers: Vec<AutoModOffer>,
    enable_only: Vec<String>,
    cancelled: Arc<AtomicBool>,
}

fn verify_profile_file(path: &Path, before: &ProfileStore) -> Result<(), String> {
    match fs::read(path) {
        Ok(data) if serde_json::from_slice::<ProfileStore>(&data).as_ref().ok() == Some(before) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound && *before == ProfileStore::default() => Ok(()),
        _ => Err("The saved profile changed during preparation.".into()),
    }
}

impl Work {
    fn run(self, events: &mpsc::Sender<Event>) -> Result<Box<LibraryUpdate>, String> {
        let Self { library, profile_file, mut profiles, elsewhere, items, entries, original, staged, offers, enable_only, cancelled } = self;
        let check_cancel = || {
            if cancelled.load(Ordering::Acquire) { Err(CANCELLED.to_string()) } else { Ok(()) }
        };
        check_cancel()?;
        verify_profile_file(&profile_file, &profiles)?;
        let fingerprints = staged.iter().map(|entry| fingerprint(&entry.offer)).collect::<Vec<_>>();
        let mut folders = Vec::with_capacity(staged.len());
        for (entry, expected_source) in staged.iter().zip(&fingerprints) {
            let index = offers.iter().position(|offer| offer == &entry.offer)
                .ok_or("Unexpected Mod package.")?;
            let instruction = items.iter().find(|item| item.host_index == index)
                .ok_or("Unexpected Mod package.")?;
            let SyncAction::Transfer { replace_local_index, .. } = instruction.action else {
                return Err("Unexpected Mod action.".into());
            };
            if replace_local_index.is_none() && elsewhere.contains(expected_source.unique_id.as_str()) {
                return Err("Another profile already references this Mod folder.".into());
            }
            let expected_previous = replace_local_index.map(|index| {
                let prior = &entries[index];
                if elsewhere.contains(&prior.folder.to_ascii_lowercase()) {
                    return Err("A different profile now uses this Mod.");
                }
                let fingerprint = original[index].as_ref().ok_or("Missing original Mod fingerprint.")?;
                Ok((prior.path.as_path(), fingerprint))
            }).transpose()?;
            folders.push(crate::mods::VerifiedCoopFolder {
                source: &entry.dir,
                name: expected_source.unique_id.as_str(),
                expected_source,
                expected_previous,
            });
        }

        let before = profiles.clone();
        crate::mods::install_verified_coop_folders_guarded(&folders, &library, check_cancel, || {
            // Called under the same lock as placement, after copying and history.
            check_cancel()?;
            for item in &items {
                if let SyncAction::Enable { local_index } = item.action {
                    check_cancel()?;
                    let expected = &entries[local_index];
                    if elsewhere.contains(&expected.folder.to_ascii_lowercase()) {
                        return Err("A different profile now uses this Mod.".into());
                    }
                    if original[local_index].as_ref() != Some(&coop_sync_archive::fingerprint_mod(&expected.path)?) {
                        return Err("The local Mod changed during preparation.".into());
                    }
                }
            }
            check_cancel()?;
            let (grant, reply) = mpsc::channel();
            events.send(Event::Publish(grant)).map_err(|_| CANCELLED)?;
            reply.recv_timeout(Duration::from_secs(20)).map_err(|_| CANCELLED)?;
            check_cancel()?;
            if crate::process_ctrl::is_stardew_process_running() {
                return Err("Close the game before syncing mods.".into());
            }
            verify_profile_file(&profile_file, &before)
        }, |installed| {
            // Save once, while rollback is still possible. Never look up a new
            // active profile from the process: this is the exact approved copy.
            let list = &mut profiles.active_mut().enabled_mods;
            for folder in enable_only.iter().chain(installed) {
                list.retain(|name| !name.eq_ignore_ascii_case(folder));
                list.push(folder.clone());
            }
            verify_profile_file(&profile_file, &before)?;
            profiles.save_at(&profile_file).map_err(|e| e.to_string())
        })?;
        drop(staged);

        // reload_mods() walks the library, estimates sizes and parses content.json.
        // Deliver those results to the main thread instead of repeating that work.
        let enabled = profiles.active().enabled_mods.clone();
        let directory_key = crate::mods::compute_mods_dir_fingerprint(&library);
        let mods = scan_library_mods(&library, &enabled);
        Ok(Box::new(LibraryUpdate {
            enabled, directory_key, weights: estimate_mod_load_weights(&mods, 8),
            conflicts: detect_mod_conflicts(&mods), mods,
        }))
    }
}

impl CoopAutoMods {
    pub(in crate::app) fn writing(&self) -> bool {
        self.commit.is_some()
    }
}

impl JunimoApp {
    fn other_mod_operation(&self) -> bool {
        self.exit_gate.closing || self.exit_gate.pending.is_some()
            || self.pending_second_launch_at.is_some()
            || self.smapi_proc.is_some() || self.smapi_proc_second.is_some()
            || self.save_migration.writing() || self.cloud_sync_rx.is_some()
            || self.nexus_rx.is_some() || self.install_rx.is_some()
            || self.collection_import_rx.is_some() || self.collection_worker_rx.is_some()
            || self.p2p_transfer_progress.as_ref().is_some_and(|(_, _, ratio, sending)| !sending && *ratio < 1.0)
    }

    pub(super) fn start_commit(&mut self, room: &mut GuestAutoSync, profile_file: PathBuf) -> Result<(), String> {
        let scan = room.scanned.take().ok_or("No verified local Mod inventory.")?;
        let scope = room.consent.clone().ok_or(CANCELLED)?;
        let code = room.trust_confirmed.clone().ok_or(CANCELLED)?;
        if self.coop_auto.writing() || self.other_mod_operation()
            || self.p2p_role != Some(P2pRole::Guest) || self.p2p_handle.is_none()
            || scope != self.auto_mod_scope() || self.profiles.active().protected
            || self.profiles.active().id != scope.profile || room.failed
            || self.active_mod_trust_code(room.peer) != Some(code.as_str())
            || scan.captured_ui_inventory != self.current_coop_inventory_key()
        {
            return Err(CANCELLED.into());
        }
        let (tx, rx) = mpsc::channel();
        let job = Pending {
            peer: room.peer, code, scope, profiles: self.profiles.clone(),
            inventory: scan.captured_ui_inventory, plan: scan.plan, last_report: Instant::now(), rx,
            cancelled: Arc::new(AtomicBool::new(false)), publishing: false,
        };
        let work = Work {
            library: job.scope.library.clone(), profile_file, profiles: job.profiles.clone(),
            elsewhere: self.mod_dirs_used_by_other_profiles(), items: job.plan.items.clone(),
            entries: scan.entries, original: scan.fingerprints,
            staged: std::mem::take(&mut room.staged), offers: room.offers.clone(),
            enable_only: std::mem::take(&mut room.enable_only),
            cancelled: job.cancelled.clone(),
        };
        thread::Builder::new().name("coop-mod-commit".into()).spawn(move || {
            let _ = tx.send(Event::Finished(work.run(&tx)));
        }).map_err(|err| err.to_string())?;
        self.coop_auto.commit = Some(job);
        self.sync_native_game_exit_guard();
        Ok(())
    }

    pub(in crate::app) fn poll_coop_commit(&mut self, ctx: &egui::Context) {
        // Host expires stale reports after 12 s. Keep reporting only the
        // verified fraction, even if a large copy spans several intervals.
        if let (Some(job), Some(room), Some(handle)) = (&self.coop_auto.commit, &self.coop_auto.guest, &self.p2p_handle) {
            if job.last_report.elapsed() >= Duration::from_secs(5) && job.same_room(self) {
                handle.send_auto_sync_progress(room.peer, self.guest_coop_readiness(room));
                if let Some(job) = &mut self.coop_auto.commit { job.last_report = Instant::now(); }
            }
        }
        let Some(mut job) = self.coop_auto.commit.take() else { return };
        ctx.request_repaint_after(Duration::from_millis(60));
        if !job.publishing && (!job.same_room(self) || !job.local_scope_matches(self) || self.other_mod_operation()) {
            job.cancel();
        }
        let result = match job.rx.try_recv() {
            Ok(Event::Publish(grant)) => {
                if !job.cancelled.load(Ordering::Acquire)
                    && self.current_coop_inventory_key() == job.inventory
                {
                    job.publishing = grant.send(()).is_ok();
                }
                self.coop_auto.commit = Some(job);
                return;
            }
            Ok(Event::Finished(result)) => result,
            Err(mpsc::TryRecvError::Empty) => {
                self.coop_auto.commit = Some(job);
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => Err("The Mod worker stopped.".into()),
        };

        let current = job.same_room(self);
        let outcome = match result {
            Ok(update) if job.publishing && job.local_scope_matches(self) => {
                let LibraryUpdate { enabled, mods, weights, conflicts, directory_key } = *update;
                self.profiles.active_mut().enabled_mods = enabled;
                self.mods_dir_fingerprint = directory_key;
                self.last_mods_watch_at = Instant::now();
                self.apply_library_snapshot(mods, weights, conflicts);
                Ok(())
            }
            Ok(_) => Err("The active Mod library changed.".to_owned()),
            Err(e) => Err(e),
        };
        if let Some(mut room) = self.coop_auto.guest.take() {
            if current {
                match outcome {
                    Ok(()) => {
                        // A commit is not proof of readiness. Recheck the actual files.
                        room.verified = Some(job.plan);
                        self.start_coop_inventory_check(&mut room);
                    }
                    Err(detail) => {
                        room.failure_detail = Some(detail);
                        room.abort();
                    }
                }
            } else if room.consent.is_some() {
                room.abort();
            }
            self.coop_auto.guest = Some(room);
        }
        self.sync_native_game_exit_guard();
        ctx.request_repaint();
    }

    pub(in crate::app) fn block_while_applying_mods(&mut self) -> bool {
        if !self.coop_auto.writing() { return false; }
        self.set_status(i18n::localize_str("正在对齐模组，请稍候。"), false);
        true
    }

    /// Show one responsive, cancellable preparation step. Do not process stale
    /// native shortcuts or execute a queued launch as soon as the job finishes.
    pub(in crate::app) fn render_coop_commit(&mut self, ctx: &egui::Context) {
        let Some(job) = self.coop_auto.commit.as_ref() else { return };
        ctx.request_repaint_after(Duration::from_millis(60));
        egui::CentralPanel::default().frame(Frame::new().fill(DESK_BG)).show(ctx, |ui| {
            paint_desk_pattern(ui);
            egui::Area::new(egui::Id::new("coop_mod_commit"))
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width((ctx.screen_rect().width() - 48.).clamp(1., 352.));
                    stardew_panel(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            junimo_spinner(ui, 24.);
                            ui.label(i18n::localize_str("正在对齐模组，请稍候。"));
                        });
                        if !job.publishing && !job.cancelled.load(Ordering::Acquire)
                            && pixel_chip_button(ui, "取消", PixelBtnStyle::Parchment).clicked() {
                            job.cancel();
                        }
                    });
                });
        });
    }
}
