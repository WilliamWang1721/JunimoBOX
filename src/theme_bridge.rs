use crate::theme_registry::{
    find_theme, list_all_themes, resolve_builtin_minimal_shadcn_dir, InstalledTheme, ThemeEngine,
    MINIMAL_SHADCN_THEME_ID,
};
use crate::wiki::{fetch_or_load_cached_image, fetch_wiki_page, search_wiki, WikiLang};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::thread;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeModSummary {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub category: String,
    pub enabled: bool,
    pub has_conflict: bool,
    pub has_update: bool,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeStateSnapshot {
    pub app_version: String,
    pub active_theme_id: String,
    #[serde(default)]
    pub god_mode_enabled: bool,
    pub wiki_language_switch_visible: bool,
    pub wiki_lang: String,
    pub active_profile_name: String,
    pub game_running: bool,
    pub smapi_installed: bool,
    pub game_dir: String,
    pub portable_mode: bool,
    pub auto_switch_english_ime: bool,
    pub show_mod_profiler: bool,
    pub enable_debug_mode: bool,
    pub total_mods: usize,
    pub enabled_mods: usize,
    pub issue_mods: usize,
    pub updatable_mods: usize,
    pub mods: Vec<BridgeModSummary>,
    pub themes: Vec<InstalledTheme>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum BridgeCommand {
    SelectTheme { theme_id: String },
    ToggleMod { mod_id: String },
    SetWikiLang { lang: String },
    LaunchGame,
    OpenThemesDir,
    RefreshMods,
}

/// Zero-Electron, zero-extra-dependency local HTTP bridge for React + shadcn/ui & third-party Web themes.
pub struct ThemeBridgeServer {
    pub port: u16,
    shared_state: Arc<Mutex<BridgeStateSnapshot>>,
    active_web_root: Arc<Mutex<Option<PathBuf>>>,
    cmd_rx: mpsc::Receiver<BridgeCommand>,
}

impl ThemeBridgeServer {
    pub fn start(initial: BridgeStateSnapshot) -> Result<Self, String> {
        let listener = TcpListener::bind("127.0.0.1:0")
            .map_err(|e| format!("启动本地主题桥接服务失败: {e}"))?;
        let port = listener
            .local_addr()
            .map_err(|e| format!("读取本地桥接端口失败: {e}"))?
            .port();

        let shared_state = Arc::new(Mutex::new(initial));
        let active_web_root = Arc::new(Mutex::new(resolve_builtin_minimal_shadcn_dir()));
        let (cmd_tx, cmd_rx) = mpsc::channel::<BridgeCommand>();

        let state_bg = Arc::clone(&shared_state);
        let root_bg = Arc::clone(&active_web_root);

        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let st = Arc::clone(&state_bg);
                let rt = Arc::clone(&root_bg);
                let tx = cmd_tx.clone();
                thread::spawn(move || {
                    let _ = handle_connection(stream, &st, &rt, &tx);
                });
            }
        });

        Ok(Self {
            port,
            shared_state,
            active_web_root,
            cmd_rx,
        })
    }

    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}/", self.port)
    }

    pub fn update_state(&self, snapshot: BridgeStateSnapshot) {
        if let Ok(mut guard) = self.shared_state.lock() {
            *guard = snapshot;
        }
    }

    pub fn set_active_web_theme(&self, theme_id: &str) -> Result<String, String> {
        let theme = find_theme(theme_id);
        if theme.manifest.engine != ThemeEngine::WebBridge {
            return Err("该主题不是 Web 桥接引擎主题".to_string());
        }
        let dist_dir = if theme.manifest.id == MINIMAL_SHADCN_THEME_ID {
            resolve_builtin_minimal_shadcn_dir().ok_or_else(|| {
                "未找到简约主题构建目录 themes/minimal-shadcn/dist，请先执行构建或使用完整安装包".to_string()
            })?
        } else {
            let root = theme
                .root_dir
                .ok_or_else(|| "第三方主题目录缺失".to_string())?;
            let entry = theme.manifest.entry.unwrap_or_else(|| "index.html".into());
            let entry_path = root.join(entry);
            entry_path
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or(root)
        };

        if let Ok(mut guard) = self.active_web_root.lock() {
            *guard = Some(dist_dir);
        }
        Ok(self.url())
    }

    pub fn drain_commands(&self) -> Vec<BridgeCommand> {
        let mut out = Vec::new();
        while let Ok(cmd) = self.cmd_rx.try_recv() {
            out.push(cmd);
        }
        out
    }
}

