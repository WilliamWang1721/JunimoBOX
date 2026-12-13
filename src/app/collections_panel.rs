use super::*;
use crate::collections::{
    import_collection_from_local_file, install_cached_archive_for_item,
    parse_nexus_collection_web_url, spawn_free_nxm_takeover, spawn_import_collection_from_link,
    spawn_premium_batch_install, spawn_single_direct_install, CollectionImportEvent,
    CollectionItemStatus, CollectionManifest, CollectionSession, CollectionStore,
    CollectionWorkerEvent, LocalMatchKind, ModSourceSpec,
};
use crate::fomod::{
    execute_fomod_install, parse_fomod_file, resolve_preview_image_path, FomodStepChoice,
    FomodWizardState, GroupType, PluginType,
};
use crate::nexus::{nexus_mod_file_download_page, open_url_in_browser, validate_api_key, NxmLink};
use crate::theme::{
    pixel_badge, pixel_button, pixel_checkbox, pixel_chip_button, pixel_progress_bar,
    stardew_card, PixelBtnStyle, BERRY_LO, BERRY_SOFT, GOLD_COIN, HONEY_SOFT,
    INK_MUTED, INK_PRIMARY, JUNIMO_GREEN, JUNIMO_SOFT, PARCHMENT_BG, PARCHMENT_CARD, PARCHMENT_DIM,
    WOOD_MID, WOOD_OUTLINE,
};
use egui::{Align, Color32, Layout, RichText, Vec2};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum CollectionFilter {
    #[default]
    All,
    Pending,
    Installed,
    External,
    Optional,
}

pub(super) struct FomodModalSession {
    pub temp_extract_dir: PathBuf,
    pub content_root: PathBuf,
    pub fallback_name: String,
    pub policy: crate::mods::InstallPolicy,
    pub state: FomodWizardState,
    pub collection_ctx: Option<(String, usize, Option<PathBuf>)>,
    pub preview_tex: Option<(String, egui::TextureHandle)>,
    pub error_msg: Option<String>,
}

impl FomodModalSession {
    pub fn cleanup_temp(&self) {
        let _ = std::fs::remove_dir_all(&self.temp_extract_dir);
    }
}

impl JunimoApp {
    /// Entry point when an `nxm://.../collections/...` deep-link or web URL is imported.
    pub(super) fn start_collection_import_from_url(&mut self, raw_url: &str) {
        let Some(link) = parse_nexus_collection_web_url(raw_url) else {
            self.set_status("无法识别合集链接，请粘贴 Nexus 合集网页链接或 nxm:// 链接", true);
            return;
        };
        self.view = ActiveView::Mods;
        self.mods_sub_tab = 4;
        self.collection_importing = true;
        self.collection_import_rx = Some(spawn_import_collection_from_link(
            link.clone(),
            self.config.nexus_api_key.clone(),
        ));
        self.set_status(format!("正在从 Nexus 解析合集「{}」清单…", link.slug), false);
    }

    /// Entry point when a local `.7z` / `.zip` / `collection.json` file is picked or dropped.
    pub(super) fn import_collection_from_path(&mut self, path: &std::path::Path) {
        match import_collection_from_local_file(path) {
            Ok(manifest) => {
                self.activate_imported_collection(manifest);
            }
            Err(e) => {
                self.set_status(e, true);
            }
        }
    }

    pub(super) fn activate_imported_collection(&mut self, manifest: CollectionManifest) {
        let col_name = manifest.name.clone();
        let total = manifest.mods.len();
        let mut session = CollectionSession::from_manifest(manifest, &self.mods);
        let initial_dirs = session.all_installed_dirs();
        let pid = self.profiles.create_or_update_collection_profile(
            &session.id,
            session.manifest.slug.clone(),
            session.manifest.revision,
            session.manifest.name.clone(),
            initial_dirs,
            false,
        );
        session.profile_id = Some(pid);
        self.collections.upsert_session(session);
        self.view = ActiveView::Mods;
        self.mods_sub_tab = 4;
        self.set_status(
            format!("已导入合集「{col_name}」（共 {total} 个 Mod，已自动匹配本地已有项并创建受保护配置）"),
            false,
        );
    }

    /// Attempt to route an incoming single-mod `nxm://` link into the active Nexus Collection continuation queue.
    /// Returns `true` if intercepted by a collection session.
    pub(super) fn try_intercept_nxm_for_collection(&mut self, link: &NxmLink) -> bool {
        let Some(session_id) = self.collections.active_session_id.clone() else {
            return false;
        };
        let Some(session) = self.collections.sessions.iter_mut().find(|s| s.id == session_id) else {
            return false;
        };
        let Some(item_idx) = session.find_matching_nexus_item(link.mod_id, link.file_id) else {
            return false;
        };
        if self.config.nexus_api_key.trim().is_empty() {
            self.set_status("接管合集 nxm:// 链接需要先在设置中填写 Nexus API Key（免费账号可用）", true);
            return true;
        }
        let spec = session.items[item_idx].spec.clone();
        session.items[item_idx].status = CollectionItemStatus::Downloading;
        session.active_queue_index = Some(item_idx);
        CollectionStore::save_session(session);

        self.collection_worker_status = format!("已自动接管「{}」下载授权，正在拉取…", spec.name);
        self.collection_worker_progress = 0.1;
        self.collection_worker_rx = Some(spawn_free_nxm_takeover(
            session_id,
            item_idx,
            spec,
            link.clone(),
            self.config.nexus_api_key.clone(),
            self.library_dir.clone(),
            self.config.keep_old_mod_version,
        ));
        self.view = ActiveView::Mods;
        self.mods_sub_tab = 4;
        true
    }

