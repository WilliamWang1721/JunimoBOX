//! Re-invites use a credential exported only by an admitted encrypted room.
//! Saved addresses are routing hints, never a proof of identity or a join grant.
use super::*;

use crate::coop_crypto::{fill_random, hex_encode, FriendPairKey};
use crate::coop_hub::{make_unique_id, now_ms, CoopInviteRequest, InviteStatus, SavedCoopPeer, SavedFriendPairing};
use crate::p2p::{CoopInviteEvent, CoopInvitePacket, CoopInvitePacketKind, FriendSignal, COOP_INVITE_PORT};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use std::net::{IpAddr, SocketAddr, UdpSocket};

const PROBE_TIMEOUT: Duration = Duration::from_secs(4);
const INBOUND_PROOF_TTL: Duration = Duration::from_secs(10);
const RECENT_REACHABILITY_MS: u64 = 15_000;
const MAX_SAVED_TEAMMATES: usize = 64;
const MAX_HINT_LEN: usize = 96;
const MAX_INVITE_BYTES: usize = 720;
const COPY_FALLBACK: &str = "无法确认这位好友在线。请复制新的房间码发给对方。";

struct PendingFriendInvite {
    friend_id: String,
    endpoint: SocketAddr,
    room_address: SocketAddr,
    room_route: CoopTransportMode,
    challenge: [u8; 32],
    expires: Instant,
}

#[derive(Default)]
pub(super) struct CoopFriendSignaling {
    pending: Option<PendingFriendInvite>,
    inbound_proofs: HashMap<(SocketAddr, [u8; 16], [u8; 32]), Instant>,
    sent_invites: HashMap<String, SocketAddr>,
}

fn private_contact_route(ip: IpAddr) -> Option<CoopTransportMode> {
    let IpAddr::V4(ip) = ip else { return None };
    let octets = ip.octets();
    if octets[0] == 100 && (64..=127).contains(&octets[1]) {
        Some(CoopTransportMode::Tailscale)
    } else if ip.is_private() || ip.is_link_local() {
        Some(CoopTransportMode::Lan)
    } else {
        None
    }
}

fn contact_endpoint(game_peer: SocketAddr, route: CoopTransportMode) -> Option<SocketAddr> {
    (private_contact_route(game_peer.ip()) == Some(route))
        .then(|| SocketAddr::new(game_peer.ip(), COOP_INVITE_PORT))
}

fn sanitized_text(text: &str, max_bytes: usize) -> String {
    let mut clean = String::new();
    for ch in text.trim().chars().filter(|ch| !ch.is_control()) {
        if clean.len() + ch.len_utf8() > max_bytes {
            break;
        }
        clean.push(ch);
    }
    clean.trim().to_owned()
}

fn save_contact(
    store: &mut crate::coop_hub::CoopHubStore,
    display_name: &str,
    route: CoopTransportMode,
    game_peer: SocketAddr,
    key: FriendPairKey,
) -> bool {
    let nickname = sanitized_text(display_name, MAX_HINT_LEN);
    if nickname.is_empty() || store.saved_peers.len() >= MAX_SAVED_TEAMMATES {
        return false;
    }
    let endpoint = contact_endpoint(game_peer, route).map(|ep| ep.to_string()).unwrap_or_default();
    if store.saved_peers.iter().any(|friend| {
        friend.id.starts_with("teammate-") && friend.nickname == nickname && friend.endpoint == endpoint
            && (endpoint.is_empty() || store.friend_pair_keys.get(&friend.id).and_then(|pair| pair.active_key()).is_some())
    }) {
        // An existing address/name is a UI hint, not identity continuity.
        // Never replace its credential because another session matched it.
        return false;
    }
    let id = make_unique_id("teammate");
    if !endpoint.is_empty() {
        store.friend_pair_keys.insert(id.clone(), SavedFriendPairing::new(key));
    }
    store.saved_peers.push(SavedCoopPeer {
        id, nickname, endpoint, last_seen_ms: 0, online: false, last_room_name: None, note: String::new(),
    });
    true
}

fn invite_route_from_code(code: &str) -> Option<(CoopTransportMode, SocketAddr)> {
    let transport = if code.starts_with("JBOXLAN:") {
        CoopTransportMode::Lan
    } else if code.starts_with("JBOXTS:") {
        CoopTransportMode::Tailscale
    } else {
        return None;
    };
    let address = decode_peer_code(code)?;
    (address.port() != 0 && private_contact_route(address.ip()) == Some(transport))
        .then_some((transport, address))
}

