//! Optional direct save transfer. Nothing here reads paths, installs files,
//! relays requests, or opens a socket. Both players must verify this session.
use super::*;
use std::sync::mpsc::SyncSender;
pub(super) const TAG: &[u8; 4] = b"JBS1";
pub const MAX_BYTES: usize = 16 * 1024 * 1024;
const HELLO: u8 = 1;
const OFFER: u8 = 2;
const ACCEPT: u8 = 3;
const CHUNK: u8 = 4;
const ACK: u8 = 5;
const DONE: u8 = 6;
const CANCEL: u8 = 7;
const BUSY: u8 = 8;
const WINDOW: usize = 16;
const HEADER: usize = 25;
const RETRY: Duration = Duration::from_millis(350);
const IDLE: Duration = Duration::from_secs(35);
const WAIT: Duration = Duration::from_secs(120);
const LIMIT: Duration = Duration::from_secs(900);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub peer: SocketAddr,
    pub code: String,
    pub label: String,
    pub size: usize,
    pub digest: [u8; 32],
    pub ticket: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Busy,
    Unsupported,
    Invalid,
    Cancelled,
    Timeout,
    Integrity,
    Disconnected,
}
pub enum Event {
    Ready {
        peer: SocketAddr,
        code: String,
    },
    Departed {
        peer: SocketAddr,
    },
    Offered(Offer),
    Sending(Offer),
    Progress {
        offer: Offer,
        percent: u8,
        sending: bool,
    },
    Received {
        offer: Offer,
        bytes: Vec<u8>,
    },
    Delivered(Offer),
    Failed {
        peer: SocketAddr,
        ticket: u64,
        reason: Failure,
    },
}
enum Command {
    Offer(SocketAddr, String, String, Vec<u8>),
    Accept(Offer),
    Cancel(Offer),
}
pub(super) struct Client {
    commands: SyncSender<Command>,
    events: Receiver<Event>,
}

