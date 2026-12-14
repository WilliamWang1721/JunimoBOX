use crate::coop_crypto::{
    hex_encode, sha256, CoopKeypair, CoopSessionCipher, FriendPairKey, CIPHER_SUITE_NAME,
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

pub(crate) mod candidates;
pub(crate) mod preflight;
pub(crate) mod save_transfer;
mod stun;

pub const COOP_PROTO_VERSION: u16 = 2;
pub const LAN_DISCOVERY_PORT: u16 = 24648;
pub const COOP_INVITE_PORT: u16 = 24650;
/// Magic prefix for Co-op Hub 2.0 control-plane frames multiplexed inside the encrypted AEAD tunnel.
pub const HUB_FRAME_MAGIC: &[u8; 8] = b"JBOXHUB1";
const MAX_HUB_FRAME_PAYLOAD: usize = 60_000;
const PKT_INVITE_PING: &[u8; 8] = b"JBOXPING";
const PKT_INVITE_PONG: &[u8; 8] = b"JBOXPONG";
const PKT_INVITE_MSG: &[u8; 8] = b"JBOXINV1";
const PKT_FRIEND_SIGNAL: &[u8; 8] = b"JBOXFRD1";
const MAX_INVITE_DATAGRAMS_PER_POLL: usize = 64;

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
// Stay separate from the legacy manually approved Mod transfer.
const PKT_AUTO_REQ: &[u8; 4] = b"JBXR";
const PKT_AUTO_CHUNK: &[u8; 4] = b"JBXC";
const PKT_AUTO_ACK: &[u8; 4] = b"JBXA";
const PKT_AUTO_FAIL: &[u8; 4] = b"JBXF";
const PKT_AUTO_CANCEL: &[u8; 4] = b"JBXQ";
const PKT_AUTO_PROGRESS: &[u8; 4] = b"JBXP";
const AUTO_TRANSFER_TTL: Duration = Duration::from_secs(600);
const AUTO_IDLE_TTL: Duration = Duration::from_secs(120);
const AUTO_REQUEST_RETRY: Duration = Duration::from_secs(1);
// Two spaced repeats before the next normal request retry. A stalled worker
// may send late, but never burst or keep a cancellation alive indefinitely.
const AUTO_CANCEL_RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(150), Duration::from_millis(350)];
const AUTO_CANCEL_RETRY_WINDOW: Duration = Duration::from_secs(2);
const AUTO_CANCEL_RETRY_CAP: usize = 8;
const AUTO_RECENT_TTL: Duration = Duration::from_secs(45);
const AUTO_CHUNK_HEADER: usize = 16;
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
    pub(crate) mod_trust_code: String,
    /// Local generation assigned once when installing a new session cipher.
    pub(crate) cipher_epoch: u64,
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
    #[serde(default)]
    visible: bool,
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
    pub advertise_lan_room: bool,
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
    FriendPaired {
        peer: SocketAddr,
        display_name: String,
        transport: CoopTransportMode,
        key: FriendPairKey,
    },
    PeerUpdated(Box<PeerHandshakeSnapshot>),
    PeerDisconnected {
        peer: SocketAddr,
        reason: String,
    },
    /// Emitted only by the local peer watchdog, never from a remote BYE.
    PeerTimedOut {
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
    AutoModOffers { peer: SocketAddr, offers: Vec<AutoModOffer> },
    AutoModOfferPreparationFailed(String),
    AutoModRequested(AutoPackRequest),
    AutoModReceived { peer: SocketAddr, offer: AutoModOffer, zip_bytes: Vec<u8> },
    /// Transport delivery only; the guest still verifies and installs separately.
    AutoModDelivered { peer: SocketAddr, offer: AutoModOffer },
    AutoModFailed { peer: SocketAddr, offer: AutoModOffer },
    /// Peer self-report for UI only; never authorizes a transfer or admission.
    AutoModProgress { peer: SocketAddr, percent: u8 },
    HubPayload {
        peer: SocketAddr,
        payload: Vec<u8>,
    },
    Failed(String),
}

pub enum P2pCommand {
    #[cfg(test)]
    DropNextHubFrame(mpsc::Sender<Vec<u8>>),
    #[cfg(test)]
    DeliverHubFrame(SocketAddr, Vec<u8>),
    AddPeer(SocketAddr),
    JoinDirect(candidates::DirectInvite),
    ApprovePeer(SocketAddr),
    KickPeer(SocketAddr, String),
    RequestModSync(SocketAddr, Vec<String>),
    ApproveModSync(SocketAddr, Vec<(String, PathBuf)>),
    RejectModSync(SocketAddr),
    RequestAutoMod(SocketAddr, AutoModOffer),
    FinishAutoMod(AutoPackRequest, Option<Vec<u8>>),
    CancelAutoMod(SocketAddr, AutoModOffer),
    ReportAutoModProgress(SocketAddr, u8),
    SendHubPayload {
        peer: SocketAddr,
        payload: Vec<u8>,
        launch_scope: Option<(u64, Instant)>,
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

/// Exact, transferable fingerprint of one manifest; not the legacy Mod diff
/// digest or a ZIP file hash. The app verifies the archive separately.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AutoModOffer {
    pub unique_id: String,
    pub version: String,
    pub sha256: String,
}

/// Local-only pack job identity, never serialized. Only the socket worker
/// owns the lease, so queued results cannot keep a cancelled request alive.
#[derive(Debug, Clone)]
pub struct AutoPackRequest {
    pub peer: SocketAddr,
    pub offer: AutoModOffer,
    ticket: u64,
    cipher_epoch: u64,
    lease: std::sync::Weak<()>,
}

impl AutoPackRequest {
    pub(crate) fn pending(&self) -> bool {
        self.lease.strong_count() != 0
    }