impl JunimoApp {
    pub(super) fn remember_admitted_coop_friend(
        &mut self,
        peer: SocketAddr,
        display_name: &str,
        transport: CoopTransportMode,
        key: FriendPairKey,
    ) {
        // Only the transport's one-time FriendPaired event may call this.
        if save_contact(&mut self.coop_hub.store, display_name, transport, peer, key) {
            if self.coop_hub.save_store().is_err() {
                self.set_status(i18n::localize_str("好友未能保存到本机。"), true);
            }
        }
    }

    pub(super) fn remove_saved_coop_friend(&mut self, friend_id: &str) {
        self.coop_hub.store.saved_peers.retain(|friend| friend.id != friend_id);
        self.coop_hub.store.friend_pair_keys.remove(friend_id);
        if self.coop_friend_signaling.pending.as_ref().is_some_and(|pending| pending.friend_id == friend_id) {
            self.coop_friend_signaling.pending = None;
        }
        if self.coop_hub.save_store().is_err() {
            self.set_status(i18n::localize_str("未能保存好友列表。"), true);
        }
    }

    fn current_friend_room(&self) -> Option<(CoopTransportMode, SocketAddr)> {
        if self.p2p_role != Some(P2pRole::Host) || self.p2p_handle.is_none() {
            return None;
        }
        invite_route_from_code(&self.p2p_my_code)
            .filter(|(transport, _)| *transport == self.coop_transport)
    }

    pub(super) fn begin_saved_coop_invite(&mut self, friend_id: &str) {
        let Some((room_route, room_address)) = self.current_friend_room() else {
            self.set_status(i18n::localize_str(if self.p2p_role == Some(P2pRole::Host) {
                COPY_FALLBACK
            } else {
                "请先创建房间，再邀请好友。"
            }), false);
            return;
        };
        let Some((endpoint, key)) = self.coop_hub.store.saved_peers.iter()
            .find(|friend| friend.id == friend_id)
            .and_then(|friend| Some((friend.endpoint.parse::<SocketAddr>().ok()?, self.coop_hub.store.friend_pair_keys.get(friend_id)?.active_key()?)))
            .filter(|(endpoint, _)| endpoint.port() == COOP_INVITE_PORT && private_contact_route(endpoint.ip()) == Some(room_route))
        else {
            self.set_status(i18n::localize_str(COPY_FALLBACK), false);
            return;
        };

        let mut challenge = [0; 32];
        if fill_random(&mut challenge).is_err() ||
            self.coop_invites().send_friend_signal(endpoint, &FriendSignal::Probe { lookup: key.lookup(), challenge }).is_err()
        {
            self.set_status(i18n::localize_str(COPY_FALLBACK), false);
            return;
        }
        self.coop_friend_signaling.pending = Some(PendingFriendInvite {
            friend_id: friend_id.to_owned(), endpoint, room_address, room_route, challenge,
            expires: Instant::now() + PROBE_TIMEOUT,
        });
        self.set_status(i18n::localize_str("正在确认好友客户端是否可达…"), false);
    }

    fn paired_friend_at(&self, from: SocketAddr, lookup: [u8; 16]) -> Option<(String, FriendPairKey)> {
        self.coop_hub.store.saved_peers.iter().find_map(|friend| {
            if friend.endpoint.parse::<SocketAddr>().ok() != Some(from) {
                return None;
            }
            let key = self.coop_hub.store.friend_pair_keys.get(&friend.id)?.active_key()?;
            (key.lookup() == lookup).then(|| (friend.id.clone(), key))
        })
    }

    fn mark_saved_friend_reachable(&mut self, id: &str) {
        if let Some(friend) = self.coop_hub.store.saved_peers.iter_mut().find(|friend| friend.id == id) {
            friend.online = true;
            friend.last_seen_ms = now_ms();
        }
    }

