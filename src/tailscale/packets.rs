//! Carry game datagrams on the existing sidecar pipes. Only the worker waits
//! for the bound address. Control events remain on the GUI's status channel.
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};
use std::io::{self, Write};
use std::net::{Ipv4Addr, SocketAddr};
use std::process::ChildStdin;
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

type Route = Option<(u64, mpsc::SyncSender<Value>)>;

#[derive(Clone, Debug)]
pub struct PacketPipe {
    input: Arc<Mutex<ChildStdin>>,
    route: Arc<Mutex<Route>>,
}

impl PacketPipe {
    pub(super) fn new(stdin: ChildStdin) -> Self {
        Self {
            input: Arc::new(Mutex::new(stdin)),
            route: Arc::default(),
        }
    }

    pub(super) fn write(&self, command: Value) -> io::Result<()> {
        let mut input = self
            .input
            .lock()
            .map_err(|_| io::Error::other("tsnet input closed"))?;
        writeln!(input, "{command}")
    }

    pub(super) fn dispatch(&self, event: Value) {
        if let Ok(mut route) = self.route.lock() {
            if let Some((id, tx)) = route.as_ref() {
                if event["session"].as_u64() == Some(*id) {
                    let ended = event["event"] == "ended";
                    // Bound queued UDP data. A slow game must not block the status reader.
                    let _ = tx.try_send(event);
                    if ended {
                        *route = None;
                    }
                }
            }
        }
    }

    pub(super) fn disconnect(&self) {
        if let Ok(mut route) = self.route.lock() {
            *route = None;
        }
    }

    pub fn bind(&self, ip: Ipv4Addr) -> Result<(GamePackets, SocketAddr), String> {
        let session = crate::util::next_unique_seq();
        let (tx, rx) = mpsc::sync_channel(256);
        let socket = GamePackets {
            session,
            pipe: self.clone(),
            rx,
        };
        {
            let mut route = self.route.lock().map_err(|_| "tsnet closed")?;
            *route = Some((session, tx));
            self.write(json!({"cmd":"bind","session":session,"addr":ip}))
                .map_err(|e| e.to_string())?;
        }
        let event = socket
            .rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| "tsnet did not bind a game socket")?;
        let addr = parse_peer(&event)?;
        if event["event"] != "bound" || addr.ip() != ip || addr.port() == 0 {
            return Err("Unexpected tsnet game endpoint".into());
        }
        Ok((socket, addr))
    }
}

fn parse_peer(event: &Value) -> Result<SocketAddr, String> {
    event["addr"]
        .as_str()
        .and_then(|v| v.parse().ok())
        .ok_or_else(|| {
            event["message"]
                .as_str()
                .unwrap_or("Invalid tsnet endpoint")
                .to_owned()
        })
}

pub struct GamePackets {
    session: u64,
    pipe: PacketPipe,
    rx: mpsc::Receiver<Value>,
}

impl GamePackets {
    pub fn send(&self, data: &[u8], addr: SocketAddr) -> io::Result<()> {
        self.pipe.write(json!({"cmd":"packet", "session":self.session, "addr":addr, "data":STANDARD.encode(data)}))
    }

    pub fn receive(&self, buf: &mut [u8]) -> Result<Option<(usize, SocketAddr)>, String> {
        match self.rx.recv_timeout(Duration::from_millis(10)) {
            Ok(event) => decode(&event, buf).map(Some),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err("tsnet session ended".into()),
        }
    }
}

fn decode(event: &Value, buf: &mut [u8]) -> Result<(usize, SocketAddr), String> {
    let addr = parse_peer(event)?;
    let data = event["data"].as_str().ok_or("Missing tsnet packet")?;
    let len = STANDARD
        .decode_slice(data, buf)
        .map_err(|e| e.to_string())?;
    Ok((len, addr))
}

impl Drop for GamePackets {
    fn drop(&mut self) {
        let _ = self
            .pipe
            .write(json!({"cmd":"unbind","session":self.session}));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_sidecar_udp_event_with_binary_data() {
        let mut buf = [0; 16];
        let event = json!({"event":"packet","addr":"100.64.0.1:24642","data":"AP8B"});
        let (n, addr) = decode(&event, &mut buf).unwrap();
        assert_eq!(&buf[..n], &[0, 255, 1]);
        assert_eq!(addr.port(), 24642);
        assert!(decode(&json!({"event":"ended","message":"closed"}), &mut buf).is_err());
    }
}
