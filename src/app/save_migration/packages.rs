//! A second, optional exchange, not attachments inside the save. No remote
//! file names or destination paths, and no implicit install from save consent.
use super::*;
use crate::coop_sync_archive::{fingerprint_mod, ModFingerprint};
use crate::save_mod_package::{self as package, Selection};

const PREFIX: &str = "JBOXMD01-";
/// Real save folders require a non-zero game ID (see save_bundle::identity).
/// A legacy peer also fails closed: this is not a save payload.
fn marker(digest: &[u8; 32], index: usize) -> String {
    format!(
        "{PREFIX}{}-{index}_0",
        crate::coop_crypto::hex_encode(digest)
    )
}
pub(super) fn reserved(label: &str) -> bool {
    label.starts_with(PREFIX) && label.ends_with("_0")
}

#[derive(Clone)]
pub(super) struct Binding {
    target: Target,
    digest: [u8; 32],
    items: Vec<ModRef>,
    sender: bool,
    pub(super) ready: bool,
    expires: Instant,
    scope: (Option<PathBuf>, String, PathBuf, Option<PrimarySaveEntry>),
    done: HashSet<usize>,
}
impl Binding {
    pub(super) fn new(
        app: &JunimoApp,
        target: Target,
        digest: [u8; 32],
        items: Vec<ModRef>,
        sender: bool,
    ) -> Option<Self> {
        if sender && items.is_empty() {
            return None;
        }
        Some(Self {
            target,
            digest,
            items,
            sender,
            ready: false,
            expires: Instant::now() + Duration::from_secs(1800),
            scope: scope(app),
            done: HashSet::new(),
        })
    }
    pub(super) fn set_items(&mut self, items: Vec<ModRef>) {
        self.items = items;
    }
    pub(super) fn peer(&self) -> SocketAddr {
        self.target.peer
    }
    pub(super) fn current(&self, m: &Migration, app: &JunimoApp) -> bool {
        let now = scope(app);
        self.expires > Instant::now()
            && m.valid(app, self.target.peer, &self.target.code)
            && self.scope.0 == now.0
            && self.scope.1 == now.1
            && self.scope.2 == now.2
            && (!self.sender || self.scope.3 == now.3)
    }
    pub(super) fn matches_save(&self, o: &Offer) -> bool {
        self.target.matches(o) && self.digest == o.digest
    }
    pub(super) fn index(&self, o: &Offer) -> Option<usize> {
        if !self.ready || !self.target.matches(o) {
            return None;
        }
        let i = o
            .label
            .strip_prefix(PREFIX)?
            .strip_suffix("_0")?
            .rsplit_once('-')?
            .1
            .parse::<usize>()
            .ok()?;
        (i < self.items.len() && !self.done.contains(&i) && o.label == marker(&self.digest, i))
            .then_some(i)
    }
    pub(super) fn incoming(&self, o: &Offer) -> bool {
        !self.sender && self.index(o).is_some()
    }
    pub(super) fn title(&self, o: &Offer) -> Option<String> {
        let entry = &self.items[self.index(o)?];
        Some(format!("{} · {}", entry.id, entry.version))
    }
    fn selection(&self, i: usize) -> Option<(&str, &str)> {
        let entry = self.items.get(i)?;
        Some((&entry.id, &entry.version))
    }
    pub(super) fn check(&self, o: &Offer, bytes: Vec<u8>) -> Option<ResultData> {
        let i = self.index(o)?;
        if self.sender || bytes.len() != o.size || crate::coop_crypto::sha256(&bytes) != o.digest {
            return None;
        }
        let selection = Selection {
            digest: self.digest,
            refs: &[self.selection(i)?],
        };
        package::inspect(&selection, bytes)
            .ok()
            .map(|p| ResultData::ModChecked(i, p))
    }
    pub(super) fn complete(&mut self, i: usize) {
        self.done.insert(i);
    }
    fn installed(&self, app: &JunimoApp, i: usize) -> Option<PathBuf> {
        let (id, version) = self.selection(i)?;
        let mut matching = app
            .mods
            .iter()
            .filter(|m| m.unique_ids.iter().any(|s| s.eq_ignore_ascii_case(id)));
        let m = matching.next()?;
        (matching.next().is_none()
            && m.enabled
            && m.unique_ids.len() == 1
            && m.version == version
            && app.profiles.active().enabled_mods.contains(&m.dir_name)
            && m.path.parent() == Some(app.library_dir.as_path()))
        .then(|| m.path.clone())
    }
}