    fn current_code_for_friend(route: CoopTransportMode, room: SocketAddr, endpoint: SocketAddr) -> Option<String> {
        // On a multi-adapter host the primary LAN code can name the wrong
        // adapter for this friend. UDP connect selects a route, sends no data.
        let addr = if route == CoopTransportMode::Lan {
            let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
            sock.connect(endpoint).ok()?;
            let ip = sock.local_addr().ok()?.ip();
            if private_contact_route(ip) != Some(CoopTransportMode::Lan) {
                return None;
            }
            SocketAddr::new(ip, room.port())
        } else {
            room
        };
        Some(crate::p2p::encode_peer_code_for(route, addr))
    }

    fn send_paired_room_invite(&mut self, pending: PendingFriendInvite, key: FriendPairKey, lookup: [u8; 16]) -> bool {
        if self.current_friend_room() != Some((pending.room_route, pending.room_address)) {
            return false;
        }
        let Some(join_token) = Self::current_code_for_friend(pending.room_route, pending.room_address, pending.endpoint) else {
            return false;
        };
        let mut nonce = [0; 12];
        let mut reply_token = [0; 16];
        if fill_random(&mut nonce).is_err() || fill_random(&mut reply_token).is_err() {
            return false;
        }
        let transport_mode = if pending.room_route == CoopTransportMode::Tailscale { "tailscale" } else { "lan" };
        let request = CoopInviteRequest {
            // The acceptance token must remain private inside the sealed
            // payload, unlike the publicly transmitted AEAD nonce.
            request_id: format!("friend-{}", hex_encode(&reply_token)),
            from_peer_name: sanitized_text(&self.coop_display_name, MAX_HINT_LEN),
            from_endpoint: String::new(),
            room_name: sanitized_text(&self.coop_room_name, MAX_HINT_LEN),
            save_name: String::new(),
            transport_mode: transport_mode.into(),
            join_token,
            mod_pack_hash: String::new(),
            message: String::new(),
            sent_at_ms: now_ms(),
            status: InviteStatus::Pending,
        };
        let packet = request.to_packet(&self.coop_local_peer_id, CoopInvitePacketKind::Invite);
        let Ok(bytes) = serde_json::to_vec(&packet) else { return false };
        if bytes.len() > MAX_INVITE_BYTES {
            return false;
        }
        let ciphertext = URL_SAFE_NO_PAD.encode(key.seal_invite(&nonce, &pending.challenge, &bytes));
        let signal = FriendSignal::Invite { lookup, challenge: pending.challenge, nonce, ciphertext };
        if self.coop_invites().send_friend_signal(pending.endpoint, &signal).is_err() {
            return false;
        }
        let mut summary = request;
        // Keep only a runtime status card for an outgoing one-use invitation.
        summary.join_token.clear();
        self.coop_friend_signaling.sent_invites.insert(summary.request_id.clone(), pending.endpoint);
        self.coop_hub.outgoing_invites.insert(0, summary);
        self.coop_hub.outgoing_invites.truncate(24);
        self.coop_friend_signaling.sent_invites.retain(|id, _| {
            self.coop_hub.outgoing_invites.iter().any(|entry| &entry.request_id == id)
        });
        true
    }