    pub(crate) fn admitted_by(&self, peer: &PeerHandshakeSnapshot) -> bool {
        self.pending() && self.peer == peer.peer_addr && self.cipher_epoch != 0
            && self.cipher_epoch == peer.cipher_epoch && peer.can_share_room()
            && peer.rejected_reason.is_none()
            && matches!(peer.version_check.status, CheckStatus::Pass | CheckStatus::Warn)
    }
}

impl AutoModOffer {
    fn is_valid(&self) -> bool {
        !self.unique_id.is_empty() && self.unique_id.len() <= 160
            && self.unique_id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
            && !self.version.is_empty() && self.version.len() <= 64
            && self.version.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-' | b'_'))
            && self.sha256.len() == 64
            && self.sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct WireModSummary {
    #[serde(flatten)]
    summary: PeerModSummary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transfer_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    transfer_version: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    auto_sync: bool,
}

impl WireModSummary {
    fn offer(&self) -> Option<AutoModOffer> {
        let offer = AutoModOffer {
            unique_id: self.summary.unique_id.to_ascii_lowercase(),
            version: self.transfer_version.clone().unwrap_or_else(|| self.summary.version.clone()),
            sha256: self.transfer_hash.clone()?,
        };
        offer.is_valid().then_some(offer)
    }
}

fn pin_local_auto_offers(
    mods: &[PeerModSummary],
    offers: Vec<AutoModOffer>,
) -> Vec<AutoModOffer> {
    use std::collections::HashSet;
    let mut seen = HashSet::new();
    let mut ambiguous = HashSet::new();
    for offer in &offers {
        let id = offer.unique_id.to_ascii_lowercase();
        if !seen.insert(id.clone()) { ambiguous.insert(id); }
    }
    let mut mod_counts = HashMap::new();
    for m in mods { *mod_counts.entry(m.unique_id.to_ascii_lowercase()).or_insert(0usize) += 1; }
    offers.into_iter().filter_map(|mut offer| {
        let id = offer.unique_id.to_ascii_lowercase();
        let valid = offer.is_valid() && !ambiguous.contains(&id) && mod_counts.get(&id) == Some(&1)
            && mods.iter().any(|m| m.unique_id.eq_ignore_ascii_case(&id)
                && crate::updates::compare_mod_versions(&m.version, &offer.version) == Some(std::cmp::Ordering::Equal));
        offer.unique_id = id;
        valid.then_some(offer)
    }).collect()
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    // A legacy-compatible hint; it never authorizes a transfer. The exact
    // offers and all requests still pass over the encrypted channel.
    #[serde(default, skip_serializing_if = "is_false")]
    auto_mod_sync: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    auto_sync_capable: bool,
}

fn is_false(value: &bool) -> bool { !*value }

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
    saves: save_transfer::Client,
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

    pub(crate) fn join_direct(&self, invite: candidates::DirectInvite) {
        let _ = self.cmd_tx.send(P2pCommand::JoinDirect(invite));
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

    /// Queue one exact archive request; the worker also checks admission,
    /// encryption, and the immutable manifest before sending it.
    pub fn request_auto_mod(&self, peer: SocketAddr, offer: AutoModOffer) -> bool {
        offer.is_valid() && self.cmd_tx.send(P2pCommand::RequestAutoMod(peer, offer)).is_ok()
    }

    /// Bind both success and failure to the request that started this job.
    pub fn send_auto_mod(&self, request: AutoPackRequest, zip_bytes: Vec<u8>) -> bool {
        if !valid_auto_archive_size(zip_bytes.len()) {
            let _ = self.reject_auto_mod(request);
            return false;
        }
        request.pending() && self.cmd_tx.send(P2pCommand::FinishAutoMod(request, Some(zip_bytes))).is_ok()
    }

    pub fn reject_auto_mod(&self, request: AutoPackRequest) -> bool {
        request.pending() && self.cmd_tx.send(P2pCommand::FinishAutoMod(request, None)).is_ok()
    }

    /// Cancel only this peer's matching pending request. Accepted commands
    /// discard the local partial archive before notifying the authenticated host.
    pub fn cancel_auto_mod(&self, peer: SocketAddr, offer: &AutoModOffer) -> bool {
        offer.is_valid() && self.cmd_tx.send(P2pCommand::CancelAutoMod(peer, offer.clone())).is_ok()
    }

    pub fn send_auto_sync_progress(&self, peer: SocketAddr, percent: u8) -> bool {
        percent <= 100 && self.cmd_tx.send(P2pCommand::ReportAutoModProgress(peer, percent)).is_ok()
    }

    pub fn send_hub_payload(&self, peer: SocketAddr, payload: Vec<u8>) {
        let _ = self.cmd_tx.send(P2pCommand::SendHubPayload { peer, payload, launch_scope: None });
    }

    pub(crate) fn send_launch_frame(&self, frame: crate::coop_hub::LaunchFrame) {
        if let Ok(payload) = frame.message.encode() {
            let _ = self.cmd_tx.send(P2pCommand::SendHubPayload {
                peer: frame.peer, payload, launch_scope: Some((frame.cipher_epoch, frame.until)),
            });
        }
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
    routed_ipv4(&sock).ok().flatten()
}

fn routed_ipv4(sock: &UdpSocket) -> Result<Option<Ipv4Addr>, ()> {
    use std::io::ErrorKind;
    let mut unknown = false;
    for probe in ["223.5.5.5:80", "8.8.8.8:80", "1.1.1.1:80"] {
        match sock.connect(probe) {
            Ok(()) => match sock.local_addr() {
                Ok(SocketAddr::V4(v4)) if !v4.ip().is_loopback() && !v4.ip().is_unspecified() => {
                    return Ok(Some(*v4.ip()));
                }
                _ => unknown = true,
            },
            Err(e) if matches!(e.kind(), ErrorKind::NetworkUnreachable | ErrorKind::NetworkDown) => {}
            Err(_) => unknown = true,
        }
    }
    if unknown { Err(()) } else { Ok(None) }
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

fn lan_beacon_routes(share_addr: SocketAddr, interfaces: &[(Ipv4Addr, Ipv4Addr)]) -> Vec<LanBeaconRoute> {
    fn ready(ip: Ipv4Addr, broadcast: Ipv4Addr, advertised_ip: IpAddr) -> Option<LanBeaconRoute> {
        let socket = UdpSocket::bind((ip, 0)).ok()?;
        socket.set_broadcast(true).ok()?;
        socket.set_ttl(1).ok()?;
        socket.set_nonblocking(true).ok()?;
        Some(LanBeaconRoute {
            socket,
            advertised_ip,
            destination: SocketAddr::from((broadcast, LAN_DISCOVERY_PORT)),
        })
    }
    let mut routes = interfaces.iter().copied()
        .filter(|(ip, _)| local_discovery_ip(*ip))
        .filter_map(|(ip, broadcast)| ready(ip, broadcast, IpAddr::V4(ip)))
        .collect::<Vec<_>>();
    // Preserve discovery on targets without interface enumeration, and on a
    // system where every directed broadcast socket is temporarily unavailable.
    if routes.is_empty() {
        if let IpAddr::V4(ip) = share_addr.ip() {
            if local_discovery_ip(ip) {
                if let Some(route) = ready(ip, Ipv4Addr::BROADCAST, IpAddr::V4(ip)) {
                    routes.push(route);
                }
            }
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

fn local_discovery_ip(ip: Ipv4Addr) -> bool {
    // Never advertise or accept rooms via public, Tailscale (CGNAT), or loopback IPs.
    ip.is_private() || ip.is_link_local()
}

const LAN_ROOM_BEACON_MAX_BYTES: usize = 1024;
const LAN_ROOMS_MAX: usize = 24;
const LAN_READS_PER_POLL: usize = 32;
const LAN_SEARCH_DURATION: Duration = Duration::from_secs(15);
const LAN_ROOM_TTL: Duration = Duration::from_secs(6);

fn fit_lan_room_label(text: &str, max_chars: usize) -> String {
    text.chars().filter(|c| !c.is_control() && !matches!(c,
        '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )).take(max_chars).collect::<String>().trim().to_owned()
}

fn decode_lan_room_beacon(packet: &[u8], from: SocketAddr) -> Option<LanRoomBeacon> {
    if packet.len() > LAN_ROOM_BEACON_MAX_BYTES {
        return None;
    }
    let from_ip = match from {
        SocketAddr::V4(a) if local_discovery_ip(*a.ip()) => *a.ip(),
        _ => return None,
    };
    let mut beacon: LanRoomBeacon = serde_json::from_slice(packet.strip_prefix(PKT_LAN_BEACON)?).ok()?;
    if !beacon.visible || !beacon.host_addr.is_ipv4() || beacon.host_addr.port() == 0
        || beacon.proto_version != COOP_PROTO_VERSION
        || beacon.player_count == 0 || beacon.player_count > beacon.max_players
        || beacon.max_players < 2 || beacon.max_players > 8
        || beacon.max_players != 1 + beacon.session_mode.max_guests()
    {
        return None;
    }
    beacon.room_name = fit_lan_room_label(&beacon.room_name, 48);
    beacon.host_name = fit_lan_room_label(&beacon.host_name, 32);
    if beacon.room_name.is_empty() || beacon.host_name.is_empty() {
        return None;
    }
    // Use the private packet source rather than any address in an untrusted beacon.
    // This is an unverified suggestion only; the normal room handshake still applies.
    beacon.host_addr.set_ip(IpAddr::V4(from_ip));
    Some(beacon)
}

/// Timed passive search for opt-in LAN hosts. Never sends probes nor opens on page load.
pub struct LanRoomScanner {
    sock: Option<UdpSocket>,
    deadline: Option<Instant>,
    rooms: HashMap<SocketAddr, (LanRoomBeacon, Instant)>,
}

impl LanRoomScanner {
    pub fn new() -> Self {
        Self { sock: None, deadline: None, rooms: HashMap::new() }
    }

    pub fn start(&mut self) -> std::io::Result<()> {
        self.stop();
        let socket = UdpSocket::bind(("0.0.0.0", LAN_DISCOVERY_PORT))?;
        socket.set_nonblocking(true)?;
        self.sock = Some(socket);
        self.deadline = Some(Instant::now() + LAN_SEARCH_DURATION);
        Ok(())
    }

    pub fn stop(&mut self) {
        self.sock = None;
        self.deadline = None;
        self.rooms.clear();
    }

    pub fn is_searching(&self) -> bool {
        self.sock.is_some()
    }

    fn remember(&mut self, beacon: LanRoomBeacon, now: Instant) {
        if self.rooms.len() < LAN_ROOMS_MAX || self.rooms.contains_key(&beacon.host_addr) {
            self.rooms.insert(beacon.host_addr, (beacon, now));
        }
    }

    pub fn poll(&mut self) -> bool {
        let now = Instant::now();
        self.rooms.retain(|_, (_, ts)| now.saturating_duration_since(*ts) < LAN_ROOM_TTL);
        if self.deadline.is_some_and(|deadline| now >= deadline) {
            self.sock = None;
            self.deadline = None;
        }
        let mut buf = [0u8; LAN_ROOM_BEACON_MAX_BYTES + 1];
        for _ in 0..LAN_READS_PER_POLL {
            let Some(s) = &self.sock else { break; };
            match s.recv_from(&mut buf) {
                Ok((n, from)) => {
                    if let Some(beacon) = decode_lan_room_beacon(&buf[..n], from) {
                        self.remember(beacon, now);
                    }
                }
                // Windows can report WSAEMSGSIZE instead of truncated UDP;
                // treat it as a dropped oversized beacon, not a failed search.
                Err(error) if error.raw_os_error() == Some(10040) => continue,
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
                Err(_) => {
                    self.sock = None;
                    self.deadline = None;
                    break;
                }
            }
        }
        self.is_searching() || !self.rooms.is_empty()
    }

    pub fn active_rooms(&self) -> Vec<LanRoomBeacon> {
        let mut list: Vec<_> = self.rooms.values().map(|(b, _)| b.clone()).collect();
        list.sort_by(|a, b| a.room_name.cmp(&b.room_name)
            .then_with(|| a.host_name.cmp(&b.host_name))
            .then_with(|| a.host_addr.cmp(&b.host_addr)));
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum FriendSignal {
    Probe { lookup: [u8; 16], challenge: [u8; 32] },
    Proof { lookup: [u8; 16], challenge: [u8; 32], proof: [u8; 32] },
    Invite { lookup: [u8; 16], challenge: [u8; 32], nonce: [u8; 12], ciphertext: String },
}

#[derive(Debug, Clone)]
pub enum CoopInviteEvent {
    FriendSignal {
        from: SocketAddr,
        signal: FriendSignal,
    },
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
    // A versioned room code is never a DNS name or an unpinned invitation address.
    if trimmed.is_empty() || trimmed.starts_with(candidates::PREFIX) {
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

    /// Unicast to the single saved, explicitly selected friend endpoint.
    pub fn send_friend_signal(&self, addr: SocketAddr, signal: &FriendSignal) -> std::io::Result<()> {
        let socket = self.sock.as_ref().ok_or(std::io::ErrorKind::NotConnected)?;
        let data = serde_json::to_vec(signal)?;
        if data.len() > 7000 {
            return Err(std::io::ErrorKind::InvalidInput.into());
        }
        let mut packet = PKT_FRIEND_SIGNAL.to_vec();
        packet.extend_from_slice(&data);
        socket.send_to(&packet, addr).map(|_| ())
    }

    /// Drains a bounded batch of incoming packets without blocking.
    pub fn poll(&mut self) -> Vec<CoopInviteEvent> {
        self.poll_invites(true)
    }

    pub fn poll_invites(&mut self, allow_legacy_presence: bool) -> Vec<CoopInviteEvent> {
        let mut events = Vec::new();
        let mut replies_to_send: Vec<SocketAddr> = Vec::new();
        let now_ms = p2p_now_ms();

        if let Some(sock) = &self.sock {
            let mut buf = [0u8; 8192];
            for _ in 0..MAX_INVITE_DATAGRAMS_PER_POLL {
                let Ok((n, from)) = sock.recv_from(&mut buf) else { break };
                if n <= 8 {
                    continue;
                }
                let magic = &buf[..8];
                let body = &buf[8..n];
                if magic == PKT_FRIEND_SIGNAL {
                    if let Ok(signal) = serde_json::from_slice::<FriendSignal>(body) {
                        events.push(CoopInviteEvent::FriendSignal { from, signal });
                    }
                } else if allow_legacy_presence && magic == PKT_INVITE_PING {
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
                } else if allow_legacy_presence && magic == PKT_INVITE_PONG {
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
                } else if allow_legacy_presence && magic == PKT_INVITE_MSG {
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
    start_coop_session_with_auto_sync_source(cfg, None)
}

/// `Some` explicitly enables host-authoritative offers for this room only.
pub fn start_coop_session_with_auto_sync(
    cfg: CoopStartConfig,
    host_offers: Option<Vec<AutoModOffer>>,
) -> P2pTunnelHandle {
    let source = host_offers.map(|offers| Box::new(move || Ok(offers)) as AutoSyncSource);
    start_coop_session_with_auto_sync_source(cfg, source)
}

pub type AutoSyncSource = Box<dyn FnOnce() -> Result<Vec<AutoModOffer>, String> + Send>;

/// Build exact fingerprint offers on the room worker, not the GUI thread.
pub fn start_coop_session_with_auto_sync_source(
    cfg: CoopStartConfig,
    source: Option<AutoSyncSource>,
) -> P2pTunnelHandle {
    start_coop_with_binder(cfg, source, bind_session)
}

type SessionBinder = fn(&CoopStartConfig, &mpsc::Sender<P2pEvent>, &AtomicBool) -> Result<BoundSession, String>;

fn start_coop_with_binder(
    cfg: CoopStartConfig,
    source: Option<AutoSyncSource>,
    bind: SessionBinder,
) -> P2pTunnelHandle {
    let (ev_tx, ev_rx) = mpsc::channel();
    let (saves, save_worker) = save_transfer::channel(cfg.role == P2pRole::Host);
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop_flag);
    let lan_code_alternatives = Arc::new(Mutex::new(Vec::new()));
    let lan_codes_shared = Arc::clone(&lan_code_alternatives);

    thread::spawn(move || {
        if let Err(err) = run_coop_worker(cfg, (ev_tx.clone(), cmd_rx), stop_clone, lan_codes_shared, source, save_worker, bind) {
            let _ = ev_tx.send(P2pEvent::Failed(err));
        }
    });

    P2pTunnelHandle {
        saves,
        stop_flag,
        rx: ev_rx,
        cmd_tx,
        lan_code_alternatives,
    }
}

type RecvFileBuffer = (String, u32, u32, Vec<Option<Vec<u8>>>);

const ADMISSION_RETRY_INTERVAL: Duration = Duration::from_millis(350);
// Keep the original five quick retries. A brief outage can swallow all
// six decisions, even though heartbeats resume. Space the last three out
// without renewing the deadline, changing sessions or repeating approval.
const ADMISSION_RETRY_WINDOW: Duration = Duration::from_secs(15);
const ADMISSION_RETRY_DELAYS: [Duration; 8] = [
    ADMISSION_RETRY_INTERVAL, ADMISSION_RETRY_INTERVAL, ADMISSION_RETRY_INTERVAL,
    ADMISSION_RETRY_INTERVAL, ADMISSION_RETRY_INTERVAL,
    Duration::from_millis(1500), Duration::from_secs(3), Duration::from_secs(6),
];

const SHOPPING_RETRY_DELAY: Duration = Duration::from_millis(80);
const SHOPPING_RETRY_CAP: usize = 8;

struct ShoppingRetry {
    peer: SocketAddr,
    queued: Instant,
    packet: Vec<u8>,
}

struct AdmissionRetry {
    peer: SocketAddr,
    payload: Vec<u8>,
    next_at: Instant,
    stop_at: Instant,
    attempt: usize,
}

struct PeerSession {
    addr: SocketAddr,
    started_at: Instant,
    last_punch: Instant,
    last_seen: Instant,
    transport_up: bool,
    rtt_ms: u64,

    // A proved route must use the invitation key in the subsequent session,
    // including when an ACK arrives before the remote HELLO.
    expected_host: Option<[u8; 32]>,
    // Handshake state
    hello_sent_at: Instant,
    remote_hello: Option<HandshakeHello>,
    cipher: Option<CoopSessionCipher>,
    save_epoch: u64,
    crypto_confirmed: bool,
    encrypt_active: bool,
    version_check: HandshakeCheckItem,
    crypto_check: HandshakeCheckItem,
    mods_check: HandshakeCheckItem,
    admitted: bool,
    rejected_reason: Option<String>,
    admission_retry: Option<AdmissionRetry>,
    shopping_retries: VecDeque<ShoppingRetry>,
    friend_pair_reported: bool,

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

    auto_offers: Option<(String, Vec<AutoModOffer>)>,
    auto_offers_emitted: bool,
    auto_ticket: u64,
    auto_pull: Option<AutoPull>,
    auto_send: Option<AutoSend>,
    auto_receipt: Option<AutoReceipt>,
    auto_refused: Option<(u64, Instant)>,
    // Cancels that reached the host before the corresponding request.
    auto_cancelled: VecDeque<(String, AutoFileRequest)>,
    // Guest cancellations are independent of the next active pull.
    auto_cancel_retries: VecDeque<AutoCancelRetry>,
    auto_progress_out: Option<(String, u8, Instant)>,
    auto_progress_in: Option<(String, u8)>,
    auto_progress_report: Option<(String, u8, Instant)>,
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
            expected_host: None,
            hello_sent_at: now - Duration::from_secs(5),
            remote_hello: None,
            cipher: None,
            save_epoch: 0,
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
            admission_retry: None,
            shopping_retries: VecDeque::new(),
            friend_pair_reported: false,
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
            auto_offers: None,
            auto_offers_emitted: false,
            auto_ticket: 0,
            auto_pull: None,
            auto_send: None,
            auto_receipt: None,
            auto_refused: None,
            auto_cancelled: VecDeque::new(),
            auto_cancel_retries: VecDeque::new(),
            auto_progress_out: None,
            auto_progress_in: None,
            auto_progress_report: None,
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
            cipher_epoch: self.save_epoch,
            mod_trust_code: self.cipher.as_ref().map(|cipher| cipher.mod_trust_code.clone()).unwrap_or_default(),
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

    fn set_handshake_cipher(&mut self, cipher: CoopSessionCipher) {
        // Retry permission belongs to the exact cipher instance that was
        // present when the host admitted this peer, not to an address.
        self.admission_retry = None;
        self.shopping_retries.clear();
        self.auto_cancel_retries.clear();
        self.auto_send = None;
        self.auto_refused = None;
        let mut epoch = [0; 8];
        self.save_epoch = crate::coop_crypto::fill_random(&mut epoch)
            .map(|_| u64::from_be_bytes(epoch)).unwrap_or(0);
        self.cipher = Some(cipher);
    }

    // Recheck the actual cipher generation at the socket, not just the
    // address visible to the UI when the launch notice/receipt was queued.
    fn accepts_launch(&self, epoch: u64, until: Instant, now: Instant) -> bool {
        now < until && epoch != 0 && self.save_epoch == epoch && self.can_share_room()
            && self.rejected_reason.is_none()
            && matches!(self.version_check.status, CheckStatus::Pass | CheckStatus::Warn)
    }

    fn seal_hub_update(&mut self, payload: &[u8], now: Instant) -> Option<Vec<u8>> {
        if !self.can_share_room() || payload.len() > MAX_HUB_FRAME_PAYLOAD {
            return None;
        }
        let mut framed = Vec::with_capacity(HUB_FRAME_MAGIC.len() + payload.len());
        framed.extend_from_slice(HUB_FRAME_MAGIC);
        framed.extend_from_slice(payload);
        let packet = self.seal_or_plain(PKT_DATA, &framed);
        // A shopping edit is a one-shot delta, not a periodic snapshot.
        // Keep the original ciphertext: resealing would defeat replay dedup.
        if packet.len() <= 1200 && matches!(crate::coop_hub::CoopHubMessage::decode(payload),
            Ok(crate::coop_hub::CoopHubMessage::ShoppingCheckSync { .. }))
        {
            if self.shopping_retries.len() >= SHOPPING_RETRY_CAP {
                self.shopping_retries.pop_front();
            }
            self.shopping_retries.push_back(ShoppingRetry {
                peer: self.addr, queued: now, packet: packet.clone(),
            });
        }
        Some(packet)
    }

    fn next_shopping_retry(&mut self, now: Instant) -> Option<Vec<u8>> {
        let next = self.shopping_retries.front()?;
        if !self.can_share_room() || self.rejected_reason.is_some() || next.peer != self.addr
            || !matches!(self.version_check.status, CheckStatus::Pass | CheckStatus::Warn)
        {
            self.shopping_retries.clear();
            return None;
        }
        let age = now.saturating_duration_since(next.queued);
        if age < SHOPPING_RETRY_DELAY { return None; }
        let retry = self.shopping_retries.pop_front()?;
        (age < Duration::from_millis(500)).then_some(retry.packet)
    }

    fn handshake_ack_packet(&self, local: &HandshakeHello) -> Option<Vec<u8>> {
        let cipher = self.cipher.as_ref()?;
        let ack = HandshakeAck {
            hello: local.clone(),
            verify_tag: cipher.verify_tag,
            version_ok: self.version_check.status != CheckStatus::Fail,
            version_note: self.version_check.summary.clone(),
            crypto_ok: true,
        };
        let payload = serde_json::to_vec(&ack).ok()?;
        let mut packet = Vec::with_capacity(4 + payload.len());
        packet.extend_from_slice(PKT_HELLO_ACK);
        packet.extend_from_slice(&payload);
        Some(packet)
    }

    fn note_encryption_downgrade(&mut self) {
        self.crypto_check = HandshakeCheckItem {
            status: CheckStatus::Fail,
            summary: "对方未开启端到端加密，已拒绝降级连接".into(),
        };
    }

    fn matches_invited_host(&self, hello: &HandshakeHello) -> bool {
        self.expected_host.is_none_or(|key| {
            hello.encrypt_traffic && hello.transport == CoopTransportMode::StunP2p
                && hello.cipher_suite == CIPHER_SUITE_NAME && hello.x25519_pub == key
        })
    }

    /// Idempotent discovery. A repeated plain HELLO may repair a lost ACK,
    /// but cannot replace a cipher, rewind counters, or change pinned metadata.
    fn receive_peer_hello(
        &mut self, remote: HandshakeHello, local: &HandshakeHello,
        keypair: &CoopKeypair, is_host: bool,
    ) -> (Option<Vec<u8>>, bool) {
        if !self.matches_invited_host(&remote) {
            return (None, false);
        }
        if self.cipher.is_some() || self.crypto_confirmed {
            let matching = self.remote_hello.as_ref() == Some(&remote);
            return (if matching { self.handshake_ack_packet(local) } else { None }, false);
        }

        self.transport_up = true;
        self.version_check = evaluate_version_check(local, &remote).0;
        if local.encrypt_traffic && !remote.encrypt_traffic {
            self.note_encryption_downgrade();
            return (None, true);
        }

        match CoopSessionCipher::derive(keypair, &remote.x25519_pub, is_host) {
            Ok(cipher) => {
                self.encrypt_active = local.encrypt_traffic && remote.encrypt_traffic;
                let fp = cipher.safety_fingerprint.clone();
                self.remote_hello = Some(remote);
                self.set_handshake_cipher(cipher);
                self.crypto_check = HandshakeCheckItem {
                    status: CheckStatus::Pass,
                    summary: if self.encrypt_active {
                        format!("{CIPHER_SUITE_NAME} · 指纹 {fp}")
                    } else {
                        format!("已握手（传输层保护）· 指纹 {fp}")
                    },
                };
                (self.handshake_ack_packet(local), true)
            }
            Err(error) => {
                self.crypto_check = HandshakeCheckItem { status: CheckStatus::Fail, summary: error };
                (None, true)
            }
        }
    }

    fn receive_peer_ack(
        &mut self, ack: HandshakeAck, local: &HandshakeHello,
        keypair: &CoopKeypair, is_host: bool,
    ) -> (Option<Vec<u8>>, bool) {
        if self.crypto_confirmed || !ack.crypto_ok || !self.matches_invited_host(&ack.hello) {
            return (None, false);
        }

        if let Some(cipher) = self.cipher.as_ref() {
            // The ACK is plain wire metadata. It may confirm the candidate
            // but cannot replace it, even if it claims the same public key.
            if self.remote_hello.as_ref() != Some(&ack.hello) || cipher.verify_tag != ack.verify_tag {
                return (None, false);
            }
        } else {
            // ACK may arrive before HELLO. Validate its proof before storing
            // the initial identity or updating checks.
            let Ok(cipher) = CoopSessionCipher::derive(keypair, &ack.hello.x25519_pub, is_host) else {
                return (None, false);
            };
            if cipher.verify_tag != ack.verify_tag {
                return (None, false);
            }
            if local.encrypt_traffic && !ack.hello.encrypt_traffic {
                self.note_encryption_downgrade();
                return (None, true);
            }
            self.encrypt_active = local.encrypt_traffic && ack.hello.encrypt_traffic;
            self.version_check = evaluate_version_check(local, &ack.hello).0;
            self.remote_hello = Some(ack.hello);
            self.set_handshake_cipher(cipher);
        }

        let Some(cipher) = self.cipher.as_ref() else { return (None, false); };
        self.transport_up = true;
        self.crypto_confirmed = true;
        self.crypto_check = HandshakeCheckItem {
            status: CheckStatus::Pass,
            summary: if self.encrypt_active {
                format!("已确认 {CIPHER_SUITE_NAME} · 指纹 {}", cipher.safety_fingerprint)
            } else {
                format!("已确认 · 指纹 {}", cipher.safety_fingerprint)
            },
        };
        (self.handshake_ack_packet(local), true)
    }

    fn admit_on_host(&mut self, now: Instant, reason: &str) -> Option<Vec<u8>> {
        if self.admitted || self.rejected_reason.is_some() || !self.crypto_confirmed
            || (self.encrypt_active && self.cipher.is_none())
            || self.crypto_check.status != CheckStatus::Pass
            || !matches!(self.version_check.status, CheckStatus::Pass | CheckStatus::Warn)
        {
            return None;
        }
        let payload = serde_json::to_vec(&HandshakeAdmit {
            admitted: true, reason: reason.into(),
        }).ok()?;
        self.admitted = true;
        let first = self.seal_or_plain(PKT_ADMIT, &payload);
        if self.can_share_room() {
            self.admission_retry = Some(AdmissionRetry {
                peer: self.addr,
                payload,
                next_at: now + ADMISSION_RETRY_DELAYS[0],
                stop_at: now + ADMISSION_RETRY_WINDOW,
                attempt: 0,
            });
        }
        Some(first)
    }

    fn next_admission_retry(&mut self, now: Instant) -> Option<Vec<u8>> {
        let mut retry = self.admission_retry.take()?;
        if !self.can_share_room() || self.rejected_reason.is_some()
            || !matches!(self.version_check.status, CheckStatus::Pass | CheckStatus::Warn)
            || now >= retry.stop_at || self.addr != retry.peer
        {
            return None;
        }
        if now < retry.next_at {
            self.admission_retry = Some(retry);
            return None;
        }
        // A guest may have processed enough other packets to retire the
        // original nonce. Reseal under the same current cipher for freshness.
        let packet = self.seal_or_plain(PKT_ADMIT, &retry.payload);
        retry.attempt += 1;
        if let Some(delay) = ADMISSION_RETRY_DELAYS.get(retry.attempt) {
            retry.next_at = now + *delay;
            self.admission_retry = Some(retry);
        }
        Some(packet)
    }

    /// Returns the new admitted value only when the guest actually changed
    /// state. A negative decision is terminal for this session.
    fn receive_guest_admission(&mut self, body: &[u8]) -> Option<bool> {
        if !self.crypto_confirmed || self.crypto_check.status != CheckStatus::Pass
            || self.rejected_reason.is_some()
        {
            return None;
        }
        let bytes = self.open_or_plain(PKT_ADMIT, body)?;
        let admit = serde_json::from_slice::<HandshakeAdmit>(&bytes).ok()?;
        if admit.admitted {
            if self.admitted || !matches!(self.version_check.status, CheckStatus::Pass | CheckStatus::Warn) {
                return None;
            }
            self.admitted = true;
        } else {
            self.admitted = false;
            self.auto_cancel_retries.clear();
            self.rejected_reason = Some(admit.reason);
        }
        Some(self.admitted)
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

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
struct AutoFileRequest {
    ticket: u64,
    offer: AutoModOffer,
}

struct AutoCancelRetry {
    peer: SocketAddr,
    epoch: u64,
    fingerprint: String,
    request: Vec<u8>,
    next_at: Instant,
    stop_at: Instant,
    attempt: usize,
}

struct AutoPull {
    request: AutoFileRequest,
    fingerprint: String,
    deadline: Instant,
    idle_deadline: Instant,
    next_retry: Instant,
    expected_total: Option<u32>,
    next_index: u32,
    bytes: Vec<u8>,
}

struct AutoSend {
    request: AutoFileRequest,
    packing: Option<Arc<()>>,
    fingerprint: String,
    deadline: Instant,
    idle_deadline: Instant,
    next_send: Instant,
    next_index: u32,
    bytes: Option<Vec<u8>>,
}

struct AutoReceipt {
    ticket: u64,
    total: u32,
    fingerprint: String,
    expires: Instant,
}

fn valid_auto_archive_size(size: usize) -> bool {
    size > 0 && size <= MAX_RECV_FILE_CHUNKS as usize * CHUNK_SIZE
}

fn auto_chunk(raw: &[u8]) -> Option<(u64, u32, u32, &[u8])> {
    let ticket = u64::from_be_bytes(raw.get(..8)?.try_into().ok()?);
    let idx = u32::from_be_bytes(raw.get(8..12)?.try_into().ok()?);
    let total = u32::from_be_bytes(raw.get(12..16)?.try_into().ok()?);
    let body = raw.get(AUTO_CHUNK_HEADER..)?;
    (ticket > 0 && total > 0 && total <= MAX_RECV_FILE_CHUNKS && idx < total
        && !body.is_empty() && body.len() <= CHUNK_SIZE
        && (idx + 1 == total || body.len() == CHUNK_SIZE))
        .then_some((ticket, idx, total, body))
}

impl PeerSession {
    fn auto_fingerprint(&self) -> Option<&str> {
        if !self.can_share_room() {
            return None;
        }
        self.cipher.as_ref().map(|c| c.safety_fingerprint.as_str())
    }

    fn request_auto_file(&mut self, offer: &AutoModOffer) -> bool {
        let Some((bound, offers)) = &self.auto_offers else { return false; };
        if self.auto_pull.is_some() || self.auto_fingerprint() != Some(bound.as_str())
            || !offers.contains(offer)
        {
            return false;
        }
        let now = Instant::now();
        self.auto_ticket = self.auto_ticket.wrapping_add(1).max(1);
        self.auto_pull = Some(AutoPull {
            request: AutoFileRequest { ticket: self.auto_ticket, offer: offer.clone() },
            fingerprint: bound.clone(),
            deadline: now + AUTO_TRANSFER_TTL,
            idle_deadline: now + AUTO_IDLE_TTL,
            next_retry: now,
            expected_total: None,
            next_index: 0,
            bytes: Vec::new(),
        });
        true
    }

    fn cancel_auto_pull(&mut self, offer: &AutoModOffer, sock: &GameSocket) {
        if !self.auto_pull.as_ref().is_some_and(|pull| &pull.request.offer == offer) {
            return;
        }
        // Discard state before the best-effort packet. Neither old chunks nor
        // delayed failures can resurrect this pull, even if the packet is lost.
        let Some(pull) = self.auto_pull.take() else { return; };
        if self.auto_fingerprint() == Some(pull.fingerprint.as_str()) {
            if let Ok(request) = serde_json::to_vec(&pull.request) {
                self.send_auto_packet(sock, PKT_AUTO_CANCEL, &request);
                if self.save_epoch != 0 {
                    let now = Instant::now();
                    if self.auto_cancel_retries.len() >= AUTO_CANCEL_RETRY_CAP {
                        self.auto_cancel_retries.pop_front();
                    }
                    self.auto_cancel_retries.push_back(AutoCancelRetry {
                        peer: self.addr, epoch: self.save_epoch, fingerprint: pull.fingerprint, request,
                        next_at: now + AUTO_CANCEL_RETRY_DELAYS[0], stop_at: now + AUTO_CANCEL_RETRY_WINDOW,
                        attempt: 0,
                    });
                }
            }
        }
    }

    fn next_auto_cancel_retry(&mut self, now: Instant) -> Option<Vec<u8>> {
        if self.auto_cancel_retries.is_empty() { return None; }
        if !self.can_share_room() || self.rejected_reason.is_some()
            || !matches!(self.version_check.status, CheckStatus::Pass | CheckStatus::Warn)
        {
            self.auto_cancel_retries.clear();
            return None;
        }
        let cipher = self.cipher.as_ref()?;
        self.auto_cancel_retries.retain(|retry| {
            now < retry.stop_at && retry.epoch == self.save_epoch && retry.peer == self.addr
                && retry.fingerprint == cipher.safety_fingerprint
        });
        let index = self.auto_cancel_retries.iter().position(|retry| now >= retry.next_at)?;
        let retry = &mut self.auto_cancel_retries[index];
        retry.attempt += 1;
        if let Some(delay) = AUTO_CANCEL_RETRY_DELAYS.get(retry.attempt) {
            retry.next_at = now + *delay;
            Some(retry.request.clone())
        } else {
            self.auto_cancel_retries.remove(index).map(|retry| retry.request)
        }
    }

    fn accept_auto_cancel(&mut self, request: AutoFileRequest, fingerprint: &str) {
        if self.auto_send.as_ref().is_some_and(|send| {
            send.fingerprint == fingerprint && send.request == request
        }) {
            self.auto_send = None;
        } else if request.ticket > self.auto_ticket && !self.was_auto_cancelled(&request, fingerprint) {
            // The cancel can outrun a request on UDP. Keep bounded exact
            // tombstones so the delayed request cannot start an unwanted send.
            const MAX_EARLY_CANCELS: usize = 8;
            if self.auto_cancelled.len() >= MAX_EARLY_CANCELS {
                self.auto_cancelled.pop_front();
            }
            self.auto_cancelled.push_back((fingerprint.to_owned(), request));
        }
    }

    fn was_auto_cancelled(&self, request: &AutoFileRequest, fingerprint: &str) -> bool {
        self.auto_cancelled.iter().any(|(bound, cancelled)| bound == fingerprint && cancelled == request)
    }

    fn finish_auto_pack(
        &mut self, job: AutoPackRequest, bytes: Option<Vec<u8>>,
        sock: &GameSocket, tx: &mpsc::Sender<P2pEvent>,
    ) {
        // Jobs may complete after cancellation, readmission or a second
        // request for exactly the same Mod. Recheck at the socket, not
        // just before queuing the command. Stale results have no effects.
        if self.addr != job.peer || self.save_epoch == 0 || self.save_epoch != job.cipher_epoch
            || self.rejected_reason.is_some()
            || !matches!(self.version_check.status, CheckStatus::Pass | CheckStatus::Warn)
        {
            return;
        }
        let Some(bound) = self.auto_fingerprint().map(str::to_owned) else { return; };
        let Some(send) = self.auto_send.as_mut() else { return; };
        let now = Instant::now();
        if send.fingerprint != bound || send.request.ticket != job.ticket || send.request.offer != job.offer
            || !send.packing.as_ref().is_some_and(|lease| job.lease.ptr_eq(&Arc::downgrade(lease)))
            || send.bytes.is_some() || now >= send.deadline || now >= send.idle_deadline
        {
            return;
        }
        if let Some(bytes) = bytes.filter(|data| valid_auto_archive_size(data.len())) {
            send.packing = None;
            send.bytes = Some(bytes);
            send.next_send = now;
        } else {
            self.refuse_active_auto_file(sock, tx);
        }
    }

    fn send_auto_packet(&mut self, sock: &GameSocket, tag: &[u8; 4], payload: &[u8]) {
        if self.auto_fingerprint().is_none() {
            return;
        }
        // New executable transfer packets never fall back to plaintext.
        let Some(cipher) = self.cipher.as_mut() else { return; };
        let body = cipher.seal_packet(tag, payload);
        let mut packet = Vec::with_capacity(4 + body.len());
        packet.extend_from_slice(tag);
        packet.extend_from_slice(&body);
        let _ = sock.send_to(&packet, self.addr);
    }

    fn send_auto_ack(&mut self, sock: &GameSocket, ticket: u64, idx: u32) {
        let mut ack = [0; 12];
        ack[..8].copy_from_slice(&ticket.to_be_bytes());
        ack[8..].copy_from_slice(&idx.to_be_bytes());
        self.send_auto_packet(sock, PKT_AUTO_ACK, &ack);
    }

    fn refuse_active_auto_file(&mut self, sock: &GameSocket, tx: &mpsc::Sender<P2pEvent>) {
        if let Some(send) = self.auto_send.take() {
            // Taking auto_send leaves its pack lease alive in this local.
            // Retire it before either endpoint can observe the failure.
            drop(send.packing);
            if self.auto_fingerprint() == Some(send.fingerprint.as_str()) {
                self.auto_refused = Some((send.request.ticket, Instant::now() + AUTO_RECENT_TTL));
                self.send_auto_packet(sock, PKT_AUTO_FAIL, &send.request.ticket.to_be_bytes());
            }
            let _ = tx.send(P2pEvent::AutoModFailed { peer: self.addr, offer: send.request.offer });
        }
    }

    fn poll_auto_sync(&mut self, is_host: bool, sock: &GameSocket, tx: &mpsc::Sender<P2pEvent>, now: Instant) {
        // Reseal the exact old ticket and offer with a fresh nonce, even
        // if a new pull is already waiting for the host to become idle.
        if !is_host {
            if let Some(request) = self.next_auto_cancel_retry(now) {
                self.send_auto_packet(sock, PKT_AUTO_CANCEL, &request);
            }
        }
        let bound = self.auto_fingerprint().map(str::to_owned);
        if !is_host && !self.auto_offers_emitted {
            if let (Some(bound), Some((expected, offers))) = (bound.as_ref(), self.auto_offers.as_ref()) {
                if bound == expected {
                    self.auto_offers_emitted = true;
                    let _ = tx.send(P2pEvent::AutoModOffers { peer: self.addr, offers: offers.clone() });
                }
            }
        }

        let progress_to_send = self.auto_progress_out.as_mut().and_then(|(fp, value, next)| {
            if Some(fp.as_str()) != bound.as_deref() || now < *next { return None; }
            *next = now + Duration::from_secs(2);
            Some(*value)
        });
        if let Some(percent) = progress_to_send {
            self.send_auto_packet(sock, PKT_AUTO_PROGRESS, &[percent]);
        }
        if let Some((fp, percent)) = self.auto_progress_in.take() {
            let prior = self.auto_progress_report.as_ref();
            if Some(fp.as_str()) == bound.as_deref()
                && !prior.is_some_and(|(old, prior, when)| old == &fp && prior == &percent && when.elapsed() < Duration::from_secs(4))
            {
                if prior.is_some_and(|(old, _, when)| old == &fp && when.elapsed() < Duration::from_millis(250)) {
                    self.auto_progress_in = Some((fp, percent));
                } else {
                    self.auto_progress_report = Some((fp, percent, now));
                    let _ = tx.send(P2pEvent::AutoModProgress { peer: self.addr, percent });
                }
            }
        }

        if self.auto_pull.as_ref().is_some_and(|pull| {
            Some(&pull.fingerprint) != bound.as_ref() || now >= pull.deadline || now >= pull.idle_deadline
        }) {
            if let Some(pull) = self.auto_pull.take() {
                let _ = tx.send(P2pEvent::AutoModFailed { peer: self.addr, offer: pull.request.offer });
            }
        }
        if self.auto_send.as_ref().is_some_and(|send| {
            Some(&send.fingerprint) != bound.as_ref() || now >= send.deadline || now >= send.idle_deadline
        }) {
            self.refuse_active_auto_file(sock, tx);
        }

        let request = self.auto_pull.as_mut().and_then(|pull| {
            if pull.expected_total.is_some() || now < pull.next_retry { return None; }
            pull.next_retry = now + AUTO_REQUEST_RETRY;
            serde_json::to_vec(&pull.request).ok()
        });
        if let Some(request) = request {
            self.send_auto_packet(sock, PKT_AUTO_REQ, &request);
        }

        let chunk = self.auto_send.as_mut().and_then(|send| {
            if now < send.next_send { return None; }
            let bytes = send.bytes.as_ref()?;
            let total = bytes.len().div_ceil(CHUNK_SIZE) as u32;
            let start = send.next_index as usize * CHUNK_SIZE;
            let data = bytes.get(start..(start + CHUNK_SIZE).min(bytes.len()))?;
            let mut payload = Vec::with_capacity(AUTO_CHUNK_HEADER + data.len());
            payload.extend_from_slice(&send.request.ticket.to_be_bytes());
            payload.extend_from_slice(&send.next_index.to_be_bytes());
            payload.extend_from_slice(&total.to_be_bytes());
            payload.extend_from_slice(data);
            send.next_send = now + Duration::from_millis(100);
            Some(payload)
        });
        if let Some(chunk) = chunk {
            self.send_auto_packet(sock, PKT_AUTO_CHUNK, &chunk);
        }
    }

    fn receive_auto_sync(
        &mut self,
        tag: &[u8],
        body: &[u8],
        is_host: bool,
        host_offers: Option<&[AutoModOffer]>,
        sock: &GameSocket,
        tx: &mpsc::Sender<P2pEvent>,
    ) {
        let Some(fingerprint) = self.auto_fingerprint().map(str::to_owned) else { return; };
        let kind = match tag {
            [b'J', b'B', b'X', b'R'] if is_host => PKT_AUTO_REQ,
            [b'J', b'B', b'X', b'A'] if is_host => PKT_AUTO_ACK,
            [b'J', b'B', b'X', b'Q'] if is_host => PKT_AUTO_CANCEL,
            [b'J', b'B', b'X', b'P'] if is_host && host_offers.is_some() => PKT_AUTO_PROGRESS,
            [b'J', b'B', b'X', b'C'] if !is_host => PKT_AUTO_CHUNK,
            [b'J', b'B', b'X', b'F'] if !is_host => PKT_AUTO_FAIL,
            _ => return,
        };
        let Some(raw) = self.cipher.as_mut().and_then(|c| c.open_packet(kind, body)) else { return; };
        let now = Instant::now();

        match kind {
            PKT_AUTO_PROGRESS => {
                if let [percent @ 0..=100] = raw.as_slice() {
                    self.auto_progress_in = Some((fingerprint, *percent));
                }
            }
            PKT_AUTO_REQ | PKT_AUTO_CANCEL => {
                let Some(offers) = host_offers else { return; };
                if raw.len() > 512 { return; }
                let Ok(request) = serde_json::from_slice::<AutoFileRequest>(&raw) else { return; };
                if request.ticket == 0 || !request.offer.is_valid() || !offers.contains(&request.offer) {
                    return;
                }
                if kind == PKT_AUTO_CANCEL {
                    self.accept_auto_cancel(request, &fingerprint);
                    return;
                }
                if self.was_auto_cancelled(&request, &fingerprint) { return; }
                if self.auto_refused.is_some_and(|(ticket, expires)| ticket == request.ticket && now < expires) {
                    self.send_auto_packet(sock, PKT_AUTO_FAIL, &request.ticket.to_be_bytes());
                    return;
                }
                // Request retries do not trigger another filesystem/pack job.
                if self.auto_send.is_some() || request.ticket <= self.auto_ticket { return; }
                if self.save_epoch == 0 {
                    self.send_auto_packet(sock, PKT_AUTO_FAIL, &request.ticket.to_be_bytes());
                    return;
                }
                self.auto_ticket = request.ticket;
                self.auto_cancelled.retain(|(_, cancelled)| cancelled.ticket > self.auto_ticket);
                let packing = Arc::new(());
                let job = AutoPackRequest {
                    peer: self.addr, offer: request.offer.clone(), ticket: request.ticket,
                    cipher_epoch: self.save_epoch, lease: Arc::downgrade(&packing),
                };
                self.auto_send = Some(AutoSend {
                    request, fingerprint, packing: Some(packing),
                    deadline: now + AUTO_TRANSFER_TTL,
                    idle_deadline: now + AUTO_IDLE_TTL,
                    next_send: now,
                    next_index: 0,
                    bytes: None,
                });
                let _ = tx.send(P2pEvent::AutoModRequested(job));
            }
            PKT_AUTO_ACK => {
                let Ok(ack) = <[u8; 12]>::try_from(raw.as_slice()) else { return; };
                let ticket = u64::from_be_bytes(ack[..8].try_into().unwrap());
                let index = u32::from_be_bytes(ack[8..].try_into().unwrap());
                let Some(send) = self.auto_send.as_mut() else { return; };
                let Some(bytes) = send.bytes.as_ref() else { return; };
                if send.fingerprint != fingerprint || send.request.ticket != ticket || send.next_index != index {
                    return;
                }
                send.next_index += 1;
                send.next_send = now;
                send.idle_deadline = now + AUTO_IDLE_TTL;
                if send.next_index as usize >= bytes.len().div_ceil(CHUNK_SIZE) {
                    if let Some(finished) = self.auto_send.take() {
                        let _ = tx.send(P2pEvent::AutoModDelivered { peer: self.addr, offer: finished.request.offer });
                    }
                }
            }
            PKT_AUTO_CHUNK => {
                let Some((ticket, idx, total, data)) = auto_chunk(&raw) else { return; };
                if self.auto_receipt.as_ref().is_some_and(|r| {
                    r.ticket == ticket && r.total == total && r.fingerprint == fingerprint
                        && r.expires > now && idx + 1 == total
                }) {
                    // Repeat the final acknowledgement if it was lost; never
                    // publish the archive event twice.
                    self.send_auto_ack(sock, ticket, idx);
                    return;
                }

                let Some(pull) = self.auto_pull.as_mut() else { return; };
                if ticket != pull.request.ticket || pull.fingerprint != fingerprint
                    || pull.expected_total.is_some_and(|n| n != total)
                {
                    return;
                }
                if idx < pull.next_index {
                    self.send_auto_ack(sock, ticket, idx);
                    return;
                }
                if idx != pull.next_index { return; }
                pull.expected_total = Some(total);
                pull.bytes.extend_from_slice(data);
                pull.next_index += 1;
                pull.idle_deadline = now + AUTO_IDLE_TTL;
                let finished = pull.next_index == total;
                self.send_auto_ack(sock, ticket, idx);
                if finished {
                    if let Some(pull) = self.auto_pull.take() {
                        self.auto_receipt = Some(AutoReceipt {
                            ticket, total, fingerprint, expires: now + AUTO_RECENT_TTL,
                        });
                        let _ = tx.send(P2pEvent::AutoModReceived {
                            peer: self.addr, offer: pull.request.offer, zip_bytes: pull.bytes,
                        });
                    }
                }
            }
            PKT_AUTO_FAIL => {
                let Ok(ticket) = <[u8; 8]>::try_from(raw.as_slice()).map(u64::from_be_bytes) else { return; };
                if self.auto_pull.as_ref().is_some_and(|p| p.request.ticket == ticket && p.fingerprint == fingerprint) {
                    if let Some(pull) = self.auto_pull.take() {
                        let _ = tx.send(P2pEvent::AutoModFailed { peer: self.addr, offer: pull.request.offer });
                    }
                }
            }
            _ => {}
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

type BoundSession = (GameSocket, SocketAddr, NatType, Option<SocketAddr>);

fn bind_session(cfg: &CoopStartConfig, tx: &mpsc::Sender<P2pEvent>, stop: &AtomicBool) -> Result<BoundSession, String> {
    bind_session_with(cfg, tx, stop, stun::discover_room)
}

fn bind_session_with(
    cfg: &CoopStartConfig,
    tx: &mpsc::Sender<P2pEvent>,
    stop: &AtomicBool,
    discover: impl FnOnce(&UdpSocket, &AtomicBool) -> Option<stun::RoomMapping>,
) -> Result<BoundSession, String> {
    if let Some(pipe) = &cfg.embedded {
        let ip = cfg.tailscale_ip.ok_or("Missing Tailscale address")?;
        let (sock, addr) = pipe.bind(ip)?;
        return Ok((GameSocket::Embedded(sock), addr, NatType::TailscaleMesh, None));
    }
    let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("绑定本地 UDP 端口失败: {e}"))?;
    let _ = sock.set_read_timeout(Some(Duration::from_millis(10)));
    let bound_port = sock.local_addr().map(|a| a.port()).unwrap_or(0);

    let (share_addr, nat_type, alternate) = match cfg.transport {
        CoopTransportMode::Lan => {
            let _ = tx.send(P2pEvent::Status("正在准备局域网连接…".into()));
            let lan_ip = detect_lan_ipv4().unwrap_or(Ipv4Addr::LOCALHOST);
            (SocketAddr::new(IpAddr::V4(lan_ip), bound_port), NatType::LocalLan, None)
        }
        CoopTransportMode::Tailscale => {
            let Some(ts_ip) = cfg.tailscale_ip else {
                return Err("请先登录 Tailscale，再重试连接。".into());
            };
            let _ = tx.send(P2pEvent::Status("正在准备异地组网连接…".into()));
            (SocketAddr::new(IpAddr::V4(ts_ip), bound_port), NatType::TailscaleMesh, None)
        }
        CoopTransportMode::StunP2p => {
            let _ = tx.send(P2pEvent::Status(crate::i18n::localize_str("正在检查能否直连…").into_owned()));
            let mapping = discover(&sock, stop).ok_or_else(|| {
                crate::i18n::localize_str("无法准备直连。可改用 Tailscale；如果在同一网络，也可以用局域网直连。").into_owned()
            })?;
            (mapping.primary, mapping.nat, mapping.alternate)
        }
    };

    Ok((GameSocket::System(sock), share_addr, nat_type, alternate))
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
    (tx, cmd_rx): (mpsc::Sender<P2pEvent>, Receiver<P2pCommand>),
    stop: Arc<AtomicBool>,
    lan_codes_shared: Arc<Mutex<Vec<(Ipv4Addr, String)>>>,
    auto_source: Option<AutoSyncSource>,
    mut saves: save_transfer::Worker,
    bind: SessionBinder,
) -> Result<(), String> {
    let bound = bind(&cfg, &tx, &stop);
    if stop.load(Ordering::Acquire) { return Ok(()); }
    let (sock, share_addr, nat_type, alternate) = bound?;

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
    let is_host = cfg.role == P2pRole::Host;
    let host_offers = auto_source.filter(|_| is_host && cfg.encrypt_traffic)
        .and_then(|prepare| {
            let complete = prepare().and_then(|offers| {
                let advertised = offers.len();
                let pinned = pin_local_auto_offers(&cfg.local_mods, offers);
                if pinned.len() != advertised || pinned.len() != cfg.local_mods.len() {
                    Err("无法核对房主的全部模组，已关闭本房间的自动对齐。".into())
                } else {
                    Ok(pinned)
                }
            });
            match complete {
                Ok(offers) => Some(offers),
                Err(error) => {
                    let _ = tx.send(P2pEvent::AutoModOfferPreparationFailed(error));
                    None
                }
            }
        });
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
        auto_mod_sync: host_offers.is_some(),
        auto_sync_capable: !is_host && cfg.encrypt_traffic,
    };
    let local_hello_bytes = serde_json::to_vec(&local_hello).unwrap_or_default();

    let transfer_offers: HashMap<_, _> = host_offers.iter().flatten()
        .map(|offer| (offer.unique_id.as_str(), offer)).collect();
    let wire_mods: Vec<_> = cfg.local_mods.iter().enumerate().map(|(index, summary)| {
        let offer = transfer_offers.get(summary.unique_id.to_ascii_lowercase().as_str());
        WireModSummary {
            transfer_hash: offer.map(|o| o.sha256.clone()),
            transfer_version: offer.map(|o| o.version.clone()),
            auto_sync: index == 0 && host_offers.is_some(),
            summary: summary.clone(),
        }
    }).collect();
    let mods_json = serde_json::to_vec(&wire_mods).unwrap_or_default();
    let mods_chunks: Vec<Vec<u8>> = if mods_json.is_empty() {
        vec![b"[]".to_vec()]
    } else {
        mods_json
            .chunks(MOD_LIST_CHUNK_SIZE)
            .map(|c| c.to_vec())
            .collect()
    };

    let direct = cfg.transport == CoopTransportMode::StunP2p && cfg.encrypt_traffic
        && matches!(sock, GameSocket::System(_));
    let mut responder = None;
    let mut attempt: Option<candidates::Attempt> = None;
    // Even after timeout, this worker may not silently switch to an unpinned peer.
    let mut pinned_join = false;
    let share_code = if is_host && direct {
        let local = match &sock {
            GameSocket::System(socket) => detect_lan_ipv4().zip(socket.local_addr().ok())
                .map(|(ip, addr)| SocketAddr::from((ip, addr.port()))),
            _ => None,
        };
        let invite = candidates::DirectInvite::new(keypair.public, share_addr, alternate, local)?;
        responder = Some(candidates::Responder::new(invite, Instant::now()));
        invite.encode()
    } else {
        encode_peer_code_for(cfg.transport, share_addr)
    };
    let _ = tx.send(P2pEvent::EndpointReady {
        bind_addr: share_addr,
        share_code,
        nat_type,
        local_game_port: local_port,
        transport: cfg.transport,
    });

    let is_lan_host = cfg.role == P2pRole::Host && cfg.transport == CoopTransportMode::Lan;
    let broadcasts_lan = is_lan_host && cfg.advertise_lan_room;
    let refresh_lan_routes = || {
        let interfaces = local_lan_broadcast_routes();
        if let Ok(mut codes) = lan_codes_shared.lock() {
            *codes = lan_peer_code_alternatives(share_addr, interfaces.iter().map(|(ip, _)| IpAddr::V4(*ip)));
        }
        if broadcasts_lan { lan_beacon_routes(share_addr, &interfaces) } else { Vec::new() }
    };
    let mut lan_bcast_routes = if is_lan_host { refresh_lan_routes() } else { Vec::new() };
    let mut last_beacon = Instant::now() - Duration::from_secs(5);
    let mut last_lan_route_refresh = Instant::now();

    let host_stardew_addr: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 24642);
    let mut guest_game_client: Option<SocketAddr> = None;
    let mut peers: HashMap<SocketAddr, PeerSession> = HashMap::new();

    let mut buf = [0u8; 65535];
    let mut local_buf = [0u8; 65535];
    let max_guests = cfg.session_mode.max_guests();

    #[cfg(test)]
    let mut drop_next_hub = None;
    while !stop.load(Ordering::Relaxed) {
        // 1. Announce the room on each directly attached LAN subnet.
        // Alternate manual LAN codes still follow interface changes even in a private room.
        if is_lan_host && last_lan_route_refresh.elapsed() >= Duration::from_secs(15) {
            lan_bcast_routes = refresh_lan_routes();
            last_lan_route_refresh = Instant::now();
        }
        if broadcasts_lan && last_beacon.elapsed() >= Duration::from_millis(1500) {
            let mut beacon = LanRoomBeacon {
                visible: true,
                room_name: fit_lan_room_label(
                    if cfg.room_name.trim().is_empty() { &local_hello.display_name } else { &cfg.room_name },
                    48,
                ),
                host_name: fit_lan_room_label(&local_hello.display_name, 32),
                host_addr: share_addr,
                app_version: local_hello.app_version.clone(),
                proto_version: COOP_PROTO_VERSION,
                session_mode: cfg.session_mode,
                player_count: 1 + peers.values().filter(|p| p.admitted).count(),
                max_players: 1 + max_guests,
                // The public LAN list does not share this room’s Mod profile.
                mod_count: 0,
            };
            for route in &lan_bcast_routes {
                if !matches!(route.advertised_ip, IpAddr::V4(ip) if local_discovery_ip(ip)) {
                    continue;
                }
                beacon.host_addr.set_ip(route.advertised_ip);
                if let Ok(payload) = serde_json::to_vec(&beacon) {
                    if PKT_LAN_BEACON.len() + payload.len() > LAN_ROOM_BEACON_MAX_BYTES { continue; }
                    let mut pkt = Vec::with_capacity(4 + payload.len());
                    pkt.extend_from_slice(PKT_LAN_BEACON);
                    pkt.extend_from_slice(&payload);
                    let _ = route.socket.send_to(&pkt, route.destination);
                }
            }
            last_beacon = Instant::now();
        }

        // 2. Process UI commands
        #[cfg(test)]
        let mut loopback_frame = None;
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                P2pCommand::JoinDirect(invite) => {
                    if !direct || is_host || pinned_join || !peers.is_empty() { continue; }
                    pinned_join = true;
                    attempt = Some(candidates::Attempt::new(
                        invite, &keypair, share_addr, detect_lan_ipv4(), Instant::now(),
                    )?);
                    let _ = tx.send(P2pEvent::Status(crate::i18n::localize_str("正在查找房间…").into_owned()));
                }
                P2pCommand::AddPeer(addr) => {
                    if pinned_join || peers.contains_key(&addr) {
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
                            // Explicit consent is only available once the
                            // verified Mod inventory has been received.
                            if p.remote_mods.is_none() {
                                continue;
                            }
                            let Some(packet) = p.admit_on_host(Instant::now(), "房主已放行加入") else {
                                continue;
                            };
                            let _ = sock.send_to(&packet, addr);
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
                P2pCommand::RequestAutoMod(addr, offer) => {
                    if !is_host && peers.get_mut(&addr).is_some_and(|p| p.request_auto_file(&offer)) {
                        // Requests are sent by the bounded retry timer below.
                    } else {
                        let _ = tx.send(P2pEvent::AutoModFailed { peer: addr, offer });
                    }
                }
                P2pCommand::FinishAutoMod(request, bytes) => {
                    if is_host {
                        if let Some(p) = peers.get_mut(&request.peer) {
                            p.finish_auto_pack(request, bytes, &sock, &tx);
                        }
                    }
                }
                P2pCommand::CancelAutoMod(addr, offer) => {
                    if !is_host {
                        if let Some(p) = peers.get_mut(&addr) {
                            p.cancel_auto_pull(&offer, &sock);
                        }
                    }
                }
                P2pCommand::ReportAutoModProgress(addr, percent) => {
                    if !is_host && percent <= 100 {
                        if let Some(p) = peers.get_mut(&addr).filter(|p| p.auto_offers_emitted) {
                            if let Some(fp) = p.auto_fingerprint() {
                                p.auto_progress_out = Some((fp.to_owned(), percent, Instant::now()));
                            }
                        }
                    }
                }
                #[cfg(test)]
                P2pCommand::DropNextHubFrame(tx) => drop_next_hub = Some(tx),
                #[cfg(test)]
                P2pCommand::DeliverHubFrame(from, packet) => {
                    assert!(from.ip().is_loopback() && packet.starts_with(PKT_DATA));
                    loopback_frame = Some((from, packet));
                    break; // Deliver one datagram this tick, just like the socket.
                }
                P2pCommand::SendHubPayload { peer, payload, launch_scope } => {
                    let now = Instant::now();
                    if let Some(pkt) = peers.get_mut(&peer)
                        .filter(|p| launch_scope.is_none_or(|(epoch, until)| p.accepts_launch(epoch, until, now)))
                        .and_then(|p| p.seal_hub_update(&payload, now))
                    {
                        #[cfg(test)]
                        if let Some(capture) = drop_next_hub.take() {
                            let _ = capture.send(pkt);
                            continue;
                        }
                        let _ = sock.send_to(&pkt, peer);
                    }
                }
            }
        }

        if stop.load(Ordering::Relaxed) { break; }
        if let Some(paths) = attempt.as_mut() {
            let now = Instant::now();
            if paths.expired(now) {
                let _ = tx.send(P2pEvent::PeerTimedOut {
                    peer: paths.invite.primary(),
                    reason: crate::i18n::localize_str("没有找到房间，请核对联机码。").into_owned(),
                });
                attempt = None;
            } else {
                paths.send_due(&sock, now);
            }
        }
        saves.poll(&mut peers, &sock, Instant::now());

        // 3. Periodic punch, handshake hello, mod-manifest chunks, and file transfers per peer
        let mut timed_out = Vec::new();
        for (&addr, p) in peers.iter_mut() {
            if is_host {
                if let Some(packet) = p.next_admission_retry(Instant::now()) {
                    let _ = sock.send_to(&packet, addr);
                }
            }
            // At most one queued datagram per peer per worker tick.
            if !stop.load(Ordering::Relaxed) && p.addr == addr {
                if let Some(packet) = p.next_shopping_retry(Instant::now()) {
                    let _ = sock.send_to(&packet, addr);
                }
            }
            if !p.friend_pair_reported && p.can_share_room() {
                if let (Some(cipher), Some(hello)) = (&p.cipher, &p.remote_hello) {
                    p.friend_pair_reported = true;
                    let _ = tx.send(P2pEvent::FriendPaired {
                        peer: addr,
                        display_name: hello.display_name.clone(),
                        transport: cfg.transport,
                        key: cipher.friend_pair_key(),
                    });
                }
            }
            p.poll_auto_sync(is_host, &sock, &tx, Instant::now());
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
                let _ = tx.send(P2pEvent::PeerTimedOut { peer: addr, reason: "对方连接已超时".into() });
                continue;
            }
            let msg = match cfg.transport {
                CoopTransportMode::StunP2p => {
                    "直连没有成功，可换用 Tailscale 异地组网。".to_string()
                }
                CoopTransportMode::Lan => "局域网连接超时，请确认双方在同一局域网且防火墙放行".to_string(),
                CoopTransportMode::Tailscale => "Tailscale 连接超时，请确认双方已加入同一个共享网络。".to_string(),
            };
            let _ = tx.send(P2pEvent::PeerTimedOut { peer: addr, reason: msg });
        }

        // 4. Receive UDP packets from remote peers
        #[cfg(not(test))]
        let received = sock.receive(&mut buf)?;
        #[cfg(test)]
        let received = if let Some((from, packet)) = loopback_frame {
            buf[..packet.len()].copy_from_slice(&packet);
            Some((packet.len(), from))
        } else {
            sock.receive(&mut buf)?
        };
        if let Some((n, from)) = received {
            if n >= 4 {
                // A path query never creates a host seat, advances a peer's
                // keepalive or touches the admission / replay state.
                let path_frame = &buf[..4] == candidates::QUERY || &buf[..4] == candidates::REPLY;
                if &buf[..4] == candidates::QUERY {
                    if !stop.load(Ordering::Relaxed) {
                        if let Some(reply) = responder.as_mut()
                            .and_then(|r| r.reply(&buf[..n], &keypair, Instant::now()))
                        {
                            let _ = sock.send_to(&reply, from);
                        }
                    }
                } else if &buf[..4] == candidates::REPLY && !stop.load(Ordering::Relaxed) {
                    let now = Instant::now();
                    if let Some(paths) = attempt.as_ref() {
                        if let Some(rtt) = paths.verify(from, &buf[..n], now) {
                            // Discard the entire race before the first HELLO.
                            // Only this endpoint can ever enter the real session.
                            let mut peer = PeerSession::new(from, false, mods_chunks.clone());
                            peer.expected_host = Some(paths.invite.host_key);
                            peer.transport_up = true;
                            peer.last_punch = now;
                            peer.rtt_ms = rtt.as_millis().min(999) as u64;
                            attempt = None;
                            let _ = tx.send(P2pEvent::PeerUpdated(Box::new(peer.snapshot())));
                            let _ = tx.send(P2pEvent::Status(crate::i18n::localize_str("正在确认连接…").into_owned()));
                            peers.insert(from, peer);
                        }
                    }
                }
                // Legacy guests and the selected path use the same admission protocol.
                // Don't skip game forwarding at the end of a tick with path traffic.
                if !path_frame && is_host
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

                if let Some(p) = peers.get_mut(&from).filter(|_| !path_frame) {
                    let tag = &buf[..4];
                    if tag != PKT_HELLO && tag != PKT_HELLO_ACK && tag != save_transfer::TAG {
                        p.last_seen = Instant::now();
                    }

                    if tag == save_transfer::TAG {
                        if !stop.load(Ordering::Relaxed) {
                            saves.receive(p, &sock, &buf[4..n], Instant::now());
                        }
                    } else if tag == PKT_PUNCH {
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
                    } else if tag == PKT_HELLO || tag == PKT_HELLO_ACK {
                        let (reply, changed) = if tag == PKT_HELLO {
                            serde_json::from_slice::<HandshakeHello>(&buf[4..n]).ok()
                                .map_or((None, false), |hello| p.receive_peer_hello(hello, &local_hello, &keypair, is_host))
                        } else {
                            serde_json::from_slice::<HandshakeAck>(&buf[4..n]).ok()
                                .map_or((None, false), |ack| p.receive_peer_ack(ack, &local_hello, &keypair, is_host))
                        };
                        if reply.is_some() || changed {
                            p.last_seen = Instant::now();
                        }
                        if let Some(packet) = reply {
                            let _ = sock.send_to(&packet, from);
                        }
                        if changed {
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
                                    if let Ok(wire_mods) = serde_json::from_slice::<Vec<WireModSummary>>(&assembled) {
                                        let remote_mods: Vec<_> = wire_mods.iter().map(|item| item.summary.clone()).collect();
                                        if !is_host && p.encrypt_active && p.auto_offers.is_none() {
                                            if let (Some(hello), Some(cipher)) = (&p.remote_hello, &p.cipher) {
                                                let offered = wire_mods.iter().filter_map(WireModSummary::offer).collect::<Vec<_>>();
                                                let pinned = pin_local_auto_offers(&remote_mods, offered);
                                                // Never treat a standalone Hello flag as authority for
                                                // installing executable files. A nonempty manifest must
                                                // opt in inside the encrypted wire payload and be complete.
                                                let consent_signal = wire_mods.is_empty()
                                                    || wire_mods.first().is_some_and(|item| item.auto_sync);
                                                if hello.auto_mod_sync && consent_signal
                                                    && pinned.len() == remote_mods.len()
                                                    && compute_mods_digest(&remote_mods) == hello.mods_digest
                                                {
                                                    p.auto_offers = Some((cipher.safety_fingerprint.clone(), pinned));
                                                }
                                            }
                                        }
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

                                        // A trusted, opted-in encrypted room may admit an incompatible
                                        // guest so they can explicitly approve aligning their Mods. This
                                        // does not mark the Mods ready or bypass host approval.
                                        let may_align = local_hello.auto_mod_sync
                                            && p.encrypt_active
                                            && p.remote_hello.as_ref().is_some_and(|hello| hello.auto_sync_capable);
                                        if is_host
                                            && !cfg.require_host_approval
                                            && !p.admitted
                                            && p.version_check.status != CheckStatus::Fail
                                            && p.crypto_check.status == CheckStatus::Pass
                                            && (p.mods_check.status == CheckStatus::Pass || may_align)
                                        {
                                            let reason = if p.mods_check.status == CheckStatus::Pass {
                                                "握手与 Mod 校验全部通过"
                                            } else {
                                                "已加入，等待确认并同步房主的模组"
                                            };
                                            if let Some(packet) = p.admit_on_host(Instant::now(), reason) {
                                                let _ = sock.send_to(&packet, from);
                                                let _ = tx.send(P2pEvent::Connected {
                                                    peer: from,
                                                    rtt_ms: p.rtt_ms,
                                                    local_join_hint: "请在星露谷内正常开启「合作 → 主持游戏」（默认 UDP 24642）".into(),
                                                });
                                            }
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
                    // Only the configured host is authoritative for admission. In
                    // particular, an unapproved guest cannot admit its own session.
                    } else if tag == PKT_ADMIT && !is_host && p.crypto_confirmed {
                        if let Some(admitted) = p.receive_guest_admission(&buf[4..n]) {
                            let _ = tx.send(P2pEvent::PeerUpdated(Box::new(p.snapshot())));
                            if admitted {
                                let _ = tx.send(P2pEvent::Connected {
                                    peer: from,
                                    rtt_ms: p.rtt_ms,
                                    local_join_hint: format!(
                                        "请在星露谷内选择「合作 → 加入局域网游戏」，输入 127.0.0.1:{local_port}"
                                    ),
                                });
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
                    } else if matches!(tag, t if t == PKT_AUTO_REQ || t == PKT_AUTO_CHUNK
                        || t == PKT_AUTO_ACK || t == PKT_AUTO_FAIL || t == PKT_AUTO_CANCEL || t == PKT_AUTO_PROGRESS)
                    {
                        p.receive_auto_sync(tag, &buf[4..n], is_host, host_offers.as_deref(), &sock, &tx);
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
                            if is_host && p.can_share_room() {
                                // Existing clients only send game/room data
                                // after admission. Receipt makes retries moot;
                                // no new ACK or wire format is needed.
                                p.admission_retry = None;
                            }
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
    // UDP has no delivery guarantee. Keep the socket alive for one more
    // send on this worker (not the UI thread), once per room, not per peer.
    // Only reseal for established encrypted peers. A receiver that already
    // removed this session ignores BYE; it cannot create a new session.
    if matches!(&sock, GameSocket::System(_)) && peers.values().any(PeerSession::can_share_room) {
        thread::sleep(Duration::from_millis(30));
        for peer in peers.values_mut().filter(|p| p.can_share_room()) {
            send_session_departure(&sock, "对方已离开联机房间", peer);
        }
    }
    Ok(())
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
        let target: SocketAddr = b_target.parse().unwrap();
        a.send_friend_signal(target, &FriendSignal::Probe { lookup: [4; 16], challenge: [6; 32] })
            .expect("saved-friend probe should send");

        a.send_invite_packet(&b_target, &invite).expect("invite should send");
        std::thread::sleep(Duration::from_millis(20));
        let b_inv_events = b.poll();
        assert!(b_inv_events.iter().any(|e| matches!(e,
            CoopInviteEvent::FriendSignal { from, signal: FriendSignal::Probe { lookup, challenge } }
                if from.port() == a.bound_port() && *lookup == [4; 16] && *challenge == [6; 32]
        )));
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

    fn sample_lan_beacon() -> LanRoomBeacon {
        LanRoomBeacon {
            visible: true,
            room_name: "Synthetic Mac/Wi-Fi".into(),
            host_name: "Host".into(),
            host_addr: "192.168.1.18:49329".parse().unwrap(),
            app_version: "4.3.5".into(),
            proto_version: COOP_PROTO_VERSION,
            session_mode: CoopSessionMode::Duo,
            player_count: 1,
            max_players: 2,
            mod_count: 0,
        }
    }

    fn beacon_packet(beacon: &LanRoomBeacon) -> Vec<u8> {
        let mut packet = PKT_LAN_BEACON.to_vec();
        packet.extend(serde_json::to_vec(beacon).unwrap());
        packet
    }

    #[test]
    fn lan_beacon_requires_private_route_and_bounded_valid_wire_fields() {
        let beacon = sample_lan_beacon();
        let packet = beacon_packet(&beacon);
        for addr in ["8.8.8.8:50111", "100.80.5.3:50111", "127.0.0.1:50111",
            "255.255.255.255:50111", "224.2.2.2:50111", "[::1]:50111"]
        {
            assert!(decode_lan_room_beacon(&packet, addr.parse().unwrap()).is_none(), "{addr}");
        }
        let source = "169.254.1.20:50111".parse().unwrap();
        assert!(decode_lan_room_beacon(&packet, source).is_some());
        let mut too_big = packet.clone();
        too_big.resize(LAN_ROOM_BEACON_MAX_BYTES + 1, b' ');
        assert!(decode_lan_room_beacon(&too_big, source).is_none());
        let mut legacy_packet = PKT_LAN_BEACON.to_vec();
        let mut legacy = serde_json::to_value(&beacon).unwrap();
        legacy.as_object_mut().unwrap().remove("visible");
        legacy_packet.extend(serde_json::to_vec(&legacy).unwrap());
        assert!(decode_lan_room_beacon(&legacy_packet, source).is_none(), "legacy host did not opt in");
        let mut invalid = beacon.clone();
        invalid.visible = false;
        assert!(decode_lan_room_beacon(&beacon_packet(&invalid), source).is_none());
        invalid = beacon.clone();
        invalid.player_count = 3;
        assert!(decode_lan_room_beacon(&beacon_packet(&invalid), source).is_none());
        invalid = beacon.clone();
        invalid.proto_version = COOP_PROTO_VERSION.wrapping_add(1);
        assert!(decode_lan_room_beacon(&beacon_packet(&invalid), source).is_none());
        invalid = beacon;
        invalid.host_name = "a\n\u{202e}lie".into();
        invalid.room_name = "近".repeat(49);
        let safe = decode_lan_room_beacon(&beacon_packet(&invalid), source).unwrap();
        assert_eq!(safe.host_name, "alie");
        assert_eq!(safe.room_name.chars().count(), 48);
    }

    #[test]
    fn lan_scanner_is_inert_until_explicitly_opened_and_caps_cached_beacons() {
        let mut scan = LanRoomScanner::new();
        assert!(!scan.poll());
        assert!(!scan.is_searching());
        let time = Instant::now() - LAN_ROOM_TTL;
        for port in 49000..49050 {
            let mut beacon = sample_lan_beacon();
            beacon.host_addr.set_port(port);
            scan.remember(beacon, time);
        }
        assert_eq!(scan.active_rooms().len(), LAN_ROOMS_MAX);
        assert!(!scan.poll());
        assert!(scan.active_rooms().is_empty());
        scan.remember(sample_lan_beacon(), Instant::now());
        scan.stop();
        assert!(!scan.poll());
        assert!(scan.active_rooms().is_empty());
    }

    #[test]
    fn lan_beacon_uses_reachable_source_address_with_original_room_port() {
        let mut advertised = sample_lan_beacon();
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
        exercise_room(false, false, false, false);
    }

    #[test]
    fn host_review_blocks_room_access_until_explicit_approval() {
        exercise_room(true, false, false, false);
    }

    #[test]
    fn exact_automatic_mod_transfer_uses_admitted_encrypted_room_and_ticket() {
        exercise_room(true, true, false, false);
    }

    #[test]
    fn opted_in_encrypted_room_admits_guests_missing_host_mods_when_review_is_disabled() {
        exercise_room(false, true, false, false);
    }

    #[test]
    fn cancelled_auto_request_can_be_retried_in_the_same_room() {
        exercise_room(true, true, true, false);
    }

    #[test]
    fn loopback_guest_recovers_first_lost_admission_and_connects_only_once() {
        exercise_room(false, false, false, true);
        exercise_room(true, false, false, true);
    }

    #[test]
    fn auto_cancel_matches_ticket_offer_and_crypto_fingerprint() {
        let offer = AutoModOffer { unique_id: "test.Example".into(), version: "1.0.0".into(), sha256: "a".repeat(64) };
        let other = AutoModOffer { sha256: "b".repeat(64), ..offer.clone() };
        let request = |ticket, offer: &AutoModOffer| AutoFileRequest { ticket, offer: offer.clone() };
        let mut host = PeerSession::new("127.0.0.1:3000".parse().unwrap(), true, Vec::new());
        host.accept_auto_cancel(request(3, &offer), "fp3");
        assert!(host.was_auto_cancelled(&request(3, &offer), "fp3"));
        assert!(!host.was_auto_cancelled(&request(3, &offer), "fp2"));
        assert!(!host.was_auto_cancelled(&request(3, &other), "fp3"));
        assert!(!host.was_auto_cancelled(&request(2, &offer), "fp3"));

        let now = Instant::now();
        host.auto_ticket = 4;
        host.auto_send = Some(AutoSend {
            request: request(4, &offer), packing: Some(Arc::new(())), fingerprint: "fp4".into(), deadline: now + AUTO_TRANSFER_TTL,
            idle_deadline: now + AUTO_IDLE_TTL, next_send: now, next_index: 0, bytes: Some(vec![0x01]),
        });
        host.accept_auto_cancel(request(4, &other), "fp4");
        host.accept_auto_cancel(request(4, &offer), "fp3");
        host.accept_auto_cancel(request(3, &offer), "fp4");
        assert!(host.auto_send.is_some());
        host.accept_auto_cancel(request(4, &offer), "fp4");
        assert!(host.auto_send.is_none());
    }

    fn auto_cancel_loopback() -> (PeerSession, PeerSession, GameSocket, GameSocket, AutoModOffer) {
        let (mut host, mut guest) = encrypted_peers();
        let hs = UdpSocket::bind("127.0.0.1:0").unwrap();
        let gs = UdpSocket::bind("127.0.0.1:0").unwrap();
        hs.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        host.addr = gs.local_addr().unwrap();
        guest.addr = hs.local_addr().unwrap();
        let admit = host.admit_on_host(Instant::now(), "approved").unwrap();
        assert_eq!(guest.receive_guest_admission(&admit[4..]), Some(true));
        let offer = AutoModOffer {
            unique_id: "test.Mod".into(), version: "1.0".into(), sha256: "a".repeat(64),
        };
        guest.auto_offers = Some((guest.auto_fingerprint().unwrap().into(), vec![offer.clone()]));
        guest.auto_offers_emitted = true;
        (host, guest, GameSocket::System(hs), GameSocket::System(gs), offer)
    }

    #[test]
    fn lost_auto_cancel_releases_only_its_own_ticket_on_loopback() {
        let (mut host, mut guest, hs, gs, offer) = auto_cancel_loopback();
        let (tx, events) = mpsc::channel();
        let peer = host.addr;
        let receive = |tag: &[u8; 4]| {
            let mut buf = [0; 1024];
            let (n, from) = hs.receive(&mut buf).unwrap().expect("expected loopback packet");
            assert_eq!(from, peer);
            assert_eq!(&buf[..4], tag);
            buf[..n].to_vec()
        };
        let deliver = |host: &mut PeerSession, packet: &[u8]| {
            host.receive_auto_sync(&packet[..4], &packet[4..], true, Some(std::slice::from_ref(&offer)), &hs, &tx);
        };
        let host_snapshot = host.snapshot();
        let requested = |ticket| match events.try_recv() {
            Ok(P2pEvent::AutoModRequested(job)) => {
                assert_eq!((job.peer, &job.offer, job.ticket), (peer, &offer, ticket));
                assert!(job.admitted_by(&host_snapshot));
                job
            }
            _ => panic!("expected a host pack request"),
        };

        assert!(guest.request_auto_file(&offer));
        guest.poll_auto_sync(false, &gs, &tx, Instant::now());
        deliver(&mut host, &receive(PKT_AUTO_REQ));
        let first = requested(1);
        guest.cancel_auto_pull(&offer, &gs);
        assert!(guest.auto_pull.is_none());
        let held = receive(PKT_AUTO_CANCEL); // Withhold the first sealed cancellation.
        let first_due = guest.auto_cancel_retries.front().unwrap().next_at;
        let start = first_due - AUTO_CANCEL_RETRY_DELAYS[0];

        // Drive a logical clock: request #2 immediately, without any sleeps.
        assert!(guest.request_auto_file(&offer));
        guest.auto_pull.as_mut().unwrap().next_retry = start;
        guest.poll_auto_sync(false, &gs, &tx, start);
        deliver(&mut host, &receive(PKT_AUTO_REQ));
        assert_eq!(host.auto_send.as_ref().unwrap().request.ticket, 1);
        assert!(events.try_recv().is_err(), "must not replace an active transfer");

        guest.poll_auto_sync(false, &gs, &tx, first_due);
        let repeat = receive(PKT_AUTO_CANCEL);
        assert_ne!(&held[4..12], &repeat[4..12], "retry must use a fresh nonce");
        deliver(&mut host, &repeat);
        assert!(host.auto_send.is_none());
        let second_due = first_due + AUTO_CANCEL_RETRY_DELAYS[1];
        guest.poll_auto_sync(false, &gs, &tx, second_due);
        let late = receive(PKT_AUTO_CANCEL);
        assert!(guest.auto_cancel_retries.is_empty());
        guest.poll_auto_sync(false, &gs, &tx, start + AUTO_REQUEST_RETRY);
        deliver(&mut host, &receive(PKT_AUTO_REQ));
        let second = requested(2);
        assert!(!first.pending());
        // Both cancellations are still authentic, but refer to ticket #1.
        for packet in [held, late] {
            let mut cipher = host.cipher.clone().unwrap();
            let raw = cipher.open_packet(PKT_AUTO_CANCEL, &packet[4..]).unwrap();
            let request: AutoFileRequest = serde_json::from_slice(&raw).unwrap();
            assert_eq!(request, AutoFileRequest { ticket: 1, offer: offer.clone() });
            deliver(&mut host, &packet);
            assert_eq!(host.auto_send.as_ref().unwrap().request.ticket, 2);
            assert!(host.cipher.as_mut().unwrap().open_packet(PKT_AUTO_CANCEL, &packet[4..]).is_none());
        }
        // Results already queued just before a cancellation may still
        // reach the worker, even if the UI has discarded its first job.
        let mut old_session = second.clone();
        old_session.cipher_epoch = old_session.cipher_epoch.wrapping_add(1);
        let mut wrong_ticket = second.clone();
        wrong_ticket.ticket = first.ticket;
        let mut wrong_offer = second.clone();
        wrong_offer.offer.sha256 = "b".repeat(64);
        let mut old_lease = second.clone();
        old_lease.lease = first.lease.clone();
        for stale in [first, old_session, wrong_ticket, wrong_offer, old_lease] {
            for bytes in [Some(vec![0xfa]), None] {
                host.finish_auto_pack(stale.clone(), bytes, &hs, &tx);
                assert!(second.pending() && host.auto_send.as_ref().unwrap().bytes.is_none());
                assert!(host.auto_refused.is_none() && events.try_recv().is_err());
            }
        }
        host.admitted = false;
        host.finish_auto_pack(second.clone(), None, &hs, &tx);
        assert!(second.pending() && host.auto_refused.is_none());
        host.admitted = true;
        host.finish_auto_pack(second.clone(), Some(vec![1]), &hs, &tx);
        assert!(!second.pending());
        host.finish_auto_pack(second, None, &hs, &tx);
        assert_eq!(host.auto_send.as_ref().unwrap().bytes.as_deref(), Some(&[1][..]));
        assert!(events.try_recv().is_err());
    }

    #[test]
    fn auto_cancel_repeats_are_bounded_and_do_not_follow_a_new_session() {
        let (_host, mut guest, _hs, gs, offer) = auto_cancel_loopback();
        let enqueue = |guest: &mut PeerSession| {
            assert!(guest.request_auto_file(&offer));
            guest.cancel_auto_pull(&offer, &gs);
            guest.auto_cancel_retries.back().unwrap().next_at
        };
        for _ in 0..AUTO_CANCEL_RETRY_CAP + 2 { enqueue(&mut guest); }
        assert_eq!(guest.auto_cancel_retries.len(), AUTO_CANCEL_RETRY_CAP);
        let expires = guest.auto_cancel_retries.back().unwrap().stop_at;
        assert!(guest.next_auto_cancel_retry(expires).is_none());
        assert!(guest.auto_cancel_retries.is_empty());

        let due = enqueue(&mut guest);
        guest.set_handshake_cipher(guest.cipher.clone().unwrap());
        assert!(guest.auto_cancel_retries.is_empty());
        assert!(guest.next_auto_cancel_retry(due).is_none());
        let due = enqueue(&mut guest);
        guest.save_epoch = guest.save_epoch.wrapping_add(1).max(1);
        assert!(guest.next_auto_cancel_retry(due).is_none());
        let due = enqueue(&mut guest);
        let original = guest.addr;
        guest.addr.set_port(0);
        assert!(guest.next_auto_cancel_retry(due).is_none());
        guest.addr = original;
        let due = enqueue(&mut guest);
        guest.admitted = false;
        assert!(guest.next_auto_cancel_retry(due).is_none());
        guest.admitted = true;
        assert!(guest.auto_cancel_retries.is_empty());
        let due = enqueue(&mut guest);
        guest.encrypt_active = false;
        assert!(guest.next_auto_cancel_retry(due).is_none());
        assert!(guest.auto_cancel_retries.is_empty());
    }

    #[test]
    fn auto_mod_offer_wire_still_decodes_as_an_old_mod_summary() {
        let offer = AutoModOffer { unique_id: "test.mod".into(), version: "1.0.0".into(), sha256: "a".repeat(64) };
        let legacy = PeerModSummary {
            unique_id: "Test.Mod".into(), name: "Test".into(), version: offer.version.clone(),
            nexus_id: None, content_hash: "legacy-content-hash".into(),
        };
        let encoded = serde_json::to_vec(&WireModSummary {
            summary: legacy, transfer_hash: Some(offer.sha256.clone()), transfer_version: Some(offer.version.clone()), auto_sync: true,
        }).unwrap();
        let old = serde_json::from_slice::<PeerModSummary>(&encoded).unwrap();
        assert_eq!(old.content_hash, "legacy-content-hash");
        assert_eq!(old.unique_id, "Test.Mod");
        assert_eq!(pin_local_auto_offers(&[old], vec![offer.clone()]), vec![offer.clone()]);
        assert_eq!(serde_json::from_slice::<WireModSummary>(&encoded).unwrap().offer(), Some(offer));
    }

    #[test]
    fn auto_chunk_size_and_ticket_are_bounded() {
        let frame = |ticket: u64, index: u32, total: u32, length: usize| {
            let mut data = Vec::new();
            data.extend_from_slice(&ticket.to_be_bytes());
            data.extend_from_slice(&index.to_be_bytes());
            data.extend_from_slice(&total.to_be_bytes());
            data.extend(std::iter::repeat_n(0, length));
            data
        };
        assert!(auto_chunk(&frame(1, 0, 2, CHUNK_SIZE)).is_some());
        assert!(auto_chunk(&frame(1, 1, 2, 1)).is_some());
        assert!(auto_chunk(&frame(0, 0, 1, 1)).is_none());
        assert!(auto_chunk(&frame(1, 0, 2, 1)).is_none());
        assert!(auto_chunk(&frame(1, 2, 2, CHUNK_SIZE)).is_none());
        assert!(auto_chunk(&frame(1, 0, MAX_RECV_FILE_CHUNKS + 1, CHUNK_SIZE)).is_none());
        assert!(auto_chunk(&frame(1, 0, 1, CHUNK_SIZE + 1)).is_none());
    }

    #[test]
    fn path_proof_pins_session_hello_and_ack_even_if_ack_arrives_first() {
        let host_key = CoopKeypair::generate().unwrap();
        let guest_key = CoopKeypair::generate().unwrap();
        let other = CoopKeypair::generate().unwrap();
        let host_hello = HandshakeHello {
            proto_version: COOP_PROTO_VERSION, app_version: "test".into(), smapi_version: "4.3".into(),
            game_version: "1.6".into(), display_name: "Host".into(), platform: "fixture".into(),
            transport: CoopTransportMode::StunP2p, session_mode: CoopSessionMode::Duo,
            x25519_pub: host_key.public, cipher_suite: CIPHER_SUITE_NAME.into(), encrypt_traffic: true,
            mod_count: 0, mods_digest: "fixture".into(), auto_mod_sync: false, auto_sync_capable: false,
        };
        let guest_hello = HandshakeHello {
            display_name: "Guest".into(), x25519_pub: guest_key.public, ..host_hello.clone()
        };
        let mut guest = PeerSession::new(([127, 0, 0, 1], 3000).into(), false, Vec::new());
        guest.expected_host = Some(host_key.public);
        let ack = |key: &CoopKeypair, hello: &HandshakeHello| {
            let mut host = PeerSession::new(([127, 0, 0, 1], 3001).into(), true, Vec::new());
            let packet = host.receive_peer_hello(guest_hello.clone(), hello, key, true).0.unwrap();
            serde_json::from_slice::<HandshakeAck>(&packet[4..]).unwrap()
        };
        let wrong = HandshakeHello { x25519_pub: other.public, ..host_hello.clone() };
        // A valid ACK for another host key is not valid for this invitation.
        assert_eq!(guest.receive_peer_ack(ack(&other, &wrong), &guest_hello, &guest_key, false), (None, false));
        for changed in [
            wrong,
            HandshakeHello { encrypt_traffic: false, ..host_hello.clone() },
            HandshakeHello { transport: CoopTransportMode::Lan, ..host_hello.clone() },
            HandshakeHello { cipher_suite: "different".into(), ..host_hello.clone() },
        ] {
            assert_eq!(guest.receive_peer_hello(changed, &guest_hello, &guest_key, false), (None, false));
            assert!(guest.cipher.is_none() && guest.remote_hello.is_none());
        }
        let valid = ack(&host_key, &host_hello);
        assert!(guest.receive_peer_ack(valid, &guest_hello, &guest_key, false).1);
        assert!(guest.crypto_confirmed && guest.encrypt_active);
        assert_eq!(guest.remote_hello, Some(host_hello));
        assert!(!guest.can_share_room(), "only host admission may grant room access");
    }

    #[test]
    fn late_handshake_packets_preserve_pinned_identity_counters_and_admission_retry() {
        fn hello(public: [u8; 32], name: &str) -> HandshakeHello {
            HandshakeHello {
                proto_version: COOP_PROTO_VERSION, app_version: "test".into(), smapi_version: "test".into(),
                game_version: "1.6".into(), display_name: name.into(), platform: "fixture".into(),
                transport: CoopTransportMode::Tailscale, session_mode: CoopSessionMode::Duo,
                x25519_pub: public, cipher_suite: CIPHER_SUITE_NAME.into(), encrypt_traffic: true,
                mod_count: 0, mods_digest: "fixture".into(), auto_mod_sync: false, auto_sync_capable: false,
            }
        }
        let host_key = CoopKeypair::generate().unwrap();
        let guest_key = CoopKeypair::generate().unwrap();
        let local = hello(host_key.public, "Host");
        let remote = hello(guest_key.public, "Guest");
        let mut host = PeerSession::new("127.0.0.1:3001".parse().unwrap(), true, Vec::new());
        let mut guest = PeerSession::new("127.0.0.1:3000".parse().unwrap(), false, Vec::new());

        let (host_ack, seeded) = host.receive_peer_hello(remote.clone(), &local, &host_key, true);
        assert!(seeded);
        let host_ack = host_ack.unwrap();
        // A valid ACK may legitimately arrive before the corresponding HELLO.
        let decoded = serde_json::from_slice::<HandshakeAck>(&host_ack[4..]).unwrap();
        let (guest_ack, guest_confirmed) = guest.receive_peer_ack(decoded, &remote, &guest_key, false);
        assert!(guest_confirmed && guest.crypto_confirmed);
        let guest_ack = guest_ack.unwrap();
        let valid_ack = serde_json::from_slice::<HandshakeAck>(&guest_ack[4..]).unwrap();
        let mut changed = valid_ack.clone();
        changed.hello.display_name = "Unexpected identity".into();
        changed.hello.encrypt_traffic = false;
        assert_eq!(host.receive_peer_ack(changed.clone(), &local, &host_key, true), (None, false));
        assert!(!host.crypto_confirmed);
        assert_eq!(host.receive_peer_ack(valid_ack, &local, &host_key, true).1, true);

        let accepted = guest.seal_or_plain(PKT_DATA, b"prior encrypted packet");
        assert!(host.open_or_plain(PKT_DATA, &accepted[4..]).is_some());
        let now = Instant::now();
        let first_admission = host.admit_on_host(now, "host approved").unwrap();

        let (reply, metadata_changed) = host.receive_peer_hello(remote.clone(), &local, &host_key, true);
        assert_eq!(reply.as_deref(), Some(host_ack.as_slice()));
        assert!(!metadata_changed);
        assert_eq!(host.receive_peer_hello(changed.hello.clone(), &local, &host_key, true), (None, false));
        assert_eq!(host.receive_peer_ack(changed, &local, &host_key, true), (None, false));
        assert_eq!(host.remote_hello, Some(remote));
        assert!(host.crypto_confirmed && host.encrypt_active && host.admitted);
        assert!(host.open_or_plain(PKT_DATA, &accepted[4..]).is_none(), "late HELLO must not reset replay state");

        let resend = host.next_admission_retry(now + ADMISSION_RETRY_INTERVAL).unwrap();
        assert_ne!(first_admission, resend);
        assert_eq!(guest.receive_guest_admission(&resend[4..]), Some(true));
    }

    fn encrypted_peers() -> (PeerSession, PeerSession) {
        let host_key = CoopKeypair::generate().unwrap();
        let guest_key = CoopKeypair::generate().unwrap();
        let mut host = PeerSession::new("127.0.0.1:3001".parse().unwrap(), true, Vec::new());
        let mut guest = PeerSession::new("127.0.0.1:3000".parse().unwrap(), false, Vec::new());
        host.set_handshake_cipher(CoopSessionCipher::derive(&host_key, &guest_key.public, true).unwrap());
        guest.set_handshake_cipher(CoopSessionCipher::derive(&guest_key, &host_key.public, false).unwrap());
        for p in [&mut host, &mut guest] {
            p.crypto_confirmed = true;
            p.encrypt_active = true;
            p.crypto_check.status = CheckStatus::Pass;
            p.version_check.status = CheckStatus::Pass;
        }
        (host, guest)
    }

    #[test]
    fn launch_frames_expire_and_do_not_follow_address_reuse_or_readmission() {
        let (mut peer, _) = encrypted_peers();
        let epoch = peer.snapshot().cipher_epoch;
        let now = Instant::now();
        let until = now + Duration::from_secs(1);
        assert!(!peer.accepts_launch(epoch, until, now));
        peer.admitted = true;
        assert!(peer.accepts_launch(epoch, until, now));
        assert!(!peer.accepts_launch(epoch, until, until));
        peer.version_check.status = CheckStatus::Fail;
        assert!(!peer.accepts_launch(epoch, until, now));
        peer.version_check.status = CheckStatus::Pass;
        peer.set_handshake_cipher(peer.cipher.clone().unwrap());
        assert!(!peer.accepts_launch(epoch, until, now));
    }

    #[test]
    fn launch_notice_recovers_lost_request_and_receipt_once_on_loopback() {
        use crate::coop_hub::{CoopHubMessage, CoopHubRuntime};
        use crate::p2p::save_transfer::tests::endpoint;
        #[track_caller]
        fn next<T>(handle: &P2pTunnelHandle, phase: &str, pick: impl Fn(P2pEvent) -> Option<T>) -> T {
            let end = Instant::now() + Duration::from_secs(6);
            loop {
                let event = handle.rx.recv_timeout(end.saturating_duration_since(Instant::now()))
                    .unwrap_or_else(|error| panic!("{phase}: {error}"));
                match &event {
                    P2pEvent::Failed(reason) | P2pEvent::PeerTimedOut { reason, .. }
                    | P2pEvent::PeerDisconnected { reason, .. } => panic!("{phase}: {reason}"),
                    _ => {}
                }
                if let Some(value) = pick(event) { return value; }
            }
        }
        let (host, h) = endpoint(P2pRole::Host);
        let (guest, g) = endpoint(P2pRole::Guest);
        let mut owner = CoopHubRuntime::default();
        let mut visitor = CoopHubRuntime::default();
        guest.add_peer(h);
        next(&host, "host waiting for guest inventory", |ev| match ev {
            P2pEvent::PeerUpdated(p) if p.crypto_check.status == CheckStatus::Pass
                && p.remote_mods.is_some() => Some(()),
            _ => None,
        });
        host.approve_peer(g);
        let admitted = |ev| match ev {
            P2pEvent::PeerUpdated(p) if p.can_share_room() => Some(p),
            _ => None,
        };
        assert!(owner.admit_room_peer(P2pRole::Host, &next(&host, "host approval", admitted)));
        assert!(visitor.admit_room_peer(P2pRole::Guest, &next(&guest, "guest admission", admitted)));

        // Admission above is real loopback UDP. This loss script consumes both
        // retries, so another OS datagram loss would stall the simulated clock.
        // Take each sealed frame at send_to, drop exactly the two scripted ones,
        // and hand the others to the peer's normal receive/decrypt path.
        let seal = |handle: &P2pTunnelHandle, to, frame: crate::coop_hub::LaunchFrame| {
            assert_eq!(frame.peer, to);
            let (capture, rx) = mpsc::channel();
            handle.cmd_tx.send(P2pCommand::DropNextHubFrame(capture)).unwrap();
            handle.send_launch_frame(frame);
            rx.recv_timeout(Duration::from_secs(3))
                .unwrap_or_else(|error| panic!("sealing launch frame for {to}: {error}"))
        };
        let notice = |ev| match ev {
            P2pEvent::HubPayload { peer, payload } => Some((peer, CoopHubMessage::decode(&payload).unwrap())),
            _ => None,
        };
        let start = Instant::now();
        owner.begin_host_notice(7, start);
        let lost = seal(&host, g, owner.poll_launch_frames(P2pRole::Host, Some(7), start).pop().unwrap());
        for ms in [500, 2000] {
            let now = start + Duration::from_millis(ms);
            let packet = seal(&host, g, owner.poll_launch_frames(P2pRole::Host, Some(7), now).pop().unwrap());
            assert_ne!(packet, lost, "each retry must use a fresh envelope");
            guest.cmd_tx.send(P2pCommand::DeliverHubFrame(h, packet)).unwrap();
            let phase = if ms == 500 { "first notice retry" } else { "retry after lost receipt" };
            let (from, msg) = next(&guest, phase, notice);
            assert_eq!(from, h);
            visitor.receive_room_message(P2pRole::Guest, from, msg);
            assert_eq!(visitor.take_recent_host_launch(), (ms == 500).then_some(h));
            let ack = visitor.poll_launch_frames(P2pRole::Guest, None, Instant::now()).pop().unwrap();
            let receipt = seal(&guest, h, ack);
            if ms != 500 {
                host.cmd_tx.send(P2pCommand::DeliverHubFrame(g, receipt)).unwrap();
            }
        }
        let (from, ack) = next(&host, "host waiting for second receipt", notice);
        assert_eq!(from, g);
        owner.receive_room_message(P2pRole::Host, from, ack);
        let done = owner.host_notice_progress(start + Duration::from_secs(6)).unwrap();
        assert_eq!(done.received, 1);
        assert!(!done.can_retry);
        assert!(!owner.room_snapshot(true).iter().any(|msg| matches!(
            msg, CoopHubMessage::RoomStartRequested { .. } | CoopHubMessage::RoomStartReceived { .. }
        )));
    }

    #[test]
    fn shopping_retry_is_one_identical_session_bound_frame_only() {
        use crate::coop_hub::CoopHubMessage;
        let now = Instant::now();
        let due = now + SHOPPING_RETRY_DELAY;
        let (mut host, mut guest) = encrypted_peers();
        let edit = |key: &str| CoopHubMessage::ShoppingCheckSync {
            item_key: key.into(), checked: true, by: "Guest".into(), updated_at_ms: 123,
        }.encode().unwrap();
        let payload = edit("Tulip");
        assert!(guest.seal_hub_update(&payload, now).is_none());
        guest.admitted = true;
        host.admitted = true;
        let original = guest.seal_hub_update(&payload, now).unwrap();
        assert!(guest.next_shopping_retry(now).is_none());
        let copy = guest.next_shopping_retry(due).unwrap();
        assert_eq!(original, copy);
        assert!(guest.next_shopping_retry(due).is_none());
        assert!(host.open_or_plain(PKT_DATA, &original[4..]).is_some());
        assert!(host.open_or_plain(PKT_DATA, &copy[4..]).is_none());

        let launch = CoopHubMessage::RoomStartRequested { sequence: 1 }.encode().unwrap();
        guest.seal_hub_update(&launch, now).unwrap();
        guest.seal_hub_update(&edit(&"x".repeat(1400)), now).unwrap();
        assert!(guest.shopping_retries.is_empty());
        for _ in 0..20 { guest.seal_hub_update(&payload, now).unwrap(); }
        assert_eq!(guest.shopping_retries.len(), SHOPPING_RETRY_CAP);
        assert!(guest.next_shopping_retry(now + Duration::from_secs(1)).is_none());
        guest.set_handshake_cipher(guest.cipher.clone().unwrap());
        assert!(guest.shopping_retries.is_empty());
        guest.seal_hub_update(&payload, now).unwrap();
        guest.addr.set_port(3009);
        assert!(guest.next_shopping_retry(due).is_none());
        guest.seal_hub_update(&payload, now).unwrap();
        guest.admitted = false;
        assert!(guest.next_shopping_retry(due).is_none());
        assert!(guest.shopping_retries.is_empty());
    }

    #[test]
    fn admission_retries_are_fresh_bounded_and_never_reopen_terminal_guest_state() {
        let now = Instant::now();
        let (mut host, mut guest) = encrypted_peers();
        let dropped = host.admit_on_host(now, "test only").unwrap();
        assert_eq!(&dropped[..4], PKT_ADMIT);
        assert!(!guest.admitted);
        assert!(host.next_admission_retry(now).is_none());
        // Large room snapshots can move the receive window past the first
        // lost frame. A fresh retry must still decrypt and admit once.
        for _ in 0..70 {
            let payload = host.seal_or_plain(PKT_DATA, b"room fixture");
            assert!(guest.open_or_plain(PKT_DATA, &payload[4..]).is_some());
        }
        assert!(guest.receive_guest_admission(&dropped[4..]).is_none());
        let retry = host.next_admission_retry(now + ADMISSION_RETRY_INTERVAL).unwrap();
        assert_ne!(retry, dropped);
        assert_eq!(guest.receive_guest_admission(&retry[4..]), Some(true));
        let extra = host.next_admission_retry(now + ADMISSION_RETRY_INTERVAL * 2).unwrap();
        assert_eq!(guest.receive_guest_admission(&extra[4..]), None);
        let rejection = serde_json::to_vec(&HandshakeAdmit { admitted: false, reason: "fixture denial".into() }).unwrap();
        let negative = host.seal_or_plain(PKT_ADMIT, &rejection);
        assert_eq!(guest.receive_guest_admission(&negative[4..]), Some(false));
        let delayed = host.next_admission_retry(now + ADMISSION_RETRY_INTERVAL * 3).unwrap();
        assert_eq!(guest.receive_guest_admission(&delayed[4..]), None);
        assert!(!guest.admitted && guest.rejected_reason.is_some());
        assert!(host.next_admission_retry(now + ADMISSION_RETRY_WINDOW).is_none());

        // Lose every decision during a 2.5s outage. The first delayed
        // retry recovers exactly once; even a silent guest has a hard cap.
        let (mut host, mut guest) = encrypted_peers();
        host.admit_on_host(now, "bounded test").unwrap();
        let mut due = now;
        for delay in ADMISSION_RETRY_DELAYS {
            due += delay;
            assert!(host.next_admission_retry(due - Duration::from_millis(1)).is_none());
            let packet = host.next_admission_retry(due).unwrap();
            if due >= now + Duration::from_millis(2500) {
                let expected = (!guest.admitted).then_some(true);
                assert_eq!(guest.receive_guest_admission(&packet[4..]), expected);
            }
        }
        assert!(guest.admitted && host.admission_retry.is_none());
        assert!(host.next_admission_retry(due + Duration::from_secs(1)).is_none());

        let (mut host, _) = encrypted_peers();
        host.admit_on_host(now, "address change").unwrap();
        host.addr = "127.0.0.1:3002".parse().unwrap();
        assert!(host.next_admission_retry(now + ADMISSION_RETRY_INTERVAL).is_none());
        assert!(host.admission_retry.is_none());

        let (mut host, _) = encrypted_peers();
        host.admit_on_host(now, "trust ends after removal").unwrap();
        host.admitted = false;
        assert!(host.next_admission_retry(now + ADMISSION_RETRY_INTERVAL).is_none());
        let (mut host, _) = encrypted_peers();
        host.admit_on_host(now, "do not cross key changes").unwrap();
        host.set_handshake_cipher(host.cipher.clone().unwrap());
        assert!(host.next_admission_retry(now + ADMISSION_RETRY_INTERVAL).is_none());

        let (mut plain, _) = encrypted_peers();
        plain.encrypt_active = false;
        assert!(plain.admit_on_host(now, "legacy decision remains one-shot").is_some());
        assert!(plain.next_admission_retry(now + ADMISSION_RETRY_INTERVAL).is_none());
    }

    fn exercise_room(require_host_approval: bool, automatic: bool, cancel_first_request: bool, drop_first_admission: bool) {
        struct Stop(P2pTunnelHandle);
        impl Drop for Stop {
            fn drop(&mut self) { self.0.stop(); }
        }

        fn connect_worker(role: P2pRole, require_host_approval: bool, offer: Option<&AutoModOffer>) -> Stop {
            let local_mods = offer.into_iter().map(|offer| PeerModSummary {
                unique_id: "Test.Example".into(), name: "Synthetic mod".into(),
                version: offer.version.clone(), nexus_id: None, content_hash: "example".into(),
            }).collect();
            let host_offers = (role == P2pRole::Host).then(|| offer.cloned().map(|offer| vec![offer])).flatten();
            Stop(start_coop_session_with_auto_sync(CoopStartConfig {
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
                advertise_lan_room: false,
                local_mods,
            }, host_offers))
        }

        #[track_caller]
        fn event<T>(handle: &P2pTunnelHandle, find: impl Fn(P2pEvent) -> Option<T>) -> T {
            event_until(handle, Instant::now() + Duration::from_secs(4), find)
        }

        #[track_caller]
        fn event_until<T>(handle: &P2pTunnelHandle, deadline: Instant, find: impl Fn(P2pEvent) -> Option<T>) -> T {
            loop {
                let evt = handle.rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                    .expect("timed out waiting for loopback co-op event");
                if let P2pEvent::Failed(err) = &evt { panic!("loopback worker failed: {err}"); }
                if let Some(result) = find(evt) { return result; }
            }
        }

        let offer = automatic.then(|| AutoModOffer {
            unique_id: "test.example".into(), version: "1.0.0".into(), sha256: "a".repeat(64),
        });
        let host = connect_worker(P2pRole::Host, require_host_approval, offer.as_ref());
        let guest = connect_worker(P2pRole::Guest, false, None);
        let host_addr = event(&host.0, |e| match e {
            P2pEvent::EndpointReady { bind_addr, .. } => Some(bind_addr),
            _ => None,
        });
        let guest_addr = event(&guest.0, |e| match e {
            P2pEvent::EndpointReady { bind_addr, .. } => Some(bind_addr),
            _ => None,
        });

        struct TestForwarder {
            stop: Arc<AtomicBool>,
            positive_packets: Arc<std::sync::atomic::AtomicUsize>,
            shopping: Receiver<Vec<u8>>,
            _thread: Option<std::thread::JoinHandle<()>>,
        }
        impl Drop for TestForwarder {
            fn drop(&mut self) {
                self.stop.store(true, Ordering::Relaxed);
                let _ = self._thread.take().unwrap().join();
            }
        }
        let (forwarder, host_addr, guest_addr) = if drop_first_admission {
            let relay = UdpSocket::bind("127.0.0.1:0").unwrap();
            relay.set_read_timeout(Some(Duration::from_millis(30))).unwrap();
            let front = relay.local_addr().unwrap();
            let stop = Arc::new(AtomicBool::new(false));
            let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let (stop_signal, counter) = (stop.clone(), count.clone());
            let (report, shopping) = mpsc::channel();
            let thread = std::thread::spawn(move || {
                let mut buf = [0; 65_535];
                let mut original_hello: Option<Vec<u8>> = None;
                let mut dropped_departure = false;
                while !stop_signal.load(Ordering::Relaxed) {
                    let Ok((n, src)) = relay.recv_from(&mut buf) else { continue; };
                    if src == host_addr {
                        // A successful send does not guarantee UDP delivery,
                        // particularly when the sender closes immediately.
                        if buf[..n].starts_with(PKT_BYE) && !dropped_departure {
                            dropped_departure = true;
                            continue;
                        }
                        if buf[..n].starts_with(PKT_ADMIT) && counter.fetch_add(1, Ordering::Relaxed) == 0 {
                            // One genuine handshake retry may arrive late.
                            // It must repair the ACK without resetting the host.
                            if let Some(hello) = original_hello.as_deref() {
                                let _ = relay.send_to(hello, host_addr);
                            }
                            continue; // Drop only the first positive decision.
                        }
                        let _ = relay.send_to(&buf[..n], guest_addr);
                    } else if src == guest_addr {
                        if buf[..n].starts_with(PKT_DATA) {
                            // Forward every actual datagram, including any unexpected duplicates.
                            relay.send_to(&buf[..n], host_addr).expect("relay could not forward shopping retry");
                            let _ = report.send(buf[..n].to_vec());
                            continue;
                        }
                        if buf[..n].starts_with(PKT_HELLO) {
                            original_hello = Some(buf[..n].to_vec());
                        } else if original_hello.is_none() && buf[..n].starts_with(PKT_HELLO_ACK) {
                            if let Ok(ack) = serde_json::from_slice::<HandshakeAck>(&buf[4..n]) {
                                let mut fixture = PKT_HELLO.to_vec();
                                fixture.extend(serde_json::to_vec(&ack.hello).unwrap());
                                original_hello = Some(fixture);
                            }
                        }
                        let _ = relay.send_to(&buf[..n], host_addr);
                    }
                }
            });
            (Some(TestForwarder { stop, positive_packets: count, shopping, _thread: Some(thread) }), front, front)
        } else {
            (None, host_addr, guest_addr)
        };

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

        if let Some(forwarder) = &forwarder {
            let deadline = Instant::now() + ADMISSION_RETRY_INTERVAL * 3;
            let mut connected_count = 0;
            while let Ok(e) = guest.0.rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                if matches!(e, P2pEvent::Connected { peer, .. } if peer == host_addr) {
                    connected_count += 1;
                }
                if Instant::now() >= deadline { break; }
            }
            assert!(forwarder.positive_packets.load(Ordering::Relaxed) >= 3);
            assert_eq!(connected_count, 1);
        }

        if let Some(offer) = offer {
            let manifest = event(&guest.0, |e| match e {
                P2pEvent::AutoModOffers { peer, offers } if peer == host_addr => Some(offers),
                _ => None,
            });
            assert_eq!(manifest, vec![offer.clone()]);
            assert!(!guest.0.send_auto_sync_progress(host_addr, 101));
            assert!(guest.0.send_auto_sync_progress(host_addr, 75));
            event(&host.0, |e| match e {
                P2pEvent::AutoModProgress { peer, percent: 75 } if peer == guest_addr => Some(()),
                _ => None,
            });
            let mut unoffered = offer.clone();
            unoffered.sha256 = "b".repeat(64);
            assert!(guest.0.request_auto_mod(host_addr, unoffered.clone()));
            event(&guest.0, |e| match e {
                P2pEvent::AutoModFailed { peer, offer } if peer == host_addr && offer == unoffered => Some(()),
                _ => None,
            });
            let bytes = vec![0x35; CHUNK_SIZE * 2 + 17];
            // No app-side response can be sent without a live host pack job.
            let unsolicited = AutoPackRequest {
                peer: guest_addr, offer: offer.clone(), cipher_epoch: 1, ticket: 1, lease: std::sync::Weak::new(),
            };
            assert!(!host.0.send_auto_mod(unsolicited.clone(), bytes.clone()));
            assert!(!host.0.reject_auto_mod(unsolicited.clone()));
            host.0.cmd_tx.send(P2pCommand::FinishAutoMod(unsolicited, Some(vec![0xfa]))).unwrap();
            assert!(guest.0.request_auto_mod(host_addr, offer.clone()));
            let requested = |e| match e {
                P2pEvent::AutoModRequested(job) if job.peer == guest_addr => {
                    assert_eq!(job.offer, offer);
                    Some(job)
                }
                P2pEvent::AutoModFailed { .. } => panic!("unexpected host failure"),
                _ => None,
            };
            let mut job = event(&host.0, requested);
            if cancel_first_request {
                assert!(guest.0.cancel_auto_mod(host_addr, &offer));
                assert!(guest.0.request_auto_mod(host_addr, offer.clone()));
                let first = job;
                job = event(&host.0, requested);
                assert_ne!(job.ticket, first.ticket);
                assert_eq!(job.cipher_epoch, first.cipher_epoch);
                assert!(!host.0.reject_auto_mod(first.clone()));
                assert!(!host.0.send_auto_mod(first.clone(), vec![0xfa]));
                // Model a success and failure already passing the sender
                // gate before cancellation, but consumed after request #2.
                for value in [Some(vec![0xfa]), None] {
                    host.0.cmd_tx.send(P2pCommand::FinishAutoMod(first.clone(), value)).unwrap();
                }
                // A stale UI cancel with another fingerprint must not stop
                // the newly requested archive for the same unique ID.
                assert!(guest.0.cancel_auto_mod(host_addr, &unoffered));
            }
            assert!(host.0.send_auto_mod(job, bytes.clone()));
            event(&guest.0, |e| match e {
                P2pEvent::AutoModFailed { .. } => panic!("unexpected guest transfer failure"),
                P2pEvent::AutoModReceived { peer, offer: received, zip_bytes } if peer == host_addr => {
                    assert_eq!(received, offer);
                    assert_eq!(zip_bytes, bytes);
                    Some(())
                }
                _ => None,
            });
            event(&host.0, |e| match e {
                P2pEvent::AutoModFailed { .. } => panic!("stale result produced a false host failure"),
                P2pEvent::AutoModDelivered { peer, offer: delivered } if peer == guest_addr && delivered == offer => Some(()),
                _ => None,
            });
        }

        let msg = crate::coop_hub::CoopHubMessage::ShoppingCheckSync {
            item_key: "Tulip seeds".into(), checked: true, by: "Guest".into(), updated_at_ms: 123,
        };
        // Dropping the first DATA *seen by the relay* discards the only
        // retry if UDP already lost the original on the guest→relay leg.
        // Drop at source after sealing and scheduling, never at the relay.
        let (capture, original) = mpsc::channel();
        if forwarder.is_some() {
            guest.0.cmd_tx.send(P2pCommand::DropNextHubFrame(capture)).unwrap();
        }
        guest.0.send_hub_payload(host_addr, msg.encode().unwrap());
        let deadline = Instant::now() + Duration::from_secs(4);
        if let Some(f) = &forwarder {
            let first = original.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("guest failed to seal initial shopping edit");
            let retry = f.shopping.recv_timeout(deadline.saturating_duration_since(Instant::now()))
                .expect("relay never received and forwarded shopping retry");
            assert_eq!(first, retry, "retry must be the identical sealed frame");
        }
        let (sender, payload) = event_until(&host.0, deadline, |e| match e {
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
        if let Some(f) = &forwarder {
            assert!(f.shopping.try_recv().is_err(), "unexpected extra shopping retry");
            assert!(!host.0.rx.try_iter().any(|e| matches!(e, P2pEvent::HubPayload { .. })),
                "shopping edit was delivered twice");
        }
    }
}
