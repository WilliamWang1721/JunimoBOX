use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

const MAGIC_COOKIE: u32 = 0x2112_A442;
const PKT_PUNCH: &[u8; 4] = b"JBPN";
const PKT_ACK: &[u8; 4] = b"JBAK";
const PKT_DATA: &[u8; 4] = b"JBDT";
const PKT_MODS: &[u8; 4] = b"JBMD";
const PKT_MODS_ACK: &[u8; 4] = b"JBMA";
const PKT_SYNC_REQ: &[u8; 4] = b"JBMR";
const PKT_SYNC_REJ: &[u8; 4] = b"JBMN";
const PKT_FILE_CHUNK: &[u8; 4] = b"JBFT";
const PKT_FILE_ACK: &[u8; 4] = b"JBFA";
const CHUNK_SIZE: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum P2pRole {
    Host,
    Guest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NatType {
    ConeFriendly,
    SymmetricHard,
    Unknown,
}

impl NatType {
    pub fn label(self) -> &'static str {
        match self {
            Self::ConeFriendly => "圆锥型 NAT（适合 JunimoBox 零服务器直连）",
            Self::SymmetricHard => "对称型 NAT（无中转服务器时通常无法直连）",
            Self::Unknown => "未知 NAT 类型（可尝试直连打洞）",
        }
    }
}

#[derive(Debug, Clone)]
pub enum P2pEvent {
    StunReady {
        public_addr: SocketAddr,
        share_code: String,
        nat_type: NatType,
        local_game_port: u16,
    },
    Status(String),
    Connected {
        peer: SocketAddr,
        rtt_ms: u64,
        local_join_hint: String,
    },
    PeerModsReceived(Vec<PeerModSummary>),
    SyncRequestedByPeer(Vec<String>),
    SyncRejectedByPeer,
    ModTransferProgress {
        mod_name: String,
        ratio: f32,
        sending: bool,
    },
    ModTransferReceived {
        mod_name: String,
        zip_bytes: Vec<u8>,
    },
    Failed(String),
}

pub enum P2pCommand {
    RequestModSync(Vec<String>),
    ApproveModSync(Vec<(String, PathBuf)>),
    RejectModSync,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PeerModSummary {
    pub unique_id: String,
    pub name: String,
    pub version: String,
    pub nexus_id: Option<u64>,
}

#[derive(Debug, Default, Clone)]
pub struct ModSyncDiff {
    pub missing_locally: Vec<PeerModSummary>,
    pub extra_locally: Vec<PeerModSummary>,
    pub version_mismatch: Vec<(PeerModSummary, String)>,
}

impl ModSyncDiff {
    pub fn is_identical(&self) -> bool {
        self.missing_locally.is_empty()
            && self.extra_locally.is_empty()
            && self.version_mismatch.is_empty()
    }
}

/// Clean-room Mod list diff computed directly from JunimoBox-to-JunimoBox exchanged snapshots.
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
                }
            }
        }
    }
    for (k, lm) in &local_map {
        if !remote_map.contains_key(k) {
            diff.extra_locally.push((*lm).clone());
        }
    }
    diff.missing_locally.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    diff.extra_locally.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    diff.version_mismatch.sort_by(|a, b| a.0.name.to_lowercase().cmp(&b.0.name.to_lowercase()));
    diff
}

pub struct P2pTunnelHandle {
    stop_flag: Arc<AtomicBool>,
    pub rx: Receiver<P2pEvent>,
    peer_tx: mpsc::Sender<SocketAddr>,
    cmd_tx: mpsc::Sender<P2pCommand>,
}

impl P2pTunnelHandle {
    pub fn set_peer(&self, peer: SocketAddr) {
        let _ = self.peer_tx.send(peer);
    }

    pub fn request_mod_sync(&self, unique_ids: Vec<String>) {
        let _ = self.cmd_tx.send(P2pCommand::RequestModSync(unique_ids));
    }

    pub fn approve_mod_sync(&self, mods: Vec<(String, PathBuf)>) {
        let _ = self.cmd_tx.send(P2pCommand::ApproveModSync(mods));
    }

