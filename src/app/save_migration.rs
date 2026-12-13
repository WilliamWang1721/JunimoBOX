//! One transfer at a time. Only an explicit Import writes anything to the save library.
use super::*;
mod packages;
use crate::p2p::save_transfer::{Event, Offer};
use crate::primary_save::PrimarySaveEntry;
use crate::save_bundle::{self, ModRef, Summary};
use packages::{reserved, Binding};
use std::net::SocketAddr;

#[derive(Clone, PartialEq, Eq)]
struct Target {
    peer: SocketAddr,
    code: String,
}
impl Target {
    fn matches(&self, o: &Offer) -> bool {
        self.peer == o.peer && self.code == o.code
    }
}
struct Preview {
    data: Vec<u8>,
    summary: Summary,
    root: Option<PathBuf>,
}
enum ResultData {
    Packed(Vec<u8>, Vec<ModRef>, [u8; 32]),
    ModSource(usize, PathBuf, crate::coop_sync_archive::ModFingerprint),
    ModPacked(usize, Vec<u8>, [u8; 32]),
    ModChecked(usize, crate::save_mod_package::Preview),
    ModInstalled(usize, bool),
    Checked(Preview),
    Imported(PathBuf),
    Retry(Preview, bool),
}
type Task = Receiver<Option<ResultData>>;
fn work(f: impl FnOnce() -> Option<ResultData> + Send + 'static) -> Task {
    let (tx, rx) = mpsc::sync_channel(1);
    thread::spawn(move || {
        let _ = tx.send(f());
    });
    rx
}
#[derive(Default)]
enum Stage {
    #[default]
    Idle,
    Packing(Target, PrimarySaveEntry, Task),
    Pending(Target, String, Instant, [u8; 32]),
    ModSource(usize, PathBuf, crate::coop_sync_archive::ModFingerprint),
    ModTask(Task),
    ModReview(usize, crate::save_mod_package::Preview),
    Prompt(Offer),
    Transfer(Offer, bool, u8),
    Checking(Task),
    Review(Preview),
    Writing(Task),
}
impl Stage {
    fn network_peer(&self) -> Option<SocketAddr> {
        match self {
            Self::Packing(t, ..) | Self::Pending(t, ..) => Some(t.peer),
            Self::Prompt(o) | Self::Transfer(o, ..) => Some(o.peer),
            _ => None,
        }
    }
    fn matches_failure(&self, peer: SocketAddr, ticket: u64) -> bool {
        match self {
            Self::Pending(t, ..) => t.peer == peer && ticket == 0,
            Self::Prompt(o) | Self::Transfer(o, ..) => o.peer == peer && o.ticket == ticket,
            _ => false,
        }
    }
}
#[derive(Default)]
pub(super) struct Migration {
    open: bool,
    peers: HashMap<SocketAddr, String>,
    selected: Option<Target>,
    confirmed: bool,
    mods: HashSet<(String, String)>,
    stage: Stage,
    binding: Option<Binding>,
    notice: Option<String>,
    // Never reuse a checked list or consent after a save/profile switch.
    scope: Option<(Option<PathBuf>, String, PathBuf, Option<PrimarySaveEntry>)>,
    deadline: Option<Instant>,
}
impl Migration {
    pub(super) fn reset_room(&mut self) {
        self.clear_binding();
        self.peers.clear();
        self.scope = None;
        self.deadline = None;
        self.selected = None;
        self.mods.clear();
        self.confirmed = false;
        if self.stage.network_peer().is_some() {
            self.failed();
        }
    }
    pub(super) fn writing(&self) -> bool {
        matches!(self.stage, Stage::Writing(_))
    }
    fn departed(&mut self, peer: SocketAddr) {
        if self.binding.as_ref().is_some_and(|b| b.peer() == peer) {
            self.clear_binding();
        }
        self.peers.remove(&peer);
        if self.selected.as_ref().is_some_and(|t| t.peer == peer) {
            self.selected = None;
            self.confirmed = false;
            self.mods.clear();
        }
        if self.stage.network_peer() == Some(peer) {
            self.failed();
        }
    }
    fn clear_binding(&mut self) {
        if self.binding.take().is_some_and(|b| b.ready) && !self.writing() {
            self.stage = Stage::Idle;
            self.notice = Some(msg("传送已结束，请重新发送存档。"));
            self.confirmed = false;
        }
    }
    fn failed(&mut self) {
        if self.binding.as_ref().is_some_and(|b| b.ready) {
            self.notice = Some(msg(if matches!(self.stage, Stage::ModTask(_)) {
                "没有可核对的原版文件，无法传送此模组。"
            } else {
                "模组传送未完成，请重试。"
            }));
            self.confirmed = false;
            self.stage = Stage::Idle;
            return;
        }
        self.binding = None;
        self.stage = Stage::Idle;
        self.confirmed = false;
        self.notice = Some(msg("传送未完成，原存档未改动。"));
    }
    fn valid(&self, app: &JunimoApp, peer: SocketAddr, code: &str) -> bool {
        app.p2p_handle.is_some()
            && self
                .peers
                .get(&peer)
                .is_some_and(|c| !c.is_empty() && c == code)
            && app
                .coop_peers
                .iter()
                .any(|p| p.peer_addr == peer && p.can_share_room())
    }
    fn process(&mut self, app: &mut JunimoApp, event: Event) {
        match event {
            Event::Ready { peer, code } => {
                if self.peers.get(&peer) != Some(&code) {
                    self.departed(peer);
                    self.peers.insert(peer, code);
                }
            }
            Event::Departed { peer } => self.departed(peer),
            Event::Sending(o) => {
                if matches!(&self.stage,Stage::Pending(t,label,_,digest) if t.matches(&o)&& &o.label==label && o.digest==*digest)
                    && self.valid(app, o.peer, &o.code)
                {
                    self.stage = Stage::Transfer(o, true, 0);
                    self.deadline = Some(Instant::now() + Duration::from_secs(910));
                } else if let Some(h) = &app.p2p_handle {
                    h.cancel_save(&o);
                }
            }
            Event::Offered(o) => {
                if matches!(self.stage, Stage::Idle)
                    && self.valid(app, o.peer, &o.code)
                    && if reserved(&o.label) {
                        self.binding
                            .as_ref()
                            .is_some_and(|b| b.current(self, app) && b.incoming(&o))
                    } else {
                        self.binding.is_none()
                    }
                    && o.size > 0
                    && o.size <= save_bundle::MAX_BYTES
                {
                    let is_mod = reserved(&o.label);
                    self.stage = Stage::Prompt(o);
                    self.deadline = Some(Instant::now() + Duration::from_secs(125));
                    self.confirmed = false;
                    self.selected = None;
                    self.notice = None;
                    self.open = true;
                    app.set_status(
                        msg(if is_mod {
                            "收到模组，请到存档备份确认。"
                        } else {
                            "收到存档邀请，请到存档备份确认。"
                        }),
                        false,
                    );
                } else if !matches!(&self.stage,Stage::Prompt(old)|Stage::Transfer(old,..) if *old==o)
                {
                    if let Some(h) = &app.p2p_handle {
                        h.cancel_save(&o);
                    }
                }
            }
            Event::Progress {
                offer,
                percent,
                sending,
            } => {
                if let Stage::Transfer(o, dir, n) = &mut self.stage {
                    if *o == offer && *dir == sending {
                        *n = (*n).max(percent.min(100));
                    }
                }
            }
            Event::Delivered(o) => {
                if matches!(&self.stage,Stage::Transfer(sent,true,_) if sent==&o) {
                    if reserved(&o.label) {
                        if let Some(i) = self.binding.as_ref().and_then(|b| b.index(&o)) {
                            self.finish_package(i, "模组已送达，等待对方确认安装。");
                        } else {
                            self.failed();
                        }
                        return;
                    }
                    if let Some(b) = &mut self.binding {
                        b.ready = b.matches_save(&o);
                    }
                    self.stage = Stage::Idle;
                    self.notice = Some(msg("对方已收到，需在对方设备上确认导入。"));
                }
            }
            Event::Failed { peer, ticket, .. } => {
                if self.stage.matches_failure(peer, ticket) {
                    self.failed();
                }
            }
            Event::Received { offer, bytes } => {
                if matches!(&self.stage,Stage::Transfer(o,false,_) if o==&offer)
                    && self.valid(app, offer.peer, &offer.code)
                {
                    if reserved(&offer.label) {
                        if let Some(b) = self
                            .binding
                            .clone()
                            .filter(|b| b.current(self, app) && b.incoming(&offer))
                        {
                            self.stage = Stage::Checking(work(move || b.check(&offer, bytes)));
                        } else {
                            self.failed();
                        }
                        return;
                    }
                    self.binding = Binding::new(
                        app,
                        Target {
                            peer: offer.peer,
                            code: offer.code.clone(),
                        },
                        offer.digest,
                        Vec::new(),
                        false,
                    );
                    self.stage = Stage::Checking(work(move || {
                        check(&offer, bytes).map(ResultData::Checked)
                    }));
                }
            }
        }
    }
    fn poll(&mut self, app: &mut JunimoApp, ctx: &egui::Context) {
        if app.p2p_handle.is_none() {
            self.reset_room();
        }
        if self.binding.as_ref().is_some_and(|b| !b.current(self, app)) {
            if let Stage::Prompt(o) | Stage::Transfer(o, ..) = &self.stage {
                if let Some(h) = &app.p2p_handle {
                    h.cancel_save(o);
                }
            }
            self.clear_binding();
        }
        for _ in 0..32 {
            let Some(ev) = app.p2p_handle.as_ref().and_then(|h| h.poll_save_event()) else {
                break;
            };
            self.process(app, ev);
        }
        if let Some(peer) = self.stage.network_peer() {
            if !app
                .coop_peers
                .iter()
                .any(|p| p.peer_addr == peer && p.can_share_room())
            {
                self.departed(peer);
            }
        }
        // A full notification queue must not strand this panel indefinitely.
        if let Stage::Prompt(o) | Stage::Transfer(o, ..) = &self.stage {
            if self
                .deadline
                .is_some_and(|deadline| Instant::now() >= deadline)
            {
                if let Some(h) = &app.p2p_handle {
                    h.cancel_save(o);
                }
                self.failed();
                return;
            }
        }
        let task = match &self.stage {
            Stage::Packing(_, _, task)
            | Stage::ModTask(task)
            | Stage::Checking(task)
            | Stage::Writing(task) => task,
            Stage::Pending(_, _, at, _) if at.elapsed() > Duration::from_secs(15) => {
                self.failed();
                return;
            }
            _ => return,
        };
        let data = match task.try_recv() {
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(80));
                return;
            }
            Ok(Some(v)) => v,
            _ => {
                self.failed();
                return;
            }
        };
        match data {
            ResultData::ModSource(i, path, fp) => {
                self.stage = Stage::ModSource(i, path, fp);
            }
            ResultData::ModPacked(i, bytes, digest) => self.offer_package(app, i, bytes, digest),
            ResultData::ModChecked(i, p) => {
                self.stage = Stage::ModReview(i, p);
                app.set_status(msg("收到模组，请到存档备份确认。"), false);
            }
            ResultData::ModInstalled(i, true) => {
                self.finish_package(i, "模组已安装，尚未启用。");
                app.reload_mods();
            }
            ResultData::ModInstalled(_, false) => {
                self.stage = Stage::Idle;
                self.notice = Some(msg("该模组已存在或目标不可用，未安装。"));
            }
            ResultData::Packed(bytes, items, digest) => {
                let Stage::Packing(t, s, ..) = std::mem::take(&mut self.stage) else {
                    return;
                };
                if self.valid(app, t.peer, &t.code)
                    && self.scope.as_ref() == Some(&scope(app))
                    && app.config.all_save_roots().contains(&s.saves_root)
                    && app.page_entry(ActiveView::Backup) == Some(&s)
                    && page_saves::current_entry(&s)
                    && !blocked(app)
                    && app.p2p_handle.as_ref().is_some_and(|h| {
                        h.offer_save(t.peer, &t.code, s.save_folder.clone(), bytes)
                    })
                {
                    self.binding = Binding::new(app, t.clone(), digest, items, true);
                    self.stage = Stage::Pending(t, s.save_folder, Instant::now(), digest);
                } else {
                    self.failed();
                }
            }
            ResultData::Checked(p) => {
                if p.summary.mods.is_empty() {
                    self.binding = None;
                } else if let Some(b) = &mut self.binding {
                    b.set_items(p.summary.mods.clone());
                }
                self.stage = Stage::Review(p);
                app.set_status(msg("存档已校验，请选择导入位置。"), false);
            }
            ResultData::Imported(path) => {
                if let Some(b) = &mut self.binding {
                    b.ready = true;
                }
                self.stage = Stage::Idle;
                app.refresh_backups();
                app.refresh_primary_saves();
                self.notice = Some(format!("{} {}", msg("已导入存档"), path.display()));
                app.set_status(msg("已导入存档"), false);
            }
            ResultData::Retry(p, collision) => {
                self.stage = Stage::Review(p);
                self.notice = Some(if collision {
                    msg("目标不可用或已存在同名存档。请选择其他目录。")
                } else {
                    msg("无法导入，请检查目录和可用空间。")
                });
            }
        }
    }
}

