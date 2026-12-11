use crate::config::{atomic_write, AppConfig};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Per-host Cloudflare clearance session captured from the OS-native WebView.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CfHostSession {
    pub cookie_header: String,
    pub user_agent: String,
    pub updated_at: u64,
}

/// Result returned from an OS-native WebView closed-loop verification & in-WebView `fetch()`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebViewFetchResult {
    pub body: String,
    #[serde(default)]
    pub cookies: String,
    #[serde(default)]
    pub user_agent: String,
}

const CF_SESSION_TTL_SECS: u64 = 2 * 3600;

static CF_SESSIONS: OnceLock<Mutex<HashMap<String, CfHostSession>>> = OnceLock::new();

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn sessions_file_path() -> PathBuf {
    AppConfig::data_root_dir()
        .join("wiki_cache")
        .join("cf_sessions.json")
}

fn sessions_lock() -> &'static Mutex<HashMap<String, CfHostSession>> {
    CF_SESSIONS.get_or_init(|| {
        let map = fs::read_to_string(sessions_file_path())
            .ok()
            .and_then(|raw| serde_json::from_str::<HashMap<String, CfHostSession>>(&raw).ok())
            .unwrap_or_default();
        Mutex::new(map)
    })
}

fn persist_sessions(map: &HashMap<String, CfHostSession>) {
    if let Ok(raw) = serde_json::to_string_pretty(map) {
        let _ = atomic_write(&sessions_file_path(), raw.as_bytes());
    }
}

pub fn load_cf_session(host: &str) -> Option<CfHostSession> {
    let key = host.trim().to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }
    let guard = sessions_lock().lock().ok()?;
    let sess = guard.get(&key)?;
    if now_unix_secs().saturating_sub(sess.updated_at) > CF_SESSION_TTL_SECS {
        return None;
    }
    if sess.cookie_header.trim().is_empty() {
        return None;
    }
    Some(sess.clone())
}

pub fn save_cf_session(host: &str, cookie_header: &str, user_agent: &str) {
    let key = host.trim().to_ascii_lowercase();
    if key.is_empty() || cookie_header.trim().is_empty() {
        return;
    }
    let snapshot = if let Ok(mut guard) = sessions_lock().lock() {
        guard.insert(
            key,
            CfHostSession {
                cookie_header: cookie_header.trim().to_string(),
                user_agent: user_agent.trim().to_string(),
                updated_at: now_unix_secs(),
            },
        );
        Some(guard.clone())
    } else {
        None
    };
    if let Some(map) = snapshot {
        persist_sessions(&map);
    }
}

pub fn invalidate_cf_session(host: &str) {
    let key = host.trim().to_ascii_lowercase();
    if key.is_empty() {
        return;
    }
    let snapshot = if let Ok(mut guard) = sessions_lock().lock() {
        if guard.remove(&key).is_some() {
            Some(guard.clone())
        } else {
            None
        }
    } else {
        None
    };
    if let Some(map) = snapshot {
        persist_sessions(&map);
    }
}

pub fn clear_all_cf_sessions() {
    if let Ok(mut guard) = sessions_lock().lock() {
        guard.clear();
    }
    let _ = fs::remove_file(sessions_file_path());
}

pub fn active_cf_session_count() -> usize {
    let now = now_unix_secs();
    sessions_lock()
        .lock()
        .map(|g| {
            g.values()
                .filter(|s| {
                    !s.cookie_header.trim().is_empty()
                        && now.saturating_sub(s.updated_at) <= CF_SESSION_TTL_SECS
                })
                .count()
        })
        .unwrap_or(0)
}