    pub fn reject_mod_sync(&self) {
        let _ = self.cmd_tx.send(P2pCommand::RejectModSync);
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

pub fn encode_peer_code(addr: SocketAddr) -> String {
    let encoded = URL_SAFE_NO_PAD.encode(addr.to_string().as_bytes());
    format!("JBOXCOOP:{encoded}")
}

pub fn decode_peer_code(input: &str) -> Option<SocketAddr> {
    let trimmed = input.trim();
    if let Ok(direct) = trimmed.parse::<SocketAddr>() {
        return Some(direct);
    }
    let b64 = trimmed.strip_prefix("JBOXCOOP:").or_else(|| trimmed.strip_prefix("JBOXP2P:"))?;
    let bytes = URL_SAFE_NO_PAD.decode(b64).ok()?;
    let s = String::from_utf8(bytes).ok()?;
    s.parse::<SocketAddr>().ok()
}

/// Starts a zero-cost Tailscale-style STUN + UDP Hole Punching tunnel for Stardew Valley (UDP 24642).
pub fn start_p2p_session(role: P2pRole, initial_peer: Option<SocketAddr>, local_mods: Vec<PeerModSummary>) -> P2pTunnelHandle {
    let (ev_tx, ev_rx) = mpsc::channel();
    let (peer_tx, peer_rx) = mpsc::channel();
    let (cmd_tx, cmd_rx) = mpsc::channel();
    let stop_flag = Arc::new(AtomicBool::new(false));
    let stop_clone = Arc::clone(&stop_flag);

    if let Some(p) = initial_peer {
        let _ = peer_tx.send(p);
    }

    thread::spawn(move || {
        if let Err(err) = run_p2p_worker(role, ev_tx.clone(), peer_rx, cmd_rx, stop_clone, local_mods) {
            let _ = ev_tx.send(P2pEvent::Failed(err));
        }
    });

    P2pTunnelHandle {
        stop_flag,
        rx: ev_rx,
        peer_tx,
        cmd_tx,
    }
}

fn run_p2p_worker(
    role: P2pRole,
    tx: mpsc::Sender<P2pEvent>,
    peer_rx: Receiver<SocketAddr>,
    cmd_rx: Receiver<P2pCommand>,
    stop: Arc<AtomicBool>,
    local_mods: Vec<PeerModSummary>,
) -> Result<(), String> {
    let sock = UdpSocket::bind("0.0.0.0:0").map_err(|e| format!("绑定本地 UDP 端口失败: {e}"))?;
    let _ = sock.set_read_timeout(Some(Duration::from_millis(120)));

    let _ = tx.send(P2pEvent::Status("正在通过免费公共 STUN 探测公网地址与 NAT 类型…".into()));

    let stun1 = stun_binding_query(&sock, "stun.l.google.com:19302")
        .or_else(|_| stun_binding_query(&sock, "stun1.l.google.com:19302"));
    let stun2 = stun_binding_query(&sock, "stun.cloudflare.com:3478")
        .or_else(|_| stun_binding_query(&sock, "stun2.l.google.com:19302"));

    let (public_addr, nat_type) = match (stun1, stun2) {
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
        (Err(e), Err(_)) => return Err(format!("STUN 探测失败（请检查网络/UDP 是否被拦截）: {e}")),
    };

    // For Guest role, bind a local UDP proxy port so Stardew Valley joins 127.0.0.1:<local_port>
    let local_game_sock = match role {
        P2pRole::Guest => {
            let s = UdpSocket::bind("127.0.0.1:24643")
                .or_else(|_| UdpSocket::bind("127.0.0.1:0"))
                .map_err(|e| format!("绑定本地游戏转发端口失败: {e}"))?;
            let _ = s.set_nonblocking(true);
            s
        }
        P2pRole::Host => {
            let s = UdpSocket::bind("127.0.0.1:0")
                .map_err(|e| format!("创建房主转发套接字失败: {e}"))?;
            let _ = s.set_nonblocking(true);
            s
        }
    };
    let local_port = local_game_sock.local_addr().map(|a| a.port()).unwrap_or(24643);

    let _ = tx.send(P2pEvent::StunReady {
        public_addr,
        share_code: encode_peer_code(public_addr),
        nat_type,
        local_game_port: local_port,
    });

    // Wait for peer address
    let mut peer_addr: Option<SocketAddr> = None;
    let mut punch_started_at: Option<Instant> = None;
    let mut last_punch = Instant::now() - Duration::from_secs(5);
    let mut connected = false;
    let mut mods_acked = false;
    let mut last_mods_send = Instant::now() - Duration::from_secs(10);
    let mods_payload = serde_json::to_vec(&local_mods).unwrap_or_default();
    let mut guest_game_client: Option<SocketAddr> = None;
    let host_stardew_addr: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 24642);

    let mut buf = [0u8; 65535];
    let mut local_buf = [0u8; 65535];

    // Reliable chunked UDP Mod transfer queues (mutual consent)
    let mut send_queue: VecDeque<(u16, String, Vec<u8>)> = VecDeque::new();
    let mut next_file_id: u16 = 1;
    let mut active_send: Option<(u16, String, Vec<u8>, u32, u32, Instant)> = None;
    let mut recv_files: HashMap<u16, (String, u32, Vec<Option<Vec<u8>>>)> = HashMap::new();

    while !stop.load(Ordering::Relaxed) {
        // Process outgoing Mod Sync commands from UI
        while let Ok(cmd) = cmd_rx.try_recv() {
            if let Some(peer) = peer_addr {
                if connected {
                    match cmd {
                        P2pCommand::RequestModSync(ids) => {
                            if let Ok(payload) = serde_json::to_vec(&ids) {
                                let mut pkt = Vec::with_capacity(4 + payload.len());
                                pkt.extend_from_slice(PKT_SYNC_REQ);
                                pkt.extend_from_slice(&payload);
                                let _ = sock.send_to(&pkt, peer);
                                let _ = tx.send(P2pEvent::Status(format!("已向对方发起 {} 个缺失 Mod 的 P2P 直连同步请求，等待对方同意…", ids.len())));
                            }
                        }
                        P2pCommand::RejectModSync => {
                            let _ = sock.send_to(PKT_SYNC_REJ, peer);
                            let _ = tx.send(P2pEvent::Status("已拒绝本次 Mod 传输请求".into()));
                        }
                        P2pCommand::ApproveModSync(mods) => {
                            let _ = tx.send(P2pEvent::Status(format!("已同意同步，正在打包并直连发送 {} 个 Mod…", mods.len())));
                            for (name, path) in mods {
                                if let Ok(zip_bytes) = zip_mod_folder_to_bytes(&path) {
                                    let fid = next_file_id;
                                    next_file_id = next_file_id.wrapping_add(1).max(1);
                                    send_queue.push_back((fid, name, zip_bytes));
                                }
                            }
                        }
                    }
                }
            }
        }

        // Drive outgoing reliable UDP chunk transfer
        if connected {
            if let Some(peer) = peer_addr {
                if active_send.is_none() {
                    if let Some((fid, name, bytes)) = send_queue.pop_front() {
                        let total = ((bytes.len() + CHUNK_SIZE - 1) / CHUNK_SIZE).max(1) as u32;
                        active_send = Some((fid, name, bytes, 0, total, Instant::now() - Duration::from_secs(1)));
                    }
                }
                if let Some((fid, ref name, ref bytes, idx, total, ref mut last_sent)) = active_send {
                    if last_sent.elapsed() >= Duration::from_millis(80) {
                        let start = (idx as usize) * CHUNK_SIZE;
                        let end = (start + CHUNK_SIZE).min(bytes.len());
                        let slice = &bytes[start..end];
                        let name_b = name.as_bytes();
                        let name_len = name_b.len().min(200) as u16;
                        let mut pkt = Vec::with_capacity(16 + name_len as usize + slice.len());
                        pkt.extend_from_slice(PKT_FILE_CHUNK);
                        pkt.extend_from_slice(&fid.to_be_bytes());
                        pkt.extend_from_slice(&idx.to_be_bytes());
                        pkt.extend_from_slice(&total.to_be_bytes());
                        pkt.extend_from_slice(&name_len.to_be_bytes());
                        pkt.extend_from_slice(&name_b[..name_len as usize]);
                        pkt.extend_from_slice(slice);
                        let _ = sock.send_to(&pkt, peer);
                        *last_sent = Instant::now();
                    }
                }
            }
        }

        if let Ok(new_peer) = peer_rx.try_recv() {
            peer_addr = Some(new_peer);
            punch_started_at = Some(Instant::now());
            connected = false;
            let _ = tx.send(P2pEvent::Status(format!(
                "已填入对方地址 {new_peer}，开始双向 UDP 打洞（最多等待 25 秒）…"
            )));
        }

        // Send periodic UDP hole-punch / keepalive packets
        if let Some(peer) = peer_addr {
            let interval = if connected {
                Duration::from_secs(5)
            } else {
                Duration::from_millis(300)
            };
            if last_punch.elapsed() >= interval {
                let _ = sock.send_to(PKT_PUNCH, peer);
                last_punch = Instant::now();
            }
            if connected && !mods_acked && mods_payload.len() < 58_000 && last_mods_send.elapsed() >= Duration::from_millis(800) {
                let mut pkt = Vec::with_capacity(4 + mods_payload.len());
                pkt.extend_from_slice(PKT_MODS);
                pkt.extend_from_slice(&mods_payload);
                let _ = sock.send_to(&pkt, peer);
                last_mods_send = Instant::now();
            }

            if !connected {
                if let Some(started) = punch_started_at {
                    if started.elapsed() > Duration::from_secs(25) {
                        return Err(
                            "P2P 打洞超时：当前双方网络存在对称 NAT 或严格防火墙，在无中转服务器下无法直连联机。".into(),
                        );
                    }
                }
            }
        }

        // Receive packets from remote P2P peer
        if let Ok((n, from)) = sock.recv_from(&mut buf) {
            if n >= 4 && peer_addr == Some(from) {
                if &buf[..4] == PKT_PUNCH {
                    let _ = sock.send_to(PKT_ACK, from);
                    if !connected {
                        connected = true;
                        let rtt = punch_started_at
                            .map(|t| t.elapsed().as_millis().min(999) as u64)
                            .unwrap_or(1);
                        let hint = match role {
                            P2pRole::Host => "请在星露谷内正常开启「合作 → 主持游戏」（默认 UDP 24642）".into(),
                            P2pRole::Guest => format!(
                                "请在星露谷内选择「合作 → 加入局域网游戏」，输入 127.0.0.1:{local_port}"
                            ),
                        };
                        let _ = tx.send(P2pEvent::Connected {
                            peer: from,
                            rtt_ms: rtt,
                            local_join_hint: hint,
                        });
                    }
                } else if &buf[..4] == PKT_ACK {
                    if !connected {
                        connected = true;
                        let rtt = last_punch.elapsed().as_millis().min(999) as u64;
                        let hint = match role {
                            P2pRole::Host => "请在星露谷内正常开启「合作 → 主持游戏」（默认 UDP 24642）".into(),
                            P2pRole::Guest => format!(
                                "请在星露谷内选择「合作 → 加入局域网游戏」，输入 127.0.0.1:{local_port}"
                            ),
                        };
                        let _ = tx.send(P2pEvent::Connected {
                            peer: from,
                            rtt_ms: rtt,
                            local_join_hint: hint,
                        });
                    }
                } else if &buf[..4] == PKT_MODS && connected {
                    let _ = sock.send_to(PKT_MODS_ACK, from);
                    if let Ok(remote_mods) = serde_json::from_slice::<Vec<PeerModSummary>>(&buf[4..n]) {
                        let _ = tx.send(P2pEvent::PeerModsReceived(remote_mods));
                    }
                } else if &buf[..4] == PKT_MODS_ACK && connected {
                    mods_acked = true;
                } else if &buf[..4] == PKT_SYNC_REQ && connected {
                    if let Ok(ids) = serde_json::from_slice::<Vec<String>>(&buf[4..n]) {
                        let _ = tx.send(P2pEvent::SyncRequestedByPeer(ids));
                    }
                } else if &buf[..4] == PKT_SYNC_REJ && connected {
                    let _ = tx.send(P2pEvent::SyncRejectedByPeer);
                } else if &buf[..4] == PKT_FILE_ACK && connected && n >= 10 {
                    let fid = u16::from_be_bytes([buf[4], buf[5]]);
                    let ack_idx = u32::from_be_bytes([buf[6], buf[7], buf[8], buf[9]]);
                    let mut done_name = None;
                    if let Some((sfid, ref name, _, ref mut cur_idx, total, ref mut last_sent)) = active_send {
                        if sfid == fid && ack_idx == *cur_idx {
                            *cur_idx += 1;
                            *last_sent = Instant::now() - Duration::from_secs(1);
                            let ratio = (*cur_idx as f32 / total.max(1) as f32).clamp(0.0, 1.0);
                            if *cur_idx % 8 == 0 || *cur_idx >= total {
                                let _ = tx.send(P2pEvent::ModTransferProgress {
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
                        active_send = None;
                        let _ = tx.send(P2pEvent::Status(format!("已通过 P2P 直连发送完成：{dn}")));
                    }
                } else if &buf[..4] == PKT_FILE_CHUNK && connected && n >= 16 {
                    let fid = u16::from_be_bytes([buf[4], buf[5]]);
                    let idx = u32::from_be_bytes([buf[6], buf[7], buf[8], buf[9]]);
                    let total = u32::from_be_bytes([buf[10], buf[11], buf[12], buf[13]]).max(1);
                    let name_len = u16::from_be_bytes([buf[14], buf[15]]) as usize;
                    if 16 + name_len <= n && total <= 65536 {
                        let name = String::from_utf8_lossy(&buf[16..16 + name_len]).into_owned();
                        let data = buf[16 + name_len..n].to_vec();
                        // Send immediate ACK
                        let mut ack = [0u8; 10];
                        ack[..4].copy_from_slice(PKT_FILE_ACK);
                        ack[4..6].copy_from_slice(&fid.to_be_bytes());
                        ack[6..10].copy_from_slice(&idx.to_be_bytes());
                        let _ = sock.send_to(&ack, from);

                        let entry = recv_files.entry(fid).or_insert_with(|| (name.clone(), total, vec![None; total as usize]));
                        if (idx as usize) < entry.2.len() && entry.2[idx as usize].is_none() {
                            entry.2[idx as usize] = Some(data);
                        }
                        let got = entry.2.iter().filter(|c| c.is_some()).count();
                        let ratio = (got as f32 / entry.1 as f32).clamp(0.0, 1.0);
                        if got % 8 == 0 || got == entry.1 as usize {
                            let _ = tx.send(P2pEvent::ModTransferProgress {
                                mod_name: entry.0.clone(),
                                ratio,
                                sending: false,
                            });
                        }
                        if got == entry.1 as usize {
                            if let Some((done_name, _, chunks)) = recv_files.remove(&fid) {
                                let mut full = Vec::new();
                                for c in chunks.into_iter().flatten() {
                                    full.extend_from_slice(&c);
                                }
                                let _ = tx.send(P2pEvent::ModTransferReceived {
                                    mod_name: done_name,
                                    zip_bytes: full,
                                });
                            }
                        }
                    }
                } else if &buf[..4] == PKT_DATA && connected {
                    let payload = &buf[4..n];
                    match role {
                        P2pRole::Host => {
                            let _ = local_game_sock.send_to(payload, host_stardew_addr);
                        }
                        P2pRole::Guest => {
                            if let Some(client) = guest_game_client {
                                let _ = local_game_sock.send_to(payload, client);
                            }
                        }
                    }
                }
            }
        }

        // Forward local Stardew Valley UDP traffic into the P2P tunnel
        if connected {
            if let Some(peer) = peer_addr {
                while let Ok((n, from_local)) = local_game_sock.recv_from(&mut local_buf) {
                    if role == P2pRole::Guest {
                        guest_game_client = Some(from_local);
                    }
                    let mut pkt = Vec::with_capacity(4 + n);
                    pkt.extend_from_slice(PKT_DATA);
                    pkt.extend_from_slice(&local_buf[..n]);
                    let _ = sock.send_to(&pkt, peer);
                }
            }
        }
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
    req[0..2].copy_from_slice(&0x0001u16.to_be_bytes()); // Binding Request
    req[2..4].copy_from_slice(&0u16.to_be_bytes()); // Message Length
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


/// Packs a Mod directory into an in-memory ZIP archive for direct P2P UDP transfer.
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
            let mut tmp = Vec::new();
            f.read_to_end(&mut tmp).map_err(|e| format!("{e}"))?;
            zw.write_all(&tmp).map_err(|e| format!("{e}"))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_p2p_share_code() {
        let addr: SocketAddr = "203.0.113.42:54321".parse().unwrap();
        let code = encode_peer_code(addr);
        assert!(code.starts_with("JBOXCOOP:"));
        assert_eq!(decode_peer_code(&code), Some(addr));
        assert_eq!(decode_peer_code("203.0.113.42:54321"), Some(addr));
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
}
