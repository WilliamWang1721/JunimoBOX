//! Opt-in via an explicit Join using a versioned direct invite. No DNS, discovery,
//! port guessing, server or additional listener. Probes are not game sessions.
use super::{stun, CoopKeypair, GameSocket, URL_SAFE_NO_PAD};
use crate::coop_crypto::{fill_random, hkdf_sha256_expand_64, sha256, x25519};
use base64::Engine;
use ring::hmac;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::{Duration, Instant};

pub(crate) const PREFIX: &str = "JBOXCOOP2:";
pub(super) const QUERY: &[u8; 4] = b"JBPQ";
pub(super) const REPLY: &[u8; 4] = b"JBPR";
// 32-byte room public key, 16-byte invitation secret, two IPv4 endpoints,
// 11-byte LAN hint and a 4-byte transcription checksum. 110 ASCII characters
// including prefix, under both the clipboard and the room UI limits.
const PAYLOAD: usize = 75;
const QUERY_LEN: usize = 4 + 32 + 16 + 32;
const REPLY_LEN: usize = 4 + 16 + 32;
const SEND_MS: [u64; 5] = [0, 300, 800, 1650, 3100];
const BUDGET: Duration = Duration::from_secs(5);
const LAN_LEAD: Duration = Duration::from_millis(75);

// Intentionally no Debug or serde: the code is a room-scoped bearer secret,
// not something to copy into a log, preset or persistent friend record.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct DirectInvite {
    pub(super) host_key: [u8; 32],
    secret: [u8; 16],
    primary: SocketAddr,
    alternate: Option<SocketAddr>,
    lan_hint: [u8; 11],
}

fn private_host(ip: Ipv4Addr) -> bool {
    ip.is_private() && !matches!(ip.octets()[3], 0 | 255)
}

fn endpoint_bytes(addr: SocketAddr) -> [u8; 6] {
    let SocketAddr::V4(addr) = addr else {
        unreachable!("only validated IPv4 endpoints")
    };
    let mut out = [0; 6];
    out[..4].copy_from_slice(&addr.ip().octets());
    out[4..].copy_from_slice(&addr.port().to_be_bytes());
    out
}

fn public_endpoint(bytes: &[u8]) -> Option<SocketAddr> {
    let ip = Ipv4Addr::from(<[u8; 4]>::try_from(&bytes[..4]).ok()?);
    let addr = SocketAddr::from((ip, u16::from_be_bytes([bytes[4], bytes[5]])));
    stun::is_public_endpoint(addr).then_some(addr)
}

// Give a peer which already knows the local prefix a way to check it,
// rather than sharing the entire private endpoint in the clear. The prefix
// space is small; this hint is NOT confidential and never authenticates a path.
fn lan_hint(addr: SocketAddr, secret: &[u8; 16]) -> [u8; 11] {
    let mut hint = [0; 11];
    let IpAddr::V4(ip) = addr.ip() else {
        return hint;
    };
    if !private_host(ip) || addr.port() < 1024 {
        return hint;
    }
    let bytes = endpoint_bytes(addr);
    hint[..3].copy_from_slice(&bytes[3..]);
    let mac = hmac::sign(&hmac::Key::new(hmac::HMAC_SHA256, secret), &bytes);
    hint[3..].copy_from_slice(&mac.as_ref()[..8]);
    hint
}

impl DirectInvite {
    pub(super) fn new(
        host_key: [u8; 32],
        primary: SocketAddr,
        alternate: Option<SocketAddr>,
        local: Option<SocketAddr>,
    ) -> Result<Self, String> {
        let mut secret = [0; 16];
        fill_random(&mut secret)?;
        if !stun::is_public_endpoint(primary) || host_key == [0; 32] || secret == [0; 16] {
            return Err(crate::i18n::localize_str("连接失败，可以重试。").into_owned());
        }
        Ok(Self {
            host_key,
            secret,
            primary,
            alternate: alternate.filter(|&a| a != primary && stun::is_public_endpoint(a)),
            lan_hint: local.map_or([0; 11], |addr| lan_hint(addr, &secret)),
        })
    }

