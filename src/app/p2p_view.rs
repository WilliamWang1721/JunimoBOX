//! Extracted view/controller submodule `p2p_view` from `src/app.rs`.

use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CoopLobbyStep {
    ChooseRole,
    HostSize,
    HostCapacity,
    HostIdentity,
    HostRoute,
    HostPreferences,
    GuestCode,
    NearbyRooms,
}

const COOP_GROUP_CAPACITIES: [u8; 4] = [3, 4, 6, 8];

fn next_coop_share_revision(last: &mut Option<u64>) -> u64 {
    let now = crate::coop_hub::now_ms();
    let next = last.map_or(now, |last| now.max(last.saturating_add(1)));
    *last = Some(next);
    next
}

fn can_present_coop_admission(peer: &PeerHandshakeSnapshot) -> bool {
    peer.encrypted && !peer.admitted && peer.rejected_reason.is_none()
        && peer.crypto_check.status == CheckStatus::Pass
        && matches!(peer.version_check.status, CheckStatus::Pass | CheckStatus::Warn)
        && peer.remote_mods.is_some()
}

fn contains_coop_endpoint(value: &str) -> bool {
    value.split_whitespace().any(|item| {
        let upper = item.to_ascii_uppercase();
        upper.contains("JBOXLAN:") || upper.contains("JBOXCOOP:") || upper.contains("JBOXTS:")
            || upper.contains("JBOXP2P:") || upper.contains(crate::p2p::candidates::PREFIX)
            || item.parse::<std::net::SocketAddr>().is_ok()
    })
}

fn resolve_coop_preset_profile<'a>(
    profiles: &'a crate::profiles::ProfileStore,
    preset: &crate::coop_hub::SavedCoopPreset,
) -> Option<&'a crate::profiles::ModProfile> {
    if let Some(id) = &preset.mod_profile_id {
        return profiles.profiles.iter().find(|p| p.id == *id);
    }
    if preset.mod_profile_name.is_empty() {
        return None;
    }
    let mut matches = profiles.profiles.iter().filter(|p| p.name == preset.mod_profile_name);
    let one = matches.next()?;
    matches.next().is_none().then_some(one)
}

fn coop_group_capacity(capacity: u8) -> u8 {
    if COOP_GROUP_CAPACITIES.contains(&capacity) { capacity } else { 4 }
}

#[derive(Clone, Copy)]
struct JoinPlan {
    route: CoopTransportMode,
    address: std::net::SocketAddr,
    direct: Option<crate::p2p::candidates::DirectInvite>,
}

fn coop_join_target(code: &str) -> Option<(CoopTransportMode, std::net::SocketAddr)> {
    join_plan(code).map(|plan| (plan.route, plan.address))
}

