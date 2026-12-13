//! Extracted view/controller submodule `p2p_view` from `src/app.rs`.

use super::*;

impl JunimoApp {
    pub(super) fn coop_invites(&mut self) -> &mut crate::p2p::CoopInviteService {
        self.coop_invite_service.get_or_insert_with(|| crate::p2p::CoopInviteService::new(
            self.coop_local_peer_id.clone(), self.coop_display_name.clone(),
        ))
    }

    /// Builds local enabled Mod manifest with SHA-256 content hashes for Co-op handshake.
    pub(super) fn build_local_peer_mods(&self) -> Vec<PeerModSummary> {
        self.mods
            .iter()
            .filter(|m| m.enabled && !is_smapi_builtin_mod(m))
            .map(|m| PeerModSummary {
                unique_id: m
                    .unique_ids
                    .first()
                    .cloned()
                    .unwrap_or_else(|| m.dir_name.clone()),
                name: m.name.clone(),
                version: m.version.clone(),
                nexus_id: m.nexus_id,
                content_hash: compute_mod_content_hash(&m.path),
            })
            .collect()
    }

    pub(super) fn clear_coop_room(&mut self) {
        if let Some(handle) = self.p2p_handle.take() {
            handle.stop();
        }
        self.p2p_role = None;
        self.p2p_my_code.clear();
        self.p2p_connected_hint = None;
        self.peer_mods = None;
        self.coop_peers.clear();
        self.coop_selected_peer = None;
        self.p2p_incoming_sync_req = None;
        self.p2p_transfer_progress = None;
        self.coop_hub.reset_room();
        self.local_coop_integrity = None;
        self.coop_hub_panel.reset_room();
        self.coop_last_broadcast_seq = 0;
    }

    pub(super) fn send_coop_update(&self, message: crate::coop_hub::CoopHubMessage) {
        if let (Some(handle), Ok(bytes)) = (&self.p2p_handle, message.encode()) {
            for peer in self.coop_hub.room_peers() {
                handle.send_hub_payload(peer, bytes.clone());
            }
        }
    }

    pub(super) fn launch_coop_role(&mut self, role: P2pRole) {
        if self.p2p_handle.is_some() {
            return;
        }
        if self.coop_transport == CoopTransportMode::Tailscale
            && self.tailscale.snapshot.self_ip.is_none()
        {
            self.set_status("请先点击「Tailscale 登录 (Sign In)」获取 100.x.y.z 组网地址", true);
            return;
        }
        let embedded = if self.coop_transport == CoopTransportMode::Tailscale
            && self.tailscale.snapshot.backend == TailscaleBackend::EmbeddedTsnet
        {
            let Some(pipe) = self.tailscale.game_pipe() else {
                self.set_status("Refresh Tailscale before opening the room.", true);
                return;
            };
            Some(pipe)
        } else {
            None
        };
        let local_mods = self.build_local_peer_mods();
        self.local_peer_mods_cache = Some(local_mods.clone());
        let session_mode = match self.coop_session_mode {
            CoopSessionMode::Duo => CoopSessionMode::Duo,
            CoopSessionMode::Multiplayer { .. } => CoopSessionMode::Multiplayer {
                max_players: self.coop_max_players.clamp(2, 8),
            },
        };
        let smapi_ver = self.paths.smapi_version.clone().unwrap_or_default();
        self.clear_coop_room();
        self.p2p_role = Some(role);
        for (title, category) in std::mem::take(&mut self.pending_coop_preset_tasks) {
            self.coop_hub.task_board.create_task(title, category, None, String::new(), &self.coop_display_name);
        }
        self.p2p_status = match self.coop_transport {
            CoopTransportMode::Lan => "正在初始化局域网直连…".into(),
            CoopTransportMode::StunP2p => "正在探测公网地址与 NAT 类型…".into(),
            CoopTransportMode::Tailscale => "正在初始化 Tailscale 异地组网端点…".into(),
        };
        self.p2p_handle = Some(start_coop_session(CoopStartConfig {
            role,
            transport: self.coop_transport,
            session_mode,
            display_name: self.coop_display_name.clone(),
            room_name: self.coop_room_name.clone(),
            smapi_version: smapi_ver,
            game_version: "1.6".into(),
            tailscale_ip: self.tailscale.snapshot.self_ip,
            embedded,
            encrypt_traffic: self.coop_encrypt_traffic,
            local_mods,
        }));
    }

    pub(super) fn build_local_coop_panel(&self) -> crate::coop_hub::PeerSharedPanel {
        let sharing = &self.coop_hub.store.share_settings;
        let raw_opt = (self.companion.is_live_save_loaded()
            && (sharing.share_player_progress || sharing.share_junimobox_panel))
            .then_some(self.companion.live_state.as_ref()).flatten()
            .filter(|state| state.is_multiplayer);
        let mut progress = crate::coop_hub::PeerProgressSnapshot::default();
        let mut panel_data = crate::coop_hub::SharedJunimoPanelData::default();
        let mut save_name = String::new();
        if let Some(raw) = raw_opt {
            let dash = crate::companion::compute_derived_with_gifts(raw, &self.gift_guide.catalog);
            save_name = raw.farm_name.clone();
            progress.farmer_name = if raw.player_name.is_empty() {
                self.coop_display_name.clone()
            } else {
                raw.player_name.clone()
            };
            progress.location = raw.current_location.clone();
            progress.season_day_label = format!(
                "第{}年 {} 第{}天",
                raw.year.max(1),
                crate::companion::season_to_cn(&raw.season),
                raw.day_of_month.max(1)
            );
            progress.money = raw.money;
            progress.health = raw.health as i32;
            progress.max_health = raw.max_health as i32;
            progress.stamina = raw.stamina as i32;
            progress.max_stamina = raw.max_stamina as i32;
            if let Some(tu) = &raw.tool_being_upgraded {
                progress.tool_upgrading = Some(if tu.display_name.is_empty() {
                    tu.tool_name.clone()
                } else {
                    tu.display_name.clone()
                });
                progress.tool_days_left = tu.days_left.max(0) as u32;
            }
            progress.geodes_in_bag = raw.geodes.total_in_inventory.max(0) as u32;
            progress.active_orders_count = raw.special_orders.len();
            progress.fish_caught_count = raw.fish_caught_ids.len();
            progress.bundles_done = dash.completed_bundles;
            progress.bundles_total = dash.total_bundles;
            for so in &raw.special_orders {
                panel_data
                    .active_special_orders
                    .push(format!("{} (剩{}天)", so.title, so.days_left));
            }
        } else {
            progress.farmer_name = self.coop_display_name.clone();
        }
        crate::coop_hub::PeerSharedPanel {
            peer_id: self.coop_local_peer_id.clone(),
            peer_name: self.coop_display_name.clone(),
            save_name,
            progress: self
                .coop_hub
                .store.share_settings
                .share_player_progress
                .then_some(progress),
            panel: self
                .coop_hub
                .store.share_settings
                .share_junimobox_panel
                .then_some(panel_data),
            updated_at_ms: crate::coop_hub::now_ms(),
        }
    }

