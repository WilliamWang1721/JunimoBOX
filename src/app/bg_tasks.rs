//! Extracted view/controller submodule `bg_tasks` from `src/app.rs`.

use super::*;

fn live_photo_reveal_target(
    reveal: bool,
    outputs: &[crate::live_photo::LivePhotoOutputFile],
) -> Option<&Path> {
    if reveal {
        outputs.first().map(|item| item.path.as_path())
    } else {
        None
    }
}

fn live_photo_saved_notice(
    reveal: bool,
    result: &crate::live_photo::LivePhotoExportResult,
) -> Option<(&str, bool)> {
    if reveal || result.outputs.is_empty() {
        return None;
    }
    let token = result.job.completion_token.as_deref()?;
    let key_frame_only = result.outputs.iter().all(|output| output.platform == "PNG");
    Some((token, key_frame_only))
}

fn drain_update_events(rx: &Receiver<UpdateCheckEvent>) -> (Vec<UpdateCheckEvent>, bool) {
    let mut events = Vec::new();
    loop {
        match rx.try_recv() {
            Ok(event) => events.push(event),
            Err(mpsc::TryRecvError::Empty) => return (events, false),
            Err(mpsc::TryRecvError::Disconnected) => return (events, true),
        }
    }
}

// A matching channel alone isn't enough to authorize installation: the exact
// package the user selected must still be the active download.
fn matches_active_download(
    active: UpdateChannel,
    downloading: bool,
    selected: Option<&ReleaseInfo>,
    received: &ReleaseInfo,
) -> bool {
    downloading && selected == Some(received) && received.is_eligible_for(active)
}

// The room picker resets the previous code only when a new room starts.
fn copy_fresh_host_room_code(role: Option<P2pRole>, previous: &str, current: &str) -> bool {
    role == Some(P2pRole::Host) && previous.is_empty() && !current.is_empty()
}

impl JunimoApp {
    pub(super) fn clear_update_offer(&mut self) {
        self.self_update_available = None;
        self.ready_update_for_install = None;
        self.pending_auto_update_modal = None;
        self.show_auto_update_modal = false;
        self.self_update_progress = None;
        self.self_update_downloading = false;
    }

