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
    if let Ok(mut guard) = sessions_lock().lock() {
        guard.insert(
            key,
            CfHostSession {
                cookie_header: cookie_header.trim().to_string(),
                user_agent: user_agent.trim().to_string(),
                updated_at: now_unix_secs(),
            },
        );
        persist_sessions(&guard);
    }
}

pub fn invalidate_cf_session(host: &str) {
    let key = host.trim().to_ascii_lowercase();
    if key.is_empty() {
        return;
    }
    if let Ok(mut guard) = sessions_lock().lock() {
        if guard.remove(&key).is_some() {
            persist_sessions(&guard);
        }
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

/// Extracts `host` (lowercase, without port) from an http(s) URL.
pub fn url_host(url: &str) -> String {
    let stripped = url
        .trim()
        .strip_prefix("https://")
        .or_else(|| url.trim().strip_prefix("http://"))
        .unwrap_or(url.trim());
    let authority = stripped.split('/').next().unwrap_or_default();
    authority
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
                            var store = config.websiteDataStore.httpCookieStore;
                            store.getAllCookies(function(nsCookies) {
                                var pairs = [];
                                try {
                                    var count = nsCookies.count;
                                    for (var i = 0; i < count; i++) {
                                        var c = nsCookies.objectAtIndex(i);
                                        var dom = ObjC.unwrap(c.domain).toLowerCase().replace(/^\./, '');
                                        if (targetHost === dom || targetHost.endsWith('.' + dom)) {
                                            pairs.push(ObjC.unwrap(c.name) + '=' + ObjC.unwrap(c.value));
                                        }
                                    }
                                } catch (e) {}
                                writeResult({
                                    body: parsed.body,
                                    cookies: pairs.join('; '),
                                    user_agent: parsed.ua || ''
                                });
                                app.terminate(null);
                            });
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
        '        window.webkit.messageHandlers.junimoBridge.postMessage(JSON.stringify({ body: txt, ua: navigator.userAgent || "" }));' +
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
fn run_platform_webview(
    page_url: &str,
    api_url: &str,
    host: &str,
    out_path: &Path,
) -> Result<WebViewFetchResult, String> {
    use std::os::windows::process::CommandExt;

    // PowerShell STA + Microsoft Edge WebView2 (when WinForms WebView2 assembly is available on system).
    const PS_SCRIPT: &str = r##"
param(
    [string]$PageUrl,
    [string]$ApiUrl,
    [string]$TargetHost,
    [string]$OutPath
)
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing

$wv2Dll = $null
$searchRoots = @(
    $PSScriptRoot,
    "$env:LOCALAPPDATA\Microsoft\EdgeWebView",
    "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView",
    "$env:ProgramFiles\Microsoft\EdgeWebView"
)
foreach ($r in $searchRoots) {
    if ($r -and (Test-Path $r)) {
        $found = Get-ChildItem -Path $r -Filter "Microsoft.Web.WebView2.WinForms.dll" -Recurse -ErrorAction SilentlyContinue | Select-Object -First 1
        if ($found) { $wv2Dll = $found.FullName; break }
    }
}

if (-not $wv2Dll) {
    Write-Error "WEBVIEW2_WINFORMS_NOT_FOUND"
    exit 2
}

$coreDll = Join-Path (Split-Path $wv2Dll -Parent) "Microsoft.Web.WebView2.Core.dll"
if (Test-Path $coreDll) { Add-Type -Path $coreDll }
Add-Type -Path $wv2Dll

$form = New-Object System.Windows.Forms.Form
$form.Text = "JunimoBOX · 原生 WebView2 验证（通过后自动回传渲染）"
$form.Width = 980
$form.Height = 720
$form.StartPosition = "CenterScreen"

$wv = New-Object Microsoft.Web.WebView2.WinForms.WebView2
$wv.Dock = "Fill"
$form.Controls.Add($wv)

$apiJson = ($ApiUrl | ConvertTo-Json)
$hostJson = ($TargetHost.ToLower() | ConvertTo-Json)
$script:Done = $false

$wv.add_CoreWebView2InitializationCompleted({
    param($s, $e)
    if (-not $e.IsSuccess) { $form.Close(); return }
    $wv.CoreWebView2.add_WebMessageReceived({
        param($sender, $args)
        if ($script:Done) { return }
        try {
            $msg = $args.TryGetWebMessageAsString()
            $obj = $msg | ConvertFrom-Json
            if ($obj.body) {
                $script:Done = $true
                $res = @{
                    body = $obj.body
                    cookies = ""
                    user_agent = $obj.ua
                } | ConvertTo-Json -Depth 4
                [System.IO.File]::WriteAllText($OutPath, $res, [System.Text.Encoding]::UTF8)
                $form.Close()
            }
        } catch {}
    })
    $injected = @"
(function(){
  if(window.__junimoCfHooked) return; window.__junimoCfHooked = true;
  var apiUrl = $apiJson;
  var host = $hostJson;
  var busy = false;
  function isChallenge(){
    var t = (document.title || "").toLowerCase();
    if(t.indexOf("just a moment") !== -1 || t.indexOf("attention required") !== -1 || t.indexOf("请稍候") !== -1) return true;
    if(document.querySelector("#challenge-running, #cf-please-wait, .cf-browser-verification, #turnstile-wrapper")) return true;
    return false;
  }
  var timer = setInterval(function(){
    if(busy) return;
    var h = (location.hostname || "").toLowerCase();
    if(h !== host && !h.endsWith("." + host)) return;
    if(document.readyState === "loading" || isChallenge()) return;
    busy = true;
    fetch(apiUrl, { credentials: "include", headers: { "Accept": "application/json" } })
      .then(function(r){ if(!r.ok) throw new Error("http " + r.status); return r.text(); })
      .then(function(txt){
        var s = txt.trim();
        if(s.charAt(0) === "{" || s.charAt(0) === "["){
          clearInterval(timer);
          window.chrome.webview.postMessage(JSON.stringify({ body: txt, ua: navigator.userAgent || "" }));
        } else { busy = false; }
      })
      .catch(function(){ busy = false; });
  }, 900);
})();
"@
    $null = $wv.CoreWebView2.AddScriptToExecuteOnDocumentCreatedAsync($injected)
    $wv.CoreWebView2.Navigate($PageUrl)
})

$form.add_Shown({ $null = $wv.EnsureCoreWebView2Async($null) })
[void]$form.ShowDialog()
"##;

    let script_path = std::env::temp_dir().join(format!("junimobox_wv_{}.ps1", std::process::id()));
    fs::write(&script_path, PS_SCRIPT)
        .map_err(|e| format!("写入 Windows WebView2 脚本失败: {e}"))?;

    let mut cmd = std::process::Command::new("powershell.exe");
    cmd.creation_flags(0x0800_0000);
    cmd.args([
        "-NoProfile",
        "-STA",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        &script_path.to_string_lossy(),
        "-PageUrl",
        page_url,
        "-ApiUrl",
        api_url,
        "-TargetHost",
        host,
        "-OutPath",
        &out_path.to_string_lossy(),
    ]);
    let out = cmd.output();
    let _ = fs::remove_file(&script_path);

    if out_path.is_file() {
        let raw = fs::read_to_string(out_path)
            .map_err(|e| format!("读取 WebView2 回传结果失败: {e}"))?;
        let parsed: WebViewFetchResult = serde_json::from_str(&raw)
            .map_err(|e| format!("解析 WebView2 回传 JSON 失败: {e}"))?;
        if !parsed.body.trim().is_empty() {
            return Ok(parsed);
        }
    }

    match out {
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr);
            if err.contains("WEBVIEW2_WINFORMS_NOT_FOUND") {
                // Graceful fallback: open Edge app window so user can view immediately
                let _ = std::process::Command::new("cmd")
                    .creation_flags(0x0800_0000)
                    .args(["/C", "start", "", page_url])
                    .spawn();
                Err("系统未检测到 WebView2 WinForms 组件，已为您在浏览器中打开原页面；可尝试切换「直连模式」或改用 BWIKI 维基源。".to_string())
            } else {
                Err("原生 WebView2 验证窗口已关闭，未获取到数据".to_string())
            }
        }
        Err(e) => Err(format!("启动 Windows WebView2 失败: {e}")),
    }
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
    }
}
