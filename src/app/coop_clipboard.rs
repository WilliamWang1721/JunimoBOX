//! One local clipboard read during foreground startup; never a join request.
use super::*;

use crate::p2p::candidates::DirectInvite;
use std::net::SocketAddr;
use std::sync::mpsc;

const STARTUP_FOCUS_WINDOW: Duration = Duration::from_secs(15);
const CLIPBOARD_READ_WINDOW: Duration = Duration::from_secs(3);
const MAX_CODE_LEN: usize = 128;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct RoomCode {
    route: CoopTransportMode,
    address: SocketAddr,
    legacy_prefix: bool,
    direct: Option<DirectInvite>,
}

impl RoomCode {
    fn from_clipboard(text: &str) -> Option<Self> {
        let code = text.trim();
        if code.len() > MAX_CODE_LEN || !code.is_ascii() {
            return None;
        }
        if let Some(invite) = DirectInvite::decode(code) {
            return Some(Self {
                route: CoopTransportMode::StunP2p,
                address: invite.primary(),
                legacy_prefix: false,
                direct: Some(invite),
            });
        }
        let (prefix, _) = code.split_once(':')?;
        let (route, legacy_prefix) = match prefix {
            "JBOXLAN" => (CoopTransportMode::Lan, false),
            "JBOXCOOP" => (CoopTransportMode::StunP2p, false),
            "JBOXP2P" => (CoopTransportMode::StunP2p, true),
            "JBOXTS" => (CoopTransportMode::Tailscale, false),
            _ => return None,
        };
        let address = decode_peer_code(code)?;
        // Our room tunnels and the codes they emit are IPv4. Never offer
        // broadcast, multicast or wildcard addresses as a join destination.
        let SocketAddr::V4(endpoint) = address else { return None };
        let ip = endpoint.ip();
        if address.port() == 0 || ip.is_unspecified() || ip.is_broadcast() || ip.is_multicast() {
            return None;
        }
        let parsed = Self { route, address, legacy_prefix, direct: None };
        (parsed.encode() == code).then_some(parsed)
    }

    fn encode(self) -> String {
        if let Some(invite) = self.direct { return invite.encode(); }
        let code = crate::p2p::encode_peer_code_for(self.route, self.address);
        if self.legacy_prefix {
            code.replacen("JBOXCOOP:", "JBOXP2P:", 1)
        } else {
            code
        }
    }

    fn matches_own(self, own_code: &str) -> bool {
        Self::from_clipboard(own_code)
            .is_some_and(|own| own.address == self.address && own.route == self.route)
    }
}

pub(super) enum StartupRoomClipboard {
    WaitingForFocus(Instant),
    Reading { deadline: Instant, rx: Receiver<Option<RoomCode>> },
    Offer(RoomCode),
    Done,
}

impl StartupRoomClipboard {
    pub(super) fn new(skip: bool) -> Self {
        if skip { Self::Done } else { Self::WaitingForFocus(Instant::now() + STARTUP_FOCUS_WINDOW) }
    }

    fn begin_read(ctx: &egui::Context) -> Self {
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let worker = thread::Builder::new().name("startup-room-clipboard".into()).spawn(move || {
            // Unrelated clipboard contents never leave this stack, and
            // only the parsed invite (not the raw string) is returned.
            let room = arboard::Clipboard::new().ok()
                .and_then(|mut clipboard| clipboard.get_text().ok())
                .and_then(|text| RoomCode::from_clipboard(&text));
            let _ = tx.send(room);
            ctx.request_repaint();
        });
        if worker.is_err() {
            return Self::Done;
        }
        Self::Reading { deadline: Instant::now() + CLIPBOARD_READ_WINDOW, rx }
    }

    fn poll(&mut self, ctx: &egui::Context, focused: bool, own_code: &str) {
        let now = Instant::now();
        match self {
            Self::WaitingForFocus(deadline) if now >= *deadline => *self = Self::Done,
            Self::WaitingForFocus(_) if focused => {
                *self = Self::begin_read(ctx);
                ctx.request_repaint_after(CLIPBOARD_READ_WINDOW);
            }
            Self::Reading { deadline, .. } if now >= *deadline => *self = Self::Done,
            Self::Reading { rx, .. } => match rx.try_recv() {
                Ok(Some(room)) if !room.matches_own(own_code) => *self = Self::Offer(room),
                Ok(_) | Err(mpsc::TryRecvError::Disconnected) => *self = Self::Done,
                Err(mpsc::TryRecvError::Empty) => {}
            },
            Self::Offer(room) if room.matches_own(own_code) => *self = Self::Done,
            _ => {}
        }
    }

    fn take_offer(&mut self) -> Option<RoomCode> {
        match std::mem::replace(self, Self::Done) {
            Self::Offer(room) => Some(room),
            _ => None,
        }
    }
}

impl JunimoApp {
    pub(super) fn poll_startup_room_clipboard(&mut self, ctx: &egui::Context) {
        let (focused, fullscreen) = ctx.input(|input| {
            (input.focused, input.viewport().fullscreen == Some(true))
        });
        if self.show_onboarding || fullscreen || self.p2p_role.is_some() || self.p2p_handle.is_some() {
            self.coop_startup_clipboard = StartupRoomClipboard::Done;
        } else {
            self.coop_startup_clipboard.poll(ctx, focused, &self.p2p_my_code);
        }
    }