    pub(super) fn poll_automatic_update(&mut self, ctx: &egui::Context) {
        // An unattended worker never produces a manual DownloadReady event.
        // In particular, completing it cannot close this app or stop a game.
        match self.automatic_update.poll() {
            Some(AutoStage::Progress(done, total)) => self.self_update_progress = Some((done, total)),
            Some(AutoStage::Queued) => {
                self.clear_update_offer();
                self.self_update_status = i18n::localize_str("更新已备好，下次打开时安装。").into_owned();
            }
            Some(AutoStage::Failed) => {
                self.clear_update_offer();
                self.self_update_status = i18n::localize_str("无法自动更新，请稍后重试或手动更新。").into_owned();
            }
            None => {}
        }
        if self.automatic_update.downloading() {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
    }

    pub(super) fn poll_background_tasks(&mut self, ctx: &egui::Context) {
        if self.coop_auto.writing() {
            // Keep disconnects, changed offers and revocations live while the
            // rest of the desk cannot race the install lock or reload a stage.
            self.poll_coop_network_events(ctx);
            self.poll_coop_commit(ctx);
            return;
        }
        self.coop_preflight.poll(ctx);
        // Periodic auto-refresh of Mods directory (every 3s) to sync external manual add/remove
        if self.last_mods_watch_at.elapsed() >= Duration::from_secs(3) {
            self.last_mods_watch_at = Instant::now();
            // A startup sync or manual replacement can change the installed Companion
            // while settings are open. Never scan the DLLs in the render loop.
            if self.view == ActiveView::Guide && self.settings_category == 3 {
                self.companion_install_status = inspect_companion_status(self.paths.game_dir.as_deref());
            }
            let watch_dir = if self.library_dir.is_dir() {
                self.library_dir.clone()
            } else if let Some(md) = self.paths.mods_dir.clone() {
                md
            } else {
                PathBuf::new()
            };
            if watch_dir.is_dir() {
                let fp = crate::mods::compute_mods_dir_fingerprint(&watch_dir);
                if self.mods_dir_fingerprint != 0 && fp != self.mods_dir_fingerprint {
                    self.mods_dir_fingerprint = fp;
                    self.reload_mods();
                } else if self.mods_dir_fingerprint == 0 {
                    self.mods_dir_fingerprint = fp;
                }
            }
        }
        // Periodic SMAPI compatibility DB auto-sync based on user-configured interval
        if self.compat_sync_rx.is_none() && self.config.compat_sync_interval_hours > 0 {
            let now_secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let interval = (self.config.compat_sync_interval_hours as u64) * 3600;
            if now_secs.saturating_sub(self.config.last_compat_sync_epoch) >= interval {
                self.start_compat_db_sync();
            }
        }
        for act in drain_menu_actions() {
            // Native macOS accelerators bypass egui's shortcut handler. Drop
            // blocked actions rather than running them after the dialog closes.
            if self.is_fullscreen_or_modal_active() {
                continue;
            }
            match act {
                MenuAction::ImportArchive => self.pick_and_install_archive(),
                MenuAction::ImportFolder => self.pick_and_install_folder(),
                MenuAction::BackupNow => self.run_save_backup("菜单备份"),
                MenuAction::OpenLibraryDir => Self::open_in_finder(&self.library_dir),
                MenuAction::LaunchGame => self.start_embedded_smapi(),
                MenuAction::DualLaunch => self.start_dual_embedded_smapi(),
                MenuAction::CheckUpdates => self.start_silent_batch_update_check(),
                MenuAction::SwitchHome => { self.view = ActiveView::Home; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchMods => { self.view = ActiveView::Mods; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchPresets => { self.view = ActiveView::Mods; self.mods_sub_tab = 1; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchCoop => { self.view = ActiveView::P2p; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchBackup => { self.refresh_backups(); self.view = ActiveView::Backup; self.view_switched_at = Instant::now(); }
                MenuAction::SwitchEditor => {
                    if self.config.god_mode_enabled {
                        self.refresh_backups();
                        self.view = ActiveView::Editor;
                    } else {
                        // The native menu is installed once; do not bypass the Settings opt-in.
                        self.view = ActiveView::Guide;
                    }
                    self.view_switched_at = Instant::now();
                }
                MenuAction::SwitchSettings => { self.view = ActiveView::Guide; self.view_switched_at = Instant::now(); }
                MenuAction::OpenOnboarding => self.open_onboarding(),
                MenuAction::OpenFeatureTour => self.start_feature_tour(),
                MenuAction::ExportReport => {
                    let prof = self.profiles.active().name.clone();
                    if let Ok(p) = export_full_error_report(
                        self.paths.game_dir.as_deref(),
                        self.paths.smapi_version.as_deref(),
                        &self.library_dir,
                        &prof,
                        AppConfig::is_portable_active(),
                        &self.mods,
                        &self.conflicts,
                        &self.runtime_status,
                        &self.smart_alerts,
                        &self.console_logs,
                        &self.profiler_data,
                    ) {
                        Self::open_in_finder(&p);
                        self.set_status("已导出全量诊断报告", false);
                    }
                }
            }
        }
        // Upload any fetched Nexus cover thumbnails to GPU textures
        while let Some(fetched) = self.thumb_mgr.try_recv() {
            if !self.thumb_textures.contains_key(&fetched.nexus_id) {
                while self.thumb_textures.len() >= 96 {
                    if let Some(evict_id) = self.thumb_texture_order.pop_front() {
                        self.thumb_textures.remove(&evict_id);
                    } else {
                        break;
                    }
                }
                self.thumb_texture_order.push_back(fetched.nexus_id);
            }
            let tex = ctx.load_texture(
                format!("nexus_thumb_{}", fetched.nexus_id),
                fetched.to_color_image(),
                egui::TextureOptions::LINEAR,
            );
            self.thumb_textures.insert(fetched.nexus_id, tex);
        }

        if let Some(rx) = &self.env_check_rx {
            match rx.try_recv() {
                Ok(report) => {
                    self.env_check_rx = None;
                    self.env_report = Some(report);
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.env_check_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = &self.i18n_audit_rx {
            match rx.try_recv() {
                Ok(reports) => {
                    self.i18n_audit_rx = None;
                    self.i18n_audit_reports = reports;
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.i18n_audit_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = &self.compat_sync_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.compat_sync_rx = None;
                    match res {
                        Ok(db) => {
                            let cnt = db.fetched_count;
                            self.compat_db = db;
                            self.config.last_compat_sync_epoch = crate::util::now_unix_secs();
                            self.config.save();
                            self.finish_bg_task_by_kind("compat_sync", BgTaskStatus::Completed, "SMAPI 兼容性数据库同步完成".into());
                            self.set_status(format!("已同步 SMAPI 官方兼容性数据库（收录 {cnt} 条预警）"), false);
                        }
                        Err(e) => {
                            self.finish_bg_task_by_kind("compat_sync", BgTaskStatus::Error, e.clone());
                            self.set_status(e, true);
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.finish_bg_task_by_kind("compat_sync", BgTaskStatus::Error, "Worker disconnected".into());
                    self.compat_sync_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.web_log_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.web_log_rx = None;
                    match res {
                        Ok(parsed) => {
                            self.web_log_error = None;
                            self.web_log_result = Some(parsed);
                        }
                        Err(e) => {
                            self.web_log_error = Some(e);
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.web_log_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        if let Some(rx) = &self.shortlink_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.shortlink_rx = None;
                    match res {
                        Ok(sl) => {
                            ctx.copy_text(sl.url.clone());
                            self.set_status(
                                format!("已生成 SMAPI 日志短链并自动复制：{}", sl.url),
                                false,
                            );
                            self.last_shortlink = Some(sl);
                        }
                        Err(e) => self.set_status(e, true),
                    }
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.shortlink_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        if self.config.backup.periodic_enabled && self.smapi_proc.is_some() {
            let interval =
                Duration::from_secs(u64::from(self.config.backup.periodic_minutes.max(5)) * 60);
            if self.last_periodic_backup.elapsed() >= interval {
                self.run_save_backup("定时备份");
            }
        }

        // Poll Cloud Sync background task
        if let Some(rx) = &self.cloud_sync_rx {
            match rx.try_recv() {
                Ok(res) => {
                    match res {
                        Ok(msg) => {
                            self.cloud_sync_status = msg.clone();
                            if self.cloud_sync_pulls_config {
                                self.config = AppConfig::load();
                                self.profiles = ProfileStore::load();
                                if let Some(game_dir) = self.config.game_dir.clone() {
                                    self.paths = GamePaths::from_game_dir(game_dir);
                                } else {
                                    self.paths = GamePaths::default();
                                }
                            }
                            self.reload_mods();
                            self.refresh_backups();
                            self.set_status(msg, false);
                        }
                        Err(err) => {
                            self.cloud_sync_status = format!("✕ {err}");
                            self.set_status(err, true);
                        }
                    }
                    self.cloud_sync_rx = None;
                    self.cloud_sync_pulls_config = false;
                    self.cloud_sync_is_pulling = false;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.cloud_sync_rx = None;
                    self.cloud_sync_pulls_config = false;
                    self.cloud_sync_is_pulling = false;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        // Timed AFK Mode auto-freeze check
        if self.afk_active && !self.game_frozen {
            if let (Some(started), Some(proc)) = (self.afk_started_at, &self.smapi_proc) {
                let target_secs = (self.afk_target_minutes as u64) * 60;
                if target_secs > 0 && started.elapsed().as_secs() >= target_secs {
                    let pid = proc.pid();
                    if freeze_game_process(pid, true).is_ok() {
                        self.game_frozen = true;
                        self.freeze_started_at = Some(Instant::now());
                        self.end_afk();
                        self.show_important_notice(
                            "定时挂机已到点",
                            format!("已挂机满 {} 分钟，JunimoBox 已自动冻结星露谷进程（CPU 归零）并隐藏窗口。需要继续游玩时点击首页「恢复游戏」即可。", self.afk_target_minutes),
                            false,
                        );
                    }
                }
            }
        }

        // Keep lightweight 500ms repaint heartbeat so background nxm:// Vortex jumps wake immediately!
        ctx.request_repaint_after(Duration::from_millis(500));
        if self.last_nxm_poll.elapsed() >= Duration::from_millis(350) {
            self.last_nxm_poll = Instant::now();
            for incoming in drain_nxm_queue() {
                self.nxm_pending_queue.push_back(incoming);
            }
        }
        self.poll_collection_events();
        if self.nexus_rx.is_none() && self.external_import_modal.is_none() {
            if let Some(next_nxm) = self.nxm_pending_queue.pop_front() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                if crate::collections::is_collection_nxm_url(&next_nxm) {
                    self.start_collection_import_from_url(&next_nxm);
                } else if let Some(link) = parse_nxm_url(&next_nxm) {
                    if !self.try_intercept_nxm_for_collection(&link) {
                        self.open_nxm_import_modal(&next_nxm);
                    }
                } else {
                    self.open_nxm_import_modal(&next_nxm);
                }
            }
        }

        if let Some(rx) = &self.release_rx {
            match rx.try_recv() {
                Ok(res) => {
                    if let Ok(rel) = res {
                        self.latest_smapi = Some(rel);
                    }
                    self.release_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.release_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = &self.update_check_rx {
            match rx.try_recv() {
                Ok(res) => {
                    match res {
                        Ok(mut map) => {
                            retain_applicable_updates(&mut map, &self.mods);
                            for (check, name) in self.current_during_batch.drain(..) {
                                check.reconcile(&self.mods, &self.profiles.active().id, &name, &check.version, &mut map);
                            }
                            let cnt = map.len();
                            self.available_updates = map;
                            self.finish_bg_task_by_kind("update_check", BgTaskStatus::Completed, format!("发现 {cnt} 个 Mod 可更新"));
                            if cnt > 0 {
                                self.set_status(format!("发现 {cnt} 个 Mod 可更新"), false);
                            }
                        }
                        Err(e) => {
                            self.finish_bg_task_by_kind("update_check", BgTaskStatus::Error, e.clone());
                            self.set_status(e, true);
                        }
                    }
                    self.update_check_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.finish_bg_task_by_kind("update_check", BgTaskStatus::Error, "Worker disconnected".into());
                    self.update_check_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        if let Some(rx) = &self.install_rx {
            let events: Vec<InstallEvent> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
            let mut finished = false;
            for ev in events {
                match ev {
                    InstallEvent::Progress { stage, ratio } => {
                        self.install_stage = stage;
                        self.install_progress = ratio;
                    }
                    InstallEvent::Log(line) => self.install_logs.push(line),
                    InstallEvent::Done(ver) => {
                        self.install_progress = 1.0;
                        self.install_stage = format!("SMAPI {ver} 已就绪");
                        self.set_status(format!("SMAPI {ver} 安装/更新成功"), false);
                        finished = true;
                    }
                    InstallEvent::Failed(error) => {
                        let timed_out = error.is_timeout();
                        let message = error.user_message();
                        self.install_stage = if timed_out { message.clone() } else { format!("安装失败: {message}") };
                        self.set_status(message, true);
                        finished = true;
                    }
                }
            }
            if finished {
                self.install_rx = None;
                self.reload_mods();
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }

        if let Some(rx) = &self.nexus_rx {
            let events: Vec<NexusEvent> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
            let mut finished = false;
            let mut opened_browser_fallback = false;
            for ev in events {
                match ev {
                    NexusEvent::Progress { label, ratio } => {
                        self.nexus_stage = label.clone();
                        self.nexus_progress = ratio;
                        let parsed_name = label
                            .split('「')
                            .nth(1)
                            .and_then(|rest| rest.split('」').next())
                            .filter(|n| !n.trim().is_empty())
                            .map(|n| format!("下载 Mod：{n}"));
                        if let Some(t) = self.bg_tasks.iter_mut().find(|t| t.kind == "nexus_dl" && t.status == BgTaskStatus::Running) {
                            t.progress = ratio;
                            t.detail = label;
                            if let Some(new_title) = parsed_name {
                                t.title = new_title;
                            }
                        } else {
                            let title = parsed_name.unwrap_or_else(|| "下载 Mod".into());
                            self.register_bg_task("nexus_dl", title, label);
                        }
                    }
                    NexusEvent::AlreadyCurrent { mod_name, version } => {
                        self.nexus_progress = 1.0;
                        self.nexus_stage.clear();
                        self.waiting_for_nxm_before_next_batch = false;
                        let confirmed = self.nexus_check.take().is_some_and(|check| {
                            if !check.reconcile(&self.mods, &self.profiles.active().id, &mod_name, &version, &mut self.available_updates) {
                                return false;
                            }
                            if self.update_check_rx.is_some() {
                                self.current_during_batch.push((check, mod_name.clone()));
                            }
                            true
                        });
                        let msg = if confirmed {
                            format!("{mod_name} {version} · {}", i18n::localize_str("已是最新版本"))
                        } else {
                            format!("{mod_name} · Nexus {version}")
                        };
                        self.finish_bg_task_by_kind("nexus_dl", BgTaskStatus::Completed, msg.clone());
                        if confirmed { self.set_status(msg, false); }
                        finished = true;
                    }
                    NexusEvent::Installed { mod_name } => {
                        self.nexus_progress = 1.0;
                        self.nexus_stage.clear();
                        self.waiting_for_nxm_before_next_batch = false;
                        self.last_nexus_result = Some(Ok(mod_name.clone()));
                        if !self.mods.iter().any(|m| m.dir_name.eq_ignore_ascii_case(&mod_name)) {
                            self.profiles.set_enabled_in_active(&mod_name, true);
                        }
                        let msg = format!("已安装「{mod_name}」");
                        self.finish_bg_task_by_kind("nexus_dl", BgTaskStatus::Completed, msg.clone());
                        self.set_status(msg, false);
                        finished = true;
                    }
                    NexusEvent::OpenBrowserFallback { url, reason } => {
                        open_url_in_browser(&url);
                        self.nexus_stage.clear();
                        self.finish_bg_task_by_kind("nexus_dl", BgTaskStatus::Paused, reason.clone());
                        if !self.config.nexus_open_all_at_once && !self.batch_update_queue.is_empty() {
                            self.waiting_for_nxm_before_next_batch = true;
                            let rem = self.batch_update_queue.len();
                            self.set_status(
                                format!("{reason}（剩余 {rem} 个将在本 Mod 下载完成后自动依次打开）"),
                                false,
                            );
                        } else {
                            self.set_status(reason, false);
                        }
                        opened_browser_fallback = true;
                        finished = true;
                    }
                    NexusEvent::Failed(error) => {
                        let err = error.user_message();
                        self.nexus_stage.clear();
                        self.last_nexus_result = Some(Err(err.clone()));
                        self.finish_bg_task_by_kind("nexus_dl", BgTaskStatus::Error, err.clone());
                        self.set_status(err, true);
                        finished = true;
                    }
                }
            }
            if finished {
                self.nexus_rx = None;
                self.nexus_check = None;
                self.reload_mods();
                if let Some(next_nxm) = self.pending_nxm_queue.pop_front() {
                    self.handle_nxm_url(&next_nxm);
                } else if !(opened_browser_fallback && !self.config.nexus_open_all_at_once) {
                    self.pump_batch_update_queue();
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(60));
            }
        }

        let mut pending_lines = Vec::new();
        let mut exited_code: Option<Option<i32>> = None;
        if let Some(proc) = self.smapi_proc.as_mut() {
            exited_code = self.bisect_monitor.poll(proc, &mut pending_lines);
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        for line in pending_lines {
            self.push_console_line(&line);
        }
        if let Some(code) = exited_code {
            self.smapi_proc = None;
            self.reset_game_controls();
            let profile = self.profiles.active();
            let same_session = self.bisect_session.as_ref().filter(|s| {
                s.profile_id == profile.id && s.original_enabled_mods == profile.enabled_mods
            });
            if self.bisect_monitor.take_failure(same_session) {
                self.record_bisect_result(true);
                self.set_status(i18n::localize_str("游戏意外退出，已记录本轮结果。"), true);
            }
            self.pending_second_launch_at = None;
            let note = match code {
                Some(0) | None => "[JunimoBox] 主游戏进程已退出".to_string(),
                Some(c) => format!("[JunimoBox] 主游戏进程已退出 ({c})"),
            };
            self.push_console_line(&note);
        }

        if let Some((when, game_dir, mods_dir)) = self.pending_second_launch_at.clone() {
            if Instant::now() >= when {
                self.pending_second_launch_at = None;
                if !self.block_game_start_during_cloud_pull() {
                    match SmapiProcess::spawn(&game_dir, Some(&mods_dir)) {
                        Ok(proc2) => {
                            self.smapi_proc_second = Some(proc2);
                            self.push_console_line("[JunimoBox] 副窗口 (#2) 已启动，输入 127.0.0.1 加入");
                        }
                        Err(err) => self.set_status(format!("启动副窗口失败: {err}"), true),
                    }
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }

        let mut pending_lines_2 = Vec::new();
        let mut exited_code_2: Option<Option<i32>> = None;
        if let Some(proc2) = self.smapi_proc_second.as_mut() {
            while let Ok(ev) = proc2.rx.try_recv() {
                match ev {
                    RunnerEvent::Line(line) => pending_lines_2.push(line),
                }
            }
            exited_code_2 = proc2.try_poll_exit();
            ctx.request_repaint_after(Duration::from_millis(60));
        }
        for line in pending_lines_2 {
            self.push_console_line(&format!("[分身#2] {line}"));
        }
        if let Some(code) = exited_code_2 {
            self.smapi_proc_second = None;
            let note = match code {
                Some(0) | None => "[JunimoBox] 副窗口 (#2) 已退出".to_string(),
                Some(c) => format!("[JunimoBox] 副窗口 (#2) 已退出 ({c})"),
            };
            self.push_console_line(&note);
        }

        self.finish_smapi_session_if_idle();

        // Settings replace the receiver on every switch, even A -> B -> A.
        // Also guard pending translations and any already-delivered events.
        let active = self.config.update_channel;
        if self.self_update_available.as_ref().is_some_and(|rel| !rel.is_eligible_for(active)) {
            self.clear_update_offer();
            self.self_update_status.clear();
        }
        if let Some(rx) = &self.self_update_rx {
            let (evs, disconnected) = drain_update_events(rx);
            let mut done = false;
            for ev in evs {
                match ev {
                    UpdateCheckEvent::UpToDate { current, channel } => {
                        done = true;
                        if channel != active { continue; }
                        self.clear_update_offer();
                        self.self_update_status = format!("✓ 已是最新 v{current}（{}）", channel.label());
                    }
                    UpdateCheckEvent::NoCompatibleRelease { channel } => {
                        done = true;
                        if channel != active { continue; }
                        self.clear_update_offer();
                        self.self_update_status = format!("{} · {}", channel.label(),
                            i18n::localize_str("此渠道暂无适用于当前系统的版本"));
                    }
                    UpdateCheckEvent::UpdateAvailable(rel) => {
                        done = true;
                        if !rel.is_eligible_for(active) { continue; }
                        if self.config.auto_check_updates && self.automatic_update.enabled(active) {
                            self.clear_update_offer();
                            self.self_update_downloading = true;
                            self.self_update_progress = Some((0, rel.asset_size));
                            self.self_update_status = i18n::localize_str("正在后台下载更新…").into_owned();
                            self.automatic_update.start(rel);
                            continue;
                        }
                        let ch = rel.channel.label();
                        let lines = extract_markdown_translatable_lines(&rel.body);
                        let (tr_done, tr_total) = self
                            .translator
                            .enqueue_batch(lines.iter().map(|l| l.as_str()));
                        self.self_update_available = Some(rel.clone());
                        if tr_done >= tr_total {
                            self.self_update_status = format!("发现新版本 v{} [{ch}]", rel.version);
                            self.pending_auto_update_modal = None;
                            self.show_auto_update_modal = true;
                        } else {
                            self.self_update_status = format!("发现新版本 v{} [{ch}]，正在翻译更新内容…", rel.version);
                            self.pending_auto_update_modal = Some(Instant::now());
                            self.show_auto_update_modal = false;
                        }
                    }
                    UpdateCheckEvent::CheckFailed { channel, error } => {
                        done = true;
                        if channel != active { continue; }
                        self.clear_update_offer();
                        let timed_out = error.is_timeout();
                        let message = error.user_message();
                        if timed_out {
                            self.set_status(message.clone(), true);
                        }
                        self.self_update_status = message;
                    }
                    UpdateCheckEvent::DownloadProgress { downloaded, total } => {
                        if self.self_update_downloading && self.self_update_available.is_some() {
                            self.self_update_progress = Some((downloaded, total));
                        }
                    }
                    UpdateCheckEvent::DownloadReady { path, release } => {
                        done = true;
                        let approved = matches_active_download(
                            active, self.self_update_downloading, self.self_update_available.as_ref(), &release,
                        );
                        self.self_update_downloading = false;
                        self.self_update_progress = None;
                        if !approved { continue; }
                        self.ready_update_for_install = Some((path, release));
                        self.self_update_status = i18n::localize_str("更新已下载，等待安装").into_owned();
                        self.request_guarded_exit(ctx, ExitIntent::InstallUpdate);
                    }
                    UpdateCheckEvent::DownloadFailed(error) => {
                        done = true;
                        if !self.self_update_downloading { continue; }
                        self.self_update_downloading = false;
                        self.self_update_progress = None;
                        let timed_out = error.is_timeout();
                        let message = error.user_message();
                        self.self_update_status = message.clone();
                        if timed_out {
                            self.set_status(message, true);
                        } else {
                            self.show_important_notice("下载更新失败", message, true);
                        }
                    }
                }
            }
            if disconnected && !done {
                // A dropped worker without a terminal event must not leave a
                // permanent spinner or lock the user out of changing channels.
                self.clear_update_offer();
                self.self_update_status = i18n::localize_str("更新中断，请重试。").into_owned();
            }
            if done || disconnected {
                self.self_update_rx = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }

        self.poll_automatic_update(ctx);

        if let Some(since) = self.pending_auto_update_modal {
            let timed_out = since.elapsed() >= Duration::from_secs(12);
            let all_ready = if let Some(rel) = &self.self_update_available {
                let lines = extract_markdown_translatable_lines(&rel.body);
                let (d, t) = self.translator.enqueue_batch(lines.iter().map(|l| l.as_str()));
                d >= t || !self.translator.has_inflight()
            } else {
                true
            };
            if all_ready || timed_out {
                self.pending_auto_update_modal = None;
                if let Some(rel) = &self.self_update_available {
                    let ch = rel.channel.label();
                    self.self_update_status = format!("发现新版本 v{} [{ch}]", rel.version);
                    self.show_auto_update_modal = true;
                }
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }

        if let Some(since) = self.pending_changelog_modal {
            let timed_out = since.elapsed() >= Duration::from_secs(10);
            if !self.translator.has_inflight() || timed_out {
                self.pending_changelog_modal = None;
                self.show_changelog_modal = true;
            } else {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
        }

        self.poll_coop_nearby_rooms(ctx);
        if self.view == ActiveView::P2p {
            if self.tailscale.poll() {
                if let TailscaleState::WaitingForSignIn { ref auth_url } = self.tailscale.snapshot.state {
                    if !auth_url.is_empty() && self.tailscale_opened_url != *auth_url {
                        self.tailscale_opened_url = auth_url.clone();
                        open_url_in_browser(auth_url);
                    }
                }
            }
            if matches!(self.tailscale.snapshot.state, TailscaleState::WaitingForSignIn { .. })
                || self.tailscale.busy
            {
                ctx.request_repaint_after(Duration::from_millis(400));
            }
        }

        self.poll_saved_coop_invites(ctx);
        self.poll_coop_network_events(ctx);
        self.poll_save_migration(ctx);
        self.poll_coop_auto_mods();
        if !self.coop_auto.writing() { self.poll_after_coop(ctx); }
    }

    fn poll_coop_network_events(&mut self, ctx: &egui::Context) {
        if self.p2p_handle.is_some() {
            let events: Vec<P2pEvent> = self
                .p2p_handle
                .as_ref()
                .map(|h| std::iter::from_fn(|| h.rx.try_recv().ok()).collect())
                .unwrap_or_default();
            use crate::coop_hub::CoopHubMessage;
            let mut hub_sends = Vec::<(std::net::SocketAddr, CoopHubMessage)>::new();
            let mut failed = false;
            for ev in events {
                match ev {
                    P2pEvent::EndpointReady { bind_addr, share_code, nat_type, local_game_port, .. } => {
                        self.set_coop_guest_join_port(local_game_port);
                        self.coop_retry_endpoint_ready(nat_type);
                        if copy_fresh_host_room_code(self.p2p_role, &self.p2p_my_code, &share_code) {
                            ctx.copy_text(share_code.clone());
                            self.set_status(i18n::localize_str("房间码已复制。"), false);
                        }
                        self.p2p_my_code = share_code;
                        self.p2p_nat_label = bind_addr.to_string();
                        self.p2p_nat_hard = nat_type == NatType::SymmetricHard;
                        self.p2p_status = if self.p2p_role == Some(P2pRole::Host) {
                            i18n::localize_str("把联机码发给好友。")
                        } else {
                            i18n::localize_str("输入房主发给你的联机码。")
                        }.into_owned();
                    }
                    P2pEvent::Status(s) => self.p2p_status = s,
                    P2pEvent::FriendPaired { peer, display_name, transport, key } => {
                        self.remember_admitted_coop_friend(peer, &display_name, transport, key);
                    }
                    P2pEvent::PeerUpdated(snap) => {
                        let snap = *snap;
                        let addr = snap.peer_addr;
                        self.coop_retry_peer_updated(&snap);
                        if let Some(role) = self.p2p_role {
                            if self.coop_hub.admit_room_peer(role, &snap) {
                                if role == P2pRole::Host {
                                    hub_sends.extend(self.coop_hub.room_snapshot(true).into_iter().map(|msg| (addr, msg)));
                                } else {
                                    hub_sends.push((addr, CoopHubMessage::RequestFullSync));
                                }
                                self.coop_last_panel_broadcast = Instant::now() - Duration::from_secs(10);
                                self.coop_last_broadcast_seq = 0;
                            } else if !snap.can_share_room() {
                                if let Some(msg) = self.coop_hub.leave_room_peer(role, addr) {
                                    hub_sends.extend(self.coop_hub.room_peers().map(|peer| (peer, msg.clone())));
                                }
                            }
                        }
                        if let Some(existing) = self.coop_peers.iter_mut().find(|p| p.peer_addr == addr) {
                            *existing = snap;
                        } else {
                            self.coop_peers.push(snap);
                        }
                        if self.coop_selected_peer.is_none() {
                            self.coop_selected_peer = Some(addr);
                        }
                    }
                    ref ended @ (P2pEvent::PeerDisconnected { peer, ref reason }
                        | P2pEvent::PeerTimedOut { peer, ref reason }) => {
                        let silent = if matches!(ended, P2pEvent::PeerTimedOut { .. }) {
                            self.coop_retry_peer_timeout(peer)
                        } else {
                            self.coop_retry_peer_departed(peer);
                            false
                        };
                        self.co_op_auto_peer_gone(peer);
                        if let Some(role) = self.p2p_role {
                            if let Some(msg) = self.coop_hub.leave_room_peer(role, peer) {
                                hub_sends.extend(self.coop_hub.room_peers().map(|addr| (addr, msg.clone())));
                            }
                        }
                        if !self.coop_hub.room_ready() {
                            self.p2p_connected_hint = None;
                            self.coop_hub_panel.reset_room();
                        }
                        self.coop_peers.retain(|p| p.peer_addr != peer);
                        if self.coop_selected_peer == Some(peer) {
                            let next = self.coop_peers.first();
                            self.coop_selected_peer = next.map(|p| p.peer_addr);
                            self.peer_mods = next.and_then(|p| p.remote_mods.clone());
                        }
                        if self.p2p_incoming_sync_req.as_ref().is_some_and(|(addr, _)| *addr == peer) {
                            self.p2p_incoming_sync_req = None;
                        }
                        if !silent {
                            self.p2p_status = format!("成员 {peer} 已断开：{reason}");
                        }
                    }
                    P2pEvent::Connected { peer, local_join_hint, .. } => {
                        self.coop_retry_connected(peer);
                        play_sfx(Sfx::CoopConnect);
                        self.p2p_status = i18n::localize_str("联机已连接。").into_owned();
                        self.p2p_connected_hint = Some(local_join_hint);
                    }
                    P2pEvent::PeerModsReceived { peer, mods } => {
                        if let Some(snapshot) = self.coop_peers.iter_mut().find(|p| p.peer_addr == peer) {
                            snapshot.remote_mods = Some(mods.clone());
                        }
                        if self.coop_selected_peer.is_none() {
                            self.coop_selected_peer = Some(peer);
                        }
                        if self.coop_selected_peer == Some(peer) {
                            self.peer_mods = Some(mods);
                        }
                    }
                    P2pEvent::AutoModOffers { peer, offers } => self.co_op_auto_offers(peer, offers),
                    P2pEvent::AutoModRequested(request) => self.co_op_auto_requested(request),
                    P2pEvent::AutoModReceived { peer, offer, zip_bytes } => self.co_op_auto_received(peer, offer, zip_bytes),
                    P2pEvent::AutoModFailed { peer, offer } => self.co_op_auto_failed(peer, &offer),
                    P2pEvent::AutoModProgress { peer, percent } => self.co_op_auto_progress(peer, percent),
                    P2pEvent::AutoModDelivered { .. } => {}
                    P2pEvent::AutoModOfferPreparationFailed(_) => {
                        self.set_status(i18n::localize_str("此房间无法自动对齐模组，仍可正常加入。"), true);
                    }
                    P2pEvent::SyncRequestedByPeer { peer, unique_ids } => {
                        self.p2p_incoming_sync_req = Some((peer, unique_ids));
                        self.set_status(i18n::localize_str("有好友请求获取模组，请到联机页面确认。"), false);
                    }
                    P2pEvent::SyncRejectedByPeer(_peer) => {
                        self.p2p_transfer_progress = None;
                        self.set_status(i18n::localize_str("好友没有同意发送模组。"), true);
                    }
                    P2pEvent::ModTransferProgress { peer, mod_name, ratio, sending } => {
                        self.p2p_transfer_progress = Some((peer, mod_name, ratio, sending));
                    }
                    P2pEvent::ModTransferReceived { peer: _, mod_name, zip_bytes } => {
                        self.p2p_transfer_progress = None;
                        if self.coop_auto.writing() {
                            self.set_status(i18n::localize_str("同步结束后，请重新接收模组。"), true);
                            continue;
                        }
                        let tmp_zip = std::env::temp_dir().join(format!(
                            "junimobox_p2p_{}.zip",
                            std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map(|d| d.as_millis())
                                .unwrap_or(0)
                        ));
                        if fs::write(&tmp_zip, &zip_bytes).is_ok() {
                            match crate::mods::install_managed_archive(&tmp_zip, &self.library_dir, None, self.config.keep_old_mod_version, false) {
                                Ok(installed_dir) => {
                                    self.profiles.set_enabled_in_active(&installed_dir, true);
                                    self.reload_mods();
                                    self.set_status(i18n::localize_str("已安装并开启：{mod}").replace("{mod}", &mod_name), false);
                                }
                                Err(e) => self.set_status(i18n::localize_str("无法安装「{mod}」：{error}").replace("{mod}", &mod_name).replace("{error}", &e.to_string()), true),
                            }
                            let _ = fs::remove_file(&tmp_zip);
                        }
                    }
                    P2pEvent::HubPayload { peer, payload } => {
                        if let (Some(role), Ok(msg)) = (self.p2p_role, CoopHubMessage::decode(&payload)) {
                            let routed = self.coop_hub.receive_room_message(role, peer, msg);
                            hub_sends.extend(routed.to_peer.into_iter().map(|msg| (peer, msg)));
                            for msg in routed.to_other_peers {
                                hub_sends.extend(self.coop_hub.room_peers_except(peer).into_iter().map(|addr| (addr, msg.clone())));
                            }
                        }
                    }
                    P2pEvent::Failed(err) => {
                        if !self.coop_retry_worker_failed() {
                            self.p2p_status = format!("✕ {err}");
                        }
                        self.p2p_connected_hint = None;
                        failed = true;
                        break;
                    }
                }
            }
            if !failed {
                if let Some(handle) = &self.p2p_handle {
                    for (peer, msg) in hub_sends {
                        if self.coop_hub.has_room_peer(peer) {
                            if let Ok(bytes) = msg.encode() {
                                handle.send_hub_payload(peer, bytes);
                            }
                        }
                    }
                }
                ctx.request_repaint_after(Duration::from_millis(100));
            }
        }
    }

    fn poll_after_coop(&mut self, ctx: &egui::Context) {
        self.tick_coop_recovery(ctx);

        // Unified Single-Channel Companion Gateway: state telemetry, push receiver, GMCM, screenshots & live commands
        self.companion.poll_if_due(self.smapi_proc.is_some());
        if self.p2p_handle.is_some() && self.coop_hub.room_ready()
            && self.coop_last_panel_broadcast.elapsed() >= Duration::from_secs(5)
        {
            self.coop_last_panel_broadcast = Instant::now();
            self.publish_local_coop_sharing();
        }
        self.companion_watchdog();

        // Synchronize Live Photo config on connect & poll countdown/recording/ready status
        if self.companion.connected {
            if !self.live_photo_config_synced {
                self.sync_live_photo_config_to_companion();
                self.live_photo_config_synced = true;
            }
            let poll_interval = if self.live_photo_status.is_busy() {
                Duration::from_millis(120)
            } else if self.view == ActiveView::LivePhoto {
                Duration::from_millis(500)
            } else if self.config.enable_companion_live_photo {
                Duration::from_millis(1200)
            } else {
                Duration::from_secs(10)
            };
            if self.live_photo_last_poll.elapsed() >= poll_interval {
                self.live_photo_last_poll = Instant::now();
                self.companion.poll_live_photo_status();
            }
        } else {
            self.live_photo_config_synced = false;
            if self.live_photo_status.is_busy() {
                self.live_photo_status.phase = "idle".to_string();
            }
        }

        // Drain background Live Photo fullscreen preview frame loader
        if let Some(rx) = &self.live_photo_fullscreen_frames_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.live_photo_fullscreen_frames_rx = None;
                    match res {
                        Ok((job_id, raw_frames)) => {
                            let mut handles = Vec::with_capacity(raw_frames.len());
                            for (i, (w, h, rgba)) in raw_frames.into_iter().enumerate() {
                                let ci = egui::ColorImage::from_rgba_unmultiplied(
                                    [w as usize, h as usize],
                                    &rgba,
                                );
                                let tex = ctx.load_texture(
                                    format!("lp_live_{job_id}_{i}"),
                                    ci,
                                    egui::TextureOptions::LINEAR,
                                );
                                handles.push(tex);
                            }
                            if let Some(first) = handles.first() {
                                self.live_photo_preview_tex = Some(first.clone());
                            }
                            self.live_photo_fullscreen_frames = handles;
                            self.live_photo_fullscreen_frame_idx = 0;
                            self.live_photo_fullscreen_last_tick = Instant::now();
                            self.live_photo_fullscreen_job_id = job_id;
                        }
                        Err(e) => {
                            self.live_photo_last_msg = format!("预览加载失败：{e}");
                        }
                    }
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.live_photo_fullscreen_frames_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }

        // Drain background Live Photo export result
        if let Some(rx) = &self.live_photo_export_rx {
            match rx.try_recv() {
                Ok(res) => {
                    self.live_photo_export_rx = None;
                    match res {
                        Ok(exported) => {
                            if let Ok(img) = image::open(&exported.preview_path) {
                                let rgba = img.to_rgba8();
                                let sz = [rgba.width() as usize, rgba.height() as usize];
                                let ci = egui::ColorImage::from_rgba_unmultiplied(sz, rgba.as_raw());
                                self.live_photo_preview_tex = Some(ctx.load_texture(
                                    format!("lp_preview_{}", exported.job.job_id),
                                    ci,
                                    egui::TextureOptions::LINEAR,
                                ));
                            }
                            let cnt = exported.outputs.len();
                            // This is a desktop preference, not a game command. Saving an
                            // export (including a PNG fallback) must not pull focus by default.
                            let reveal_path = live_photo_reveal_target(
                                self.config.live_photo_reveal_after_export,
                                &exported.outputs,
                            ).map(Path::to_path_buf);
                            self.live_photo_last_msg = format!(
                                "✓ Live Photo 导出完成，共生成 {cnt} 个文件（{}×{} · {} 帧）",
                                exported.job.width, exported.job.height, exported.job.frame_count
                            );
                            self.set_status(self.live_photo_last_msg.clone(), false);
                            if let Some((token, key_frame_only)) = live_photo_saved_notice(
                                self.config.live_photo_reveal_after_export,
                                &exported,
                            ) {
                                self.companion.send_live_photo_saved(token, key_frame_only);
                            }
                            self.live_photo_last_result = Some(exported);
                            if let Some(path) = reveal_path {
                                Self::open_in_finder(&path);
                            }
                        }
                        Err(e) => {
                            self.live_photo_last_msg = format!("导出失败：{e}");
                            self.set_status(e, true);
                        }
                    }
                    ctx.request_repaint();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.live_photo_export_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let comp_events = self.companion.drain_events();
        for evt in comp_events {
            match evt {
                CompanionEvent::StateUpdated { state, .. } => {
                    if !self.companion.handshake.completed {
                        self.companion.request_handshake();
                    }
                    if state.is_loaded && !state.save_folder.is_empty() {
                        if state.snapshot_seq != self.companion.last_cached_seq {
                            self.companion.last_cached_seq = state.snapshot_seq;
                            let roots = self.config.all_save_roots();
                            let _ = save_cached_state(&companion_cache_dir(), &roots, &state);
                            let rec = CachedCompanionRecord {
                                save_folder: state.save_folder.clone(),
                                save_mtime_secs: 0,
                                cached_at_unix: crate::util::now_unix_secs(),
                                state: (*state).clone(),
                            };
                            if let Some(existing) = self
                                .cached_dashboards
                                .iter_mut()
                                .find(|(r, _)| r.save_folder == state.save_folder)
                            {
                                existing.0 = rec;
                                existing.1 = CacheFreshness::Live;
                            } else {
                                self.cached_dashboards.insert(0, (rec, CacheFreshness::Live));
                            }
                        }
                        if self.live_god_synced_save.as_deref() != Some(state.save_folder.as_str()) {
                            self.suspend_disk_draft();
                            self.pending_backpack_shrink = None;
                            self.sync_god_fields_from_live(&state);
                            self.live_god_synced_save = Some(state.save_folder.clone());
                        }
                        self.live_god_freeze_time = state.time_frozen;
                        let is_zh = i18n::active_lang().is_chinese();
                        let alerts = self.notifications.evaluate(
                            &state,
                            &self.config,
                            &self.gift_guide.catalog,
                            is_zh,
                        );
                        for ev in alerts {
                            let t_lbl = format!("{:02}:{:02}", (state.time_of_day / 100) % 24, state.time_of_day % 100);
                            self.notifications.record_alert(&t_lbl, &ev.title, &ev.body, ev.urgent);
                            if self.config.notify_desktop_enabled {
                                crate::notifications::send_desktop_notification(&ev.title, &ev.body, ev.urgent);
                            }
                            if self.config.notify_ingame_enabled {
                                self.companion
                                    .send_hud_notify(format!("JunimoBox: {} — {}", ev.title, ev.body), ev.urgent);
                            }
                        }
                    } else if self.live_god_synced_save.take().is_some() {
                        self.god_fields = None;
                        self.pending_backpack_shrink = None;
                    }
                    ctx.request_repaint();
                }
                CompanionEvent::Disconnected => {
                    if self.gmcm_connected { self.keybind_map.clear(); }
                    self.gmcm_connected = false;
                    if self.live_god_synced_save.take().is_some() {
                        self.god_fields = None;
                        self.pending_backpack_shrink = None;
                    }
                    self.notifications.reset();
                }
                CompanionEvent::HandshakeDone(hs) => {
                    if hs.is_healthy_for_current() {
                        self.push_console_line(&format!(
                            "[JunimoBox] 伴生 Mod 握手自检通过：v{}（协议 v{} · {}ms · 已确认 {} 项能力）",
                            hs.mod_version,
                            hs.protocol_version,
                            hs.latency_ms,
                            hs.capabilities.len()
                        ));
                    } else {
                        let missing = if hs.missing_capabilities.is_empty() {
                            "版本号不一致".to_string()
                        } else {
                            format!("缺少能力: {}", hs.missing_capabilities.join(", "))
                        };
                        self.push_console_line(&format!(
                            "[JunimoBox] 伴生 Mod 握手自检发现版本不匹配：游戏端 v{}（预期 v{}，{}）。关闭游戏后从 JunimoBOX 启动即可同步。",
                            hs.mod_version, COMPANION_VERSION, missing
                        ));
                    }
                }
                CompanionEvent::GodEditDone(res) => match res {
                    Ok(msg) => self.set_status(msg, false),
                    Err(err) => self.set_status(err, true),
                },
                CompanionEvent::GiveItemDone(res) => match res {
                    Ok(msg) => self.set_status(msg, false),
                    Err(err) => self.set_status(err, true),
                },
                CompanionEvent::GameItemsLoaded(items) => {
                    let mut merged = builtin_stardew_items();
                    let mut seen: HashSet<String> = merged.iter().map(|i| i.qualified_id.clone()).collect();
                    for it in items {
                        if seen.insert(it.qualified_id.clone()) {
                            merged.push(it);
                        }
                    }
                    let cnt = merged.len();
                    self.god_item_catalog = merged;
                    self.set_status(format!("已同步游戏内全部物品目录（共 {cnt} 种，含 Mod 物品）"), false);
                },
                CompanionEvent::CommandDone(res) => match res {
                    Ok(msg) => self.set_status(msg, false),
                    Err(err) => self.set_status(err, true),
                },
                CompanionEvent::StatusSynced { hud_enabled, time_frozen } => {
                    if self.config.companion_ingame_hud != hud_enabled {
                        self.config.companion_ingame_hud = hud_enabled;
                    }
                    self.live_god_freeze_time = time_frozen;
                },
                CompanionEvent::CommandNeedsRepair { command, detail } => {
                    // Auto-recover by syncing the latest bundled JunimoBox.Companion DLL into Mods/
                    self.apply_companion_install_toggle();
                    self.set_status(
                        format!(
                            "指令「{command}」被游戏端返回 400（{detail}）：已自动更新本地伴生 MOD 文件，重启星露谷后即可生效。"
                        ),
                        true,
                    );
                },
                CompanionEvent::ScreenshotDone(res) => match res {
                    Ok(path) => {
                        if self.timelapse_auto_frame_border {
                            match frame_existing_screenshot_to(Path::new(&path), "IN-GAME SHOT", self.config.default_save_dir.as_deref()) {
                                Ok(framed) => self.set_status(format!("已保存带 JunimoBox 边框的纯净截图：{}", framed.display()), false),
                                Err(_) => self.set_status(format!("游戏截图已保存：{path}"), false),
                            }
                        } else {
                            self.set_status(format!("游戏截图已保存：{path}"), false);
                        }
                    }
                    Err(err) => self.set_status(err, true),
                },
                CompanionEvent::LivePhotoStartResult(res) => match res {
                    Ok(()) => {
                        self.live_photo_last_msg = "已通知伴生 MOD，游戏界面与工具棚同步倒计时中…".to_string();
                        self.companion.poll_live_photo_status();
                    }
                    Err(err) => {
                        self.live_photo_last_msg = format!("启动失败：{err}");
                        self.set_status(err, true);
                    }
                },
                CompanionEvent::LivePhotoStatusUpdated(st) => {
                    if let Some(err) = st.error.clone() {
                        if st.phase == "error" && self.live_photo_status.phase != "error" {
                            self.set_status(err, true);
                        }
                    }
                    if st.phase == "ready" {
                        if let Some(job) = st.ready_job.clone() {
                            if !job.job_id.is_empty() && job.job_id != self.live_photo_handled_job_id {
                                self.live_photo_handled_job_id = job.job_id.clone();
                                self.companion.ack_live_photo_job(job.job_id.clone());
                                if self.config.live_photo_auto_save {
                                    self.spawn_live_photo_export(job, None);
                                } else {
                                    self.view = ActiveView::LivePhoto;
                                    self.open_live_photo_fullscreen_review(job);
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                                }
                            }
                        }
                    }
                    self.live_photo_status = st;
                    if self.live_photo_status.is_busy() {
                        ctx.request_repaint();
                    }
                },
                CompanionEvent::GmcmMods(res) => match res {
                    Ok(mods) => {
                        self.gmcm_connected = true;
                        if self.gmcm_selected_mod_id.is_none() {
                            self.gmcm_selected_mod_id = mods.first().map(|m| m.mod_id.clone());
                        }
                        if self.companion.connected && self.companion.handshake.is_healthy_for_current()
                            && self.companion.handshake.supports("gmcm")
                        {
                            self.mod_translations.live_schema(&mods);
                        }
                        self.keybind_map.refresh_live(&self.mods, &mods, self.companion.is_live_save_loaded());
                        self.gmcm_mods = mods;
                    }
                    Err(_) => {
                        if self.gmcm_connected { self.keybind_map.clear(); }
                        self.gmcm_connected = false;
                    }
                },
                CompanionEvent::GmcmWrite { reset, state } => match state {
                    crate::gmcm::WriteState::Unconfirmed => {
                        self.set_status("GMCM 未确认更改，请在游戏内检查设置。", true);
                        self.companion.request_gmcm_mods();
                    }
                    crate::gmcm::WriteState::Applied if reset => {
                        self.set_status("已恢复该 Mod 默认参数", false);
                        self.companion.request_gmcm_mods();
                    }
                    // Old Companion builds can only acknowledge queueing; reconcile on the next poll.
                    _ => {}
                },
                CompanionEvent::TerrainResetResult(res) => {
                    self.terrain_reset_busy = false;
                    match &res {
                        Ok(r) => self.set_status(r.summary.clone(), false),
                        Err(e) => self.set_status(format!("地形清理失败: {e}"), true),
                    }
                    self.terrain_reset_last = Some(res);
                }
                CompanionEvent::TestResult(res) => match res {
                    Ok(msg) => {
                        self.set_status(msg, false);
                        self.companion.force_poll();
                    }
                    Err(err) => {
                        let diag = self.diagnose_companion_now();
                        let mut reason = diag.message();
                        if diag.repairable() {
                            self.raise_companion_alert(&diag);
                            reason.push_str("\n\n首页「诊断提醒」里已经放好了「修复」按钮。");
                        }
                        reason.push_str(&format!("\n\n（连接错误：{err}）"));
                        self.show_important_notice("伴生 Mod 连接检测", reason, true);
                    }
                }
                CompanionEvent::PollUnchanged { .. } => {
                    if self.companion.connected && !self.companion.handshake.completed {
                        self.companion.request_handshake();
                    }
                }
            }
        }
        if (self.companion.connected || self.smapi_proc.is_some() || self.mod_settings_dir.is_some())
            && self.gmcm_last_poll.elapsed() >= Duration::from_secs(3)
        {
            self.gmcm_last_poll = Instant::now();
            self.companion.request_gmcm_mods();
        }

        // Live CPU% & RAM polling while SMAPI is running
        let mut running_pids = Vec::new();
        if let Some(p) = &self.smapi_proc {
            running_pids.push(p.pid());
        }
        if let Some(p2) = &self.smapi_proc_second {
            running_pids.push(p2.pid());
        }
        if let Some(rx) = &self.perf_rx {
            match rx.try_recv() {
                Ok(sample) => {
                    if !running_pids.is_empty() {
                        self.perf_history.push(sample);
                    }
                    self.perf_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.perf_rx = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        } else if !running_pids.is_empty()
            && self.perf_last_poll.elapsed() >= Duration::from_millis(1200)
        {
            self.perf_last_poll = Instant::now();
            self.perf_rx = Some(spawn_perf_sample(running_pids));
        } else if running_pids.is_empty() && !self.perf_history.cpu_points.is_empty() {
            self.perf_history.reset();
        }

        self.poll_mod_translations();
        self.translator.poll();
        ctx.request_repaint_after(Duration::from_millis(450));
    }
}

#[cfg(test)]
mod live_photo_reveal_tests {
    use super::*;

    #[test]
    fn completion_only_reveals_an_output_when_opted_in() {
        for filename in ["JunimoBox-LivePhoto_KeyFrame.png", "JunimoBox-LivePhoto.mp4"] {
            let outputs = [crate::live_photo::LivePhotoOutputFile {
                platform: "PC",
                label: filename.into(),
                path: PathBuf::from(filename),
            }];
            assert_eq!(live_photo_reveal_target(false, &outputs), None);
            assert_eq!(live_photo_reveal_target(true, &outputs), Some(Path::new(filename)));
        }
        assert_eq!(live_photo_reveal_target(true, &[]), None);
    }

    #[test]
    fn completion_notice_is_silent_only_and_labels_png_fallback() {
        use crate::live_photo::{LivePhotoExportResult, LivePhotoOutputFile, LivePhotoReadyJob};
        let mut result = LivePhotoExportResult {
            job: LivePhotoReadyJob::default(),
            preview_path: PathBuf::new(),
            outputs: vec![LivePhotoOutputFile {
                platform: "PNG",
                label: String::new(),
                path: PathBuf::from("KeyFrame.png"),
            }],
            warning: None,
        };
        assert_eq!(live_photo_saved_notice(false, &result), None);
        result.job.completion_token = Some("token".into());
        assert_eq!(live_photo_saved_notice(true, &result), None);
        assert_eq!(live_photo_saved_notice(false, &result), Some(("token", true)));
        result.outputs[0].platform = "Android";
        assert_eq!(live_photo_saved_notice(false, &result), Some(("token", false)));
        result.outputs.clear();
        assert_eq!(live_photo_saved_notice(false, &result), None);
    }
}

#[cfg(test)]
mod update_channel_poll_tests {
    use super::*;

    #[test]
    fn applying_requires_the_exact_active_download_not_just_a_matching_channel() {
        use UpdateChannel::*;
        let release = ReleaseInfo {
            requested_channel: Nightly, channel: Nightly,
            version: "999.0.0-nightly.9".into(), prerelease: true,
            body: String::new(), html_url: String::new(), asset_size: 1,
            asset_url: "https://github.com/unused".into(), asset_name: "unused.zip".into(),
            asset_sha256: None,
        };
        assert!(matches_active_download(Nightly, true, Some(&release), &release));
        assert!(!matches_active_download(Stable, true, Some(&release), &release));
        assert!(!matches_active_download(Nightly, false, Some(&release), &release));
        assert!(!matches_active_download(Nightly, true, None, &release));
        let mut other = release.clone();
        other.asset_url.push_str("-other");
        assert!(!matches_active_download(Nightly, true, Some(&release), &other));
    }

    #[test]
    fn a_new_receiver_drops_old_results_and_detects_interrupted_workers() {
        use UpdateChannel::*;
        let (old, mut rx) = mpsc::channel();
        old.send(UpdateCheckEvent::NoCompatibleRelease { channel: Nightly }).unwrap();
        let (middle, middle_rx) = mpsc::channel();
        drop(std::mem::replace(&mut rx, middle_rx));
        middle.send(UpdateCheckEvent::NoCompatibleRelease { channel: Stable }).unwrap();
        let (fresh, fresh_rx) = mpsc::channel();
        drop(std::mem::replace(&mut rx, fresh_rx));
        assert!(old.send(UpdateCheckEvent::NoCompatibleRelease { channel: Nightly }).is_err());
        assert!(middle.send(UpdateCheckEvent::NoCompatibleRelease { channel: Stable }).is_err());
        let (events, closed) = drain_update_events(&rx);
        assert!(events.is_empty() && !closed);
        fresh.send(UpdateCheckEvent::DownloadProgress { downloaded: 1, total: 10 }).unwrap();
        drop(fresh);
        let (events, closed) = drain_update_events(&rx);
        assert!(closed);
        assert!(matches!(events.as_slice(), [UpdateCheckEvent::DownloadProgress { .. }]));
    }
}

#[cfg(test)]
mod coop_invite_clipboard_tests {
    use super::*;

    #[test]
    fn clipboard_is_written_once_for_a_new_host_code_only() {
        let host = Some(P2pRole::Host);
        let guest = Some(P2pRole::Guest);
        assert!(copy_fresh_host_room_code(host, "", "JBOXLAN:example"));
        assert!(!copy_fresh_host_room_code(host, "JBOXLAN:example", "JBOXLAN:repeat"));
        assert!(!copy_fresh_host_room_code(host, "", ""));
        assert!(!copy_fresh_host_room_code(guest, "", "JBOXLAN:example"));
        assert!(!copy_fresh_host_room_code(None, "", "JBOXLAN:example"));
    }
}