fn msg(key: &str) -> String {
    i18n::localize_str(key).into_owned()
}
fn scope(app: &JunimoApp) -> (Option<PathBuf>, String, PathBuf, Option<PrimarySaveEntry>) {
    (
        app.paths.game_dir.clone(),
        app.profiles.active_profile_id.clone(),
        app.library_dir.clone(),
        app.page_entry(ActiveView::Backup).cloned(),
    )
}
fn blocked(app: &JunimoApp) -> bool {
    app.exit_gate.closing
        || app.exit_gate.pending.is_some()
        || app.pending_second_launch_at.is_some()
        || app.cloud_sync_rx.is_some()
        || app.is_game_running_any()
}
fn check(o: &Offer, data: Vec<u8>) -> Option<Preview> {
    if data.len() != o.size
        || data.len() > save_bundle::MAX_BYTES
        || crate::coop_crypto::sha256(&data) != o.digest
    {
        return None;
    }
    let summary = save_bundle::inspect(&data).ok()?;
    (summary.folder == o.label).then_some(Preview {
        data,
        summary,
        root: None,
    })
}
fn vacant(roots: &[PathBuf], root: &Path, folder: &str) -> bool {
    roots.iter().any(|r| r == root)
        && root.is_dir()
        && fs::symlink_metadata(root.join(folder))
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}
fn profile_mods(app: &JunimoApp) -> Vec<(String, String)> {
    let profile = app.profiles.active();
    if let Some(folder) = profile.save_name.as_deref().filter(|f| !f.is_empty()) {
        if !app.primary_folder_unique(folder)
            || app
                .page_entry(ActiveView::Backup)
                .is_none_or(|s| s.save_folder != folder)
        {
            return Vec::new();
        }
    }
    let active = &profile.enabled_mods;
    let mut list = Vec::new();
    for m in &app.mods {
        if m.enabled
            && active.contains(&m.dir_name)
            && m.unique_ids.len() == 1
            && !m.version.is_empty()
        {
            list.push((m.unique_ids[0].clone(), m.version.clone()));
        }
    }
    list.sort();
    list.dedup();
    list
}

