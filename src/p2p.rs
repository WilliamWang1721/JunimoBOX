use crate::coop_crypto::{
    hex_encode, sha256, CoopKeypair, CoopSessionCipher, CIPHER_SUITE_NAME,
};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{Cursor, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const COOP_PROTO_VERSION: u16 = 2;
pub const LAN_DISCOVERY_PORT: u16 = 24648;
pub const COOP_INVITE_PORT: u16 = 24650;
/// Magic prefix for Co-op Hub 2.0 control-plane frames multiplexed inside the encrypted AEAD tunnel.
pub const HUB_FRAME_MAGIC: &[u8; 8] = b"JBOXHUB1";
const MAX_HUB_FRAME_PAYLOAD: usize = 60_000;
const PKT_INVITE_PING: &[u8; 8] = b"JBOXPING";
const PKT_INVITE_PONG: &[u8; 8] = b"JBOXPONG";
const PKT_INVITE_MSG: &[u8; 8] = b"JBOXINV1";

const MAGIC_COOKIE: u32 = 0x2112_A442;
const PKT_PUNCH: &[u8; 4] = b"JBPN";
const PKT_ACK: &[u8; 4] = b"JBAK";
const PKT_HELLO: &[u8; 4] = b"JBHS";
const PKT_HELLO_ACK: &[u8; 4] = b"JBHA";
const PKT_MODS_CHUNK: &[u8; 4] = b"JBMC";
const PKT_MODS_ACK: &[u8; 4] = b"JBMA";
const PKT_ADMIT: &[u8; 4] = b"JBOK";
const PKT_BYE: &[u8; 4] = b"JBBY";
const PKT_DATA: &[u8; 4] = b"JBDT";
const PKT_SYNC_REQ: &[u8; 4] = b"JBMR";
const PKT_SYNC_REJ: &[u8; 4] = b"JBMN";
const PKT_FILE_CHUNK: &[u8; 4] = b"JBFT";
const PKT_FILE_ACK: &[u8; 4] = b"JBFA";
const PKT_LAN_BEACON: &[u8; 4] = b"JBLN";
const CHUNK_SIZE: usize = 1024;
/// Largest Mod ZIP accepted over a direct transfer, in chunks (64 MiB).
const MAX_RECV_FILE_CHUNKS: u32 = 65_536;
/// Incomplete Mod ZIPs one peer may have in flight at once.
const MAX_CONCURRENT_RECV_FILES: usize = 2;
/// Most Mods one sync request may pull in.
const MAX_PULL_FILES: u32 = 64;
/// How long a sync request stays open before the first chunk arrives.
const PULL_REQUEST_TTL: Duration = Duration::from_secs(600);
/// How long an accepted transfer may stall before it is dropped.
const PULL_IDLE_TTL: Duration = Duration::from_secs(120);
const MOD_LIST_CHUNK_SIZE: usize = 960;
/// Largest Mod manifest accepted from a peer, in chunks (about 3.75 MiB).
const MAX_MOD_LIST_CHUNKS: u16 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoopTransportMode {
    Lan,
    StunP2p,
    Tailscale,
}

impl CoopTransportMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Lan => "局域网直连",
            Self::StunP2p => "P2P 打洞直连",
            Self::Tailscale => "Tailscale 异地组网",
        }
    }

    pub fn code_prefix(self) -> &'static str {
        match self {
            Self::Lan => "JBOXLAN:",
            Self::StunP2p => "JBOXCOOP:",
            Self::Tailscale => "JBOXTS:",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoopSessionMode {
    Duo,
    Multiplayer { max_players: u8 },
}

impl CoopSessionMode {
    pub fn max_guests(self) -> usize {
        match self {
            Self::Duo => 1,
            Self::Multiplayer { max_players } => max_players.saturating_sub(1).clamp(1, 7) as usize,
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Duo => "双人联机 (1v1)".into(),
            Self::Multiplayer { max_players } => format!("多人联机 (最多 {max_players} 人)"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum P2pRole {
    Host,
    Guest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NatType {
    ConeFriendly,
    SymmetricHard,
    LocalLan,
    TailscaleMesh,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Pending,
    Pass,
    Warn,
    Fail,
}

#[derive(Debug, Clone)]
pub struct HandshakeCheckItem {
    pub status: CheckStatus,
    pub summary: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct PeerHandshakeSnapshot {
    pub peer_addr: SocketAddr,
    pub display_name: String,
    pub platform: String,
    pub app_version: String,
    pub smapi_version: String,
    pub rtt_ms: u64,
    pub version_check: HandshakeCheckItem,
    pub crypto_check: HandshakeCheckItem,
    pub mods_check: HandshakeCheckItem,
    pub safety_fingerprint: String,
    pub encrypted: bool,
    pub admitted: bool,
    pub rejected_reason: Option<String>,
    pub remote_mods: Option<Vec<PeerModSummary>>,
}

impl PeerHandshakeSnapshot {
    pub fn can_share_room(&self) -> bool {
        self.admitted && self.encrypted && self.crypto_check.status == CheckStatus::Pass
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanRoomBeacon {
    pub room_name: String,
    pub host_name: String,
    pub host_addr: SocketAddr,
    pub app_version: String,
    pub proto_version: u16,
    pub session_mode: CoopSessionMode,
    pub player_count: usize,
    pub max_players: usize,
    pub mod_count: usize,
}

#[derive(Debug, Clone)]
pub struct CoopStartConfig {
    pub role: P2pRole,
    pub transport: CoopTransportMode,
    pub session_mode: CoopSessionMode,
    pub display_name: String,
    pub room_name: String,
    pub smapi_version: String,
    pub game_version: String,
    pub tailscale_ip: Option<Ipv4Addr>,
    pub embedded: Option<crate::tailscale::PacketPipe>,
    pub encrypt_traffic: bool,
    pub require_host_approval: bool,
    pub local_mods: Vec<PeerModSummary>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum P2pEvent {
    EndpointReady {
        bind_addr: SocketAddr,
        share_code: String,
        nat_type: NatType,
        local_game_port: u16,
        transport: CoopTransportMode,
    },
    Status(String),
    PeerUpdated(Box<PeerHandshakeSnapshot>),
    PeerDisconnected {
        peer: SocketAddr,
        reason: String,
    },
    Connected {
        peer: SocketAddr,
        rtt_ms: u64,
        local_join_hint: String,
    },
    PeerModsReceived {
        peer: SocketAddr,
        mods: Vec<PeerModSummary>,
    },
    SyncRequestedByPeer {
        peer: SocketAddr,
        unique_ids: Vec<String>,
    },
    SyncRejectedByPeer(SocketAddr),
    ModTransferProgress {
        peer: SocketAddr,
        mod_name: String,
        ratio: f32,
        sending: bool,
    },
    ModTransferReceived {
        peer: SocketAddr,
        mod_name: String,
        zip_bytes: Vec<u8>,
    },
    HubPayload {
        peer: SocketAddr,
        payload: Vec<u8>,
    },
    Failed(String),
}

pub enum P2pCommand {
    AddPeer(SocketAddr),
    ApprovePeer(SocketAddr),
    KickPeer(SocketAddr, String),
    RequestModSync(SocketAddr, Vec<String>),
    ApproveModSync(SocketAddr, Vec<(String, PathBuf)>),
    RejectModSync(SocketAddr),
    SendHubPayload {
        peer: SocketAddr,
        payload: Vec<u8>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerModSummary {
    pub unique_id: String,
    pub name: String,
    pub version: String,
    pub nexus_id: Option<u64>,
    #[serde(default)]
    pub content_hash: String,
}

#[derive(Debug, Default, Clone)]
pub struct ModSyncDiff {
    pub missing_locally: Vec<PeerModSummary>,
    pub extra_locally: Vec<PeerModSummary>,
    pub version_mismatch: Vec<(PeerModSummary, String)>,
    pub content_mismatch: Vec<(PeerModSummary, String)>,
}

impl ModSyncDiff {
    pub fn is_identical(&self) -> bool {
        self.missing_locally.is_empty()
            && self.extra_locally.is_empty()
            && self.version_mismatch.is_empty()
            && self.content_mismatch.is_empty()
    }
}

pub fn compute_mods_digest(mods: &[PeerModSummary]) -> String {
    let mut items: Vec<String> = mods
        .iter()
        .map(|m| {
            format!(
                "{}|{}|{}",
                m.unique_id.to_lowercase(),
                m.version.trim(),
                m.content_hash
            )
        })
        .collect();
    items.sort();
    let joined = items.join("\n");
    let digest = sha256(joined.as_bytes());
    hex_encode(&digest[..8])
}

/// Clean-room Mod list & content-hash diff computed directly from JunimoBox snapshots.
pub fn compute_mod_diff(local: &[PeerModSummary], remote: &[PeerModSummary]) -> ModSyncDiff {
    let mut local_map: HashMap<String, &PeerModSummary> = HashMap::new();
    for m in local {
        local_map.insert(m.unique_id.to_lowercase(), m);
    }
    let mut remote_map: HashMap<String, &PeerModSummary> = HashMap::new();
    for m in remote {
        remote_map.insert(m.unique_id.to_lowercase(), m);
    }

    let mut diff = ModSyncDiff::default();
    for (k, rm) in &remote_map {
        match local_map.get(k) {
            None => diff.missing_locally.push((*rm).clone()),
            Some(lm) => {
                if !lm.version.is_empty()
                    && !rm.version.is_empty()
                    && lm.version != rm.version
                {
                    diff.version_mismatch.push(((*rm).clone(), lm.version.clone()));
                } else if lm.content_hash.is_empty()
                    || rm.content_hash.is_empty()
                    || lm.content_hash != rm.content_hash
                {
                    diff.content_mismatch.push(((*rm).clone(), lm.content_hash.clone()));
                }
            }
        }
    }
    for (k, lm) in &local_map {
        if !remote_map.contains_key(k) {
            diff.extra_locally.push((*lm).clone());
        }
    }
    diff.missing_locally.sort_by_key(|a| a.name.to_lowercase());
    diff.extra_locally.sort_by_key(|a| a.name.to_lowercase());
    diff.version_mismatch.sort_by_key(|a| a.0.name.to_lowercase());
    diff.content_mismatch.sort_by_key(|a| a.0.name.to_lowercase());
    diff
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HandshakeHello {
    proto_version: u16,
    app_version: String,
    smapi_version: String,
    game_version: String,
    display_name: String,
    platform: String,
    transport: CoopTransportMode,
    session_mode: CoopSessionMode,
    x25519_pub: [u8; 32],
    cipher_suite: String,
    encrypt_traffic: bool,
    mod_count: usize,
    mods_digest: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HandshakeAck {
    hello: HandshakeHello,
    verify_tag: [u8; 16],
    version_ok: bool,
    version_note: String,
    crypto_ok: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct HandshakeAdmit {
    admitted: bool,
    reason: String,
}

pub struct P2pTunnelHandle {
    stop_flag: Arc<AtomicBool>,
    pub rx: Receiver<P2pEvent>,
    cmd_tx: mpsc::Sender<P2pCommand>,
    lan_code_alternatives: Arc<Mutex<Vec<(Ipv4Addr, String)>>>,
}

impl P2pTunnelHandle {
    /// Other direct LAN paths for this host (e.g. a VM adapter), encoded in
    /// the unchanged JBOXLAN format. These stay in the local invite chooser.
    pub fn lan_peer_code_alternatives(&self) -> Vec<(Ipv4Addr, String)> {
        self.lan_code_alternatives.lock().ok().map(|codes| codes.clone()).unwrap_or_default()
    }

    pub fn add_peer(&self, peer: SocketAddr) {
        let _ = self.cmd_tx.send(P2pCommand::AddPeer(peer));
    }

    pub fn approve_peer(&self, peer: SocketAddr) {
        let _ = self.cmd_tx.send(P2pCommand::ApprovePeer(peer));
    }

    pub fn kick_peer(&self, peer: SocketAddr, reason: impl Into<String>) {
        let _ = self.cmd_tx.send(P2pCommand::KickPeer(peer, reason.into()));
    }

    pub fn request_mod_sync(&self, peer: SocketAddr, unique_ids: Vec<String>) {
        let _ = self.cmd_tx.send(P2pCommand::RequestModSync(peer, unique_ids));
    }

    pub fn approve_mod_sync(&self, peer: SocketAddr, mods: Vec<(String, PathBuf)>) {
        let _ = self.cmd_tx.send(P2pCommand::ApproveModSync(peer, mods));
    }

    pub fn reject_mod_sync(&self, peer: SocketAddr) {
        let _ = self.cmd_tx.send(P2pCommand::RejectModSync(peer));
    }

    pub fn send_hub_payload(&self, peer: SocketAddr, payload: Vec<u8>) {
        let _ = self.cmd_tx.send(P2pCommand::SendHubPayload { peer, payload });
    }

    pub fn stop(&self) {
        self.stop_flag.store(true, Ordering::Relaxed);
    }
}

impl Drop for P2pTunnelHandle {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn encode_peer_code_for(mode: CoopTransportMode, addr: SocketAddr) -> String {
    let encoded = URL_SAFE_NO_PAD.encode(addr.to_string().as_bytes());
    format!("{}{encoded}", mode.code_prefix())
}

pub fn decode_peer_code(input: &str) -> Option<SocketAddr> {
    let trimmed = input.trim();
    if let Ok(direct) = trimmed.parse::<SocketAddr>() {
        return Some(direct);
    }
    let b64 = trimmed
        .strip_prefix("JBOXCOOP:")
        .or_else(|| trimmed.strip_prefix("JBOXP2P:"))
        .or_else(|| trimmed.strip_prefix("JBOXLAN:"))
        .or_else(|| trimmed.strip_prefix("JBOXTS:"))?;
    let bytes = URL_SAFE_NO_PAD.decode(b64).ok()?;
    let s = String::from_utf8(bytes).ok()?;
    s.parse::<SocketAddr>().ok()
}

/// Detects the primary local LAN IPv4 address using the OS routing table (zero packets transmitted).
pub fn detect_lan_ipv4() -> Option<Ipv4Addr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    for probe in ["223.5.5.5:80", "8.8.8.8:80", "1.1.1.1:80"] {
        if sock.connect(probe).is_ok() {
            if let Ok(SocketAddr::V4(v4)) = sock.local_addr() {
                if !v4.ip().is_loopback() && !v4.ip().is_unspecified() {
                    return Some(*v4.ip());
                }
            }
        }
    }
    None
}

// A default-route probe only finds one IPv4 address. On macOS the
// Parallels shared/host-only adapter can be on a separate subnet from Wi-Fi,
// and a limited broadcast normally follows only the primary route.
#[cfg(any(target_os = "macos", target_os = "linux", test))]
fn lan_broadcast_address(ip: Ipv4Addr, mask: Ipv4Addr) -> Option<Ipv4Addr> {
    let ip = u32::from(ip);
    let mask = u32::from(mask);
    let host_bits = !mask;
    if mask == 0 || host_bits < 3 || host_bits & host_bits.wrapping_add(1) != 0 {
        return None;
    }
    Some(Ipv4Addr::from(ip | host_bits))
}

#[cfg(any(target_os = "macos", test))]
fn ipv4_with_omitted_zero_suffix(bytes: &[u8]) -> Ipv4Addr {
    let mut octets = [0; 4];
    let len = bytes.len().min(octets.len());
    octets[..len].copy_from_slice(&bytes[..len]);
    Ipv4Addr::from(octets)
}

// SAFETY: the pointer originates from a live getifaddrs() record.
#[cfg(target_os = "macos")]
unsafe fn read_lan_sockaddr_v4(sockaddr: *const libc::sockaddr, is_mask: bool) -> Option<Ipv4Addr> {
    if sockaddr.is_null() {
        return None;
    }
    let bytes = sockaddr.cast::<u8>();
    let len = bytes.read() as usize;
    let offset = std::mem::offset_of!(libc::sockaddr_in, sin_addr);
    if len < offset || (!is_mask && len < offset + 4) {
        return None;
    }
    // Darwin may omit trailing zero octets from a netmask. Do not
    // manufacture a full sockaddr_in reference to this shortened record.
    let family = bytes.add(1).read();
    if family != libc::AF_INET as u8 && !(is_mask && family == libc::AF_UNSPEC as u8) {
        return None;
    }
    let octets = std::slice::from_raw_parts(bytes.add(offset), (len - offset).min(4));
    Some(ipv4_with_omitted_zero_suffix(octets))
}

// SAFETY: the pointer originates from a live getifaddrs() record.
#[cfg(target_os = "linux")]
unsafe fn read_lan_sockaddr_v4(sockaddr: *const libc::sockaddr, _is_mask: bool) -> Option<Ipv4Addr> {
    if sockaddr.is_null() || (*sockaddr).sa_family as libc::c_int != libc::AF_INET {
        return None;
    }
    let addr = std::ptr::addr_of!((*sockaddr.cast::<libc::sockaddr_in>()).sin_addr.s_addr);
    Some(Ipv4Addr::from(addr.read_unaligned().to_ne_bytes()))
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn local_lan_broadcast_routes() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    let mut head = std::ptr::null_mut();
    if unsafe { libc::getifaddrs(&mut head) } != 0 || head.is_null() {
        return Vec::new();
    }
    struct Interfaces(*mut libc::ifaddrs);
    impl Drop for Interfaces {
        fn drop(&mut self) {
            // SAFETY: the list is owned by getifaddrs and freed exactly once.
            unsafe { libc::freeifaddrs(self.0) };
        }
    }
    let list = Interfaces(head);
    let mut cursor = list.0;
    let mut routes = Vec::new();
    // SAFETY: the C-owned linked list and socket address storage live until
    // `list` is dropped. Read only addresses marked AF_INET.
    unsafe {
        while let Some(interface) = cursor.as_ref() {
            cursor = interface.ifa_next;
            let flags = interface.ifa_flags as libc::c_uint;
            let required = (libc::IFF_UP | libc::IFF_BROADCAST) as libc::c_uint;
            if flags & required != required
                || flags & (libc::IFF_LOOPBACK | libc::IFF_POINTOPOINT) as libc::c_uint != 0
            {
                continue;
            }
            let (Some(ip), Some(mask)) = (
                read_lan_sockaddr_v4(interface.ifa_addr, false),
                read_lan_sockaddr_v4(interface.ifa_netmask, true),
            ) else {
                continue;
            };
            if ip.is_unspecified() || ip.is_loopback() || ip.is_multicast() || ip.is_broadcast() {
                continue;
            }
            if let Some(broadcast) = lan_broadcast_address(ip, mask) {
                routes.push((ip, broadcast));
            }
        }
    }
    routes.sort_unstable();
    routes.dedup();
    routes
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn local_lan_broadcast_routes() -> Vec<(Ipv4Addr, Ipv4Addr)> {
    Vec::new()
}

struct LanBeaconRoute {
    socket: UdpSocket,
    advertised_ip: IpAddr,
    destination: SocketAddr,
}

fn lan_beacon_routes(share_addr: SocketAddr) -> Vec<LanBeaconRoute> {
    fn ready(ip: Ipv4Addr, broadcast: Ipv4Addr, advertised_ip: IpAddr) -> Option<LanBeaconRoute> {
        let socket = UdpSocket::bind((ip, 0)).ok()?;
        socket.set_broadcast(true).ok()?;
        socket.set_nonblocking(true).ok()?;
        Some(LanBeaconRoute {
            socket,
            advertised_ip,
            destination: SocketAddr::from((broadcast, LAN_DISCOVERY_PORT)),
        })
    }
    let mut routes = local_lan_broadcast_routes().into_iter()
        .filter_map(|(ip, broadcast)| ready(ip, broadcast, IpAddr::V4(ip)))
        .collect::<Vec<_>>();
    // Preserve discovery on targets without interface enumeration, and on a
    // system where every directed broadcast socket is temporarily unavailable.
    if routes.is_empty() {
        if let Some(route) = ready(Ipv4Addr::UNSPECIFIED, Ipv4Addr::BROADCAST, share_addr.ip()) {
            routes.push(route);
        }
    }
    routes
}

fn lan_peer_code_alternatives(
    primary: SocketAddr,
    addresses: impl IntoIterator<Item = IpAddr>,
) -> Vec<(Ipv4Addr, String)> {
    let mut alternatives = addresses.into_iter().filter_map(|ip| match ip {
        IpAddr::V4(v4) if ip != primary.ip() && !v4.is_unspecified() => Some(v4),
        _ => None,
    }).collect::<Vec<_>>();
    alternatives.sort_unstable();
    alternatives.dedup();
    alternatives.into_iter().map(|ip| {
        let code = encode_peer_code_for(CoopTransportMode::Lan, SocketAddr::from((ip, primary.port())));
        (ip, code)
    }).collect()
}

fn decode_lan_room_beacon(packet: &[u8], from: SocketAddr) -> Option<LanRoomBeacon> {
    let mut beacon: LanRoomBeacon = serde_json::from_slice(packet.strip_prefix(PKT_LAN_BEACON)?).ok()?;
    let from_ip = match from {
        SocketAddr::V4(a) if !a.ip().is_unspecified() && !a.ip().is_multicast() && !a.ip().is_broadcast() => *a.ip(),
        _ => return None,
    };
    if !beacon.host_addr.is_ipv4() || beacon.host_addr.port() == 0 {
        return None;
    }
    // The packet arrived on a reachable path. Reuse its source address,
    // but use the advertised game socket port, not the beacon socket's port.
    beacon.host_addr.set_ip(IpAddr::V4(from_ip));
    Some(beacon)
}

/// Non-blocking LAN room listener for discovering nearby JunimoBox LAN hosts.
pub struct LanRoomScanner {
    sock: Option<UdpSocket>,
    pub rooms: HashMap<SocketAddr, (LanRoomBeacon, Instant)>,
}

impl LanRoomScanner {
    /// Creates an idle scanner: no socket is opened until the Co-op page calls `poll()`.
    pub fn new() -> Self {
        Self {
            sock: None,
            rooms: HashMap::new(),
        }
    }

    /// Opens the LAN discovery socket on first use (only while the Co-op page is shown).
    fn ensure_socket(&mut self) {
        if self.sock.is_some() {
            return;
        }
        if let Ok(s) = UdpSocket::bind(("0.0.0.0", LAN_DISCOVERY_PORT)) {
            let _ = s.set_nonblocking(true);
            let _ = s.set_broadcast(true);
            self.sock = Some(s);
        }
    }

    /// Closes the discovery socket so nothing listens on the LAN while Co-op is not in use.
    pub fn stop(&mut self) {
        self.sock = None;
        self.rooms.clear();
    }

    pub fn poll(&mut self) {
        self.ensure_socket();
        if let Some(s) = &self.sock {
            let mut buf = [0u8; 2048];
            while let Ok((n, from)) = s.recv_from(&mut buf) {
                if let Some(beacon) = decode_lan_room_beacon(&buf[..n], from) {
                    self.rooms.insert(beacon.host_addr, (beacon, Instant::now()));
                }
            }
        }
        self.rooms.retain(|_, (_, ts)| ts.elapsed() < Duration::from_secs(6));
    }

    pub fn active_rooms(&self) -> Vec<LanRoomBeacon> {
        let mut list: Vec<LanRoomBeacon> = self.rooms.values().map(|(b, _)| b.clone()).collect();
        list.sort_by(|a, b| a.room_name.cmp(&b.room_name));
        list
    }
}

fn p2p_now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoopPresencePing {
    pub peer_id: String,
    pub peer_name: String,
    pub room_active: bool,
    pub save_name: String,
    #[serde(default)]
    pub room_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoopPresencePong {
    pub peer_id: String,
    pub peer_name: String,
    pub room_active: bool,
    pub save_name: String,
    #[serde(default)]
    pub room_name: String,
    #[serde(default)]
    pub endpoint: String,
    #[serde(default)]
    pub seen_at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoopInvitePacketKind {
    Invite,
    Accept,
    Decline,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoopInvitePacket {
    pub kind: CoopInvitePacketKind,
    pub request_id: String,
    pub from_peer_id: String,
    pub from_peer_name: String,
    pub from_endpoint: String,
    pub room_name: String,
    pub save_name: String,
    pub transport_mode: String,
    pub join_token: String,
    pub mod_pack_hash: String,
    pub message: String,
    pub sent_at_ms: u64,
}

#[derive(Debug, Clone)]
pub enum CoopInviteEvent {
    PeerOnline {
        from: SocketAddr,
        info: CoopPresencePong,
    },
    InviteReceived {
        from: SocketAddr,
        packet: CoopInvitePacket,
    },
    InviteReplied {
        from: SocketAddr,
        packet: CoopInvitePacket,
    },
}

/// Resolves a user-entered target (IP, IP:port, Tailscale IP, or JunimoBOX peer code)
/// into a UDP signaling SocketAddr (defaulting to `COOP_INVITE_PORT`).
pub fn resolve_invite_target(target: &str) -> Option<SocketAddr> {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(sa) = trimmed.parse::<SocketAddr>() {
        return Some(sa);
    }
    if let Ok(ip) = trimmed.parse::<IpAddr>() {
        return Some(SocketAddr::new(ip, COOP_INVITE_PORT));
    }
    if let Some(sa) = decode_peer_code(trimmed) {
        return Some(SocketAddr::new(sa.ip(), COOP_INVITE_PORT));
    }
    format!("{trimmed}:{COOP_INVITE_PORT}")
        .to_socket_addrs()
        .ok()?
        .find(|a| a.is_ipv4())
}

/// Lightweight non-blocking UDP signaling service on port `24650` supporting both
/// LAN broadcast (`255.255.255.255:24650`) and direct IP / Tailscale unicast.
pub struct CoopInviteService {
    sock: Option<UdpSocket>,
    bound_port: u16,
    pub local_peer_id: String,
    pub local_peer_name: String,
    pub room_active: bool,
    pub room_name: String,
    pub save_name: String,
    pub discovered_peers: HashMap<String, (CoopPresencePong, Instant)>,
}

impl CoopInviteService {
    pub fn new(local_peer_id: String, local_peer_name: String) -> Self {
        Self::bind_on(COOP_INVITE_PORT, local_peer_id, local_peer_name)
    }

    pub fn bind_on(port: u16, local_peer_id: String, local_peer_name: String) -> Self {
        let sock = UdpSocket::bind(("0.0.0.0", port))
            .or_else(|_| UdpSocket::bind("0.0.0.0:0"))
            .ok();
        let mut bound_port = 0;
        if let Some(s) = &sock {
            let _ = s.set_nonblocking(true);
            let _ = s.set_broadcast(true);
            bound_port = s.local_addr().map(|a| a.port()).unwrap_or(0);
        }
        Self {
            sock,
            bound_port,
            local_peer_id,
            local_peer_name,
            room_active: false,
            room_name: String::new(),
            save_name: String::new(),
            discovered_peers: HashMap::new(),
        }
    }

    pub fn bound_port(&self) -> u16 {
        self.bound_port
    }

    pub fn update_local_status(
        &mut self,
        peer_name: String,
        room_active: bool,
        room_name: String,
        save_name: String,
    ) {
        self.local_peer_name = peer_name;
        self.room_active = room_active;
        self.room_name = room_name;
        self.save_name = save_name;
    }

    fn build_ping_bytes(&self) -> Option<Vec<u8>> {
        let ping = CoopPresencePing {
            peer_id: self.local_peer_id.clone(),
            peer_name: self.local_peer_name.clone(),
            room_active: self.room_active,
            save_name: self.save_name.clone(),
            room_name: self.room_name.clone(),
        };
        let body = serde_json::to_vec(&ping).ok()?;
        let mut pkt = Vec::with_capacity(PKT_INVITE_PING.len() + body.len());
        pkt.extend_from_slice(PKT_INVITE_PING);
        pkt.extend_from_slice(&body);
        Some(pkt)
    }

    fn build_pong_bytes(&self) -> Option<Vec<u8>> {
        let endpoint = detect_lan_ipv4()
            .map(|ip| format!("{ip}:{}", self.bound_port))
            .unwrap_or_default();
        let pong = CoopPresencePong {
            peer_id: self.local_peer_id.clone(),
            peer_name: self.local_peer_name.clone(),
            room_active: self.room_active,
            save_name: self.save_name.clone(),
            room_name: self.room_name.clone(),
            endpoint,
            seen_at_ms: p2p_now_ms(),
        };
        let body = serde_json::to_vec(&pong).ok()?;
        let mut pkt = Vec::with_capacity(PKT_INVITE_PONG.len() + body.len());
        pkt.extend_from_slice(PKT_INVITE_PONG);
        pkt.extend_from_slice(&body);
        Some(pkt)
    }

    /// Broadcasts a presence ping on LAN (`255.255.255.255:24650`).
    pub fn ping_lan(&self) {
        if let (Some(sock), Some(pkt)) = (&self.sock, self.build_ping_bytes()) {
            let _ = sock.send_to(&pkt, ("255.255.255.255", COOP_INVITE_PORT));
        }
    }

    /// Sends a direct unicast presence ping to a specific IP / Tailscale IP / `ip:port`.
    pub fn ping_endpoint(&self, target: &str) -> Result<(), String> {
        let sock = self
            .sock
            .as_ref()
            .ok_or_else(|| "联机信令 UDP 端口未就绪".to_string())?;
        let addr = resolve_invite_target(target)
            .ok_or_else(|| format!("无法解析目标地址：{target}"))?;
        let pkt = self
            .build_ping_bytes()
            .ok_or_else(|| "序列化在线探测包失败".to_string())?;
        sock.send_to(&pkt, addr)
            .map_err(|e| format!("发送在线探测失败: {e}"))?;
        Ok(())
    }

    /// Sends a direct co-op invite or accept/decline reply packet (`JBOXINV1` + JSON).
    pub fn send_invite_packet(
        &self,
        target: &str,
        packet: &CoopInvitePacket,
    ) -> Result<(), String> {
        let sock = self
            .sock
            .as_ref()
            .ok_or_else(|| "联机信令 UDP 端口未就绪".to_string())?;
        let addr = resolve_invite_target(target)
            .ok_or_else(|| format!("无法解析目标地址：{target}"))?;
        let body = serde_json::to_vec(packet)
            .map_err(|e| format!("序列化联机邀请包失败: {e}"))?;
        let mut pkt = Vec::with_capacity(PKT_INVITE_MSG.len() + body.len());
        pkt.extend_from_slice(PKT_INVITE_MSG);
        pkt.extend_from_slice(&body);
        sock.send_to(&pkt, addr)
            .map_err(|e| format!("发送联机邀请失败: {e}"))?;
        Ok(())
    }

    /// Drains all incoming pings, pongs, and invite packets without blocking.
    pub fn poll(&mut self) -> Vec<CoopInviteEvent> {
        let mut events = Vec::new();
        let mut replies_to_send: Vec<SocketAddr> = Vec::new();
        let now_ms = p2p_now_ms();

        if let Some(sock) = &self.sock {
            let mut buf = [0u8; 8192];
            while let Ok((n, from)) = sock.recv_from(&mut buf) {
                if n <= 8 {
                    continue;
                }
                let magic = &buf[..8];
                let body = &buf[8..n];
                if magic == PKT_INVITE_PING {
                    if let Ok(ping) = serde_json::from_slice::<CoopPresencePing>(body) {
                        if ping.peer_id == self.local_peer_id {
                            continue;
                        }
                        replies_to_send.push(from);
                        let info = CoopPresencePong {
                            peer_id: ping.peer_id.clone(),
                            peer_name: ping.peer_name,
                            room_active: ping.room_active,
                            save_name: ping.save_name,
                            room_name: ping.room_name,
                            endpoint: from.to_string(),
                            seen_at_ms: now_ms,
                        };
                        self.discovered_peers
                            .insert(info.peer_id.clone(), (info.clone(), Instant::now()));
                        events.push(CoopInviteEvent::PeerOnline { from, info });
                    }
                } else if magic == PKT_INVITE_PONG {
                    if let Ok(mut pong) = serde_json::from_slice::<CoopPresencePong>(body) {
                        if pong.peer_id == self.local_peer_id {
                            continue;
                        }
                        if pong.endpoint.trim().is_empty() {
                            pong.endpoint = from.to_string();
                        }
                        pong.seen_at_ms = now_ms;
                        self.discovered_peers
                            .insert(pong.peer_id.clone(), (pong.clone(), Instant::now()));
                        events.push(CoopInviteEvent::PeerOnline { from, info: pong });
                    }
                } else if magic == PKT_INVITE_MSG {
                    if let Ok(mut packet) = serde_json::from_slice::<CoopInvitePacket>(body) {
                        if packet.from_peer_id == self.local_peer_id {
                            continue;
                        }
                        if packet.from_endpoint.trim().is_empty() {
                            packet.from_endpoint = from.to_string();
                        }
                        match packet.kind {
                            CoopInvitePacketKind::Invite => {
                                events.push(CoopInviteEvent::InviteReceived { from, packet });
                            }
                            CoopInvitePacketKind::Accept | CoopInvitePacketKind::Decline => {
                                events.push(CoopInviteEvent::InviteReplied { from, packet });
                            }
                        }
                    }
                }
            }
        }

        if !replies_to_send.is_empty() {
            if let (Some(sock), Some(pong_pkt)) = (&self.sock, self.build_pong_bytes()) {
                for dest in replies_to_send {
                    let _ = sock.send_to(&pong_pkt, dest);
                }
            }
        }

        self.discovered_peers
            .retain(|_, (_, ts)| ts.elapsed() < Duration::from_secs(30));
        events
    }

    pub fn online_peers(&self) -> Vec<CoopPresencePong> {
        let mut list: Vec<CoopPresencePong> = self
            .discovered_peers
            .values()
            .map(|(info, _)| info.clone())
            .collect();
        list.sort_by(|a, b| a.peer_name.cmp(&b.peer_name));
        list
    }
}


pub fn start_coop_session(cfg: CoopStartConfig) -> P2pTunnelHandle {
    let (ev_tx, ev_rx) = mpsc::channel();
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop_flag);
    let lan_code_alternatives = Arc::new(Mutex::new(Vec::new()));
    let lan_codes_shared = Arc::clone(&lan_code_alternatives);

    thread::spawn(move || {
        if let Err(err) = run_coop_worker(cfg, ev_tx.clone(), cmd_rx, stop_clone, lan_codes_shared) {
            let _ = ev_tx.send(P2pEvent::Failed(err));
        }
    });

    P2pTunnelHandle {
        stop_flag,
        rx: ev_rx,
        cmd_tx,
        lan_code_alternatives,
    }
}

type RecvFileBuffer = (String, u32, u32, Vec<Option<Vec<u8>>>);

struct PeerSession {
    addr: SocketAddr,
    started_at: Instant,
    last_punch: Instant,
    last_seen: Instant,
    transport_up: bool,
    rtt_ms: u64,

    // Handshake state
    hello_sent_at: Instant,
    remote_hello: Option<HandshakeHello>,
    cipher: Option<CoopSessionCipher>,
    crypto_confirmed: bool,
    encrypt_active: bool,
    version_check: HandshakeCheckItem,
    crypto_check: HandshakeCheckItem,
    mods_check: HandshakeCheckItem,
    admitted: bool,
    rejected_reason: Option<String>,

    // Reliable chunked Mod manifest exchange
    mods_sent_chunks: Vec<Vec<u8>>,
    mods_acked: bool,
    last_mods_send: Instant,
    recv_mod_chunks: HashMap<u16, Vec<u8>>,
    recv_mod_total: Option<u16>,
    remote_mods: Option<Vec<PeerModSummary>>,

    // Per-peer dedicated loopback UDP socket on Host side (critical for Stardew 2~8P multiplayer!)
    host_loopback_sock: Option<UdpSocket>,

    // Reliable chunked Mod ZIP transfer
    send_queue: VecDeque<(u16, String, Vec<u8>)>,
    next_file_id: u16,
    active_send: Option<(u16, String, Vec<u8>, u32, u32, Instant)>,
    recv_files: HashMap<u16, RecvFileBuffer>,
    /// Mod ZIPs this side asked for and still accepts (set only by our own RequestModSync).
    pull_files_left: u32,
    /// When the pull permission lapses; None means no transfer was requested.
    pull_deadline: Option<Instant>,
}

impl PeerSession {
    fn new(addr: SocketAddr, is_host: bool, mods_chunks: Vec<Vec<u8>>) -> Self {
        let host_loopback_sock = if is_host {
            UdpSocket::bind("127.0.0.1:0").ok().inspect(|s| {
                let _ = s.set_nonblocking(true);
            })
        } else {
            None
        };
        let now = Instant::now();
        Self {
            addr,
            started_at: now,
            last_punch: now - Duration::from_secs(5),
            last_seen: now,
            transport_up: false,
            rtt_ms: 0,
            hello_sent_at: now - Duration::from_secs(5),
            remote_hello: None,
            cipher: None,
            crypto_confirmed: false,
            encrypt_active: false,
            version_check: HandshakeCheckItem {
                status: CheckStatus::Pending,
                summary: "等待版本确认…".into(),
            },
            crypto_check: HandshakeCheckItem {
                status: CheckStatus::Pending,
                summary: "等待 X25519 密钥协商…".into(),
            },
            mods_check: HandshakeCheckItem {
                status: CheckStatus::Pending,
                summary: "等待交换 Mod 清单…".into(),
            },
            admitted: false,
            rejected_reason: None,
            mods_sent_chunks: mods_chunks,
            mods_acked: false,
            last_mods_send: now - Duration::from_secs(5),
            recv_mod_chunks: HashMap::new(),
            recv_mod_total: None,
            remote_mods: None,
            host_loopback_sock,
            send_queue: VecDeque::new(),
            next_file_id: 1,
            active_send: None,
            recv_files: HashMap::new(),
            pull_files_left: 0,
            pull_deadline: None,
        }
    }

    fn clear_pull(&mut self) {
        self.pull_files_left = 0;
        self.pull_deadline = None;
        self.recv_files.clear();
    }

    fn snapshot(&self) -> PeerHandshakeSnapshot {
        let (display_name, platform, app_version, smapi_version) = match &self.remote_hello {
            Some(h) => (
                h.display_name.clone(),
                h.platform.clone(),
                h.app_version.clone(),
                h.smapi_version.clone(),
            ),
            None => (
                self.addr.to_string(),
                "未知".into(),
                "-".into(),
                "-".into(),
            ),
        };
        let safety_fingerprint = self
            .cipher
            .as_ref()
            .map(|c| c.safety_fingerprint.clone())
            .unwrap_or_default();
        PeerHandshakeSnapshot {
            peer_addr: self.addr,
            display_name,
            platform,
            app_version,
            smapi_version,
            rtt_ms: self.rtt_ms,
            version_check: self.version_check.clone(),
            crypto_check: self.crypto_check.clone(),
            mods_check: self.mods_check.clone(),
            safety_fingerprint,
            encrypted: self.encrypt_active && self.crypto_confirmed && self.cipher.is_some(),
            admitted: self.admitted,
            rejected_reason: self.rejected_reason.clone(),
            remote_mods: self.remote_mods.clone(),
        }
    }

    fn can_share_room(&self) -> bool {
        self.admitted && self.encrypt_active && self.crypto_confirmed && self.cipher.is_some()
            && self.crypto_check.status == CheckStatus::Pass
    }

    fn seal_or_plain(&mut self, tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
        let body = if self.encrypt_active {
            if let Some(c) = &mut self.cipher {
                c.seal_packet(tag, payload)
            } else {
                payload.to_vec()
            }
        } else {
            payload.to_vec()
        };
        let mut pkt = Vec::with_capacity(4 + body.len());
        pkt.extend_from_slice(tag);
        pkt.extend_from_slice(&body);
        pkt
    }

    fn open_or_plain(&mut self, tag: &[u8; 4], body: &[u8]) -> Option<Vec<u8>> {
        if self.encrypt_active {
            self.cipher.as_mut()?.open_packet(tag, body)
        } else {
            Some(body.to_vec())
        }
    }
}

fn current_platform_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "macOS"
    } else if cfg!(target_os = "windows") {
        "Windows"
    } else {
        "Linux"
    }
}

fn evaluate_version_check(local: &HandshakeHello, remote: &HandshakeHello) -> (HandshakeCheckItem, bool) {
    if remote.proto_version != local.proto_version {
        return (
            HandshakeCheckItem {
                status: CheckStatus::Fail,
                summary: format!(
                    "协议不兼容 (本地 v{} / 对方 v{})，请升级 JunimoBox",
                    local.proto_version, remote.proto_version
                ),
            },
            false,
        );
    }
    let mut notes = Vec::new();
    let mut warn = false;
    if remote.app_version != local.app_version {
        warn = true;
        notes.push(format!("客户端 v{}", remote.app_version));
    }
    if !local.smapi_version.is_empty()
        && !remote.smapi_version.is_empty()
        && local.smapi_version != remote.smapi_version
    {
        warn = true;
        notes.push(format!("SMAPI {}", remote.smapi_version));
    }
    if warn {
        (
            HandshakeCheckItem {
                status: CheckStatus::Warn,
                summary: format!("协议 v{} 兼容（{}）", remote.proto_version, notes.join(" · ")),
            },
            true,
        )
    } else {
        (
            HandshakeCheckItem {
                status: CheckStatus::Pass,
                summary: format!(
                    "版本一致 · JunimoBox v{} · 协议 v{}",
                    remote.app_version, remote.proto_version
                ),
            },
            true,
        )
    }
}

fn evaluate_mods_check(local: &[PeerModSummary], remote: &[PeerModSummary], digest_match: bool) -> HandshakeCheckItem {
    let diff = compute_mod_diff(local, remote);
    if diff.is_identical() && digest_match {
        HandshakeCheckItem {
            status: CheckStatus::Pass,
            summary: format!("完全一致 ({} 个 Mod · 哈希匹配)", local.len()),
        }
    } else if diff.is_identical() {
        HandshakeCheckItem {
            status: CheckStatus::Warn,
            summary: format!("清单一致 ({} 个 Mod)，但内容摘要有细微差异", local.len()),
        }
    } else {
        let mut parts = Vec::new();
        if !diff.missing_locally.is_empty() {
            parts.push(format!("缺 {}", diff.missing_locally.len()));
        }
        if !diff.extra_locally.is_empty() {
            parts.push(format!("多 {}", diff.extra_locally.len()));
        }
        if !diff.version_mismatch.is_empty() {
            parts.push(format!("版本差 {}", diff.version_mismatch.len()));
        }
        if !diff.content_mismatch.is_empty() {
            parts.push(format!("内容差 {}", diff.content_mismatch.len()));
        }
        HandshakeCheckItem {
            status: CheckStatus::Warn,
            summary: parts.join(" · "),
        }
    }
}

enum GameSocket {
    System(UdpSocket),
    Embedded(crate::tailscale::GamePackets),
}

impl GameSocket {
    fn send_to(&self, data: &[u8], addr: SocketAddr) -> std::io::Result<()> {
        match self {
            Self::System(sock) => sock.send_to(data, addr).map(|_| ()),
            Self::Embedded(sock) => sock.send(data, addr),
        }
    }

    fn receive(&self, buf: &mut [u8]) -> Result<Option<(usize, SocketAddr)>, String> {
        match self {
            Self::System(sock) => Ok(sock.recv_from(buf).ok()),
            Self::Embedded(sock) => sock.receive(buf),
        }
    }
}

fn bind_session(cfg: &CoopStartConfig, tx: &mpsc::Sender<P2pEvent>) -> Result<(GameSocket, SocketAddr, NatType), String> {
    if let Some(pipe) = &cfg.embedded {
        let ip = cfg.tailscale_ip.ok_or("Missing Tailscale address")?;
        let (sock, addr) = pipe.bind(ip)?;
        return Ok((GameSocket::Embedded(sock), addr, NatType::TailscaleMesh));
    }
    let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("绑定本地 UDP 端口失败: {e}"))?;
    let _ = sock.set_read_timeout(Some(Duration::from_millis(10)));
    let bound_port = sock.local_addr().map(|a| a.port()).unwrap_or(0);

    let (share_addr, nat_type) = match cfg.transport {
        CoopTransportMode::Lan => {
            let _ = tx.send(P2pEvent::Status("正在准备局域网连接…".into()));
            let lan_ip = detect_lan_ipv4().unwrap_or(Ipv4Addr::LOCALHOST);
            (SocketAddr::new(IpAddr::V4(lan_ip), bound_port), NatType::LocalLan)
        }
        CoopTransportMode::Tailscale => {
            let Some(ts_ip) = cfg.tailscale_ip else {
                return Err("请先登录 Tailscale，再重试连接。".into());
            };
            let _ = tx.send(P2pEvent::Status("正在准备异地组网连接…".into()));
            (SocketAddr::new(IpAddr::V4(ts_ip), bound_port), NatType::TailscaleMesh)
        }
        CoopTransportMode::StunP2p => {
            let _ = tx.send(P2pEvent::Status("正在检查能否直连…".into()));
            let stun1 = stun_binding_query(&sock, "stun.l.google.com:19302")
                .or_else(|_| stun_binding_query(&sock, "stun1.l.google.com:19302"));
            let stun2 = stun_binding_query(&sock, "stun.cloudflare.com:3478")
                .or_else(|_| stun_binding_query(&sock, "stun2.l.google.com:19302"));

            match (stun1, stun2) {
                (Ok(a1), Ok(a2)) => {
                    let nat = if a1.port() == a2.port() && a1.ip() == a2.ip() {
                        NatType::ConeFriendly
                    } else {
                        NatType::SymmetricHard
                    };
                    (a1, nat)
                }
                (Ok(a1), Err(_)) => (a1, NatType::Unknown),
                (Err(_), Ok(a2)) => (a2, NatType::Unknown),
                (Err(_), Err(_)) => {
                    return Err("无法准备直连。可改用 Tailscale；如果在同一网络，也可以用局域网直连。".into())
                }
            }
        }
    };

    Ok((GameSocket::System(sock), share_addr, nat_type))
}

fn send_session_departure(socket: &GameSocket, reason: &str, peer: &mut PeerSession) {
    if !peer.admitted || !peer.crypto_confirmed {
        return;
    }
    if let Ok(payload) = serde_json::to_vec(&HandshakeAdmit { admitted: false, reason: reason.into() }) {
        let packet = peer.seal_or_plain(PKT_BYE, &payload);
        let _ = socket.send_to(&packet, peer.addr);
    }
}

fn run_coop_worker(
    cfg: CoopStartConfig,
    tx: mpsc::Sender<P2pEvent>,
    cmd_rx: Receiver<P2pCommand>,
    stop: Arc<AtomicBool>,
    lan_codes_shared: Arc<Mutex<Vec<(Ipv4Addr, String)>>>,
) -> Result<(), String> {
    let (sock, share_addr, nat_type) = bind_session(&cfg, &tx)?;

    // Guest binds local Stardew proxy port 127.0.0.1:24643; Host uses per-peer loopback sockets
    let guest_local_sock = if cfg.role == P2pRole::Guest {
        let s = UdpSocket::bind("127.0.0.1:24643")
            .or_else(|_| UdpSocket::bind("127.0.0.1:0"))
            .map_err(|e| format!("绑定本地游戏转发端口失败: {e}"))?;
        let _ = s.set_nonblocking(true);
        Some(s)
    } else {
        None
    };
    let local_port = guest_local_sock
        .as_ref()
        .and_then(|s| s.local_addr().ok())
        .map(|a| a.port())
        .unwrap_or(24642);

    let keypair = CoopKeypair::generate()?;
    let local_mods_digest = compute_mods_digest(&cfg.local_mods);
    let local_hello = HandshakeHello {
        proto_version: COOP_PROTO_VERSION,
        app_version: env!("CARGO_PKG_VERSION").to_string(),
        smapi_version: cfg.smapi_version.clone(),
        game_version: cfg.game_version.clone(),
        display_name: if cfg.display_name.trim().is_empty() {
            "JunimoBox 玩家".into()
        } else {
            cfg.display_name.clone()
        },
        platform: current_platform_label().into(),
        transport: cfg.transport,
        session_mode: cfg.session_mode,
        x25519_pub: keypair.public,
        cipher_suite: CIPHER_SUITE_NAME.into(),
        encrypt_traffic: cfg.encrypt_traffic,
        mod_count: cfg.local_mods.len(),
        mods_digest: local_mods_digest.clone(),
    };
    let local_hello_bytes = serde_json::to_vec(&local_hello).unwrap_or_default();

    let mods_json = serde_json::to_vec(&cfg.local_mods).unwrap_or_default();
    let mods_chunks: Vec<Vec<u8>> = if mods_json.is_empty() {
        vec![b"[]".to_vec()]
    } else {
        mods_json
            .chunks(MOD_LIST_CHUNK_SIZE)
            .map(|c| c.to_vec())
            .collect()
    };

    let share_code = encode_peer_code_for(cfg.transport, share_addr);
    let _ = tx.send(P2pEvent::EndpointReady {
        bind_addr: share_addr,
        share_code,
        nat_type,
        local_game_port: local_port,
        transport: cfg.transport,
    });

    // Optional LAN room broadcast socket (Host only)
    let broadcasts_lan = cfg.role == P2pRole::Host && cfg.transport == CoopTransportMode::Lan;
    let refresh_lan_routes = || {
        let routes = lan_beacon_routes(share_addr);
        if let Ok(mut codes) = lan_codes_shared.lock() {
            *codes = lan_peer_code_alternatives(share_addr, routes.iter().map(|route| route.advertised_ip));
        }
        routes
    };
    let mut lan_bcast_routes = if broadcasts_lan { refresh_lan_routes() } else { Vec::new() };
    let mut last_beacon = Instant::now() - Duration::from_secs(5);
    let mut last_lan_route_refresh = Instant::now();

    let host_stardew_addr: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 24642);
    let mut guest_game_client: Option<SocketAddr> = None;
    let mut peers: HashMap<SocketAddr, PeerSession> = HashMap::new();

    let mut buf = [0u8; 65535];
    let mut local_buf = [0u8; 65535];
    let is_host = cfg.role == P2pRole::Host;
    let max_guests = cfg.session_mode.max_guests();

    while !stop.load(Ordering::Relaxed) {
        // 1. Announce the room on each directly attached LAN subnet.
        if broadcasts_lan && last_beacon.elapsed() >= Duration::from_millis(1500) {
            // A VM bridge/VPN interface may come up or change address while
            // the host is running, so do not keep the startup route set forever.
            if last_lan_route_refresh.elapsed() >= Duration::from_secs(15) {
                lan_bcast_routes = refresh_lan_routes();
                last_lan_route_refresh = Instant::now();
            }
            let mut beacon = LanRoomBeacon {
                room_name: if cfg.room_name.trim().is_empty() {
                    format!("{} 的农场", local_hello.display_name)
                } else {
                    cfg.room_name.clone()
                },
                host_name: local_hello.display_name.clone(),
                host_addr: share_addr,
                app_version: local_hello.app_version.clone(),
                proto_version: COOP_PROTO_VERSION,
                session_mode: cfg.session_mode,
                player_count: 1 + peers.values().filter(|p| p.admitted).count(),
                max_players: 1 + max_guests,
                mod_count: cfg.local_mods.len(),
            };
            for route in &lan_bcast_routes {
                beacon.host_addr.set_ip(route.advertised_ip);
                if let Ok(payload) = serde_json::to_vec(&beacon) {
                    let mut pkt = Vec::with_capacity(4 + payload.len());
                    pkt.extend_from_slice(PKT_LAN_BEACON);
                    pkt.extend_from_slice(&payload);
                    let _ = route.socket.send_to(&pkt, route.destination);
                }
            }
            last_beacon = Instant::now();
        }

        // 2. Process UI commands
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                P2pCommand::AddPeer(addr) => {
                    if peers.contains_key(&addr) {
                        continue;
                    }
                    if !is_host {
                        guest_game_client = None;
                        for (peer, mut session) in peers.drain() {
                            send_session_departure(&sock, "对方已切换联机房间", &mut session);
                            let _ = tx.send(P2pEvent::PeerDisconnected {
                                peer,
                                reason: "已切换联机房间".into(),
                            });
                        }
                    } else if peers.len() >= max_guests {
                        let _ = tx.send(P2pEvent::Status(format!(
                            "房间人数已达上限（最多 {} 人）",
                            1 + max_guests
                        )));
                        continue;
                    }
                    let session = PeerSession::new(addr, is_host, mods_chunks.clone());
                    let snap = session.snapshot();
                    peers.insert(addr, session);
                    let _ = tx.send(P2pEvent::PeerUpdated(Box::new(snap)));
                    let _ = tx.send(P2pEvent::Status("正在连接房间…".into()));
                }
                P2pCommand::ApprovePeer(addr) => {
                    if is_host {
                        if let Some(p) = peers.get_mut(&addr) {
                            // Even explicit consent must never bypass protocol or encryption checks.
                            if p.admitted || !p.crypto_confirmed
                                || p.crypto_check.status != CheckStatus::Pass
                                || p.version_check.status == CheckStatus::Fail
                                || p.remote_mods.is_none()
                            {
                                continue;
                            }
                            p.admitted = true;
                            p.rejected_reason = None;
                            let admit = HandshakeAdmit {
                                admitted: true,
                                reason: "房主已放行加入".into(),
                            };
                            if let Ok(payload) = serde_json::to_vec(&admit) {
                                let pkt = p.seal_or_plain(PKT_ADMIT, &payload);
                                let _ = sock.send_to(&pkt, addr);
                            }
                            let _ = tx.send(P2pEvent::PeerUpdated(Box::new(p.snapshot())));
                            let _ = tx.send(P2pEvent::Connected {
                                peer: addr,
                                rtt_ms: p.rtt_ms,
                                local_join_hint: "请在星露谷内正常开启「合作 → 主持游戏」（默认 UDP 24642）".into(),
                            });
                        }
                    }
                }
                P2pCommand::KickPeer(addr, reason) => {
                    if let Some(mut p) = peers.remove(&addr) {
                        let admit = HandshakeAdmit {
                            admitted: false,
                            reason: reason.clone(),
                        };
                        if let Ok(payload) = serde_json::to_vec(&admit) {
                            let pkt = p.seal_or_plain(PKT_BYE, &payload);
                            let _ = sock.send_to(&pkt, addr);
                        }
                        let _ = tx.send(P2pEvent::PeerDisconnected { peer: addr, reason });
                    }
                }
                P2pCommand::RequestModSync(addr, mut ids) => {
                    // Ask for no more Mods than one request may receive; the rest can follow in a later sync.
                    ids.truncate(MAX_PULL_FILES as usize);
                    if let Some(p) = peers.get_mut(&addr) {
                        if p.crypto_confirmed {
                            if let Ok(payload) = serde_json::to_vec(&ids) {
                                let pkt = p.seal_or_plain(PKT_SYNC_REQ, &payload);
                                let _ = sock.send_to(&pkt, addr);
                                // Only now may this peer send us Mod files, and only as many as we asked for.
                                p.recv_files.clear();
                                p.pull_files_left = ids.len() as u32;
                                p.pull_deadline = Some(Instant::now() + PULL_REQUEST_TTL);
                                let _ = tx.send(P2pEvent::Status(format!(
                                    "已向对方发起 {} 个缺失 Mod 的加密直连同步请求…",
                                    ids.len()
                                )));
                            }
                        }
                    }
                }
                P2pCommand::RejectModSync(addr) => {
                    if let Some(p) = peers.get_mut(&addr) {
                        let pkt = p.seal_or_plain(PKT_SYNC_REJ, b"rej");
                        let _ = sock.send_to(&pkt, addr);
                        let _ = tx.send(P2pEvent::Status("已拒绝本次 Mod 传输请求".into()));
                    }
                }
                P2pCommand::ApproveModSync(addr, mods) => {
                    if let Some(p) = peers.get_mut(&addr) {
                        let _ = tx.send(P2pEvent::Status(format!(
                            "已同意同步，正在打包并加密发送 {} 个 Mod…",
                            mods.len()
                        )));
                        for (name, path) in mods {
                            if let Ok(zip_bytes) = zip_mod_folder_to_bytes(&path) {
                                // The receiver refuses anything above its size cap, so don't send it.
                                if zip_bytes.len() > MAX_RECV_FILE_CHUNKS as usize * CHUNK_SIZE {
                                    let _ = tx.send(P2pEvent::Status(format!(
                                        "{name} 打包后超过 64 MB，无法通过直连发送，已跳过"
                                    )));
                                    continue;
                                }
                                let fid = p.next_file_id;
                                p.next_file_id = p.next_file_id.wrapping_add(1).max(1);
                                p.send_queue.push_back((fid, name, zip_bytes));
                            }
                        }
                    }
                }
                P2pCommand::SendHubPayload { peer, payload } => {
                    if payload.len() <= MAX_HUB_FRAME_PAYLOAD {
                        if let Some(p) = peers.get_mut(&peer).filter(|p| p.can_share_room()) {
                            let mut framed = Vec::with_capacity(HUB_FRAME_MAGIC.len() + payload.len());
                            framed.extend_from_slice(HUB_FRAME_MAGIC);
                            framed.extend_from_slice(&payload);
                            let pkt = p.seal_or_plain(PKT_DATA, &framed);
                            let _ = sock.send_to(&pkt, peer);
                        }
                    }
                }
            }
        }

        // 3. Periodic punch, handshake hello, mod-manifest chunks, and file transfers per peer
        let mut timed_out = Vec::new();
        for (&addr, p) in peers.iter_mut() {
            let interval = if p.transport_up {
                Duration::from_secs(5)
            } else {
                Duration::from_millis(300)
            };
            if p.last_punch.elapsed() >= interval {
                let _ = sock.send_to(PKT_PUNCH, addr);
                p.last_punch = Instant::now();
            }

            if p.transport_up && !p.crypto_confirmed && p.hello_sent_at.elapsed() >= Duration::from_millis(700) {
                let mut pkt = Vec::with_capacity(4 + local_hello_bytes.len());
                pkt.extend_from_slice(PKT_HELLO);
                pkt.extend_from_slice(&local_hello_bytes);
                let _ = sock.send_to(&pkt, addr);
                p.hello_sent_at = Instant::now();
            }

            // Send chunked Mod list once encryption is negotiated
            if p.crypto_confirmed && !p.mods_acked && p.last_mods_send.elapsed() >= Duration::from_millis(700) {
                let total = p.mods_sent_chunks.len().max(1) as u16;
                for idx in 0..p.mods_sent_chunks.len() {
                    let chunk = p.mods_sent_chunks[idx].clone();
                    let mut raw = Vec::with_capacity(4 + chunk.len());
                    raw.extend_from_slice(&(idx as u16).to_be_bytes());
                    raw.extend_from_slice(&total.to_be_bytes());
                    raw.extend_from_slice(&chunk);
                    let pkt = p.seal_or_plain(PKT_MODS_CHUNK, &raw);
                    let _ = sock.send_to(&pkt, addr);
                }
                p.last_mods_send = Instant::now();
            }

            // Drop a requested transfer that never started or stalled
            if p.pull_deadline.is_some_and(|d| Instant::now() >= d) {
                if !p.recv_files.is_empty() {
                    let _ = tx.send(P2pEvent::Status("Mod 传输超时，已丢弃未完成的文件".into()));
                }
                p.clear_pull();
            }

            // Drive reliable chunked Mod ZIP transfer
            if p.crypto_confirmed {
                if p.active_send.is_none() {
                    if let Some((fid, name, bytes)) = p.send_queue.pop_front() {
                        let total = (bytes.len().div_ceil(CHUNK_SIZE)).max(1) as u32;
                        p.active_send = Some((fid, name, bytes, 0, total, Instant::now() - Duration::from_secs(1)));
                    }
                }
                let send_payload = if let Some((fid, ref name, ref bytes, idx, total, ref mut last_sent)) = p.active_send {
                    if last_sent.elapsed() >= Duration::from_millis(70) {
                        let start = (idx as usize) * CHUNK_SIZE;
                        let end = (start + CHUNK_SIZE).min(bytes.len());
                        let slice = &bytes[start..end];
                        let name_b = name.as_bytes();
                        let name_len = name_b.len().min(200) as u16;
                        let mut raw = Vec::with_capacity(12 + name_len as usize + slice.len());
                        raw.extend_from_slice(&fid.to_be_bytes());
                        raw.extend_from_slice(&idx.to_be_bytes());
                        raw.extend_from_slice(&total.to_be_bytes());
                        raw.extend_from_slice(&name_len.to_be_bytes());
                        raw.extend_from_slice(&name_b[..name_len as usize]);
                        raw.extend_from_slice(slice);
                        *last_sent = Instant::now();
                        Some(raw)
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(raw) = send_payload {
                    let pkt = p.seal_or_plain(PKT_FILE_CHUNK, &raw);
                    let _ = sock.send_to(&pkt, addr);
                }
            }

            let stale_session = p.transport_up && p.last_seen.elapsed() > Duration::from_secs(25);
            if stale_session || (!p.transport_up && p.started_at.elapsed() > Duration::from_secs(25)) {
                timed_out.push((addr, stale_session));
            }
        }
        for (addr, stale_session) in timed_out {
            peers.remove(&addr);
            if stale_session {
                let _ = tx.send(P2pEvent::PeerDisconnected { peer: addr, reason: "对方连接已超时".into() });
                continue;
            }
            let msg = match cfg.transport {
                CoopTransportMode::StunP2p => {
                    "直连没有成功，可换用 Tailscale 异地组网。".to_string()
                }
                CoopTransportMode::Lan => "局域网连接超时，请确认双方在同一局域网且防火墙放行".to_string(),
                CoopTransportMode::Tailscale => "Tailscale 连接超时，请确认双方已加入同一个共享网络。".to_string(),
            };
            let _ = tx.send(P2pEvent::PeerDisconnected { peer: addr, reason: msg });
        }

        // 4. Receive UDP packets from remote peers
        if let Some((n, from)) = sock.receive(&mut buf)? {
            if n >= 4 {
                // On Host side (LAN or Tailscale), auto-accept incoming connections without needing manual peer code entry!
                if is_host
                    && !peers.contains_key(&from)
                    && (&buf[..4] == PKT_PUNCH || &buf[..4] == PKT_HELLO)
                {
                    if peers.len() < max_guests {
                        let mut session = PeerSession::new(from, true, mods_chunks.clone());
                        session.transport_up = true;
                        let snap = session.snapshot();
                        peers.insert(from, session);
                        let _ = tx.send(P2pEvent::PeerUpdated(Box::new(snap)));
                    } else {
                        let reject = HandshakeAdmit {
                            admitted: false,
                            reason: format!("房间已满（最多 {} 人）", 1 + max_guests),
                        };
                        if let Ok(payload) = serde_json::to_vec(&reject) {
                            let mut pkt = Vec::with_capacity(4 + payload.len());
                            pkt.extend_from_slice(PKT_BYE);
                            pkt.extend_from_slice(&payload);
                            let _ = sock.send_to(&pkt, from);
                        }
                        continue;
                    }
                }

                if let Some(p) = peers.get_mut(&from) {
                    p.last_seen = Instant::now();
                    let tag = &buf[..4];

                    if tag == PKT_PUNCH {
                        let _ = sock.send_to(PKT_ACK, from);
                        if !p.transport_up {
                            p.transport_up = true;
                            p.rtt_ms = p.started_at.elapsed().as_millis().min(999) as u64;
                            let _ = tx.send(P2pEvent::PeerUpdated(Box::new(p.snapshot())));
                        }
                    } else if tag == PKT_ACK {
                        if !p.transport_up {
                            p.transport_up = true;
                            p.rtt_ms = p.last_punch.elapsed().as_millis().min(999) as u64;
                            let _ = tx.send(P2pEvent::PeerUpdated(Box::new(p.snapshot())));
                        }
                    } else if tag == PKT_HELLO {
                        if let Ok(remote_hello) = serde_json::from_slice::<HandshakeHello>(&buf[4..n]) {
                            p.transport_up = true;
                            let (ver_item, ver_ok) = evaluate_version_check(&local_hello, &remote_hello);
                            p.version_check = ver_item.clone();
                            p.remote_hello = Some(remote_hello.clone());

                            if local_hello.encrypt_traffic && !remote_hello.encrypt_traffic {
                                p.encrypt_active = false;
                                p.crypto_confirmed = false;
                                p.crypto_check = HandshakeCheckItem {
                                    status: CheckStatus::Fail,
                                    summary: "对方未开启端到端加密，已拒绝降级连接".into(),
                                };
                                let _ = tx.send(P2pEvent::PeerUpdated(Box::new(p.snapshot())));
                                continue;
                            }
                            let encrypt_active = local_hello.encrypt_traffic && remote_hello.encrypt_traffic;
                            p.encrypt_active = encrypt_active;

                            match CoopSessionCipher::derive(&keypair, &remote_hello.x25519_pub, is_host) {
                                Ok(cipher) => {
                                    let vtag = cipher.verify_tag;
                                    let fp = cipher.safety_fingerprint.clone();
                                    p.cipher = Some(cipher);
                                    p.crypto_check = HandshakeCheckItem {
                                        status: CheckStatus::Pass,
                                        summary: if encrypt_active {
                                            format!("{CIPHER_SUITE_NAME} · 指纹 {fp}")
                                        } else {
                                            format!("已握手（传输层保护）· 指纹 {fp}")
                                        },
                                    };
                                    let ack = HandshakeAck {
                                        hello: local_hello.clone(),
                                        verify_tag: vtag,
                                        version_ok: ver_ok,
                                        version_note: ver_item.summary.clone(),
                                        crypto_ok: true,
                                    };
                                    if let Ok(payload) = serde_json::to_vec(&ack) {
                                        let mut pkt = Vec::with_capacity(4 + payload.len());
                                        pkt.extend_from_slice(PKT_HELLO_ACK);
                                        pkt.extend_from_slice(&payload);
                                        let _ = sock.send_to(&pkt, from);
                                    }
                                }
                                Err(e) => {
                                    p.crypto_check = HandshakeCheckItem {
                                        status: CheckStatus::Fail,
                                        summary: e,
                                    };
                                }
                            }
                            let _ = tx.send(P2pEvent::PeerUpdated(Box::new(p.snapshot())));
                        }
                    } else if tag == PKT_HELLO_ACK {
                        if let Ok(ack) = serde_json::from_slice::<HandshakeAck>(&buf[4..n]) {
                            p.transport_up = true;
                            let (ver_item, ver_ok) = evaluate_version_check(&local_hello, &ack.hello);
                            p.version_check = ver_item;
                            p.remote_hello = Some(ack.hello.clone());
                            if local_hello.encrypt_traffic && !ack.hello.encrypt_traffic {
                                p.encrypt_active = false;
                                p.crypto_confirmed = false;
                                p.crypto_check = HandshakeCheckItem {
                                    status: CheckStatus::Fail,
                                    summary: "对方未开启端到端加密，已拒绝降级连接".into(),
                                };
                                let _ = tx.send(P2pEvent::PeerUpdated(Box::new(p.snapshot())));
                                continue;
                            }
                            let encrypt_active = local_hello.encrypt_traffic && ack.hello.encrypt_traffic;
                            p.encrypt_active = encrypt_active;

                            if p.cipher.is_none() {
                                if let Ok(c) = CoopSessionCipher::derive(&keypair, &ack.hello.x25519_pub, is_host) {
                                    p.cipher = Some(c);
                                }
                            }
                            if let Some(c) = &p.cipher {
                                if c.verify_tag == ack.verify_tag && ack.crypto_ok {
                                    let was_confirmed = p.crypto_confirmed;
                                    p.crypto_confirmed = true;
                                    p.crypto_check = HandshakeCheckItem {
                                        status: CheckStatus::Pass,
                                        summary: if encrypt_active {
                                            format!("已确认 {CIPHER_SUITE_NAME} · 指纹 {}", c.safety_fingerprint)
                                        } else {
                                            format!("已确认 · 指纹 {}", c.safety_fingerprint)
                                        },
                                    };
                                    if !was_confirmed {
                                        let reply_ack = HandshakeAck {
                                            hello: local_hello.clone(),
                                            verify_tag: c.verify_tag,
                                            version_ok: ver_ok,
                                            version_note: p.version_check.summary.clone(),
                                            crypto_ok: true,
                                        };
                                        if let Ok(payload) = serde_json::to_vec(&reply_ack) {
                                            let mut pkt = Vec::with_capacity(4 + payload.len());
                                            pkt.extend_from_slice(PKT_HELLO_ACK);
                                            pkt.extend_from_slice(&payload);
                                            let _ = sock.send_to(&pkt, from);
                                        }
                                    }
                                } else {
                                    p.crypto_check = HandshakeCheckItem {
                                        status: CheckStatus::Fail,
                                        summary: "加密指纹校验失败，已拒绝建立隧道".into(),
                                    };
                                }
                            }
                            let _ = tx.send(P2pEvent::PeerUpdated(Box::new(p.snapshot())));
                        }
                    } else if tag == PKT_MODS_CHUNK && p.crypto_confirmed {
                        if let Some(raw) = p.open_or_plain(PKT_MODS_CHUNK, &buf[4..n]) {
                            if raw.len() >= 4 {
                                let idx = u16::from_be_bytes([raw[0], raw[1]]);
                                let total = u16::from_be_bytes([raw[2], raw[3]]).max(1);
                                let admissible = mod_list_chunk_admissible(idx, total, raw.len() - 4);
                                if admissible {
                                    if p.recv_mod_total.is_some_and(|t| t != total) {
                                        p.recv_mod_chunks.clear();
                                    }
                                    p.recv_mod_total = Some(total);
                                    p.recv_mod_chunks.insert(idx, raw[4..].to_vec());
                                }

                                if admissible && p.recv_mod_chunks.len() == total as usize {
                                    let ack_pkt = p.seal_or_plain(PKT_MODS_ACK, b"ok");
                                    let _ = sock.send_to(&ack_pkt, from);

                                    let mut assembled = Vec::new();
                                    for i in 0..total {
                                        if let Some(c) = p.recv_mod_chunks.get(&i) {
                                            assembled.extend_from_slice(c);
                                        }
                                    }
                                    if let Ok(remote_mods) = serde_json::from_slice::<Vec<PeerModSummary>>(&assembled) {
                                        let digest_match = p
                                            .remote_hello
                                            .as_ref()
                                            .map(|h| h.mods_digest == local_mods_digest)
                                            .unwrap_or(false);
                                        p.mods_check = evaluate_mods_check(&cfg.local_mods, &remote_mods, digest_match);
                                        p.remote_mods = Some(remote_mods.clone());
                                        let _ = tx.send(P2pEvent::PeerModsReceived {
                                            peer: from,
                                            mods: remote_mods,
                                        });

                                        // Host auto-admits when version != Fail, crypto == Pass, and mods == Pass
                                        if is_host
                                            && !cfg.require_host_approval
                                            && !p.admitted
                                            && p.version_check.status != CheckStatus::Fail
                                            && p.crypto_check.status == CheckStatus::Pass
                                            && p.mods_check.status == CheckStatus::Pass
                                        {
                                            p.admitted = true;
                                            let admit = HandshakeAdmit {
                                                admitted: true,
                                                reason: "握手与 Mod 校验全部通过".into(),
                                            };
                                            if let Ok(payload) = serde_json::to_vec(&admit) {
                                                let pkt = p.seal_or_plain(PKT_ADMIT, &payload);
                                                let _ = sock.send_to(&pkt, from);
                                            }
                                            let _ = tx.send(P2pEvent::Connected {
                                                peer: from,
                                                rtt_ms: p.rtt_ms,
                                                local_join_hint: "请在星露谷内正常开启「合作 → 主持游戏」（默认 UDP 24642）".into(),
                                            });
                                        }
                                        let _ = tx.send(P2pEvent::PeerUpdated(Box::new(p.snapshot())));
                                    }
                                }
                            }
                        }
                    } else if tag == PKT_MODS_ACK && p.crypto_confirmed {
                        if p.open_or_plain(PKT_MODS_ACK, &buf[4..n]).is_some() {
                            p.mods_acked = true;
                        }
                    } else if tag == PKT_ADMIT && p.crypto_confirmed {
                        if let Some(raw) = p.open_or_plain(PKT_ADMIT, &buf[4..n]) {
                            if let Ok(admit) = serde_json::from_slice::<HandshakeAdmit>(&raw) {
                                p.admitted = admit.admitted;
                                if admit.admitted {
                                    p.rejected_reason = None;
                                    let hint = if is_host {
                                        "请在星露谷内正常开启「合作 → 主持游戏」（默认 UDP 24642）".into()
                                    } else {
                                        format!("请在星露谷内选择「合作 → 加入局域网游戏」，输入 127.0.0.1:{local_port}")
                                    };
                                    let _ = tx.send(P2pEvent::Connected {
                                        peer: from,
                                        rtt_ms: p.rtt_ms,
                                        local_join_hint: hint,
                                    });
                                } else {
                                    p.rejected_reason = Some(admit.reason);
                                }
                                let _ = tx.send(P2pEvent::PeerUpdated(Box::new(p.snapshot())));
                            }
                        }
                    } else if tag == PKT_BYE {
                        let authenticated = p.open_or_plain(PKT_BYE, &buf[4..n]);
                        if p.encrypt_active && p.crypto_confirmed && authenticated.is_none() {
                            continue;
                        }
                        let reason = authenticated
                            .and_then(|r| serde_json::from_slice::<HandshakeAdmit>(&r).ok())
                            .or_else(|| {
                                if !(p.encrypt_active && p.crypto_confirmed) {
                                    serde_json::from_slice::<HandshakeAdmit>(&buf[4..n]).ok()
                                } else {
                                    None
                                }
                            })
                            .map(|a| a.reason)
                            .unwrap_or_else(|| "对方已断开连接".into());
                        peers.remove(&from);
                        let _ = tx.send(P2pEvent::PeerDisconnected { peer: from, reason });
                    } else if tag == PKT_SYNC_REQ && p.crypto_confirmed {
                        if let Some(raw) = p.open_or_plain(PKT_SYNC_REQ, &buf[4..n]) {
                            if let Ok(ids) = serde_json::from_slice::<Vec<String>>(&raw) {
                                let _ = tx.send(P2pEvent::SyncRequestedByPeer {
                                    peer: from,
                                    unique_ids: ids,
                                });
                            }
                        }
                    } else if tag == PKT_SYNC_REJ && p.crypto_confirmed {
                        if p.open_or_plain(PKT_SYNC_REJ, &buf[4..n]).is_some() {
                            p.clear_pull();
                            let _ = tx.send(P2pEvent::SyncRejectedByPeer(from));
                        }
                    } else if tag == PKT_FILE_ACK && p.crypto_confirmed {
                        if let Some(raw) = p.open_or_plain(PKT_FILE_ACK, &buf[4..n]) {
                            if raw.len() >= 6 {
                                let fid = u16::from_be_bytes([raw[0], raw[1]]);
                                let ack_idx = u32::from_be_bytes([raw[2], raw[3], raw[4], raw[5]]);
                                let mut done_name = None;
                                if let Some((sfid, ref name, _, ref mut cur_idx, total, ref mut last_sent)) = p.active_send {
                                    if sfid == fid && ack_idx == *cur_idx {
                                        *cur_idx += 1;
                                        *last_sent = Instant::now() - Duration::from_secs(1);
                                        let ratio = (*cur_idx as f32 / total.max(1) as f32).clamp(0.0, 1.0);
                                        if *cur_idx % 8 == 0 || *cur_idx >= total {
                                            let _ = tx.send(P2pEvent::ModTransferProgress {
                                                peer: from,
                                                mod_name: name.clone(),
                                                ratio,
                                                sending: true,
                                            });
                                        }
                                        if *cur_idx >= total {
                                            done_name = Some(name.clone());
                                        }
                                    }
                                }
                                if let Some(dn) = done_name {
                                    p.active_send = None;
                                    let _ = tx.send(P2pEvent::Status(format!("已加密发送完成：{dn}")));
                                }
                            }
                        }
                    } else if tag == PKT_FILE_CHUNK && p.crypto_confirmed {
                        if let Some(raw) = p.open_or_plain(PKT_FILE_CHUNK, &buf[4..n]) {
                            if raw.len() >= 12 {
                                let fid = u16::from_be_bytes([raw[0], raw[1]]);
                                let idx = u32::from_be_bytes([raw[2], raw[3], raw[4], raw[5]]);
                                let total = u32::from_be_bytes([raw[6], raw[7], raw[8], raw[9]]).max(1);
                                let name_len = u16::from_be_bytes([raw[10], raw[11]]) as usize;
                                let known = p.recv_files.get(&fid).map(|e| e.1);
                                let admissible = 12 + name_len <= raw.len()
                                    && file_chunk_admissible(
                                        p.pull_files_left,
                                        p.pull_deadline,
                                        Instant::now(),
                                        p.recv_files.len(),
                                        known,
                                        idx,
                                        total,
                                        raw.len() - 12 - name_len,
                                    );
                                if admissible {
                                    p.pull_deadline = Some(
                                        p.pull_deadline
                                            .unwrap_or_else(Instant::now)
                                            .max(Instant::now() + PULL_IDLE_TTL),
                                    );
                                    let name = String::from_utf8_lossy(&raw[12..12 + name_len]).into_owned();
                                    let data = raw[12 + name_len..].to_vec();
                                    let mut ack_raw = [0u8; 6];
                                    ack_raw[0..2].copy_from_slice(&fid.to_be_bytes());
                                    ack_raw[2..6].copy_from_slice(&idx.to_be_bytes());
                                    let ack_pkt = p.seal_or_plain(PKT_FILE_ACK, &ack_raw);
                                    let _ = sock.send_to(&ack_pkt, from);

                                    let entry = p.recv_files.entry(fid).or_insert_with(|| {
                                        (name.clone(), total, 0, vec![None; total as usize])
                                    });
                                    if (idx as usize) < entry.3.len() && entry.3[idx as usize].is_none() {
                                        entry.3[idx as usize] = Some(data);
                                        entry.2 = entry.2.saturating_add(1);
                                    }
                                    let got = entry.2 as usize;
                                    let ratio = (got as f32 / entry.1 as f32).clamp(0.0, 1.0);
                                    if got.is_multiple_of(8) || got == entry.1 as usize {
                                        let _ = tx.send(P2pEvent::ModTransferProgress {
                                            peer: from,
                                            mod_name: entry.0.clone(),
                                            ratio,
                                            sending: false,
                                        });
                                    }
                                    if got == entry.1 as usize {
                                        if let Some((done_name, _, _, chunks)) = p.recv_files.remove(&fid) {
                                            p.pull_files_left = p.pull_files_left.saturating_sub(1);
                                            if p.pull_files_left == 0 {
                                                p.clear_pull();
                                            }
                                            let mut full = Vec::new();
                                            for c in chunks.into_iter().flatten() {
                                                full.extend_from_slice(&c);
                                            }
                                            let _ = tx.send(P2pEvent::ModTransferReceived {
                                                peer: from,
                                                mod_name: done_name,
                                                zip_bytes: full,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    } else if tag == PKT_DATA && p.admitted && p.crypto_confirmed {
                        if let Some(payload) = p.open_or_plain(PKT_DATA, &buf[4..n]) {
                            if let Some(hub) = payload.strip_prefix(HUB_FRAME_MAGIC) {
                                if p.can_share_room() && hub.len() <= MAX_HUB_FRAME_PAYLOAD {
                                    let _ = tx.send(P2pEvent::HubPayload {
                                        peer: from,
                                        payload: hub.to_vec(),
                                    });
                                }
                            } else if p.admitted {
                                if is_host {
                                    if let Some(ls) = &p.host_loopback_sock {
                                        let _ = ls.send_to(&payload, host_stardew_addr);
                                    }
                                } else if let (Some(gs), Some(client)) = (&guest_local_sock, guest_game_client) {
                                    let _ = gs.send_to(&payload, client);
                                }
                            }
                        }
                    }
                }
            }
        }

        // 5. Forward local Stardew Valley UDP traffic into encrypted peer tunnels
        if is_host {
            for (&addr, p) in peers.iter_mut() {
                if !p.admitted {
                    continue;
                }
                let mut outgoing = Vec::new();
                if let Some(ls) = &p.host_loopback_sock {
                    while let Ok((n, _)) = ls.recv_from(&mut local_buf) {
                        outgoing.push(local_buf[..n].to_vec());
                    }
                }
                for payload in outgoing {
                    let pkt = p.seal_or_plain(PKT_DATA, &payload);
                    let _ = sock.send_to(&pkt, addr);
                }
            }
        } else if let Some(gs) = &guest_local_sock {
            if let Some((&host_addr, p)) = peers.iter_mut().next() {
                if p.admitted {
                    while let Ok((n, from_local)) = gs.recv_from(&mut local_buf) {
                        guest_game_client = Some(from_local);
                        let pkt = p.seal_or_plain(PKT_DATA, &local_buf[..n]);
                        let _ = sock.send_to(&pkt, host_addr);
                    }
                }
            }
        }
    }

    for peer in peers.values_mut() {
        send_session_departure(&sock, "对方已离开联机房间", peer);
    }
    Ok(())
}

/// Minimal RFC 5389 STUN Binding Request to discover external mapped IP:Port.
fn stun_binding_query(sock: &UdpSocket, server: &str) -> Result<SocketAddr, String> {
    let addr = server
        .to_socket_addrs()
        .map_err(|e| format!("解析 STUN 服务器失败: {e}"))?
        .find(|a| a.is_ipv4())
        .ok_or_else(|| "未解析到 IPv4 STUN 地址".to_string())?;

    let mut req = [0u8; 20];
    req[0..2].copy_from_slice(&0x0001u16.to_be_bytes());
    req[2..4].copy_from_slice(&0u16.to_be_bytes());
    req[4..8].copy_from_slice(&MAGIC_COOKIE.to_be_bytes());
    let tx_id: [u8; 12] = [0x4A, 0x42, 0x4F, 0x58, 1, 2, 3, 4, 5, 6, 7, 8];
    req[8..20].copy_from_slice(&tx_id);

    let prev_timeout = sock.read_timeout().ok().flatten();
    let _ = sock.set_read_timeout(Some(Duration::from_secs(2)));

    let mut resp = [0u8; 512];
    let mut mapped = None;
    for _ in 0..2 {
        let _ = sock.send_to(&req, addr);
        if let Ok((n, _)) = sock.recv_from(&mut resp) {
            if let Some(found) = parse_stun_response(&resp[..n]) {
                mapped = Some(found);
                break;
            }
        }
    }

    let _ = sock.set_read_timeout(prev_timeout);
    mapped.ok_or_else(|| format!("STUN 服务器 {server} 未返回有效公网地址"))
}

fn parse_stun_response(buf: &[u8]) -> Option<SocketAddr> {
    if buf.len() < 20 || buf[0..2] != [0x01, 0x01] {
        return None;
    }
    let mut pos = 20usize;
    while pos + 4 <= buf.len() {
        let attr_type = u16::from_be_bytes([buf[pos], buf[pos + 1]]);
        let attr_len = u16::from_be_bytes([buf[pos + 2], buf[pos + 3]]) as usize;
        pos += 4;
        if pos + attr_len > buf.len() {
            break;
        }
        let val = &buf[pos..pos + attr_len];
        if (attr_type == 0x0020 || attr_type == 0x0001) && val.len() >= 8 && val[1] == 0x01 {
            let raw_port = u16::from_be_bytes([val[2], val[3]]);
            let raw_ip = u32::from_be_bytes([val[4], val[5], val[6], val[7]]);
            let (port, ip_u32) = if attr_type == 0x0020 {
                (raw_port ^ ((MAGIC_COOKIE >> 16) as u16), raw_ip ^ MAGIC_COOKIE)
            } else {
                (raw_port, raw_ip)
            };
            let ip = IpAddr::V4(Ipv4Addr::from(ip_u32));
            return Some(SocketAddr::new(ip, port));
        }
        pos += (attr_len + 3) & !3;
    }
    None
}

/// Packs a Mod directory into an in-memory ZIP archive for direct encrypted P2P UDP transfer.
pub fn zip_mod_folder_to_bytes(mod_dir: &Path) -> Result<Vec<u8>, String> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let root_name = mod_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Mod".to_string());
        zip_dir_recursive(&mut zw, mod_dir, &root_name, opts)?;
        zw.finish().map_err(|e| format!("打包 Mod 失败: {e}"))?;
    }
    Ok(buf.into_inner())
}

fn zip_dir_recursive<W: Write + std::io::Seek>(
    zw: &mut zip::ZipWriter<W>,
    dir: &Path,
    prefix: &str,
    opts: zip::write::SimpleFileOptions,
) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("读取 Mod 目录失败: {e}"))?;
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == ".DS_Store" || name == "__MACOSX" {
            continue;
        }
        let rel = format!("{prefix}/{name}");
        if p.is_dir() {
            zip_dir_recursive(zw, &p, &rel, opts)?;
        } else if p.is_file() {
            zw.start_file(&rel, opts).map_err(|e| format!("{e}"))?;
            let mut f = fs::File::open(&p).map_err(|e| format!("{e}"))?;
            std::io::copy(&mut f, zw).map_err(|e| format!("{e}"))?;
        }
    }
    Ok(())
}

/// Whether a received Mod-manifest chunk may be stored: index inside the
/// declared total, total and chunk size within limits.
fn mod_list_chunk_admissible(idx: u16, total: u16, data_len: usize) -> bool {
    total <= MAX_MOD_LIST_CHUNKS && idx < total && data_len <= MOD_LIST_CHUNK_SIZE
}

/// Whether a received Mod file chunk may be stored. A chunk is accepted only while
/// a sync request we sent is still open, for at most as many files as we asked for,
/// within the size limit, and with a bounded number of files in flight.
#[allow(clippy::too_many_arguments)]
fn file_chunk_admissible(
    pull_files_left: u32,
    pull_deadline: Option<Instant>,
    now: Instant,
    in_flight: usize,
    known_total: Option<u32>,
    idx: u32,
    total: u32,
    data_len: usize,
) -> bool {
    let open = pull_files_left > 0 && pull_deadline.is_some_and(|d| now < d);
    if !open || total == 0 || total > MAX_RECV_FILE_CHUNKS || idx >= total || data_len > CHUNK_SIZE {
        return false;
    }
    match known_total {
        Some(t) => t == total,
        None => in_flight < MAX_CONCURRENT_RECV_FILES && in_flight < pull_files_left as usize,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn file_chunks_need_an_open_request() {
        let now = Instant::now();
        let open = Some(now + Duration::from_secs(60));
        let expired = Some(now - Duration::from_secs(1));
        // Nothing requested: refuse, even a well-formed chunk.
        assert!(!super::file_chunk_admissible(0, None, now, 0, None, 0, 4, 1024));
        assert!(!super::file_chunk_admissible(0, open, now, 0, None, 0, 4, 1024));
        // Request lapsed.
        assert!(!super::file_chunk_admissible(2, expired, now, 0, None, 0, 4, 1024));
        // Open request accepts.
        assert!(super::file_chunk_admissible(2, open, now, 0, None, 0, 4, 1024));
    }

    #[test]
    fn mod_list_chunks_are_bounded() {
        assert!(super::mod_list_chunk_admissible(0, 3, super::MOD_LIST_CHUNK_SIZE));
        assert!(!super::mod_list_chunk_admissible(3, 3, 10));
        assert!(!super::mod_list_chunk_admissible(0, super::MAX_MOD_LIST_CHUNKS + 1, 10));
        assert!(!super::mod_list_chunk_admissible(0, 3, super::MOD_LIST_CHUNK_SIZE + 1));
    }

    #[test]
    fn file_chunks_are_bounded() {
        let now = Instant::now();
        let open = Some(now + Duration::from_secs(60));
        // Oversized file, bad index, oversized chunk.
        assert!(!super::file_chunk_admissible(2, open, now, 0, None, 0, super::MAX_RECV_FILE_CHUNKS + 1, 10));
        assert!(!super::file_chunk_admissible(2, open, now, 0, None, 4, 4, 10));
        assert!(!super::file_chunk_admissible(2, open, now, 0, None, 0, 4, super::CHUNK_SIZE + 1));
        // No more new files than asked for, nor than the in-flight cap.
        assert!(!super::file_chunk_admissible(1, open, now, 1, None, 0, 4, 10));
        assert!(!super::file_chunk_admissible(9, open, now, super::MAX_CONCURRENT_RECV_FILES, None, 0, 4, 10));
        // A file already in flight keeps going, but its size can't change.
        assert!(super::file_chunk_admissible(1, open, now, 1, Some(4), 3, 4, 10));
        assert!(!super::file_chunk_admissible(1, open, now, 1, Some(4), 3, 5, 10));
    }

    use super::*;

    #[test]
    fn encodes_and_decodes_all_transport_codes() {
        let addr: SocketAddr = "100.64.12.34:54321".parse().unwrap();
        for mode in [
            CoopTransportMode::Lan,
            CoopTransportMode::StunP2p,
            CoopTransportMode::Tailscale,
        ] {
            let code = encode_peer_code_for(mode, addr);
            assert!(code.starts_with(mode.code_prefix()));
            assert_eq!(decode_peer_code(&code), Some(addr));
        }
        assert_eq!(decode_peer_code("192.168.1.5:24642"), Some("192.168.1.5:24642".parse().unwrap()));
    }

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
    fn mod_diff_detects_content_hash_mismatch() {
        let a = vec![PeerModSummary {
            unique_id: "Pathoschild.LookupAnything".into(),
            name: "Lookup Anything".into(),
            version: "1.44.0".into(),
            nexus_id: Some(541),
            content_hash: "aaaa11112222".into(),
        }];
        let b = vec![PeerModSummary {
            unique_id: "Pathoschild.LookupAnything".into(),
            name: "Lookup Anything".into(),
            version: "1.44.0".into(),
            nexus_id: Some(541),
            content_hash: "bbbb33334444".into(),
        }];
        let diff = compute_mod_diff(&a, &b);
        assert!(!diff.is_identical());
        assert_eq!(diff.content_mismatch.len(), 1);
    }

    #[test]
    fn resolves_invite_targets_for_ip_port_and_peer_code() {
        assert_eq!(
            resolve_invite_target("100.64.0.9"),
            Some("100.64.0.9:24650".parse().unwrap())
        );
        assert_eq!(
            resolve_invite_target("192.168.1.20:25000"),
            Some("192.168.1.20:25000".parse().unwrap())
        );
        let code = encode_peer_code_for(
            CoopTransportMode::Tailscale,
            "100.64.5.8:54321".parse().unwrap(),
        );
        assert_eq!(
            resolve_invite_target(&code),
            Some("100.64.5.8:24650".parse().unwrap())
        );
    }

    #[test]
    fn invite_service_exchanges_ping_pong_and_invite_on_loopback() {
        let mut a = CoopInviteService::bind_on(0, "peer-a".into(), "Alice".into());
        let mut b = CoopInviteService::bind_on(0, "peer-b".into(), "Bob".into());
        b.update_local_status("Bob".into(), true, "星露农场".into(), "StarFarm_123".into());

        let b_target = format!("127.0.0.1:{}", b.bound_port());
        a.ping_endpoint(&b_target).expect("ping should send");

        std::thread::sleep(Duration::from_millis(20));
        let b_events = b.poll();
        assert!(b_events.iter().any(|e| matches!(e, CoopInviteEvent::PeerOnline { info, .. } if info.peer_id == "peer-a")));

        std::thread::sleep(Duration::from_millis(20));
        let a_events = a.poll();
        assert!(a_events.iter().any(|e| matches!(e, CoopInviteEvent::PeerOnline { info, .. } if info.peer_id == "peer-b" && info.room_active)));

        let invite = CoopInvitePacket {
            kind: CoopInvitePacketKind::Invite,
            request_id: "req-1".into(),
            from_peer_id: "peer-a".into(),
            from_peer_name: "Alice".into(),
            from_endpoint: format!("127.0.0.1:{}", a.bound_port()),
            room_name: "欢乐农场".into(),
            save_name: "HappyFarm_1".into(),
            transport_mode: "tailscale".into(),
            join_token: "JBOXTS:abc".into(),
            mod_pack_hash: "deadbeef".into(),
            message: "来联机！".into(),
            sent_at_ms: 123456,
        };
        a.send_invite_packet(&b_target, &invite).expect("invite should send");
        std::thread::sleep(Duration::from_millis(20));
        let b_inv_events = b.poll();
        assert!(b_inv_events.iter().any(|e| matches!(
            e,
            CoopInviteEvent::InviteReceived { packet, .. } if packet.request_id == "req-1" && packet.room_name == "欢乐农场"
        )));
    }
}


#[cfg(test)]
mod lan_route_tests {
    use super::*;

    #[test]
    fn lan_routes_cover_primary_wifi_and_a_separate_virtual_subnet() {
        let wifi = Ipv4Addr::new(192, 168, 1, 18);
        let vm = Ipv4Addr::new(10, 211, 55, 2);
        let mask = Ipv4Addr::new(255, 255, 255, 0);
        assert_eq!(lan_broadcast_address(wifi, mask), Some(Ipv4Addr::new(192, 168, 1, 255)));
        assert_eq!(lan_broadcast_address(vm, mask), Some(Ipv4Addr::new(10, 211, 55, 255)));
        assert_eq!(ipv4_with_omitted_zero_suffix(&[255, 255, 255]), mask);
        assert_eq!(ipv4_with_omitted_zero_suffix(&[255, 255]), Ipv4Addr::new(255, 255, 0, 0));
        assert_eq!(lan_broadcast_address(vm, Ipv4Addr::new(255, 255, 255, 128)), Some(Ipv4Addr::new(10, 211, 55, 127)));
        for mask in [Ipv4Addr::UNSPECIFIED, Ipv4Addr::BROADCAST, Ipv4Addr::new(255, 0, 255, 0)] {
            assert_eq!(lan_broadcast_address(vm, mask), None);
        }
        let main = SocketAddr::from((wifi, 49329));
        let choices = lan_peer_code_alternatives(main, [IpAddr::V4(wifi), IpAddr::V4(vm), IpAddr::V4(vm)]);
        assert_eq!(choices.len(), 1);
        assert_eq!(choices[0].0, vm);
        assert!(choices[0].1.starts_with("JBOXLAN:"));
        assert_eq!(decode_peer_code(&choices[0].1), Some(SocketAddr::from((vm, 49329))));
    }

    #[test]
    fn lan_beacon_uses_reachable_source_address_with_original_room_port() {
        let mut advertised = LanRoomBeacon {
            room_name: "Synthetic Mac/Wi-Fi".into(),
            host_name: "Host".into(),
            host_addr: "192.168.1.18:49329".parse().unwrap(),
            app_version: "4.3.5".into(),
            proto_version: COOP_PROTO_VERSION,
            session_mode: CoopSessionMode::Duo,
            player_count: 1,
            max_players: 2,
            mod_count: 0,
        };
        let source: SocketAddr = "10.211.55.2:50200".parse().unwrap();
        let packet = |beacon: &LanRoomBeacon| {
            let mut packet = PKT_LAN_BEACON.to_vec();
            packet.extend(serde_json::to_vec(beacon).unwrap());
            packet
        };
        let visible_room = decode_lan_room_beacon(&packet(&advertised), source).unwrap();
        assert_eq!(visible_room.host_addr, "10.211.55.2:49329".parse().unwrap());
        assert_eq!(visible_room.room_name, advertised.room_name);
        advertised.host_addr.set_port(0);
        assert!(decode_lan_room_beacon(&packet(&advertised), source).is_none());
        assert!(decode_lan_room_beacon(b"not a beacon", source).is_none());
    }
}

#[cfg(test)]
mod room_payload_tests {
    use super::*;

    #[test]
    fn admitted_companions_exchange_hub_updates_through_the_real_loopback_worker() {
        exercise_room(false);
    }

    #[test]
    fn host_review_blocks_room_access_until_explicit_approval() {
        exercise_room(true);
    }

    fn exercise_room(require_host_approval: bool) {
        struct Stop(P2pTunnelHandle);
        impl Drop for Stop {
            fn drop(&mut self) { self.0.stop(); }
        }

        fn connect_worker(role: P2pRole, require_host_approval: bool) -> Stop {
            Stop(start_coop_session(CoopStartConfig {
                role,
                // This avoids LAN broadcast and public STUN. Use only a
                // loopback alias, exercising the real socket and cipher worker.
                transport: CoopTransportMode::Tailscale,
                session_mode: CoopSessionMode::Duo,
                display_name: format!("{role:?}"),
                room_name: "Synthetic room".into(),
                smapi_version: "4.3.0".into(),
                game_version: "1.6".into(),
                tailscale_ip: Some(Ipv4Addr::LOCALHOST),
                embedded: None,
                encrypt_traffic: true,
                require_host_approval,
                local_mods: Vec::new(),
            }))
        }

        fn event<T>(handle: &P2pTunnelHandle, find: impl Fn(P2pEvent) -> Option<T>) -> T {
            let deadline = Instant::now() + Duration::from_secs(4);
            loop {
                let evt = handle.rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .expect("timed out waiting for loopback co-op event");
                if let P2pEvent::Failed(err) = &evt { panic!("loopback worker failed: {err}"); }
                if let Some(result) = find(evt) { return result; }
            }
        }

        let host = connect_worker(P2pRole::Host, require_host_approval);
        let guest = connect_worker(P2pRole::Guest, false);
        let host_addr = event(&host.0, |e| match e {
            P2pEvent::EndpointReady { bind_addr, .. } => Some(bind_addr),
            _ => None,
        });
        let guest_addr = event(&guest.0, |e| match e {
            P2pEvent::EndpointReady { bind_addr, .. } => Some(bind_addr),
            _ => None,
        });

        guest.0.add_peer(host_addr);
        if require_host_approval {
            event(&host.0, |e| match e {
                P2pEvent::PeerUpdated(peer) if peer.peer_addr == guest_addr
                    && peer.remote_mods.is_some() && peer.crypto_check.status == CheckStatus::Pass => {
                    assert!(!peer.admitted && !peer.can_share_room());
                    Some(())
                }
                _ => None,
            });
            host.0.approve_peer(guest_addr);
        }
        for (handle, addr) in [(&host.0, guest_addr), (&guest.0, host_addr)] {
            event(handle, |e| match e {
                P2pEvent::PeerUpdated(peer) if peer.peer_addr == addr && peer.can_share_room() => Some(()),
                _ => None,
            });
        }

        let msg = crate::coop_hub::CoopHubMessage::ShoppingCheckSync {
            item_key: "Tulip seeds".into(), checked: true, by: "Guest".into(), updated_at_ms: 123,
        };
        guest.0.send_hub_payload(host_addr, msg.encode().unwrap());
        let (sender, payload) = event(&host.0, |e| match e {
            P2pEvent::HubPayload { peer, payload } => Some((peer, payload)),
            _ => None,
        });
        assert_eq!(sender, guest_addr);
        assert_eq!(crate::coop_hub::CoopHubMessage::decode(&payload).unwrap(), msg);
        host.0.stop();
        event(&guest.0, |e| match e {
            P2pEvent::PeerDisconnected { peer, .. } if peer == host_addr => Some(()),
            _ => None,
        });
    }
}