    fn open_clipboard_room_page(&mut self) {
        let Some(room) = self.coop_startup_clipboard.take_offer() else { return };
        if self.p2p_role.is_some() || self.p2p_handle.is_some() || room.matches_own(&self.p2p_my_code) {
            return;
        }
        self.p2p_peer_input = room.encode();
        self.view = ActiveView::P2p;
        self.view_switched_at = Instant::now();
        self.coop_lobby_step = p2p_view::CoopLobbyStep::GuestCode;
        // Do not start the worker or send any packets. The guest must use
        // the ordinary Join Room action in the next screen.
    }

    pub(super) fn render_startup_room_offer(&mut self, ui: &mut egui::Ui) {
        if !matches!(self.coop_startup_clipboard, StartupRoomClipboard::Offer(_)) {
            return;
        }
        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(i18n::localize_str("剪贴板里有联机码。填入后不会自动连接。"));
                if pixel_chip_button(ui, "打开联机页", PixelBtnStyle::Green).clicked() {
                    self.open_clipboard_room_page();
                } else if pixel_chip_button(ui, "忽略", PixelBtnStyle::Parchment).clicked() {
                    self.coop_startup_clipboard = StartupRoomClipboard::Done;
                }
            });
        });
        ui.add_space(6.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_canonical_room_codes_and_retains_legacy_prefix() {
        for (prefix, address) in [
            ("JBOXLAN", "127.0.0.1:24642"),
            ("JBOXCOOP", "203.0.113.42:49329"),
            ("JBOXP2P", "203.0.113.42:49329"),
            ("JBOXTS", "100.91.92.93:49329"),
        ] {
            use base64::Engine;
            let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(address);
            let code = format!("{prefix}:{payload}");
            let parsed = RoomCode::from_clipboard(&format!("  {code}\n")).unwrap();
            assert_eq!(parsed.encode(), code);
            assert!(RoomCode::from_clipboard(&format!("invite: {code}")).is_none());
            assert!(RoomCode::from_clipboard(&format!("{code}\n{code}")).is_none());
        }

        use base64::Engine;
        for input in ["0.0.0.0:1", "255.255.255.255:1", "224.0.0.1:1", "127.0.0.1:0", "[::1]:1", "127.000.0.1:81"] {
            let payload = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(input);
            assert!(RoomCode::from_clipboard(&format!("JBOXLAN:{payload}")).is_none());
        }
        for bad in ["", "127.0.0.1:24642", "JBOXLAN:!", "JBOXLAN:", "JBOXLAN:MTI3LjAuMC4xOjI0NjQy="] {
            assert!(RoomCode::from_clipboard(bad).is_none());
        }
    }

    #[test]
    fn same_live_own_room_is_ignored_and_offer_is_consumed_once() {
        let ctx = egui::Context::default();
        let invite = "JBOXP2P:MjAzLjAuMTEzLjQyOjQ5MzI5";
        let own = "JBOXCOOP:MjAzLjAuMTEzLjQyOjQ5MzI5";
        let (tx, rx) = mpsc::channel();
        let room = RoomCode::from_clipboard(invite).unwrap();
        tx.send(Some(room)).unwrap();
        let mut startup = StartupRoomClipboard::Reading { deadline: Instant::now() + Duration::from_secs(1), rx };
        startup.poll(&ctx, true, own);
        assert!(matches!(startup, StartupRoomClipboard::Done));

        let mut startup = StartupRoomClipboard::Offer(room);
        assert!(startup.take_offer().is_some());
        assert!(startup.take_offer().is_none());
        assert!(matches!(StartupRoomClipboard::new(true), StartupRoomClipboard::Done));
    }

    #[test]
    fn direct_clipboard_preserves_the_full_pinned_code_until_explicit_join() {
        let invite = crate::p2p::candidates::fixture_invite();
        let code = invite.encode();
        let parsed = RoomCode::from_clipboard(&format!("  {code}\n")).unwrap();
        let older = crate::p2p::encode_peer_code_for(CoopTransportMode::StunP2p, invite.primary());
        assert!(parsed.matches_own(&older));
        assert!(parsed.direct == Some(invite));
        assert!(RoomCode::from_clipboard(&format!("{code}!")).is_none());
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
        app.coop_startup_clipboard = StartupRoomClipboard::Offer(parsed);
        app.open_clipboard_room_page();
        assert_eq!(app.coop_lobby_step, p2p_view::CoopLobbyStep::GuestCode);
        assert_eq!(app.p2p_peer_input, code);
        assert!(app.p2p_role.is_none() && app.p2p_handle.is_none());
    }

    #[test]
    fn confirmation_only_prefills_and_does_not_start_a_session() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx));
        let invite = "JBOXLAN:MTI3LjAuMC4xOjI0NjQy";
        app.coop_startup_clipboard = StartupRoomClipboard::Offer(RoomCode::from_clipboard(invite).unwrap());
        app.open_clipboard_room_page();
        assert!(app.view == ActiveView::P2p);
        assert_eq!(app.coop_lobby_step, p2p_view::CoopLobbyStep::GuestCode);
        assert_eq!(app.p2p_peer_input, invite);
        assert!(app.p2p_role.is_none());
        assert!(app.p2p_handle.is_none());
        assert!(matches!(app.coop_startup_clipboard, StartupRoomClipboard::Done));
    }
}
