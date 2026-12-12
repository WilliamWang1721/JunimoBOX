//! Tailscale mesh networking integration for JunimoBox Co-op:
//! - Prefers an embedded userspace `junimobox-tsnet` sidecar (BSD-3-Clause `tailscale.com/tsnet`)
//!   if bundled alongside the app binary (zero root / zero TUN driver required).
//! - Falls back automatically to system Tailscale CLI (macOS app / Homebrew / Windows `tailscale.exe`).
//! - Supports non-blocking `tailscale sign in` (OAuth AuthURL capture), status polling,
//!   online Tailnet peer discovery, and logout.

use crate::config::AppConfig;
use serde::Deserialize;
use std::io::{BufRead, BufReader};
mod packets;
pub use packets::{GamePackets, PacketPipe};
use std::net::Ipv4Addr;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(target_os = "windows")]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TailscaleBackend {
    EmbeddedTsnet,
    SystemCli,
    NotFound,
}

impl TailscaleBackend {
    pub fn label(self) -> &'static str {
        match self {
            Self::EmbeddedTsnet => "内嵌 Tailscale (tsnet 用户态)",
            Self::SystemCli => "系统 Tailscale CLI",
            Self::NotFound => "未检测到 Tailscale",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TailscaleState {
    Unknown,
    NotInstalled,
    LoggedOut,
    WaitingForSignIn { auth_url: String },
    Running,
    Error(String),
}

#[allow(dead_code)]
#[derive(Debug, Clone, Deserialize)]
pub struct TailscalePeer {
    pub hostname: String,
    pub dns_name: String,
    pub ipv4: String,
    pub os: String,
    pub online: bool,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct TailscaleSnapshot {
    pub backend: TailscaleBackend,
    pub state: TailscaleState,
    pub self_ip: Option<Ipv4Addr>,
    pub self_hostname: String,
    pub tailnet: String,
    pub peers: Vec<TailscalePeer>,
}

impl Default for TailscaleSnapshot {
    fn default() -> Self {
        Self {
            backend: TailscaleBackend::NotFound,
            state: TailscaleState::Unknown,
            self_ip: None,
            self_hostname: String::new(),
            tailnet: String::new(),
            peers: Vec::new(),
        }
    }
}

enum TsEvent {
    Snapshot(TailscaleSnapshot),
    AuthUrl(String),
    Error(String),
}

struct EmbeddedProcess {
    child: Child,
    pipe: PacketPipe,
}

impl Drop for EmbeddedProcess {
    fn drop(&mut self) {
        let _ = self.pipe.write(serde_json::json!({"cmd":"quit"}));
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

pub struct TailscaleManager {
    pub snapshot: TailscaleSnapshot,
    pub busy: bool,
    pub last_message: String,
    bin_path: Option<PathBuf>,
    embedded: Option<EmbeddedProcess>,
    tx: Sender<TsEvent>,
    rx: Receiver<TsEvent>,
    last_poll: Instant,
}

impl TailscaleManager {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let (backend, bin_path) = detect_tailscale_binary();
        Self {
            snapshot: TailscaleSnapshot {
                backend,
                state: if backend == TailscaleBackend::NotFound {
                    TailscaleState::NotInstalled
                } else {
                    TailscaleState::Unknown
                },
                ..Default::default()
            },
            busy: false,
            last_message: String::new(),
            bin_path,
            embedded: None,
            tx,
            rx,
            last_poll: Instant::now() - Duration::from_secs(30),
        }
    }

    pub fn redetect(&mut self) {
        let (backend, bin_path) = detect_tailscale_binary();
        self.snapshot.backend = backend;
        self.bin_path = bin_path;
        if backend == TailscaleBackend::NotFound {
            self.snapshot.state = TailscaleState::NotInstalled;
            self.last_message = "未检测到内嵌 tsnet 组件或系统 Tailscale，可安装 Tailscale 或编译内嵌组件".into();
        } else {
            self.refresh_status();
        }
    }

    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(ev) = self.rx.try_recv() {
            changed = true;
            match ev {
                TsEvent::Snapshot(snap) => {
                    self.busy = false;
                    self.snapshot = snap;
                    if self.snapshot.state == TailscaleState::Running {
                        self.last_message = match self.snapshot.self_ip {
                            Some(ip) => format!("Tailscale 已在线 · {ip}"),
                            None => "Tailscale 已在线".into(),
                        };
                    }
                }
                TsEvent::AuthUrl(url) => {
                    self.busy = false;
                    self.snapshot.state = TailscaleState::WaitingForSignIn { auth_url: url };
                    self.last_message = "已获取 Tailscale 登录链接，请在浏览器完成授权".into();
                }
                TsEvent::Error(err) => {
                    self.busy = false;
                    self.snapshot.state = TailscaleState::Error(err.clone());
                    self.last_message = err;
                }
            }
        }
        // While waiting for browser OAuth sign-in, auto-poll every 3 seconds
        if matches!(self.snapshot.state, TailscaleState::WaitingForSignIn { .. })
            && self.last_poll.elapsed() >= Duration::from_secs(3)
        {
            self.refresh_status();
        }
        changed
    }

    pub fn refresh_status(&mut self) {
        self.last_poll = Instant::now();
        match self.snapshot.backend {
            TailscaleBackend::NotFound => {
                self.snapshot.state = TailscaleState::NotInstalled;
            }
            TailscaleBackend::EmbeddedTsnet => {
                if self.ensure_embedded_started().is_ok() {
                    if let Some(proc) = &mut self.embedded {
                        let _ = proc.pipe.write(serde_json::json!({"cmd":"status"}));
                    }
                }
            }
            TailscaleBackend::SystemCli => {
                let Some(bin) = self.bin_path.clone() else {
                    return;
                };
                let tx = self.tx.clone();
                thread::spawn(move || {
                    match query_system_cli_status(&bin) {
                        Ok(snap) => {
                            let _ = tx.send(TsEvent::Snapshot(snap));
                        }
                        Err(e) => {
                            let _ = tx.send(TsEvent::Error(e));
                        }
                    }
                });
            }
        }
    }

    /// Triggers `tailscale sign in` (OAuth login) and emits the AuthURL when ready.
    pub fn start_sign_in(&mut self) {
        self.busy = true;
        self.last_message = "正在发起 Tailscale Sign In 登录授权…".into();
        match self.snapshot.backend {
            TailscaleBackend::NotFound => {
                self.busy = false;
                self.snapshot.state = TailscaleState::NotInstalled;
                self.last_message = "未找到 Tailscale 组件，请先安装 Tailscale 或打包内嵌 tsnet".into();
            }
            TailscaleBackend::EmbeddedTsnet => {
                if let Err(e) = self.ensure_embedded_started() {
                    self.busy = false;
                    self.snapshot.state = TailscaleState::Error(e.clone());
                    self.last_message = e;
                    return;
                }
                if let Some(proc) = &mut self.embedded {
                    let _ = proc.pipe.write(serde_json::json!({"cmd":"login"}));
                }
            }
            TailscaleBackend::SystemCli => {
                let Some(bin) = self.bin_path.clone() else {
                    self.busy = false;
                    return;
                };
                let tx = self.tx.clone();
                thread::spawn(move || {
                    run_system_cli_sign_in(&bin, &tx);
                });
            }
        }
    }

    pub fn logout(&mut self) {
        self.busy = true;
        self.last_message = "正在退出 Tailscale 登录…".into();
        match self.snapshot.backend {
            TailscaleBackend::EmbeddedTsnet => {
                if let Some(proc) = &mut self.embedded {
                    let _ = proc.pipe.write(serde_json::json!({"cmd":"logout"}));
                }
                self.busy = false;
            }
            TailscaleBackend::SystemCli => {
                let Some(bin) = self.bin_path.clone() else {
                    self.busy = false;
                    return;
                };
                let tx = self.tx.clone();
                thread::spawn(move || {
                    let _ = new_cmd(&bin).arg("logout").output();
                    match query_system_cli_status(&bin) {
                        Ok(snap) => {
                            let _ = tx.send(TsEvent::Snapshot(snap));
                        }
                        Err(e) => {
                            let _ = tx.send(TsEvent::Error(e));
                        }
                    }
                });
            }
            TailscaleBackend::NotFound => {
                self.busy = false;
            }
        }
    }

    pub fn game_pipe(&self) -> Option<PacketPipe> {
        self.embedded.as_ref().map(|p| p.pipe.clone())
    }

    fn ensure_embedded_started(&mut self) -> Result<(), String> {
        if self.embedded.is_some() {
            return Ok(());
        }
        let Some(bin) = self.bin_path.clone() else {
            return Err("未找到内嵌 junimobox-tsnet 二进制文件".into());
        };
        let state_dir = AppConfig::data_root_dir().join("tsnet_state");
        let _ = std::fs::create_dir_all(&state_dir);

        let mut cmd = new_cmd(&bin);
        cmd.arg("--state-dir")
            .arg(&state_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("启动内嵌 Tailscale (tsnet) 失败: {e}"))?;
        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "无法接管 tsnet 标准输入".to_string())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "无法接管 tsnet 标准输出".to_string())?;

        let tx = self.tx.clone();
        let pipe = PacketPipe::new(stdin);
        let packets = pipe.clone();
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                if let Ok(val) = serde_json::from_str::<serde_json::Value>(&line) {
                    let ev = val.get("event").and_then(|v| v.as_str()).unwrap_or("");
                    match ev {
                        "bound" | "packet" | "ended" => packets.dispatch(val),
                        "auth_url" => {
                            if let Some(u) = val.get("url").and_then(|v| v.as_str()) {
                                let _ = tx.send(TsEvent::AuthUrl(u.to_string()));
                            }
                        }
                        "status" => {
                            let state_str = val.get("state").and_then(|v| v.as_str()).unwrap_or("");
                            let self_ip = val
                                .get("ip")
                                .and_then(|v| v.as_str())
                                .and_then(|s| s.parse::<Ipv4Addr>().ok());
                            let hostname = val
                                .get("hostname")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let tailnet = val
                                .get("tailnet")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let peers: Vec<TailscalePeer> = val
                                .get("peers")
                                .and_then(|v| serde_json::from_value(v.clone()).ok())
                                .unwrap_or_default();
                            let state = match state_str {
                                "Running" => TailscaleState::Running,
                                "NeedsLogin" | "Stopped" => TailscaleState::LoggedOut,
                                _ => TailscaleState::Unknown,
                            };
                            let _ = tx.send(TsEvent::Snapshot(TailscaleSnapshot {
                                backend: TailscaleBackend::EmbeddedTsnet,
                                state,
                                self_ip,
                                self_hostname: hostname,
                                tailnet,
                                peers,
                            }));
                        }
                        "error" => {
                            let msg = val
                                .get("message")
                                .and_then(|v| v.as_str())
                                .unwrap_or("内嵌 tsnet 发生未知错误")
                                .to_string();
                            let _ = tx.send(TsEvent::Error(msg));
                        }
                        _ => {}
                    }
                }
            }
            packets.disconnect();
        });

        self.embedded = Some(EmbeddedProcess { child, pipe });
        Ok(())
    }
}