    pub(crate) fn primary(&self) -> SocketAddr {
        self.primary
    }

    pub(crate) fn encode(&self) -> String {
        let mut bytes = [0; PAYLOAD];
        bytes[..32].copy_from_slice(&self.host_key);
        bytes[32..48].copy_from_slice(&self.secret);
        bytes[48..54].copy_from_slice(&endpoint_bytes(self.primary));
        if let Some(other) = self.alternate {
            bytes[54..60].copy_from_slice(&endpoint_bytes(other));
        }
        bytes[60..71].copy_from_slice(&self.lan_hint);
        let checksum = sha256(&bytes[..71]);
        bytes[71..].copy_from_slice(&checksum[..4]);
        format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(bytes))
    }

    pub(crate) fn decode(code: &str) -> Option<Self> {
        let text = code.trim().strip_prefix(PREFIX)?;
        if text.len() != PAYLOAD * 4 / 3 {
            return None;
        }
        let bytes: [u8; PAYLOAD] = URL_SAFE_NO_PAD.decode(text).ok()?.try_into().ok()?;
        if bytes[71..] != sha256(&bytes[..71])[..4]
            || bytes[..32] == [0; 32]
            || bytes[32..48] == [0; 16]
        {
            return None;
        }
        let primary = public_endpoint(&bytes[48..54])?;
        let alternate = if bytes[54..60] == [0; 6] {
            None
        } else {
            let second = public_endpoint(&bytes[54..60])?;
            if second == primary {
                return None;
            }
            Some(second)
        };
        let hint: [u8; 11] = bytes[60..71].try_into().ok()?;
        if hint != [0; 11]
            && (matches!(hint[0], 0 | 255) || u16::from_be_bytes([hint[1], hint[2]]) < 1024)
        {
            return None;
        }
        Some(Self {
            host_key: bytes[..32].try_into().ok()?,
            secret: bytes[32..48].try_into().ok()?,
            primary,
            alternate,
            lan_hint: hint,
        })
    }

    pub(crate) fn includes(&self, peer: SocketAddr) -> bool {
        self.primary == peer
            || self.alternate == Some(peer)
            || (self.lan_hint != [0; 11] && lan_hint(peer, &self.secret) == self.lan_hint)
    }

    fn nearby(&self, mapped: SocketAddr, local: Option<Ipv4Addr>) -> Option<SocketAddr> {
        // A matching public IP alone (e.g. carrier NAT) is not evidence of
        // LAN reachability. Limit this optimization to the same private /24,
        // the exact advertised host+port, and never our own address.
        let ip = local?;
        if self.lan_hint == [0; 11]
            || !private_host(ip)
            || !(self.primary.ip() == mapped.ip()
                || self.alternate.is_some_and(|a| a.ip() == mapped.ip()))
        {
            return None;
        }
        let mut octets = ip.octets();
        octets[3] = self.lan_hint[0];
        let host = Ipv4Addr::from(octets);
        let port = u16::from_be_bytes([self.lan_hint[1], self.lan_hint[2]]);
        let addr = SocketAddr::from((host, port));
        (host != ip && self.includes(addr)).then_some(addr)
    }

    fn query_key(&self) -> hmac::Key {
        hmac::Key::new(hmac::HMAC_SHA256, &self.secret)
    }

    fn reply_key(&self, local: &CoopKeypair, remote: &[u8; 32]) -> Option<hmac::Key> {
        if local.public == *remote {
            return None;
        }
        let shared = x25519(&local.secret, remote);
        if shared == [0; 32] {
            return None;
        }
        // Separate from all AEAD, friend pairing and save-transfer key material.
        let key = hkdf_sha256_expand_64(&shared, &self.secret, b"JunimoBox-Coop-direct-path-v1");
        Some(hmac::Key::new(hmac::HMAC_SHA256, &key[..32]))
    }
}

