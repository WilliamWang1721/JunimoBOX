//! Room-scoped launch requests. Remote packets are only a notification;
//! they never describe a command or an installation to run.
use super::*;
use std::net::SocketAddr;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LaunchGate {
    Blocked,
    ReviewMods,
    Ready,
}

fn evaluate_launch_gate(
    peers: impl IntoIterator<Item = Option<(CheckStatus, bool)>>,
) -> LaunchGate {
    let mut found = false;
    let mut all_verified = true;
    for peer in peers {
        let Some((version, mods_verified)) = peer else { return LaunchGate::Blocked; };
        if matches!(version, CheckStatus::Fail | CheckStatus::Pending) {
            return LaunchGate::Blocked;
        }
        all_verified &= version == CheckStatus::Pass && mods_verified;
        found = true;
    }
    match (found, all_verified) {
        (false, _) => LaunchGate::Blocked,
        (true, true) => LaunchGate::Ready,
        _ => LaunchGate::ReviewMods,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct FollowScope {
    room_member_token: String,
    game_dir: PathBuf,
    profile_id: String,
}

#[derive(Default)]
pub(super) struct CoopGameLaunchUi {
    follow: Option<FollowScope>,
    host_prompt: Option<(SocketAddr, String, Instant)>,
    manual_warning: bool,
    guest_join_port: Option<std::num::NonZeroU16>,
    clipboard: Option<arboard::Clipboard>,
    copied_join_port: Option<std::num::NonZeroU16>,
}

impl JunimoApp {
    fn coop_launch_peers(&self) -> Vec<SocketAddr> {
        match self.p2p_role {
            Some(P2pRole::Guest) => self.coop_hub.room_host().into_iter().collect(),
            Some(P2pRole::Host) => self.coop_hub.room_peers().collect(),
            None => Vec::new(),
        }
    }

    fn coop_launch_gate(&self, verify_mods: bool) -> LaunchGate {
        evaluate_launch_gate(self.coop_launch_peers().into_iter().map(|target| {
            self.coop_peers.iter().find(|peer| peer.peer_addr == target && peer.can_share_room()
                && peer.rejected_reason.is_none())
                .map(|peer| (peer.version_check.status,
                    verify_mods && self.coop_launch_mods_verified_for_peer(peer)))
        }))
    }

    fn coop_follow_scope(&self) -> Option<FollowScope> {
        if self.p2p_role != Some(P2pRole::Guest) {
            return None;
        }
        Some(FollowScope {
            room_member_token: self.coop_hub.room_guest_consent_token()?.to_owned(),
            game_dir: self.paths.game_dir.clone()?,
            profile_id: self.profiles.active_profile_id.clone(),
        })
    }

    pub(super) fn poll_coop_game_launch(&mut self) {
        if let (Some(role), Some(handle)) = (self.p2p_role, &self.p2p_handle) {
            let pid = self.smapi_proc.as_ref().map(|process| process.pid());
            for frame in self.coop_hub.poll_launch_frames(role, pid, Instant::now()) {
                handle.send_launch_frame(frame);
            }
        }
        let token = self.coop_hub.room_guest_consent_token();
        let active_scope = self.coop_follow_scope();
        if self.coop_game_launch.follow != active_scope {
            self.coop_game_launch.follow = None;
        }
        if self.coop_game_launch.host_prompt.as_ref().is_some_and(|(host, room_token, time)| {
            Some(*host) != self.coop_hub.room_host() || Some(room_token.as_str()) != token
                || time.elapsed() >= Duration::from_secs(45)
        }) {
            self.coop_game_launch.host_prompt = None;
        }
        let Some(host) = self.coop_hub.take_recent_host_launch() else { return; };
        if self.p2p_role != Some(P2pRole::Guest) || self.p2p_handle.is_none()
            || self.coop_launch_gate(false) == LaunchGate::Blocked
            || self.is_game_running_any()
        {
            return;
        }

        if self.coop_game_launch.follow.is_some() && self.coop_launch_gate(true) == LaunchGate::Ready
            && !self.exit_gate.closing && self.exit_gate.pending.is_none()
            && self.start_local_coop_game()
        {
            // One explicit opt-in authorizes one successful launch in this
            // room, not arbitrarily many restarts by a remote host.
            self.coop_game_launch.follow = None;
            return;
        }

        if let Some(room_token) = self.coop_hub.room_guest_consent_token() {
            let new_prompt = self.coop_game_launch.host_prompt.is_none();
            self.coop_game_launch.host_prompt = Some((host, room_token.to_owned(), Instant::now()));
            if new_prompt {
                self.set_status(i18n::localize_str("房主已打开联机存档。可在联机页面启动游戏。"), false);
            }
        }
    }

    pub(super) fn set_coop_guest_join_port(&mut self, port: u16) {
        // Only the local guest worker's successful loopback bind supplies this
        // port through EndpointReady; no address or invitation text is parsed.
        self.coop_game_launch.copied_join_port = None;
        self.coop_game_launch.guest_join_port = if self.p2p_role == Some(P2pRole::Guest) {
            std::num::NonZeroU16::new(port)
        } else {
            None
        };
    }

    fn coop_guest_join_address(&self) -> Option<String> {
        if self.p2p_role != Some(P2pRole::Guest) || self.p2p_handle.is_none()
            || self.coop_launch_gate(false) == LaunchGate::Blocked
        {
            return None;
        }
        let local_port = self.coop_game_launch.guest_join_port?;
        Some(SocketAddr::from(([127, 0, 0, 1], local_port.get())).to_string())
    }

    fn copy_coop_guest_join_address(&mut self) {
        let Some(address) = self.coop_guest_join_address() else { return; };
        let copied = match self.coop_game_launch.clipboard.as_mut() {
            Some(clipboard) => clipboard.set_text(address.clone()).is_ok(),
            None => match arboard::Clipboard::new() {
                Ok(mut clipboard) => {
                    let copied = clipboard.set_text(address.clone()).is_ok();
                    self.coop_game_launch.clipboard = Some(clipboard);
                    copied
                }
                Err(_) => false,
            },
        };
        self.coop_game_launch.copied_join_port =
            if copied { self.coop_game_launch.guest_join_port } else { None };
        if copied {
            self.set_status(i18n::localize_str("已复制游戏加入地址。"), false);
        } else {
            let message = i18n::localize_str("无法写入剪贴板，请手动输入游戏加入地址。");
            self.set_status(format!("{message} {address}"), true);
        }
    }

    fn start_local_coop_game(&mut self) -> bool {
        // Re-check immediately before invoking the existing local launcher.
        if self.p2p_handle.is_none() || self.coop_launch_gate(false) == LaunchGate::Blocked
            || self.exit_gate.closing || self.exit_gate.pending.is_some()
        {
            return false;
        }
        if self.is_game_running_any() || self.pending_second_launch_at.is_some() {
            self.set_status(i18n::localize_str("星露谷已在运行。"), false);
            return false;
        }
        let is_host = self.p2p_role == Some(P2pRole::Host);
        let previous_view = self.view;
        self.start_embedded_smapi();
        if self.smapi_proc.is_none() {
            return false;
        }
        self.view = previous_view;
        self.coop_game_launch.host_prompt = None;
        self.coop_game_launch.manual_warning = false;
        // Having a SMAPI process is not proof that the host opened a save.
        // A guest may copy this room's already-bound game join address.
        if !is_host {
            self.coop_game_launch.follow = None;
            self.copy_coop_guest_join_address();
        }
        true
    }

    fn render_coop_host_confirm_load(&mut self, ui: &mut egui::Ui) {
        let Some(process) = &self.smapi_proc else { return; };
        let now = Instant::now();
        let label = if let Some(progress) = self.coop_hub.host_notice_progress(now) {
            ui.label(i18n::localize_str("确认收到启动提示：{count}/{total}")
                .replace("{count}", &progress.received.to_string())
                .replace("{total}", &progress.total.to_string()));
            if !progress.can_retry { return; }
            ui.weak(i18n::localize_str("旧版可能无法确认，成员仍可手动启动游戏。").as_ref());
            "再次通知"
        } else {
            ui.label(i18n::localize_str("在游戏中选择「合作 → 主持」，打开所选存档，再通知成员。").as_ref());
            "存档已打开，通知成员"
        };
        let allow = self.p2p_role == Some(P2pRole::Host) && self.p2p_handle.is_some()
            && self.coop_launch_gate(false) != LaunchGate::Blocked;
        if ui.add_enabled_ui(allow, |ui| pixel_chip_button(ui, label, PixelBtnStyle::Gold)).inner.clicked() {
            self.coop_hub.begin_host_notice(process.pid(), now);
            ui.ctx().request_repaint();
        }
    }

    pub(super) fn render_coop_game_launch(&mut self, ui: &mut egui::Ui) {
        let available = self.p2p_handle.is_some() && self.coop_launch_gate(false) != LaunchGate::Blocked;
        let already_open = self.smapi_proc.is_some() || self.smapi_proc_second.is_some()
            || self.pending_second_launch_at.is_some();
        let is_host = self.p2p_role == Some(P2pRole::Host);
        stardew_panel(ui, |ui| {
            if self.coop_game_launch.host_prompt.is_some() {
                pixel_badge(ui, "房主已打开联机存档", JUNIMO_SOFT, JUNIMO_LO);
            }
            let launch_width = ui.available_width().min(235.0);
            if ui.add_enabled_ui(available && !already_open, |ui| {
                pixel_button_sized(ui, "启动星露谷", PixelBtnStyle::Green, egui::vec2(launch_width, 45.0))
            }).inner.clicked() {
                match self.coop_launch_gate(true) {
                    LaunchGate::Ready => { self.start_local_coop_game(); }
                    LaunchGate::ReviewMods => self.coop_game_launch.manual_warning = true,
                    LaunchGate::Blocked => {}
                }
            }
            if already_open {
                ui.weak(i18n::localize_str("星露谷已在运行。").as_ref());
            } else if !available {
                self.coop_game_launch.manual_warning = false;
                ui.weak(i18n::localize_str("需要已验证且兼容的联机连接才能启动。").as_ref());
            }

            if is_host {
                self.render_coop_host_confirm_load(ui);
            } else if let Some(address) = self.coop_guest_join_address() {
                if self.coop_game_launch.copied_join_port.is_some()
                    && self.coop_game_launch.copied_join_port == self.coop_game_launch.guest_join_port
                {
                    ui.weak(i18n::localize_str("已复制游戏加入地址。").as_ref());
                }
                ui.weak(i18n::localize_str("在星露谷选择「合作 → 加入局域网游戏」，粘贴加入地址。").as_ref());
                ui.add(egui::Label::new(address).selectable(true));
                if pixel_chip_button(ui, "复制游戏加入地址", PixelBtnStyle::Parchment).clicked() {
                    self.copy_coop_guest_join_address();
                }
            }
            if self.coop_game_launch.manual_warning {
                stardew_card(ui, HONEY_SOFT, WOOD_BORDER, |ui| {
                    ui.label(i18n::localize_str("模组或版本尚未确认一致。继续可能无法加入游戏。").as_ref());
                    ui.horizontal_wrapped(|ui| {
                        if pixel_chip_button(ui, "仍然启动", PixelBtnStyle::Gold).clicked() {
                            self.coop_game_launch.manual_warning = false;
                            self.start_local_coop_game();
                        }
                        if pixel_chip_button(ui, "取消", PixelBtnStyle::Parchment).clicked() {
                            self.coop_game_launch.manual_warning = false;
                        }
                    });
                });
            }
            if self.coop_game_launch.host_prompt.is_some()
                && pixel_chip_button(ui, "稍后", PixelBtnStyle::Parchment).clicked()
            {
                self.coop_game_launch.host_prompt = None;
            }

            if let Some(scope) = self.coop_follow_scope().filter(|_| available && !already_open) {
                let mut enabled = self.coop_game_launch.follow.as_ref() == Some(&scope);
                let help = i18n::localize_str("仅在这个房间内生效一次。模组未确认一致时仍会先询问。");
                if ui.checkbox(&mut enabled, i18n::localize_str("下次随房主启动（仅本房间）").as_ref())
                    .on_hover_text(help.as_ref()).changed()
                {
                    self.coop_game_launch.follow = enabled.then_some(scope);
                }
                ui.weak(help.as_ref());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_guest_local_worker_port_can_feed_address_copy() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx));
        app.p2p_connected_hint = Some("192.0.2.55:24642".into());
        app.p2p_my_code = "JBOXLAN:do-not-use".into();
        app.p2p_role = Some(P2pRole::Host);
        app.set_coop_guest_join_port(24_643);
        assert!(app.coop_game_launch.guest_join_port.is_none());
        app.p2p_role = Some(P2pRole::Guest);
        app.set_coop_guest_join_port(0);
        assert!(app.coop_game_launch.guest_join_port.is_none());
        app.set_coop_guest_join_port(49_100);
        assert_eq!(app.coop_game_launch.guest_join_port.unwrap().get(), 49_100);
        assert!(app.coop_guest_join_address().is_none(), "no admitted live room");
        app.clear_coop_room();
        assert!(app.coop_game_launch.guest_join_port.is_none());
    }

    #[test]
    fn only_verified_connection_is_eligible_and_mod_mismatch_needs_confirmation() {
        assert_eq!(evaluate_launch_gate([]), LaunchGate::Blocked);
        assert_eq!(evaluate_launch_gate([None]), LaunchGate::Blocked);
        assert_eq!(evaluate_launch_gate([Some((CheckStatus::Fail, true))]), LaunchGate::Blocked);
        assert_eq!(evaluate_launch_gate([Some((CheckStatus::Pending, true))]), LaunchGate::Blocked);
        assert_eq!(evaluate_launch_gate([Some((CheckStatus::Pass, false))]), LaunchGate::ReviewMods);
        assert_eq!(evaluate_launch_gate([Some((CheckStatus::Warn, true))]), LaunchGate::ReviewMods);
        assert_eq!(evaluate_launch_gate([Some((CheckStatus::Pass, true))]), LaunchGate::Ready);
        assert_eq!(evaluate_launch_gate([
            Some((CheckStatus::Pass, true)), Some((CheckStatus::Pass, false)),
        ]), LaunchGate::ReviewMods);
        assert!(CoopGameLaunchUi::default().follow.is_none());
    }
}