fn new_cmd(bin: &PathBuf) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(bin);
    #[cfg(target_os = "windows")]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

/// Detects embedded `junimobox-tsnet` first, then falls back to system `tailscale` CLI.
pub fn detect_tailscale_binary() -> (TailscaleBackend, Option<PathBuf>) {
    let tsnet_name = if cfg!(target_os = "windows") {
        "junimobox-tsnet.exe"
    } else {
        "junimobox-tsnet"
    };

    let mut embedded_candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            embedded_candidates.push(dir.join(tsnet_name));
            if let Some(parent) = dir.parent() {
                embedded_candidates.push(parent.join("Resources").join(tsnet_name));
            }
        }
    }
    embedded_candidates.push(AppConfig::data_root_dir().join("bin").join(tsnet_name));

    for p in embedded_candidates {
        if p.is_file() {
            return (TailscaleBackend::EmbeddedTsnet, Some(p));
        }
    }

    let mut sys_candidates: Vec<PathBuf> = Vec::new();
    #[cfg(target_os = "macos")]
    {
        sys_candidates.push(PathBuf::from("/Applications/Tailscale.app/Contents/MacOS/Tailscale"));
        sys_candidates.push(PathBuf::from("/opt/homebrew/bin/tailscale"));
        sys_candidates.push(PathBuf::from("/usr/local/bin/tailscale"));
    }
    #[cfg(target_os = "windows")]
    {
        sys_candidates.push(PathBuf::from(r"C:\Program Files\Tailscale\tailscale.exe"));
        sys_candidates.push(PathBuf::from(r"C:\Program Files (x86)\Tailscale\tailscale.exe"));
    }
    #[cfg(target_os = "linux")]
    {
        sys_candidates.push(PathBuf::from("/usr/bin/tailscale"));
        sys_candidates.push(PathBuf::from("/usr/local/bin/tailscale"));
    }

    for p in sys_candidates {
        if p.is_file() {
            return (TailscaleBackend::SystemCli, Some(p));
        }
    }

    // Check PATH
    let path_bin = if cfg!(target_os = "windows") {
        PathBuf::from("tailscale.exe")
    } else {
        PathBuf::from("tailscale")
    };
    if new_cmd(&path_bin)
        .arg("version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
    {
        return (TailscaleBackend::SystemCli, Some(path_bin));
    }

    (TailscaleBackend::NotFound, None)
}