    fn handle_saved_friend_signal(&mut self, from: SocketAddr, signal: FriendSignal) {
        let lookup = match &signal {
            FriendSignal::Probe { lookup, .. } | FriendSignal::Proof { lookup, .. } | FriendSignal::Invite { lookup, .. } => *lookup,
        };
        let Some((friend_id, key)) = self.paired_friend_at(from, lookup) else { return };
        match signal {
            FriendSignal::Probe { challenge, .. } => {
                let id = (from, lookup, challenge);
                if self.coop_friend_signaling.inbound_proofs.len() >= MAX_SAVED_TEAMMATES
                    || self.coop_friend_signaling.inbound_proofs.contains_key(&id)
                {
                    return;
                }
                let answer = FriendSignal::Proof { lookup, challenge, proof: key.proof(&challenge) };
                if self.coop_invites().send_friend_signal(from, &answer).is_ok() {
                    self.coop_friend_signaling.inbound_proofs.insert(id, Instant::now() + INBOUND_PROOF_TTL);
                }
            }
            FriendSignal::Proof { challenge, proof, .. } => {
                let pending_matches = self.coop_friend_signaling.pending.as_ref().is_some_and(|pending| {
                    pending.friend_id == friend_id && pending.endpoint == from && pending.challenge == challenge && Instant::now() < pending.expires
                });
                if !pending_matches || !key.verifies(&challenge, &proof) {
                    return;
                }
                self.mark_saved_friend_reachable(&friend_id);
                if let Some(pending) = self.coop_friend_signaling.pending.take() {
                    let sent = self.send_paired_room_invite(pending, key, lookup);
                    self.set_status(i18n::localize_str(if sent {
                        "已发出邀请请求，等待好友回应。"
                    } else {
                        COPY_FALLBACK
                    }), false);
                }
            }
            FriendSignal::Invite { challenge, nonce, ciphertext, .. } => {
                let id = (from, lookup, challenge);
                let pending = self.coop_friend_signaling.inbound_proofs.get(&id)
                    .is_some_and(|deadline| Instant::now() < *deadline);
                if !pending || ciphertext.len() > (MAX_INVITE_BYTES + 16) * 2 {
                    return;
                }
                let Some(mut packet) = URL_SAFE_NO_PAD.decode(ciphertext).ok()
                    .and_then(|body| key.open_invite(&nonce, &challenge, &body))
                    .and_then(|body| serde_json::from_slice::<CoopInvitePacket>(&body).ok()) else { return };
                if packet.kind != CoopInvitePacketKind::Invite
                    || !packet.request_id.strip_prefix("friend-").is_some_and(|token| {
                        token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit())
                    })
                    || !invite_route_from_code(&packet.join_token).is_some_and(|(route, address)| {
                        private_contact_route(from.ip()) == Some(route) && address.ip() == from.ip()
                    })
                {
                    return;
                }
                self.coop_friend_signaling.inbound_proofs.remove(&id);
                if self.coop_hub.incoming_invites.iter().any(|invite| invite.request_id == packet.request_id) {
                    return;
                }
                self.mark_saved_friend_reachable(&friend_id);
                packet.save_name.clear();
                packet.mod_pack_hash.clear();
                self.set_status(i18n::localize_str("收到联机邀请，请在联机页确认。"), false);
                self.coop_hub.apply_invite_event(CoopInviteEvent::InviteReceived { from, packet });
            }
        }
    }

    pub(super) fn poll_saved_coop_invites(&mut self, ctx: &egui::Context) {
        if self.show_onboarding {
            self.coop_invite_service = None;
            return;
        }
        // A passive listener while the app is open: no automatic broadcasts,
        // scanning, or outbound traffic except a matched saved friend's reply.
        let now = Instant::now();
        self.coop_friend_signaling.inbound_proofs.retain(|_, deadline| *deadline > now);
        if self.coop_friend_signaling.pending.as_ref().is_some_and(|pending| {
            now >= pending.expires || self.current_friend_room() != Some((pending.room_route, pending.room_address))
        }) {
            self.coop_friend_signaling.pending = None;
            self.set_status(i18n::localize_str(COPY_FALLBACK), false);
        }
        let timestamp = now_ms();
        for friend in &mut self.coop_hub.store.saved_peers {
            if timestamp.saturating_sub(friend.last_seen_ms) > RECENT_REACHABILITY_MS {
                friend.online = false;
            }
        }
        let use_legacy_signaling = self.view == ActiveView::P2p || self.p2p_handle.is_some();
        for event in self.coop_invites().poll_invites(use_legacy_signaling) {
            match event {
                CoopInviteEvent::FriendSignal { from, signal } => self.handle_saved_friend_signal(from, signal),
                CoopInviteEvent::InviteReplied { ref from, ref packet } if self.coop_friend_signaling.sent_invites
                    .get(&packet.request_id).is_some_and(|expected| expected != from) => {}
                CoopInviteEvent::InviteReceived { ref packet, .. } if packet.request_id.starts_with("friend-") => {
                    // New paired invites are accepted only through AEAD.
                }
                CoopInviteEvent::InviteReceived { .. } => {
                    self.set_status(i18n::localize_str("收到联机邀请，请在联机页确认。"), false);
                    self.coop_hub.apply_invite_event(event);
                }
                _ => self.coop_hub.apply_invite_event(event),
            }
        }
        ctx.request_repaint_after(if self.coop_friend_signaling.pending.is_some() {
            Duration::from_millis(150)
        } else {
            Duration::from_secs(1)
        });
    }
}