fn handle_connection(
    mut stream: TcpStream,
    state: &Arc<Mutex<BridgeStateSnapshot>>,
    web_root: &Arc<Mutex<Option<PathBuf>>>,
    cmd_tx: &mpsc::Sender<BridgeCommand>,
) -> std::io::Result<()> {
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(10)));
    let mut raw_buf = Vec::with_capacity(4096);
    let mut chunk = [0u8; 4096];
    let mut header_end: Option<usize> = None;
    let mut expected_total: Option<usize> = None;
    const MAX_HTTP_REQ_BYTES: usize = 1024 * 1024;

    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                raw_buf.extend_from_slice(&chunk[..n]);
                if header_end.is_none() {
                    if let Some(pos) = raw_buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let h_end = pos + 4;
                        header_end = Some(h_end);
                        let hdr_str = String::from_utf8_lossy(&raw_buf[..pos]);
                        let content_len = hdr_str
                            .lines()
                            .find_map(|line| {
                                let (k, v) = line.split_once(':')?;
                                if k.trim().eq_ignore_ascii_case("content-length") {
                                    v.trim().parse::<usize>().ok()
                                } else {
                                    None
                                }
                            })
                            .unwrap_or(0);
                        if h_end.saturating_add(content_len) > MAX_HTTP_REQ_BYTES {
                            return write_response(&mut stream, 413, "text/plain", b"Payload Too Large");
                        }
                        expected_total = Some(h_end + content_len);
                    }
                }
                if let Some(total) = expected_total {
                    if raw_buf.len() >= total {
                        break;
                    }
                }
                if raw_buf.len() >= MAX_HTTP_REQ_BYTES {
                    break;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock || e.kind() == std::io::ErrorKind::TimedOut => {
                break;
            }
            Err(e) => return Err(e),
        }
    }
    if raw_buf.is_empty() {
        return Ok(());
    }
    let req = String::from_utf8_lossy(&raw_buf);
    let mut lines = req.lines();
    let request_line = lines.next().unwrap_or_default();
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("GET");
    let raw_target = parts.next().unwrap_or("/");
    let (path, query_str) = raw_target
        .split_once('?')
        .unwrap_or((raw_target, ""));
    let query = parse_query(query_str);

    let origin = lines.find_map(|line| {
        if line.is_empty() {
            return None;
        }
        let (k, v) = line.split_once(':')?;
        if k.trim().eq_ignore_ascii_case("origin") {
            Some(v.trim())
        } else {
            None
        }
    });
    let allowed_origin = origin.filter(|o| is_allowed_loopback_origin(o));

    let body_cow = match (header_end, expected_total) {
        (Some(h_end), Some(total)) if h_end <= raw_buf.len() => {
            let end = total.min(raw_buf.len());
            String::from_utf8_lossy(&raw_buf[h_end..end])
        }
        _ => std::borrow::Cow::Borrowed(""),
    };
    let body = body_cow.trim();

    if method == "OPTIONS" {
        return write_response_with_origin(&mut stream, 204, "text/plain", b"", allowed_origin);
    }

    if method == "POST" && origin.is_some() && allowed_origin.is_none() {
        return write_response_with_origin(
            &mut stream,
            403,
            "application/json; charset=utf-8",
            br#"{"ok":false,"error":"forbidden origin"}"#,
            None,
        );
    }

    match (method, path) {
        ("GET", "/api/v1/state") => {
            let snap = state.lock().ok().map(|g| g.clone());
            let payload = serde_json::to_vec(&snap).unwrap_or_else(|_| b"{}".to_vec());
            write_response_with_origin(&mut stream, 200, "application/json; charset=utf-8", &payload, allowed_origin)
        }
        ("GET", "/api/v1/themes") => {
            let payload = serde_json::to_vec(&list_all_themes()).unwrap_or_else(|_| b"[]".to_vec());
            write_response_with_origin(&mut stream, 200, "application/json; charset=utf-8", &payload, allowed_origin)
        }
        ("POST", "/api/v1/action") => {
            match serde_json::from_str::<BridgeCommand>(body) {
                Ok(cmd) => {
                    let _ = cmd_tx.send(cmd);
                    write_response_with_origin(
                        &mut stream,
                        200,
                        "application/json; charset=utf-8",
                        br#"{"ok":true}"#,
                        allowed_origin,
                    )
                }
                Err(e) => {
                    let err = serde_json::json!({"ok": false, "error": format!("{e}")});
                    write_response_with_origin(
                        &mut stream,
                        400,
                        "application/json; charset=utf-8",
                        err.to_string().as_bytes(),
                        allowed_origin,
                    )
                }
            }
        }
        ("GET", "/api/v1/wiki/search") => {
            let lang = WikiLang::from_code(query.get("lang").map(String::as_str).unwrap_or("zh"));
            let q = query.get("q").map(String::as_str).unwrap_or("");
            match search_wiki(lang, q) {
                Ok(hits) => {
                    let payload = serde_json::to_vec(&hits).unwrap_or_else(|_| b"[]".to_vec());
                    write_response(&mut stream, 200, "application/json; charset=utf-8", &payload)
                }
                Err(e) => {
                    let err = serde_json::json!({"error": e});
                    write_response(
                        &mut stream,
                        502,
                        "application/json; charset=utf-8",
                        err.to_string().as_bytes(),
                    )
                }
            }
        }
        ("GET", "/api/v1/wiki/page") => {
            let lang = WikiLang::from_code(query.get("lang").map(String::as_str).unwrap_or("zh"));
            let title = query.get("title").map(String::as_str).unwrap_or("");
            let refresh = query.get("refresh").map(|v| v == "1" || v == "true").unwrap_or(false);
            match fetch_wiki_page(lang, title, refresh) {
                Ok(page) => {
                    let payload = serde_json::to_vec(&page).unwrap_or_else(|_| b"{}".to_vec());
                    write_response(&mut stream, 200, "application/json; charset=utf-8", &payload)
                }
                Err(e) => {
                    let err = serde_json::json!({"error": e});
                    write_response(
                        &mut stream,
                        502,
                        "application/json; charset=utf-8",
                        err.to_string().as_bytes(),
                    )
                }
            }
        }
        ("GET", "/api/v1/wiki/image") => {
            let url = query.get("url").map(String::as_str).unwrap_or("");
            let cfg = crate::config::AppConfig::load();
            if !crate::wiki::is_allowed_wiki_image_url(url, &cfg.wiki_custom_sources) {
                return write_response(&mut stream, 403, "text/plain", b"Forbidden image host");
            }
            match fetch_or_load_cached_image(url) {
                Ok(bytes) => {
                    let mime = if url.to_ascii_lowercase().ends_with(".jpg")
                        || url.to_ascii_lowercase().ends_with(".jpeg")
                    {
                        "image/jpeg"
                    } else if url.to_ascii_lowercase().ends_with(".gif") {
                        "image/gif"
                    } else {
                        "image/png"
                    };
                    write_response(&mut stream, 200, mime, &bytes)
                }
                Err(_) => write_response(&mut stream, 404, "text/plain", b"Not Found"),
            }
        }
        ("GET", _) => {
            let root = web_root.lock().ok().and_then(|g| g.clone());
            let Some(root_dir) = root else {
                return write_response(
                    &mut stream,
                    404,
                    "text/plain; charset=utf-8",
                    "未加载 Web 主题目录".as_bytes(),
                );
            };
            serve_static_file(&mut stream, &root_dir, path)
        }
        _ => write_response(&mut stream, 405, "text/plain", b"Method Not Allowed"),
    }
}

