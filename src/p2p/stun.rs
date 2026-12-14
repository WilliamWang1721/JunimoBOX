//! IPv4 binding discovery for room startup and opt-in preflight. One owner
//! reads the socket. Name lookups never own it and cannot transmit a probe.
use super::NatType;
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Sender, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

const PRIMARY: [&str; 2] = ["stun.l.google.com:19302", "stun.cloudflare.com:3478"];
const FALLBACKS: [&str; 2] = ["stun1.l.google.com:19302", "stun2.l.google.com:19302"];
const MAGIC_COOKIE: u32 = 0x2112_A442;
const RETRY: Duration = Duration::from_millis(800);
const POLL: Duration = Duration::from_millis(15);
pub(super) const TIME_LIMIT: Duration = Duration::from_secs(6);

/// One result is useful for connecting, but not enough to classify the NAT.
/// Two observations of the same mapping do not imply end-to-end reachability.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct RoomMapping {
    pub(super) primary: SocketAddr,
    pub(super) alternate: Option<SocketAddr>,
    pub(super) nat: NatType,
}

impl RoomMapping {
    fn from_observations(samples: &[(SocketAddr, SocketAddr)]) -> Option<Self> {
        let &(server, primary) = samples.first()?;
        // Don't mistake DNS aliases or two ports on one server for two
        // independent destinations.
        let other = samples.iter().find(|(s, _)| s.ip() != server.ip());
        let alternate = other.map(|&(_, mapped)| mapped).filter(|&a| a != primary);
        let nat = if alternate.is_some() {
            NatType::SymmetricHard
        } else if other.is_some() {
            NatType::ConeFriendly
        } else {
            NatType::Unknown
        };
        Some(Self {
            primary,
            alternate,
            nat,
        })
    }
}

/// STUN is only used for Internet connections. Never turn a local/private
/// answer from DNS or from a binding response into a public room endpoint.
pub(super) fn is_public_endpoint(addr: SocketAddr) -> bool {
    let SocketAddr::V4(v4) = addr else {
        return false;
    };
    let ip = v4.ip();
    v4.port() != 0
        && !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_documentation()
        && !matches!(
            ip.octets(),
            [0 | 224..=255, ..]
                | [100, 64..=127, ..]
                | [192, 0, 0, _]
                | [192, 88, 99, _]
                | [198, 18 | 19, ..]
        )
}

// getaddrinfo may outlive a cancelled room. Bound *all* outstanding OS
// lookups, including those from earlier rooms, rather than joining on DNS.
static LOOKUPS: AtomicUsize = AtomicUsize::new(0);
struct LookupSlot;
impl Drop for LookupSlot {
    fn drop(&mut self) {
        LOOKUPS.fetch_sub(1, Ordering::Relaxed);
    }
}

fn resolve(name: &'static str, tx: Sender<SocketAddr>) {
    let outstanding = LOOKUPS.fetch_add(1, Ordering::Relaxed);
    let slot = LookupSlot;
    if outstanding >= 8 {
        return;
    }
    let _ = thread::Builder::new()
        .name("coop-dns".into())
        .spawn(move || {
            let _guard = slot;
            if let Ok(mut addresses) = name.to_socket_addrs() {
                if let Some(addr) = addresses.find(|a| is_public_endpoint(*a)) {
                    let _ = tx.send(addr);
                }
            }
        });
}

struct Probe {
    server: SocketAddr,
    request: [u8; 20],
    started: Instant,
    retried: bool,
}

impl Probe {
    fn start(sock: &UdpSocket, server: SocketAddr) -> Option<Self> {
        let mut request = [0u8; 20];
        request[..2].copy_from_slice(&1u16.to_be_bytes());
        request[4..8].copy_from_slice(&MAGIC_COOKIE.to_be_bytes());
        crate::coop_crypto::fill_random(&mut request[8..]).ok()?;
        sock.send_to(&request, server).ok()?;
        Some(Self {
            server,
            request,
            started: Instant::now(),
            retried: false,
        })
    }

    fn reply(&self, source: SocketAddr, packet: &[u8]) -> Option<SocketAddr> {
        if source != self.server || packet.get(8..20)? != &self.request[8..20] {
            return None;
        }
        parse_stun_response(packet).filter(|addr| is_public_endpoint(*addr))
    }
}

