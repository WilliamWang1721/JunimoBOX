//! Room-scoped retry policy and app controller. The policy never changes
//! transport; the controller may only offer a local, opt-in alternative.

use crate::p2p::candidates::DirectInvite;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

const ATTEMPT_TIMEOUT: Duration = Duration::from_secs(30);
const APPROVAL_HELP_AFTER: Duration = Duration::from_secs(30);
const MAX_RETRIES: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RetryRoute {
    DirectP2p,
    Lan,
    Tailscale,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RetryTarget {
    /// Increment for a new room/peer choice even if the endpoint is unchanged.
    pub(super) room_generation: u64,
    pub(super) peer: Option<SocketAddr>,
    pub(super) route: RetryRoute,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct RetryAttempt {
    pub(super) target: RetryTarget,
    /// Zero is the original attempt; the next two attempts are bounded retries.
    pub(super) ordinal: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum RetryProgress {
    Connecting,
    Handshaking,
    CheckingMods,
    WaitingForHost,
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RetryFailure {
    TransportUnavailable,
    HandshakeStalled,
    HostApprovalPending,
    VerifiedPeerStalled,
    HostDeclined,
    IncompatibleVersion,
    IntegrityRejected,
    ConsentRequired,
    Stopped,
}

impl RetryFailure {
    fn is_transient(self) -> bool {
        matches!(self, Self::TransportUnavailable | Self::HandshakeStalled)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RetryAction {
    None,
    /// Try the exact same room/peer and direct mode, without a status popup.
    Retry(RetryAttempt),
    /// UI may ask whether to switch; it must await an affirmative response.
    OfferTailscale { target: RetryTarget, reason: RetryFailure },
    ShowHelp { target: RetryTarget, reason: RetryFailure },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Idle,
    Attempting {
        attempt: RetryAttempt,
        started: Instant,
        progress: RetryProgress,
    },
    Backoff {
        attempt: RetryAttempt,
        failed: Instant,
    },
    WaitingForHost {
        attempt: RetryAttempt,
        since: Instant,
        help_shown: bool,
    },
}

pub(super) struct CoopRetry {
    state: State,
}

impl Default for CoopRetry {
    fn default() -> Self {
        Self { state: State::Idle }
    }
}

impl CoopRetry {
    /// Only call for an explicit start/join (or an explicit manual retry), not
    /// for automatic attempts; those are returned by `poll` with their own token.
    pub(super) fn start(&mut self, target: RetryTarget, now: Instant) -> RetryAttempt {
        let attempt = RetryAttempt { target, ordinal: 0 };
        self.state = State::Attempting { attempt, started: now, progress: RetryProgress::Connecting };
        attempt
    }

    pub(super) fn cancel(&mut self) {
        self.state = State::Idle;
    }

    /// Record only verified forward progress. Repeated packets do not refresh
    /// the attempt's absolute deadline. Host consent waiting is deliberately
    /// distinct, so retries cannot turn a pending admission into a new request.
    pub(super) fn progress(&mut self, token: RetryAttempt, next: RetryProgress, now: Instant) {
        match self.state {
            State::Attempting { attempt, started, progress } if attempt == token && next > progress => {
                self.state = match next {
                    RetryProgress::Ready => State::Idle,
                    RetryProgress::WaitingForHost => State::WaitingForHost {
                        attempt, since: now, help_shown: false,
                    },
                    _ => State::Attempting { attempt, started, progress: next },
                };
            }
            State::Backoff { attempt, .. } if attempt == token => {
                // A verified reply can arrive while the retry timer is pending.
                // Do not restart a now-ready peer or withdraw a real join request.
                match next {
                    RetryProgress::Ready => self.cancel(),
                    RetryProgress::WaitingForHost => self.state = State::WaitingForHost {
                        attempt, since: now, help_shown: false,
                    },
                    _ => {}
                }
            }
            State::WaitingForHost { attempt, .. } if attempt == token && next == RetryProgress::Ready => {
                self.cancel();
            }
            _ => {}
        }
    }

    pub(super) fn on_failure(&mut self, token: RetryAttempt, reason: RetryFailure, now: Instant) -> RetryAction {
        match self.state {
            State::Attempting { attempt, progress: RetryProgress::CheckingMods, .. }
                if attempt == token && reason.is_transient() =>
            {
                // The existing endpoint has already proven a session key.
                // Reopening its address could silently replace that identity.
                self.cancel();
                return Self::terminal_help(token.target, RetryFailure::VerifiedPeerStalled);
            }
            State::Attempting { attempt, .. } if attempt == token => {}
            State::Backoff { attempt, .. } if attempt == token && !reason.is_transient() => {}
            State::WaitingForHost { attempt, .. } if attempt == token => {
                if reason == RetryFailure::HostApprovalPending {
                    return RetryAction::None;
                }
                self.cancel();
                return Self::terminal_help(token.target, reason);
            }
            _ => return RetryAction::None,
        }

        if reason.is_transient() && token.target.route == RetryRoute::DirectP2p {
            if token.ordinal < MAX_RETRIES {
                self.state = State::Backoff { attempt: token, failed: now };
                return RetryAction::None;
            }
            self.cancel();
            return RetryAction::OfferTailscale { target: token.target, reason };
        }

        if reason == RetryFailure::HostApprovalPending {
            self.progress(token, RetryProgress::WaitingForHost, now);
            return RetryAction::None;
        }
        self.cancel();
        Self::terminal_help(token.target, reason)
    }

    pub(super) fn poll(&mut self, now: Instant) -> RetryAction {
        match self.state {
            State::Attempting { attempt, started, progress }
                if now.saturating_duration_since(started) >= ATTEMPT_TIMEOUT =>
            {
                let reason = match progress {
                    RetryProgress::Connecting => RetryFailure::TransportUnavailable,
                    _ => RetryFailure::HandshakeStalled,
                };
                self.on_failure(attempt, reason, now)
            }
            State::Backoff { attempt, failed }
                if now.saturating_duration_since(failed) >= Duration::from_secs(u64::from(attempt.ordinal) + 1) =>
            {
                let attempt = RetryAttempt { ordinal: attempt.ordinal + 1, ..attempt };
                self.state = State::Attempting { attempt, started: now, progress: RetryProgress::Connecting };
                RetryAction::Retry(attempt)
            }
            State::WaitingForHost { attempt, since, help_shown: false }
                if now.saturating_duration_since(since) >= APPROVAL_HELP_AFTER =>
            {
                self.state = State::WaitingForHost { attempt, since, help_shown: true };
                RetryAction::ShowHelp { target: attempt.target, reason: RetryFailure::HostApprovalPending }
            }
            _ => RetryAction::None,
        }
    }

    fn terminal_help(target: RetryTarget, reason: RetryFailure) -> RetryAction {
        match reason {
            RetryFailure::Stopped => RetryAction::None,
            _ => RetryAction::ShowHelp { target, reason },
        }
    }
}

use super::{
    ActiveView, CheckStatus, CoopStartConfig, CoopTransportMode, JunimoApp,
    NatType, P2pRole, PeerHandshakeSnapshot, PixelBtnStyle, PixelIcon, i18n,
    p2p_view::CoopLobbyStep, pixel_button,
};
use crate::theme::{ClassicModalSpec, classic_modal};

impl From<CoopTransportMode> for RetryRoute {
    fn from(transport: CoopTransportMode) -> Self {
        match transport {
            CoopTransportMode::StunP2p => Self::DirectP2p,
            CoopTransportMode::Lan => Self::Lan,
            CoopTransportMode::Tailscale => Self::Tailscale,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RetryNotice {
    target: RetryTarget,
    role: P2pRole,
    reason: RetryFailure,
    offer_tailscale: bool,
    symmetric_nat_hint: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RecoveryChoice {
    Retry,
    Tailscale,
    Dismiss,
}

#[derive(Default)]
pub(super) struct CoopRecovery {
    policy: CoopRetry,
    launch: Option<CoopStartConfig>,
    // Retain the exact room identity for retries; never re-read edited text or
    // turn a versioned invite into a legacy single-address AddPeer command.
    direct: Option<DirectInvite>,
    selected: Option<SocketAddr>,
    current: Option<RetryAttempt>,
    generation: u64,
    notice: Option<RetryNotice>,
    // Only existing STUN evidence from the current worker. A timeout alone
    // tells us nothing about NAT, and retries may observe a changed network.
    attempt_nat: Option<NatType>,
    pub(super) guest_tailscale_access: bool,
}

impl CoopRecovery {
    pub(super) fn reset(&mut self) {
        if let Some(attempt) = self.current {
            let _ = self.policy.on_failure(attempt, RetryFailure::Stopped, Instant::now());
        }
        self.policy.cancel();
        self.launch = None;
        self.direct = None;
        self.selected = None;
        self.current = None;
        self.generation = self.generation.wrapping_add(1);
        self.notice = None;
        self.attempt_nat = None;
        self.guest_tailscale_access = false;
    }

    pub(super) fn notice_open(&self) -> bool {
        self.notice.is_some()
    }

    fn start(&mut self, config: CoopStartConfig, peer: Option<SocketAddr>, now: Instant) {
        let attempt = self.policy.start(RetryTarget {
            room_generation: self.generation,
            peer,
            route: config.transport.into(),
        }, now);
        self.launch = Some(config);
        self.current = Some(attempt);
    }

    fn send_action(&mut self, action: RetryAction) {
        let (target, reason, offer_tailscale) = match action {
            RetryAction::OfferTailscale { target, reason } => (target, reason, true),
            RetryAction::ShowHelp { target, reason } => (target, reason, false),
            _ => return,
        };
        if let Some(role) = self.launch.as_ref().map(|config| config.role) {
            let symmetric_nat_hint = offer_tailscale
                && target.route == RetryRoute::DirectP2p
                && reason.is_transient()
                && self.attempt_nat == Some(NatType::SymmetricHard);
            self.notice = Some(RetryNotice { target, role, reason, offer_tailscale, symmetric_nat_hint });
        }
    }

    fn progress(&mut self, attempt: RetryAttempt, next: RetryProgress, now: Instant) {
        self.policy.progress(attempt, next, now);
        if next == RetryProgress::Ready
            && self.notice.is_some_and(|notice| notice.target == attempt.target
                && (notice.reason.is_transient() || notice.reason == RetryFailure::HostApprovalPending))
        {
            self.notice = None;
        }
    }

    fn fail(&mut self, attempt: RetryAttempt, reason: RetryFailure, now: Instant) {
        let action = self.policy.on_failure(attempt, reason, now);
        self.send_action(action);
    }

    fn is_silent_retry_pending(&self) -> bool {
        matches!(self.policy.state, State::Backoff { .. })
    }

    fn current_peer(&self, peer: SocketAddr) -> Option<RetryAttempt> {
        self.current.filter(|attempt| self.selected.or(attempt.target.peer) == Some(peer))
    }

    fn select_direct_peer(&mut self, peer: SocketAddr) {
        // The worker emits no provisional snapshots: the first matching
        // snapshot follows a verified reply. Never switch on a later event.
        if self.selected.is_none() && self.direct.is_some_and(|invite| invite.includes(peer)) {
            self.selected = Some(peer);
        }
    }

    pub(super) fn direct_stage(&self) -> Option<&'static str> {
        self.direct?;
        match self.policy.state {
            State::Attempting { progress: RetryProgress::CheckingMods, .. } => Some("正在核对模组…"),
            State::Attempting { .. } if self.selected.is_some() => Some("正在确认连接…"),
            State::Attempting { .. } | State::Backoff { .. } => Some("正在查找房间…"),
            State::Idle => Some("连接失败，可以重试。"),
            _ => None,
        }
    }

    fn apply_notice_choice(&mut self, notice: RetryNotice, choice: RecoveryChoice) -> bool {
        if self.notice != Some(notice) || notice.target.room_generation != self.generation {
            return false;
        }
        let valid = match choice {
            RecoveryChoice::Retry => notice.reason.is_transient(),
            RecoveryChoice::Tailscale => notice.offer_tailscale
                && notice.target.route == RetryRoute::DirectP2p && notice.reason.is_transient(),
            RecoveryChoice::Dismiss => true,
        };
        if valid {
            self.notice = None;
        }
        valid
    }
}

// A secure session may need consent (or a manual Mod choice) before it is
// ready. Seeing the Mod list is not an integrity failure or an approval.
fn peer_retry_signal(snapshot: &PeerHandshakeSnapshot) -> Result<RetryProgress, RetryFailure> {
    if snapshot.version_check.status == CheckStatus::Fail {
        return Err(RetryFailure::IncompatibleVersion);
    }
    if snapshot.crypto_check.status == CheckStatus::Fail {
        return Err(RetryFailure::IntegrityRejected);
    }
    if snapshot.rejected_reason.is_some() {
        return Err(RetryFailure::HostDeclined);
    }
    if snapshot.can_share_room() {
        return Ok(RetryProgress::Ready);
    }
    if snapshot.encrypted && snapshot.remote_mods.is_some() && snapshot.crypto_check.status == CheckStatus::Pass {
        return Ok(RetryProgress::WaitingForHost);
    }
    if snapshot.encrypted {
        return Ok(RetryProgress::CheckingMods);
    }
    if snapshot.version_check.status != CheckStatus::Pending {
        return Ok(RetryProgress::Handshaking);
    }
    Ok(RetryProgress::Connecting)
}

impl JunimoApp {
    pub(super) fn launch_coop_worker(
        &mut self, config: CoopStartConfig, peer: Option<SocketAddr>, direct: Option<DirectInvite>,
    ) {
        self.coop_recovery.direct = direct;
        let now = Instant::now();
        self.coop_recovery.start(config.clone(), peer, now);
        self.restart_coop_worker(config, peer);
    }

    fn restart_coop_worker(&mut self, config: CoopStartConfig, peer: Option<SocketAddr>) {
        self.coop_recovery.attempt_nat = None;
        self.coop_recovery.selected = None;
        if let Some(handle) = self.p2p_handle.take() {
            handle.stop();
        }
        self.p2p_status = i18n::localize_str("正在连接房间…").into_owned();
        self.p2p_connected_hint = None;
        self.coop_peers.clear();
        self.coop_selected_peer = None;
        self.peer_mods = None;
        self.coop_auto.reset_room();
        self.start_guided_coop_worker(config);
        if let (Some(peer), Some(handle)) = (peer, &self.p2p_handle) {
            if let Some(invite) = self.coop_recovery.direct {
                handle.join_direct(invite);
            } else {
                handle.add_peer(peer);
            }
        }
    }

    pub(super) fn coop_retry_endpoint_ready(&mut self, nat_type: NatType) {
        self.coop_recovery.attempt_nat = Some(nat_type);
        if let Some(attempt) = self.coop_recovery.current.filter(|attempt| attempt.target.peer.is_none()) {
            self.coop_recovery.progress(attempt, RetryProgress::Ready, Instant::now());
        }
    }

    pub(super) fn coop_retry_peer_updated(&mut self, snapshot: &PeerHandshakeSnapshot) {
        self.coop_recovery.select_direct_peer(snapshot.peer_addr);
        if let Some(attempt) = self.coop_recovery.current_peer(snapshot.peer_addr) {
            match peer_retry_signal(snapshot) {
                Ok(progress) => self.coop_recovery.progress(attempt, progress, Instant::now()),
                Err(reason) => {
                    self.coop_recovery.fail(attempt, reason, Instant::now());
                }
            }
        }
    }

    pub(super) fn coop_retry_connected(&mut self, peer: SocketAddr) {
        // This event is emitted by the worker after authenticated admission.
        if let Some(attempt) = self.coop_recovery.current_peer(peer) {
            self.coop_recovery.progress(attempt, RetryProgress::Ready, Instant::now());
        }
    }

    pub(super) fn coop_retry_peer_departed(&mut self, peer: SocketAddr) {
        if let Some(attempt) = self.coop_recovery.current_peer(peer) {
            // The wire-controlled reason is untrusted. Never use it to retry.
            self.coop_recovery.fail(attempt, RetryFailure::HostDeclined, Instant::now());
        }
    }

    pub(super) fn coop_retry_peer_timeout(&mut self, peer: SocketAddr) -> bool {
        if let Some(attempt) = self.coop_recovery.current_peer(peer) {
            let reason = if matches!(self.coop_recovery.policy.state, State::WaitingForHost { .. }) {
                RetryFailure::ConsentRequired
            } else {
                RetryFailure::HandshakeStalled
            };
            self.coop_recovery.fail(attempt, reason, Instant::now());
        }
        self.coop_recovery.is_silent_retry_pending()
    }

    pub(super) fn coop_retry_worker_failed(&mut self) -> bool {
        if let Some(attempt) = self.coop_recovery.current {
            let reason = if matches!(self.coop_recovery.policy.state, State::WaitingForHost { .. }) {
                RetryFailure::ConsentRequired
            } else {
                RetryFailure::TransportUnavailable
            };
            self.coop_recovery.fail(attempt, reason, Instant::now());
            if self.coop_recovery.notice.is_none() && !self.coop_recovery.is_silent_retry_pending() {
                self.coop_recovery.send_action(RetryAction::ShowHelp { target: attempt.target, reason });
            }
        }
        // Keep the approved launch intent during backoff but not a dead worker.
        if let Some(handle) = self.p2p_handle.take() {
            handle.stop();
        }
        self.p2p_my_code.clear();
        self.p2p_nat_label.clear();
        self.p2p_nat_hard = false;
        self.peer_mods = None;
        self.coop_peers.clear();
        self.coop_selected_peer = None;
        self.coop_hub.reset_room();
        self.coop_hub_panel.reset_room();
        self.p2p_incoming_sync_req = None;
        self.p2p_transfer_progress = None;
        self.coop_recovery.is_silent_retry_pending()
    }

    pub(super) fn tick_coop_recovery(&mut self, ctx: &egui::Context) {
        match self.coop_recovery.policy.poll(Instant::now()) {
            RetryAction::Retry(attempt) => {
                if let Some(config) = &self.coop_recovery.launch {
                    if self.p2p_role == Some(config.role) && RetryRoute::from(config.transport) == attempt.target.route {
                        let config = config.clone();
                        self.coop_recovery.current = Some(attempt);
                        self.restart_coop_worker(config, attempt.target.peer);
                    } else {
                        self.coop_recovery.reset();
                    }
                }
            }
            action => self.coop_recovery.send_action(action),
        }
        if !matches!(self.coop_recovery.policy.state, State::Idle) {
            ctx.request_repaint_after(Duration::from_millis(100));
        } else if self.coop_recovery.notice.is_some_and(|notice| matches!(notice.reason,
            RetryFailure::HostDeclined | RetryFailure::IncompatibleVersion | RetryFailure::IntegrityRejected
        )) {
            if let Some(handle) = self.p2p_handle.take() {
                handle.stop();
            }
            self.p2p_connected_hint = None;
            self.coop_hub.reset_room();
            self.coop_hub_panel.reset_room();
            self.coop_peers.clear();
            self.coop_selected_peer = None;
            self.p2p_status = i18n::localize_str("连接失败，可以重试。").into_owned();
        }
    }

    pub(super) fn render_coop_recovery_modal(&mut self, ctx: &egui::Context) {
        let Some(notice) = self.coop_recovery.notice else { return };
        if self.view != ActiveView::P2p {
            return;
        }
        let title = i18n::localize_str("联机帮助");
        let message = match notice.reason {
            RetryFailure::TransportUnavailable | RetryFailure::HandshakeStalled => match notice.target.route {
                RetryRoute::DirectP2p => "直连未成功。请先确认房间仍开着，联机码是最新的。双方在同一网络时可用局域网联机；异地可考虑让双方登录 Tailscale，再由房主重开房间。",
                RetryRoute::Lan => "没有连上。请确认双方在同一个 Wi-Fi 或局域网，并检查防火墙是否允许 JunimoBOX 联机。",
                RetryRoute::Tailscale => "没有连上。请确认双方都已登录 Tailscale 并加入同一个网络，再用房主发来的新联机码。",
            },
            RetryFailure::HostApprovalPending => "连接已建立，正在等待房主确认。请让房主查看房间内的加入请求。",
            RetryFailure::VerifiedPeerStalled => "已验证连接，但模组检查未完成。请确认房间仍开着，再从联机页面加入。",
            RetryFailure::ConsentRequired => "等待房主确认时连接中断。请联系房主确认房间仍开着，再从联机页面加入。",
            RetryFailure::HostDeclined => "房主未接受加入，或已关闭连接。请与房主确认后再试。",
            RetryFailure::IncompatibleVersion => "双方的联机版本不兼容。请先更新 JunimoBOX，再加入房间。",
            RetryFailure::IntegrityRejected => "未能验证对方的连接，已停止尝试。请核对联机码和双方的 JunimoBOX 版本。",
            RetryFailure::Stopped => return,
        };
        let mut choice = None;
        let dismissed = classic_modal(ctx, egui::Id::new("coop_retry_help"), ClassicModalSpec {
            title: &title, subtitle: None, icon: PixelIcon::Alert, width: 450.0, body_height: 180.0,
        }, |ui| {
            if notice.symmetric_nat_hint {
                ui.label(i18n::localize_str("这台设备的网络检测结果像对称型 NAT，可能限制直连，但不能确定是这次连接失败的原因。").as_ref());
                ui.add_space(6.0);
            }
            ui.label(i18n::localize_str(message).as_ref());
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if pixel_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                    choice = Some(RecoveryChoice::Dismiss);
                }
                if notice.reason.is_transient()
                    && pixel_button(ui, "重试", PixelBtnStyle::Parchment).clicked()
                {
                    choice = Some(RecoveryChoice::Retry);
                }
                if notice.offer_tailscale
                    && pixel_button(ui, "查看 Tailscale 选项", PixelBtnStyle::Green).clicked()
                {
                    choice = Some(RecoveryChoice::Tailscale);
                }
            });
        });
        let Some(choice) = choice.or(dismissed.then_some(RecoveryChoice::Dismiss)) else { return };
        if !self.coop_recovery.apply_notice_choice(notice, choice) {
            return;
        }
        match choice {
            RecoveryChoice::Dismiss => {}
            RecoveryChoice::Retry => {
                if let Some(config) = self.coop_recovery.launch.take() {
                    let invite = self.coop_recovery.direct;
                    self.coop_recovery.reset();
                    self.launch_coop_worker(config, notice.target.peer, invite);
                }
            }
            RecoveryChoice::Tailscale => {
                self.clear_coop_room();
                if notice.role == P2pRole::Host {
                    self.coop_host_transport = CoopTransportMode::Tailscale;
                    self.coop_lobby_step = CoopLobbyStep::HostRoute;
                } else {
                    self.p2p_peer_input.clear();
                    self.coop_recovery.guest_tailscale_access = true;
                    self.coop_lobby_step = CoopLobbyStep::GuestCode;
                }
                // Do not invoke Tailscale, start a new room, or connect using the
                // old direct invite. The existing controls handle deliberate choice.
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(route: RetryRoute) -> RetryTarget {
        RetryTarget { room_generation: 7, peer: Some(([127, 0, 0, 1], 24642).into()), route }
    }

    #[test]
    fn direct_retries_silently_twice_then_offers_only_a_switch() {
        let mut state = CoopRetry::default();
        let now = Instant::now();
        let target = target(RetryRoute::DirectP2p);
        let original = state.start(target, now);
        assert_eq!(original.ordinal, 0);
        assert_eq!(state.on_failure(original, RetryFailure::TransportUnavailable, now), RetryAction::None);
        assert_eq!(state.poll(now), RetryAction::None);
        let once = RetryAttempt { target, ordinal: 1 };
        assert_eq!(state.poll(now + Duration::from_secs(1)), RetryAction::Retry(once));
        assert_eq!(state.poll(now + Duration::from_secs(1)), RetryAction::None);
        assert_eq!(state.on_failure(once, RetryFailure::HandshakeStalled, now + Duration::from_secs(1)), RetryAction::None);
        assert_eq!(state.poll(now + Duration::from_secs(2)), RetryAction::None);
        let twice = RetryAttempt { target, ordinal: 2 };
        assert_eq!(state.poll(now + Duration::from_secs(3)), RetryAction::Retry(twice));
        assert_eq!(
            state.on_failure(twice, RetryFailure::TransportUnavailable, now + Duration::from_secs(3)),
            RetryAction::OfferTailscale { target, reason: RetryFailure::TransportUnavailable },
        );
        assert_eq!(state.poll(now + Duration::from_secs(100)), RetryAction::None);
    }

    fn guest_config(transport: CoopTransportMode) -> CoopStartConfig {
        CoopStartConfig {
            role: P2pRole::Guest,
            transport,
            session_mode: crate::p2p::CoopSessionMode::Duo,
            display_name: String::new(),
            room_name: String::new(),
            smapi_version: String::new(),
            game_version: String::new(),
            tailscale_ip: None,
            embedded: None,
            encrypt_traffic: true,
            require_host_approval: true,
            advertise_lan_room: false,
            local_mods: Vec::new(),
        }
    }

    #[test]
    fn direct_retry_follows_only_selected_endpoint_and_stops_after_confirmation() {
        let now = Instant::now();
        let invite = crate::p2p::candidates::fixture_invite();
        let mut driver = CoopRecovery { direct: Some(invite), ..Default::default() };
        driver.start(guest_config(CoopTransportMode::StunP2p), Some(invite.primary()), now);
        let initial = driver.current.unwrap();
        let alternate = ([11, 12, 13, 15], 47002).into();
        assert_eq!(driver.direct_stage(), Some("正在查找房间…"));
        driver.select_direct_peer(([127, 0, 0, 1], 47002).into());
        assert!(driver.selected.is_none());
        driver.select_direct_peer(alternate);
        assert_eq!(driver.current_peer(alternate), Some(initial));
        assert_eq!(driver.direct_stage(), Some("正在确认连接…"));
        driver.select_direct_peer(invite.primary());
        assert!(driver.current_peer(invite.primary()).is_none());
        driver.progress(initial, RetryProgress::CheckingMods, now);
        assert_eq!(driver.direct_stage(), Some("正在核对模组…"));
        driver.fail(initial, RetryFailure::HandshakeStalled, now);
        assert_eq!(driver.notice.unwrap().reason, RetryFailure::VerifiedPeerStalled);
        assert!(!driver.is_silent_retry_pending());
        driver.reset();
        assert!(driver.direct.is_none() && driver.selected.is_none());
    }

    #[test]
    fn only_latest_local_symmetric_nat_estimate_appears_after_direct_retry_exhaustion() {
        for (route, nat, expected) in [
            (RetryRoute::DirectP2p, Some(NatType::SymmetricHard), true),
            (RetryRoute::DirectP2p, Some(NatType::Unknown), false),
            (RetryRoute::DirectP2p, Some(NatType::ConeFriendly), false),
            (RetryRoute::DirectP2p, None, false),
            (RetryRoute::Lan, Some(NatType::SymmetricHard), false),
        ] {
            let mut driver = CoopRecovery::default();
            let now = Instant::now();
            let transport = match route {
                RetryRoute::Lan => CoopTransportMode::Lan,
                _ => CoopTransportMode::StunP2p,
            };
            let config = guest_config(transport);
            let peer = target(route).peer;
            driver.start(config, peer, now);
            let mut attempt = driver.current.unwrap();
            let last_failure = if route == RetryRoute::DirectP2p {
                driver.attempt_nat = Some(NatType::SymmetricHard);
                for attempt_time in [now, now + Duration::from_secs(1)] {
                    driver.fail(attempt, RetryFailure::HandshakeStalled, attempt_time);
                    assert!(!driver.notice_open(), "automatic retries are silent");
                    let delay = Duration::from_secs(u64::from(attempt.ordinal) + 1);
                    let RetryAction::Retry(next) = driver.policy.poll(attempt_time + delay) else {
                        panic!("expected direct retry");
                    };
                    attempt = next;
                }
                now + Duration::from_secs(3)
            } else {
                now
            };
            driver.attempt_nat = nat;
            driver.fail(attempt, RetryFailure::HandshakeStalled, last_failure);
            let notice = driver.notice.expect("final failure should offer help");
            assert_eq!(notice.symmetric_nat_hint, expected);
            assert_eq!(notice.offer_tailscale, route == RetryRoute::DirectP2p);
        }
    }

    #[test]
    fn local_nat_estimate_does_not_override_a_specific_failure() {
        let mut driver = CoopRecovery::default();
        let now = Instant::now();
        driver.start(guest_config(CoopTransportMode::StunP2p), target(RetryRoute::DirectP2p).peer, now);
        driver.attempt_nat = Some(NatType::SymmetricHard);
        let attempt = driver.current.unwrap();
        driver.fail(attempt, RetryFailure::IncompatibleVersion, now);
        assert!(!driver.notice.unwrap().symmetric_nat_hint);
    }

    #[test]
    fn activity_does_not_postpone_stalled_handshake_deadline() {
        let mut state = CoopRetry::default();
        let now = Instant::now();
        let target = target(RetryRoute::Lan);
        let attempt = state.start(target, now);
        for seconds in 1..30 {
            state.progress(attempt, RetryProgress::Handshaking, now + Duration::from_secs(seconds));
            assert_eq!(state.poll(now + Duration::from_secs(seconds)), RetryAction::None);
        }
        assert_eq!(
            state.poll(now + Duration::from_secs(30)),
            RetryAction::ShowHelp { target, reason: RetryFailure::HandshakeStalled },
        );
    }

    #[test]
    fn waiting_for_host_shows_help_once_and_never_retries() {
        let mut state = CoopRetry::default();
        let now = Instant::now();
        let target = target(RetryRoute::DirectP2p);
        let attempt = state.start(target, now);
        state.progress(attempt, RetryProgress::WaitingForHost, now + Duration::from_secs(10));
        assert_eq!(state.poll(now + Duration::from_secs(39)), RetryAction::None);
        assert_eq!(
            state.poll(now + Duration::from_secs(40)),
            RetryAction::ShowHelp { target, reason: RetryFailure::HostApprovalPending },
        );
        assert_eq!(state.poll(now + Duration::from_secs(90)), RetryAction::None);
        state.progress(attempt, RetryProgress::Ready, now + Duration::from_secs(91));
        assert_eq!(state.on_failure(attempt, RetryFailure::TransportUnavailable, now + Duration::from_secs(91)), RetryAction::None);
    }

    #[test]
    fn sensitive_failures_cancel_even_a_scheduled_retry() {
        let mut state = CoopRetry::default();
        let now = Instant::now();
        let target = target(RetryRoute::DirectP2p);
        for reason in [RetryFailure::HostDeclined, RetryFailure::IncompatibleVersion, RetryFailure::IntegrityRejected, RetryFailure::ConsentRequired] {
            let attempt = state.start(target, now);
            assert_eq!(state.on_failure(attempt, RetryFailure::TransportUnavailable, now), RetryAction::None);
            assert_eq!(state.on_failure(attempt, reason, now), RetryAction::ShowHelp { target, reason });
            assert_eq!(state.poll(now + Duration::from_secs(100)), RetryAction::None);
        }
        let attempt = state.start(target, now);
        assert_eq!(state.on_failure(attempt, RetryFailure::TransportUnavailable, now), RetryAction::None);
        assert_eq!(state.on_failure(attempt, RetryFailure::Stopped, now), RetryAction::None);
        assert_eq!(state.poll(now + Duration::from_secs(100)), RetryAction::None);
    }

    #[test]
    fn tokens_discard_old_peers_and_duplicate_attempt_events() {
        let mut state = CoopRetry::default();
        let now = Instant::now();
        let first = state.start(target(RetryRoute::DirectP2p), now);
        assert_eq!(state.on_failure(first, RetryFailure::TransportUnavailable, now), RetryAction::None);
        let target = RetryTarget { room_generation: 8, ..first.target };
        let current = state.start(target, now);
        assert_eq!(state.on_failure(first, RetryFailure::IntegrityRejected, now), RetryAction::None);
        assert_eq!(state.on_failure(current, RetryFailure::TransportUnavailable, now), RetryAction::None);
        assert_eq!(state.on_failure(current, RetryFailure::HandshakeStalled, now), RetryAction::None);
        let RetryAction::Retry(retry) = state.poll(now + Duration::from_secs(1)) else { panic!("expected retry") };
        assert_eq!(retry, RetryAttempt { target, ordinal: 1 });
        assert_eq!(state.on_failure(current, RetryFailure::HostDeclined, now + Duration::from_secs(1)), RetryAction::None);
        state.progress(retry, RetryProgress::CheckingMods, now + Duration::from_secs(2));
        state.cancel();
        assert_eq!(state.poll(now + Duration::from_secs(100)), RetryAction::None);
    }

    #[test]
    fn tailscale_transport_failure_never_schedules_another_mode() {
        let mut state = CoopRetry::default();
        let now = Instant::now();
        let target = target(RetryRoute::Tailscale);
        let attempt = state.start(target, now);
        let reason = RetryFailure::TransportUnavailable;
        assert_eq!(state.on_failure(attempt, reason, now), RetryAction::ShowHelp { target, reason });
        assert_eq!(state.poll(now + Duration::from_secs(100)), RetryAction::None);
    }

    #[test]
    fn an_exhausted_offer_can_only_open_by_consent_and_never_after_reset() {
        let mut driver = CoopRecovery::default();
        let notice = RetryNotice {
            target: RetryTarget { room_generation: driver.generation, ..target(RetryRoute::DirectP2p) },
            role: P2pRole::Guest,
            reason: RetryFailure::HandshakeStalled,
            offer_tailscale: true,
            symmetric_nat_hint: false,
        };
        driver.notice = Some(notice);
        assert!(driver.apply_notice_choice(notice, RecoveryChoice::Dismiss));
        assert!(!driver.apply_notice_choice(notice, RecoveryChoice::Tailscale));
        driver.notice = Some(notice);
        driver.reset();
        assert!(!driver.apply_notice_choice(notice, RecoveryChoice::Tailscale));
        driver.notice = Some(RetryNotice { target: RetryTarget { room_generation: driver.generation, ..notice.target }, ..notice });
        let current = driver.notice.unwrap();
        assert!(driver.apply_notice_choice(current, RecoveryChoice::Tailscale));
        assert!(!driver.notice_open());
    }

    #[test]
    fn a_pending_approval_never_accepts_a_repeat_or_transport_switch() {
        let mut driver = CoopRecovery::default();
        let notice = RetryNotice {
            target: RetryTarget { room_generation: driver.generation, ..target(RetryRoute::DirectP2p) },
            role: P2pRole::Guest,
            reason: RetryFailure::HostApprovalPending,
            offer_tailscale: false,
            symmetric_nat_hint: false,
        };
        driver.notice = Some(notice);
        assert!(!driver.apply_notice_choice(notice, RecoveryChoice::Retry));
        assert!(!driver.apply_notice_choice(notice, RecoveryChoice::Tailscale));
        assert!(driver.notice_open());
    }

    #[test]
    fn an_already_verified_peer_does_not_get_replaced_on_mod_check_timeout() {
        let mut state = CoopRetry::default();
        let now = Instant::now();
        let target = target(RetryRoute::DirectP2p);
        let original = state.start(target, now);
        state.progress(original, RetryProgress::CheckingMods, now + Duration::from_secs(2));
        assert_eq!(state.poll(now + ATTEMPT_TIMEOUT),
            RetryAction::ShowHelp { target, reason: RetryFailure::VerifiedPeerStalled });
        assert_eq!(state.poll(now + Duration::from_secs(60)), RetryAction::None);
    }
}