fn vacant_library(app: &JunimoApp, fp: &ModFingerprint) -> bool {
    let id = &fp.unique_id;
    // A stale profile entry could cause a newly added folder to be silently
    // enabled on next launch. Never install into the game's live Mods folder.
    if app.profiles.profiles.iter().any(|p| {
        p.enabled_mods
            .iter()
            .any(|d| d.trim_start_matches('.').eq_ignore_ascii_case(id))
    }) || app
        .mods
        .iter()
        .any(|m| m.unique_ids.iter().any(|s| s.eq_ignore_ascii_case(id)))
        || app.coop_auto_mod_sync
    {
        return false;
    }
    let Ok(lib) = app.library_dir.canonicalize() else {
        return false;
    };
    !app.config
        .games
        .iter()
        .map(|g| g.game_dir.join("Mods"))
        .chain(app.paths.mods_dir.iter().cloned())
        .chain(app.config.all_save_roots())
        .any(|p| {
            let root = p.canonicalize().unwrap_or(p);
            lib.starts_with(&root) || root.starts_with(&lib)
        })
}

impl Migration {
    pub(super) fn finish_package(&mut self, i: usize, key: &str) {
        if let Some(b) = &mut self.binding {
            b.complete(i);
        }
        self.stage = Stage::Idle;
        self.notice = Some(msg(key));
        self.confirmed = false;
    }
    pub(super) fn choose_package(&mut self, app: &JunimoApp, i: usize, clean: PathBuf) {
        let Some(b) = self
            .binding
            .as_ref()
            .filter(|b| b.ready && b.sender && b.current(self, app))
        else {
            return;
        };
        let Some(installed) = b.installed(app, i) else {
            return;
        };
        let excluded = app
            .config
            .libraries
            .iter()
            .map(|l| l.path.clone())
            .chain(app.config.games.iter().map(|g| g.game_dir.join("Mods")))
            .chain(app.paths.mods_dir.iter().cloned())
            .chain(std::iter::once(app.library_dir.clone()))
            .chain(app.config.all_save_roots())
            .collect::<Vec<_>>();
        self.confirmed = false;
        self.notice = None;
        self.stage = Stage::ModTask(work(move || {
            let original = clean.canonicalize().ok()?;
            if !clean.join("manifest.json").is_file()
                || excluded
                    .into_iter()
                    .filter_map(|p| p.canonicalize().ok())
                    .any(|p| original.starts_with(&p) || p.starts_with(&original))
            {
                return None;
            }
            let fp = fingerprint_mod(&clean).ok()?;
            if fingerprint_mod(&installed).ok()? != fp {
                return None;
            }
            Some(ResultData::ModSource(i, clean, fp))
        }));
    }
    pub(super) fn package_home(&mut self, app: &JunimoApp, ui: &mut egui::Ui) {
        let Some(b) = self.binding.as_ref() else {
            return;
        };
        ui.strong(msg("传送模组文件"));
        ui.label(display_peer(app, b.target.peer));
        if b.sender {
            ui.label(msg("请等对方导入存档后再发送。"));
            let mut selected = None;
            egui::ScrollArea::vertical()
                .id_salt("migration_packages")
                .max_height(145.)
                .show(ui, |ui| {
                    for (i, item) in b.items.iter().enumerate() {
                        if b.done.contains(&i) {
                            continue;
                        }
                        ui.push_id(i, |ui| {
                            ui.label(format!("{} · {}", item.id, item.version));
                            if b.installed(app, i).is_none() {
                                ui.label(msg("没有可核对的原版文件，无法传送此模组。"));
                            } else if ui.button(msg("选择解压后的原版模组文件夹")).clicked()
                            {
                                selected = Some(i);
                            }
                        });
                    }
                });
            if let Some(i) = selected {
                if let Some(clean) = rfd::FileDialog::new().pick_folder() {
                    self.choose_package(app, i, clean);
                }
                return;
            }
        }
        if button(ui, "结束传送", true) {
            self.binding = None;
            self.notice = None;
            self.confirmed = false;
        }
    }
    pub(super) fn review_package(&mut self, app: &JunimoApp, ui: &mut egui::Ui) {
        let Some(b) = self
            .binding
            .as_ref()
            .filter(|b| b.ready && b.current(self, app))
        else {
            self.failed();
            return;
        };
        ui.label(display_peer(app, b.target.peer));
        match &self.stage {
            Stage::ModSource(i, path, fp) => {
                ui.strong(format!("{} · {}", fp.unique_id, fp.version));
                ui.label(path.display().to_string());
                ui.monospace(&fp.sha256);
                ui.checkbox(
                    &mut self.confirmed,
                    msg("我已核对文件，不含个人数据，并有权分享。"),
                );
                if button(ui, "传送模组文件", self.confirmed) && self.confirmed {
                    self.confirmed = false;
                    let Some(installed) = b.installed(app, *i) else {
                        self.failed();
                        return;
                    };
                    if blocked(app) {
                        self.notice = Some(msg("请先关闭游戏并等待同步完成。"));
                        return;
                    }
                    let (i, clean, fp, b) = (*i, path.clone(), fp.clone(), b.clone());
                    self.stage = Stage::ModTask(work(move || {
                        let selection = Selection {
                            digest: b.digest,
                            refs: &[b.selection(i)?],
                        };
                        let bytes =
                            package::prepare(&selection, &installed, &clean, &fp, true).ok()?;
                        let digest = crate::coop_crypto::sha256(&bytes);
                        Some(ResultData::ModPacked(i, bytes, digest))
                    }));
                    return;
                }
            }
            Stage::ModReview(_, p) => {
                let fp = p.identity();
                ui.strong(format!("{} · {}", fp.unique_id, fp.version));
                ui.monospace(&fp.sha256);
                ui.label(app.library_dir.display().to_string());
                ui.label(msg("模组可能运行代码，请仅安装可信文件。"));
                let free = vacant_library(app, fp);
                if !free {
                    ui.label(msg("该模组已存在或目标不可用，未安装。"));
                }
                if button(ui, "仅安装缺失的模组，不启用", free) && free {
                    if blocked(app) {
                        self.notice = Some(msg("请先关闭游戏并等待同步完成。"));
                        return;
                    }
                    let Stage::ModReview(i, p) = std::mem::take(&mut self.stage) else {
                        return;
                    };
                    let approved = p.identity().clone();
                    let lib = app.library_dir.clone();
                    let b = b.clone();
                    crate::macos_menu::set_managed_game_running(true);
                    self.stage = Stage::Writing(work(move || {
                        let selection = Selection {
                            digest: b.digest,
                            refs: &[b.selection(i)?],
                        };
                        Some(ResultData::ModInstalled(
                            i,
                            p.install_missing(&selection, &lib, Some(&approved)).is_ok(),
                        ))
                    }));
                    return;
                }
            }
            _ => return,
        }
        if back(ui) {
            self.stage = Stage::Idle;
            self.confirmed = false;
        }
    }
    pub(super) fn offer_package(
        &mut self,
        app: &JunimoApp,
        i: usize,
        bytes: Vec<u8>,
        digest: [u8; 32],
    ) {
        let Some(b) = self
            .binding
            .as_ref()
            .filter(|b| b.ready && b.sender && b.current(self, app))
        else {
            self.failed();
            return;
        };
        let label = marker(&b.digest, i);
        let t = b.target.clone();

        if b.installed(app, i).is_some()
            && !blocked(app)
            && app
                .p2p_handle
                .as_ref()
                .is_some_and(|h| h.offer_save(t.peer, &t.code, label.clone(), bytes))
        {
            self.stage = Stage::Pending(t, label, Instant::now(), digest);
        } else {
            self.failed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn incoming_must_match_live_peer_session_save_and_unconsumed_mod() {
        let app = JunimoApp::new(&eframe::CreationContext::_new_kittest(
            egui::Context::default(),
        ));
        let peer = "127.0.0.1:33009".parse().unwrap();
        let mut b = Binding::new(
            &app,
            Target {
                peer,
                code: "123".into(),
            },
            [9; 32],
            vec![ModRef {
                id: "Test.Mod".into(),
                version: "1".into(),
            }],
            false,
        )
        .unwrap();
        let o = Offer {
            peer,
            code: "123".into(),
            ticket: 99,
            label: marker(&[9; 32], 0),
            size: 412,
            digest: [7; 32],
        };
        assert!(!b.incoming(&o));
        b.ready = true;
        assert!(b.incoming(&o));
        for bad in [
            Offer {
                peer: "127.0.0.1:33010".parse().unwrap(),
                ..o.clone()
            },
            Offer {
                code: "456".into(),
                ..o.clone()
            },
            Offer {
                label: marker(&[0; 32], 0),
                ..o.clone()
            },
            Offer {
                label: marker(&[9; 32], 1),
                ..o.clone()
            },
        ] {
            assert!(!b.incoming(&bad));
        }
        b.complete(0);
        assert!(!b.incoming(&o));
    }
    #[test]
    fn package_marker_cannot_be_a_save_name() {
        let name = marker(&[0; 32], 511);
        assert!(reserved(&name));
        assert_eq!(name.rsplit_once('_').unwrap().1, "0");
        assert!(!reserved("JBOXMD01-Farm_120"));
        assert!(!reserved("Test_0"));
    }
}