fn resolve_safe_static_target(root: &Path, req_path: &str) -> Result<Option<PathBuf>, ()> {
    let decoded = percent_decode(req_path);
    if decoded.contains('\0') || decoded.contains('\\') {
        return Err(());
    }
    let rel = decoded.trim_start_matches('/');
    if rel.split('/').any(|seg| seg == "..") {
        return Err(());
    }
    let Ok(canon_root) = fs::canonicalize(root) else {
        return Ok(None);
    };
    let candidate = if rel.is_empty() {
        canon_root.join("index.html")
    } else {
        canon_root.join(rel)
    };
    let resolved = if candidate.is_file() {
        match fs::canonicalize(&candidate) {
            Ok(p) if p.starts_with(&canon_root) => p,
            Ok(_) => return Err(()),
            Err(_) => return Ok(None),
        }
    } else {
        let fallback = canon_root.join("index.html");
        match fs::canonicalize(&fallback) {
            Ok(p) if p.starts_with(&canon_root) => p,
            _ => return Ok(None),
        }
    };
    Ok(Some(resolved))
}

fn serve_static_file(stream: &mut TcpStream, root: &Path, req_path: &str) -> std::io::Result<()> {
    let target = match resolve_safe_static_target(root, req_path) {
        Ok(Some(p)) => p,
        Ok(None) => return write_response(stream, 404, "text/plain", b"Not Found"),
        Err(()) => return write_response(stream, 403, "text/plain", b"Forbidden"),
    };
    let Ok(bytes) = fs::read(&target) else {
        return write_response(stream, 404, "text/plain", b"Not Found");
    };
    let mime = match target.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "json" => "application/json; charset=utf-8",
        "woff2" => "font/woff2",
        _ => "application/octet-stream",
    };
    write_response(stream, 200, mime, &bytes)
}