    pub(super) fn refresh_local_coop_integrity(&mut self) {
        if self.local_peer_mods_cache.is_none() {
            self.local_peer_mods_cache = Some(self.build_local_peer_mods());
        }
        let mut enabled_mods: Vec<_> = self.local_peer_mods_cache.iter().flatten()
            .map(|m| (m.unique_id.clone(), m.name.clone(), m.content_hash.clone()))
            .collect();
        enabled_mods.sort_by_key(|item| item.0.to_ascii_lowercase());

        let mut hasher = crate::coop_crypto::Sha256::new();
        for (uid, _, h) in &enabled_mods {
            hasher.update(uid.to_ascii_lowercase().as_bytes());
            hasher.update(b":");
            hasher.update(h.as_bytes());
            hasher.update(b"
");
        }
        let digest = hasher.finalize();
        let mod_hash: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();

        let mods_list: Vec<(String, String)> = enabled_mods
            .into_iter()
            .map(|(uid, name, _)| (uid, name))
            .collect();
        let (god_used, god_cnt, god_last) = self
            .companion
            .live_state
            .as_ref()
            .filter(|state| self.companion.is_live_save_loaded() && state.is_multiplayer)
            .map(|r| {
                (
                    r.god_mode_audit.used,
                    r.god_mode_audit.action_count,
                    if r.god_mode_audit.last_action.is_empty() {
                        None
                    } else {
                        Some(r.god_mode_audit.last_action.clone())
                    },
                )
            })
            .unwrap_or((false, 0, None));
        let report = crate::coop_hub::audit_installed_mods(
            &mods_list,
            god_used,
            god_cnt.max(0) as u32,
            god_last,
            mod_hash,
            self.coop_local_peer_id.clone(),
            self.coop_display_name.clone(),
        );
        self.local_coop_integrity = Some(report);
    }

    pub(super) fn dispatch_coop_hub_actions(&mut self, actions: Vec<coop_hub_panel::CoopHubUiAction>) {
        use coop_hub_panel::CoopHubUiAction;
        for act in actions {
            match act {
                CoopHubUiAction::BroadcastMessage(msg) => {
                    self.send_coop_update(msg);
                }
                CoopHubUiAction::SendInvite { target_endpoint, request } => {
                    let pkt = request.to_packet(&self.coop_local_peer_id, crate::p2p::CoopInvitePacketKind::Invite);
                    match self.coop_invites().send_invite_packet(&target_endpoint, &pkt) {
                        Ok(()) => self.set_status(format!("✓ 已向 {} 发送联机请求", target_endpoint), false),
                        Err(e) => self.set_status(format!("发送联机请求失败：{e}"), true),
                    }
                }
                CoopHubUiAction::AcceptInvite(req) => {
                    let pkt = req.to_packet(&self.coop_local_peer_id, crate::p2p::CoopInvitePacketKind::Accept);
                    let _ = self.coop_invites().send_invite_packet(&req.from_endpoint, &pkt);
                    if !req.join_token.is_empty() {
                        self.p2p_peer_input = req.join_token.clone();
                    }
                    self.coop_room_name = req.room_name.clone();
                    self.coop_transport = match req.transport_mode.as_str() {
                        "tailscale" => CoopTransportMode::Tailscale,
                        "p2p" => CoopTransportMode::StunP2p,
                        _ => CoopTransportMode::Lan,
                    };
                    self.pending_coop_preset_tasks.clear();
                    self.set_status(format!("✓ 已接受 {} 的联机请求，已自动填入房间信息", req.from_peer_name), false);
                }
                CoopHubUiAction::DeclineInvite(req_id) => {
                    if let Some(req) = self.coop_hub.incoming_invites.iter().find(|r| r.request_id == req_id).cloned() {
                        let pkt = req.to_packet(&self.coop_local_peer_id, crate::p2p::CoopInvitePacketKind::Decline);
                        let _ = self.coop_invites().send_invite_packet(&req.from_endpoint, &pkt);
                    }
                    self.set_status("已婉拒该联机请求", false);
                }
                CoopHubUiAction::LaunchPreset(preset) => {
                    self.coop_room_name = preset.room_name.clone();
                    self.coop_transport = match preset.transport_mode.as_str() {
                        "tailscale" => CoopTransportMode::Tailscale,
                        "p2p" => CoopTransportMode::StunP2p,
                        _ => CoopTransportMode::Lan,
                    };
                    self.coop_session_mode = if preset.session_mode == "multiplayer" {
                        CoopSessionMode::Multiplayer { max_players: self.coop_max_players.clamp(2, 8) }
                    } else {
                        CoopSessionMode::Duo
                    };
                    if !preset.target_address.is_empty() {
                        self.p2p_peer_input = preset.target_address.clone();
                    }
                    self.coop_hub.store.share_settings.share_junimobox_panel = preset.auto_share_panel;
                    self.pending_coop_preset_tasks = preset.default_tasks.clone();
                    self.set_status(format!("✓ 已载入固定联机档案「{}」", preset.name), false);
                }
                CoopHubUiAction::PingLanPeers => {
                    self.coop_invites().ping_lan();
                    self.set_status("已向局域网发送在线 JunimoBOX 探测", false);
                }
                CoopHubUiAction::PingPeerEndpoint(ep) => {
                    let _ = self.coop_invites().ping_endpoint(&ep);
                }
                CoopHubUiAction::SaveStore => {
                    let _ = self.coop_hub.save_store();
                }
                CoopHubUiAction::RefreshLocalAudit => {
                    self.local_peer_mods_cache = None;
                    self.refresh_local_coop_integrity();
                    if self.coop_hub.store.share_settings.share_mod_integrity {
                        if let Some(report) = self.local_coop_integrity.clone() {
                            self.send_coop_update(crate::coop_hub::CoopHubMessage::IntegrityReport(report));
                        }
                    }
                }
                CoopHubUiAction::BroadcastLocalPanelNow => {
                    let panel = self.build_local_coop_panel();
                    self.send_coop_update(crate::coop_hub::CoopHubMessage::PeerPanelUpdate(panel));
                    if self.coop_hub.store.share_settings.share_mod_integrity {
                        self.coop_last_broadcast_seq = 0;
                    } else {
                        self.send_coop_update(crate::coop_hub::CoopHubMessage::IntegrityHidden);
                    }
                }
            }
        }
    }

    fn render_coop_tools_inline(&mut self, ui: &mut egui::Ui, connected: bool) {
        if connected && self.local_coop_integrity.is_none()
            && self.coop_hub_panel.is_audit_tab()
        {
            self.refresh_local_coop_integrity();
        }
        let local_panel = connected.then(|| self.build_local_coop_panel());
        let peer_names = self.coop_hub.room_member_names();
            let transport_str = match self.coop_transport {
                CoopTransportMode::Lan => "lan",
                CoopTransportMode::StunP2p => "p2p",
                CoopTransportMode::Tailscale => "tailscale",
            };
            let current_save = self
                .companion
                .live_state
                .as_ref()
                .map(|r| r.farm_name.clone())
                .unwrap_or_default();
            let mod_hash = self
                .local_coop_integrity
                .as_ref()
                .map(|r| r.mod_pack_hash.clone())
                .unwrap_or_default();
            let actions = {
                let render_ctx = coop_hub_panel::CoopHubRenderCtx {
                    local_peer_id: &self.coop_local_peer_id,
                    local_peer_name: &self.coop_display_name,
                    current_room_name: &self.coop_room_name,
                    current_save_name: &current_save,
                    current_transport_mode: transport_str,
                    current_join_token: &self.p2p_my_code,
                    local_mod_pack_hash: &mod_hash,
                    is_tunnel_connected: connected,
                    connected_peer_names: &peer_names,
                    local_panel: local_panel.as_ref(),
                    local_integrity: self.local_coop_integrity.as_ref(),
                };
                if connected {
                    coop_hub_panel::render_coop_hub_panel(
                        ui, &mut self.coop_hub_panel, &mut self.coop_hub, &render_ctx,
                    )
                } else {
                    coop_hub_panel::render_coop_setup(
                        ui, &mut self.coop_hub_panel, &mut self.coop_hub, &render_ctx,
                    )
                }
            };
        self.dispatch_coop_hub_actions(actions);
    }

    pub(super) fn render_p2p_view(&mut self, ui: &mut egui::Ui) {
        self.render_view_first_time_guide(ui, "p2p", self.p2p_connected_hint.is_some());
        page_header_banner(
            ui,
            PixelIcon::Coop,
            "联机",
            "局域网 / P2P 打洞 / Tailscale 异地组网 · 双人与多人联机 · 版本/加密/Mod 四重握手",
            |_| {},
        );

        egui::ScrollArea::vertical().show(ui, |ui| {
            let full_w = ui.available_width().max(480.0);
            let gap = 8.0;

            if self.p2p_role.is_none() {
                self.render_coop_tools_inline(ui, false);
                ui.add_space(gap);
            }

            // Row 1: 3-column flush Metro tiles for Connection Transport Mode
            if self.p2p_role.is_none() {
                let third = (full_w - gap * 2.0) / 3.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for (mode, title, desc) in [
                        (CoopTransportMode::Lan, "局域网直连", "同 Wi-Fi 自动发现房间，零延迟直连"),
                        (CoopTransportMode::StunP2p, "P2P 打洞直连", "免服务器 STUN 穿透，适合圆锥型 NAT"),
                        (CoopTransportMode::Tailscale, "Tailscale 异地组网", "一键登录组网，稳定穿透对称 NAT"),
                    ] {
                        let active = self.coop_transport == mode;
                        let bg = if active { JUNIMO_SOFT } else { CREAM_CARD };
                        let border = if active { JUNIMO_GREEN } else { WOOD_BORDER };
                        let tile_min = ui.cursor().min;
                        metro_tile(ui, third, 82.0, bg, Some(border), |ui| {
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, title, 15.0, INK_PRIMARY);
                                if active {
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        pixel_badge(ui, "已选", JUNIMO_GREEN, Color32::WHITE);
                                    });
                                }
                            });
                            ui.add_space(4.0);
                            ui.label(RichText::new(i18n::localize_str(desc).as_ref()).size(12.0).color(INK_MUTED));
                        });
                        let resp = ui
                            .interact(
                                egui::Rect::from_min_size(tile_min, Vec2::new(third, 82.0)),
                                egui::Id::new(("coop_mode_tile", title)),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.coop_transport = mode;
                            if mode == CoopTransportMode::Tailscale {
                                self.tailscale.refresh_status();
                            }
                        }
                    }
                });
                ui.add_space(gap);

                // Row 2: Session scale (Duo vs Multiplayer) + Identity + Encryption option
                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_bold_label(ui, "联机人数：", 13.5, INK_PRIMARY);
                        let is_duo = matches!(self.coop_session_mode, CoopSessionMode::Duo);
                        if pixel_chip_button(
                            ui,
                            "双人联机 (1v1)",
                            if is_duo { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                        )
                        .clicked()
                        {
                            self.coop_session_mode = CoopSessionMode::Duo;
                        }
                        if pixel_chip_button(
                            ui,
                            &if !i18n::active_lang().is_chinese() {
                                format!("Multiplayer (Up to {})", self.coop_max_players)
                            } else {
                                format!("多人联机 (最多 {} 人)", self.coop_max_players)
                            },
                            if !is_duo { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                        )
                        .clicked()
                        {
                            self.coop_session_mode = CoopSessionMode::Multiplayer {
                                max_players: self.coop_max_players,
                            };
                        }
                        if !is_duo {
                            for n in [3u8, 4, 6, 8] {
                                if pixel_chip_button(
                                    ui,
                                    &format!("{n}人"),
                                    if self.coop_max_players == n {
                                        PixelBtnStyle::Gold
                                    } else {
                                        PixelBtnStyle::Parchment
                                    },
                                )
                                .clicked()
                                {
                                    self.coop_max_players = n;
                                    self.coop_session_mode = CoopSessionMode::Multiplayer { max_players: n };
                                }
                            }
                        }
                        ui.add_space(8.0);
                        pixel_checkbox(ui, &mut self.coop_encrypt_traffic, "端到端加密 (X25519 + ChaCha20-Poly1305)");
                    });
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(i18n::localize_str("我的昵称：").as_ref()).size(12.5).color(INK_MUTED));
                        ui.add_sized(
                            Vec2::new(150.0, 26.0),
                            egui::TextEdit::singleline(&mut self.coop_display_name).hint_text(i18n::localize_str("农场主").as_ref()),
                        );
                        ui.add_space(8.0);
                        ui.label(RichText::new(i18n::localize_str("房间名（房主可见）：").as_ref()).size(12.5).color(INK_MUTED));
                        ui.add_sized(
                            Vec2::new(190.0, 26.0),
                            egui::TextEdit::singleline(&mut self.coop_room_name).hint_text(i18n::localize_str("默认使用昵称命名").as_ref()),
                        );
                    });
                });
                ui.add_space(gap);
            }

            // Tailscale Integration Card (Sign In, status, online peers)
            if self.coop_transport == CoopTransportMode::Tailscale {
                let ts_snap = self.tailscale.snapshot.clone();
                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_bold_label(ui, "Tailscale 异地组网", 15.0, INK_PRIMARY);
                        pixel_badge(
                            ui,
                            ts_snap.backend.label(),
                            if ts_snap.backend == TailscaleBackend::NotFound { BERRY_SOFT } else { HONEY_SOFT },
                            if ts_snap.backend == TailscaleBackend::NotFound { BERRY_WARN } else { WOOD_DARK },
                        );
                        match &ts_snap.state {
                            TailscaleState::Running => {
                                let ip_txt = ts_snap
                                    .self_ip
                                    .map(|ip| format!("已在线 · {ip}"))
                                    .unwrap_or_else(|| "已在线".into());
                                pixel_badge(ui, &ip_txt, JUNIMO_SOFT, JUNIMO_LO);
                            }
                            TailscaleState::WaitingForSignIn { .. } => {
                                pixel_badge(ui, "等待浏览器授权…", HONEY_SOFT, WOOD_DARK);
                            }
                            TailscaleState::LoggedOut => {
                                pixel_badge(ui, "未登录", BERRY_SOFT, BERRY_LO);
                            }
                            TailscaleState::NotInstalled => {
                                pixel_badge(ui, "需安装或打包内嵌 tsnet", BERRY_SOFT, BERRY_LO);
                            }
                            TailscaleState::Error(e) => {
                                pixel_badge(ui, e, BERRY_SOFT, BERRY_LO);
                            }
                            TailscaleState::Unknown => {
                                pixel_badge(ui, "检测中…", PARCHMENT_DIM, INK_MUTED);
                            }
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ts_snap.state == TailscaleState::Running {
                                if pixel_chip_button(ui, "退出登录", PixelBtnStyle::Red).clicked() {
                                    self.tailscale.logout();
                                }
                            } else if ts_snap.backend != TailscaleBackend::NotFound {
                                if pixel_button(ui, "Tailscale 登录 (Sign In)", PixelBtnStyle::Green).clicked() {
                                    self.tailscale_opened_url.clear();
                                    self.tailscale.start_sign_in();
                                }
                            } else if pixel_chip_button(ui, "下载 Tailscale", PixelBtnStyle::Gold).clicked() {
                                open_url_in_browser("https://tailscale.com/download");
                            }
                            if pixel_chip_button(ui, "刷新", PixelBtnStyle::Parchment).clicked() {
                                self.tailscale.redetect();
                            }
                        });
                    });

                    if let TailscaleState::WaitingForSignIn { ref auth_url } = ts_snap.state {
                        ui.add_space(6.0);
                        stardew_card(ui, HONEY_SOFT, JUNIMO_GREEN, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(i18n::localize_str("请在浏览器完成 Tailscale Sign In 授权：").as_ref()).size(12.5).color(INK_PRIMARY));
                                if pixel_chip_button(ui, "打开登录页", PixelBtnStyle::Green).clicked() {
                                    open_url_in_browser(auth_url);
                                }
                                if pixel_chip_button(ui, "复制链接", PixelBtnStyle::Gold).clicked() {
                                    ui.ctx().copy_text(auth_url.clone());
                                    self.set_status("已复制 Tailscale 登录链接", false);
                                }
                            });
                            ui.label(RichText::new(auth_url).size(11.5).color(INK_MUTED));
                        });
                    } else if ts_snap.backend == TailscaleBackend::NotFound {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(i18n::localize_str("未检测到系统 Tailscale 或内嵌 junimobox-tsnet 组件。安装 Tailscale 客户端或使用 tsnet_helper 编译内嵌组件后点击「刷新」即可一键 Sign In 组网。").as_ref())
                                .size(12.0)
                                .color(INK_MUTED),
                        );
                    } else if !ts_snap.peers.is_empty() {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(format!(
                                "Tailnet 设备（{} 台，在线 {} 台）：",
                                ts_snap.peers.len(),
                                ts_snap.peers.iter().filter(|p| p.online).count()
                            ))
                            .size(12.0)
                            .color(INK_MUTED),
                        );
                        ui.horizontal_wrapped(|ui| {
                            for peer in ts_snap.peers.iter().take(8) {
                                let lbl = format!(
                                    "{} {} ({})",
                                    if peer.online { "●" } else { "○" },
                                    peer.hostname,
                                    peer.ipv4
                                );
                                if pixel_chip_button(
                                    ui,
                                    &lbl,
                                    if peer.online { PixelBtnStyle::Parchment } else { PixelBtnStyle::Gold },
                                )
                                .clicked()
                                {
                                    self.p2p_peer_input = format!("{}:", peer.ipv4);
                                    self.set_status(format!("已填入 {} 的 Tailscale IP，补全对方端口或粘贴完整 JBOXTS 联机码", peer.hostname), false);
                                }
                            }
                        });
                    }
                });
                ui.add_space(gap);
            }

            // Role Selection (Host / Guest)
            if self.p2p_role.is_none() {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    let half = (full_w - gap) * 0.5;
                    let host_sub = match self.coop_transport {
                        CoopTransportMode::Lan => "自动广播局域网房间，好友一键发现加入",
                        CoopTransportMode::Tailscale => "生成 Tailscale 联机码，支持双人/多人加密接入",
                        CoopTransportMode::StunP2p => "生成 STUN 打洞联机码发给好友",
                    };
                    let guest_sub = match self.coop_transport {
                        CoopTransportMode::Lan => "自动搜索附近局域网房间或输入房主码",
                        CoopTransportMode::Tailscale => "填入房主 Tailscale 联机码自动握手直连",
                        CoopTransportMode::StunP2p => "填入房主 JunimoBox 联机码开始打洞",
                    };
                    for (role, title, sub) in [
                        (P2pRole::Host, "我要建房（房主）", host_sub),
                        (P2pRole::Guest, "我要加入（好友）", guest_sub),
                    ] {
                        let tile_min = ui.cursor().min;
                        metro_tile(ui, half, 140.0, CREAM_CARD, Some(WOOD_BORDER), |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add_space(10.0);
                                draw_pixel_icon(ui, PixelIcon::Coop, 3.4);
                                ui.add_space(6.0);
                                pixel_bold_label(ui, title, 17.5, INK_PRIMARY);
                                ui.add_space(4.0);
                                ui.label(RichText::new(i18n::localize_str(sub).as_ref()).size(12.5).color(INK_MUTED));
                            });
                        });
                        let resp = ui
                            .interact(
                                egui::Rect::from_min_size(tile_min, Vec2::new(half, 140.0)),
                                egui::Id::new(("p2p_role_card", title)),
                                egui::Sense::click(),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand);
                        if resp.clicked() {
                            self.launch_coop_role(role);
                        }
                    }
                });

                // Nearby LAN Rooms preview even before clicking Guest
                if self.coop_transport == CoopTransportMode::Lan {
                    let rooms = self.coop_lan_scanner.active_rooms();
                    if !rooms.is_empty() {
                        ui.add_space(gap);
                        stardew_panel(ui, |ui| {
                            pixel_bold_label(ui, &format!("附近局域网房间（{}）", rooms.len()), 15.0, INK_PRIMARY);
                            ui.add_space(6.0);
                            for rm in rooms {
                                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                    ui.horizontal(|ui| {
                                        pixel_bold_label(ui, &rm.room_name, 14.0, INK_PRIMARY);
                                        pixel_badge(
                                            ui,
                                            &format!("{}/{} 人", rm.player_count, rm.max_players),
                                            JUNIMO_SOFT,
                                            JUNIMO_GREEN,
                                        );
                                        pixel_badge(
                                            ui,
                                            &format!("{} Mod · v{}", rm.mod_count, rm.app_version),
                                            HONEY_SOFT,
                                            WOOD_DARK,
                                        );
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if pixel_button(ui, "一键加入", PixelBtnStyle::Green).clicked() {
                                                self.launch_coop_role(P2pRole::Guest);
                                                if let Some(h) = &self.p2p_handle {
                                                    h.add_peer(rm.host_addr);
                                                }
                                            }
                                        });
                                    });
                                });
                                ui.add_space(4.0);
                            }
                        });
                    }
                }
                return;
            }

            // Active Session Panel
            stardew_panel(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let role_txt = if self.p2p_role == Some(P2pRole::Host) { "房主模式" } else { "好友模式" };
                    pixel_bold_label(ui, role_txt, 17.0, INK_PRIMARY);
                    pixel_badge(ui, self.coop_transport.label(), HONEY_SOFT, WOOD_DARK);
                    pixel_badge(ui, &self.coop_session_mode.label(), CREAM_CARD, INK_PRIMARY);
                    if !self.p2p_nat_label.is_empty() {
                        pixel_badge(
                            ui,
                            &self.p2p_nat_label,
                            if self.p2p_nat_hard { BERRY_SOFT } else { JUNIMO_SOFT },
                            if self.p2p_nat_hard { BERRY_WARN } else { JUNIMO_GREEN },
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pixel_chip_button(ui, "断开并返回", PixelBtnStyle::Red).clicked() {
                            self.clear_coop_room();
                            self.p2p_peer_input.clear();
                        }
                    });
                });

                ui.add_space(10.0);

                if !self.p2p_my_code.is_empty() {
                    ui.horizontal(|ui| {
                        ui.label(i18n::localize_str("1. 我的联机码:").as_ref());
                        let mut code_ro: &str = &self.p2p_my_code;
                        ui.add_sized(Vec2::new(280.0, 28.0), egui::TextEdit::singleline(&mut code_ro));
                        if pixel_button(ui, "复制联机码", PixelBtnStyle::Gold).clicked() {
                            ui.ctx().copy_text(self.p2p_my_code.clone());
                            self.set_status("已复制 JunimoBox 联机码", false);
                        }
                    });
                    ui.add_space(8.0);
                    let need_peer_input = self.p2p_role == Some(P2pRole::Guest)
                        || self.coop_transport == CoopTransportMode::StunP2p;
                    if need_peer_input {
                        ui.horizontal(|ui| {
                            let lbl = if self.p2p_role == Some(P2pRole::Host) {
                                "2. 添加好友码:"
                            } else {
                                "2. 填入房主码:"
                            };
                            ui.label(lbl);
                            ui.add_sized(
                                Vec2::new(280.0, 28.0),
                                egui::TextEdit::singleline(&mut self.p2p_peer_input)
                                    .hint_text(i18n::localize_str("粘贴 JBOX 联机码或 IP:端口…").as_ref()),
                            );
                            let btn_lbl = if self.p2p_role == Some(P2pRole::Host) {
                                "添加并握手"
                            } else {
                                "连接并握手"
                            };
                            if pixel_button(ui, btn_lbl, PixelBtnStyle::Green).clicked() {
                                if let Some(addr) = decode_peer_code(&self.p2p_peer_input) {
                                    if let Some(h) = &self.p2p_handle {
                                        h.add_peer(addr);
                                    }
                                    self.p2p_peer_input.clear();
                                } else {
                                    self.set_status("联机码或 IP:端口 格式无效", true);
                                }
                            }
                        });
                    }
                }

                // LAN Guest room discovery inside active session
                if self.p2p_role == Some(P2pRole::Guest) && self.coop_transport == CoopTransportMode::Lan {
                    let rooms = self.coop_lan_scanner.active_rooms();
                    if !rooms.is_empty() {
                        ui.add_space(8.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(i18n::localize_str("发现局域网房间：").as_ref()).size(12.5).color(INK_MUTED));
                            for rm in rooms {
                                if pixel_chip_button(
                                    ui,
                                    &format!("{} ({}/{})", rm.room_name, rm.player_count, rm.max_players),
                                    PixelBtnStyle::Green,
                                )
                                .clicked()
                                {
                                    if let Some(h) = &self.p2p_handle {
                                        h.add_peer(rm.host_addr);
                                    }
                                }
                            }
                        });
                    }
                }

                ui.add_space(10.0);
                stardew_card(
                    ui,
                    if self.p2p_connected_hint.is_some() { JUNIMO_SOFT } else { WARM_SURFACE },
                    WOOD_BORDER,
                    |ui| {
                        pixel_bold_label(ui, &self.p2p_status, 14.0, INK_PRIMARY);
                        if let Some(hint) = &self.p2p_connected_hint {
                            ui.label(hint);
                        }
                    },
                );
            });

            if self.coop_hub.room_ready() {
                ui.add_space(gap);
                self.render_coop_tools_inline(ui, true);
            } else if self.p2p_role.is_some() {
                ui.add_space(gap);
                stardew_panel(ui, |ui| {
                    ui.label(i18n::localize_str("队友通过加密握手后，房间协作会在这里自动显示。").as_ref());
                });
            }

            // Handshake & Multi-Peer Roster Panel (Version / Crypto / Mods / Admission)
            if !self.coop_peers.is_empty() {
                ui.add_space(gap);
                let peers_snapshot = self.coop_peers.clone();
                let is_host = self.p2p_role == Some(P2pRole::Host);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        pixel_bold_label(
                            ui,
                            &format!("联机握手与成员确认（{} 位）", peers_snapshot.len()),
                            16.0,
                            INK_PRIMARY,
                        );
                    });
                    ui.add_space(8.0);
                    for peer in peers_snapshot {
                        let card_bg = if peer.admitted {
                            JUNIMO_SOFT
                        } else if peer.version_check.status == CheckStatus::Fail
                            || peer.crypto_check.status == CheckStatus::Fail
                        {
                            BERRY_SOFT
                        } else {
                            CREAM_CARD
                        };
                        stardew_card(ui, card_bg, WOOD_BORDER, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                pixel_bold_label(
                                    ui,
                                    &format!("{} ({})", peer.display_name, peer.platform),
                                    14.5,
                                    INK_PRIMARY,
                                );
                                pixel_badge(
                                    ui,
                                    &format!("{} · {} ms", peer.peer_addr, peer.rtt_ms),
                                    CREAM_CARD,
                                    INK_MUTED,
                                );
                                if peer.admitted {
                                    pixel_badge(ui, "✓ 已放行联机", JUNIMO_GREEN, Color32::WHITE);
                                } else {
                                    pixel_badge(ui, "等待握手/准入", HONEY_SOFT, WOOD_DARK);
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if is_host {
                                        if pixel_chip_button(ui, "踢出", PixelBtnStyle::Red).clicked() {
                                            if let Some(h) = &self.p2p_handle {
                                                h.kick_peer(peer.peer_addr, "房主移出了该成员");
                                            }
                                        }
                                        if !peer.admitted
                                            && peer.version_check.status != CheckStatus::Fail
                                            && peer.crypto_check.status == CheckStatus::Pass
                                            && pixel_chip_button(ui, "放行加入", PixelBtnStyle::Green).clicked() {
                                                if let Some(h) = &self.p2p_handle {
                                                    h.approve_peer(peer.peer_addr);
                                                }
                                            }
                                    }
                                    if peer.remote_mods.is_some() {
                                        let selected = self.coop_selected_peer == Some(peer.peer_addr);
                                        if pixel_chip_button(
                                            ui,
                                            if selected { "正在查看 Mod" } else { "查看 Mod 差异" },
                                            if selected { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                                        )
                                        .clicked()
                                        {
                                            self.coop_selected_peer = Some(peer.peer_addr);
                                            self.peer_mods = peer.remote_mods.clone();
                                        }
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                for (prefix, item) in [
                                    ("① 版本", &peer.version_check),
                                    ("② 加密", &peer.crypto_check),
                                    ("③ Mod", &peer.mods_check),
                                ] {
                                    let (bg, fg, icon) = match item.status {
                                        CheckStatus::Pass => (JUNIMO_SOFT, JUNIMO_GREEN, "✓"),
                                        CheckStatus::Warn => (HONEY_SOFT, WOOD_DARK, "⚠"),
                                        CheckStatus::Fail => (BERRY_SOFT, BERRY_WARN, "✕"),
                                        CheckStatus::Pending => (PARCHMENT_DIM, INK_MUTED, "…"),
                                    };
                                    pixel_badge(ui, &format!("{prefix} {icon} {}", item.summary), bg, fg);
                                }
                            });
                            if let Some(ref rej) = peer.rejected_reason {
                                ui.add_space(4.0);
                                ui.label(RichText::new(format!("拒绝原因：{rej}")).size(12.0).color(BERRY_WARN));
                            }
                        });
                        ui.add_space(6.0);
                    }
                });
            }

            // Host Mutual-Consent Banner for Incoming Encrypted Mod Transfer Request
            if let Some((req_peer, req_ids)) = self.p2p_incoming_sync_req.clone() {
                ui.add_space(10.0);
                stardew_card(ui, HONEY_SOFT, JUNIMO_GREEN, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_badge(ui, "加密直连同步请求", JUNIMO_GREEN, Color32::WHITE);
                        pixel_bold_label(
                            ui,
                            &format!("成员 {req_peer} 请求通过加密通道获取 {} 个缺失 Mod，是否同意发送？", req_ids.len()),
                            14.0,
                            INK_PRIMARY,
                        );
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if pixel_button(ui, "同意并加密发送", PixelBtnStyle::Green).clicked() {
                            let mut to_send = Vec::new();
                            for uid in &req_ids {
                                if let Some(m) = self.mods.iter().find(|m| {
                                    m.unique_ids.iter().any(|u| u.eq_ignore_ascii_case(uid))
                                        || m.name.eq_ignore_ascii_case(uid)
                                }) {
                                    to_send.push((m.name.clone(), m.path.clone()));
                                }
                            }
                            if let Some(h) = &self.p2p_handle {
                                h.approve_mod_sync(req_peer, to_send);
                            }
                            self.p2p_incoming_sync_req = None;
                        }
                        if pixel_button(ui, "拒绝", PixelBtnStyle::Red).clicked() {
                            if let Some(h) = &self.p2p_handle {
                                h.reject_mod_sync(req_peer);
                            }
                            self.p2p_incoming_sync_req = None;
                        }
                    });
                });
            }

            if let Some((_peer, ref mname, ratio, sending)) = self.p2p_transfer_progress.clone() {
                ui.add_space(8.0);
                let dir_txt = if sending { "加密直连发送中" } else { "加密直连接收中" };
                pixel_progress_bar(ui, ratio, &format!("{dir_txt}：{mname} ({:.0}%)", ratio * 100.0), JUNIMO_GREEN);
            }

            // Clean-room JunimoBox-to-JunimoBox Mod Consistency & Content-Hash Checker
            if let Some(remote_mods) = self.peer_mods.clone() {
                ui.add_space(12.0);
                if self.local_peer_mods_cache.is_none() {
                    self.local_peer_mods_cache = Some(self.build_local_peer_mods());
                }
                let local_mods = self.local_peer_mods_cache.clone().unwrap_or_default();
                let diff = compute_mod_diff(&local_mods, &remote_mods);
                let target_peer = self
                    .coop_selected_peer
                    .or_else(|| self.coop_peers.first().map(|p| p.peer_addr));

                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Chest, 2.2);
                        pixel_bold_label(ui, "双方 Mod 内容与一致性校验", 16.0, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if diff.is_identical() {
                                pixel_badge(ui, &format!("✓ 完全一致 ({} 个)", local_mods.len()), JUNIMO_SOFT, JUNIMO_LO);
                            } else {
                                if pixel_chip_button(ui, "一键对齐本地开关", PixelBtnStyle::Gold).clicked() {
                                    self.align_local_profile_to_remote(&remote_mods);
                                }
                                if !diff.missing_locally.is_empty() {
                                    if let Some(tp) = target_peer {
                                        if pixel_chip_button(
                                            ui,
                                            &format!("加密直连拉取缺失 ({})", diff.missing_locally.len()),
                                            PixelBtnStyle::Green,
                                        )
                                        .clicked()
                                        {
                                            let req_ids: Vec<String> = diff
                                                .missing_locally
                                                .iter()
                                                .map(|m| m.unique_id.clone())
                                                .collect();
                                            if let Some(h) = &self.p2p_handle {
                                                h.request_mod_sync(tp, req_ids);
                                            }
                                        }
                                    }
                                }
                                pixel_badge(
                                    ui,
                                    &format!(
                                        "缺 {} · 多 {} · 版本差 {} · 内容差 {}",
                                        diff.missing_locally.len(),
                                        diff.extra_locally.len(),
                                        diff.version_mismatch.len(),
                                        diff.content_mismatch.len()
                                    ),
                                    BERRY_SOFT,
                                    BERRY_WARN,
                                );
                            }
                        });
                    });

                    ui.add_space(8.0);
                    if diff.is_identical() {
                        ui.label(
                            RichText::new(i18n::localize_str("双方已启用的 Mod 清单、版本与内容哈希完全一致，可以直接进游戏联机。").as_ref())
                                .size(13.0)
                                .color(JUNIMO_GREEN),
                        );
                    } else {
                        if !diff.missing_locally.is_empty() {
                            ui.horizontal(|ui| {
                                pixel_bold_label(
                                    ui,
                                    &format!("我缺少的 Mod（{} 个）", diff.missing_locally.len()),
                                    14.0,
                                    BERRY_WARN,
                                );
                                if pixel_chip_button(ui, "一键补齐缺失 Mod", PixelBtnStyle::Green).clicked() {
                                    let mut queued = 0usize;
                                    for m in &diff.missing_locally {
                                        let nid = m
                                            .nexus_id
                                            .or_else(|| lookup_known_prereq_nexus_id(&m.name))
                                            .or_else(|| lookup_known_prereq_nexus_id(&m.unique_id));
                                        if let Some(id) = nid {
                                            self.batch_update_queue.push_back((m.name.clone(), id));
                                            queued += 1;
                                        }
                                    }
                                    if queued > 0 {
                                        self.pump_batch_update_queue();
                                        self.set_status(format!("已加入 {queued} 个缺失 Mod 到下载队列"), false);
                                    } else {
                                        self.set_status("缺失 Mod 未包含 Nexus ID，可使用上方加密直连拉取", true);
                                    }
                                }
                            });
                            ui.add_space(4.0);
                            for m in &diff.missing_locally {
                                ui.label(format!("• {} (v{} · {})", m.name, m.version, m.unique_id));
                            }
                            ui.add_space(8.0);
                        }

                        if !diff.extra_locally.is_empty() {
                            let mut disable_extras = false;
                            ui.horizontal(|ui| {
                                pixel_bold_label(
                                    ui,
                                    &format!("我多出的 Mod（{} 个）", diff.extra_locally.len()),
                                    14.0,
                                    WOOD_DARK,
                                );
                                if pixel_chip_button(ui, "临时关闭多余项", PixelBtnStyle::Gold).clicked() {
                                    disable_extras = true;
                                }
                            });
                            ui.add_space(4.0);
                            for m in &diff.extra_locally {
                                ui.label(format!("• {} (v{})", m.name, m.version));
                            }
                            if disable_extras {
                                let extra_ids: HashSet<String> = diff
                                    .extra_locally
                                    .iter()
                                    .map(|m| m.unique_id.to_lowercase())
                                    .collect();
                                let to_disable: Vec<String> = self
                                    .mods
                                    .iter()
                                    .filter(|m| {
                                        m.unique_ids.iter().any(|u| extra_ids.contains(&u.to_lowercase()))
                                            || extra_ids.contains(&m.dir_name.to_lowercase())
                                    })
                                    .map(|m| m.dir_name.clone())
                                    .collect();
                                for d in to_disable {
                                    self.profiles.set_enabled_in_active(&d, false);
                                }
                                self.reload_mods();
                                self.set_status("已临时关闭对方未安装的多余 Mod", false);
                            }
                            ui.add_space(8.0);
                        }

                        if !diff.version_mismatch.is_empty() {
                            pixel_bold_label(
                                ui,
                                &format!("版本不一致（{} 个）", diff.version_mismatch.len()),
                                14.0,
                                WOOD_DARK,
                            );
                            for (rm, local_ver) in &diff.version_mismatch {
                                ui.label(format!("• {}：本地 v{} ⇄ 对方 v{}", rm.name, local_ver, rm.version));
                            }
                            ui.add_space(6.0);
                        }

                        if !diff.content_mismatch.is_empty() {
                            pixel_bold_label(
                                ui,
                                &format!("文件内容哈希不一致（{} 个）", diff.content_mismatch.len()),
                                14.0,
                                BERRY_WARN,
                            );
                            for (rm, local_hash) in &diff.content_mismatch {
                                ui.label(format!(
                                    "• {} (v{})：本地 #{} ⇄ 对方 #{}",
                                    rm.name, rm.version, local_hash, rm.content_hash
                                ));
                            }
                        }
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod inline_room_tests {
    use super::*;

    #[test]
    fn room_page_draws_collaboration_only_after_encrypted_admission() {
        use crate::p2p::{HandshakeCheckItem, PeerHandshakeSnapshot};
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        i18n::set_active_lang(AppLang::En);
        app.p2p_role = Some(P2pRole::Host);

        fn has_text(shapes: &[egui::Shape], label: &str) -> bool {
            shapes.iter().any(|shape| match shape {
                egui::Shape::Text(shape) => shape.galley.text() == label,
                egui::Shape::Vec(shapes) => has_text(shapes, label),
                _ => false,
            })
        }

        let render = |app: &mut JunimoApp| -> Vec<egui::Shape> {
            ctx.run(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 900.0))),
                ..Default::default()
            }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.render_p2p_view(ui));
            }).shapes.into_iter().map(|shape| shape.shape).collect()
        };
        let label = i18n::localize_str("房间协作");
        assert!(!has_text(&render(&mut app), label.as_ref()));

        let pass = HandshakeCheckItem { status: CheckStatus::Pass, summary: String::new() };
        let mut guest = PeerHandshakeSnapshot {
            peer_addr: ([127, 0, 0, 1], 44001).into(),
            display_name: "Fixture".into(),
            platform: String::new(), app_version: String::new(), smapi_version: String::new(),
            rtt_ms: 0, version_check: pass.clone(), crypto_check: pass.clone(), mods_check: pass,
            safety_fingerprint: String::new(),
            encrypted: true, admitted: false, rejected_reason: None, remote_mods: None,
        };
        assert!(!app.coop_hub.admit_room_peer(P2pRole::Host, &guest));
        assert!(!has_text(&render(&mut app), label.as_ref()));
        guest.admitted = true;
        assert!(app.coop_hub.admit_room_peer(P2pRole::Host, &guest));
        assert!(has_text(&render(&mut app), label.as_ref()));
        app.clear_coop_room();
        assert!(!has_text(&render(&mut app), label.as_ref()));
    }
}