fn join_plan(code: &str) -> Option<JoinPlan> {
    let code = code.trim();
    if let Some(invite) = crate::p2p::candidates::DirectInvite::decode(code) {
        return Some(JoinPlan { route: CoopTransportMode::StunP2p, address: invite.primary(), direct: Some(invite) });
    }
    let addr = decode_peer_code(code)?;
    if addr.port() == 0 || addr.ip().is_unspecified() {
        return None;
    }
    // A room code declares its route; retain raw-address compatibility for
    // previous users and saved presets without imposing a guest route picker.
    let route = if code.starts_with("JBOXLAN:") {
        CoopTransportMode::Lan
    } else if code.starts_with("JBOXTS:") {
        CoopTransportMode::Tailscale
    } else if code.starts_with("JBOXCOOP:") || code.starts_with("JBOXP2P:") {
        CoopTransportMode::StunP2p
    } else {
        match addr.ip() {
            std::net::IpAddr::V4(ip) if ip.octets()[0] == 100 && (64..=127).contains(&ip.octets()[1]) => {
                CoopTransportMode::Tailscale
            }
            std::net::IpAddr::V4(ip) if ip.is_private() || ip.is_loopback() || ip.is_link_local() => {
                CoopTransportMode::Lan
            }
            std::net::IpAddr::V6(ip) if ip.is_unique_local() || ip.is_loopback() || ip.is_unicast_link_local() => {
                CoopTransportMode::Lan
            }
            _ => CoopTransportMode::StunP2p,
        }
    };
    Some(JoinPlan { route, address: addr, direct: None })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CoopLocalMod<'a> {
    Missing,
    Disabled(&'a str),
    VersionMismatch(&'a str),
    NeedsManualReview,
}

fn classify_coop_local_mod<'a>(
    remote_version: &str,
    candidates: impl IntoIterator<Item = (&'a str, &'a str, bool)>,
) -> CoopLocalMod<'a> {
    let mut candidates = candidates.into_iter();
    let Some((folder, installed_version, is_enabled)) = candidates.next() else {
        return CoopLocalMod::Missing;
    };
    if candidates.next().is_some() || is_enabled {
        return CoopLocalMod::NeedsManualReview;
    }
    let installed_version = installed_version.trim();
    let remote_version = remote_version.trim();
    if !installed_version.is_empty() && !remote_version.is_empty() && installed_version != remote_version {
        return CoopLocalMod::VersionMismatch(installed_version);
    }
    CoopLocalMod::Disabled(folder)
}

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
        self.coop_recovery.reset();
        if let Some(handle) = self.p2p_handle.take() {
            handle.stop();
        }
        self.p2p_role = None;
        self.p2p_my_code.clear();
        self.p2p_nat_label.clear();
        self.p2p_nat_hard = false;
        self.p2p_connected_hint = None;
        self.coop_room_bound_save = None;
        self.coop_game_launch = Default::default();
        self.peer_mods = None;
        self.coop_peers.clear();
        self.coop_selected_peer = None;
        self.p2p_incoming_sync_req = None;
        self.p2p_transfer_progress = None;
        self.coop_hub.reset_room();
        self.coop_auto.reset_room();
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
        self.launch_coop_role_for(role, None);
    }

    fn launch_coop_role_for(&mut self, role: P2pRole, join: Option<JoinPlan>) {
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
                max_players: coop_group_capacity(self.coop_max_players),
            },
        };
        let smapi_ver = self.paths.smapi_version.clone().unwrap_or_default();
        self.clear_coop_room();
        self.p2p_role = Some(role);
        if role == P2pRole::Host {
            self.coop_hub.set_host_shared_info(self.coop_host_shared_info);
        }
        self.p2p_status = match self.coop_transport {
            CoopTransportMode::Lan => "正在初始化局域网直连…".into(),
            CoopTransportMode::StunP2p => "正在探测公网地址与 NAT 类型…".into(),
            CoopTransportMode::Tailscale => "正在初始化 Tailscale 异地组网端点…".into(),
        };
        self.launch_coop_worker(CoopStartConfig {
            role,
            transport: self.coop_transport,
            session_mode,
            display_name: self.coop_display_name.clone(),
            room_name: self.coop_room_name.clone(),
            smapi_version: smapi_ver,
            game_version: "1.6".into(),
            tailscale_ip: self.tailscale.snapshot.self_ip,
            embedded,
            // The lobby setting controls badge visibility, never transport security.
            encrypt_traffic: true,
            require_host_approval: self.coop_require_admission,
            advertise_lan_room: role == P2pRole::Host
                && self.coop_transport == CoopTransportMode::Lan
                && self.coop_host_lan_discoverable,
            local_mods,
        }, join.map(|j| j.address), join.and_then(|j| j.direct));
    }

    fn build_local_coop_panel(&self) -> Option<crate::coop_hub::PeerSharedPanel> {
        if !self.coop_hub.room_ready() || !self.coop_hub.room_shared_info_enabled() {
            return None;
        }
        let sharing = &self.coop_hub.local_sharing;
        if !sharing.any_panel_content() {
            return None;
        }
        let raw = self.companion.multiplayer_snapshot_after(self.coop_hub.local_panel_granted_at?)?;
        let progress = sharing.player_progress.then(|| {
            let mut progress = crate::coop_hub::PeerProgressSnapshot {
                farmer_name: if raw.player_name.is_empty() {
                    self.coop_display_name.clone()
                } else {
                    raw.player_name.chars().take(96).collect()
                },
                location: raw.current_location.chars().take(96).collect(),
                season_day_label: format!(
                    "第{}年 {} 第{}天",
                    raw.year.max(1),
                    crate::companion::season_to_cn(&raw.season),
                    raw.day_of_month.max(1),
                ),
                money: raw.money,
                health: raw.health as i32,
                max_health: raw.max_health as i32,
                stamina: raw.stamina as i32,
                max_stamina: raw.max_stamina as i32,
                geodes_in_bag: raw.geodes.total_in_inventory.max(0) as u32,
                fish_caught_count: raw.fish_caught_ids.len(),
                bundles_done: raw.bundles.iter().filter(|b| b.is_complete).count(),
                bundles_total: raw.bundles.len(),
                ..Default::default()
            };
            if let Some(tool) = &raw.tool_being_upgraded {
                let name = if tool.display_name.is_empty() { &tool.tool_name } else { &tool.display_name };
                progress.tool_upgrading = Some(name.chars().take(96).collect());
                progress.tool_days_left = tool.days_left.max(0) as u32;
            }
            progress
        });
        let panel = sharing.special_orders.then(|| crate::coop_hub::SharedJunimoPanelData {
            active_special_orders: raw.special_orders.iter().take(16).map(|order| {
                let title: String = order.title.chars().take(120).collect();
                format!("{title} (剩{}天)", order.days_left)
            }).collect(),
            ..Default::default()
        });
        Some(crate::coop_hub::PeerSharedPanel {
            peer_id: self.coop_local_peer_id.clone(),
            peer_name: self.coop_display_name.clone(),
            save_name: if progress.is_some() { raw.farm_name.chars().take(96).collect() } else { String::new() },
            progress,
            panel,
            updated_at_ms: crate::coop_hub::now_ms(),
        })
    }

    pub(super) fn publish_local_coop_sharing(&mut self) {
        use crate::coop_hub::CoopHubMessage;
        if self.p2p_handle.is_none() || !self.coop_hub.room_ready() {
            return;
        }
        if self.p2p_role == Some(P2pRole::Host) && self.coop_hub.room_shared_info_enabled() {
            // Repeat the room capability so a missed first UDP packet does
            // not leave a member without the feature. No player data here.
            self.send_coop_update(CoopHubMessage::RoomSharedInfo { enabled: true });
        }
        let local_panel = self.build_local_coop_panel();
        if local_panel.is_some() || self.coop_hub.local_panel_last_revision.is_some() {
            // Repeat both current selections and withdrawal every interval;
            // packet loss must not leave teammates with a stale disclosure.
            let revision = next_coop_share_revision(&mut self.coop_hub.local_panel_last_revision);
            let mut panel = local_panel.unwrap_or_default();
            panel.updated_at_ms = revision;
            self.send_coop_update(CoopHubMessage::RoomSharedPanel(panel));
        }
        if self.coop_hub.local_sharing.integrity {
            let seq = self.companion.snapshot_seq;
            if self.local_coop_integrity.is_none() || self.coop_last_broadcast_seq != seq {
                self.refresh_local_coop_integrity();
                self.coop_last_broadcast_seq = seq;
            }
            if let Some(mut report) = self.local_coop_integrity.clone() {
                report.reported_at_ms = next_coop_share_revision(&mut self.coop_hub.local_audit_last_revision);
                self.send_coop_update(CoopHubMessage::RoomIntegrityReport(report));
            }
        } else if self.coop_hub.local_audit_last_revision.is_some() {
            let updated_at_ms = next_coop_share_revision(&mut self.coop_hub.local_audit_last_revision);
            self.send_coop_update(CoopHubMessage::IntegrityWithdrawn { updated_at_ms });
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
                CoopHubUiAction::InviteSavedPeer(id) => self.begin_saved_coop_invite(&id),
                CoopHubUiAction::RemoveSavedPeer(id) => self.remove_saved_coop_friend(&id),
                CoopHubUiAction::AcceptInvite(req) => {
                    let pkt = req.to_packet(&self.coop_local_peer_id, crate::p2p::CoopInvitePacketKind::Accept);
                    let _ = self.coop_invites().send_invite_packet(&req.from_endpoint, &pkt);
                    if !req.join_token.is_empty() {
                        self.p2p_peer_input = req.join_token.clone();
                    }
                    self.coop_transport = match req.transport_mode.as_str() {
                        "tailscale" => CoopTransportMode::Tailscale,
                        "p2p" => CoopTransportMode::StunP2p,
                        _ => CoopTransportMode::Lan,
                    };
                    self.coop_lobby_step = CoopLobbyStep::GuestCode;
                    if coop_join_target(&self.p2p_peer_input).is_some_and(|(mode, _)| mode == CoopTransportMode::Tailscale) {
                        self.tailscale.refresh_status();
                    }
                    self.set_status(format!("✓ 已接受 {} 的联机请求，已自动填入房间信息", req.from_peer_name), false);
                }
                CoopHubUiAction::DeclineInvite(req_id) => {
                    if let Some(req) = self.coop_hub.incoming_invites.iter().find(|r| r.request_id == req_id).cloned() {
                        let pkt = req.to_packet(&self.coop_local_peer_id, crate::p2p::CoopInvitePacketKind::Decline);
                        let _ = self.coop_invites().send_invite_packet(&req.from_endpoint, &pkt);
                    }
                    self.set_status("已婉拒该联机请求", false);
                }
                CoopHubUiAction::SaveStore => {
                    let _ = self.coop_hub.save_store();
                }
                CoopHubUiAction::RefreshLocalAudit => {
                    self.local_peer_mods_cache = None;
                    self.refresh_local_coop_integrity();
                    self.publish_local_coop_sharing();
                }
                CoopHubUiAction::PersonalSharingChanged => {
                    let any_panel = self.coop_hub.local_sharing.any_panel_content();
                    if any_panel && self.coop_hub.local_panel_granted_at.is_none() {
                        self.coop_hub.local_panel_granted_at = Some(Instant::now());
                        self.companion.force_poll();
                    } else if !any_panel {
                        self.coop_hub.local_panel_granted_at = None;
                    }
                    self.publish_local_coop_sharing();
                }
                CoopHubUiAction::AuditSharingChanged(enabled) => {
                    self.coop_hub.local_sharing.integrity = enabled;
                    if enabled {
                        self.refresh_local_coop_integrity();
                    }
                    self.publish_local_coop_sharing();
                }
            }
        }
    }

    fn render_coop_tools_inline(&mut self, ui: &mut egui::Ui, connected: bool) {
        if connected && self.local_coop_integrity.is_none()
            && self.coop_hub_panel.is_members_tab()
        {
            self.refresh_local_coop_integrity();
        }
        let local_panel = if connected { self.build_local_coop_panel() } else { None };
        let peer_names = self.coop_hub.room_member_names();
            let transport = if !connected && self.coop_lobby_step == CoopLobbyStep::HostRoute {
            self.coop_host_transport
        } else {
            self.coop_transport
        };
        let transport_str = match transport {
                CoopTransportMode::Lan => "lan",
                CoopTransportMode::StunP2p => "p2p",
                CoopTransportMode::Tailscale => "tailscale",
            };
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
                    current_transport_mode: transport_str,
                    current_join_token: &self.p2p_my_code,
                    local_mod_pack_hash: &mod_hash,
                    is_tunnel_connected: connected,
                    connected_peer_names: &peer_names,
                    pending_members: self.coop_peers.iter().filter(|peer| {
                        !peer.admitted && peer.rejected_reason.is_none()
                            && peer.version_check.status != CheckStatus::Fail
                            && peer.crypto_check.status != CheckStatus::Fail
                    }).count(),
                    local_panel: local_panel.as_ref(),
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

    fn selected_coop_preset(&self) -> Option<&crate::coop_hub::SavedCoopPreset> {
        let id = self.coop_hub_panel.selected_preset_id.as_deref()?;
        self.coop_hub.store.presets.iter().find(|preset| preset.id == id)
    }

    fn render_coop_preset_preference(&mut self, ui: &mut egui::Ui) {
        ui.label(i18n::localize_str("固定联机档案").as_ref());
        let mut selected = self.coop_hub_panel.selected_preset_id.clone();
        let label = self.selected_coop_preset().map(|preset| preset.name.clone())
            .unwrap_or_else(|| i18n::localize_str("不使用联机档案").into_owned());
        egui::ComboBox::from_id_salt("coop_room_preset")
            .selected_text(label)
            .width(ui.available_width().min(310.0))
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut selected, None, i18n::localize_str("不使用联机档案").as_ref());
                for preset in &self.coop_hub.store.presets {
                    ui.selectable_value(&mut selected, Some(preset.id.clone()), &preset.name);
                }
            });
        if self.coop_hub_panel.selected_preset_id != selected {
            self.coop_hub_panel.selected_preset_id = selected;
            self.coop_hub_panel.preset_delete_pending = false;
            if self.selected_coop_preset().is_some_and(|p| p.transport_mode == "tailscale") {
                self.tailscale.refresh_status();
            }
        }
        if self.selected_coop_preset().is_none_or(|p| p.save_name.is_empty()) {
            self.page_selector(ui);
        }
        if let Some(preset) = self.selected_coop_preset() {
            if !preset.room_name.is_empty() && !contains_coop_endpoint(&preset.room_name) {
                ui.weak(format!("{} · {}", i18n::localize_str("房间名称"), preset.room_name));
            }
            ui.weak(i18n::localize_str(match self.selected_coop_host_transport() {
                CoopTransportMode::Lan => "局域网",
                CoopTransportMode::StunP2p => "互联网直连（P2P）",
                CoopTransportMode::Tailscale => "Tailscale",
            }).as_ref());
            if !preset.mod_profile_name.is_empty() {
                ui.weak(format!("{} · {}", i18n::localize_str("Mod 方案名"), preset.mod_profile_name));
            }
            if !preset.save_name.is_empty() {
                ui.weak(format!("{} · {}", i18n::localize_str("存档"), preset.save_name));
            }
            if self.coop_hub_panel.preset_delete_pending {
                ui.horizontal_wrapped(|ui| {
                    if pixel_chip_button(ui, "确认删除联机档案", PixelBtnStyle::Red).clicked() {
                        if let Some(id) = self.coop_hub_panel.selected_preset_id.take() {
                            if let Some(index) = self.coop_hub.store.presets.iter().position(|preset| preset.id == id) {
                                let removed = self.coop_hub.store.presets.remove(index);
                                if let Err(err) = self.coop_hub.save_store() {
                                    self.coop_hub.store.presets.insert(index, removed);
                                    self.coop_hub_panel.selected_preset_id = Some(id);
                                    self.set_status(err, true);
                                }
                            }
                        }
                        self.coop_hub_panel.preset_delete_pending = false;
                    }
                    if pixel_chip_button(ui, "取消", PixelBtnStyle::Parchment).clicked() {
                        self.coop_hub_panel.preset_delete_pending = false;
                    }
                });
            } else if pixel_chip_button(ui, "删除联机档案", PixelBtnStyle::Parchment).clicked() {
                self.coop_hub_panel.preset_delete_pending = true;
            }
        }
    }

    fn selected_coop_host_transport(&self) -> CoopTransportMode {
        self.selected_coop_preset()
            .and_then(|preset| match preset.transport_mode.as_str() {
                "lan" => Some(CoopTransportMode::Lan),
                "p2p" => Some(CoopTransportMode::StunP2p),
                "tailscale" => Some(CoopTransportMode::Tailscale),
                _ => None,
            })
            .unwrap_or(self.coop_host_transport)
    }

    fn create_room_with_selected_preset(&mut self) {
        let preset = self.selected_coop_preset().cloned();
        let route = self.selected_coop_host_transport();
        if route == CoopTransportMode::StunP2p && self.coop_preflight.blocked() {
            self.set_status(i18n::localize_str(self.coop_preflight.explanation()), true);
            return;
        }
        // Room templates persist only a folder, so ambiguous names cannot be bound.
        let mut local_save = self.page_entry(ActiveView::P2p)
            .filter(|entry| self.primary_folder_unique(&entry.save_folder))
            .map(|entry| entry.save_folder.clone());
        if route == CoopTransportMode::Tailscale
            && self.tailscale.snapshot.backend == TailscaleBackend::EmbeddedTsnet
            && self.tailscale.game_pipe().is_none()
        {
            self.set_status(i18n::localize_str("请先刷新 Tailscale。"), true);
            return;
        }
        if let Some(preset) = preset {
            let profile = resolve_coop_preset_profile(&self.profiles, &preset);
            if profile.is_none() && (preset.mod_profile_id.is_some() || !preset.mod_profile_name.is_empty()) {
                self.set_status(i18n::localize_str("找不到档案里的模组方案。请更换联机档案。"), true);
                return;
            }
            if let Some(id) = profile.map(|p| p.id.clone()).filter(|id| id != &self.profiles.active_profile_id) {
                if self.is_game_running_any() {
                    self.set_status(i18n::localize_str("请先退出游戏，再切换联机档案的模组方案。"), true);
                    return;
                }
                self.maybe_backup_on_action("切换方案前");
                self.profiles.active_profile_id = id;
                self.profiles.save();
                self.reload_mods();
            }
            if !preset.room_name.trim().is_empty() && !contains_coop_endpoint(&preset.room_name) {
                self.coop_room_name = preset.room_name.trim().chars().take(48).collect();
            }
            self.coop_session_mode = if preset.session_mode == "multiplayer" {
                self.coop_max_players = coop_group_capacity(preset.max_players.unwrap_or(4));
                CoopSessionMode::Multiplayer { max_players: self.coop_max_players }
            } else {
                CoopSessionMode::Duo
            };
            // Selecting a template never opens a save or replays tasks copied
            // from a former room; show the existing local binding as a hint.
            if !preset.save_name.is_empty() {
                local_save = self.primary_folder_unique(&preset.save_name)
                    .then(|| preset.save_name.clone());
            }
        }
        self.coop_transport = route;
        self.launch_coop_role(P2pRole::Host);
        if self.p2p_role == Some(P2pRole::Host) {
            self.coop_room_bound_save = local_save;
        }
    }

    fn coop_room_can_save_preset(&self) -> bool {
        self.coop_hub.room_ready()
            || (self.p2p_role == Some(P2pRole::Host)
                && self.p2p_handle.is_some() && !self.p2p_my_code.is_empty())
    }

    fn current_coop_preset(&self, name: &str, local_saves: &[String]) -> Option<crate::coop_hub::SavedCoopPreset> {
        let name = name.trim();
        if name.is_empty() || contains_coop_endpoint(name) || !self.coop_room_can_save_preset() {
            return None;
        }
        let host = self.p2p_role? == P2pRole::Host;
        let profile = self.profiles.active();
        let active_save = (host && self.companion.is_live_save_loaded())
            .then_some(self.companion.live_state.as_ref()).flatten()
            .map(|state| state.save_folder.as_str());
        let save_name = active_save
            .into_iter().chain(self.coop_room_bound_save.as_deref().filter(|_| host))
            .chain(profile.save_name.as_deref())
            .find(|name| local_saves.iter().any(|local| local == name))
            .unwrap_or_default();
        let room = self.coop_room_name.trim();
        let (mode, max_players) = match (host, self.coop_session_mode) {
            (true, CoopSessionMode::Multiplayer { max_players }) => ("multiplayer", Some(coop_group_capacity(max_players))),
            _ => ("one_v_one", None),
        };
        Some(crate::coop_hub::SavedCoopPreset {
            id: crate::coop_hub::make_unique_id("preset"),
            name: name.chars().take(48).collect(),
            room_name: if host && !room.is_empty() && !contains_coop_endpoint(room) {
                room.chars().take(48).collect()
            } else {
                name.chars().take(48).collect()
            },
            save_name: save_name.to_owned(),
            transport_mode: match self.coop_transport {
                CoopTransportMode::Lan => "lan",
                CoopTransportMode::StunP2p => "p2p",
                CoopTransportMode::Tailscale => "tailscale",
            }.into(),
            session_mode: mode.into(),
            max_players,
            target_address: String::new(),
            mod_profile_name: profile.name.clone(),
            mod_profile_id: Some(profile.id.clone()),
            strict_anti_cheat: false,
            auto_share_panel: false,
            default_tasks: Vec::new(),
        })
    }

    fn render_save_coop_preset(&mut self, ui: &mut egui::Ui) {
        if !self.coop_room_can_save_preset() {
            return;
        }
        if pixel_chip_button(ui, "保存为联机档案", PixelBtnStyle::Parchment).clicked() {
            self.coop_hub_panel.show_preset_editor = !self.coop_hub_panel.show_preset_editor;
            if self.coop_hub_panel.show_preset_editor && self.coop_hub_panel.preset_name.is_empty()
                && self.p2p_role == Some(P2pRole::Host) && !contains_coop_endpoint(&self.coop_room_name)
            {
                self.coop_hub_panel.preset_name = self.coop_room_name.chars().take(48).collect();
            }
        }
        if self.coop_hub_panel.show_preset_editor {
            ui.weak(i18n::localize_str("只保存本机的房间设置、模组方案和存档名称，不保存房间码或队友数据。").as_ref());
            ui.horizontal_wrapped(|ui| {
                let name = ui.add(egui::TextEdit::singleline(&mut self.coop_hub_panel.preset_name)
                    .id_salt("coop_save_preset_name").desired_width(ui.available_width().min(225.0))
                    .char_limit(48).hint_text(i18n::localize_str("联机档案名称").as_ref()));
                let valid = !self.coop_hub_panel.preset_name.trim().is_empty()
                    && !contains_coop_endpoint(&self.coop_hub_panel.preset_name);
                let enter = name.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if ui.add_enabled_ui(valid, |ui| pixel_chip_button(ui, "保存固定联机档案", PixelBtnStyle::Green)).inner.clicked()
                    || (valid && enter)
                {
                    let local_saves: Vec<_> = self.primary_save_candidates().iter()
                        .filter(|s| self.primary_folder_unique(&s.save_folder))
                        .map(|s| s.save_folder.clone()).collect();
                    if let Some(preset) = self.current_coop_preset(&self.coop_hub_panel.preset_name, &local_saves) {
                        self.coop_hub.store.presets.push(preset);
                        match self.coop_hub.save_store() {
                            Ok(()) => {
                                self.coop_hub_panel.preset_name.clear();
                                self.coop_hub_panel.show_preset_editor = false;
                                self.set_status(i18n::localize_str("已保存联机档案。"), false);
                            }
                            Err(err) => {
                                self.coop_hub.store.presets.pop();
                                self.set_status(err, true);
                            }
                        }
                    }
                }
            });
        }
    }

    fn render_connected_room_summary(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let title = if self.p2p_role == Some(P2pRole::Host) {
                    self.coop_room_name.trim()
                } else {
                    self.coop_peers.iter().find(|peer| peer.admitted)
                        .map_or("", |peer| peer.display_name.trim())
                };
                pixel_bold_label(ui, if title.is_empty() { "联机房间" } else { title }, 18.0, INK_PRIMARY);
                pixel_badge(ui, "已加入房间", JUNIMO_SOFT, JUNIMO_LO);
                if pixel_chip_button(ui, "断开并返回", PixelBtnStyle::Red).clicked() {
                    self.clear_coop_room();
                    self.p2p_peer_input.clear();
                    self.coop_lobby_step = CoopLobbyStep::ChooseRole;
                }
            });
            self.render_coop_encryption_status(ui);
            self.render_save_coop_preset(ui);
            if let Some(save) = &self.coop_room_bound_save {
                ui.weak(format!("{} · {save}", i18n::localize_str("存档")));
            }
            // Hosts can still invite another teammate; guests should not be
            // presented with join/discovery controls again once admitted.
            if self.p2p_role == Some(P2pRole::Host) && !self.p2p_my_code.is_empty() {
                egui::CollapsingHeader::new(i18n::localize_str("邀请好友").as_ref())
                    .id_salt("coop_connected_invite")
                    .show_unindented(ui, |ui| self.render_coop_connection_fields(ui));
            }
        });
    }

    fn render_coop_connection_fields(&mut self, ui: &mut egui::Ui) {
        let code_width = (ui.available_width() * 0.45).clamp(100.0, 280.0);
        if self.p2p_role == Some(P2pRole::Host) {
            if !self.p2p_my_code.is_empty() {
                let room = if self.coop_room_name.trim().is_empty() {
                    self.coop_display_name.trim()
                } else {
                    self.coop_room_name.trim()
                };
                ui.label(RichText::new(room).strong().size(26.0).color(INK_PRIMARY));
                ui.label(RichText::new(format!("{} · {}", i18n::localize_str("房主"), self.coop_display_name.trim()))
                    .strong().size(18.0).color(INK_PRIMARY));
                ui.add_space(6.0);
                super::coop_qr::render_room_code(ui, &self.p2p_my_code);
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(i18n::localize_str("房间码").as_ref());
                    let mut code_ro: &str = &self.p2p_my_code;
                    ui.add_sized(Vec2::new(code_width, 28.0), egui::TextEdit::singleline(&mut code_ro));
                    if pixel_button(ui, "复制联机码", PixelBtnStyle::Gold).clicked() {
                        ui.ctx().copy_text(self.p2p_my_code.clone());
                        self.set_status("已复制 JunimoBox 联机码", false);
                    }
                });
                if !self.coop_hub.store.saved_peers.is_empty() {
                    egui::CollapsingHeader::new(i18n::localize_str("已保存的好友").as_ref())
                        .id_salt("coop_host_saved_friends")
                        .show_unindented(ui, |ui| {
                            let mut actions = Vec::new();
                            super::coop_friends::render_saved_coop_friends(
                                ui, &self.coop_hub.store.saved_peers, true, &mut actions,
                            );
                            self.dispatch_coop_hub_actions(actions);
                        });
                }
                if self.coop_transport == CoopTransportMode::Lan {
                    let alternates = self.p2p_handle.as_ref()
                        .map(|handle| handle.lan_peer_code_alternatives())
                        .unwrap_or_default();
                    if !alternates.is_empty() {
                        egui::CollapsingHeader::new(i18n::localize_str("其他局域网地址").as_ref())
                            .id_salt("coop_lan_alternate_addresses")
                            .show_unindented(ui, |ui| {
                                for (ip, code) in alternates {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(ip.to_string());
                                        if pixel_chip_button(ui, "复制联机码", PixelBtnStyle::Parchment).clicked() {
                                            ui.ctx().copy_text(code);
                                            self.set_status("已复制 JunimoBox 联机码", false);
                                        }
                                    });
                                }
                            });
                    }
                } else if self.coop_transport == CoopTransportMode::StunP2p {
                    if let Some(invite) = crate::p2p::candidates::DirectInvite::decode(&self.p2p_my_code) {
                        if pixel_chip_button(ui, "复制旧版联机码", PixelBtnStyle::Parchment).clicked() {
                            ui.ctx().copy_text(crate::p2p::encode_peer_code_for(CoopTransportMode::StunP2p, invite.primary()));
                            self.set_status("已复制 JunimoBox 联机码", false);
                        }
                    }
                    ui.weak(i18n::localize_str("直连失败时，可改用 Tailscale。").as_ref());
                }
            }
            return;
        }
    }

    fn render_coop_member_cards(&mut self, ui: &mut egui::Ui, has_collaboration: bool) {
        // Only the host knows the configured room capacity; guests must not
        // infer it from a previous room they created on this machine.
        let duo = self.p2p_role == Some(P2pRole::Host)
            && self.coop_session_mode == CoopSessionMode::Duo;
        if duo {
            self.render_coop_member_confirmation(ui, true);
            ui.add_space(8.0);
            self.render_coop_mod_consistency(ui, has_collaboration, false);
        } else if ui.available_width() >= 700.0 {
            ui.columns(2, |columns| {
                let open_details = self.render_coop_member_confirmation(&mut columns[0], false);
                self.render_coop_mod_consistency(&mut columns[1], has_collaboration, open_details);
            });
        } else {
            let open_details = self.render_coop_member_confirmation(ui, false);
            ui.add_space(8.0);
            self.render_coop_mod_consistency(ui, has_collaboration, open_details);
        }
    }

    fn render_coop_member_confirmation(&mut self, ui: &mut egui::Ui, duo: bool) -> bool {
        let mut open_mod_details = false;
        let mut peers_snapshot = self.coop_peers.clone();
        if duo {
            // Defensive cap for the dual-player UI: prefer the current admitted
            // teammate over stale failed attempts or extra pending candidates.
            peers_snapshot.sort_by_key(|peer| (!peer.admitted, peer.rejected_reason.is_some()));
            peers_snapshot.truncate(1);
            if let Some(peer) = peers_snapshot.first() {
                self.coop_selected_peer = Some(peer.peer_addr);
                self.peer_mods.clone_from(&peer.remote_mods);
            }
        }
        let is_host = self.p2p_role == Some(P2pRole::Host);
        stardew_panel(ui, |ui| {
            pixel_bold_label(ui, "成员确认", 15.5, INK_PRIMARY);
            if peers_snapshot.is_empty() {
                ui.weak(i18n::localize_str("暂无其他成员。").as_ref());
            } else {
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
                                if peer.admitted {
                                    pixel_badge(ui, "已加入房间", JUNIMO_SOFT, JUNIMO_LO);
                                } else {
                                    pixel_badge(ui, "待确认", HONEY_SOFT, WOOD_DARK);
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                    if is_host {
                                        if pixel_chip_button(ui, "踢出", PixelBtnStyle::Red).clicked() {
                                            if let Some(h) = &self.p2p_handle {
                                                h.kick_peer(peer.peer_addr, "房主移出了该成员");
                                            }
                                        }

                                    }
                                    if !duo && peer.remote_mods.is_some() {
                                        if self.coop_selected_peer == Some(peer.peer_addr) {
                                            pixel_badge(ui, "正在查看 Mod", HONEY_SOFT, WOOD_DARK);
                                        } else if pixel_chip_button(ui, "查看 Mod 差异", PixelBtnStyle::Parchment).clicked() {
                                            self.coop_selected_peer = Some(peer.peer_addr);
                                            self.peer_mods = peer.remote_mods.clone();
                                            open_mod_details = true;
                                        }
                                    }
                            });
                            egui::CollapsingHeader::new(i18n::localize_str("连接详情").as_ref())
                                .id_salt(("coop_member_checks", peer.peer_addr))
                                .default_open(!peer.admitted)
                                .show_unindented(ui, |ui| {
                                        ui.weak(format!("{} · {} ms", peer.peer_addr, peer.rtt_ms));
                                    ui.horizontal_wrapped(|ui| {
                                        for (prefix, item) in [
                                            ("版本", &peer.version_check),
                                            ("加密", &peer.crypto_check),
                                            ("Mod", &peer.mods_check),
                                        ] {
                                            if prefix == "加密" && !self.coop_show_encryption_status {
                                                continue;
                                            }
                                            let (bg, fg, icon) = match item.status {
                                                CheckStatus::Pass => (JUNIMO_SOFT, JUNIMO_GREEN, "✓"),
                                                CheckStatus::Warn => (HONEY_SOFT, WOOD_DARK, "⚠"),
                                                CheckStatus::Fail => (BERRY_SOFT, BERRY_WARN, "✕"),
                                                CheckStatus::Pending => (PARCHMENT_DIM, INK_MUTED, "…"),
                                            };
                                            pixel_badge(ui, &format!("{} {icon} {}", i18n::localize_str(prefix), item.summary), bg, fg);
                                        }
                                    });
                                    if let Some(ref rej) = peer.rejected_reason {
                                        ui.add_space(4.0);
                                        ui.label(RichText::new(format!("拒绝原因：{rej}")).size(12.0).color(BERRY_WARN));
                                    }
                                });
                        });
                        ui.add_space(6.0);
                    }
            }
        });
        open_mod_details
    }

    fn render_coop_mod_consistency(&mut self, ui: &mut egui::Ui, has_collaboration: bool, open_mod_details: bool) {
        stardew_panel(ui, |ui| {
            pixel_bold_label(ui, "模组一致性", 15.5, INK_PRIMARY);
            let Some(remote_mods) = self.peer_mods.clone() else {
                ui.weak(i18n::localize_str("等待成员发送模组清单。").as_ref());
                return;
            };
            if self.local_peer_mods_cache.is_none() {
                self.local_peer_mods_cache = Some(self.build_local_peer_mods());
            }
            let diff = compute_mod_diff(self.local_peer_mods_cache.as_deref().unwrap_or_default(), &remote_mods);
            if diff.is_identical() {
                pixel_badge(ui, "模组一致", JUNIMO_SOFT, JUNIMO_LO);
                return;
            }
            let target_peer = self.coop_selected_peer.or_else(|| self.coop_peers.first().map(|peer| peer.peer_addr))
                .filter(|addr| self.coop_peers.iter().any(|peer| peer.peer_addr == *addr && peer.encrypted));
            let mut missing = Vec::new();
            let mut disabled = Vec::new();
            let mut wrong_version = Vec::new();
            let mut manual = Vec::new();
            for remote in &diff.missing_locally {
                let candidates = self.mods.iter()
                    .filter(|local| !is_smapi_builtin_mod(local)
                        && (local.dir_name.eq_ignore_ascii_case(&remote.unique_id)
                            || local.unique_ids.iter().any(|id| id.eq_ignore_ascii_case(&remote.unique_id))))
                    .map(|local| (local.dir_name.as_str(), local.version.as_str(), local.enabled));
                match classify_coop_local_mod(&remote.version, candidates) {
                    CoopLocalMod::Missing => missing.push(remote),
                    CoopLocalMod::Disabled(folder) => disabled.push((remote, folder.to_owned())),
                    CoopLocalMod::VersionMismatch(version) => wrong_version.push((remote, version.to_owned())),
                    CoopLocalMod::NeedsManualReview => manual.push(remote),
                }
            }

            egui::CollapsingHeader::new(i18n::localize_str("Mod 差异").as_ref())
                .id_salt("coop_mod_details")
                .default_open(!has_collaboration)
                .open(open_mod_details.then_some(true))
                .show_unindented(ui, |ui| {
                    if !missing.is_empty() {
                        pixel_bold_label(ui, "缺少的模组", 14.0, BERRY_WARN);
                        for remote in &missing {
                            ui.label(format!("• {} (v{})", remote.name, remote.version));
                        }
                        ui.horizontal_wrapped(|ui| {
                            if let (Some(handle), Some(peer)) = (&self.p2p_handle, target_peer) {
                                if pixel_chip_button(ui, "向好友获取", PixelBtnStyle::Green).clicked() {
                                    handle.request_mod_sync(peer, missing.iter().map(|remote| remote.unique_id.clone()).collect());
                                }
                            }
                            if pixel_chip_button(ui, "从 Nexus 下载", PixelBtnStyle::Parchment).clicked() {
                                let mut queued = 0;
                                for remote in &missing {
                                    if let Some(id) = remote.nexus_id
                                        .or_else(|| lookup_known_prereq_nexus_id(&remote.name))
                                        .or_else(|| lookup_known_prereq_nexus_id(&remote.unique_id))
                                    {
                                        self.batch_update_queue.push_back((remote.name.clone(), id));
                                        queued += 1;
                                    }
                                }
                                if queued > 0 {
                                    self.pump_batch_update_queue();
                                } else {
                                    self.set_status(i18n::localize_str("这些模组暂无 Nexus 下载信息。"), true);
                                }
                            }
                        });
                        ui.add_space(6.0);
                    }

                    if !disabled.is_empty() {
                        pixel_bold_label(ui, "已安装，未开启", 14.0, WOOD_DARK);
                        for (remote, _) in &disabled {
                            ui.label(&remote.name);
                        }
                        if pixel_chip_button(ui, "一键开启", PixelBtnStyle::Green).clicked() {
                            let mut folders = HashSet::new();
                            for (_, folder) in disabled {
                                if folders.insert(folder.clone()) {
                                    self.profiles.set_enabled_in_active(&folder, true);
                                }
                            }
                            self.reload_mods();
                            self.set_status(i18n::localize_str("已开启选中的模组。"), false);
                        }
                        ui.add_space(6.0);
                    }

                    if !wrong_version.is_empty() || !diff.version_mismatch.is_empty() {
                        pixel_bold_label(ui, "版本不一致", 14.0, WOOD_DARK);
                        let local = i18n::localize_str("本机");
                        let friend = i18n::localize_str("好友");
                        for (remote, installed) in wrong_version.iter()
                            .map(|(remote, version)| (*remote, version))
                            .chain(diff.version_mismatch.iter().map(|(remote, version)| (remote, version)))
                        {
                            ui.label(format!("{}: {local} v{installed} · {friend} v{}", remote.name, remote.version));
                        }
                        ui.add_space(6.0);
                    }

                    if !manual.is_empty() {
                        pixel_bold_label(ui, "请在模组库确认", 14.0, WOOD_DARK);
                        for remote in &manual {
                            ui.label(&remote.name);
                        }
                        ui.add_space(6.0);
                    }

                    if !diff.extra_locally.is_empty() {
                        pixel_bold_label(ui, "本机多出的模组", 14.0, WOOD_DARK);
                        for remote in &diff.extra_locally {
                            ui.label(format!("• {} (v{})", remote.name, remote.version));
                        }
                        ui.add_space(6.0);
                    }

                    if !diff.content_mismatch.is_empty() {
                        pixel_bold_label(ui, "模组文件不同", 14.0, BERRY_WARN);
                        for (remote, _) in &diff.content_mismatch {
                            ui.label(&remote.name);
                        }
                    }
                });
        });
    }

    fn render_coop_encryption_status(&self, ui: &mut egui::Ui) {
        if !self.coop_show_encryption_status {
            return;
        }
        let secured = self.coop_peers.iter().any(|peer| peer.encrypted && peer.admitted);
        let (text, bg, fg) = if secured {
            ("端到端加密已连接", JUNIMO_SOFT, JUNIMO_LO)
        } else {
            ("等待确认加密连接", HONEY_SOFT, WOOD_DARK)
        };
        pixel_badge(ui, text, bg, fg);
    }

    fn render_coop_encryption_display_control(&mut self, ui: &mut egui::Ui) {
        let help = i18n::localize_str("联机始终加密；此选项只控制是否显示加密状态。");
        ui.checkbox(&mut self.coop_show_encryption_status,
            i18n::localize_str("显示端到端加密状态").as_ref())
            .on_hover_text(help.as_ref());
        ui.weak(help.as_ref());
    }

    fn render_coop_tailscale_access(&mut self, ui: &mut egui::Ui) {
        let snapshot = self.tailscale.snapshot.clone();
        if snapshot.self_ip.is_some() && snapshot.state == TailscaleState::Running {
            pixel_badge(ui, "Tailscale 已就绪", JUNIMO_SOFT, JUNIMO_LO);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if snapshot.backend == TailscaleBackend::NotFound {
                ui.label(i18n::localize_str("请先安装 Tailscale。").as_ref());
                if pixel_chip_button(ui, "下载 Tailscale", PixelBtnStyle::Parchment).clicked() {
                    open_url_in_browser("https://tailscale.com/download");
                }
            } else if let TailscaleState::WaitingForSignIn { auth_url } = &snapshot.state {
                ui.label(i18n::localize_str("请在浏览器完成 Tailscale 登录。").as_ref());
                if pixel_chip_button(ui, "打开登录页", PixelBtnStyle::Green).clicked() {
                    open_url_in_browser(auth_url);
                }
            } else {
                ui.label(i18n::localize_str("请先登录 Tailscale。").as_ref());
                if pixel_chip_button(ui, "登录 Tailscale", PixelBtnStyle::Parchment).clicked() {
                    self.tailscale_opened_url.clear();
                    self.tailscale.start_sign_in();
                }
            }
            if pixel_chip_button(ui, "刷新", PixelBtnStyle::Parchment).clicked() {
                self.tailscale.redetect();
            }
        });
    }

    fn render_coop_lobby(&mut self, ui: &mut egui::Ui) {
        // Keep the two main choices. Nearby discovery is an optional action,
        // never a list or network listener opened as a side effect of navigation.
        if self.coop_lobby_step == CoopLobbyStep::ChooseRole {
            ui.add_space(((ui.available_height() - 152.0) * 0.47).max(0.0));
            ui.vertical_centered(|ui| {
                if pixel_button_sized(ui, "我要建房", PixelBtnStyle::Green, egui::vec2(196.0, 44.0)).clicked() {
                    self.coop_host_shared_info = false;
                    self.coop_hub_panel.selected_preset_id = None;
                    self.coop_hub_panel.preset_delete_pending = false;
                    self.coop_auto_mod_sync = false;
                    self.coop_host_lan_discoverable = false;
                    self.coop_require_admission = true;
                    self.coop_lobby_step = CoopLobbyStep::HostSize;
                }
                ui.add_space(10.0);
                if pixel_button_sized(ui, "我要加入", PixelBtnStyle::Parchment, egui::vec2(196.0, 44.0)).clicked() {
                    self.coop_lobby_step = CoopLobbyStep::GuestCode;
                }
                ui.add_space(8.0);
                if pixel_chip_button(ui, "搜索局域网房间", PixelBtnStyle::Parchment).clicked() {
                    self.coop_lobby_step = CoopLobbyStep::NearbyRooms;
                    self.start_coop_nearby_search();
                }
            });
            return;
        }

        egui::ScrollArea::vertical().id_salt("coop_lobby_scroll").show(ui, |ui| {
            let width = ui.available_width().min(560.0);
            let inset = (ui.available_width() - width) * 0.5;
            ui.add_space(22.0);
            ui.horizontal_top(|ui| {
                ui.add_space(inset);
                ui.vertical(|ui| {
                    ui.set_width(width);
                    self.render_coop_lobby_step(ui);
                });
            });
        });
    }

    fn render_coop_lobby_step(&mut self, ui: &mut egui::Ui) {
        use CoopLobbyStep::{ChooseRole, GuestCode, HostCapacity, HostIdentity, HostPreferences, HostRoute, HostSize, NearbyRooms};
        let step = self.coop_lobby_step;
        let is_duo = matches!(self.coop_session_mode, CoopSessionMode::Duo);
        let previous = match step {
            ChooseRole => return,
            HostSize | GuestCode | NearbyRooms => ChooseRole,
            HostCapacity => HostSize,
            HostIdentity => if is_duo { HostSize } else { HostCapacity },
            HostRoute => HostIdentity,
            HostPreferences => HostRoute,
        };
        if pixel_chip_button(ui, "返回", PixelBtnStyle::Parchment).clicked() {
            if step == HostPreferences {
                self.coop_hub_panel.selected_preset_id = None;
                self.coop_hub_panel.preset_delete_pending = false;
            }
            if step == NearbyRooms { self.coop_lan_scanner.stop(); }
            self.coop_lobby_step = previous;
            return;
        }
        ui.add_space(8.0);
        stardew_panel(ui, |ui| match step {
            ChooseRole => {}
            NearbyRooms => self.render_coop_nearby_rooms(ui),
            HostSize => {
                pixel_bold_label(ui, "选择房间类型", 19.0, INK_PRIMARY);
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if pixel_button(ui, "双人", PixelBtnStyle::Green).clicked() {
                        self.coop_session_mode = CoopSessionMode::Duo;
                        self.coop_lobby_step = HostIdentity;
                    }
                    if pixel_button(ui, "多人", PixelBtnStyle::Green).clicked() {
                        self.coop_session_mode = CoopSessionMode::Multiplayer {
                            max_players: coop_group_capacity(self.coop_max_players),
                        };
                        self.coop_lobby_step = HostCapacity;
                    }
                });
            }
            HostCapacity => {
                pixel_bold_label(ui, "选择房间总人数", 19.0, INK_PRIMARY);
                ui.label(i18n::localize_str("总人数包含房主。").as_ref());
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for (capacity, label) in COOP_GROUP_CAPACITIES.into_iter().zip(["3", "4", "6", "8"]) {
                        if pixel_button_sized(ui, label, PixelBtnStyle::Green, egui::vec2(48.0, 32.0)).clicked() {
                            self.coop_max_players = capacity;
                            self.coop_session_mode = CoopSessionMode::Multiplayer { max_players: capacity };
                            self.coop_lobby_step = HostIdentity;
                        }
                    }
                });
            }
            HostIdentity => {
                pixel_bold_label(ui, "填写房间资料", 19.0, INK_PRIMARY);
                ui.add_space(8.0);
                let input_width = ui.available_width().min(320.0);
                ui.label(i18n::localize_str("我的昵称").as_ref());
                let nickname = ui.add(egui::TextEdit::singleline(&mut self.coop_display_name)
                    .id_salt("coop_host_nickname").desired_width(input_width).char_limit(32));
                ui.label(i18n::localize_str("房间名称").as_ref());
                let room = ui.add(egui::TextEdit::singleline(&mut self.coop_room_name)
                    .id_salt("coop_host_room_name").desired_width(input_width).char_limit(48)
                    .hint_text(i18n::localize_str("留空则使用昵称").as_ref()));
                let valid = !self.coop_display_name.trim().is_empty();
                if !valid {
                    ui.weak(i18n::localize_str("请填写昵称。").as_ref());
                }
                let enter = (nickname.lost_focus() || room.lost_focus())
                    && ui.input(|input| input.key_pressed(egui::Key::Enter));
                ui.add_space(8.0);
                if ui.add_enabled_ui(valid, |ui| pixel_button(ui, "下一步", PixelBtnStyle::Green)).inner.clicked()
                    || (valid && enter)
                {
                    self.coop_lobby_step = HostRoute;
                }
            }
            HostRoute => {
                pixel_bold_label(ui, "选择联机方式", 19.0, INK_PRIMARY);
                ui.add_space(8.0);
                for (route, label, description) in [
                    (CoopTransportMode::Lan, "局域网", "在同一个 Wi-Fi 或局域网上一起玩。"),
                    (CoopTransportMode::StunP2p, "互联网直连（P2P）", self.coop_preflight.explanation()),
                    (CoopTransportMode::Tailscale, "Tailscale", "直连失败时，可使用双方都信任的同一个 Tailscale 网络。"),
                ] {
                    let description = i18n::localize_str(description);
                    let active = self.coop_host_transport == route;
                    let blocked = route == CoopTransportMode::StunP2p && self.coop_preflight.blocked();
                    if ui.add_enabled(!blocked, egui::SelectableLabel::new(active, i18n::localize_str(label).as_ref()))
                        .on_disabled_hover_text(description.as_ref())
                        .on_hover_text(description.as_ref()).clicked()
                    {
                        self.coop_host_transport = route;
                        if !active && route == CoopTransportMode::Tailscale {
                            self.tailscale.refresh_status();
                        }
                    }
                    ui.weak(description.as_ref());
                    ui.add_space(4.0);
                }
                self.coop_preflight.controls(ui);
                if self.coop_host_transport == CoopTransportMode::Tailscale {
                    self.render_coop_tailscale_access(ui);
                }
                ui.add_space(8.0);
                let route_ready = (self.coop_host_transport != CoopTransportMode::Tailscale
                    || self.tailscale.snapshot.self_ip.is_some())
                    && (self.coop_host_transport != CoopTransportMode::StunP2p || !self.coop_preflight.blocked());
                if ui.add_enabled_ui(route_ready, |ui| pixel_button(ui, "下一步", PixelBtnStyle::Green)).inner.clicked() {
                    self.coop_lobby_step = HostPreferences;
                }
            }
            HostPreferences => {
                pixel_bold_label(ui, "联机偏好", 19.0, INK_PRIMARY);
                ui.add_space(8.0);
                self.render_coop_preset_preference(ui);
                ui.add_space(8.0);
                self.render_coop_encryption_display_control(ui);
                let approval_help = i18n::localize_str("开启后，好友须等你同意才能加入。");
                ui.checkbox(&mut self.coop_require_admission, i18n::localize_str("加入前需房主确认").as_ref())
                    .on_hover_text(approval_help.as_ref());
                ui.weak(approval_help.as_ref());
                let sharing_help = i18n::localize_str("每个人在房间里自行选择分享内容，默认不分享。");
                ui.checkbox(&mut self.coop_host_shared_info, i18n::localize_str("启用共享信息面板").as_ref())
                    .on_hover_text(sharing_help.as_ref());
                ui.weak(sharing_help.as_ref());
                let sync_help = i18n::localize_str("好友同意后，才会同步他们缺少的模组。");
                ui.checkbox(&mut self.coop_auto_mod_sync, i18n::localize_str("自动同步模组").as_ref())
                    .on_hover_text(sync_help.as_ref());
                ui.weak(sync_help.as_ref());
                ui.add_space(8.0);
                let transport = self.selected_coop_host_transport();
                if transport == CoopTransportMode::Lan {
                    let label = i18n::localize_str("允许同一网络的玩家找到房间");
                    let help = i18n::localize_str("开启后，同一网络的人可以看到房间名和你的昵称。");
                    ui.checkbox(&mut self.coop_host_lan_discoverable, label.as_ref()).on_hover_text(help.as_ref());
                }
                if transport == CoopTransportMode::Tailscale && self.tailscale.snapshot.self_ip.is_none() {
                    self.render_coop_tailscale_access(ui);
                }
                let blocked = transport == CoopTransportMode::StunP2p && self.coop_preflight.blocked();
                if blocked {
                    ui.label(i18n::localize_str(self.coop_preflight.explanation()).as_ref());
                    self.coop_preflight.controls(ui);
                }
                let can_launch = !blocked && !self.coop_display_name.trim().is_empty()
                    && (transport != CoopTransportMode::Tailscale || self.tailscale.snapshot.self_ip.is_some());
                if ui.add_enabled_ui(can_launch, |ui| pixel_button(ui, "创建房间", PixelBtnStyle::Green)).inner.clicked() {
                    self.coop_display_name = self.coop_display_name.trim().to_owned();
                    self.coop_room_name = self.coop_room_name.trim().to_owned();
                    if self.coop_room_name.is_empty() {
                        self.coop_room_name.clone_from(&self.coop_display_name);
                    }
                    self.create_room_with_selected_preset();
                }
            }
            GuestCode => {
                pixel_bold_label(ui, "输入房主联机码。", 19.0, INK_PRIMARY);
                ui.weak(i18n::localize_str("只需一人建房，其他玩家填写房主的联机码。").as_ref());
                ui.add_space(8.0);
                ui.label(i18n::localize_str("房主联机码").as_ref());
                let input = ui.add(egui::TextEdit::singleline(&mut self.p2p_peer_input)
                    .id_salt("coop_guest_room_code").desired_width(ui.available_width().min(360.0))
                    .char_limit(256).hint_text(i18n::localize_str("粘贴房主发来的联机码").as_ref()));
                let target = join_plan(&self.p2p_peer_input);
                if !self.p2p_peer_input.trim().is_empty() && target.is_none() {
                    ui.weak(i18n::localize_str("联机码无效，请核对后再试。").as_ref());
                }
                let needs_tailscale = target.is_some_and(|plan| plan.route == CoopTransportMode::Tailscale);
                if needs_tailscale {
                    if input.changed() && !self.tailscale.busy && matches!(self.tailscale.snapshot.state, TailscaleState::Unknown) {
                        self.tailscale.refresh_status();
                    }
                }
                if self.coop_recovery.guest_tailscale_access {
                    ui.label(i18n::localize_str("请让房主改用 Tailscale 建房，并发给你新的联机码。").as_ref());
                }
                if needs_tailscale || self.coop_recovery.guest_tailscale_access {
                    self.render_coop_tailscale_access(ui);
                }
                let can_join = target.filter(|_| !needs_tailscale || self.tailscale.snapshot.self_ip.is_some());
                let enter = input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if ui.add_enabled_ui(can_join.is_some(), |ui| pixel_button(ui, "加入房间", PixelBtnStyle::Green)).inner.clicked() || enter {
                    if let Some(plan) = can_join {
                        self.coop_transport = plan.route;
                        self.launch_coop_role_for(P2pRole::Guest, Some(plan));
                    }
                }

            }
        });
        if step == GuestCode && self.p2p_role.is_none() {
            ui.add_space(6.0);
            self.render_coop_tools_inline(ui, false);
        }
    }

    fn start_coop_nearby_search(&mut self) {
        if self.coop_lan_scanner.start().is_err() {
            self.set_status(i18n::localize_str("无法搜索局域网房间，请重试或输入房间码。"), true);
        }
    }

    pub(super) fn poll_coop_nearby_rooms(&mut self, ctx: &egui::Context) {
        if self.view == ActiveView::P2p && self.p2p_role.is_none()
            && self.coop_lobby_step == CoopLobbyStep::NearbyRooms
        {
            if self.coop_lan_scanner.poll() {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        } else {
            self.coop_lan_scanner.stop();
            if self.view != ActiveView::P2p && self.coop_lobby_step == CoopLobbyStep::NearbyRooms {
                self.coop_lobby_step = CoopLobbyStep::ChooseRole;
            }
        }
    }

    fn select_nearby_coop_room(&mut self, addr: std::net::SocketAddr) {
        // Discovery is unsigned and unverified. Fill the usual join field; a
        // separate Join click and the unchanged admission process are required.
        self.p2p_peer_input = crate::p2p::encode_peer_code_for(CoopTransportMode::Lan, addr);
        self.coop_lan_scanner.stop();
        self.coop_lobby_step = CoopLobbyStep::GuestCode;
    }

    fn render_coop_nearby_rooms(&mut self, ui: &mut egui::Ui) {
        pixel_bold_label(ui, "附近的房间", 19.0, INK_PRIMARY);
        ui.weak(i18n::localize_str("只显示同一网络中允许被找到的房间。").as_ref());
        if self.coop_lan_scanner.is_searching() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(i18n::localize_str("正在搜索…").as_ref());
                if pixel_chip_button(ui, "取消搜索", PixelBtnStyle::Parchment).clicked() {
                    self.coop_lan_scanner.stop();
                    self.coop_lobby_step = CoopLobbyStep::ChooseRole;
                }
            });
        } else if pixel_chip_button(ui, "重新搜索", PixelBtnStyle::Parchment).clicked() {
            self.start_coop_nearby_search();
        }
        let rooms = self.coop_lan_scanner.active_rooms();
        if rooms.is_empty() && !self.coop_lan_scanner.is_searching() {
            ui.weak(i18n::localize_str("暂未找到房间。也可以输入房主发来的房间码。").as_ref());
        }
        for room in rooms {
            ui.separator();
            ui.label(RichText::new(room.room_name).strong().color(INK_PRIMARY));
            ui.horizontal_wrapped(|ui| {
                ui.weak(format!("{} · {}   {}/{}", i18n::localize_str("房主"),
                    room.host_name, room.player_count, room.max_players));
                let label = if room.player_count == room.max_players { "房间已满" } else { "选用房间码" };
                if ui.add_enabled_ui(room.player_count < room.max_players, |ui|
                    pixel_chip_button(ui, label, PixelBtnStyle::Parchment)
                ).inner.clicked() {
                    self.select_nearby_coop_room(room.host_addr);
                }
            });
        }
    }

    fn render_coop_admission_requests(&self, ui: &mut egui::Ui) {
        if self.p2p_role != Some(P2pRole::Host) {
            return;
        }
        let pending: Vec<_> = self.coop_peers.iter().filter(|peer| can_present_coop_admission(peer)).collect();
        if pending.is_empty() {
            return;
        }
        stardew_panel(ui, |ui| {
            pixel_bold_label(ui, "加入请求", 16.0, INK_PRIMARY);
            for peer in pending {
                ui.horizontal_wrapped(|ui| {
                    let name: String = peer.display_name.chars().filter(|ch| !ch.is_control()).take(48).collect();
                    ui.label(name);
                    if ui.add_enabled_ui(self.p2p_handle.is_some(),
                        |ui| pixel_chip_button(ui, "放行加入", PixelBtnStyle::Green)).inner.clicked() {
                        if let Some(worker) = &self.p2p_handle {
                            worker.approve_peer(peer.peer_addr);
                        }
                    }
                });
            }
        });
        ui.add_space(8.0);
    }

    pub(super) fn render_p2p_view(&mut self, ui: &mut egui::Ui) {
        let connected = self.coop_hub.room_ready()
            || self.coop_peers.iter().any(|peer| peer.admitted);
        if self.p2p_role.is_none() {
            self.render_coop_lobby(ui);
            return;
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            let gap = 8.0;
            self.render_coop_admission_requests(ui);
            if connected {
                self.render_connected_room_summary(ui);
                if self.p2p_role.is_none() { return; }
            } else {
                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let role = if self.p2p_role == Some(P2pRole::Host) { "房主模式" } else { "好友模式" };
                        pixel_bold_label(ui, role, 17.0, INK_PRIMARY);
                        if pixel_chip_button(ui, "断开并返回", PixelBtnStyle::Red).clicked() {
                            let guest = self.p2p_role == Some(P2pRole::Guest);
                            self.clear_coop_room();
                            self.coop_lobby_step = if guest { CoopLobbyStep::GuestCode } else { CoopLobbyStep::HostRoute };
                        }
                    });
                    if self.p2p_role.is_none() { return; }

                    let failed = self.p2p_status.contains("失败")
                        || self.p2p_status.contains("超时")
                        || self.p2p_status.starts_with('✕');
                    let progress = if failed {
                        "连接失败，可以重试。"
                    } else if self.p2p_role == Some(P2pRole::Host) && self.p2p_my_code.is_empty() {
                        "正在准备房间码…"
                    } else if self.p2p_role == Some(P2pRole::Host) {
                        "把房间码发给好友。"
                    } else if self.coop_peers.iter().any(can_present_coop_admission) {
                        "正在等待房主确认…"
                    } else if let Some(stage) = self.coop_recovery.direct_stage() {
                        stage
                    } else {
                        "正在连接房间…"
                    };
                    ui.label(i18n::localize_str(progress).as_ref());
                    self.render_coop_connection_fields(ui);
                    self.render_save_coop_preset(ui);
                    self.render_coop_encryption_status(ui);
                    if !self.p2p_nat_label.is_empty() || !self.p2p_status.is_empty() {
                        egui::CollapsingHeader::new(i18n::localize_str("连接详情").as_ref())
                            .id_salt("coop_setup_technical_details")
                            .show_unindented(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    pixel_badge(ui, self.coop_transport.label(), HONEY_SOFT, WOOD_DARK);
                                    pixel_badge(ui, &self.coop_session_mode.label(), CREAM_CARD, INK_PRIMARY);
                                    if !self.p2p_nat_label.is_empty() {
                                        pixel_badge(ui, &self.p2p_nat_label,
                                            if self.p2p_nat_hard { BERRY_SOFT } else { JUNIMO_SOFT },
                                            if self.p2p_nat_hard { BERRY_WARN } else { JUNIMO_LO });
                                    }
                                });
                                if !self.p2p_status.is_empty() {
                                    ui.label(&self.p2p_status);
                                }
                            });
                    }
                });
            }
            if connected {
                self.render_coop_game_launch(ui);
            }
            self.render_coop_auto_sync(ui);

            // Host Mutual-Consent Banner for Incoming Encrypted Mod Transfer Request
            if let Some((req_peer, req_ids)) = self.p2p_incoming_sync_req.clone() {
                ui.add_space(10.0);
                stardew_card(ui, HONEY_SOFT, JUNIMO_GREEN, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_badge(ui, "模组请求", JUNIMO_GREEN, Color32::WHITE);
                        pixel_bold_label(
                            ui,
                            &format!("{} · {} ({})", req_peer, i18n::localize_str("缺少的模组"), req_ids.len()),
                            14.0,
                            INK_PRIMARY,
                        );
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if pixel_button(ui, "同意发送", PixelBtnStyle::Green).clicked() {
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
                let dir_txt = if sending { i18n::localize_str("正在发送模组") } else { i18n::localize_str("正在接收模组") };
                pixel_progress_bar(ui, ratio, &format!("{dir_txt}：{mname} ({:.0}%)", ratio * 100.0), JUNIMO_GREEN);
            }

            if self.coop_hub.room_ready() {
                ui.add_space(gap);
                self.render_coop_tools_inline(ui, true);
            }
            let has_collaboration = self.coop_hub.room_ready();
            if (!has_collaboration || self.coop_hub_panel.is_members_tab())
                && (!self.coop_peers.is_empty() || self.peer_mods.is_some())
            {
                ui.add_space(gap);
                self.render_coop_member_cards(ui, has_collaboration);
            }
            if self.coop_hub.room_ready() && self.coop_hub_panel.is_members_tab() {
                ui.add_space(gap);
                let actions = coop_hub_panel::render_room_member_audit(
                    ui, &self.coop_hub, self.local_coop_integrity.as_ref(), &self.coop_local_peer_id,
                );
                self.dispatch_coop_hub_actions(actions);
            }
        });
    }
}