/// Extracts `host` (lowercase, without userinfo or port) from an http(s) URL.
pub fn url_host(url: &str) -> String {
    let trimmed = url.trim();
    let stripped = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(trimmed);
    let authority = stripped
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    // Strip optional `user:pass@` userinfo to prevent host-spoofing bypasses
    let host_port = authority.rsplit('@').next().unwrap_or_default();
    if let Some(rest) = host_port.strip_prefix('[') {
        return rest
            .split(']')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
    }
    host_port
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

/// Opens an OS-native WebView window pointing at `page_url` so the user can complete
/// Cloudflare verification, then executes `fetch(api_url, { credentials: 'include' })`
/// directly inside that WebView context and returns the JSON payload + extracted cookies/UA.
pub fn fetch_via_native_webview(
    page_url: &str,
    api_url: &str,
    host: &str,
) -> Result<WebViewFetchResult, String> {
    if !page_url.starts_with("https://") && !page_url.starts_with("http://") {
        return Err("无效的 Wiki 页面地址".to_string());
    }
    if !api_url.starts_with("https://") && !api_url.starts_with("http://") {
        return Err("无效的 Wiki API 地址".to_string());
    }

    let tmp_out = std::env::temp_dir().join(format!(
        "junimobox_wv_{}_{}.json",
        std::process::id(),
        now_unix_secs()
    ));
    let _ = fs::remove_file(&tmp_out);

    let res = run_platform_webview(page_url, api_url, host, &tmp_out);
    let _ = fs::remove_file(&tmp_out);

    if let Ok(ref fetched) = res {
        if !fetched.cookies.trim().is_empty() {
            save_cf_session(host, &fetched.cookies, &fetched.user_agent);
        }
    }
    res
}

#[cfg(target_os = "macos")]
fn run_platform_webview(
    page_url: &str,
    api_url: &str,
    host: &str,
    out_path: &Path,
) -> Result<WebViewFetchResult, String> {
    // macOS built-in JXA (osascript -l JavaScript) + ObjC Cocoa/WKWebView.
    // Zero external dependencies, uses WKWebsiteDataStore.defaultDataStore so cf_clearance persists.
    const JXA_SCRIPT: &str = r##"
ObjC.import('Cocoa');
ObjC.import('WebKit');
ObjC.import('Foundation');

function run(argv) {
    if (argv.length < 4) {
        return "ERR:missing_args";
    }
    var pageUrl = argv[0];
    var apiUrl = argv[1];
    var targetHost = argv[2].toLowerCase();
    var outPath = argv[3];

    var app = $.NSApplication.sharedApplication;
    app.setActivationPolicy($.NSApplicationActivationPolicyRegular);

    var done = false;

    function writeResult(obj) {
        var jsonStr = JSON.stringify(obj);
        var nsStr = $.NSString.stringWithString(jsonStr);
        nsStr.writeToFileAtomicallyEncodingError(
            $(outPath),
            true,
            $.NSUTF8StringEncoding,
            null
        );
    }

    var config = $.WKWebViewConfiguration.alloc.init;
    config.websiteDataStore = $.WKWebsiteDataStore.defaultDataStore;
    var ucc = config.userContentController;

    ObjC.registerSubclass({
        name: 'JunimoBridgeHandler',
        superclass: 'NSObject',
        protocols: ['WKScriptMessageHandler'],
        methods: {
            'userContentController:didReceiveScriptMessage:': {
                types: ['void', ['id', 'id']],
                implementation: function(controller, message) {
                    if (done) return;
                    try {
                        var raw = ObjC.unwrap(message.body);
                        var parsed = JSON.parse(raw);
                        if (parsed && parsed.body) {
                            done = true;
                            writeResult({
                                body: parsed.body,
                                cookies: parsed.cookies || '',
                                user_agent: parsed.ua || ''
                            });
                            app.terminate(null);
                        }
                    } catch (e) {}
                }
            }
        }
    });

    var handler = $.JunimoBridgeHandler.alloc.init;
    ucc.addScriptMessageHandlerName(handler, $('junimoBridge'));

    var injected = '(function(){' +
        'if(window.__junimoCfHooked) return; window.__junimoCfHooked = true;' +
        'var apiUrl = ' + JSON.stringify(apiUrl) + ';' +
        'var host = ' + JSON.stringify(targetHost) + ';' +
        'var busy = false;' +
        'function isChallenge(){' +
        '  var t = (document.title || "").toLowerCase();' +
        '  if(t.indexOf("just a moment") !== -1 || t.indexOf("attention required") !== -1 || t.indexOf("请稍候") !== -1) return true;' +
        '  if(document.querySelector("#challenge-running, #cf-please-wait, .cf-browser-verification, #turnstile-wrapper, iframe[src*=\\"challenges.cloudflare.com\\"]")) return true;' +
        '  return false;' +
        '}' +
        'var timer = setInterval(function(){' +
        '  if(busy) return;' +
        '  var h = (location.hostname || "").toLowerCase();' +
        '  if(h !== host && !h.endsWith("." + host)) return;' +
        '  if(document.readyState === "loading" || isChallenge()) return;' +
        '  busy = true;' +
        '  fetch(apiUrl, { credentials: "include", headers: { "Accept": "application/json" } })' +
        '    .then(function(r){ if(!r.ok) throw new Error("http " + r.status); return r.text(); })' +
        '    .then(function(txt){' +
        '      var s = txt.trim();' +
        '      if(s.charAt(0) === "{" || s.charAt(0) === "["){' +
        '        clearInterval(timer);' +
        '        window.webkit.messageHandlers.junimoBridge.postMessage(JSON.stringify({ body: txt, cookies: document.cookie || "", ua: navigator.userAgent || "" }));' +
        '      } else { busy = false; }' +
        '    })' +
        '    .catch(function(){ busy = false; });' +
        '}, 900);' +
        '})();';

    var userScript = $.WKUserScript.alloc.initWithSourceInjectionTimeForMainFrameOnly(
        $(injected),
        $.WKUserScriptInjectionTimeAtDocumentEnd,
        true
    );
    ucc.addUserScript(userScript);

    var rect = $.NSMakeRect(0, 0, 960, 700);
    var style = $.NSWindowStyleMaskTitled | $.NSWindowStyleMaskClosable | $.NSWindowStyleMaskResizable;
    var win = $.NSWindow.alloc.initWithContentRectStyleMaskBackingDefer(
        rect, style, $.NSBackingStoreBuffered, false
    );
    win.title = $('JunimoBOX · 原生 WebView 验证（通过后自动回传渲染）');
    win.center;

    ObjC.registerSubclass({
        name: 'JunimoWinDelegate',
        superclass: 'NSObject',
        protocols: ['NSWindowDelegate'],
        methods: {
            'windowWillClose:': {
                types: ['void', ['id']],
                implementation: function(notif) {
                    app.terminate(null);
                }
            }
        }
    });
    var winDel = $.JunimoWinDelegate.alloc.init;
    win.delegate = winDel;

    var webView = $.WKWebView.alloc.initWithFrameConfiguration(rect, config);
    win.contentView = webView;
    var req = $.NSURLRequest.requestWithURL($.NSURL.URLWithString($(pageUrl)));
    webView.loadRequest(req);

    win.makeKeyAndOrderFront(null);
    app.activateIgnoringOtherApps(true);
    app.run;
    return "OK";
}
"##;

    let script_path = std::env::temp_dir().join(format!("junimobox_wv_{}.js", std::process::id()));
    fs::write(&script_path, JXA_SCRIPT)
        .map_err(|e| format!("写入 macOS 原生 WebView 脚本失败: {e}"))?;

    let status = std::process::Command::new("osascript")
        .arg("-l")
        .arg("JavaScript")
        .arg(&script_path)
        .arg(page_url)
        .arg(api_url)
        .arg(host)
        .arg(out_path)
        .output();
    let _ = fs::remove_file(&script_path);

    let out = status.map_err(|e| format!("启动 macOS WKWebView 失败: {e}"))?;
    if out_path.is_file() {
        let raw = fs::read_to_string(out_path)
            .map_err(|e| format!("读取 WebView 回传结果失败: {e}"))?;
        let parsed: WebViewFetchResult = serde_json::from_str(&raw)
            .map_err(|e| format!("解析 WebView 回传 JSON 失败: {e}"))?;
        if !parsed.body.trim().is_empty() {
            return Ok(parsed);
        }
    }
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if stderr.is_empty() {
        Err("原生 WebView 验证窗口已关闭，未获取到数据".to_string())
    } else {
        Err(format!("原生 WebView 验证未完成: {stderr}"))
    }
}

#[cfg(target_os = "windows")]
fn find_edge_binary() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for env_key in ["PROGRAMFILES(X86)", "PROGRAMFILES", "LOCALAPPDATA"] {
        if let Ok(base) = std::env::var(env_key) {
            candidates.push(PathBuf::from(&base).join(r"Microsoft\Edge\Application\msedge.exe"));
        }
    }
    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(target_os = "windows")]