fn label_ok(s: &str) -> bool {
    !s.is_empty() && s.len()<=200 && s.trim()==s &&
    s.rsplit_once('_').is_some_and(|(player,id)| !player.is_empty() && !id.is_empty()
        && id.bytes().all(|b|b.is_ascii_digit()))
        && !s.chars().any(|c| c.is_control() || "/\\:*?\"<>|".contains(c)
        || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{200b}'..='\u{200f}'|'\u{feff}'))
}
fn digest(bytes: &[u8]) -> [u8; 32] {
    ring::digest::digest(&ring::digest::SHA256, bytes)
        .as_ref()
        .try_into()
        .unwrap()
}

impl P2pTunnelHandle {
    pub fn poll_save_event(&self) -> Option<Event> {
        self.saves.events.try_recv().ok()
    }
    pub fn offer_save(
        &self,
        peer: SocketAddr,
        verified_code: &str,
        label: String,
        bytes: Vec<u8>,
    ) -> bool {
        !self.stop_flag.load(Ordering::Relaxed)
            && label_ok(&label)
            && verified_code.len() == 35
            && (1..=MAX_BYTES).contains(&bytes.len())
            && self
                .saves
                .commands
                .try_send(Command::Offer(peer, verified_code.into(), label, bytes))
                .is_ok()
    }
    pub fn accept_save(&self, offer: &Offer, verified_code: &str) -> bool {
        !self.stop_flag.load(Ordering::Relaxed)
            && offer.code == verified_code
            && self
                .saves
                .commands
                .try_send(Command::Accept(offer.clone()))
                .is_ok()
    }
    pub fn cancel_save(&self, offer: &Offer) -> bool {
        self.saves
            .commands
            .try_send(Command::Cancel(offer.clone()))
            .is_ok()
    }
}

// A link exists only as long as its exact admitted peer and cipher live.
// HELLO is encrypted and echoes both fresh challenges. Older clients ignore
// the versioned tag; there is never a fallback to Mod or plaintext packets.
struct Link {
    local: u64,
    remote: u64,
    code: Option<String>,
    next_hello: Instant,
    hello_until: Instant,
    last_ticket: u64,
    receipt: Option<(u64, Instant, [u8; 32])>,
    // Only a terminal decision, never an offer, consent, or archive. The
    // containing link is discarded on departure, rekey or loss of admission.
    cancelled: Option<(u64, Instant, u8)>,
}
fn allowed(p: &PeerSession) -> bool {
    p.can_share_room()
        && p.rejected_reason.is_none()
        && p.save_epoch != 0
        && matches!(
            p.version_check.status,
            CheckStatus::Pass | CheckStatus::Warn
        )
}
impl Link {
    fn send(&self, p: &mut PeerSession, socket: &GameSocket, kind: u8, id: u64, data: &[u8]) {
        if !allowed(p) || self.local != p.save_epoch || (kind != HELLO && self.code.is_none()) {
            return;
        }
        let mut raw = Vec::with_capacity(HEADER + data.len());
        raw.extend_from_slice(&self.local.to_be_bytes());
        raw.extend_from_slice(&self.remote.to_be_bytes());
        raw.push(kind);
        raw.extend_from_slice(&id.to_be_bytes());
        raw.extend_from_slice(data);
        let mut packet = TAG.to_vec();
        packet.extend_from_slice(&p.cipher.as_mut().unwrap().seal_packet(TAG, &raw));
        let _ = socket.send_to(&packet, p.addr);
    }
}

enum Stage {
    Sending {
        bytes: Vec<u8>,
        accepted: bool,
        base: usize,
        slots: VecDeque<(Instant, bool)>,
    },
    Pending,
    Receiving {
        bytes: Vec<u8>,
        seen: Vec<bool>,
        count: usize,
    },
}
struct Transfer {
    offer: Offer,
    stage: Stage,
    created: Instant,
    deadline: Instant,
    resend: Instant,
    percent: u8,
}
impl Transfer {
    fn new(offer: Offer, stage: Stage, now: Instant) -> Self {
        Self {
            offer,
            stage,
            created: now,
            deadline: now + WAIT,
            resend: now,
            percent: 0,
        }
    }
    fn progress(&mut self, tx: &SyncSender<Event>, done: usize, sending: bool, now: Instant) {
        self.deadline = now + IDLE;
        let pct = (done * 100 / self.offer.size.div_ceil(CHUNK_SIZE)).min(99) as u8;
        if pct >= self.percent + 5 {
            self.percent = pct;
            let _ = tx.try_send(Event::Progress {
                offer: self.offer.clone(),
                percent: pct,
                sending,
            });
        }
    }
}
pub(super) struct Worker {
    host: bool,
    tx: SyncSender<Event>,
    commands: Receiver<Command>,
    links: HashMap<SocketAddr, Link>,
    active: Option<Transfer>,
    next_ticket: u64,
}
pub(super) fn channel(host: bool) -> (Client, Worker) {
    let (tx, events) = mpsc::sync_channel(64);
    let (commands, rx) = mpsc::sync_channel(2);
    (
        Client { commands, events },
        Worker {
            host,
            tx,
            commands: rx,
            links: HashMap::new(),
            active: None,
            next_ticket: if host { 1 } else { 2 },
        },
    )
}

fn failed(tx: &SyncSender<Event>, peer: SocketAddr, ticket: u64, reason: Failure) {
    let _ = tx.try_send(Event::Failed {
        peer,
        ticket,
        reason,
    });
}

impl Worker {
    pub(super) fn poll(
        &mut self,
        peers: &mut HashMap<SocketAddr, PeerSession>,
        socket: &GameSocket,
        now: Instant,
    ) {
        self.links.retain(|addr, link| {
            if peers
                .get(addr)
                .is_some_and(|p| p.addr == *addr && allowed(p) && p.save_epoch == link.local)
            {
                return true;
            }
            if self.active.as_ref().is_some_and(|t| t.offer.peer == *addr) {
                let old = self.active.take().unwrap();
                failed(&self.tx, *addr, old.offer.ticket, Failure::Disconnected);
            }
            if link.code.is_some() {
                let _ = self.tx.try_send(Event::Departed { peer: *addr });
            }
            false
        });
        for (&addr, p) in peers.iter_mut() {
            if !allowed(p) || p.addr != addr {
                continue;
            }
            let link = self.links.entry(addr).or_insert_with(|| Link {
                local: p.save_epoch,
                remote: 0,
                code: None,
                next_hello: now,
                hello_until: now + IDLE,
                last_ticket: 0,
                receipt: None,
                cancelled: None,
            });
            // Either side may cancel, including while the other side is
            // waiting for a prompt, so a duplicate OFFER alone isn't enough.
            // Two bounded reminders; each resealed for the replay window.
            if let Some((ticket, at, sent)) = link.cancelled {
                let age = now.saturating_duration_since(at);
                if age >= Duration::from_secs(4) {
                    link.cancelled = None;
                } else if age
                    >= (if sent == 0 {
                        RETRY
                    } else {
                        Duration::from_secs(2)
                    })
                {
                    link.send(p, socket, CANCEL, ticket, &[]);
                    link.cancelled = (sent == 0).then_some((ticket, at, 1));
                }
            }
            if link.code.is_none() && now >= link.next_hello && now < link.hello_until {
                link.send(p, socket, HELLO, 0, &[]);
                link.next_hello = now + Duration::from_secs(1);
            }
        }
        // Bound work and buffer ownership even when the UI is busy.
        for _ in 0..2 {
            let Ok(cmd) = self.commands.try_recv() else {
                break;
            };
            match cmd {
                Command::Offer(peer, code, label, bytes) => {
                    if self.active.is_some() {
                        failed(&self.tx, peer, 0, Failure::Busy);
                        continue;
                    }
                    if self.links.get(&peer).and_then(|l| l.code.as_ref()) != Some(&code) {
                        failed(&self.tx, peer, 0, Failure::Unsupported);
                        continue;
                    }
                    if !label_ok(&label) || !(1..=MAX_BYTES).contains(&bytes.len()) {
                        failed(&self.tx, peer, 0, Failure::Invalid);
                        continue;
                    }
                    let offer = Offer {
                        peer,
                        code,
                        label,
                        size: bytes.len(),
                        digest: digest(&bytes),
                        ticket: self.next_ticket,
                    };
                    self.next_ticket += 2;
                    if self.tx.try_send(Event::Sending(offer.clone())).is_ok() {
                        self.active = Some(Transfer::new(
                            offer,
                            Stage::Sending {
                                bytes,
                                accepted: false,
                                base: 0,
                                slots: VecDeque::new(),
                            },
                            now,
                        ));
                    }
                }
                Command::Accept(offer) => {
                    let Some(t) = self.active.as_mut().filter(|t| {
                        t.offer == offer && matches!(t.stage, Stage::Pending) && now < t.deadline
                    }) else {
                        continue;
                    };
                    t.stage = Stage::Receiving {
                        bytes: vec![0; offer.size],
                        seen: vec![false; offer.size.div_ceil(CHUNK_SIZE)],
                        count: 0,
                    };
                    t.deadline = now + IDLE;
                    t.resend = now;
                }
                Command::Cancel(offer) => {
                    if self.active.as_ref().is_some_and(|t| t.offer == offer) {
                        self.active = None;
                        let link = self.links.get_mut(&offer.peer).unwrap();
                        link.cancelled = Some((offer.ticket, now, 0));
                        link.send(
                            peers.get_mut(&offer.peer).unwrap(),
                            socket,
                            CANCEL,
                            offer.ticket,
                            &[],
                        );
                        failed(&self.tx, offer.peer, offer.ticket, Failure::Cancelled);
                    }
                }
            }
        }
        let Some(t) = self.active.as_mut() else {
            return;
        };
        let o = &t.offer;
        let p = peers.get_mut(&o.peer).unwrap();
        let link = &self.links[&o.peer];
        if now >= t.deadline || now.duration_since(t.created) >= LIMIT {
            link.send(p, socket, CANCEL, o.ticket, &[]);
            failed(&self.tx, o.peer, o.ticket, Failure::Timeout);
            self.active = None;
            return;
        }
        match &mut t.stage {
            Stage::Sending {
                accepted: false, ..
            } if now >= t.resend => {
                let mut body = (o.size as u32).to_be_bytes().to_vec();
                body.extend_from_slice(&o.digest);
                body.extend_from_slice(o.label.as_bytes());
                link.send(p, socket, OFFER, o.ticket, &body);
                t.resend = now + Duration::from_secs(2);
            }
            Stage::Receiving { count: 0, .. } if now >= t.resend => {
                link.send(p, socket, ACCEPT, o.ticket, &o.digest);
                t.resend = now + RETRY;
            }
            Stage::Sending {
                accepted: true,
                bytes,
                base,
                slots,
            } => {
                let total = o.size.div_ceil(CHUNK_SIZE);
                while slots.len() < WINDOW && *base + slots.len() < total {
                    slots.push_back((now, false));
                }
                let mut budget = 4;
                for (offset, (due, acked)) in slots.iter_mut().enumerate() {
                    if *acked || now < *due {
                        continue;
                    }
                    let index = *base + offset;
                    let start = index * CHUNK_SIZE;
                    let mut packet = (index as u32).to_be_bytes().to_vec();
                    packet.extend_from_slice(&bytes[start..(start + CHUNK_SIZE).min(bytes.len())]);
                    link.send(p, socket, CHUNK, o.ticket, &packet);
                    *due = now + RETRY;
                    budget -= 1;
                    if budget == 0 {
                        break;
                    }
                }
            }
            _ => {}
        }
    }

    pub(super) fn receive(
        &mut self,
        p: &mut PeerSession,
        socket: &GameSocket,
        body: &[u8],
        now: Instant,
    ) {
        if !allowed(p) || body.len() > HEADER + CHUNK_SIZE + 4 + 24 {
            return;
        }
        let Some(link) = self
            .links
            .get_mut(&p.addr)
            .filter(|l| l.local == p.save_epoch)
        else {
            return;
        };
        let Some(raw) = p.cipher.as_mut().unwrap().open_packet(TAG, body) else {
            return;
        };
        if raw.len() < HEADER {
            return;
        }
        let from = u64::from_be_bytes(raw[..8].try_into().unwrap());
        let to = u64::from_be_bytes(raw[8..16].try_into().unwrap());
        let kind = raw[16];
        let ticket = u64::from_be_bytes(raw[17..25].try_into().unwrap());
        let data = &raw[HEADER..];
        if from == 0 {
            return;
        }
        if kind == HELLO {
            if ticket != 0
                || !data.is_empty()
                || (to != 0 && to != link.local)
                || (link.code.is_some() && link.remote != from)
            {
                return;
            }
            p.last_seen = now;
            let newly_seen = link.remote != from;
            link.remote = from;
            let confirmed = to == link.local && link.code.is_none();
            if confirmed {
                let (host, guest) = if self.host {
                    (link.local, from)
                } else {
                    (from, link.local)
                };
                let code = p.cipher.as_ref().unwrap().save_code(host, guest);
                if self
                    .tx
                    .try_send(Event::Ready {
                        peer: p.addr,
                        code: code.clone(),
                    })
                    .is_ok()
                {
                    link.code = Some(code);
                }
            }
            if newly_seen || confirmed || (now < link.hello_until && now >= link.next_hello) {
                link.send(p, socket, HELLO, 0, &[]);
                link.next_hello = now + Duration::from_millis(750);
            }
            return;
        }
        let Some(code) = &link.code else {
            return;
        };
        if from != link.remote || to != link.local || ticket == 0 {
            return;
        }
        p.last_seen = now;
        // A sender can retract an offer before its first datagram arrives.
        // Only retire tickets from the remote direction, never create consent.
        if kind == CANCEL && data.is_empty() && (ticket % 2 == 1) != self.host {
            link.last_ticket = link.last_ticket.max(ticket);
        }
        if kind == OFFER {
            if (ticket % 2 == 1) == self.host
                || ticket <= link.last_ticket
                || !(37..=236).contains(&data.len())
            {
                return;
            }
            let size = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
            let Ok(label) = std::str::from_utf8(&data[36..]) else {
                return;
            };
            if !label_ok(label) || !(1..=MAX_BYTES).contains(&size) {
                return;
            }
            link.last_ticket = ticket;
            if self.active.is_some() {
                link.send(p, socket, BUSY, ticket, &[]);
                return;
            }
            let offer = Offer {
                peer: p.addr,
                code: code.clone(),
                label: label.to_owned(),
                size,
                digest: data[4..36].try_into().unwrap(),
                ticket,
            };
            if self.tx.try_send(Event::Offered(offer.clone())).is_ok() {
                self.active = Some(Transfer::new(offer, Stage::Pending, now));
            } else {
                link.send(p, socket, BUSY, ticket, &[]);
            }
            return;
        }
        if kind == CHUNK {
            if let Some((id, until, hash)) = link.receipt {
                if ticket == id && now < until {
                    link.send(p, socket, DONE, ticket, &hash);
                    return;
                }
            }
        }
        let Some(t) = self.active.as_mut().filter(|t| {
            t.offer.peer == p.addr
                && t.offer.ticket == ticket
                && t.offer.code == *code
                && now < t.deadline
                && now.duration_since(t.created) < LIMIT
        }) else {
            return;
        };
        if (kind == CANCEL || kind == BUSY) && data.is_empty() {
            failed(
                &self.tx,
                p.addr,
                ticket,
                if kind == BUSY {
                    Failure::Busy
                } else {
                    Failure::Cancelled
                },
            );
            self.active = None;
            return;
        }
        match (kind, &mut t.stage) {
            (ACCEPT, Stage::Sending { accepted, .. }) if !*accepted && data == t.offer.digest => {
                *accepted = true;
                t.deadline = now + IDLE;
            }
            (
                ACK,
                Stage::Sending {
                    accepted: true,
                    base,
                    slots,
                    ..
                },
            ) if data.len() == 4 => {
                let idx = u32::from_be_bytes(data.try_into().unwrap()) as usize;
                // Never retire the last slot until a digest-verified DONE;
                // its retry can recover a lost final receipt.
                if idx + 1 >= t.offer.size.div_ceil(CHUNK_SIZE) {
                    return;
                }
                let Some(offset) = idx.checked_sub(*base) else {
                    return;
                };
                let Some((_, acked)) = slots.get_mut(offset) else {
                    return;
                };
                if *acked {
                    return;
                }
                *acked = true;
                while slots.front().is_some_and(|(_, ack)| *ack) {
                    slots.pop_front();
                    *base += 1;
                }
                let done = *base;
                t.progress(&self.tx, done, true, now);
            }
            (DONE, Stage::Sending { accepted: true, .. }) if data == t.offer.digest => {
                let _ = self.tx.try_send(Event::Delivered(t.offer.clone()));
                self.active = None;
            }
            (CHUNK, Stage::Receiving { bytes, seen, count }) if data.len() > 4 => {
                let idx = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
                if idx >= seen.len() {
                    return;
                }
                let start = idx * CHUNK_SIZE;
                let end = (start + CHUNK_SIZE).min(t.offer.size);
                if data.len() - 4 != end - start {
                    return;
                }
                if idx + 1 != seen.len() {
                    link.send(p, socket, ACK, ticket, &data[..4]);
                }
                if seen[idx] {
                    return;
                }
                bytes[start..end].copy_from_slice(&data[4..]);
                seen[idx] = true;
                *count += 1;
                if *count < seen.len() {
                    let done = *count;
                    t.progress(&self.tx, done, false, now);
                    return;
                }
                let hash = digest(bytes);
                if hash != t.offer.digest {
                    failed(&self.tx, p.addr, ticket, Failure::Integrity);
                    link.send(p, socket, CANCEL, ticket, &[]);
                } else if self
                    .tx
                    .try_send(Event::Received {
                        offer: t.offer.clone(),
                        bytes: std::mem::take(bytes),
                    })
                    .is_ok()
                {
                    link.receipt = Some((ticket, now + IDLE, hash));
                    link.send(p, socket, DONE, ticket, &hash);
                } else {
                    link.send(p, socket, BUSY, ticket, &[]);
                }
                self.active = None;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    const LABEL: &str = "Farm_12345";
    pub(crate) fn endpoint(role: P2pRole) -> (P2pTunnelHandle, SocketAddr) {
        let h = start_coop_session(CoopStartConfig {
            role,
            transport: CoopTransportMode::Tailscale,
            session_mode: CoopSessionMode::Duo,
            display_name: format!("{role:?}"),
            room_name: "Test".into(),
            smapi_version: "4.3.0".into(),
            game_version: "1.6".into(),
            tailscale_ip: Some(Ipv4Addr::LOCALHOST),
            embedded: None,
            encrypt_traffic: true,
            require_host_approval: true,
            advertise_lan_room: false,
            local_mods: vec![],
        });
        loop {
            match h.rx.recv_timeout(Duration::from_secs(4)).unwrap() {
                P2pEvent::EndpointReady { bind_addr, .. } => {
                    assert!(bind_addr.ip().is_loopback());
                    return (h, bind_addr);
                }
                P2pEvent::Failed(e) => panic!("{e}"),
                _ => {}
            }
        }
    }
    #[track_caller]
    fn event(h: &P2pTunnelHandle) -> Event {
        let deadline = Instant::now() + Duration::from_secs(8);
        loop {
            match h
                .saves
                .events
                .recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .unwrap()
            {
                Event::Progress { .. } => continue,
                e => return e,
            }
        }
    }

    #[test]
    fn two_workers_require_review_verification_consent_then_transfer_both_directions() {
        let (h, host) = endpoint(P2pRole::Host);
        let (g, guest) = endpoint(P2pRole::Guest);
        g.add_peer(host);
        let end = Instant::now() + Duration::from_secs(5);
        loop {
            if let P2pEvent::PeerUpdated(p) =
                h.rx.recv_timeout(end.saturating_duration_since(Instant::now()))
                    .unwrap()
            {
                if p.remote_mods.is_some() && p.crypto_check.status == CheckStatus::Pass {
                    break;
                }
            }
        }
        assert!(h.poll_save_event().is_none() && g.poll_save_event().is_none());
        h.approve_peer(guest);
        let Event::Ready { peer, code } = event(&h) else {
            panic!()
        };
        assert_eq!(peer, guest);
        let Event::Ready { peer, code: other } = event(&g) else {
            panic!()
        };
        assert_eq!(peer, host);
        assert_eq!(code, other);
        assert!(h.offer_save(guest, &"X".repeat(35), LABEL.into(), vec![1]));
        assert!(matches!(
            event(&h),
            Event::Failed {
                ticket: 0,
                reason: Failure::Unsupported,
                ..
            }
        ));
        assert!(h.offer_save(guest, &code, LABEL.into(), vec![1, 2]));
        let Event::Sending(sent) = event(&h) else {
            panic!()
        };
        let Event::Offered(offer) = event(&g) else {
            panic!()
        };
        assert_eq!(sent.ticket, offer.ticket);
        let cancelled = sent.ticket;
        assert!(!g.accept_save(&offer, "wrong"));
        assert!(g.cancel_save(&offer));
        assert!(matches!(
            event(&g),
            Event::Failed {
                reason: Failure::Cancelled,
                ..
            }
        ));
        assert!(matches!(
            event(&h),
            Event::Failed {
                reason: Failure::Cancelled,
                ..
            }
        ));
        for (sender, receiver, dest, src) in [(&h, &g, guest, host), (&g, &h, host, guest)] {
            let body: Vec<u8> = (0..(CHUNK_SIZE * 39 + 29))
                .map(|i| (i % 197) as u8)
                .collect();
            assert!(sender.offer_save(dest, &code, LABEL.into(), body.clone()));
            let Event::Sending(sent) = event(sender) else {
                panic!()
            };
            let Event::Offered(offer) = event(receiver) else {
                panic!()
            };
            assert_eq!(
                (offer.peer, offer.ticket, offer.digest),
                (src, sent.ticket, digest(&body))
            );
            assert_ne!(offer.ticket, cancelled);
            let mut changed = offer.clone();
            changed.digest[0] ^= 1;
            assert!(receiver.accept_save(&changed, &code));
            assert!(receiver
                .saves
                .events
                .recv_timeout(Duration::from_millis(100))
                .is_err());
            assert!(receiver.accept_save(&offer, &code));
            let Event::Received {
                offer: received,
                bytes,
            } = event(receiver)
            else {
                panic!()
            };
            assert_eq!(received, offer);
            assert_eq!(bytes, body);
            assert!(matches!(event(sender), Event::Delivered(done) if done==sent));
        }
        h.kick_peer(guest, "test ended");
        assert!(matches!(event(&h),Event::Departed{peer} if peer==guest));
    }

    struct Fixture {
        peer: PeerSession,
        remote: PeerSession,
        socket: GameSocket,
        receiver: UdpSocket,
        client: Client,
        worker: Worker,
        now: Instant,
        offer: Offer,
    }
    impl Fixture {
        fn new() -> Self {
            let now = Instant::now();
            let (client, mut worker) = channel(false);
            let receiver = UdpSocket::bind("127.0.0.1:0").unwrap();
            receiver
                .set_read_timeout(Some(Duration::from_millis(250)))
                .unwrap();
            let addr = receiver.local_addr().unwrap();
            let relay = UdpSocket::bind("127.0.0.1:0").unwrap();
            let (h, g) = (
                CoopKeypair::generate().unwrap(),
                CoopKeypair::generate().unwrap(),
            );
            let mut peer = PeerSession::new(addr, false, vec![]);
            let mut remote = PeerSession::new(relay.local_addr().unwrap(), true, vec![]);
            peer.set_handshake_cipher(CoopSessionCipher::derive(&g, &h.public, false).unwrap());
            remote.set_handshake_cipher(CoopSessionCipher::derive(&h, &g.public, true).unwrap());
            for p in [&mut peer, &mut remote] {
                p.admitted = true;
                p.crypto_confirmed = true;
                p.encrypt_active = true;
                p.crypto_check.status = CheckStatus::Pass;
                p.version_check.status = CheckStatus::Pass;
            }
            let code = peer
                .cipher
                .as_ref()
                .unwrap()
                .save_code(remote.save_epoch, peer.save_epoch);
            worker.links.insert(
                addr,
                Link {
                    local: peer.save_epoch,
                    remote: remote.save_epoch,
                    code: Some(code.clone()),
                    next_hello: now,
                    hello_until: now,
                    last_ticket: 0,
                    receipt: None,
                    cancelled: None,
                },
            );
            let offer = Offer {
                peer: addr,
                ticket: 1,
                code,
                label: LABEL.into(),
                digest: digest(&[7]),
                size: 1,
            };
            Self {
                peer,
                remote,
                socket: GameSocket::System(relay),
                receiver,
                client,
                worker,
                now,
                offer,
            }
        }
        fn inject(&mut self, kind: u8, data: &[u8]) {
            self.inject_id(1, kind, data);
        }
        fn inject_id(&mut self, id: u64, kind: u8, data: &[u8]) {
            let mut raw = self.remote.save_epoch.to_be_bytes().to_vec();
            raw.extend_from_slice(&self.peer.save_epoch.to_be_bytes());
            raw.push(kind);
            raw.extend_from_slice(&id.to_be_bytes());
            raw.extend_from_slice(data);
            let pkt = self.remote.seal_or_plain(TAG, &raw);
            self.worker
                .receive(&mut self.peer, &self.socket, &pkt[4..], self.now);
        }
        fn take_packet(&mut self) -> u8 {
            let mut buf = [0u8; 1400];
            let n = self.receiver.recv(&mut buf).unwrap();
            self.remote.open_or_plain(TAG, &buf[4..n]).unwrap()[16]
        }
        fn poll(&mut self) {
            let addr = self.peer.addr;
            let mut peers = HashMap::from([(
                addr,
                std::mem::replace(&mut self.peer, PeerSession::new(addr, false, vec![])),
            )]);
            self.worker.poll(&mut peers, &self.socket, self.now);
            self.peer = peers.remove(&addr).unwrap();
        }
        fn pending(&mut self) {
            let mut body = 1u32.to_be_bytes().to_vec();
            body.extend_from_slice(&self.offer.digest);
            body.extend_from_slice(LABEL.as_bytes());
            self.inject(OFFER, &body);
            assert!(matches!(self.client.events.try_recv(),Ok(Event::Offered(o)) if o==self.offer));
        }
        fn accept(&mut self) {
            self.client
                .commands
                .try_send(Command::Accept(self.offer.clone()))
                .ok()
                .unwrap();
            self.poll();
            assert_eq!(self.take_packet(), ACCEPT);
        }
    }
    #[test]
    fn lost_decline_repeats_only_on_the_same_link_and_cannot_reopen_or_cancel_a_new_offer() {
        let mut f = Fixture::new();
        f.pending();
        f.client
            .commands
            .try_send(Command::Cancel(f.offer.clone()))
            .ok()
            .unwrap();
        f.poll();
        assert_eq!(f.take_packet(), CANCEL); // discard first response
        assert!(matches!(
            f.client.events.try_recv(),
            Ok(Event::Failed {
                ticket: 1,
                reason: Failure::Cancelled,
                ..
            })
        ));
        assert!(f.worker.active.is_none());
        let mut body = 1u32.to_be_bytes().to_vec();
        body.extend_from_slice(&f.offer.digest);
        body.extend_from_slice(LABEL.as_bytes());
        f.inject(OFFER, &body);
        f.inject(CHUNK, &[0, 0, 0, 0, 7]);
        assert!(f.client.events.try_recv().is_err());
        f.now += RETRY;
        f.poll();
        assert_eq!(f.take_packet(), CANCEL);
        f.inject_id(3, OFFER, &body);
        let Ok(Event::Offered(new)) = f.client.events.try_recv() else {
            panic!()
        };
        assert_eq!(new.ticket, 3);
        f.client
            .commands
            .try_send(Command::Accept(new))
            .ok()
            .unwrap();
        f.poll();
        assert_eq!(f.take_packet(), ACCEPT);
        f.now += Duration::from_secs(2);
        f.poll();
        assert_eq!(f.take_packet(), CANCEL);
        assert_eq!(f.take_packet(), ACCEPT);
        assert!(f.worker.links[&f.peer.addr].cancelled.is_none());
        f.inject(CANCEL, &[]);
        f.inject_id(3, CHUNK, &[0, 0, 0, 0, 7]);
        assert!(
            matches!(f.client.events.try_recv(),Ok(Event::Received{offer,bytes}) if offer.ticket==3 && bytes==[7])
        );
    }
    #[test]
    fn sender_cancellation_is_bounded_and_rekey_drops_pending_reminders() {
        let mut f = Fixture::new();
        f.client
            .commands
            .try_send(Command::Offer(
                f.peer.addr,
                f.offer.code.clone(),
                LABEL.into(),
                vec![7],
            ))
            .ok()
            .unwrap();
        f.poll();
        let Ok(Event::Sending(o)) = f.client.events.try_recv() else {
            panic!()
        };
        assert_eq!(f.take_packet(), OFFER);
        f.client
            .commands
            .try_send(Command::Cancel(o.clone()))
            .ok()
            .unwrap();
        f.poll();
        assert_eq!(f.take_packet(), CANCEL);
        f.inject_id(o.ticket, ACCEPT, &o.digest);
        f.now += RETRY;
        f.poll();
        assert_eq!(f.take_packet(), CANCEL);
        assert!(f.worker.active.is_none());
        f.peer.set_handshake_cipher(f.peer.cipher.clone().unwrap());
        f.now += Duration::from_secs(2);
        f.poll();
        assert!(f.worker.links[&f.peer.addr].cancelled.is_none());
        assert_eq!(f.take_packet(), HELLO);
    }
    #[test]
    fn sender_retract_before_offer_never_prompts() {
        let mut f = Fixture::new();
        f.inject(CANCEL, &[]);
        let mut body = 1u32.to_be_bytes().to_vec();
        body.extend_from_slice(&f.offer.digest);
        body.extend_from_slice(LABEL.as_bytes());
        f.inject(OFFER, &body);
        assert!(f.client.events.try_recv().is_err() && f.worker.active.is_none());
    }
    #[test]
    fn a_lost_chunk_retries_only_after_explicit_acceptance() {
        let mut f = Fixture::new();
        f.client
            .commands
            .try_send(Command::Offer(
                f.peer.addr,
                f.offer.code.clone(),
                LABEL.into(),
                vec![7],
            ))
            .ok()
            .unwrap();
        f.poll();
        let Event::Sending(o) = f.client.events.try_recv().unwrap() else {
            panic!()
        };
        assert_eq!(f.take_packet(), OFFER);
        f.now += RETRY;
        f.poll();
        f.inject_id(o.ticket, ACCEPT, &o.digest);
        f.poll();
        assert_eq!(f.take_packet(), CHUNK);
        f.now += RETRY;
        f.poll();
        assert_eq!(f.take_packet(), CHUNK);
        f.inject_id(o.ticket, DONE, &o.digest);
        assert!(f
            .client
            .events
            .try_iter()
            .any(|e| matches!(e,Event::Delivered(delivered) if delivered==o)));
        assert!(f.worker.active.is_none());
    }
    #[test]
    fn unsolicited_chunks_and_duplicates_never_publish_a_second_archive() {
        let mut f = Fixture::new();
        let chunk = [0, 0, 0, 0, 7];
        f.inject(CHUNK, &chunk);
        f.pending();
        f.inject(CHUNK, &chunk);
        assert!(f.client.events.try_recv().is_err());
        assert!(matches!(
            f.worker.active.as_ref().unwrap().stage,
            Stage::Pending
        ));
        f.accept();
        f.inject(CHUNK, &chunk);
        assert_eq!(f.take_packet(), DONE);
        assert!(matches!(f.client.events.try_recv(),Ok(Event::Received{bytes,..}) if bytes==[7]));
        f.inject(CHUNK, &chunk);
        assert_eq!(f.take_packet(), DONE);
        assert!(f.client.events.try_recv().is_err());
    }

    #[test]
    fn corrupt_expired_or_rekeyed_transfers_cannot_publish() {
        let mut f = Fixture::new();
        f.pending();
        f.accept();
        f.inject(CHUNK, &[0, 0, 0, 0, 8]);
        assert!(matches!(
            f.client.events.try_recv(),
            Ok(Event::Failed {
                reason: Failure::Integrity,
                ..
            })
        ));
        let mut f = Fixture::new();
        f.pending();
        f.accept();
        f.now += IDLE;
        f.poll();
        assert!(matches!(
            f.client.events.try_recv(),
            Ok(Event::Failed {
                reason: Failure::Timeout,
                ..
            })
        ));
        let mut f = Fixture::new();
        f.pending();
        f.accept();
        f.peer.set_handshake_cipher(f.peer.cipher.clone().unwrap());
        f.poll();
        assert!(f.worker.active.is_none());
        assert!(matches!(
            f.client.events.try_recv(),
            Ok(Event::Failed {
                reason: Failure::Disconnected,
                ..
            })
        ));
        assert!(matches!(
            f.client.events.try_recv(),
            Ok(Event::Departed { .. })
        ));
    }

    #[test]
    fn no_transfer_for_legacy_plain_unapproved_or_invalid_offer() {
        for name in [
            "",
            "x",
            "../name_1",
            "A\\B_1",
            "farm_2\n",
            "x\u{202e}_42",
            "https://test_1",
        ] {
            assert!(!label_ok(name));
        }
        let mut f = Fixture::new();
        for n in [0, MAX_BYTES + 1] {
            let mut data = (n as u32).to_be_bytes().to_vec();
            data.extend_from_slice(&[0; 32]);
            data.extend_from_slice(LABEL.as_bytes());
            f.inject(OFFER, &data);
        }
        assert!(f.worker.active.is_none());
        f.worker.links.get_mut(&f.peer.addr).unwrap().code = None;
        f.client
            .commands
            .try_send(Command::Offer(
                f.peer.addr,
                f.offer.code.clone(),
                LABEL.into(),
                vec![7],
            ))
            .ok()
            .unwrap();
        f.poll();
        assert!(matches!(
            f.client.events.try_recv(),
            Ok(Event::Failed {
                reason: Failure::Unsupported,
                ..
            })
        ));
        f.peer.encrypt_active = false;
        f.poll();
        assert!(f.worker.links.is_empty());
        f.peer.encrypt_active = true;
        f.peer.admitted = false;
        f.poll();
        assert!(f.worker.links.is_empty());
    }
}