pub(super) fn render_saved_coop_friends(
    ui: &mut egui::Ui,
    peers: &[SavedCoopPeer],
    in_host_room: bool,
    actions: &mut Vec<coop_hub_panel::CoopHubUiAction>,
) {
    use coop_hub_panel::CoopHubUiAction;
    if peers.is_empty() {
        ui.label(i18n::localize_str("成功联机的队友会保存在这里。"));
        return;
    }
    if !in_host_room {
        ui.label(i18n::localize_str("已保存的好友"));
    }
    for friend in peers {
        ui.horizontal_wrapped(|ui| {
            pixel_bold_label(ui, &friend.nickname, 13.0, INK_PRIMARY);
            if friend.online {
                pixel_badge(ui, "刚刚可达", JUNIMO_SOFT, JUNIMO_LO);
            }
            if in_host_room && pixel_chip_button(ui, "邀请好友", PixelBtnStyle::Green).clicked() {
                actions.push(CoopHubUiAction::InviteSavedPeer(friend.id.clone()));
            }
            if pixel_chip_button(ui, "移除", PixelBtnStyle::Parchment).clicked() {
                actions.push(CoopHubUiAction::RemoveSavedPeer(friend.id.clone()));
            }
        });
    }
}

impl JunimoApp {
    pub(super) fn render_incoming_coop_friend_hint(&mut self, ui: &mut egui::Ui) {
        if self.coop_hub.pending_incoming_count() == 0 || self.p2p_role.is_some()
            || (self.view == ActiveView::P2p && self.coop_lobby_step == p2p_view::CoopLobbyStep::GuestCode)
        {
            return;
        }
        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(i18n::localize_str("收到联机邀请，请在联机页确认。"));
                if pixel_chip_button(ui, "打开联机页", PixelBtnStyle::Green).clicked() {
                    self.view = ActiveView::P2p;
                    self.view_switched_at = Instant::now();
                    self.coop_lobby_step = p2p_view::CoopLobbyStep::GuestCode;
                }
            });
        });
        ui.add_space(6.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coop_crypto::{CoopKeypair, CoopSessionCipher};

    fn test_pair() -> (FriendPairKey, FriendPairKey) {
        let host = CoopKeypair::generate().unwrap();
        let guest = CoopKeypair::generate().unwrap();
        (
            CoopSessionCipher::derive(&host, &guest.public, true).unwrap().friend_pair_key(),
            CoopSessionCipher::derive(&guest, &host.public, false).unwrap().friend_pair_key(),
        )
    }

    #[test]
    fn paired_invites_prove_possession_and_seal_fresh_room_code() {
        let (host, guest) = test_pair();
        assert_eq!(host.lookup(), guest.lookup());
        let (stranger, _) = test_pair();
        let challenge = [17; 32];
        let proof = guest.proof(&challenge);
        assert!(host.verifies(&challenge, &proof));
        assert!(!host.verifies(&[18; 32], &proof));
        assert!(!stranger.verifies(&challenge, &proof));

        let room = b"JBOXLAN:MTAuMjExLjU1LjI6NDkzMjk";
        let nonce = [23; 12];
        let ciphertext = host.seal_invite(&nonce, &challenge, room);
        assert!(!ciphertext.windows(room.len()).any(|w| w == room));
        assert_eq!(guest.open_invite(&nonce, &challenge, &ciphertext).unwrap(), room);
        assert!(guest.open_invite(&nonce, &[18; 32], &ciphertext).is_none());
        assert!(stranger.open_invite(&nonce, &challenge, &ciphertext).is_none());
    }

    #[test]
    fn receiving_a_paired_invite_requires_fresh_route_proof_and_does_not_join() {
        let (remote, local) = test_pair();
        let sender: SocketAddr = "10.211.55.2:24650".parse().unwrap();
        let room: SocketAddr = "10.211.55.2:49329".parse().unwrap();
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx));
        app.coop_hub.store = crate::coop_hub::CoopHubStore::default();
        assert!(save_contact(&mut app.coop_hub.store, "Known Partner", CoopTransportMode::Lan, room, local));
        let challenge = [28; 32];
        let nonce = [19; 12];
        let lookup = remote.lookup();
        let code = crate::p2p::encode_peer_code_for(CoopTransportMode::Lan, room);
        let packet = CoopInvitePacket {
            kind: CoopInvitePacketKind::Invite,
            request_id: format!("friend-{}", hex_encode(&[12u8; 16])),
            from_peer_id: "paired-session".into(),
            from_peer_name: "Known Partner".into(),
            from_endpoint: String::new(),
            room_name: "Room".into(),
            save_name: "not carried forward".into(),
            transport_mode: "lan".into(),
            join_token: code.clone(),
            mod_pack_hash: "not carried forward".into(),
            message: String::new(),
            sent_at_ms: now_ms(),
        };
        let bytes = serde_json::to_vec(&packet).unwrap();
        let signal = FriendSignal::Invite {
            lookup, challenge, nonce,
            ciphertext: URL_SAFE_NO_PAD.encode(remote.seal_invite(&nonce, &challenge, &bytes)),
        };
        app.handle_saved_friend_signal(sender, signal.clone());
        assert!(app.coop_hub.incoming_invites.is_empty());
        app.coop_friend_signaling.inbound_proofs.insert(
            (sender, lookup, challenge), Instant::now() + INBOUND_PROOF_TTL,
        );
        let replaced_ip = "10.211.55.3:24650".parse().unwrap();
        app.handle_saved_friend_signal(replaced_ip, signal.clone());
        assert!(app.coop_hub.incoming_invites.is_empty());
        app.handle_saved_friend_signal(sender, signal.clone());
        let received = &mut app.coop_hub.incoming_invites[0];
        assert_eq!(received.join_token, code);
        assert!(received.save_name.is_empty() && received.mod_pack_hash.is_empty());
        assert_eq!(received.status, InviteStatus::Pending);
        assert!(app.p2p_role.is_none() && app.p2p_handle.is_none());
        received.status = InviteStatus::Declined;
        app.handle_saved_friend_signal(sender, signal);
        assert_eq!(app.coop_hub.incoming_invites[0].status, InviteStatus::Declined);
    }

    #[test]
    fn durable_friends_store_only_minimal_contacts_and_revoke_on_removal() {
        let (key, _) = test_pair();
        let (different_key, _) = test_pair();
        let mut store = crate::coop_hub::CoopHubStore::default();
        let lan: SocketAddr = "10.211.55.2:49329".parse().unwrap();
        let public: SocketAddr = "203.0.113.42:49329".parse().unwrap();
        assert!(save_contact(&mut store, " Alice\u{0000}  ", CoopTransportMode::Lan, lan, key));
        assert!(!save_contact(&mut store, "Alice", CoopTransportMode::Lan, lan, different_key));
        assert!(save_contact(&mut store, "Bob", CoopTransportMode::StunP2p, public, key));
        let alice = &store.saved_peers[0];
        let alice_id = alice.id.clone();
        assert_eq!(alice.nickname, "Alice");
        assert_eq!(alice.endpoint, "10.211.55.2:24650");
        assert!(!alice.online);
        assert!(store.saved_peers[1].endpoint.is_empty());
        assert_eq!(store.friend_pair_keys.get(&alice_id).unwrap().active_key(), Some(key));

        let path = crate::util::unique_temp_path("junimo-friends", ".json");
        let key_path = crate::util::unique_temp_path("junimo-friends-credential", ".json");
        crate::coop_hub::save_coop_hub_store_to(&path, &store).unwrap();
        crate::coop_hub::save_friend_pair_keys_to(&key_path, &store).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        for sensitive in [
            "10.211.55.2:49329", "203.0.113.42", "JBOX", "last_room_name", "online",
            "last_seen_ms", "friend_pair_keys", "paired_at_ms",
        ] {
            assert!(!raw.contains(sensitive), "unexpected persisted detail: {sensitive}");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        let mut loaded = crate::coop_hub::load_coop_hub_store_from(&path);
        assert!(loaded.friend_pair_keys.is_empty());
        crate::coop_hub::load_friend_pair_keys_from(&key_path, &mut loaded);
        assert!(loaded.friend_pair_keys.contains_key(&alice_id));
        store.saved_peers.remove(0);
        crate::coop_hub::save_friend_pair_keys_to(&key_path, &store).unwrap();
        crate::coop_hub::load_friend_pair_keys_from(&key_path, &mut loaded);
        assert!(loaded.friend_pair_keys.is_empty());
        let _ = std::fs::remove_file(path);
        let _ = std::fs::remove_file(key_path);
    }
}