fn cdp_ws_exchange(port: u16, ws_path: &str, commands: &[String]) -> Result<Vec<String>, String> {
    use std::io::{Read, Write};
    use std::net::TcpStream;

    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .map_err(|e| format!("连接本地 Edge 调试端口失败: {e}"))?;
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(12)));
    let _ = stream.set_write_timeout(Some(std::time::Duration::from_secs(5)));

    let req = format!(
        "GET {ws_path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    stream
        .write_all(req.as_bytes())
        .map_err(|e| format!("发送 WebSocket 握手失败: {e}"))?;

    // Read HTTP 101 response headers
    let mut hdr = Vec::with_capacity(512);
    let mut b = [0u8; 1];
    while !hdr.ends_with(b"\r\n\r\n") && hdr.len() < 8192 {
        stream
            .read_exact(&mut b)
            .map_err(|e| format!("读取 WebSocket 握手响应失败: {e}"))?;
        hdr.push(b[0]);
    }
    if !String::from_utf8_lossy(&hdr).contains("101") {
        return Err("Edge 调试 WebSocket 握手被拒绝".into());
    }

    let send_text = |s: &mut TcpStream, msg: &str| -> Result<(), String> {
        let payload = msg.as_bytes();
        let mask: [u8; 4] = [0x37, 0xfa, 0x21, 0x3d];
        let mut frame = Vec::with_capacity(payload.len() + 14);
        frame.push(0x81); // FIN + text frame
        if payload.len() < 126 {
            frame.push(0x80 | (payload.len() as u8));
        } else if payload.len() < 65536 {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        for (i, &byte) in payload.iter().enumerate() {
            frame.push(byte ^ mask[i % 4]);
        }
        s.write_all(&frame).map_err(|e| format!("发送 CDP 指令失败: {e}"))
    };

    let read_text = |s: &mut TcpStream| -> Result<String, String> {
        let mut msg_buf: Vec<u8> = Vec::new();
        let mut collecting = false;
        loop {
            let mut h2 = [0u8; 2];
            s.read_exact(&mut h2).map_err(|e| format!("读取 CDP 帧头失败: {e}"))?;
            let fin = (h2[0] & 0x80) != 0;
            let opcode = h2[0] & 0x0f;
            let masked = (h2[1] & 0x80) != 0;
            let mut len = (h2[1] & 0x7f) as usize;
            if len == 126 {
                let mut ext = [0u8; 2];
                s.read_exact(&mut ext).map_err(|e| format!("读取 CDP 长度失败: {e}"))?;
                len = u16::from_be_bytes(ext) as usize;
            } else if len == 127 {
                let mut ext = [0u8; 8];
                s.read_exact(&mut ext).map_err(|e| format!("读取 CDP 长度失败: {e}"))?;
                len = u64::from_be_bytes(ext) as usize;
            }
            let mut mask = [0u8; 4];
            if masked {
                s.read_exact(&mut mask).map_err(|e| format!("读取 CDP 掩码失败: {e}"))?;
            }
            if len > 16 * 1024 * 1024 || msg_buf.len().saturating_add(len) > 16 * 1024 * 1024 {
                return Err("CDP 响应超过 16MB 上限".into());
            }
            let mut data = vec![0u8; len];
            s.read_exact(&mut data).map_err(|e| format!("读取 CDP 负载失败: {e}"))?;
            if masked {
                for (i, byte) in data.iter_mut().enumerate() {
                    *byte ^= mask[i % 4];
                }
            }
            match opcode {
                0x08 => return Err("Edge 调试连接已关闭".into()),
                0x09 => {
                    // Reply to Ping with masked Pong frame (RFC 6455)
                    if data.len() < 126 {
                        let pm: [u8; 4] = [0x12, 0x34, 0x56, 0x78];
                        let mut pong = Vec::with_capacity(6 + data.len());
                        pong.push(0x8a);
                        pong.push(0x80 | (data.len() as u8));
                        pong.extend_from_slice(&pm);
                        for (i, &b) in data.iter().enumerate() {
                            pong.push(b ^ pm[i % 4]);
                        }
                        let _ = s.write_all(&pong);
                    }
                }
                0x01 => {
                    msg_buf.clear();
                    msg_buf.extend_from_slice(&data);
                    if fin {
                        return String::from_utf8(msg_buf).map_err(|e| format!("CDP UTF-8 解码失败: {e}"));
                    }
                    collecting = true;
                }
                0x00 if collecting => {
                    msg_buf.extend_from_slice(&data);
                    if fin {
                        return String::from_utf8(msg_buf).map_err(|e| format!("CDP UTF-8 解码失败: {e}"));
                    }
                }
                _ => {}
            }
        }
    };

    let mut responses = Vec::with_capacity(commands.len());
    for (idx, cmd) in commands.iter().enumerate() {
        let expect_id = (idx + 1) as u64;
        send_text(&mut stream, cmd)?;
        // Drain async CDP events until the matching reply `id` arrives
        for _ in 0..40 {
            let raw = read_text(&mut stream)?;
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) {
                if v.get("id").and_then(|x| x.as_u64()) == Some(expect_id) {
                    responses.push(raw);
                    break;
                }
            }
        }
    }
    Ok(responses)
}

