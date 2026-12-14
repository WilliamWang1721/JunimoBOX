//! A disposable IPv4 socket, never the room socket. No invitations,
//! player information, external endpoint or session state leave this module.
use super::{stun, NatType};
use std::net::UdpSocket;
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

pub(crate) const TIME_LIMIT: Duration = stun::TIME_LIMIT;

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
    match stun::discover_primary(&sock, cancel, deadline).map(|m| m.nat) {
        Some(NatType::ConeFriendly) => DirectCheck::StableMapping,
        Some(NatType::SymmetricHard) => DirectCheck::VariableMapping,
        None if !cancel.load(Ordering::Acquire) && super::routed_ipv4(&sock) == Ok(None) => DirectCheck::NoRoute,
        _ => DirectCheck::Uncertain,
    }
}