/// The host does not allocate a peer, claim a seat or learn any user/Mod
/// metadata from these datagrams. Only a subsequent normal handshake can do so.
pub(super) struct Responder {
    invite: DirectInvite,
    window: Instant,
    remaining: u8,
}

impl Responder {
    pub(super) fn new(invite: DirectInvite, now: Instant) -> Self {
        Self {
            invite,
            window: now,
            remaining: 32,
        }
    }

    pub(super) fn reply(
        &mut self,
        data: &[u8],
        local: &CoopKeypair,
        now: Instant,
    ) -> Option<[u8; REPLY_LEN]> {
        if now.saturating_duration_since(self.window) >= Duration::from_secs(1) {
            self.window = now;
            self.remaining = 32;
        }
        if data.len() != QUERY_LEN
            || !data.starts_with(QUERY)
            || self.remaining == 0
            || hmac::verify(&self.invite.query_key(), &data[..52], &data[52..]).is_err()
        {
            return None;
        }
        self.remaining -= 1; // global cap on authenticated ECDH work and replies
        let key = self.invite.reply_key(local, data[4..36].try_into().ok()?)?;
        let mut reply = [0; REPLY_LEN];
        reply[..4].copy_from_slice(REPLY);
        reply[4..20].copy_from_slice(&data[36..52]);
        let proof = hmac::sign(&key, &reply[..20]);
        reply[20..].copy_from_slice(proof.as_ref());
        Some(reply)
    }
}

struct Probe {
    addr: SocketAddr,
    data: [u8; QUERY_LEN],
    delay: Duration,
    sent: usize,
    last_sent: Option<Instant>,
}

pub(super) struct Attempt {
    pub(super) invite: DirectInvite,
    started: Instant,
    key: hmac::Key,
    paths: Vec<Probe>,
}

impl Attempt {
    pub(super) fn new(
        invite: DirectInvite,
        guest: &CoopKeypair,
        mapped: SocketAddr,
        local: Option<Ipv4Addr>,
        started: Instant,
    ) -> Result<Self, String> {
        let key = invite
            .reply_key(guest, &invite.host_key)
            .ok_or_else(|| crate::i18n::localize_str("联机码无效，请核对后再试。").into_owned())?;
        let nearby = invite.nearby(mapped, local);
        let mut paths = Vec::with_capacity(3);
        for addr in nearby
            .into_iter()
            .chain([invite.primary])
            .chain(invite.alternate)
        {
            let mut data = [0; QUERY_LEN];
            data[..4].copy_from_slice(QUERY);
            data[4..36].copy_from_slice(&guest.public);
            fill_random(&mut data[36..52])?;
            let proof = hmac::sign(&invite.query_key(), &data[..52]);
            data[52..].copy_from_slice(proof.as_ref());
            let delay = if nearby.is_some() && Some(addr) != nearby {
                LAN_LEAD
            } else {
                Duration::ZERO
            };
            paths.push(Probe {
                addr,
                data,
                delay,
                sent: 0,
                last_sent: None,
            });
        }
        Ok(Self {
            invite,
            started,
            key,
            paths,
        })
    }