fn query_system_cli_status(bin: &PathBuf) -> Result<TailscaleSnapshot, String> {
    let out = new_cmd(bin)
        .args(["status", "--json"])
        .output()
        .map_err(|e| format!("执行 tailscale status 失败: {e}"))?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let val: serde_json::Value = serde_json::from_str(&stdout).map_err(|_| {
        let stderr = String::from_utf8_lossy(&out.stderr);
        if stderr.contains("not running") || stderr.contains("failed to connect") {
            "Tailscale 后台服务未启动，请先打开 Tailscale 或点击下方登录".to_string()
        } else {
            format!("无法解析 Tailscale 状态: {}", stderr.trim())
        }
    })?;

    let backend_state = val
        .get("BackendState")
        .and_then(|v| v.as_str())
        .unwrap_or("Unknown");
    let state = match backend_state {
        "Running" => TailscaleState::Running,
        "NeedsLogin" | "Stopped" | "NoState" => TailscaleState::LoggedOut,
        other => TailscaleState::Error(format!("Tailscale 状态: {other}")),
    };

    let self_obj = val.get("Self");
    let self_hostname = self_obj
        .and_then(|s| s.get("HostName"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let self_ip = self_obj
        .and_then(|s| s.get("TailscaleIPs"))
        .and_then(|v| v.as_array())
        .and_then(|arr| {
            arr.iter()
                .filter_map(|x| x.as_str())
                .find_map(|s| s.parse::<Ipv4Addr>().ok())
        });
    let tailnet = val
        .get("MagicDNSSuffix")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let mut peers = Vec::new();
    if let Some(peer_map) = val.get("Peer").and_then(|v| v.as_object()) {
        for (_k, p) in peer_map {
            let online = p.get("Online").and_then(|v| v.as_bool()).unwrap_or(false);
            let hostname = p
                .get("HostName")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown")
                .to_string();
            let dns_name = p
                .get("DNSName")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim_end_matches('.')
                .to_string();
            let os = p
                .get("OS")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let ipv4 = p
                .get("TailscaleIPs")
                .and_then(|v| v.as_array())
                .and_then(|arr| {
                    arr.iter()
                        .filter_map(|x| x.as_str())
                        .find(|s| s.parse::<Ipv4Addr>().is_ok())
                })
                .unwrap_or("")
                .to_string();
            if !ipv4.is_empty() {
                peers.push(TailscalePeer {
                    hostname,
                    dns_name,
                    ipv4,
                    os,
                    online,
                });
            }
        }
    }
    peers.sort_by(|a, b| b.online.cmp(&a.online).then_with(|| a.hostname.cmp(&b.hostname)));

    Ok(TailscaleSnapshot {
        backend: TailscaleBackend::SystemCli,
        state,
        self_ip,
        self_hostname,
        tailnet,
        peers,
    })
}

fn run_system_cli_sign_in(bin: &PathBuf, tx: &Sender<TsEvent>) {
    // Try `tailscale login` (captures OAuth URL), fallback to `tailscale up --qr=false`
    let mut child = match new_cmd(bin)
        .args(["login"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => match new_cmd(bin)
            .args(["up", "--qr=false"])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
        {
            Ok(c) => c,
            Err(e) => {
                let _ = tx.send(TsEvent::Error(format!("无法启动 Tailscale 登录: {e}")));
                return;
            }
        },
    };

    let found_url = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let stderr_handle = child.stderr.take().map(|stderr| {
        let tx_c = tx.clone();
        let found_c = std::sync::Arc::clone(&found_url);
        thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if let Some(url) = extract_https_url(&line) {
                    found_c.store(true, std::sync::atomic::Ordering::Release);
                    let _ = tx_c.send(TsEvent::AuthUrl(url));
                }
            }
        })
    });
    if let Some(stdout) = child.stdout.take() {
        for line in BufReader::new(stdout).lines().map_while(Result::ok) {
            if let Some(url) = extract_https_url(&line) {
                found_url.store(true, std::sync::atomic::Ordering::Release);
                let _ = tx.send(TsEvent::AuthUrl(url));
            }
        }
    }
    if let Some(h) = stderr_handle {
        let _ = h.join();
    }
    let _ = child.wait();
    if let Ok(snap) = query_system_cli_status(bin) {
        if snap.state == TailscaleState::Running
            || !found_url.load(std::sync::atomic::Ordering::Acquire)
        {
            let _ = tx.send(TsEvent::Snapshot(snap));
        }
    }
}

pub fn extract_https_url(line: &str) -> Option<String> {
    let idx = line.find("https://")?;
    let rest = &line[idx..];
    let end = rest
        .find(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == ')')
        .unwrap_or(rest.len());
    let url = &rest[..end];
    if url.len() > 12 {
        Some(url.to_string())
    } else {
        None
    }
}
