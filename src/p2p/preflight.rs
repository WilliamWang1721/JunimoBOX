//! A disposable IPv4 socket, never the room socket. No invitations,
//! player information, external endpoint or session state leave this module.
use super::{parse_stun_response, MAGIC_COOKIE};
use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum DirectCheck {
    LocalOnly,
    BindFailed,
    NoRoute,
    StableMapping,
    VariableMapping,
    Uncertain,
}

impl DirectCheck {
    pub(crate) fn unavailable(self) -> bool {
        matches!(self, Self::BindFailed | Self::NoRoute)
    }
}

pub(crate) const TIME_LIMIT: Duration = Duration::from_secs(6);

pub(crate) fn check(online: bool, cancel: &AtomicBool, deadline: Instant) -> DirectCheck {
    let Ok(sock) = UdpSocket::bind("0.0.0.0:0") else { return DirectCheck::BindFailed };
    // Only use kernel route selection for the default check: UDP connect
    // does not transmit a payload. Never cache a discovered address.
    if !online {
        return match super::routed_ipv4(&sock) {
            Ok(Some(_)) => DirectCheck::LocalOnly,
            Ok(None) => DirectCheck::NoRoute,
            Err(_) => DirectCheck::Uncertain,
        };
    }
    // Online checks need an unconnected socket so responses from both
    // services can be compared via the same local port.
    let observations = super::STUN_PRIMARY.map(|name| {
        if cancel.load(Ordering::Acquire) || Instant::now() >= deadline {
            return None;
        }
        let addr = name.to_socket_addrs().ok()?.find(|a| a.is_ipv4())?;
        probe(&sock, addr, cancel, deadline)
    });
    match observations {
        [Some(a), Some(b)] if a == b => DirectCheck::StableMapping,
        [Some(_), Some(_)] => DirectCheck::VariableMapping,
        _ if observations == [None, None] && super::routed_ipv4(&sock) == Ok(None) => DirectCheck::NoRoute,
        _ => DirectCheck::Uncertain,
    }
}

fn probe(sock: &UdpSocket, addr: SocketAddr, cancel: &AtomicBool, deadline: Instant) -> Option<SocketAddr> {
    let mut request = [0_u8; 20];
    request[..2].copy_from_slice(&1u16.to_be_bytes());
    request[4..8].copy_from_slice(&MAGIC_COOKIE.to_be_bytes());
    crate::coop_crypto::fill_random(&mut request[8..]).ok()?;
    let mut reply = [0u8; 512];
    for _ in 0..2 {
        if cancel.load(Ordering::Acquire) || Instant::now() >= deadline { break; }
        sock.send_to(&request, addr).ok()?;
        let until = deadline.min(Instant::now() + Duration::from_millis(800));
        while !cancel.load(Ordering::Acquire) {
            let remaining = until.saturating_duration_since(Instant::now());
            if remaining.is_zero() { break; }
            sock.set_read_timeout(Some(remaining.min(Duration::from_millis(100)))).ok()?;
            match sock.recv_from(&mut reply) {
                Ok((n, source)) if source == addr && n >= 20
                    && n == 20 + usize::from(u16::from_be_bytes([reply[2], reply[3]]))
                    && reply[4..20] == request[4..20] => {
                    if let Some(mapped) = parse_stun_response(&reply[..n])
                        .filter(|a| a.port() != 0 && !a.ip().is_unspecified() && !a.ip().is_multicast() && !a.ip().is_loopback())
                    {
                        return Some(mapped);
                    }
                }
                Err(e) if !matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut | std::io::ErrorKind::Interrupted) => return None,
                _ => {}
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preflight_only_accepts_matched_local_fixture_and_does_not_send_after_cancel() {
        let server = UdpSocket::bind("127.0.0.1:0").unwrap();
        let addr = server.local_addr().unwrap();
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        server.set_read_timeout(Some(Duration::from_secs(1))).unwrap();
        let worker = std::thread::spawn(move || {
            let mut reply = [0_u8; 32];
            let (len, peer) = server.recv_from(&mut reply).unwrap();
            assert_eq!(len, 20);
            assert_eq!(&reply[..4], &[0, 1, 0, 0]);
            reply[..4].copy_from_slice(&[1, 1, 0, 12]);
            reply[20..].copy_from_slice(&[0, 1, 0, 8, 0, 1, 1, 2, 192, 0, 2, 32]);
            reply[8] ^= 1;
            server.send_to(&reply, peer).unwrap();
            reply[8] ^= 1;
            reply[31] = 33;
            server.send_to(&reply, peer).unwrap();
            server
        });
        let cancel = AtomicBool::new(false);
        let target = probe(&client, addr, &cancel, Instant::now() + Duration::from_secs(2));
        assert_eq!(target, Some("192.0.2.33:258".parse().unwrap()));
        let server = worker.join().unwrap();
        cancel.store(true, Ordering::Release);
        assert_eq!(probe(&client, addr, &cancel, Instant::now() + TIME_LIMIT), None);
        server.set_nonblocking(true).unwrap();
        assert!(server.recv_from(&mut [0; 32]).is_err());
    }
}