    pub(super) fn expired(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) >= BUDGET
    }

    pub(super) fn send_due(&mut self, sock: &GameSocket, now: Instant) {
        self.poll(now, |addr, bytes| sock.send_to(bytes, addr).is_ok());
    }

    fn poll(&mut self, now: Instant, mut send: impl FnMut(SocketAddr, &[u8]) -> bool) {
        if self.expired(now) {
            return;
        }
        let elapsed = now.saturating_duration_since(self.started);
        for path in &mut self.paths {
            let Some(&ms) = SEND_MS.get(path.sent) else {
                continue;
            };
            if elapsed >= path.delay + Duration::from_millis(ms) {
                // No catch-up burst after the system sleeps or a delayed worker tick.
                while SEND_MS
                    .get(path.sent)
                    .is_some_and(|&t| elapsed >= path.delay + Duration::from_millis(t))
                {
                    path.sent += 1;
                }
                if send(path.addr, &path.data) {
                    path.last_sent = Some(now);
                }
            }
        }
    }

    pub(super) fn verify(&self, from: SocketAddr, data: &[u8], now: Instant) -> Option<Duration> {
        if data.len() != REPLY_LEN || !data.starts_with(REPLY) || self.expired(now) {
            return None;
        }
        let path = self.paths.iter().find(|p| p.addr == from)?;
        let sent = path.last_sent?;
        if data[4..20] != path.data[36..52] {
            return None;
        }
        hmac::verify(&self.key, &data[..20], &data[20..]).ok()?;
        Some(now.saturating_duration_since(sent))
    }
}