    /// Poll background collection import & worker channels on each frame.
    pub(super) fn poll_collection_events(&mut self) {
        if let Some(rx) = &self.collection_import_rx {
            match rx.try_recv() {
                Ok(CollectionImportEvent::Loaded(manifest)) => {
                    self.collection_import_rx = None;
                    self.collection_importing = false;
                    self.activate_imported_collection(manifest);
                }
                Ok(CollectionImportEvent::Failed(e)) => {
                    self.collection_import_rx = None;
                    self.collection_importing = false;
                    self.set_status(e, true);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.collection_import_rx = None;
                    self.collection_importing = false;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        let mut events = Vec::new();
        let mut disconnected = false;
        if let Some(rx) = &self.collection_worker_rx {
            loop {
                match rx.try_recv() {
                    Ok(ev) => events.push(ev),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }

        let mut finished = disconnected;
        let mut need_reload_mods = false;

        for ev in events {
            match ev {
                CollectionWorkerEvent::ItemProgress {
                    session_id,
                    item_index,
                    label,
                    ratio,
                } => {
                    self.collection_worker_status = label;
                    self.collection_worker_progress = ratio;
                    if let Some(s) = self.collections.sessions.iter_mut().find(|s| s.id == session_id) {
                        if let Some(it) = s.items.get_mut(item_index) {
                            it.status = CollectionItemStatus::Downloading;
                        }
                        s.active_queue_index = Some(item_index);
                    }
                }
                CollectionWorkerEvent::ItemInstalled {
                    session_id,
                    item_index,
                    installed_dirs,
                    cached_archive,
                } => {
                    let mut profile_to_update = None;
                    let mut mod_title = String::new();
                    if let Some(s) = self.collections.sessions.iter_mut().find(|s| s.id == session_id) {
                        if let Some(it) = s.items.get_mut(item_index) {
                            mod_title = it.spec.name.clone();
                            it.status = CollectionItemStatus::Installed;
                            it.installed_dirs = installed_dirs.clone();
                            if cached_archive.is_some() {
                                it.cached_archive = cached_archive;
                            }
                        }
                        s.active_queue_index = s.next_pending_index();
                        s.updated_at = crate::util::now_unix_secs();
                        profile_to_update = s.profile_id.clone();
                        CollectionStore::save_session(s);
                    }
                    if let Some(pid) = profile_to_update {
                        for d in &installed_dirs {
                            self.profiles.set_enabled_in_profile(&pid, d, true);
                        }
                    }
                    need_reload_mods = true;
                    self.set_status(format!("合集组件「{mod_title}」已校验归位并写入受保护配置"), false);
                }
                CollectionWorkerEvent::ItemNeedsFomodWizard {
                    session_id,
                    item_index,
                    temp_extract_dir,
                    content_root,
                    fomod_xml,
                    fallback_name,
                    policy,
                    preset_choices,
                    cached_archive,
                } => {
                    // The download is finished. Leave a retryable item if the
                    // wizard is cancelled or its managed install is rejected.
                    if let Some(s) = self.collections.sessions.iter_mut().find(|s| s.id == session_id) {
                        if let Some(it) = s.items.get_mut(item_index) {
                            it.status = CollectionItemStatus::Pending;
                            it.cached_archive = cached_archive.clone();
                        }
                        CollectionStore::save_session(s);
                    }
                    match parse_fomod_file(&fomod_xml) {
                        Ok(cfg) => {
                            let mut state = FomodWizardState::new(cfg);
                            if let Some(p) = &preset_choices {
                                state.apply_collection_choices(p);
                            }
                            self.fomod_modal = Some(FomodModalSession {
                                temp_extract_dir,
                                content_root,
                                fallback_name,
                                policy,
                                state,
                                collection_ctx: Some((session_id, item_index, cached_archive)),
                                preview_tex: None,
                                error_msg: None,
                            });
                        }
                        Err(e) => {
                            let _ = std::fs::remove_dir_all(&temp_extract_dir);
                            self.set_status(e, true);
                        }
                    }
                }
                CollectionWorkerEvent::ItemExternalManual {
                    session_id,
                    item_index,
                } => {
                    if let Some(s) = self.collections.sessions.iter_mut().find(|s| s.id == session_id) {
                        if let Some(it) = s.items.get_mut(item_index) {
                            it.status = CollectionItemStatus::ExternalManual;
                        }
                        CollectionStore::save_session(s);
                    }
                }
                CollectionWorkerEvent::ItemFailed {
                    session_id,
                    item_index,
                    error,
                } => {
                    if let Some(s) = self.collections.sessions.iter_mut().find(|s| s.id == session_id) {
                        if let Some(it) = s.items.get_mut(item_index) {
                            it.status = CollectionItemStatus::Failed(error.clone());
                        }
                        CollectionStore::save_session(s);
                    }
                    self.set_status(error, true);
                }
                CollectionWorkerEvent::BatchFinished { session_id, paused } => {
                    finished = true;
                    self.collection_worker_status.clear();
                    self.collection_worker_progress = 0.0;
                    if let Some(s) = self.collections.sessions.iter_mut().find(|s| s.id == session_id) {
                        s.paused = paused;
                        CollectionStore::save_session(s);
                    }
                    if paused {
                        self.set_status("已暂停合集下载队列，进度已自动保存，可随时继续", false);
                    }
                }
            }
        }

        if finished {
            self.collection_worker_rx = None;
            self.collection_cancel_flag.store(false, Ordering::Relaxed);
        }
        if need_reload_mods {
            self.reload_mods();
        }
    }

    pub(super) fn render_collections_subview(&mut self, ui: &mut egui::Ui) {
        // Row 1: Import & Nexus Account Tier Card
        stardew_card(ui, PARCHMENT_CARD, WOOD_MID, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(crate::i18n::localize_str("导入 Nexus 合集").as_ref())
                        .strong()
                        .size(14.0)
                        .color(INK_PRIMARY),
                );
                ui.add_space(6.0);
                match self.config.nexus_is_premium {
                    Some(true) => {
                        pixel_badge(ui, "Nexus 会员 · 一键自动安装", GOLD_COIN, WOOD_OUTLINE);
                    }
                    Some(false) => {
                        pixel_badge(ui, "免费账号 · 合规续装队列", JUNIMO_SOFT, INK_PRIMARY);
                    }
                    None => {
                        if !self.config.nexus_api_key.trim().is_empty() {
                            if pixel_chip_button(ui, "检测会员状态", PixelBtnStyle::Gold).clicked() {
                                match validate_api_key(&self.config.nexus_api_key) {
                                    Ok(user) => {
                                        self.config.nexus_is_premium = Some(user.is_premium);
                                        self.config.nexus_username = user.name.clone();
                                        self.config.save();
                                        self.set_status(
                                            format!(
                                                "已识别 Nexus 账号「{}」（{}）",
                                                user.name,
                                                if user.is_premium { "Premium 会员" } else { "免费账号" }
                                            ),
                                            false,
                                        );
                                    }
                                    Err(e) => self.set_status(e, true),
                                }
                            }
                        } else {
                            pixel_badge(ui, "未绑定 Nexus API Key", BERRY_SOFT, BERRY_LO);
                            if pixel_chip_button(ui, "去设置绑定", PixelBtnStyle::Parchment).clicked() {
                                self.view = ActiveView::Guide;
                            }
                        }
                    }
                }
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let edit_w = (ui.available_width() - 250.0).max(180.0);
                let resp = ui.add_sized(
                    Vec2::new(edit_w, 28.0),
                    egui::TextEdit::singleline(&mut self.collection_url_input).hint_text(
                        crate::i18n::localize_str(
                            "粘贴 nxm://stardewvalley/collections/... 或 Nexus 合集网页链接",
                        )
                        .as_ref(),
                    ),
                );
                let enter_hit = resp.enabled() && resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (pixel_chip_button(ui, "解析导入", PixelBtnStyle::Green).clicked() || enter_hit)
                    && !self.collection_url_input.trim().is_empty()
                    && !self.collection_importing
                {
                    let u = self.collection_url_input.trim().to_string();
                    self.start_collection_import_from_url(&u);
                }
                if pixel_chip_button(ui, "导入本地合集", PixelBtnStyle::Gold).clicked() {
                    if let Some(p) = rfd::FileDialog::new()
                        .add_filter("Nexus Collection", &["7z", "zip", "json"])
                        .pick_file()
                    {
                        self.import_collection_from_path(&p);
                    }
                }
            });

            if self.collection_importing {
                ui.add_space(4.0);
                pixel_progress_bar(ui, 0.45, "正在拉取并解析 Nexus 合集清单…", GOLD_COIN);
            }
        });

        ui.add_space(6.0);

        if self.collections.sessions.is_empty() {
            stardew_card(ui, PARCHMENT_BG, WOOD_MID, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new(crate::i18n::localize_str("尚未导入任何 Nexus 合集").as_ref())
                            .size(16.0)
                            .strong()
                            .color(INK_PRIMARY),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            crate::i18n::localize_str(
                                "支持在 Nexus 网页直接点击「Add to Vortex / nxm://」跳转导入，或粘贴合集链接、拖入 collection.json / .7z 合集文件。",
                            )
                            .as_ref(),
                        )
                        .size(12.5)
                        .color(INK_MUTED),
                    );
                    ui.add_space(18.0);
                });
            });
            return;
        }

        // Row 2: Saved Collection Sessions Switcher
        let mut switch_sid: Option<String> = None;
        let mut delete_sid: Option<String> = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for s in &self.collections.sessions {
                let c = s.counts();
                let active = self.collections.active_session_id.as_deref() == Some(s.id.as_str());
                let lbl = format!("{} ({}/{})", s.manifest.name, c.installed, c.total_active);
                if pixel_chip_button(
                    ui,
                    &lbl,
                    if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                {
                    switch_sid = Some(s.id.clone());
                }
            }
            if let Some(cur) = self.collections.active_session_id.clone() {
                if pixel_chip_button(ui, "移除记录", PixelBtnStyle::Red).clicked() {
                    delete_sid = Some(cur);
                }
            }
        });
        if let Some(sid) = switch_sid {
            self.collections.active_session_id = Some(sid);
        }
        if let Some(sid) = delete_sid {
            self.collections.remove_session(&sid);
            return;
        }

        ui.add_space(6.0);

        let Some(session_snapshot) = self.collections.active().cloned() else {
            return;
        };
        let counts = session_snapshot.counts();
        let is_premium = self.config.nexus_is_premium.unwrap_or(false);
        let is_running = self.collection_worker_rx.is_some();

        // Row 3: Active Collection Overview + Protected Profile + Dual-Track Action Bar
        let mut do_start_premium = false;
        let mut do_pause = false;
        let mut do_toggle_optional: Option<bool> = None;
        let mut do_reconcile_local = false;
        let mut do_switch_protected_profile = false;
        let mut do_clone_protected_profile = false;
        let mut open_queue_item_idx: Option<usize> = None;
        let mut pick_archive_item_idx: Option<usize> = None;
        let mut direct_dl_item_idx: Option<usize> = None;
        let mut custom_fomod_item_idx: Option<usize> = None;
        let mut reuse_local_item_idx: Option<usize> = None;

        stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(&session_snapshot.manifest.name)
                        .size(16.0)
                        .strong()
                        .color(INK_PRIMARY),
                );
                if let Some(rev) = session_snapshot.manifest.revision {
                    pixel_badge(ui, &format!("r{rev}"), HONEY_SOFT, WOOD_OUTLINE);
                }
                if !session_snapshot.manifest.author.is_empty() {
                    ui.label(
                        RichText::new(format!("by {}", session_snapshot.manifest.author))
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_chip_button(ui, "一键克隆为自由配置", PixelBtnStyle::Gold).clicked() {
                        do_clone_protected_profile = true;
                    }
                    if pixel_chip_button(ui, "切换到受保护配置", PixelBtnStyle::Parchment).clicked() {
                        do_switch_protected_profile = true;
                    }
                    pixel_badge(ui, "受保护只读配置", JUNIMO_SOFT, INK_PRIMARY);
                });
            });

            if !session_snapshot.manifest.summary.is_empty() {
                ui.label(
                    RichText::new(&session_snapshot.manifest.summary)
                        .size(12.0)
                        .color(INK_MUTED),
                );
            }

            ui.add_space(6.0);
            let ratio = if counts.total_active == 0 {
                1.0
            } else {
                (counts.installed as f32 / counts.total_active as f32).clamp(0.0, 1.0)
            };
            pixel_progress_bar(
                ui,
                ratio,
                &format!(
                    "合集进度：{}/{} 已就绪（本地命中 {} · 待获取 {} · 站外/手动 {}）",
                    counts.installed,
                    counts.total_active,
                    counts.matched_local,
                    counts.pending,
                    counts.external_manual
                ),
                JUNIMO_GREEN,
            );

            if is_running && !self.collection_worker_status.is_empty() {
                ui.add_space(4.0);
                pixel_progress_bar(
                    ui,
                    self.collection_worker_progress,
                    &self.collection_worker_status,
                    GOLD_COIN,
                );
            }

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if is_premium {
                    if is_running {
                        if pixel_button(ui, "暂停批量安装", PixelBtnStyle::Red).clicked() {
                            do_pause = true;
                        }
                    } else if counts.pending > 0 || counts.failed > 0 {
                        if pixel_button(ui, "一键自动批量安装", PixelBtnStyle::Green).clicked() {
                            do_start_premium = true;
                        }
                    }
                } else {
                    if is_running {
                        if pixel_chip_button(ui, "暂停当前下载", PixelBtnStyle::Red).clicked() {
                            do_pause = true;
                        }
                    }
                }

                let mut inc_opt = session_snapshot.include_optional;
                if pixel_checkbox(
                    ui,
                    &mut inc_opt,
                    &format!("包含可选 Mod ({})", counts.optional_total),
                )
                .changed()
                {
                    do_toggle_optional = Some(inc_opt);
                }

                if pixel_chip_button(ui, "重新扫描本地匹配", PixelBtnStyle::Parchment).clicked() {
                    do_reconcile_local = true;
                }
            });
        });

        // Free-user Visual Continuation Queue Spotlight Card
        if !is_premium {
            if let Some(next_idx) = session_snapshot.next_pending_index() {
                if let Some(next_item) = session_snapshot.items.get(next_idx) {
                    ui.add_space(6.0);
                    stardew_card(ui, HONEY_SOFT, GOLD_COIN, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            pixel_badge(ui, "续装队列 · 下一项", GOLD_COIN, WOOD_OUTLINE);
                            ui.label(
                                RichText::new(format!(
                                    "#{}  {}  {}",
                                    next_idx + 1,
                                    next_item.spec.name,
                                    if next_item.spec.version.is_empty() {
                                        String::new()
                                    } else {
                                        format!("v{}", next_item.spec.version)
                                    }
                                ))
                                .strong()
                                .size(14.0)
                                .color(INK_PRIMARY),
                            );
                            if next_item.spec.fomod_choices.is_some() {
                                pixel_badge(ui, "含 FOMOD 预设", JUNIMO_GREEN, Color32::WHITE);
                            }
                        });
                        ui.label(
                            RichText::new(
                                crate::i18n::localize_str(
                                    "免费账号合规模式：点击下方按钮打开 Nexus 官方下载页并点击「Mod Manager Download」，JunimoBOX 将自动接管下载、校验 MD5、按预设装配 FOMOD 并自动推进队列（支持随时关闭后继续）。",
                                )
                                .as_ref(),
                            )
                            .size(12.0)
                            .color(INK_MUTED),
                        );
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            match &next_item.spec.source {
                                ModSourceSpec::Nexus { .. } => {
                                    if pixel_button(ui, "前往 Nexus 点击下载", PixelBtnStyle::Green)
                                        .clicked()
                                    {
                                        open_queue_item_idx = Some(next_idx);
                                    }
                                }
                                ModSourceSpec::Direct { .. } => {
                                    if pixel_button(ui, "下载站外直链", PixelBtnStyle::Green)
                                        .clicked()
                                    {
                                        direct_dl_item_idx = Some(next_idx);
                                    }
                                }
                                _ => {}
                            }
                            if pixel_chip_button(ui, "导入本地已下载压缩包", PixelBtnStyle::Gold)
                                .clicked()
                            {
                                pick_archive_item_idx = Some(next_idx);
                            }
                        });
                    });
                }
            }
        }

        ui.add_space(6.0);

        // Row 4: Filter Chips
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (f, lbl) in [
                (CollectionFilter::All, "全部"),
                (CollectionFilter::Pending, "待获取"),
                (CollectionFilter::Installed, "已就绪"),
                (CollectionFilter::External, "站外/手动"),
                (CollectionFilter::Optional, "可选"),
            ] {
                if pixel_chip_button(
                    ui,
                    lbl,
                    if self.collection_filter == f {
                        PixelBtnStyle::Green
                    } else {
                        PixelBtnStyle::Parchment
                    },
                )
                .clicked()
                {
                    self.collection_filter = f;
                }
            }
        });

        ui.add_space(4.0);

        // Row 5: Scrollable Collection Mod List
        egui::ScrollArea::vertical()
            .id_salt("collections_mod_list")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                for (idx, item) in session_snapshot.items.iter().enumerate() {
                    let show = match self.collection_filter {
                        CollectionFilter::All => true,
                        CollectionFilter::Pending => matches!(
                            item.status,
                            CollectionItemStatus::Pending
                                | CollectionItemStatus::WaitingUserClick
                                | CollectionItemStatus::Downloading
                                | CollectionItemStatus::Failed(_)
                        ),
                        CollectionFilter::Installed => {
                            item.status == CollectionItemStatus::Installed
                        }
                        CollectionFilter::External => matches!(
                            item.spec.source,
                            ModSourceSpec::Direct { .. }
                                | ModSourceSpec::Browse { .. }
                                | ModSourceSpec::Manual { .. }
                        ),
                        CollectionFilter::Optional => item.spec.optional,
                    };
                    if !show {
                        continue;
                    }

                    let card_bg = match item.status {
                        CollectionItemStatus::Installed => PARCHMENT_CARD,
                        CollectionItemStatus::Failed(_) => BERRY_SOFT,
                        CollectionItemStatus::WaitingUserClick
                        | CollectionItemStatus::Downloading => HONEY_SOFT,
                        CollectionItemStatus::SkippedOptional => PARCHMENT_DIM,
                        _ => PARCHMENT_BG,
                    };

                    stardew_card(ui, card_bg, WOOD_MID, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!("{:>2}. {}", idx + 1, item.spec.name))
                                    .strong()
                                    .size(13.5)
                                    .color(INK_PRIMARY),
                            );
                            if !item.spec.version.is_empty() {
                                pixel_badge(
                                    ui,
                                    &format!("v{}", item.spec.version),
                                    PARCHMENT_CARD,
                                    INK_MUTED,
                                );
                            }
                            if item.spec.optional {
                                pixel_badge(ui, "可选", PARCHMENT_DIM, INK_MUTED);
                            } else {
                                pixel_badge(ui, "必装", WOOD_MID, Color32::WHITE);
                            }
                            pixel_badge(ui, item.spec.source.kind_label(), HONEY_SOFT, WOOD_OUTLINE);

                            if item.spec.fomod_choices.is_some() {
                                pixel_badge(ui, "FOMOD 预设", JUNIMO_GREEN, Color32::WHITE);
                            }

                            match &item.local_match {
                                LocalMatchKind::Exact { .. } => {
                                    pixel_badge(ui, "✓ 本地已有", JUNIMO_SOFT, INK_PRIMARY);
                                }
                                LocalMatchKind::VersionMismatch { local_version, .. } => {
                                    pixel_badge(
                                        ui,
                                        &format!("本地 v{local_version}"),
                                        BERRY_SOFT,
                                        BERRY_LO,
                                    );
                                }
                                LocalMatchKind::None => {}
                            }

                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                match &item.status {
                                    CollectionItemStatus::Installed => {
                                        pixel_badge(ui, "✓ 已就绪", JUNIMO_GREEN, Color32::WHITE);
                                        if item.cached_archive.as_ref().is_some_and(|p| p.is_file()) {
                                            if pixel_chip_button(
                                                ui,
                                                "自定义 FOMOD",
                                                PixelBtnStyle::Parchment,
                                            )
                                            .clicked()
                                            {
                                                custom_fomod_item_idx = Some(idx);
                                            }
                                        }
                                    }
                                    CollectionItemStatus::Downloading => {
                                        pixel_badge(ui, "下载装配中…", GOLD_COIN, WOOD_OUTLINE);
                                    }
                                    CollectionItemStatus::WaitingUserClick => {
                                        pixel_badge(ui, "等待网页点击", GOLD_COIN, WOOD_OUTLINE);
                                        if pixel_chip_button(ui, "导入压缩包", PixelBtnStyle::Gold)
                                            .clicked()
                                        {
                                            pick_archive_item_idx = Some(idx);
                                        }
                                        if pixel_chip_button(ui, "重新打开网页", PixelBtnStyle::Green)
                                            .clicked()
                                        {
                                            open_queue_item_idx = Some(idx);
                                        }
                                    }
                                    CollectionItemStatus::ExternalManual => {
                                        if pixel_chip_button(ui, "导入压缩包", PixelBtnStyle::Gold)
                                            .clicked()
                                        {
                                            pick_archive_item_idx = Some(idx);
                                        }
                                        if item
                                            .spec
                                            .source
                                            .external_url(&item.spec.domain_name)
                                            .is_some()
                                            && pixel_chip_button(
                                                ui,
                                                "打开站外链接",
                                                PixelBtnStyle::Green,
                                            )
                                            .clicked()
                                        {
                                            open_queue_item_idx = Some(idx);
                                        }
                                    }
                                    CollectionItemStatus::SkippedOptional => {
                                        pixel_badge(ui, "已跳过", PARCHMENT_DIM, INK_MUTED);
                                    }
                                    CollectionItemStatus::Pending
                                    | CollectionItemStatus::Failed(_) => {
                                        if matches!(
                                            item.local_match,
                                            LocalMatchKind::VersionMismatch { .. }
                                        ) && pixel_chip_button(
                                            ui,
                                            "复用本地版本",
                                            PixelBtnStyle::Parchment,
                                        )
                                        .clicked()
                                        {
                                            reuse_local_item_idx = Some(idx);
                                        }
                                        if pixel_chip_button(ui, "导入压缩包", PixelBtnStyle::Gold)
                                            .clicked()
                                        {
                                            pick_archive_item_idx = Some(idx);
                                        }
                                        match &item.spec.source {
                                            ModSourceSpec::Direct { .. } => {
                                                if pixel_chip_button(
                                                    ui,
                                                    "直链下载",
                                                    PixelBtnStyle::Green,
                                                )
                                                .clicked()
                                                {
                                                    direct_dl_item_idx = Some(idx);
                                                }
                                            }
                                            ModSourceSpec::Nexus { .. } => {
                                                if pixel_chip_button(
                                                    ui,
                                                    "前往下载",
                                                    PixelBtnStyle::Green,
                                                )
                                                .clicked()
                                                {
                                                    open_queue_item_idx = Some(idx);
                                                }
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                            });
                        });

                        if let CollectionItemStatus::Failed(err) = &item.status {
                            ui.label(RichText::new(err).size(11.5).color(BERRY_LO));
                        }
                        if let Some(instr) = &item.spec.instructions {
                            if !instr.trim().is_empty() {
                                ui.label(RichText::new(instr).size(11.5).color(INK_MUTED));
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            });

        // Execute deferred UI actions cleanly outside borrows
        if do_pause {
            self.collection_cancel_flag.store(true, Ordering::Relaxed);
        }
        if do_start_premium {
            if self.config.nexus_api_key.trim().is_empty() {
                self.set_status("请先在设置中配置 Nexus API Key", true);
            } else {
                self.collection_cancel_flag.store(false, Ordering::Relaxed);
                let cancel = Arc::clone(&self.collection_cancel_flag);
                self.collection_worker_status = "正在启动 Nexus 会员批量安装队列…".into();
                self.collection_worker_progress = 0.05;
                self.collection_worker_rx = Some(spawn_premium_batch_install(
                    session_snapshot.clone(),
                    self.config.nexus_api_key.clone(),
                    self.library_dir.clone(),
                    self.config.keep_old_mod_version,
                    cancel,
                ));
            }
        }
        if let Some(inc) = do_toggle_optional {
            if let Some(s) = self.collections.active_mut() {
                s.set_include_optional(inc, &self.mods);
                CollectionStore::save_session(s);
            }
        }
        if do_reconcile_local {
            self.reload_mods();
            if let Some(s) = self.collections.active_mut() {
                s.reconcile_local_mods(&self.mods);
                let dirs = s.all_installed_dirs();
                let pid = self.profiles.create_or_update_collection_profile(
                    &s.id,
                    s.manifest.slug.clone(),
                    s.manifest.revision,
                    s.manifest.name.clone(),
                    dirs,
                    false,
                );
                s.profile_id = Some(pid);
                CollectionStore::save_session(s);
            }
            self.set_status("已重新匹配本地 Mod 库并同步合集状态", false);
        }
        if do_switch_protected_profile {
            let dirs = session_snapshot.all_installed_dirs();
            let pid = self.profiles.create_or_update_collection_profile(
                &session_snapshot.id,
                session_snapshot.manifest.slug.clone(),
                session_snapshot.manifest.revision,
                session_snapshot.manifest.name.clone(),
                dirs,
                true,
            );
            if let Some(s) = self.collections.active_mut() {
                s.profile_id = Some(pid);
                CollectionStore::save_session(s);
            }
            self.reload_mods();
            self.set_status("已切换到合集受保护只读配置（防误改，支持后续无痛更新）", false);
        }
        if do_clone_protected_profile {
            let dirs = session_snapshot.all_installed_dirs();
            let pid = self.profiles.create_or_update_collection_profile(
                &session_snapshot.id,
                session_snapshot.manifest.slug.clone(),
                session_snapshot.manifest.revision,
                session_snapshot.manifest.name.clone(),
                dirs,
                false,
            );
            if let Some(s) = self.collections.active_mut() {
                s.profile_id = Some(pid.clone());
                CollectionStore::save_session(s);
            }
            if self.profiles.clone_profile(&pid, None).is_some() {
                self.reload_mods();
                self.mods_sub_tab = 0;
                self.set_status("已一键克隆出自由可编辑配置，现在可以随意增删个人 Mod！", false);
            }
        }
        if let Some(idx) = open_queue_item_idx {
            if let Some(item) = session_snapshot.items.get(idx) {
                let url = match &item.spec.source {
                    ModSourceSpec::Nexus { mod_id, file_id, .. } => {
                        Some(nexus_mod_file_download_page(&item.spec.domain_name, *mod_id, *file_id))
                    }
                    other => other.external_url(&item.spec.domain_name),
                };
                if let Some(u) = url {
                    open_url_in_browser(&u);
                    if let Some(s) = self.collections.active_mut() {
                        if let Some(it) = s.items.get_mut(idx) {
                            if matches!(it.spec.source, ModSourceSpec::Nexus { .. }) {
                                it.status = CollectionItemStatus::WaitingUserClick;
                            }
                        }
                        s.active_queue_index = Some(idx);
                        CollectionStore::save_session(s);
                    }
                    self.set_status(
                        format!("已打开「{}」下载页，点击 Mod Manager Download 后将自动接管安装", item.spec.name),
                        false,
                    );
                }
            }
        }
        if let Some(idx) = direct_dl_item_idx {
            if let Some(item) = session_snapshot.items.get(idx) {
                if let ModSourceSpec::Direct { url, .. } = &item.spec.source {
                    self.collection_worker_status = format!("正在下载站外直链「{}」…", item.spec.name);
                    self.collection_worker_progress = 0.1;
                    self.collection_worker_rx = Some(spawn_single_direct_install(
                        session_snapshot.id.clone(),
                        idx,
                        item.spec.clone(),
                        url.clone(),
                        self.library_dir.clone(),
                        self.config.keep_old_mod_version,
                    ));
                }
            }
        }
        if let Some(idx) = pick_archive_item_idx {
            if let Some(item) = session_snapshot.items.get(idx) {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Mod Archive", &["zip", "7z", "rar", "tar", "gz"])
                    .pick_file()
                {
                    let (tx, rx) = std::sync::mpsc::channel();
                    let sid = session_snapshot.id.clone();
                    let spec = item.spec.clone();
                    let lib = self.library_dir.clone();
                    let keep_old_version = self.config.keep_old_mod_version;
                    std::thread::spawn(move || {
                        install_cached_archive_for_item(
                            &sid,
                            idx,
                            &spec,
                            &path,
                            &lib,
                            keep_old_version,
                            &tx,
                            false,
                        );
                        let _ = tx.send(CollectionWorkerEvent::BatchFinished {
                            session_id: sid,
                            paused: false,
                        });
                    });
                    self.collection_worker_status = format!("正在校验并安装「{}」…", item.spec.name);
                    self.collection_worker_progress = 0.25;
                    self.collection_worker_rx = Some(rx);
                }
            }
        }
        if let Some(idx) = custom_fomod_item_idx {
            if let Some(item) = session_snapshot.items.get(idx) {
                if let Some(arc) = &item.cached_archive {
                    self.open_fomod_wizard_for_archive(
                        arc,
                        &item.spec.name,
                        Some((session_snapshot.id.clone(), idx, Some(arc.clone()))),
                        item.spec.fomod_choices.as_deref(),
                        item.spec.install_policy(self.config.keep_old_mod_version),
                    );
                }
            }
        }
        if let Some(idx) = reuse_local_item_idx {
            if let Some(s) = self.collections.active_mut() {
                if let Some(it) = s.items.get_mut(idx) {
                    if let LocalMatchKind::VersionMismatch { dir_name, .. } = &it.local_match {
                        let d = dir_name.clone();
                        it.status = CollectionItemStatus::Installed;
                        it.installed_dirs = vec![d.clone()];
                        let pid = s.profile_id.clone();
                        CollectionStore::save_session(s);
                        if let Some(pid) = pid {
                            self.profiles.set_enabled_in_profile(&pid, &d, true);
                        }
                        self.set_status(format!("已复用本地 Mod「{d}」"), false);
                    }
                }
            }
        }
    }

    pub(super) fn open_fomod_wizard_for_archive(
        &mut self,
        archive_path: &std::path::Path,
        fallback_name: &str,
        collection_ctx: Option<(String, usize, Option<PathBuf>)>,
        preset_choices: Option<&[FomodStepChoice]>,
        policy: crate::mods::InstallPolicy,
    ) {
        let tmp_dir = crate::util::unique_temp_path("junimobox_fomod_ui", "");
        if let Err(e) = crate::mods::extract_archive_to_dir(archive_path, &tmp_dir) {
            self.set_status(e, true);
            return;
        }
        let Some((content_root, fomod_xml)) = crate::fomod::detect_fomod_root(&tmp_dir) else {
            let _ = std::fs::remove_dir_all(&tmp_dir);
            self.set_status("该压缩包未包含 FOMOD 多分支配置", true);
            return;
        };
        match parse_fomod_file(&fomod_xml) {
            Ok(cfg) => {
                let mut state = FomodWizardState::new(cfg);
                if let Some(p) = preset_choices {
                    state.apply_collection_choices(p);
                }
                self.fomod_modal = Some(FomodModalSession {
                    temp_extract_dir: tmp_dir,
                    content_root,
                    fallback_name: fallback_name.to_string(),
                    policy,
                    state,
                    collection_ctx,
                    preview_tex: None,
                    error_msg: None,
                });
            }
            Err(e) => {
                let _ = std::fs::remove_dir_all(&tmp_dir);
                self.set_status(e, true);
            }
        }
    }

    /// Interactive pixel-themed FOMOD Step-by-Step Selection Wizard modal.
    pub(super) fn render_fomod_wizard_modal(&mut self, ctx: &egui::Context) {
        let Some(modal) = self.fomod_modal.as_mut() else {
            return;
        };

        let mut close_cancel = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        let mut confirm_install = false;

        egui::Window::new(crate::i18n::localize_str("FOMOD 组件装配向导").as_ref())
            .collapsible(false)
            .resizable(true)
            .default_size(Vec2::new(720.0, 520.0))
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                let visible = modal.state.visible_step_indices();
                let total_steps = visible.len().max(1);
                if modal.state.current_visible_pos >= total_steps {
                    modal.state.current_visible_pos = total_steps - 1;
                }
                let cur_pos = modal.state.current_visible_pos;
                let step_idx_opt = visible.get(cur_pos).copied();

                // Header
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(&modal.state.config.module_name)
                            .size(16.0)
                            .strong()
                            .color(INK_PRIMARY),
                    );
                    if let Some(s_idx) = step_idx_opt {
                        pixel_badge(
                            ui,
                            &format!(
                                "步骤 {} / {}：{}",
                                cur_pos + 1,
                                total_steps,
                                modal.state.config.steps[s_idx].name
                            ),
                            HONEY_SOFT,
                            WOOD_OUTLINE,
                        );
                    }
                });
                ui.add_space(6.0);

                // Two-column body: left options, right description + preview image
                let body_h = (ui.available_height() - 62.0).max(220.0);
                ui.horizontal(|ui| {
                    let left_w = (ui.available_width() * 0.56).max(260.0);
                    let right_w = (ui.available_width() - left_w - 10.0).max(200.0);

                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("fomod_steps_scroll")
                                .show(ui, |ui| {
                                    if let Some(s_idx) = step_idx_opt {
                                        let groups_len = modal.state.config.steps[s_idx].groups.len();
                                        for g_idx in 0..groups_len {
                                            let g_name =
                                                modal.state.config.steps[s_idx].groups[g_idx].name.clone();
                                            let g_type =
                                                modal.state.config.steps[s_idx].groups[g_idx].group_type;
                                            let rule_lbl = match g_type {
                                                GroupType::SelectExactlyOne => "单选必选",
                                                GroupType::SelectAtMostOne => "最多选 1 项",
                                                GroupType::SelectAtLeastOne => "至少选 1 项",
                                                GroupType::SelectAll => "全选必装",
                                                GroupType::SelectAny => "任意多选",
                                            };
                                            stardew_card(ui, PARCHMENT_CARD, WOOD_MID, |ui| {
                                                ui.horizontal(|ui| {
                                                    ui.label(
                                                        RichText::new(&g_name)
                                                            .strong()
                                                            .size(13.5)
                                                            .color(INK_PRIMARY),
                                                    );
                                                    pixel_badge(ui, rule_lbl, PARCHMENT_BG, INK_MUTED);
                                                });
                                                ui.add_space(4.0);
                                                let plugins_len = modal.state.config.steps[s_idx]
                                                    .groups[g_idx]
                                                    .plugins
                                                    .len();
                                                for p_idx in 0..plugins_len {
                                                    let p_name = modal.state.config.steps[s_idx]
                                                        .groups[g_idx]
                                                        .plugins[p_idx]
                                                        .name
                                                        .clone();
                                                    let p_type = modal.state.config.steps[s_idx]
                                                        .groups[g_idx]
                                                        .plugins[p_idx]
                                                        .default_type;
                                                    let is_sel = modal.state.selections[s_idx][g_idx]
                                                        .contains(&p_idx);
                                                    let is_radio = matches!(
                                                        g_type,
                                                        GroupType::SelectExactlyOne
                                                            | GroupType::SelectAtMostOne
                                                    );
                                                    let marker = if is_radio {
                                                        if is_sel { "●" } else { "○" }
                                                    } else if is_sel {
                                                        "☑"
                                                    } else {
                                                        "☐"
                                                    };
                                                    let label = if p_type == PluginType::Recommended {
                                                        format!("{marker} {p_name} ★")
                                                    } else {
                                                        format!("{marker} {p_name}")
                                                    };
                                                    let resp = ui.selectable_label(is_sel, label);
                                                    if resp.hovered() {
                                                        modal.state.preview_plugin =
                                                            Some((s_idx, g_idx, p_idx));
                                                    }
                                                    if resp.clicked() {
                                                        modal.state.toggle_plugin(s_idx, g_idx, p_idx);
                                                        modal.error_msg = None;
                                                    }
                                                }
                                            });
                                            ui.add_space(6.0);
                                        }
                                    } else {
                                        ui.label(crate::i18n::localize_str("本 FOMOD 仅包含必需组件，点击确认即可完成装配。").as_ref());
                                    }
                                });
                        },
                    );

                    ui.add_space(8.0);

                    ui.allocate_ui_with_layout(
                        Vec2::new(right_w, body_h),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            stardew_card(ui, PARCHMENT_BG, WOOD_MID, |ui| {
                                let preview = modal.state.preview_plugin.or_else(|| {
                                    step_idx_opt.and_then(|s_idx| {
                                        modal.state.selections[s_idx]
                                            .iter()
                                            .enumerate()
                                            .find_map(|(g_idx, sel)| {
                                                sel.first().map(|&p_idx| (s_idx, g_idx, p_idx))
                                            })
                                    })
                                });
                                if let Some((s, g, p)) = preview {
                                    if let Some(plugin) = modal
                                        .state
                                        .config
                                        .steps
                                        .get(s)
                                        .and_then(|st| st.groups.get(g))
                                        .and_then(|gr| gr.plugins.get(p))
                                    {
                                        ui.label(
                                            RichText::new(&plugin.name)
                                                .strong()
                                                .size(14.0)
                                                .color(INK_PRIMARY),
                                        );
                                        ui.add_space(4.0);
                                        if let Some(img_rel) = &plugin.image_path {
                                            let need_load = modal
                                                .preview_tex
                                                .as_ref()
                                                .map(|(k, _)| k != img_rel)
                                                .unwrap_or(true);
                                            if need_load {
                                                modal.preview_tex = resolve_preview_image_path(
                                                    &modal.content_root,
                                                    img_rel,
                                                )
                                                .and_then(|fp| image::open(fp).ok())
                                                .map(|img| {
                                                    let rgba = img.to_rgba8();
                                                    let size =
                                                        [rgba.width() as usize, rgba.height() as usize];
                                                    let ci = egui::ColorImage::from_rgba_unmultiplied(
                                                        size,
                                                        rgba.as_raw(),
                                                    );
                                                    let tex = ui.ctx().load_texture(
                                                        format!("fomod_prev_{img_rel}"),
                                                        ci,
                                                        egui::TextureOptions::LINEAR,
                                                    );
                                                    (img_rel.clone(), tex)
                                                });
                                            }
                                            if let Some((_, tex)) = &modal.preview_tex {
                                                let sz = tex.size_vec2();
                                                let max_w = (ui.available_width() - 8.0).max(120.0);
                                                let scale = (max_w / sz.x.max(1.0)).min(180.0 / sz.y.max(1.0)).min(1.0);
                                                ui.image((tex.id(), sz * scale));
                                                ui.add_space(6.0);
                                            }
                                        }
                                        egui::ScrollArea::vertical()
                                            .id_salt("fomod_desc_scroll")
                                            .show(ui, |ui| {
                                                let desc = if plugin.description.is_empty() {
                                                    "该组件无额外说明"
                                                } else {
                                                    plugin.description.as_str()
                                                };
                                                ui.label(
                                                    RichText::new(desc)
                                                        .size(12.5)
                                                        .color(INK_MUTED),
                                                );
                                            });
                                    }
                                }
                            });
                        },
                    );
                });

                if let Some(err) = &modal.error_msg {
                    ui.add_space(4.0);
                    ui.label(RichText::new(err).size(12.0).color(BERRY_LO));
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if pixel_chip_button(ui, "取消", PixelBtnStyle::Parchment).clicked() {
                        close_cancel = true;
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let is_last = cur_pos + 1 >= total_steps;
                        if is_last {
                            if pixel_button(ui, "确认装配安装", PixelBtnStyle::Green).clicked() {
                                if let Some(s_idx) = step_idx_opt {
                                    if let Some(err) = modal.state.validate_step(s_idx) {
                                        modal.error_msg = Some(err);
                                    } else {
                                        confirm_install = true;
                                    }
                                } else {
                                    confirm_install = true;
                                }
                            }
                        } else if pixel_button(ui, "下一步", PixelBtnStyle::Green).clicked() {
                            if let Some(s_idx) = step_idx_opt {
                                if let Some(err) = modal.state.validate_step(s_idx) {
                                    modal.error_msg = Some(err);
                                } else {
                                    modal.state.current_visible_pos += 1;
                                    modal.error_msg = None;
                                }
                            }
                        }
                        if cur_pos > 0
                            && pixel_chip_button(ui, "上一步", PixelBtnStyle::Parchment).clicked()
                        {
                            modal.state.current_visible_pos = cur_pos.saturating_sub(1);
                            modal.error_msg = None;
                        }
                    });
                });
            });

        if close_cancel {
            if let Some(m) = self.fomod_modal.take() {
                m.cleanup_temp();
            }
        } else if confirm_install {
            if let Some(m) = self.fomod_modal.take() {
                let res = execute_fomod_install(
                    &m.content_root,
                    &m.state,
                    &self.library_dir,
                    &m.fallback_name,
                    m.policy,
                );
                let exported_choices = m.state.export_choices();
                let col_ctx = m.collection_ctx.clone();
                m.cleanup_temp();
                match res {
                    Ok(dirs) => {
                        if let Some((sid, item_idx, cached_arc)) = col_ctx {
                            let mut pid_opt = None;
                            if let Some(s) =
                                self.collections.sessions.iter_mut().find(|s| s.id == sid)
                            {
                                if let Some(it) = s.items.get_mut(item_idx) {
                                    it.status = CollectionItemStatus::Installed;
                                    it.installed_dirs = dirs.clone();
                                    it.spec.fomod_choices = Some(exported_choices);
                                    if cached_arc.is_some() {
                                        it.cached_archive = cached_arc;
                                    }
                                }
                                s.active_queue_index = s.next_pending_index();
                                pid_opt = s.profile_id.clone();
                                CollectionStore::save_session(s);
                            }
                            if let Some(pid) = pid_opt {
                                for d in &dirs {
                                    self.profiles.set_enabled_in_profile(&pid, d, true);
                                }
                            }
                        } else if !self.profiles.is_active_protected() {
                            for d in &dirs {
                                self.profiles.set_enabled_in_active(d, true);
                            }
                        }
                        self.reload_mods();
                        self.set_status(
                            format!("FOMOD 组件已装配完成：{}", dirs.join(", ")),
                            false,
                        );
                    }
                    Err(e) => {
                        self.set_status(e, true);
                    }
                }
            }
        }
    }
}