#[cfg(test)]
mod inline_room_tests {
    use super::*;

    #[test]
    fn guided_lobby_only_shows_the_current_step_on_small_and_large_windows() {
        fn label_rect(scene: &egui::FullOutput, key: &str) -> Option<egui::Rect> {
            fn search(shape: &egui::Shape, text: &str) -> Option<egui::Rect> {
                match shape {
                    egui::Shape::Text(t) if t.galley.text() == text => Some(t.galley.rect.translate(t.pos.to_vec2())),
                    egui::Shape::Vec(children) => children.iter().find_map(|child| search(child, text)),
                    _ => None,
                }
            }
            let translated = i18n::localize_str(key);
            scene.shapes.iter().find_map(|shape| search(&shape.shape, translated.as_ref()))
        }

        for language in [AppLang::ZhHans, AppLang::En] {
            for width in [340.0, 920.0] {
                let ctx = egui::Context::default();
                let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
                i18n::set_active_lang(language);
                let view = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 800.0));
                let frame = |app: &mut JunimoApp, events| ctx.run(egui::RawInput {
                    screen_rect: Some(view), events, ..Default::default()
                }, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.render_p2p_view(ui));
                });
                let click = |app: &mut JunimoApp, key: &str| {
                    let rendered = frame(app, Vec::new());
                    let button = label_rect(&rendered, key)
                        .unwrap_or_else(|| panic!("{language:?} {width} {:?}: {key}", app.coop_lobby_step));
                    assert!(view.contains_rect(button), "outside viewport: {key}");
                    let pos = button.center();
                    let event = |pressed| egui::Event::PointerButton {
                        pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
                    };
                    frame(app, vec![egui::Event::PointerMoved(pos), event(true), event(false)])
                };

                let start = frame(&mut app, Vec::new());
                let host = label_rect(&start, "我要建房").unwrap();
                let guest = label_rect(&start, "我要加入").unwrap();
                assert!(label_rect(&start, "搜索局域网房间").is_some());
                assert!(!app.coop_lan_scanner.is_searching());
                assert!((host.center().x - view.center().x).abs() < 5.0);
                assert!((guest.center().x - view.center().x).abs() < 5.0);
                for key in ["选择房间类型", "房主联机码", "选择联机方式", "固定联机档案与在线请求"] {
                    assert!(label_rect(&start, key).is_none());
                }

                click(&mut app, "我要建房");
                assert_eq!(app.coop_lobby_step, CoopLobbyStep::HostSize);
                let size = frame(&mut app, Vec::new());
                assert!(label_rect(&size, "房间名称").is_none());
                click(&mut app, "双人");
                assert_eq!(app.coop_lobby_step, CoopLobbyStep::HostIdentity);
                assert_eq!(app.coop_session_mode.max_guests(), 1);
                click(&mut app, "返回");
                click(&mut app, "多人");
                for (capacity, label) in COOP_GROUP_CAPACITIES.into_iter().zip(["3", "4", "6", "8"]) {
                    assert_eq!(app.coop_lobby_step, CoopLobbyStep::HostCapacity);
                    click(&mut app, label);
                    assert_eq!(app.coop_lobby_step, CoopLobbyStep::HostIdentity);
                    assert_eq!(app.coop_session_mode.max_guests() + 1, capacity as usize);
                    if capacity < 8 { click(&mut app, "返回"); }
                }
                app.coop_display_name = " ".into();
                click(&mut app, "下一步");
                assert_eq!(app.coop_lobby_step, CoopLobbyStep::HostIdentity);
                app.coop_display_name = "Synthetic host".into();
                app.coop_room_name = "Synthetic farm".into();
                click(&mut app, "下一步");
                assert_eq!(app.coop_lobby_step, CoopLobbyStep::HostRoute);
                let route = frame(&mut app, Vec::new());
                assert!(label_rect(&route, "联机偏好").is_none());
                assert!(label_rect(&route, "固定联机档案").is_none());
                assert!(label_rect(&route, "房间名称").is_none());
                assert_eq!(app.coop_host_transport, CoopTransportMode::Lan);
                app.coop_preflight.test_result(crate::p2p::preflight::DirectCheck::BindFailed);
                click(&mut app, "互联网直连（P2P）");
                assert_eq!(app.coop_host_transport, CoopTransportMode::Lan);
                app.coop_preflight.test_result(crate::p2p::preflight::DirectCheck::VariableMapping);
                click(&mut app, "互联网直连（P2P）");
                assert_eq!(app.coop_host_transport, CoopTransportMode::StunP2p);
                assert_eq!(app.coop_transport, CoopTransportMode::Lan);
                click(&mut app, "下一步");
                assert_eq!(app.coop_lobby_step, CoopLobbyStep::HostPreferences);
                let prefs = frame(&mut app, Vec::new());
                assert!(label_rect(&prefs, "联机偏好").is_some());
                assert!(label_rect(&prefs, "固定联机档案").is_some());
                assert!(label_rect(&prefs, "不使用联机档案").is_some());
                assert!(label_rect(&prefs, "显示端到端加密状态").is_some());
                assert!(label_rect(&prefs, "加入前需房主确认").is_some());
                assert!(label_rect(&prefs, "启用共享信息面板").is_some());
                assert!(label_rect(&prefs, "自动同步模组").is_some());
                assert!(label_rect(&prefs, "联机始终加密；此选项只控制是否显示加密状态。").is_some());
                assert!(label_rect(&prefs, "房间名称").is_none());
                assert!(app.coop_require_admission && !app.coop_host_shared_info && !app.coop_auto_mod_sync);
                click(&mut app, "启用共享信息面板");
                assert!(app.coop_host_shared_info && !app.coop_hub.local_sharing.any_panel_content());
                click(&mut app, "显示端到端加密状态");
                assert!(app.coop_show_encryption_status);
                click(&mut app, "返回");
                click(&mut app, "返回");
                assert_eq!(app.coop_room_name, "Synthetic farm");
                for _ in 0..3 { click(&mut app, "返回"); }
                assert_eq!(app.coop_lobby_step, CoopLobbyStep::ChooseRole);
                click(&mut app, "我要加入");
                assert_eq!(app.coop_lobby_step, CoopLobbyStep::GuestCode);
                app.p2p_peer_input = "invalid".into();
                let guest = frame(&mut app, Vec::new());
                assert!(label_rect(&guest, "房主联机码").is_some());
                assert!(label_rect(&guest, "联机码无效，请核对后再试。").is_some());
                assert!(label_rect(&guest, "复制联机码").is_none());
                assert!(label_rect(&guest, "选择联机方式").is_none());
                assert!(label_rect(&guest, "固定联机档案").is_none());
                assert!(label_rect(&guest, "保存为联机档案").is_none());
                assert!(label_rect(&guest, "显示端到端加密状态").is_none());
                click(&mut app, "加入房间");
                assert!(app.p2p_role.is_none());
                assert!(app.p2p_handle.is_none());

                let invite = crate::p2p::candidates::fixture_invite();
                let code = invite.encode();
                app.p2p_peer_input = code.clone();
                let guest = frame(&mut app, Vec::new());
                assert!(label_rect(&guest, "联机码无效，请核对后再试。").is_none());
                assert!(label_rect(&guest, "复制旧版联机码").is_none());
                assert!(join_plan(&app.p2p_peer_input).unwrap().direct == Some(invite));
                assert!(app.p2p_handle.is_none());

                app.p2p_role = Some(P2pRole::Host);
                app.coop_transport = CoopTransportMode::StunP2p;
                app.p2p_my_code = code.clone();
                for (key, expected) in [
                    ("复制联机码", code.clone()),
                    ("复制旧版联机码", crate::p2p::encode_peer_code_for(CoopTransportMode::StunP2p, invite.primary())),
                ] {
                    let output = click(&mut app, key);
                    assert!(output.platform_output.commands.iter().any(|command|
                        matches!(command, egui::OutputCommand::CopyText(text) if text == &expected)));
                    assert_eq!(app.p2p_my_code, code, "legacy copy must not replace the active room code");
                }
            }
        }
    }

    #[test]
    fn selecting_a_nearby_room_only_prefills_the_guest_join_step() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.coop_lobby_step = CoopLobbyStep::NearbyRooms;
        let found = "192.168.1.5:49329".parse().unwrap();
        app.select_nearby_coop_room(found);
        assert_eq!(app.coop_lobby_step, CoopLobbyStep::GuestCode);
        assert_eq!(coop_join_target(&app.p2p_peer_input), Some((CoopTransportMode::Lan, found)));
        assert!(!app.coop_lan_scanner.is_searching());
        assert!(app.p2p_role.is_none() && app.p2p_handle.is_none());

        app.coop_lobby_step = CoopLobbyStep::NearbyRooms;
        app.view = ActiveView::Dashboard;
        app.poll_coop_nearby_rooms(&ctx);
        assert_eq!(app.coop_lobby_step, CoopLobbyStep::ChooseRole);
        assert!(!app.coop_lan_scanner.is_searching());
    }

    #[test]
    fn lobby_infers_room_code_routes_and_keeps_legacy_address_support() {
        use crate::p2p::encode_peer_code_for;
        let addr = "192.168.1.20:12345".parse().unwrap();
        for mode in [CoopTransportMode::Lan, CoopTransportMode::StunP2p, CoopTransportMode::Tailscale] {
            let room_code = encode_peer_code_for(mode, addr);
            assert_eq!(coop_join_target(&format!("  {room_code} ")), Some((mode, addr)));
        }
        let legacy = encode_peer_code_for(CoopTransportMode::StunP2p, addr).replace("JBOXCOOP:", "JBOXP2P:");
        assert_eq!(coop_join_target(&legacy), Some((CoopTransportMode::StunP2p, addr)));
        for (raw, mode) in [("192.168.1.20:12345", CoopTransportMode::Lan),
                           ("100.64.11.12:12345", CoopTransportMode::Tailscale),
                           ("192.0.2.1:12345", CoopTransportMode::StunP2p)] {
            assert_eq!(coop_join_target(raw), Some((mode, raw.parse().unwrap())));
        }
        let direct = crate::p2p::candidates::fixture_invite();
        let code = direct.encode();
        assert_eq!(coop_join_target(&code), Some((CoopTransportMode::StunP2p, direct.primary())));
        assert!(contains_coop_endpoint(&format!("keeper: {code}")));
        assert!(join_plan(&code[..code.len() - 1]).is_none());
        assert_eq!(coop_join_target("JBOXLAN:malformed"), None);
        assert_eq!(coop_join_target("0.0.0.0:12345"), None);
        assert_eq!(coop_join_target("127.0.0.1:0"), None);
    }

    #[test]
    fn co_op_preset_captures_only_local_choices_and_never_room_secrets() {
        use crate::companion::RawGameState;
        use crate::p2p::{HandshakeCheckItem, PeerHandshakeSnapshot};
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx));
        let pass = HandshakeCheckItem { status: CheckStatus::Pass, summary: String::new() };
        let other = PeerHandshakeSnapshot {
            peer_addr: ([127, 0, 0, 1], 44229).into(), display_name: "Private teammate".into(),
            platform: "Linux".into(), app_version: String::new(), smapi_version: String::new(),
            rtt_ms: 0, version_check: pass.clone(), crypto_check: pass.clone(), mods_check: pass,
            safety_fingerprint: "private fingerprint".into(), mod_trust_code: String::new(), cipher_epoch: 1, encrypted: true, admitted: true,
            rejected_reason: None, remote_mods: None,
        };
        let local_saves = vec!["LocalFarm_123".into(), "OtherFarm_456".into()];
        assert!(app.current_coop_preset("Named template", &local_saves).is_none());
        assert!(app.coop_hub.admit_room_peer(P2pRole::Host, &other));
        app.p2p_role = Some(P2pRole::Host);
        app.coop_room_name = "Local room".into();
        app.coop_transport = CoopTransportMode::Lan;
        app.coop_session_mode = CoopSessionMode::Multiplayer { max_players: 6 };
        app.p2p_my_code = "JBOXLAN:SECRET_CODE".into();
        app.p2p_peer_input = "JBOXCOOP:PRIVATE_PEER_CODE".into();
        app.coop_hub.task_board.create_task("Private teammate task".into(),
            crate::coop_hub::TaskCategory::BundleTurnIn, None, "do not store".into(), "Other player");
        app.coop_hub.merge_shopping_check("Private item".into(), true, "Other player".into(), 100);
        app.profiles.active_mut().save_name = Some("LocalFarm_123".into());
        app.companion.set_fixture_live_snapshot(RawGameState {
            is_loaded: true,
            save_folder: "OtherFarm_456".into(),
            farm_name: "Remote API farm label".into(),
            ..Default::default()
        }, Instant::now());
        assert!(app.current_coop_preset("Accidental JBOXLAN:SECRET_CODE", &local_saves).is_none());
        let own = app.current_coop_preset("Named template", &local_saves).unwrap();
        assert_eq!(own.room_name, "Local room");
        assert_eq!(own.save_name, "OtherFarm_456");
        assert_eq!(own.max_players, Some(6));
        assert_eq!(own.mod_profile_id.as_deref(), Some(app.profiles.active().id.as_str()));
        assert_eq!(resolve_coop_preset_profile(&app.profiles, &own).unwrap().id, app.profiles.active().id);
        assert_eq!(own.transport_mode, "lan");
        assert!(own.target_address.is_empty() && own.default_tasks.is_empty());
        let encoded = serde_json::to_string(&own).unwrap();
        for secret in ["Private", "PRIVATE_PEER_CODE", "SECRET_CODE", "Remote API farm label", "127.0.0.1"] {
            assert!(!encoded.contains(secret), "{secret}");
        }

        app.p2p_role = Some(P2pRole::Guest);
        app.coop_room_name = other.display_name.clone();
        let guest = app.current_coop_preset("Local choice", &local_saves).unwrap();
        assert_eq!(guest.room_name, "Local choice");
        assert_eq!(guest.save_name, "LocalFarm_123");
        assert!(guest.max_players.is_none());
        assert!(!serde_json::to_string(&guest).unwrap().contains("Private teammate"));
    }

    #[test]
    fn sharing_payload_requires_current_room_consent_and_a_new_live_multiplayer_snapshot() {
        use crate::companion::{RawGameState, RawSpecialOrder};
        use crate::p2p::{HandshakeCheckItem, PeerHandshakeSnapshot};

        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx));
        let pass = HandshakeCheckItem { status: CheckStatus::Pass, summary: String::new() };
        let guest = PeerHandshakeSnapshot {
            peer_addr: ([127, 0, 0, 1], 44222).into(), display_name: "Teammate".into(),
            platform: "Linux".into(), app_version: String::new(), smapi_version: String::new(),
            rtt_ms: 0, version_check: pass.clone(), crypto_check: pass.clone(), mods_check: pass,
            safety_fingerprint: String::new(), mod_trust_code: String::new(), cipher_epoch: 1, encrypted: true, admitted: true,
            rejected_reason: None, remote_mods: None,
        };
        assert!(app.coop_hub.admit_room_peer(P2pRole::Host, &guest));
        app.coop_hub.store.share_settings.share_player_progress = true;
        app.coop_hub.store.share_settings.share_junimobox_panel = true;
        app.coop_hub.set_host_shared_info(true);

        let mut game = RawGameState {
            is_loaded: true, is_multiplayer: true,
            player_name: "Private name".into(), farm_name: "Private farm".into(),
            money: 1_234, current_location: "Private location".into(),
            special_orders: vec![RawSpecialOrder { title: "Only chosen order".into(), ..Default::default() }],
            ..Default::default()
        };
        let now = Instant::now();
        app.companion.set_fixture_live_snapshot(game.clone(), now - Duration::from_secs(5));
        assert!(app.build_local_coop_panel().is_none(), "legacy defaults do not opt in");
        app.coop_hub.local_sharing.special_orders = true;
        app.coop_hub.local_panel_granted_at = Some(now);
        assert!(app.build_local_coop_panel().is_none(), "old live snapshot cannot be shared");
        game.is_multiplayer = false;
        app.companion.set_fixture_live_snapshot(game.clone(), now);
        assert!(app.build_local_coop_panel().is_none(), "single-player save cannot be shared");
        game.is_multiplayer = true;
        app.companion.set_fixture_live_snapshot(game, now);
        let orders_only = app.build_local_coop_panel().unwrap();
        assert!(orders_only.save_name.is_empty() && orders_only.progress.is_none());
        let encoded = crate::coop_hub::CoopHubMessage::RoomSharedPanel(orders_only).encode().unwrap();
        let encoded = std::str::from_utf8(&encoded).unwrap();
        assert!(encoded.contains("Only chosen order"));
        assert!(!encoded.contains("Private"));
        app.coop_hub.local_sharing.special_orders = false;
        app.coop_hub.local_sharing.player_progress = true;
        let progress_only = app.build_local_coop_panel().unwrap();
        assert_eq!(progress_only.save_name, "Private farm");
        assert_eq!(progress_only.progress.unwrap().money, 1_234);
        assert!(progress_only.panel.is_none());
        app.companion.connected = false;
        assert!(app.build_local_coop_panel().is_none());
        app.clear_coop_room();
        assert!(!app.coop_hub.local_sharing.any_panel_content());
        assert!(!app.coop_hub.room_shared_info_enabled());
    }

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
        let label = i18n::localize_str("共享进度");
        assert!(!has_text(&render(&mut app), label.as_ref()));

        let pass = HandshakeCheckItem { status: CheckStatus::Pass, summary: String::new() };
        let mut guest = PeerHandshakeSnapshot {
            peer_addr: ([127, 0, 0, 1], 44001).into(),
            display_name: "Fixture".into(),
            platform: String::new(), app_version: String::new(), smapi_version: String::new(),
            rtt_ms: 0, version_check: pass.clone(), crypto_check: pass.clone(), mods_check: pass,
            safety_fingerprint: String::new(), mod_trust_code: String::new(), cipher_epoch: 1,
            encrypted: true, admitted: false, rejected_reason: None, remote_mods: None,
        };
        assert!(!can_present_coop_admission(&guest));
        assert!(!has_text(&render(&mut app), i18n::localize_str("放行加入").as_ref()));
        guest.remote_mods = Some(Vec::new());
        assert!(can_present_coop_admission(&guest));
        app.coop_peers.push(guest.clone());
        assert!(has_text(&render(&mut app), i18n::localize_str("放行加入").as_ref()));
        let mut mismatched = guest.clone();
        mismatched.version_check.status = CheckStatus::Fail;
        assert!(!can_present_coop_admission(&mismatched));
        mismatched.version_check.status = CheckStatus::Pass;
        mismatched.rejected_reason = Some("Refused".into());
        assert!(!can_present_coop_admission(&mismatched));
        assert!(!app.coop_hub.admit_room_peer(P2pRole::Host, &guest));
        assert!(!has_text(&render(&mut app), label.as_ref()));
        guest.admitted = true;
        assert!(app.coop_hub.admit_room_peer(P2pRole::Host, &guest));
        assert!(has_text(&render(&mut app), label.as_ref()));
        #[cfg(unix)]
        {
            // The same room page must offer a way back after an unanswered
            // notice, not claim success or require restarting the game.
            app.smapi_proc = Some(SmapiProcess::spawn_test_child().unwrap());
            let pid = app.smapi_proc.as_ref().unwrap().pid();
            let expired = Instant::now() - Duration::from_secs(6);
            app.coop_hub.begin_host_notice(pid, expired);
            let scene = render(&mut app);
            app.smapi_proc.as_mut().unwrap().stop();
            app.smapi_proc = None;
            assert!(has_text(&scene, "Start notice confirmed: 0/1"));
            assert!(has_text(&scene, "Notify again"));
            assert!(!has_text(&scene, "Start notice sent."));
        }
        app.clear_coop_room();
        assert!(!has_text(&render(&mut app), label.as_ref()));
    }

    #[test]
    fn connected_guest_has_one_room_header_and_three_clear_sections() {
        use crate::p2p::{HandshakeCheckItem, PeerHandshakeSnapshot};

        fn text_rects(shapes: &[egui::epaint::ClippedShape], label: &str) -> Vec<egui::Rect> {
            fn collect(shape: &egui::Shape, label: &str, out: &mut Vec<egui::Rect>) {
                match shape {
                    egui::Shape::Text(text) if text.galley.text() == label => {
                        out.push(text.galley.rect.translate(text.pos.to_vec2()));
                    }
                    egui::Shape::Vec(shapes) => {
                        for shape in shapes { collect(shape, label, out); }
                    }
                    _ => {}
                }
            }
            let mut result = Vec::new();
            for clipped in shapes { collect(&clipped.shape, label, &mut result); }
            result
        }

        for locale in [AppLang::ZhHans, AppLang::En] {
            for width in [520.0, 920.0] {
                let ctx = egui::Context::default();
                let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
                i18n::set_active_lang(locale);
                app.p2p_role = Some(P2pRole::Guest);
                app.p2p_my_code = "JBOX test room".into();
                app.p2p_status = "Technical handshake state".into();
                app.p2p_nat_label = "Technical NAT address".into();
                let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 950.0));
                let frame = |app: &mut JunimoApp, events| ctx.run(egui::RawInput {
                    screen_rect: Some(viewport), events, ..Default::default()
                }, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.render_p2p_view(ui));
                });
                let present = |scene: &egui::FullOutput, key: &str| !text_rects(&scene.shapes, i18n::localize_str(key).as_ref()).is_empty();
                let before = frame(&mut app, Vec::new());
                assert!(present(&before, "好友模式") && present(&before, "正在连接房间…"), "{locale:?} {width}");
                assert!(!present(&before, "房主联机码"));
                assert!(!present(&before, "复制联机码") && !present(&before, "房间码")
                    && !present(&before, "队友通过加密握手后，房间协作会在这里自动显示。")
                    && !present(&before, "已加入房间"));
                assert!(present(&before, "连接详情") && !present(&before, "Technical NAT address")
                    && !present(&before, "Technical handshake state"));

                let pass = HandshakeCheckItem { status: CheckStatus::Pass, summary: "Test trust info".into() };
                let host = PeerHandshakeSnapshot {
                    peer_addr: ([127, 0, 0, 1], 44111).into(),
                    display_name: "Fixture host".into(),
                    platform: "Linux".into(), app_version: "4.3".into(), smapi_version: "4.3".into(),
                    rtt_ms: 2, version_check: pass.clone(), crypto_check: pass.clone(), mods_check: pass,
                    safety_fingerprint: "fixture-fingerprint".into(), mod_trust_code: String::new(), cipher_epoch: 1,
                    encrypted: true, admitted: true, rejected_reason: None, remote_mods: Some(Vec::new()),
                };
                assert!(app.coop_hub.admit_room_peer(P2pRole::Guest, &host));
                app.coop_selected_peer = Some(host.peer_addr);
                app.coop_peers.push(host);
                app.p2p_connected_hint = Some("Fixture game join address".into());
                app.peer_mods = Some(vec![PeerModSummary {
                    unique_id: "fixture.missing".into(), name: "Fixture Mod".into(),
                    version: "1.0".into(), nexus_id: None, content_hash: "fixture".into(),
                }]);

                let connected = frame(&mut app, Vec::new());
                assert!(present(&connected, "已加入房间"));
                assert!(present(&connected, "保存为联机档案"));
                assert!(present(&connected, "启动星露谷"));
                assert!(!present(&before, "启动星露谷"));
                assert!(!present(&connected, "好友模式") && !present(&connected, "复制联机码"));
                assert!(!present(&connected, "房间协作")
                    && !present(&connected, "今日分工 / 献祭分配板")
                    && !present(&connected, "连接详情")
                    && !present(&connected, "进阶审计"));
                let mut nav = Vec::new();
                for title in ["分工", "共享进度", "成员"] {
                    let rects = text_rects(&connected.shapes, i18n::localize_str(title).as_ref());
                    assert_eq!(rects.len(), 1, "{locale:?} {width}: {title}");
                    let rect = rects[0];
                    assert!(viewport.contains_rect(rect));
                    assert!(nav.iter().all(|other| !rect.intersects(*other)));
                    nav.push(rect);
                }
                let click = |app: &mut JunimoApp, pos| {
                    let event = |pressed| egui::Event::PointerButton {
                        pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
                    };
                    frame(app, vec![egui::Event::PointerMoved(pos), event(true), event(false)])
                };
                let save_rect = text_rects(&connected.shapes, i18n::localize_str("保存为联机档案").as_ref())[0];
                assert!(viewport.contains_rect(save_rect));
                let before = app.coop_hub.store.presets.len();
                let open = click(&mut app, save_rect.center());
                assert!(present(&open, "联机档案名称"));
                assert_eq!(app.coop_hub.store.presets.len(), before);
                click(&mut app, save_rect.center());
                let progress = click(&mut app, nav[1].center());
                assert!(present(&progress, "此房间未启用个人信息分享。"));
                assert!(present(&progress, "+ 加入共享清单"));
                assert!(!present(&progress, "农场、游戏日期与玩家进度"));
                let host = app.coop_peers[0].peer_addr;
                app.coop_hub.receive_room_message(P2pRole::Guest, host,
                    crate::coop_hub::CoopHubMessage::RoomSharedInfo { enabled: true });
                let progress = frame(&mut app, Vec::new());
                assert!(!present(&progress, "此房间未启用个人信息分享。"));
                assert!(present(&progress, "+ 加入共享清单"));
                assert!(!app.coop_hub.local_sharing.any_panel_content());
                let choice = text_rects(&progress.shapes, i18n::localize_str("进行中的特别任务").as_ref())[0];
                assert!(viewport.contains_rect(choice));
                click(&mut app, choice.center());
                assert!(app.coop_hub.local_sharing.special_orders);
                assert!(!app.coop_hub.local_sharing.player_progress);
                click(&mut app, choice.center());
                assert!(!app.coop_hub.local_sharing.any_panel_content());
                let members = click(&mut app, nav[2].center());
                assert!(app.coop_hub_panel.is_members_tab(), "{locale:?} {width}");
                assert!(present(&members, "连接详情") && present(&members, "进阶审计")
                    && present(&members, "Mod 差异") && present(&members, "正在查看 Mod")
                    && !present(&members, "查看 Mod 差异"));
                let left = text_rects(&members.shapes, i18n::localize_str("成员确认").as_ref())[0];
                let right = text_rects(&members.shapes, i18n::localize_str("模组一致性").as_ref())[0];
                if width > 700.0 {
                    assert!(right.left() > left.right() && (right.top() - left.top()).abs() < 4.0);
                } else {
                    assert!(right.top() > left.bottom() && (right.left() - left.left()).abs() < 4.0);
                }
                assert!(!present(&members, "房主联机码"));

                let mut stale = app.coop_peers[0].clone();
                stale.admitted = false;
                stale.display_name = "Rejected extra".into();
                stale.peer_addr.set_port(44112);
                stale.rejected_reason = Some("Fixture refusal".into());
                app.coop_peers.push(stale);
                app.p2p_role = Some(P2pRole::Host);
                app.coop_session_mode = CoopSessionMode::Duo;
                let duo = frame(&mut app, Vec::new());
                let left = text_rects(&duo.shapes, i18n::localize_str("成员确认").as_ref())[0];
                let below = text_rects(&duo.shapes, i18n::localize_str("模组一致性").as_ref())[0];
                assert!(below.top() > left.bottom() && (below.left() - left.left()).abs() < 4.0);
                assert!(!present(&duo, "Rejected extra (Linux)")
                    && !present(&duo, "正在查看 Mod") && !present(&duo, "查看 Mod 差异"));
                app.coop_session_mode = CoopSessionMode::Multiplayer { max_players: 3 };
                let group = frame(&mut app, Vec::new());
                assert!(present(&group, "Rejected extra (Linux)") && present(&group, "正在查看 Mod"));

                app.clear_coop_room();
                app.p2p_role = Some(P2pRole::Host);
                app.coop_transport = CoopTransportMode::StunP2p;
                app.p2p_my_code = "Synthetic host room code".into();
                let setup = frame(&mut app, Vec::new());
                assert!(present(&setup, "房间码") && present(&setup, "复制联机码")
                    && !present(&setup, "房主联机码") && !present(&setup, "添加好友码:"));
                assert!(!present(&members, "自动检测房间内每位玩家是否安装了 CJB 作弊菜单、物品生成器、TimeSpeed、无限体力、骷髅洞穴电梯等作弊/辅助 Mod，以及是否触发过 JunimoBOX 内置上帝模式。"));
            }
        }
    }


    #[test]
    fn mod_repairs_do_not_treat_installed_disabled_or_mismatched_mods_as_missing() {
        assert_eq!(classify_coop_local_mod("1.0", []), CoopLocalMod::Missing);
        assert_eq!(classify_coop_local_mod("1.0", [("local-folder", "1.0", false)]),
            CoopLocalMod::Disabled("local-folder"));
        assert_eq!(classify_coop_local_mod("1.0", [("older-folder", "0.9", false)]),
            CoopLocalMod::VersionMismatch("0.9"));
        assert_eq!(classify_coop_local_mod("1.0", [("active-folder", "1.0", true)]),
            CoopLocalMod::NeedsManualReview);
        assert_eq!(classify_coop_local_mod("1.0", [("one", "1.0", false), ("two", "1.0", false)]),
            CoopLocalMod::NeedsManualReview);
    }

}