fn is_allowed_loopback_origin(origin: &str) -> bool {
    let rest = match origin.strip_prefix("http://") {
        Some(r) => r,
        None => return false,
    };
    let is_valid_port = |p: &str| !p.is_empty() && p.parse::<u16>().is_ok();
    rest == "127.0.0.1"
        || rest.strip_prefix("127.0.0.1:").is_some_and(is_valid_port)
        || rest == "localhost"
        || rest.strip_prefix("localhost:").is_some_and(is_valid_port)
        || rest == "[::1]"
        || rest.strip_prefix("[::1]:").is_some_and(is_valid_port)
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> std::io::Result<()> {
    write_response_with_origin(stream, status, content_type, body, None)
}

fn write_response_with_origin(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
    allowed_origin: Option<&str>,
) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        502 => "Bad Gateway",
        _ => "Error",
    };
    let cors_headers = match allowed_origin {
        Some(orig) => format!(
            "Access-Control-Allow-Origin: {orig}\r\nVary: Origin\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\n"
        ),
        None => String::new(),
    };
    let header = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\n{cors_headers}Connection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(header.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for pair in q.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(percent_decode(k), percent_decode(v));
    }
    map
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(val) = u8::from_str_radix(hex, 16) {
                    out.push(val);
                    i += 3;
                    continue;
                }
            }
        }
        if bytes[i] == b'+' {
            out.push(b' ');
        } else {
            out.push(bytes[i]);
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod origin_tests {
    use super::is_allowed_loopback_origin;

    #[test]
    fn loopback_origin_check_blocks_external_sites() {
        assert!(is_allowed_loopback_origin("http://127.0.0.1:5173"));
        assert!(is_allowed_loopback_origin("http://localhost:3000"));
        assert!(is_allowed_loopback_origin("http://[::1]:8080"));
        assert!(!is_allowed_loopback_origin("https://evil.example.com"));
        assert!(!is_allowed_loopback_origin("http://127.0.0.1.evil.com"));
        assert!(!is_allowed_loopback_origin("http://localhost:80.evil.com"));
        assert!(!is_allowed_loopback_origin("http://localhost:80@evil.com"));
        assert!(!is_allowed_loopback_origin("http://127.0.0.1:99999"));
        assert!(!is_allowed_loopback_origin("null"));
    }

    #[test]
    fn resolve_static_file_blocks_traversal_and_encoded_dotdot() {
        let base = std::env::temp_dir().join(format!("junimobox_tb_static_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("dist");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("index.html"), b"<h1>ok</h1>").unwrap();
        std::fs::write(base.join("secret.txt"), b"secret").unwrap();

        assert!(super::resolve_safe_static_target(&root, "/").unwrap().is_some());
        assert!(super::resolve_safe_static_target(&root, "/../secret.txt").is_err());
        assert!(super::resolve_safe_static_target(&root, "/%2e%2e/secret.txt").is_err());
        assert!(super::resolve_safe_static_target(&root, "/..\\secret.txt").is_err());
        let _ = std::fs::remove_dir_all(&base);
    }
}