impl JunimoApp {
    pub(super) fn block_while_importing_save(&mut self) -> bool {
        if !self.save_migration.writing() {
            return false;
        }
        self.set_status(msg("正在导入存档，请稍候。"), true);
        true
    }
    pub(super) fn poll_save_migration(&mut self, ctx: &egui::Context) {
        let mut m = std::mem::take(&mut self.save_migration);
        m.poll(self, ctx);
        self.save_migration = m;
    }
    pub(super) fn migration_panel(&mut self, ui: &mut egui::Ui) {
        let mut m = std::mem::take(&mut self.save_migration);
        stardew_panel(ui, |ui| {
            if pixel_chip_button(ui, &msg("传送存档"), PixelBtnStyle::Gold).clicked() {
                m.open = !m.open;
                m.confirmed = false;
            }
            if m.open {
                if let Some(note) = &m.notice {
                    ui.label(note);
                }
                m.draw(self, ui);
            }
        });
        self.save_migration = m;
    }
}

fn confirm_code(ui: &mut egui::Ui, code: &str, checked: &mut bool) {
    ui.label(egui::RichText::new(code).monospace().strong());
    ui.checkbox(checked, msg("已通过其他渠道与对方核对整串验证码"));
}
fn button(ui: &mut egui::Ui, key: &str, enabled: bool) -> bool {
    ui.add_enabled_ui(enabled, |ui| {
        pixel_chip_button(ui, &msg(key), PixelBtnStyle::Green)
    })
    .inner
    .clicked()
}
fn back(ui: &mut egui::Ui) -> bool {
    pixel_chip_button(ui, &msg("取消"), PixelBtnStyle::Parchment).clicked()
}
fn display_peer(app: &JunimoApp, peer: SocketAddr) -> String {
    let name: String = app
        .coop_peers
        .iter()
        .find(|p| p.peer_addr == peer)
        .map(|p| {
            p.display_name
                .chars()
                .filter(|c| c.is_alphanumeric() || " ._-".contains(*c))
                .take(32)
                .collect()
        })
        .unwrap_or_default();
    format!("{name} ({peer})")
}
impl Migration {
    fn draw(&mut self, app: &mut JunimoApp, ui: &mut egui::Ui) {
        match &mut self.stage {
            Stage::Idle if self.binding.as_ref().is_some_and(|b| b.ready) => {
                self.package_home(app, ui)
            }
            Stage::Idle => self.compose(app, ui),
            Stage::ModSource(..) | Stage::ModReview(..) => self.review_package(app, ui),
            Stage::Prompt(o) => {
                ui.label(display_peer(app, o.peer));
                ui.label(format!(
                    "{} · {} KiB",
                    self.binding
                        .as_ref()
                        .and_then(|b| b.title(o))
                        .unwrap_or_else(|| o.label.clone()),
                    o.size.div_ceil(1024)
                ));
                ui.label(msg("先接收并预览，确认后才会写入。"));
                confirm_code(ui, &o.code, &mut self.confirmed);
                let (accept, decline) = ui
                    .horizontal_wrapped(|ui| {
                        (
                            button(ui, "接收并预览", self.confirmed),
                            pixel_chip_button(ui, &msg("拒绝"), PixelBtnStyle::Parchment).clicked(),
                        )
                    })
                    .inner;
                let offer = o.clone();
                if decline {
                    if let Some(h) = &app.p2p_handle {
                        h.cancel_save(&offer);
                    }
                    self.stage = Stage::Idle;
                    self.confirmed = false;
                } else if accept && self.confirmed {
                    self.confirmed = false;
                    if self.valid(app, offer.peer, &offer.code)
                        && app
                            .p2p_handle
                            .as_ref()
                            .is_some_and(|h| h.accept_save(&offer, &offer.code))
                    {
                        self.stage = Stage::Transfer(offer, false, 0);
                        self.deadline = Some(Instant::now() + Duration::from_secs(910));
                    } else {
                        self.failed();
                    }
                }
            }
            Stage::Packing(..) | Stage::ModTask(..) | Stage::Pending(..) | Stage::Checking(..) => {
                ui.spinner();
                if back(ui) {
                    if !self.binding.as_ref().is_some_and(|b| b.ready) {
                        self.binding = None;
                    }
                    self.stage = Stage::Idle;
                }
            }
            Stage::Transfer(o, sending, n) => {
                ui.label(format!(
                    "{} · {}",
                    display_peer(app, o.peer),
                    self.binding
                        .as_ref()
                        .and_then(|b| b.title(o))
                        .unwrap_or_else(|| o.label.clone())
                ));
                if *sending && *n == 0 {
                    ui.label(msg("等待对方接收…"));
                    ui.monospace(&o.code);
                }
                ui.add(egui::ProgressBar::new(f32::from(*n) / 100.).show_percentage());
                if back(ui) {
                    if app.p2p_handle.as_ref().is_some_and(|h| !h.cancel_save(o)) {
                        self.notice = Some(msg("取消未成功，请重试。"));
                        return;
                    }
                    if !self.binding.as_ref().is_some_and(|b| b.ready) {
                        self.binding = None;
                    }
                    self.stage = Stage::Idle;
                }
            }
            Stage::Review(p) => {
                ui.label(msg("已校验。未导入的存档将在退出应用时丢弃。"));
                ui.strong(&p.summary.folder);
                if !p.summary.mods.is_empty() {
                    ui.collapsing(
                        format!(
                            "{} ({})",
                            msg("仅模组清单，不含模组文件"),
                            p.summary.mods.len()
                        ),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("received_mod_refs")
                                .max_height(130.)
                                .show(ui, |ui| {
                                    for m in &p.summary.mods {
                                        ui.label(format!("{} · {}", m.id, m.version));
                                    }
                                });
                        },
                    );
                }
                let roots = app.config.all_save_roots();
                if roots.is_empty() {
                    ui.label(msg("请先在设置中添加存档目录。"));
                }
                for r in &roots {
                    ui.radio_value(&mut p.root, Some(r.clone()), r.display().to_string());
                }
                let can = p
                    .root
                    .as_ref()
                    .is_some_and(|r| vacant(&roots, r, &p.summary.folder));
                if let Some(root) = &p.root {
                    ui.label(root.join(&p.summary.folder).display().to_string());
                    if !can {
                        ui.label(msg("目标不可用或已存在同名存档。请选择其他目录。"));
                    }
                }
                let (import, discard) = ui
                    .horizontal_wrapped(|ui| {
                        (
                            button(ui, "导入副本", can),
                            pixel_chip_button(ui, &msg("丢弃预览"), PixelBtnStyle::Parchment)
                                .clicked(),
                        )
                    })
                    .inner;
                if discard {
                    self.binding = None;
                    self.stage = Stage::Idle;
                    self.notice = None;
                } else if import && can {
                    if blocked(app) {
                        self.notice = Some(msg("请先关闭游戏并等待同步完成。"));
                        return;
                    }
                    let Stage::Review(p) = std::mem::take(&mut self.stage) else {
                        return;
                    };
                    self.notice = None;
                    // Arm the Cocoa quit hook before the writer starts, not on the following frame.
                    crate::macos_menu::set_managed_game_running(true);
                    self.stage = Stage::Writing(work(move || {
                        let root = p.root.as_ref()?;
                        Some(match save_bundle::import(&roots, root, &p.data) {
                            Ok(path) => ResultData::Imported(path),
                            Err(e) => ResultData::Retry(p, e == "save-exists"),
                        })
                    }));
                }
            }
            Stage::Writing(_) => {
                ui.label(msg("正在导入存档，请稍候。"));
                ui.spinner();
            }
        }
    }
    fn compose(&mut self, app: &mut JunimoApp, ui: &mut egui::Ui) {
        let current = scope(app);
        if self.scope.as_ref() != Some(&current) {
            self.confirmed = false;
            self.mods.clear();
            self.scope = Some(current);
        }
        let mut available: Vec<_> = self
            .peers
            .iter()
            .filter(|(peer, code)| self.valid(app, **peer, code))
            .map(|(peer, code)| Target {
                peer: *peer,
                code: code.clone(),
            })
            .collect();
        available.sort_by_key(|t| t.peer);
        if !self
            .selected
            .as_ref()
            .is_some_and(|t| available.contains(t))
        {
            self.selected = None;
            self.confirmed = false;
            self.mods.clear();
        }
        if available.is_empty() {
            ui.label(msg("请先与支持存档传送的设备建立联机。"));
            return;
        }
        for t in available {
            let label = display_peer(app, t.peer);
            if ui.radio_value(&mut self.selected, Some(t), label).changed() {
                self.mods.clear();
                self.confirmed = false;
            }
        }
        let Some(t) = self.selected.clone() else {
            return;
        };
        confirm_code(ui, &t.code, &mut self.confirmed);
        let Some(save) = app.page_entry(ActiveView::Backup).cloned() else {
            if button(ui, "选择存档", true) {
                app.open_page_picker();
            }
            return;
        };
        ui.label(
            save.saves_root
                .join(&save.save_folder)
                .display()
                .to_string(),
        );
        if pixel_chip_button(ui, &msg("选择存档"), PixelBtnStyle::Parchment).clicked() {
            app.open_page_picker();
            self.confirmed = false;
            return;
        }
        let entries = profile_mods(app);
        self.mods.retain(|m| entries.binary_search(m).is_ok());
        if !entries.is_empty() {
            ui.label(msg("选填：先选择模组，存档导入后可逐个传送文件。"));
            ui.collapsing(
                format!("{} ({})", msg("仅模组清单，不含模组文件"), self.mods.len()),
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("send_mod_refs")
                        .max_height(130.)
                        .show(ui, |ui| {
                            for entry in entries {
                                let mut selected = self.mods.contains(&entry);
                                if ui
                                    .checkbox(&mut selected, format!("{} · {}", entry.0, entry.1))
                                    .changed()
                                {
                                    if selected {
                                        self.mods.insert(entry);
                                    } else {
                                        self.mods.remove(&entry);
                                    }
                                }
                            }
                        });
                },
            );
        }
        ui.label(msg("仅向信任的人发送。副本包含玩家数据，原存档会保留。"));
        if button(ui, "发送副本", self.confirmed) && self.confirmed {
            self.confirmed = false;
            if blocked(app) {
                self.notice = Some(msg("请先关闭游戏并等待同步完成。"));
                return;
            }
            if !page_saves::current_entry(&save) || !self.valid(app, t.peer, &t.code) {
                self.failed();
                return;
            }
            let mut mods: Vec<_> = self
                .mods
                .drain()
                .map(|(id, version)| ModRef { id, version })
                .collect();
            mods.sort_by(|a, b| a.id.cmp(&b.id));
            let roots = app.config.all_save_roots();
            self.notice = None;
            self.stage = Stage::Packing(
                t,
                save.clone(),
                work(move || {
                    save_bundle::export(&roots, &save.saves_root, &save.save_folder, &mods)
                        .ok()
                        .map(|bytes| {
                            let digest = crate::coop_crypto::sha256(&bytes);
                            ResultData::Packed(bytes, mods, digest)
                        })
                }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::{unique_temp_path, TempPathGuard};

    fn offer(data: &[u8]) -> Offer {
        Offer {
            peer: "127.0.0.1:22442".parse().unwrap(),
            code: "AB02AC42-07FCADE2-30924AA9-73BBA011".into(),
            label: "Test_1234".into(),
            size: data.len(),
            digest: crate::coop_crypto::sha256(data),
            ticket: 212,
        }
    }
    fn frame(
        ctx: &egui::Context,
        app: &mut JunimoApp,
        click: Option<egui::Pos2>,
    ) -> egui::FullOutput {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(385., 540.),
            )),
            ..Default::default()
        };
        if let Some(pos) = click {
            input.events.push(egui::Event::PointerMoved(pos));
            for pressed in [true, false] {
                input.events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| app.migration_panel(ui));
        })
    }
    fn center(out: &egui::FullOutput, s: &str) -> egui::Pos2 {
        out.shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                egui::Shape::Text(t) if t.galley.text() == s => {
                    let r = t.visual_bounding_rect().intersect(shape.clip_rect);
                    r.is_positive().then(|| r.center())
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("not visible: {s}"))
    }
    #[test]
    fn compact_offer_requires_confirmation_and_decline_resets() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        let o = offer(b"abc");
        app.save_migration.open = true;
        app.save_migration.stage = Stage::Prompt(o.clone());
        let out = frame(&ctx, &mut app, None);
        center(&out, &o.code);
        let accept = center(&out, &msg("接收并预览"));
        let out = frame(&ctx, &mut app, Some(accept));
        assert!(matches!(app.save_migration.stage, Stage::Prompt(_)));
        let no = center(&out, &msg("拒绝"));
        frame(&ctx, &mut app, Some(no));
        assert!(matches!(app.save_migration.stage, Stage::Idle));
        assert!(!app.save_migration.confirmed);
    }

    #[test]
    fn late_failures_progress_and_payload_cannot_change_a_different_request() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx));
        let mut m = Migration::default();
        let mut old = offer(b"bad");
        m.stage = Stage::Transfer(old.clone(), false, 7);
        old.ticket += 1;
        assert!(!m.stage.matches_failure(old.peer, old.ticket));
        m.process(
            &mut app,
            Event::Progress {
                offer: old.clone(),
                percent: 100,
                sending: false,
            },
        );
        m.process(
            &mut app,
            Event::Received {
                offer: old.clone(),
                bytes: b"bad".to_vec(),
            },
        );
        assert!(matches!(m.stage, Stage::Transfer(_, false, 7)));
        m.departed(old.peer);
        assert!(matches!(m.stage, Stage::Idle));
    }

    fn fixture() -> (TempPathGuard, PathBuf, PathBuf, String) {
        let tmp = TempPathGuard::new(unique_temp_path("save_transfer_ui", ""));
        fs::create_dir(tmp.path()).unwrap();
        let src = tmp.path().canonicalize().unwrap();
        let dest = src.join("Saves");
        fs::create_dir(&dest).unwrap();
        let folder = "Test_1234";
        let path = src.join(folder);
        fs::create_dir(&path).unwrap();
        let fields = "<name>Test</name><farmName>Farm</farmName><money>25</money><items/>";
        let data=format!("<SaveGame><player>{fields}</player><uniqueIDForThisGame>1234</uniqueIDForThisGame><year>2</year></SaveGame>");
        fs::write(path.join(folder), &data).unwrap();
        fs::write(
            path.join("SaveGameInfo"),
            format!("<Farmer>{fields}</Farmer>"),
        )
        .unwrap();
        (tmp, src, dest, data)
    }
    #[test]
    fn compact_verified_preview_needs_explicit_unoccupied_root_and_import_click() {
        let (_tmp, src, dest, data) = fixture();
        let folder = "Test_1234";
        let path = src.join(folder);
        let bytes = save_bundle::export(
            std::slice::from_ref(&src),
            &src,
            folder,
            &[ModRef {
                id: "Test.Mod".into(),
                version: "1.0".into(),
            }],
        )
        .unwrap();
        let mut o = offer(&bytes);
        o.label = "Other_1234".into();
        assert!(check(&o, bytes.clone()).is_none());
        o.label = folder.into();
        o.digest[0] ^= 1;
        assert!(check(&o, bytes.clone()).is_none());
        let preview = check(&offer(&bytes), bytes).unwrap();
        assert!(preview.root.is_none());
        assert_eq!(preview.summary.mods.len(), 1);
        assert!(!vacant(&[], &dest, folder));
        assert!(!vacant(std::slice::from_ref(&src), &src, folder));
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.config.extra_save_dirs = vec![dest.clone()];
        app.save_migration.open = true;
        app.save_migration.stage = Stage::Review(preview);
        app.save_migration.reset_room();
        let out = frame(&ctx, &mut app, None);
        let pos = center(&out, &msg("导入副本"));
        let _ = frame(&ctx, &mut app, Some(pos));
        assert!(matches!(app.save_migration.stage, Stage::Review(_)));
        assert!(!dest.join(folder).exists());
        let Stage::Review(p) = &mut app.save_migration.stage else {
            panic!()
        };
        p.root = Some(dest.clone());
        let out = frame(&ctx, &mut app, None);
        assert!(!dest.join(folder).exists());
        let pos = center(&out, &msg("导入副本"));
        let _ = frame(&ctx, &mut app, Some(pos));
        let Stage::Writing(rx) = &app.save_migration.stage else {
            panic!("no import")
        };
        assert!(matches!(
            rx.recv_timeout(Duration::from_secs(8)),
            Ok(Some(ResultData::Imported(_)))
        ));
        assert_eq!(
            fs::read_to_string(dest.join(folder).join(folder)).unwrap(),
            data
        );
        app.save_migration.stage = Stage::Idle;
        app.sync_native_game_exit_guard();
        assert_eq!(fs::read_to_string(path.join(folder)).unwrap(), data);
        assert!(!vacant(std::slice::from_ref(&dest), &dest, folder));
    }

    // Real worker sockets on loopback, fake save and installations only.
    #[test]
    fn two_desktops_exchange_one_reviewed_save_without_automatic_write() {
        exchange(false);
    }
    #[test]
    fn two_desktops_transfer_optional_files_after_save_and_explicit_approval() {
        exchange(true);
    }
    fn exchange(include_package: bool) {
        use crate::p2p::save_transfer::tests::endpoint;
        use crate::primary_save::{Catalog, Inputs, PrimaryGame, PrimarySave};
        let (_tmp, src, dest, data) = fixture();
        let game = src.join("Game");
        fs::create_dir(&game).unwrap();
        fs::write(game.join("Stardew Valley.dll"), "test marker").unwrap();
        let a = egui::Context::default();
        let b = egui::Context::default();
        let mut sender = JunimoApp::new(&eframe::CreationContext::_new_kittest(a.clone()));
        let mut receiver = JunimoApp::new(&eframe::CreationContext::_new_kittest(b.clone()));
        sender.config.extra_save_dirs = vec![src.clone()];
        receiver.config.extra_save_dirs = vec![dest.clone()];
        sender.primary_discovery = super::super::primary_defaults::Discovery::page_fixture(
            Inputs::new(&sender.config, Some(game.clone())),
            Catalog::collect(
                Some(&game),
                vec![PrimaryGame {
                    game_dir: game.clone(),
                    name: "Game".into(),
                }],
                vec![src.clone()],
            ),
        );
        sender.config.primary_save = Some(PrimarySave {
            game_dir: game,
            saves_root: src.clone(),
            save_folder: "Test_1234".into(),
        });
        assert!(sender.page_entry(ActiveView::Backup).is_some());
        let (h, host) = endpoint(P2pRole::Host);
        let (g, guest) = endpoint(P2pRole::Guest);
        g.add_peer(host);
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            if let P2pEvent::PeerUpdated(p) =
                h.rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .unwrap()
            {
                if p.remote_mods.is_some() && p.crypto_check.status == crate::p2p::CheckStatus::Pass
                {
                    break;
                }
            }
        }
        h.approve_peer(guest);
        sender.p2p_handle = Some(h);
        receiver.p2p_handle = Some(g);
        let pump = |app: &mut JunimoApp, ctx: &egui::Context| {
            while let Ok(event) = app.p2p_handle.as_ref().unwrap().rx.try_recv() {
                if let P2pEvent::PeerUpdated(p) = event {
                    app.coop_peers = vec![*p];
                }
            }
            app.poll_save_migration(ctx);
        };
        let wait = |left: &mut JunimoApp,
                    right: &mut JunimoApp,
                    phase: &str, until: fn(&Migration, &Migration) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(12);
            loop {
                pump(left, &a);
                pump(right, &b);
                if until(&left.save_migration, &right.save_migration) {
                    break;
                }
                assert!(
                    Instant::now() < deadline,
                    "timeout waiting for {phase}; verified peers {}/{}; notices {:?} / {:?}",
                    left.save_migration.peers.len(), right.save_migration.peers.len(),
                    left.save_migration.notice,
                    right.save_migration.notice
                );
                thread::sleep(Duration::from_millis(15));
            }
        };
        wait(&mut sender, &mut receiver, "verified peers", |s, r| {
            !s.peers.is_empty() && !r.peers.is_empty()
        });
        assert_eq!(
            sender.save_migration.peers[&guest],
            receiver.save_migration.peers[&host]
        );
        sender.save_migration.open = true;
        let click = |ctx: &egui::Context, app: &mut JunimoApp, text: &str| {
            let out = frame(ctx, app, None);
            let _ = frame(ctx, app, Some(center(&out, text)));
        };
        let original = TempPathGuard::new(unique_temp_path("original_dist", ""));
        let clean = original.path().to_owned();
        let library = src.join("ReceiverLibrary");
        if include_package {
            sender.library_dir = src.join("SenderLibrary");
            let installed = sender.library_dir.join("Original");
            for path in [&clean, &installed] {
                fs::create_dir_all(path).unwrap();
                fs::write(
                    path.join("manifest.json"),
                    br#"{"Name":"Sample", "UniqueID":"Test.Mod", "Version":"1.0.1"}"#,
                )
                .unwrap();
                fs::write(path.join("data.png"), "actual distribution bytes").unwrap();
            }
            fs::write(installed.join("config.json"), "private data").unwrap();
            sender.profiles.active_mut().enabled_mods = vec!["Original".into()];
            sender.mods = crate::mods::scan_library_mods(
                &sender.library_dir,
                &sender.profiles.active().enabled_mods,
            );
            assert_eq!(
                profile_mods(&sender),
                vec![("Test.Mod".into(), "1.0.1".into())]
            );
            fs::create_dir(&library).unwrap();
            receiver.config.active_library_id = Some("fixture".into());
            receiver.config.libraries = vec![crate::config::ModLibraryEntry {
                id: "fixture".into(),
                name: "test".into(),
                path: library.clone(),
            }];
            receiver.library_dir = library.clone();
            receiver.mods.clear();
        }
        let peer = display_peer(&sender, guest);
        click(&a, &mut sender, &peer);
        let verified = msg("已通过其他渠道与对方核对整串验证码");
        click(&a, &mut sender, &verified);
        assert!(sender.save_migration.confirmed);
        if include_package {
            sender
                .save_migration
                .mods
                .insert(("Test.Mod".into(), "1.0.1".into()));
        }
        click(&a, &mut sender, &msg("发送副本"));
        assert!(
            matches!(sender.save_migration.stage, Stage::Packing(..)),
            "send not queued: confirmation still checked={}, notice={:?}",
            sender.save_migration.confirmed,
            sender.save_migration.notice,
        );
        wait(&mut sender, &mut receiver, "save prompt", |_, r| {
            matches!(r.stage, Stage::Prompt(_))
        });
        assert!(!dest.join("Test_1234").exists());
        click(&b, &mut receiver, &verified);
        click(&b, &mut receiver, &msg("接收并预览"));
        assert!(matches!(
            receiver.save_migration.stage,
            Stage::Transfer(_, false, _)
        ));
        wait(&mut sender, &mut receiver, "save receipt and review", |s, r| {
            matches!(s.stage, Stage::Idle) && matches!(r.stage, Stage::Review(_))
        });
        let Stage::Review(preview) = &receiver.save_migration.stage else {
            panic!()
        };
        assert_eq!(preview.summary.mods.len(), usize::from(include_package));
        assert!(preview.root.is_none());
        assert_eq!(preview.summary.folder, "Test_1234");
        assert_eq!(
            fs::read_to_string(src.join("Test_1234/Test_1234")).unwrap(),
            data
        );
        assert!(!dest.join("Test_1234").exists());
        if !include_package {
            return;
        }
        let Stage::Review(p) = &mut receiver.save_migration.stage else {
            unreachable!()
        };
        p.root = Some(dest.clone());
        click(&b, &mut receiver, &msg("导入副本"));
        wait(&mut sender, &mut receiver, "save import and optional file binding", |s, r| {
            s.binding.as_ref().is_some_and(|b| b.ready)
                && r.binding.as_ref().is_some_and(|b| b.ready)
        });
        assert_eq!(
            fs::read_to_string(dest.join("Test_1234/Test_1234")).unwrap(),
            data
        );
        let installed = library.join("test.mod");
        for decline in [true, false] {
            // Native picker result only; the rest is real egui and loopback UDP.
            let mut m = std::mem::take(&mut sender.save_migration);
            m.choose_package(&sender, 0, clean.clone());
            sender.save_migration = m;
            wait(&mut sender, &mut receiver, "local package review", |s, _| {
                matches!(s.stage, Stage::ModSource(..))
            });
            click(&a, &mut sender, &msg("传送模组文件"));
            assert!(matches!(sender.save_migration.stage, Stage::ModSource(..)));
            click(
                &a,
                &mut sender,
                &msg("我已核对文件，不含个人数据，并有权分享。"),
            );
            click(&a, &mut sender, &msg("传送模组文件"));
            wait(&mut sender, &mut receiver, "optional file prompt", |_, r| {
                matches!(r.stage, Stage::Prompt(_))
            });
            assert!(!installed.exists());
            if decline {
                click(&b, &mut receiver, &msg("拒绝"));
                wait(&mut sender, &mut receiver, "decline propagation", |s, r| {
                    matches!(s.stage, Stage::Idle) && matches!(r.stage, Stage::Idle)
                });
                assert!(!installed.exists());
                continue;
            }
            click(&b, &mut receiver, &verified);
            click(&b, &mut receiver, &msg("接收并预览"));
            wait(&mut sender, &mut receiver, "optional file receipt and review", |s, r| {
                matches!(s.stage, Stage::Idle) && matches!(r.stage, Stage::ModReview(..))
            });
            assert!(!installed.exists());
            click(&b, &mut receiver, &msg("仅安装缺失的模组，不启用"));
            assert!(receiver.save_migration.writing());
            wait(&mut sender, &mut receiver, "optional file installation", |_, r| {
                matches!(r.stage, Stage::Idle)
            });
            assert_eq!(
                fs::read_to_string(installed.join("data.png")).unwrap(),
                "actual distribution bytes"
            );
            assert!(!installed.join("config.json").exists());
            assert!(receiver
                .mods
                .iter()
                .any(|m| m.dir_name == "test.mod" && !m.enabled));
            assert!(!receiver
                .profiles
                .active()
                .enabled_mods
                .contains(&"test.mod".into()));
            receiver.save_migration.departed(host);
            sender.profiles.active_profile_id = "other".into();
            sender.poll_save_migration(&a);
            assert!(sender.save_migration.binding.is_none());
            assert!(receiver.save_migration.binding.is_none());
            receiver.sync_native_game_exit_guard();
        }
    }

    #[test]
    fn writer_blocks_quit_restarts_updates_and_all_launch_gates_without_firing_actions() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        let (_tx, rx) = mpsc::channel();
        app.save_migration.stage = Stage::Writing(rx);
        let old = app.config.ui_lang.clone();
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .events
            .push(egui::ViewportEvent::Close);
        let out = ctx.run(input, |ctx| {
            app.poll_exit_requests(ctx);
            for intent in [
                ExitIntent::Quit,
                ExitIntent::InstallUpdate,
                ExitIntent::InstallLocalUpdate("not-real".into()),
                ExitIntent::ChangeLanguage(AppLang::Fr),
            ] {
                app.request_guarded_exit(ctx, intent);
                assert!(!app.exit_gate.closing && app.exit_gate.pending.is_none());
            }
        });
        let cmds = &out.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(cmds.contains(&egui::ViewportCommand::CancelClose));
        assert!(!cmds.contains(&egui::ViewportCommand::Close));
        assert_eq!(app.config.ui_lang, old);
        assert!(app.block_game_start_during_cloud_pull());
        assert!(app.block_while_importing_save());
        app.save_migration.stage = Stage::Idle;
        assert!(!app.block_while_importing_save());
    }
}