#[cfg(test)]
pub(crate) fn fixture_invite() -> DirectInvite {
    // Synthetic observations for codec and UI tests only. Socket tests replace
    // *all* routes with bound loopback endpoints before creating a join.
    DirectInvite::new(
        CoopKeypair::generate().unwrap().public,
        ([11, 12, 13, 14], 47001).into(),
        Some(([11, 12, 13, 15], 47002).into()),
        Some(([192, 168, 12, 8], 48000).into()),
    )
    .unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::p2p::{
        decode_peer_code, encode_peer_code_for, resolve_invite_target, start_coop_with_binder,
        BoundSession, CoopSessionMode, CoopStartConfig, CoopTransportMode, NatType, P2pEvent,
        P2pRole, P2pTunnelHandle,
    };
    use std::net::UdpSocket;
    use std::sync::{atomic::AtomicBool, mpsc::Sender};

    #[test]
    fn versioned_code_is_bounded_canonical_and_never_flattened() {
        let invite = fixture_invite();
        let code = invite.encode();
        assert_eq!(code.len(), 110);
        assert!(DirectInvite::decode(&code) == Some(invite));
        assert!(decode_peer_code(&code).is_none());
        assert!(resolve_invite_target(&code).is_none());
        let legacy = encode_peer_code_for(CoopTransportMode::StunP2p, invite.primary);
        assert_eq!(decode_peer_code(&legacy), Some(invite.primary));
        assert!(DirectInvite::decode(&legacy).is_none());
        for invalid in [
            code[..109].to_owned(),
            format!("{code}="),
            format!("{code}{code}"),
            code.replace(PREFIX, "JBOXCOOP3:"),
        ] {
            assert!(DirectInvite::decode(&invalid).is_none());
        }
        let mut corrupt = code.clone().into_bytes();
        corrupt[48] = if corrupt[48] == b'Z' { b'W' } else { b'Z' };
        assert!(DirectInvite::decode(std::str::from_utf8(&corrupt).unwrap()).is_none());
        let mut bad = invite;
        for invalid in [
            "127.0.0.1:10",
            "0.0.0.0:42",
            "10.2.1.1:5555",
            "169.254.10.1:9000",
            "11.12.13.14:0",
            "239.0.0.5:5000",
            "255.255.255.255:99",
        ] {
            let address = invalid.parse().unwrap();
            bad.primary = address;
            assert!(DirectInvite::decode(&bad.encode()).is_none());
            bad.primary = invite.primary;
            bad.alternate = Some(address);
            assert!(DirectInvite::decode(&bad.encode()).is_none());
            bad = invite;
        }
        bad.alternate = Some(bad.primary);
        assert!(DirectInvite::decode(&bad.encode()).is_none());
        let single =
            DirectInvite::new(invite.host_key, invite.primary, Some(invite.primary), None).unwrap();
        assert!(single.alternate.is_none());
        assert!(DirectInvite::decode(&single.encode()) == Some(single));
    }

    #[test]
    fn only_same_subnet_hint_can_get_a_head_start_and_all_probes_are_bounded() {
        let invite = fixture_invite();
        let lan = ([192, 168, 12, 8], 48000).into();
        let local = Some(Ipv4Addr::new(192, 168, 12, 30));
        let mapped = ([11, 12, 13, 14], 49000).into();
        assert_eq!(invite.nearby(mapped, local), Some(lan));
        assert!(invite
            .nearby(([11, 12, 13, 19], 49000).into(), local)
            .is_none());
        for invalid in [
            None,
            Some(Ipv4Addr::LOCALHOST),
            Some(Ipv4Addr::new(192, 168, 13, 30)),
            Some(Ipv4Addr::new(192, 168, 12, 8)),
            Some(Ipv4Addr::new(192, 168, 12, 255)),
        ] {
            assert!(invite.nearby(mapped, invalid).is_none());
        }
        for invalid in [
            "192.168.12.255:5000",
            "192.168.12.0:5000",
            "192.168.12.1:53",
            "127.0.0.1:5000",
        ] {
            assert_eq!(lan_hint(invalid.parse().unwrap(), &invite.secret), [0; 11]);
        }
        let now = Instant::now();
        let guest = CoopKeypair::generate().unwrap();
        let mut attempt = Attempt::new(invite, &guest, mapped, local, now).unwrap();
        let mut sent = Vec::new();
        attempt.poll(now, |a, _| {
            sent.push(a);
            true
        });
        assert_eq!(sent, [lan]);
        for ms in 1..5500 {
            attempt.poll(now + Duration::from_millis(ms), |a, p| {
                assert_eq!(p.len(), QUERY_LEN);
                sent.push(a);
                true
            });
        }
        assert_eq!(sent.len(), 3 * SEND_MS.len());
        for addr in [lan, invite.primary, invite.alternate.unwrap()] {
            assert_eq!(sent.iter().filter(|&&x| x == addr).count(), SEND_MS.len());
        }
        let mut paused = Attempt::new(invite, &guest, mapped, None, now).unwrap();
        let mut count = 0;
        for _ in 0..5 {
            paused.poll(now + Duration::from_secs(4), |_, _| {
                count += 1;
                true
            });
        }
        assert_eq!(count, 2);
    }

    #[test]
    fn proof_requires_a_sent_challenge_matching_endpoint_room_key_and_deadline() {
        let mut invite = fixture_invite();
        let host = CoopKeypair::generate().unwrap();
        let guest = CoopKeypair::generate().unwrap();
        invite.host_key = host.public;
        let now = Instant::now();
        let mut responder = Responder::new(invite, now);
        let mut attempt = Attempt::new(invite, &guest, invite.primary, None, now).unwrap();
        let query = attempt.paths[0].data;
        let reply = responder.reply(&query, &host, now).unwrap();
        assert!(reply.len() < query.len());
        let verify = |a: &Attempt, from, data: &[u8]| a.verify(from, data, now);
        assert!(verify(&attempt, invite.primary, &reply).is_none());
        attempt.poll(now, |_, _| true);
        assert!(verify(&attempt, invite.primary, &reply).is_some());
        assert!(verify(&attempt, invite.alternate.unwrap(), &reply).is_none());
        assert!(verify(&attempt, invite.primary, &reply[..45]).is_none());
        assert!(attempt
            .verify(invite.primary, &reply, now + BUDGET)
            .is_none());

        let mut later = Attempt::new(invite, &guest, invite.primary, None, now).unwrap();
        later.poll(now, |_, _| true);
        assert!(verify(&later, invite.primary, &reply).is_none());
        let wrong_key = CoopKeypair::generate().unwrap();
        let wrong_proof = responder.reply(&query, &wrong_key, now).unwrap();
        assert!(verify(&attempt, invite.primary, &wrong_proof).is_none());
        let mut changed = query;
        changed[36] ^= 1;
        assert!(responder.reply(&changed, &host, now).is_none());
        let mut old_room = Responder::new(fixture_invite(), now);
        assert!(old_room.reply(&query, &host, now).is_none());
        assert_eq!(old_room.remaining, 32);
        responder.remaining = 0;
        assert!(responder.reply(&query, &host, now).is_none());
        assert!(responder
            .reply(&query, &host, now + Duration::from_secs(1))
            .is_some());
    }

    // No public sockets or DNS. The artificial public mapping goes only to the
    // normal codec. Both real workers bind to localhost on ephemeral ports.
    fn loopback_bind(
        _: &CoopStartConfig,
        _: &Sender<P2pEvent>,
        _: &AtomicBool,
    ) -> Result<BoundSession, String> {
        let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        socket
            .set_read_timeout(Some(Duration::from_millis(10)))
            .unwrap();
        let address = ([11, 12, 13, 14], socket.local_addr().unwrap().port()).into();
        Ok((GameSocket::System(socket), address, NatType::Unknown, None))
    }

    #[track_caller]
    fn event<T>(
        client: &P2pTunnelHandle,
        phase: &str,
        select: impl Fn(P2pEvent) -> Option<T>,
    ) -> T {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            let event = client
                .rx
                .recv_timeout(end.saturating_duration_since(Instant::now()))
                .unwrap_or_else(|e| panic!("{phase}: {e}"));
            match event {
                P2pEvent::Failed(reason) | P2pEvent::PeerDisconnected { reason, .. } => {
                    panic!("{phase}: {reason}")
                }
                event => {
                    if let Some(value) = select(event) {
                        return value;
                    }
                }
            }
        }
    }

    fn worker(role: P2pRole) -> (P2pTunnelHandle, SocketAddr, String) {
        let client = start_coop_with_binder(
            CoopStartConfig {
                role,
                transport: CoopTransportMode::StunP2p,
                session_mode: CoopSessionMode::Duo,
                display_name: format!("{role:?}"),
                room_name: "loopback".into(),
                smapi_version: "4.3".into(),
                game_version: "1.6".into(),
                tailscale_ip: None,
                embedded: None,
                encrypt_traffic: true,
                require_host_approval: true,
                advertise_lan_room: false,
                local_mods: Vec::new(),
            },
            None,
            loopback_bind,
        );
        let (mut addr, code) = event(&client, "room worker startup", |ev| match ev {
            P2pEvent::EndpointReady {
                bind_addr,
                share_code,
                ..
            } => Some((bind_addr, share_code)),
            _ => None,
        });
        addr.set_ip(Ipv4Addr::LOCALHOST.into());
        (client, addr, code)
    }

    fn ready_for_approval(client: &P2pTunnelHandle, expected: SocketAddr) {
        event(client, "waiting for host consent", |ev| match ev {
            P2pEvent::Connected { .. }
            | P2pEvent::HubPayload { .. }
            | P2pEvent::FriendPaired { .. } => {
                panic!("probes and verification do not grant admission")
            }
            P2pEvent::PeerUpdated(peer) => {
                assert_eq!(
                    peer.peer_addr, expected,
                    "only the selected path may take a seat"
                );
                assert!(!peer.admitted && !peer.can_share_room());
                (peer.encrypted && peer.remote_mods.is_some()).then_some(())
            }
            _ => None,
        });
    }

    #[test]
    fn two_workers_only_win_once_require_consent_and_ignore_late_routes() {
        let (host, host_addr, code) = worker(P2pRole::Host);
        let (guest, guest_addr, _) = worker(P2pRole::Guest);
        let delayed = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        delayed
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut invite = DirectInvite::decode(&code).unwrap();
        invite.primary = delayed.local_addr().unwrap();
        invite.alternate = Some(host_addr);
        invite.lan_hint = [0; 11];
        guest.join_direct(invite);
        let mut buffer = [0; 1024];
        let (n, from) = delayed.recv_from(&mut buffer).unwrap();
        assert_eq!(from, guest_addr);
        assert_eq!(&buffer[..4], QUERY);
        delayed.send_to(&buffer[..n], host_addr).unwrap();
        let late = loop {
            let (n, from) = delayed.recv_from(&mut buffer).unwrap();
            if from == host_addr {
                break buffer[..n].to_vec();
            }
            assert_eq!(&buffer[..4], QUERY);
        };
        assert_eq!(&late[..4], REPLY);
        ready_for_approval(&host, guest_addr);
        ready_for_approval(&guest, host_addr);
        delayed.send_to(&late, guest_addr).unwrap();
        // Ordered over the same command queue; pre-approval data must be dropped.
        host.send_hub_payload(guest_addr, b"before approval".to_vec());
        host.approve_peer(guest_addr);
        for (client, expected) in [(&host, guest_addr), (&guest, host_addr)] {
            event(client, "authenticated admission", |ev| match ev {
                P2pEvent::Connected { peer, .. } => {
                    assert_eq!(peer, expected);
                    Some(())
                }
                P2pEvent::PeerUpdated(p) => {
                    assert_eq!(p.peer_addr, expected);
                    None
                }
                P2pEvent::HubPayload { .. } => panic!("unexpected pre-approval frame"),
                _ => None,
            });
        }
        host.send_hub_payload(guest_addr, b"after approval".to_vec());
        guest.send_hub_payload(host_addr, b"confirmed".to_vec());
        for (client, expected, data) in [
            (&guest, host_addr, &b"after approval"[..]),
            (&host, guest_addr, &b"confirmed"[..]),
        ] {
            event(client, "encrypted room data", |ev| match ev {
                P2pEvent::HubPayload { peer, payload } => {
                    assert_eq!(peer, expected);
                    assert_eq!(payload, data);
                    Some(())
                }
                P2pEvent::PeerUpdated(p) => {
                    assert_eq!(p.peer_addr, expected);
                    None
                }
                _ => None,
            });
        }
    }

    #[test]
    fn stale_invite_times_out_without_allocating_a_seat_or_downgrading() {
        let (host, host_addr, _) = worker(P2pRole::Host);
        let (guest, _, _) = worker(P2pRole::Guest);
        let mut stale = fixture_invite();
        stale.primary = host_addr;
        stale.alternate = None;
        stale.lan_hint = [0; 11];
        guest.join_direct(stale);
        guest.add_peer(host_addr); // must not override the explicit versioned join
        event(&guest, "expired room", |ev| match ev {
            P2pEvent::PeerTimedOut { peer, .. } => {
                assert_eq!(peer, host_addr);
                Some(())
            }
            P2pEvent::PeerUpdated(_) | P2pEvent::Connected { .. } => panic!("unexpected downgrade"),
            _ => None,
        });
        assert!(host
            .rx
            .try_iter()
            .all(|ev| matches!(ev, P2pEvent::Status(_))));
    }

    #[test]
    fn explicitly_chosen_legacy_join_still_works_with_new_host() {
        let (host, host_addr, code) = worker(P2pRole::Host);
        let (guest, guest_addr, _) = worker(P2pRole::Guest);
        let invite = DirectInvite::decode(&code).unwrap();
        let legacy = encode_peer_code_for(CoopTransportMode::StunP2p, invite.primary);
        let mut endpoint = decode_peer_code(&legacy).unwrap();
        endpoint.set_ip(Ipv4Addr::LOCALHOST.into());
        assert_eq!(endpoint, host_addr);
        guest.add_peer(endpoint);
        ready_for_approval(&host, guest_addr);
        ready_for_approval(&guest, host_addr);
    }
}