#[cfg(target_os = "windows")]
fn run_platform_webview(
    page_url: &str,
    api_url: &str,
    host: &str,
    _out_path: &Path,
) -> Result<WebViewFetchResult, String> {
    // Pure-Rust Microsoft Edge App-Window (WebView2/Chromium engine) + localhost CDP closed loop.
    // Uses zero PowerShell scripts, zero Add-Type, and zero temp .ps1/.bat files.
    let Some(edge_bin) = find_edge_binary() else {
        let _ = std::process::Command::new("explorer.exe").arg(page_url).spawn();
        return Err("未检测到 Microsoft Edge，已在默认浏览器中打开原页面；可尝试切换「直连模式」或改用 BWIKI 维基源。".to_string());
    };

    let listener = std::net::TcpListener::bind("127.0.0.1:0")
        .map_err(|e| format!("分配本地调试端口失败: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| format!("获取本地调试端口失败: {e}"))?
        .port();
    drop(listener);

    let profile_dir = std::env::temp_dir().join(format!(
        "junimobox_wiki_edge_{}_{}",
        std::process::id(),
        port
    ));
    let _ = fs::create_dir_all(&profile_dir);

    let mut child = std::process::Command::new(&edge_bin)
        .arg(format!("--app={page_url}"))
        .arg(format!("--user-data-dir={}", profile_dir.display()))
        .arg(format!("--remote-debugging-port={port}"))
        .arg("--disable-background-mode")
        .arg("--window-size=980,720")
        .arg("--no-first-run")
        .arg("--no-default-browser-check")
        .spawn()
        .map_err(|e| format!("启动 Edge 原生验证窗口失败: {e}"))?;

    let host_lower = host.to_ascii_lowercase();
    let api_json = serde_json::to_string(api_url).unwrap_or_else(|_| "\"\"".to_string());
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(2))
        .timeout_read(std::time::Duration::from_secs(3))
        .build();

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(180);
    let mut final_res: Option<WebViewFetchResult> = None;

    while std::time::Instant::now() < deadline {
        std::thread::sleep(std::time::Duration::from_millis(700));
        if let Ok(Some(_)) = child.try_wait() {
            break;
        }

        let list_url = format!("http://127.0.0.1:{port}/json/list");
        let Ok(resp) = agent.get(&list_url).call() else {
            continue;
        };
        let Ok(body_str) = resp.into_string() else {
            continue;
        };
        let Ok(targets) = serde_json::from_str::<Vec<serde_json::Value>>(&body_str) else {
            continue;
        };

        let target = targets.iter().find(|t| {
            t.get("type").and_then(|v| v.as_str()) == Some("page")
                && t.get("url")
                    .and_then(|v| v.as_str())
                    .map(|u| u.to_ascii_lowercase().contains(&host_lower))
                    .unwrap_or(false)
        });
        let Some(t) = target else {
            continue;
        };
        let title = t.get("title").and_then(|v| v.as_str()).unwrap_or("").to_ascii_lowercase();
        if title.contains("just a moment")
            || title.contains("attention required")
            || title.contains("请稍候")
            || title.is_empty()
        {
            continue;
        }
        let Some(ws_url) = t.get("webSocketDebuggerUrl").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(ws_path) = ws_url.find("/devtools/").map(|i| &ws_url[i..]) else {
            continue;
        };

        let eval_expr = format!(
            "(async()=>{{try{{const r=await fetch({api_json},{{credentials:'include',headers:{{'Accept':'application/json'}}}});if(!r.ok)return '';const t=await r.text();const s=t.trim();if(s.startsWith('{{')||s.startsWith('['))return JSON.stringify({{body:t,ua:navigator.userAgent||''}});return '';}}catch(e){{return '';}}}})()"
        );
        let cmd1 = serde_json::json!({
            "id": 1,
            "method": "Runtime.evaluate",
            "params": {
                "expression": eval_expr,
                "awaitPromise": true,
                "returnByValue": true
            }
        })
        .to_string();
        let cmd2 = serde_json::json!({
            "id": 2,
            "method": "Network.getCookies",
            "params": { "urls": [api_url] }
        })
        .to_string();

        if let Ok(replies) = cdp_ws_exchange(port, ws_path, &[cmd1, cmd2]) {
            let mut fetched_body = String::new();
            let mut fetched_ua = String::new();
            let mut cookie_pairs = Vec::new();

            if let Some(r1) = replies.first() {
                if let Ok(v1) = serde_json::from_str::<serde_json::Value>(r1) {
                    if let Some(s) = v1.pointer("/result/result/value").and_then(|x| x.as_str()) {
                        if let Ok(inner) = serde_json::from_str::<serde_json::Value>(s) {
                            fetched_body = inner
                                .get("body")
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_string();
                            fetched_ua = inner
                                .get("ua")
                                .and_then(|x| x.as_str())
                                .unwrap_or("")
                                .to_string();
                        }
                    }
                }
            }
            if let Some(r2) = replies.get(1) {
                if let Ok(v2) = serde_json::from_str::<serde_json::Value>(r2) {
                    if let Some(arr) = v2.pointer("/result/cookies").and_then(|x| x.as_array()) {
                        for c in arr {
                            if let (Some(n), Some(v)) = (
                                c.get("name").and_then(|x| x.as_str()),
                                c.get("value").and_then(|x| x.as_str()),
                            ) {
                                cookie_pairs.push(format!("{n}={v}"));
                            }
                        }
                    }
                }
            }

            if !fetched_body.trim().is_empty() {
                let close_cmd = serde_json::json!({ "id": 1, "method": "Browser.close" }).to_string();
                let _ = cdp_ws_exchange(port, ws_path, &[close_cmd]);
                final_res = Some(WebViewFetchResult {
                    body: fetched_body,
                    cookies: cookie_pairs.join("; "),
                    user_agent: fetched_ua,
                });
                break;
            }
        }
    }

    let _ = child.kill();
    let _ = child.wait();
    let _ = fs::remove_dir_all(&profile_dir);

    final_res.ok_or_else(|| "原生 Edge 验证窗口已关闭，未获取到数据".to_string())
}

#[cfg(target_os = "linux")]
fn run_platform_webview(
    page_url: &str,
    api_url: &str,
    host: &str,
    out_path: &Path,
) -> Result<WebViewFetchResult, String> {
    const PY_SCRIPT: &str = r##"
import json, sys
try:
    import gi
    gi.require_version('Gtk', '3.0')
    try:
        gi.require_version('WebKit2', '4.1')
    except ValueError:
        gi.require_version('WebKit2', '4.0')
    from gi.repository import Gtk, WebKit2
except Exception as e:
    sys.stderr.write(f"WEBKIT_UNAVAILABLE: {e}\n")
    sys.exit(2)

page_url, api_url, target_host, out_path = sys.argv[1], sys.argv[2], sys.argv[3].lower(), sys.argv[4]
done = False

ucm = WebKit2.UserContentManager()
injected = f"""(function(){{
  if(window.__junimoCfHooked) return; window.__junimoCfHooked = true;
  var apiUrl = {json.dumps(api_url)};
  var host = {json.dumps(target_host)};
  var busy = false;
  function isChallenge(){{
    var t = (document.title || "").toLowerCase();
    if(t.indexOf("just a moment") !== -1 || t.indexOf("attention required") !== -1 || t.indexOf("请稍候") !== -1) return true;
    if(document.querySelector("#challenge-running, #cf-please-wait, .cf-browser-verification, #turnstile-wrapper")) return true;
    return false;
  }}
  var timer = setInterval(function(){{
    if(busy) return;
    var h = (location.hostname || "").toLowerCase();
    if(h !== host && !h.endsWith("." + host)) return;
    if(document.readyState === "loading" || isChallenge()) return;
    busy = true;
    fetch(apiUrl, {{ credentials: "include", headers: {{ "Accept": "application/json" }} }})
      .then(function(r){{ if(!r.ok) throw new Error("http " + r.status); return r.text(); }})
      .then(function(txt){{
        var s = txt.trim();
        if(s.charAt(0) === "{{" || s.charAt(0) === "["){{
          clearInterval(timer);
          window.webkit.messageHandlers.junimoBridge.postMessage(JSON.stringify({{ body: txt, ua: navigator.userAgent || "" }}));
        }} else {{ busy = false; }}
      }})
      .catch(function(){{ busy = false; }});
  }}, 900);
}})();"""

script = WebKit2.UserScript(
    injected,
    WebKit2.UserContentInjectedFrames.TOP_FRAME,
    WebKit2.UserScriptInjectionTime.END,
    None,
    None,
)
ucm.add_script(script)

def on_msg(_mgr, js_res):
    global done
    if done:
        return
    try:
        raw = js_res.get_js_value().to_string()
        parsed = json.loads(raw)
        if parsed.get("body"):
            done = True
            with open(out_path, "w", encoding="utf-8") as f:
                json.dump({"body": parsed["body"], "cookies": "", "user_agent": parsed.get("ua", "")}, f)
            Gtk.main_quit()
    except Exception:
        pass

ucm.register_script_message_handler("junimoBridge")
ucm.connect("script-message-received::junimoBridge", on_msg)

win = Gtk.Window(title="JunimoBOX · 原生 WebView 验证（通过后自动回传渲染）")
win.set_default_size(960, 700)
win.connect("destroy", lambda *_: Gtk.main_quit())
wv = WebKit2.WebView.new_with_user_content_manager(ucm)
win.add(wv)
win.show_all()
wv.load_uri(page_url)
Gtk.main()
"##;

    let script_path = std::env::temp_dir().join(format!("junimobox_wv_{}.py", std::process::id()));
    fs::write(&script_path, PY_SCRIPT)
        .map_err(|e| format!("写入 Linux WebKitGTK 脚本失败: {e}"))?;

    let out = std::process::Command::new("python3")
        .arg(&script_path)
        .arg(page_url)
        .arg(api_url)
        .arg(host)
        .arg(out_path)
        .output();
    let _ = fs::remove_file(&script_path);

    if out_path.is_file() {
        let raw = fs::read_to_string(out_path)
            .map_err(|e| format!("读取 WebView 回传结果失败: {e}"))?;
        let parsed: WebViewFetchResult = serde_json::from_str(&raw)
            .map_err(|e| format!("解析 WebView 回传 JSON 失败: {e}"))?;
        if !parsed.body.trim().is_empty() {
            return Ok(parsed);
        }
    }

    match out {
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr);
            if err.contains("WEBKIT_UNAVAILABLE") {
                Err("Linux 系统未安装 python3-gi / WebKit2GTK，可切换「直连模式」或改用 BWIKI 维基源，或点击在浏览器打开。".to_string())
            } else {
                Err("原生 WebView 验证窗口已关闭，未获取到数据".to_string())
            }
        }
        Err(e) => Err(format!("启动 Linux WebView 失败: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_lowercase_host_without_port() {
        assert_eq!(url_host("https://zh.stardewvalleywiki.com/mediawiki/api.php"), "zh.stardewvalleywiki.com");
        assert_eq!(url_host("http://Wiki.Example.org:8080/api.php"), "wiki.example.org");
        assert_eq!(url_host("https://zh.stardewvalleywiki.com:pass@evil.com/x.png"), "evil.com");
        assert_eq!(url_host("https://evil.com?foo=bar/baz"), "evil.com");
        assert_eq!(url_host("http://[::1]:8080/api.php"), "::1");
    }
}