pub(super) fn discover_room(sock: &UdpSocket, stop: &AtomicBool) -> Option<RoomMapping> {
    discover(sock, stop, Instant::now() + TIME_LIMIT, true, resolve)
}

pub(super) fn discover_primary(
    sock: &UdpSocket,
    stop: &AtomicBool,
    deadline: Instant,
) -> Option<RoomMapping> {
    discover(sock, stop, deadline, false, resolve)
}

fn discover(
    sock: &UdpSocket,
    stop: &AtomicBool,
    deadline: Instant,
    allow_fallbacks: bool,
    resolve: impl Fn(&'static str, Sender<SocketAddr>),
) -> Option<RoomMapping> {
    // Both callers supply freshly bound, blocking sockets. Restore blocking
    // mode before handing the original socket to the co-op worker; leave its
    // read timeout unchanged. Never create a second receive loop.
    sock.set_nonblocking(true).ok()?;
    let mut samples = Vec::with_capacity(2);
    for (round, group) in [PRIMARY, FALLBACKS].into_iter().enumerate() {
        if stop.load(Ordering::Acquire)
            || Instant::now() >= deadline
            || (round == 1 && !allow_fallbacks)
        {
            break;
        }
        let until = if round == 0 && allow_fallbacks {
            deadline.min(Instant::now() + TIME_LIMIT / 2)
        } else {
            deadline
        };
        let (tx, rx) = mpsc::channel();
        for name in group {
            if stop.load(Ordering::Acquire) || Instant::now() >= until {
                break;
            }
            resolve(name, tx.clone());
        }
        drop(tx);
        query_group(sock, stop, until, rx, &mut samples);
        if samples.len() == 2 {
            break;
        }
    }
    sock.set_nonblocking(false).ok()?;
    if stop.load(Ordering::Acquire) {
        return None;
    }
    RoomMapping::from_observations(&samples)
}

fn query_group(
    sock: &UdpSocket,
    stop: &AtomicBool,
    deadline: Instant,
    resolved: mpsc::Receiver<SocketAddr>,
    samples: &mut Vec<(SocketAddr, SocketAddr)>,
) {
    let mut pending: Vec<Probe> = Vec::with_capacity(2);
    // An oversized datagram truncated to this buffer cannot match STUN's
    // required 4-byte framing.
    let mut reply = [0u8; 2049];
    let active = || !stop.load(Ordering::Acquire) && Instant::now() < deadline;
    while active() {
        let resolving = loop {
            match resolved.try_recv() {
                Ok(addr) => {
                    if !active() {
                        return;
                    }
                    if samples.iter().any(|(s, _)| s.ip() == addr.ip())
                        || pending.iter().any(|p| p.server == addr)
                    {
                        continue;
                    }
                    if let Some(probe) = Probe::start(sock, addr) {
                        pending.push(probe);
                    }
                }
                Err(TryRecvError::Empty) => break true,
                Err(TryRecvError::Disconnected) => break false,
            }
        };
        // Limit work even if unrelated datagrams keep arriving. A late,
        // invalid or unrelated response must not spend a retry.
        for _ in 0..16 {
            let Ok((n, source)) = sock.recv_from(&mut reply) else {
                break;
            };
            if !active() {
                return;
            }
            let Some(probe) = pending.iter().find(|p| p.server == source) else {
                continue;
            };
            if probe.started.elapsed() >= RETRY * 2 {
                continue;
            }
            if let Some(mapped) = probe.reply(source, &reply[..n]) {
                samples.push((source, mapped));
                if samples.len() == 2 {
                    return;
                }
                pending.retain(|p| p.server.ip() != source.ip());
            }
        }
        pending.retain_mut(|p| {
            let age = p.started.elapsed();
            if age >= RETRY * 2 {
                return false;
            }
            if !p.retried && age >= RETRY && active() {
                p.retried = true;
                let _ = sock.send_to(&p.request, p.server);
            }
            true
        });
        if !resolving && pending.is_empty() {
            return;
        }
        thread::sleep(POLL.min(deadline.saturating_duration_since(Instant::now())));
    }
}

fn parse_stun_response(buf: &[u8]) -> Option<SocketAddr> {
    let header = buf.get(..20)?;
    let len = usize::from(u16::from_be_bytes([header[2], header[3]]));
    if header[..2] != [1, 1]
        || header[4..8] != MAGIC_COOKIE.to_be_bytes()
        || !len.is_multiple_of(4)
        || len + 20 != buf.len()
    {
        return None;
    }
    let mut attrs = &buf[20..];
    let mut mapped = None;
    let mut xor_mapped = None;
    while !attrs.is_empty() {
        let kind = u16::from_be_bytes([attrs[0], attrs[1]]);
        let size = usize::from(u16::from_be_bytes([attrs[2], attrs[3]]));
        let val = attrs.get(4..4 + size)?;
        attrs = attrs.get(4 + size.next_multiple_of(4)..)?;
        if kind != 0x0020 && kind != 0x0001 {
            continue;
        }
        if val.len() != 8 || val[1] != 1 {
            return None;
        }
        let mask = if kind == 0x0020 { MAGIC_COOKIE } else { 0 };
        let port = u16::from_be_bytes([val[2], val[3]]) ^ (mask >> 16) as u16;
        let ip = u32::from_be_bytes(val[4..8].try_into().ok()?) ^ mask;
        let target = if kind == 0x0020 {
            &mut xor_mapped
        } else {
            &mut mapped
        };
        let addr = SocketAddr::from((ip.to_be_bytes(), port));
        if target
            .replace(addr)
            .is_some_and(|previous| previous != addr)
        {
            return None;
        }
    }
    xor_mapped.or(mapped)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn parses_rfc5389_xor_mapped_address() {
        let port: u16 = 45678 ^ ((MAGIC_COOKIE >> 16) as u16);
        let ip: u32 = u32::from(Ipv4Addr::new(198, 51, 100, 7)) ^ MAGIC_COOKIE;
        let mut pkt = vec![0x01, 0x01, 0x00, 0x0C];
        pkt.extend_from_slice(&MAGIC_COOKIE.to_be_bytes());
        pkt.extend_from_slice(&[0u8; 12]);
        pkt.extend_from_slice(&0x0020u16.to_be_bytes());
        pkt.extend_from_slice(&8u16.to_be_bytes());
        pkt.extend_from_slice(&[0x00, 0x01]);
        pkt.extend_from_slice(&port.to_be_bytes());
        pkt.extend_from_slice(&ip.to_be_bytes());

        let parsed = parse_stun_response(&pkt).expect("should decode XOR-MAPPED-ADDRESS");
        assert_eq!(parsed, "198.51.100.7:45678".parse::<SocketAddr>().unwrap());
    }

    #[test]
    fn preflight_only_accepts_matched_local_fixture_and_does_not_send_after_cancel() {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = server.local_addr().unwrap();
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        server
            .set_read_timeout(Some(Duration::from_secs(1)))
            .unwrap();
        let worker = std::thread::spawn(move || {
            let mut reply = [0_u8; 32];
            let (len, peer) = server.recv_from(&mut reply).unwrap();
            assert_eq!(len, 20);
            assert_eq!(&reply[..4], &[0, 1, 0, 0]);
            reply[..4].copy_from_slice(&[1, 1, 0, 12]);
            reply[20..].copy_from_slice(&[0, 1, 0, 8, 0, 1, 1, 2, 93, 184, 216, 32]);
            reply[8] ^= 1;
            server.send_to(&reply, peer).unwrap();
            reply[8] ^= 1;
            reply[31] = 33;
            server.send_to(&reply, peer).unwrap();
            server
        });
        let cancel = AtomicBool::new(false);
        let lookup = |name, tx: Sender<SocketAddr>| {
            assert!(PRIMARY.contains(&name));
            if name == PRIMARY[0] {
                tx.send(addr).unwrap();
            }
        };
        let target = discover(
            &client,
            &cancel,
            Instant::now() + Duration::from_secs(2),
            false,
            lookup,
        )
        .map(|m| m.primary);
        assert_eq!(target, Some("93.184.216.33:258".parse().unwrap()));
        let server = worker.join().unwrap();
        cancel.store(true, Ordering::Release);
        assert_eq!(
            discover(&client, &cancel, Instant::now() + TIME_LIMIT, false, lookup),
            None
        );
        server.set_nonblocking(true).unwrap();
        assert!(server.recv_from(&mut [0; 32]).is_err());
    }

    // Only the two local fixture sockets ever receive traffic. The IPv4
    // values encoded in replies are synthetic data, not destinations.
    fn fixture() -> UdpSocket {
        let socket = UdpSocket::bind("127.0.0.1:0").unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(4)))
            .unwrap();
        socket
    }

    fn binding_reply(request: &[u8; 20]) -> [u8; 32] {
        let mut reply = [0u8; 32];
        reply[..20].copy_from_slice(request);
        reply[..4].copy_from_slice(&[1, 1, 0, 12]);
        reply[20..].copy_from_slice(&[0, 1, 0, 8, 0, 1, 1, 2, 93, 184, 216, 33]);
        reply
    }

    #[test]
    fn only_public_ipv4_endpoints_are_advertised() {
        for local in [
            "127.0.0.1:1",
            "0.0.0.0:1",
            "0.45.0.1:1",
            "10.0.0.1:1234",
            "192.168.0.1:1",
            "172.31.1.1:1",
            "100.64.0.1:1",
            "100.127.0.1:1",
            "169.254.1.1:2",
            "198.18.1.1:3",
            "198.19.1.1:4",
            "192.0.2.42:3",
            "192.0.0.8:1",
            "224.0.0.1:5",
            "255.255.255.255:1",
            "93.184.216.33:0",
            "[::1]:1",
        ] {
            assert!(!is_public_endpoint(local.parse().unwrap()), "{local}");
        }
        assert!(is_public_endpoint("93.184.216.33:258".parse().unwrap()));
    }

    #[test]
    fn binding_checks_sender_transaction_and_complete_framing() {
        let server = fixture();
        let addr = server.local_addr().unwrap();
        let probe = Probe::start(&fixture(), addr).unwrap();
        let reply = binding_reply(&probe.request);
        let mapped = "93.184.216.33:258".parse().unwrap();
        assert_eq!(probe.reply(addr, &reply), Some(mapped));
        assert_eq!(probe.reply(fixture().local_addr().unwrap(), &reply), None);
        for index in [0, 1, 2, 3, 4, 8, 19, 23, 25] {
            let mut wrong = reply;
            wrong[index] ^= 1;
            assert_eq!(probe.reply(addr, &wrong), None, "index {index}");
        }
        for len in 0..reply.len() {
            assert_eq!(probe.reply(addr, &reply[..len]), None);
        }
        let mut padded = reply.to_vec();
        padded[3] += 8;
        padded.extend_from_slice(&[0x80, 0x22, 0, 1, 42, 0, 0, 0]);
        assert_eq!(probe.reply(addr, &padded), Some(mapped));
        padded[35] = 8; // trailing attribute is incomplete
        assert_eq!(probe.reply(addr, &padded), None);

        let mut local = reply;
        local[28] = 127;
        assert_eq!(probe.reply(addr, &local), None);
    }

    #[test]
    fn independent_observations_drive_nat_hint_and_alternate() {
        let a = "192.0.2.1:19302".parse().unwrap();
        let alias = "192.0.2.1:3478".parse().unwrap();
        let b = "192.0.2.2:3478".parse().unwrap();
        let x = "93.184.216.33:258".parse().unwrap();
        let y = "93.184.216.33:259".parse().unwrap();
        let classify = RoomMapping::from_observations;
        assert_eq!(classify(&[]), None);
        assert_eq!(classify(&[(a, x)]).unwrap().nat, NatType::Unknown);
        assert_eq!(
            classify(&[(a, x), (alias, x)]).unwrap().nat,
            NatType::Unknown
        );
        assert_eq!(
            classify(&[(a, x), (b, x)]),
            Some(RoomMapping {
                primary: x,
                alternate: None,
                nat: NatType::ConeFriendly
            })
        );
        assert_eq!(
            classify(&[(a, x), (b, y)]),
            Some(RoomMapping {
                primary: x,
                alternate: Some(y),
                nat: NatType::SymmetricHard
            })
        );
    }

    #[test]
    fn room_bind_probes_both_servers_before_either_reply_and_keeps_socket() {
        use super::super::{
            bind_session_with, CoopSessionMode, CoopStartConfig, CoopTransportMode, GameSocket,
            P2pEvent, P2pRole,
        };
        let a = fixture();
        let b = fixture();
        let addrs = [a.local_addr().unwrap(), b.local_addr().unwrap()];
        let fixture_worker = thread::spawn(move || {
            let mut first = [0; 20];
            let mut second = [0; 20];
            let (n, peer) = a.recv_from(&mut first).unwrap();
            let (m, other) = b.recv_from(&mut second).unwrap();
            assert_eq!((n, m), (20, 20));
            assert_eq!(peer, other);
            assert_ne!(first[8..], second[8..]);
            b.send_to(&binding_reply(&second), other).unwrap();
            (peer, a)
        });
        let cfg = CoopStartConfig {
            role: P2pRole::Host,
            transport: CoopTransportMode::StunP2p,
            session_mode: CoopSessionMode::Duo,
            display_name: "Host".into(),
            room_name: "Fixture".into(),
            smapi_version: "4.3.0".into(),
            game_version: "1.6".into(),
            tailscale_ip: None,
            embedded: None,
            encrypt_traffic: true,
            require_host_approval: true,
            advertise_lan_room: false,
            local_mods: vec![],
        };
        let (events, rx) = mpsc::channel();
        let stop = AtomicBool::new(false);
        let result = bind_session_with(&cfg, &events, &stop, |socket, cancel| {
            discover(
                socket,
                cancel,
                Instant::now() + TIME_LIMIT,
                true,
                |name, tx| {
                    if let Some(i) = PRIMARY.iter().position(|&n| n == name) {
                        tx.send(addrs[i]).unwrap();
                    }
                },
            )
        })
        .unwrap();
        assert!(matches!(rx.try_recv(), Ok(P2pEvent::Status(_))));
        let (observed, server) = fixture_worker.join().unwrap();
        let (GameSocket::System(sock), addr, nat, alt) = result else {
            panic!("not a UDP socket")
        };
        assert_eq!(addr, "93.184.216.33:258".parse().unwrap());
        assert_eq!(nat, NatType::Unknown); // both fixtures use the same loopback IP
        assert!(alt.is_none());
        assert_eq!(sock.local_addr().unwrap().port(), observed.port());
        assert!(sock.read_timeout().unwrap().is_some());
        sock.send_to(b"done", server.local_addr().unwrap()).unwrap();
        let mut packet = [0; 32];
        let (n, from) = server.recv_from(&mut packet).unwrap();
        assert_eq!(from, observed);
        assert_eq!(&packet[..n], b"done");
    }

    #[test]
    fn room_fallback_retries_once_with_same_id_and_socket() {
        let server = fixture();
        let addr = server.local_addr().unwrap();
        let client = fixture();
        let worker = thread::spawn(move || {
            let mut original = [0u8; 20];
            let mut retry = [0u8; 20];
            let first = server.recv_from(&mut original).unwrap();
            let second = server.recv_from(&mut retry).unwrap();
            assert_eq!(first, second);
            assert_eq!(original, retry);
            server.send_to(&binding_reply(&retry), second.1).unwrap();
            server
        });
        let stop = AtomicBool::new(false);
        let result = discover(
            &client,
            &stop,
            Instant::now() + TIME_LIMIT,
            true,
            |name, tx| {
                if name == FALLBACKS[0] {
                    tx.send(addr).unwrap();
                }
            },
        )
        .unwrap();
        assert_eq!(result.primary, "93.184.216.33:258".parse().unwrap());
        let server = worker.join().unwrap();
        server.set_nonblocking(true).unwrap();
        assert!(server.recv_from(&mut [0; 20]).is_err());
    }

    #[test]
    fn cancelled_and_expired_lookups_cannot_notify_a_new_room() {
        use std::cell::RefCell;
        let client = fixture();
        let server = fixture();
        let late = RefCell::new(Vec::new());
        let stop = AtomicBool::new(false);
        let started = Instant::now();
        let result = discover(
            &client,
            &stop,
            started + Duration::from_millis(60),
            true,
            |_, tx| {
                late.borrow_mut().push(tx);
            },
        );
        assert_eq!(result, None);
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(
            discover(
                &client,
                &stop,
                Instant::now() + TIME_LIMIT,
                true,
                |_, tx| {
                    late.borrow_mut().push(tx);
                    stop.store(true, Ordering::Release);
                }
            ),
            None
        );
        let lookup_channels = late.into_inner();
        assert!(!lookup_channels.is_empty());
        for tx in lookup_channels {
            assert!(tx.send(server.local_addr().unwrap()).is_err());
        }
        server.set_nonblocking(true).unwrap();
        assert!(server.recv_from(&mut [0; 20]).is_err());
    }
}
