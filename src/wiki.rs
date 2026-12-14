use crate::config::{
    canonical_wiki_builtin_source_id, AppConfig, CustomWikiSource, WikiDisplayMode, WikiNetworkMode,
};
use crate::wiki_webview::{
    self, fetch_via_native_webview, invalidate_cf_session, load_cf_session, url_host,
    WebViewFetchResult,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEFAULT_WIKI_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";
const MAX_CONCURRENT_IMAGES: usize = 3;
const HOST_MIN_GAP_MS: u64 = 180;

pub const MISSING_TITLE_MARKER: &str = "[missingtitle]";
pub const CF_BLOCKED_MARKER: &str = "[cf_blocked]";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WikiLang {
    Zh,
    En,
}

impl WikiLang {
    pub fn from_code(code: &str) -> Self {
        if code.eq_ignore_ascii_case("en") {
            Self::En
        } else {
            Self::Zh
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Zh => "zh",
            Self::En => "en",
        }
    }

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Zh => "中文 Wiki",
            Self::En => "English Wiki",
        }
    }

    pub fn base_url(self) -> &'static str {
        match self {
            Self::Zh => "https://zh.stardewvalleywiki.com",
            Self::En => "https://stardewvalleywiki.com",
        }
    }

    #[allow(dead_code)]
    pub fn api_url(self) -> &'static str {
        match self {
            Self::Zh => "https://zh.stardewvalleywiki.com/mediawiki/api.php",
            Self::En => "https://stardewvalleywiki.com/mediawiki/api.php",
        }
    }

    pub fn default_source_id(self) -> &'static str {
        match self {
            Self::Zh => "stardew_zh",
            Self::En => "stardew_en",
        }
    }

    pub fn opposite(self) -> Self {
        match self {
            Self::Zh => Self::En,
            Self::En => Self::Zh,
        }
    }

    pub fn default_home_page(self) -> &'static str {
        match self {
            Self::Zh => "Stardew_Valley_Wiki",
            Self::En => "Stardew_Valley_Wiki",
        }
    }

    pub fn quick_topics(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::Zh => &[
                ("农作物", "农作物"),
                ("村民", "村民"),
                ("鱼类", "鱼类"),
                ("社区中心", "收集包"),
                ("姜岛", "姜岛"),
                ("铱锭", "铱锭"),
                ("星之果实", "星之果实"),
                ("模组指南", "模组:玩家指南/入门"),
            ],
            Self::En => &[
                ("Crops", "Crops"),
                ("Villagers", "Villagers"),
                ("Fish", "Fish"),
                ("Bundles", "Bundles"),
                ("Ginger Island", "Ginger Island"),
                ("Iridium Bar", "Iridium Bar"),
                ("Stardrop", "Stardrop"),
                ("Modding", "Modding:Player Guide/Getting Started"),
            ],
        }
    }
}

/// A MediaWiki-compatible Stardew Valley Wiki source (built-in or user-defined).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WikiSource {
    pub id: String,
    pub name: String,
    pub short_tag: String,
    pub api_url: String,
    pub article_base_url: String,
    pub lang: WikiLang,
    pub builtin: bool,
    pub default_enabled: bool,
}

impl WikiSource {
    pub fn host(&self) -> String {
        url_host(&self.api_url)
    }

    pub fn origin_base(&self) -> String {
        let s = self.article_base_url.trim().trim_end_matches('/');
        if let Some(rest) = s.strip_prefix("https://") {
            let host = rest.split('/').next().unwrap_or_default();
            format!("https://{host}")
        } else if let Some(rest) = s.strip_prefix("http://") {
            let host = rest.split('/').next().unwrap_or_default();
            format!("http://{host}")
        } else {
            s.to_string()
        }
    }

    pub fn home_title(&self) -> &'static str {
        match self.id.as_str() {
            "sve_wiki_gg" => "Stardew Valley Expanded Wiki",
            "ridgeside_wiki_gg" => "Ridgeside Village Wiki",
            _ => self.lang.default_home_page(),
        }
    }

    pub fn is_expansion_source(&self) -> bool {
        matches!(self.id.as_str(), "sve_wiki_gg" | "ridgeside_wiki_gg")
    }

    pub fn article_url(&self, title: &str) -> String {
        let base = self.article_base_url.trim_end_matches('/');
        format!("{base}/{}", url_encode(&title.replace(' ', "_")))
    }

    pub fn page_api_url(&self, clean_title: &str) -> String {
        format!(
            "{}?action=parse&page={}&prop=text%7Cdisplaytitle%7Csections%7Clanglinks&redirects=1&disableeditsection=1&disabletoc=1&format=json&formatversion=2",
            self.api_url.trim_end_matches('?'),
            url_encode(clean_title)
        )
    }

    pub fn search_api_url(&self, query: &str) -> String {
        format!(
            "{}?action=query&list=search&srsearch={}&srlimit=12&utf8=1&format=json&formatversion=2",
            self.api_url.trim_end_matches('?'),
            url_encode(query)
        )
    }
}

pub fn builtin_wiki_sources() -> Vec<WikiSource> {
    vec![
        WikiSource {
            id: "stardew_zh".into(),
            name: "星露谷官方维基（中文）".into(),
            short_tag: "官方中文".into(),
            api_url: "https://zh.stardewvalleywiki.com/mediawiki/api.php".into(),
            article_base_url: "https://zh.stardewvalleywiki.com".into(),
            lang: WikiLang::Zh,
            builtin: true,
            default_enabled: true,
        },
        WikiSource {
            id: "bwiki_zh".into(),
            name: "BWIKI 星露谷物语百科（B站中文）".into(),
            short_tag: "BWIKI".into(),
            api_url: "https://wiki.biligame.com/stardewvalley/api.php".into(),
            article_base_url: "https://wiki.biligame.com/stardewvalley".into(),
            lang: WikiLang::Zh,
            builtin: true,
            default_enabled: true,
        },
        WikiSource {
            id: "stardew_en".into(),
            name: "Stardew Valley Official Wiki (EN)".into(),
            short_tag: "官方英文".into(),
            api_url: "https://stardewvalleywiki.com/mediawiki/api.php".into(),
            article_base_url: "https://stardewvalleywiki.com".into(),
            lang: WikiLang::En,
            builtin: true,
            default_enabled: true,
        },
        WikiSource {
            id: "stardew_modding".into(),
            name: "Stardew Modding Wiki (wiki.gg)".into(),
            short_tag: "Mod维基".into(),
            api_url: "https://stardewmodding.wiki.gg/api.php".into(),
            article_base_url: "https://stardewmodding.wiki.gg/wiki".into(),
            lang: WikiLang::En,
            builtin: true,
            default_enabled: true,
        },
        WikiSource {
            id: "stardew_fandom".into(),
            name: "Stardew Valley Fandom Wiki".into(),
            short_tag: "Fandom".into(),
            api_url: "https://stardewvalley.fandom.com/api.php".into(),
            article_base_url: "https://stardewvalley.fandom.com/wiki".into(),
            lang: WikiLang::En,
            builtin: true,
            default_enabled: false,
        },
        WikiSource {
            id: "sve_wiki_gg".into(),
            name: "Stardew Valley Expanded Wiki".into(),
            short_tag: "SVE".into(),
            api_url: "https://stardewvalleyexpanded.wiki.gg/api.php".into(),
            article_base_url: "https://stardewvalleyexpanded.wiki.gg/wiki".into(),
            lang: WikiLang::En,
            builtin: true,
            default_enabled: false,
        },
        WikiSource {
            id: "ridgeside_wiki_gg".into(),
            name: "Ridgeside Village Wiki".into(),
            short_tag: "Ridgeside".into(),
            api_url: "https://ridgesidevillage.wiki.gg/api.php".into(),
            article_base_url: "https://ridgesidevillage.wiki.gg/wiki".into(),
            lang: WikiLang::En,
            builtin: true,
            default_enabled: false,
        },
    ]
}

/// Normalizes user-entered custom MediaWiki API URL & optional article base URL.
pub fn normalize_custom_wiki_urls(raw_api: &str, raw_base: &str) -> (String, String) {
    let mut api = raw_api.trim().trim_end_matches('/').to_string();
    if !api.is_empty() && !api.starts_with("http://") && !api.starts_with("https://") {
        api = format!("https://{api}");
    }
    if !api.is_empty() && !api.to_ascii_lowercase().ends_with("api.php") {
        api = format!("{api}/api.php");
    }
    let mut base = raw_base.trim().trim_end_matches('/').to_string();
    if base.is_empty() && !api.is_empty() {
        base = api
            .strip_suffix("/mediawiki/api.php")
            .or_else(|| api.strip_suffix("/w/api.php"))
            .or_else(|| api.strip_suffix("/api.php"))
            .unwrap_or(&api)
            .to_string();
    } else if !base.is_empty() && !base.starts_with("http://") && !base.starts_with("https://") {
        base = format!("https://{base}");
    }
    (api, base)
}

pub fn all_wiki_sources(custom: &[CustomWikiSource]) -> Vec<WikiSource> {
    let mut list = builtin_wiki_sources();
    for c in custom {
        let (api_url, article_base_url) = normalize_custom_wiki_urls(&c.api_url, &c.article_base_url);
        if api_url.is_empty() || c.name.trim().is_empty() {
            continue;
        }
        let short_tag: String = c.name.trim().chars().take(8).collect();
        list.push(WikiSource {
            id: c.id.clone(),
            name: c.name.trim().to_string(),
            short_tag,
            api_url,
            article_base_url,
            lang: WikiLang::from_code(&c.lang),
            builtin: false,
            default_enabled: c.enabled,
        });
    }
    list
}

pub fn find_wiki_source(source_id: &str, custom: &[CustomWikiSource]) -> WikiSource {
    let source_id = canonical_wiki_builtin_source_id(source_id);
    let all = all_wiki_sources(custom);
    all.iter()
        .find(|s| s.id == source_id)
        .cloned()
        .unwrap_or_else(|| all[0].clone())
}

pub fn active_wiki_sources(cfg: &AppConfig) -> Vec<WikiSource> {
    let all = all_wiki_sources(&cfg.wiki_custom_sources);
    let enabled_set: HashSet<&str> = cfg.wiki_enabled_sources.iter()
        .map(|id| canonical_wiki_builtin_source_id(id))
        .collect();
    let mut active: Vec<WikiSource> = all
        .iter()
        .filter(|s| {
            if s.builtin {
                enabled_set.contains(s.id.as_str())
            } else {
                s.default_enabled
            }
        })
        .cloned()
        .collect();
    if active.is_empty() {
        active.push(all[0].clone());
    }
    active
}

pub fn is_allowed_wiki_image_url(url: &str, custom: &[CustomWikiSource]) -> bool {
    let trimmed = url.trim();
    if !trimmed.starts_with("https://") && !trimmed.starts_with("http://") {
        return false;
    }
    let host = url_host(trimmed);
    if host.is_empty() {
        return false;
    }
    const ALLOWED_DOMAINS: &[&str] = &[
        "stardewvalleywiki.com",
        "biligame.com",
        "hdslb.com",
        "wiki.gg",
        "fandom.com",
        "wikia.nocookie.net",
        "huijiwiki.com",
        "huijistatic.com",
    ];
    let host_matches = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
    if ALLOWED_DOMAINS.iter().any(|d| host_matches(d)) {
        return true;
    }
    all_wiki_sources(custom)
        .iter()
        .any(|s| {
            let sh = s.host();
            !sh.is_empty() && host_matches(&sh)
        })
}

/// Network configuration for Wiki HTTP requests.
#[derive(Debug, Clone)]
pub struct WikiFetchConfig {
    session: Arc<Mutex<WikiSession>>,
    pub network_mode: WikiNetworkMode,
    pub proxy_url: String,
}

impl Default for WikiFetchConfig {
    fn default() -> Self {
        Self {
            session: Default::default(),
            network_mode: WikiNetworkMode::Auto,
            proxy_url: String::new(),
        }
    }
}

impl WikiFetchConfig {
    pub fn from_app_config(cfg: &AppConfig) -> Self {
        Self {
            session: Default::default(),
            network_mode: cfg.wiki_network_mode,
            proxy_url: cfg.wiki_proxy_url.trim().to_string(),
        }
    }
}

/// Structured info when a Wiki host triggers Cloudflare 403/429/JS challenge.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CfChallengeInfo {
    pub source_id: String,
    pub source_name: String,
    pub host: String,
    pub page_url: String,
    pub api_url: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiSearchHit {
    #[serde(default = "default_zh_source_id")]
    pub source_id: String,
    #[serde(default = "default_zh_source_tag")]
    pub source_tag: String,
    pub title: String,
    pub snippet: String,
}

fn default_zh_source_id() -> String {
    "stardew_zh".to_string()
}

fn default_zh_source_tag() -> String {
    "官方中文".to_string()
}

/// Merged search entry grouping same-title results from multiple Wiki sources.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AggregatedSearchGroup {
    pub display_title: String,
    pub normalized_key: String,
    pub variants: Vec<WikiSearchHit>,
}

/// Outcome of a single-source or aggregated multi-source search.
#[derive(Debug, Clone)]
pub struct AggregatedSearchOutcome {
    pub groups: Vec<AggregatedSearchGroup>,
    pub cf_blocked: Vec<CfChallengeInfo>,
    pub from_local_index: bool,
    pub error: Option<String>,
}

/// Entry in a page's cross-source version switcher.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiPageVariant {
    pub source_id: String,
    pub source_tag: String,
    pub title: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiSection {
    pub level: u8,
    pub number: String,
    pub title: String,
    pub anchor: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum WikiInline {
    Text { text: String },
    Bold { text: String },
    Italic { text: String },
    Code { text: String },
    Link { text: String, target: String, external: bool },
    InlineImage { url: String, alt: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiInfoboxRow {
    pub label: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiInfobox {
    pub title: String,
    pub image_url: Option<String>,
    pub rows: Vec<WikiInfoboxRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WikiBlock {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph {
        inlines: Vec<WikiInline>,
    },
    List {
        ordered: bool,
        items: Vec<Vec<WikiInline>>,
    },
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    Quote {
        text: String,
    },
    Image {
        url: String,
        alt: String,
        caption: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiPage {
    pub lang: WikiLang,
    #[serde(default = "default_zh_source_id")]
    pub source_id: String,
    #[serde(default = "default_zh_source_tag")]
    pub source_tag: String,
    pub title: String,
    pub display_title: String,
    pub source_url: String,
    pub fetched_at: u64,
    pub from_cache: bool,
    #[serde(default)]
    pub via_webview: bool,
    pub infobox: Option<WikiInfobox>,
    pub sections: Vec<WikiSection>,
    pub blocks: Vec<WikiBlock>,
    pub image_urls: Vec<String>,
    pub langlinks: HashMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct WikiCacheStats {
    pub pages: usize,
    pub searches: usize,
    pub images: usize,
    pub total_bytes: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LocalIndexEntry {
    source_id: String,
    source_tag: String,
    title: String,
    display_title: String,
    snippet: String,
}

pub fn wiki_cache_root() -> PathBuf {
    let dir = AppConfig::data_root_dir().join("wiki_cache");
    let _ = fs::create_dir_all(dir.join("pages"));
    let _ = fs::create_dir_all(dir.join("searches"));
    let _ = fs::create_dir_all(dir.join("images"));
    dir
}

pub fn wiki_cache_stats() -> WikiCacheStats {
    let root = wiki_cache_root();
    let mut stats = WikiCacheStats::default();
    for (sub, counter) in [
        ("pages", &mut stats.pages),
        ("searches", &mut stats.searches),
        ("images", &mut stats.images),
    ] {
        if let Ok(rd) = fs::read_dir(root.join(sub)) {
            for ent in rd.flatten() {
                if let Ok(meta) = ent.metadata() {
                    if meta.is_file() {
                        *counter += 1;
                        stats.total_bytes = stats.total_bytes.saturating_add(meta.len());
                    }
                }
            }
        }
    }
    stats
}

pub fn clear_wiki_cache() {
    let root = wiki_cache_root();
    for sub in ["pages", "searches", "images"] {
        let _ = fs::remove_dir_all(root.join(sub));
        let _ = fs::create_dir_all(root.join(sub));
    }
    let _ = fs::remove_file(root.join("local_index.json"));
}

fn fnv1a_hex(input: &str) -> String {
    let mut hash: u64 = 0xcbf29ce484222325;
    for b in input.as_bytes() {
        hash ^= *b as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}")
}

fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn url_decode(input: &str) -> String {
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

// ============================================================================
// Request Coalescing (Single-Flight) & Per-Host Polite Rate Pacing
// ============================================================================

type InFlightWaiters = HashMap<String, Vec<mpsc::Sender<Result<String, String>>>>;

fn inflight_map() -> &'static Mutex<InFlightWaiters> {
    static MAP: OnceLock<Mutex<InFlightWaiters>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn host_pacing_map() -> &'static Mutex<HashMap<String, Instant>> {
    static MAP: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

fn pace_host_request(host: &str) {
    if host.is_empty() {
        return;
    }
    let sleep_dur = {
        let Ok(mut map) = host_pacing_map().lock() else {
            return;
        };
        let now = Instant::now();
        let min_gap = Duration::from_millis(HOST_MIN_GAP_MS);
        let slot = match map.get(host).copied() {
            Some(last) if last + min_gap > now => last + min_gap,
            _ => now,
        };
        map.insert(host.to_string(), slot);
        slot.checked_duration_since(now)
    };
    if let Some(dur) = sleep_dur {
        thread::sleep(dur);
    }
}

/// Coalesces concurrent requests sharing the same `key` into a single upstream network call.
fn coalesce_text_request(
    key: &str,
    work: impl FnOnce() -> Result<String, String>,
) -> Result<String, String> {
    struct InflightGuard<'a> {
        key: &'a str,
        completed: bool,
    }
    impl Drop for InflightGuard<'_> {
        fn drop(&mut self) {
            if !self.completed {
                let mut map = inflight_map().lock().unwrap_or_else(|e| e.into_inner());
                map.remove(self.key);
            }
        }
    }

    let waiter_rx = {
        let mut map = inflight_map().lock().unwrap_or_else(|e| e.into_inner());
        if let Some(waiters) = map.get_mut(key) {
            let (tx, rx) = mpsc::channel();
            waiters.push(tx);
            Some(rx)
        } else {
            map.insert(key.to_string(), Vec::new());
            None
        }
    };

    if let Some(rx) = waiter_rx {
        return rx
            .recv()
            .unwrap_or_else(|_| Err("合并请求等待结果失败".to_string()));
    }

    let mut guard = InflightGuard { key, completed: false };
    let result = work();

    let waiters = {
        let mut map = inflight_map().lock().unwrap_or_else(|e| e.into_inner());
        guard.completed = true;
        map.remove(key).unwrap_or_default()
    };
    for tx in waiters {
        let _ = tx.send(result.clone());
    }
    result
}

// ============================================================================
// Anti-403 HTTP Transport (OS-Native curl Primary + Direct/Proxy + CF Detection)
// ============================================================================

fn is_cf_challenge_body(status: u16, body: &str) -> bool {
    if matches!(status, 403 | 429 | 503) {
        return true;
    }
    let head: String = body.chars().take(1200).collect();
    let low = head.to_ascii_lowercase();
    low.contains("just a moment")
        || low.contains("cf-browser-verification")
        || low.contains("challenge-platform")
        || low.contains("attention required! | cloudflare")
        || low.contains("enable javascript and cookies to continue")
}

fn format_cf_blocked_err(
    source_id: &str,
    source_name: &str,
    host: &str,
    page_url: &str,
    api_url: &str,
    detail: &str,
) -> String {
    let clean = |s: &str| s.replace('|', " ");
    let clean_url = |s: &str| s.replace('|', "%7C");
    format!(
        "{CF_BLOCKED_MARKER}|{}|{}|{}|{}|{}|{}",
        clean(source_id),
        clean(source_name),
        clean(host),
        clean_url(page_url),
        clean_url(api_url),
        detail
    )
}

pub fn parse_cf_blocked_err(err: &str) -> Option<CfChallengeInfo> {
    let rest = err.strip_prefix(CF_BLOCKED_MARKER)?.strip_prefix('|')?;
    let mut parts = rest.splitn(6, '|');
    let source_id = parts.next()?.to_string();
    let source_name = parts.next()?.to_string();
    let host = parts.next()?.to_string();
    let page_url = parts.next()?.to_string();
    let api_url = parts.next()?.to_string();
    let detail = parts.next().unwrap_or_default().to_string();
    Some(CfChallengeInfo {
        source_id,
        source_name,
        host,
        page_url,
        api_url,
        detail,
    })
}

fn http_agent_direct(ua: &str) -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(14))
        .user_agent(ua)
        .build()
}

fn curl_fetch_raw(
    url: &str,
    accept: &str,
    accept_lang: &str,
    referer: &str,
    use_proxy: bool,
    proxy_url: &str,
) -> Result<(u16, Vec<u8>), String> {
    let host = url_host(url);
    let session = load_cf_session(&host);
    let ua = session
        .as_ref()
        .filter(|s| !s.user_agent.is_empty())
        .map(|s| s.user_agent.as_str())
        .unwrap_or(DEFAULT_WIKI_UA);

    let mut cmd = std::process::Command::new("curl");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.args([
        "-sSL",
        "--compressed",
        "--connect-timeout",
        "8",
        "--max-time",
        "14",
        "-w",
        "\n%{http_code}",
        "-A",
        ua,
        "-H",
        &format!("Accept: {accept}"),
        "-H",
        &format!("Accept-Language: {accept_lang}"),
        "-H",
        &format!("Referer: {referer}"),
        "-H",
        "Sec-Fetch-Dest: empty",
        "-H",
        "Sec-Fetch-Mode: cors",
        "-H",
        "Sec-Fetch-Site: same-origin",
    ]);

    if let Some(ref sess) = session {
        let safe_cookie: String = sess
            .cookie_header
            .chars()
            .filter(|&c| c != '\r' && c != '\n')
            .collect();
        if !safe_cookie.is_empty() {
            cmd.args(["-H", &format!("Cookie: {safe_cookie}")]);
        }
    }

    if !use_proxy {
        cmd.args(["--noproxy", "*"]);
    } else {
        let p = proxy_url.trim();
        let valid_scheme = p.starts_with("http://")
            || p.starts_with("https://")
            || p.starts_with("socks5://")
            || p.starts_with("socks5h://");
        if valid_scheme && !p.contains('\r') && !p.contains('\n') {
            cmd.args(["-x", p]);
        }
    }

    cmd.args(["--max-filesize", "8388608"]);
    cmd.arg(url);

    let out = cmd.output().map_err(|e| format!("调用系统 curl 失败: {e}"))?;
    if !out.status.success() && out.stdout.is_empty() {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("curl 网络连接失败: {stderr}"));
    }

    // Split trailing `\n<http_code>`
    let stdout = out.stdout;
    let Some(nl_pos) = stdout.iter().rposition(|&b| b == b'\n') else {
        return Err("curl 返回格式异常".to_string());
    };
    let code_str = std::str::from_utf8(&stdout[nl_pos + 1..]).unwrap_or_default().trim();
    let status = code_str.parse::<u16>().unwrap_or(0);
    let body = stdout[..nl_pos].to_vec();
    if status == 0 {
        let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(format!("网络连接超时或中断: {stderr}"));
    }
    Ok((status, body))
}

fn fetch_json_with_source(
    api_url: &str,
    page_url: &str,
    source: &WikiSource,
    cfg: &WikiFetchConfig,
) -> Result<Value, String> {
    let host = source.host();
    let cache_key = format!(
        "{}|{}|{:?}",
        source.id,
        fnv1a_hex(api_url),
        cfg.network_mode
    );
    let raw_text = coalesce_text_request(&cache_key, || {
        pace_host_request(&host);
        let accept_lang = match source.lang {
            WikiLang::Zh => "zh-CN,zh;q=0.9,en;q=0.8",
            WikiLang::En => "en-US,en;q=0.9",
        };
        let referer = format!("{}/", source.origin_base());

        let attempts: Vec<bool> = match cfg.network_mode {
            WikiNetworkMode::Direct => vec![false],
            WikiNetworkMode::Proxy => vec![true],
            WikiNetworkMode::Auto => vec![false, true],
        };

        let mut last_cf_detail: Option<String> = None;
        let mut last_err = String::new();

        for use_proxy in attempts {
            match curl_fetch_raw(
                api_url,
                "application/json, text/plain, */*",
                accept_lang,
                &referer,
                use_proxy,
                &cfg.proxy_url,
            ) {
                Ok((status, bytes)) => {
                    let body = String::from_utf8_lossy(&bytes).into_owned();
                    if status == 200
                        && !is_cf_challenge_body(status, &body)
                        && serde_json::from_str::<Value>(&body).is_ok()
                    {
                        return Ok(body);
                    }
                    if is_cf_challenge_body(status, &body) {
                        last_cf_detail = Some(format!(
                            "HTTP {status}（{}通道触发 Cloudflare 防护）",
                            if use_proxy { "代理" } else { "直连" }
                        ));
                    } else {
                        last_err = format!("HTTP {status}");
                    }
                }
                Err(e) => {
                    last_err = e;
                }
            }
        }

        // Secondary fallback: pure-Rust ureq (useful when curl binary is missing)
        if cfg.network_mode != WikiNetworkMode::Proxy {
            let sess = load_cf_session(&host);
            let ua = sess
                .as_ref()
                .filter(|s| !s.user_agent.is_empty())
                .map(|s| s.user_agent.as_str())
                .unwrap_or(DEFAULT_WIKI_UA);
            let mut req = http_agent_direct(ua)
                .get(api_url)
                .set("Accept", "application/json, text/plain, */*")
                .set("Accept-Language", accept_lang)
                .set("Referer", &referer);
            if let Some(ref s) = sess {
                req = req.set("Cookie", &s.cookie_header);
            }
            match req.call() {
                Ok(resp) => {
                    if let Ok(txt) = resp.into_string() {
                        if !is_cf_challenge_body(200, &txt)
                            && serde_json::from_str::<Value>(&txt).is_ok()
                        {
                            return Ok(txt);
                        }
                    }
                }
                Err(e) => {
                    let es = format!("{e}");
                    if es.contains("403") || es.contains("429") {
                        last_cf_detail = Some(es);
                    } else if last_err.is_empty() {
                        last_err = es;
                    }
                }
            }
        }

        if let Some(detail) = last_cf_detail {
            invalidate_cf_session(&host);
            return Err(format_cf_blocked_err(
                &source.id,
                &source.name,
                &host,
                page_url,
                api_url,
                &detail,
            ));
        }

        Err(format!("无法连接 {} API: {last_err}", source.name))
    })?;

    serde_json::from_str::<Value>(&raw_text).map_err(|e| format!("解析 Wiki JSON 失败: {e}"))
}

/// Probes a custom MediaWiki API endpoint (`action=query&meta=siteinfo`) to validate reachability
/// and auto-discover its site name and article base URL.
pub fn probe_custom_wiki_source(
    raw_api: &str,
    cfg: &WikiFetchConfig,
) -> Result<(String, String), String> {
    let (api_url, fallback_base) = normalize_custom_wiki_urls(raw_api, "");
    if api_url.is_empty() {
        return Err("请填写有效的 MediaWiki api.php 地址".to_string());
    }
    let probe_url = format!("{api_url}?action=query&meta=siteinfo&format=json");
    let tmp_source = WikiSource {
        id: "probe".into(),
        name: "自定义维基".into(),
        short_tag: "自定义".into(),
        api_url: api_url.clone(),
        article_base_url: fallback_base.clone(),
        lang: WikiLang::Zh,
        builtin: false,
        default_enabled: true,
    };
    let val = fetch_json_with_source(&probe_url, &fallback_base, &tmp_source, cfg)?;
    let general = val
        .get("query")
        .and_then(|q| q.get("general"))
        .ok_or_else(|| "目标地址未返回标准 MediaWiki siteinfo 数据".to_string())?;
    let sitename = general
        .get("sitename")
        .and_then(|v| v.as_str())
        .unwrap_or("自定义维基")
        .to_string();
    let base = general
        .get("base")
        .and_then(|v| v.as_str())
        .and_then(|b| b.rsplit_once('/').map(|(prefix, _)| prefix.to_string()))
        .unwrap_or(fallback_base);
    Ok((sitename, base))
}

/// Backwards-compatible search helper for official Zh/En Stardew Wiki.
pub fn search_wiki(lang: WikiLang, query: &str) -> Result<Vec<WikiSearchHit>, String> {
    let source = find_wiki_source(lang.default_source_id(), &[]);
    search_wiki_source(&source, query, &WikiFetchConfig::default())
}

pub fn search_wiki_source(
    source: &WikiSource,
    query: &str,
    cfg: &WikiFetchConfig,
) -> Result<Vec<WikiSearchHit>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let url = source.search_api_url(q);
    let page_url = source.article_base_url.clone();
    let resp: Value = fetch_json_with_source(&url, &page_url, source, cfg)?;
    Ok(parse_search_response(&resp, source))
}

fn parse_search_response(resp: &Value, source: &WikiSource) -> Vec<WikiSearchHit> {
    let mut hits = Vec::new();
    if let Some(arr) = resp
        .get("query")
        .and_then(|v| v.get("search"))
        .and_then(|v| v.as_array())
    {
        for item in arr {
            let title = item
                .get("title")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let raw_snip = item
                .get("snippet")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            if !title.is_empty() {
                hits.push(WikiSearchHit {
                    source_id: source.id.clone(),
                    source_tag: source.short_tag.clone(),
                    title,
                    snippet: strip_html_tags(raw_snip),
                });
            }
        }
    }
    hits
}

/// Normalizes a page title the way MediaWiki treats it for lookups: trims, drops any
/// `#anchor`, turns `_` into spaces, collapses runs of whitespace and ignores case.
pub fn normalize_title_key(title: &str) -> String {
    let no_anchor = title.split('#').next().unwrap_or_default();
    no_anchor
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

// Every manager owns its browsing data. Worker clones share only this session;
// no app launch scans or removes the previous on-disk offline archive.
#[derive(Debug, Default)]
struct WikiSession {
    pages: VecDeque<(String, Arc<WikiPage>)>,
    searches: VecDeque<(String, Vec<WikiSearchHit>)>,
    index: Vec<LocalIndexEntry>,
}

impl WikiFetchConfig {
    fn page(&self, source: &str, title: &str) -> Option<WikiPage> {
        let key = mem_key(source, title);
        let cached = self.session.lock().ok()?.pages.iter()
            .find(|(k, _)| k == &key)?.1.clone();
        let mut page = (*cached).clone();
        page.from_cache = true;
        Some(page)
    }

    fn remember(&self, requested: &str, page: &WikiPage) {
        let Ok(mut cache) = self.session.lock() else { return };
        let shared = Arc::new(page.clone());
        for title in [requested, &page.title] {
            let key = mem_key(&page.source_id, title);
            cache.pages.retain(|(k,_)| *k != key);
            cache.pages.push_front((key, shared.clone()));
        }
        cache.pages.truncate(MEM_PAGE_CAP);
        update_local_index(&mut cache.index, page);
        let WikiSession { pages, index, .. } = &mut *cache;
        index.retain(|item| pages.iter().any(|(_, p)| p.source_id == item.source_id && p.title == item.title));
    }
}

fn update_local_index(entries: &mut Vec<LocalIndexEntry>, page: &WikiPage) {
    let norm = normalize_title_key(&page.title);
    entries.retain(|e| !(e.source_id == page.source_id && normalize_title_key(&e.title) == norm));
    let snippet = page
        .blocks
        .iter()
        .find_map(|b| match b {
            WikiBlock::Paragraph { inlines } => {
                let txt: String = inlines
                    .iter()
                    .map(|i| match i {
                        WikiInline::Text { text }
                        | WikiInline::Bold { text }
                        | WikiInline::Italic { text }
                        | WikiInline::Code { text }
                        | WikiInline::Link { text, .. } => text.as_str(),
                        WikiInline::InlineImage { .. } => "",
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                let trimmed = txt.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.chars().take(90).collect::<String>())
                }
            }
            _ => None,
        })
        .unwrap_or_default();
    entries.insert(
        0,
        LocalIndexEntry {
            source_id: page.source_id.clone(),
            source_tag: page.source_tag.clone(),
            title: page.title.clone(),
            display_title: page.display_title.clone(),
            snippet,
        },
    );
}

fn search_local_cache_index(
    cfg: &WikiFetchConfig,
    query: &str,
    allowed_sources: &[WikiSource],
) -> Vec<WikiSearchHit> {
    let q = normalize_title_key(query);
    if q.is_empty() {
        return Vec::new();
    }
    let allowed: HashSet<&str> = allowed_sources.iter().map(|s| s.id.as_str()).collect();
    let Ok(cache) = cfg.session.lock() else {return Vec::new()};
    cache.index.iter()
        .filter(|e| {
            (allowed.is_empty() || allowed.contains(e.source_id.as_str()))
                && (normalize_title_key(&e.title).contains(&q)
                    || normalize_title_key(&e.display_title).contains(&q)
                    || e.snippet.to_lowercase().contains(&q))
        })
        .take(16)
        .cloned()
        .map(|e| WikiSearchHit {
            source_id: e.source_id,
            source_tag: e.source_tag,
            title: e.title,
            snippet: e.snippet,
        })
        .collect()
}

/// Groups search hits from multiple Wiki sources by normalized title, merging identical titles
/// so the user can choose which Wiki source's version to view inside the entry.
pub fn merge_search_hits(hits: Vec<WikiSearchHit>) -> Vec<AggregatedSearchGroup> {
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, AggregatedSearchGroup> = HashMap::new();

    for hit in hits {
        let key = normalize_title_key(&hit.title);
        if key.is_empty() {
            continue;
        }
        if let Some(group) = map.get_mut(&key) {
            if !group.variants.iter().any(|v| v.source_id == hit.source_id) {
                group.variants.push(hit);
            }
        } else {
            order.push(key.clone());
            map.insert(
                key.clone(),
                AggregatedSearchGroup {
                    display_title: hit.title.clone(),
                    normalized_key: key,
                    variants: vec![hit],
                },
            );
        }
    }

    order.into_iter().filter_map(|k| map.remove(&k)).collect()
}

pub fn search_wiki_source_cached(
    source: &WikiSource,
    query: &str,
    cfg: &WikiFetchConfig,
) -> Result<Vec<WikiSearchHit>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    search_wiki_cached_with(cfg, source, q, |query| search_wiki_source(source, query, cfg))
}

fn search_wiki_cached_with(
    cfg: &WikiFetchConfig, source: &WikiSource, query: &str,
    search: impl Fn(&str) -> Result<Vec<WikiSearchHit>, String>,
) -> Result<Vec<WikiSearchHit>, String> {
    let key = mem_key(&source.id, query);
    if let Ok(cache) = cfg.session.lock() {
        if let Some((_, hits)) = cache.searches.iter().find(|(k,_)| *k == key) {
            return Ok(hits.clone());
        }
    }
    let hits = search(query.trim())?;
    if !hits.is_empty() {
        if let Ok(mut cache) = cfg.session.lock() {
            cache.searches.push_front((key, hits.clone()));
            cache.searches.truncate(64);
        }
    }
    Ok(hits)
}

/// Parallel multi-source search with automatic per-source CF isolation, title merging, and offline fallback.
pub fn search_sources_aggregated(
    sources: &[WikiSource],
    query: &str,
    cfg: &WikiFetchConfig,
) -> AggregatedSearchOutcome {
    let q = query.trim();
    if q.is_empty() || sources.is_empty() {
        return AggregatedSearchOutcome {
            groups: Vec::new(),
            cf_blocked: Vec::new(),
            from_local_index: false,
            error: None,
        };
    }

    let handles: Vec<_> = sources
        .iter()
        .cloned()
        .map(|src| {
            let q_owned = q.to_string();
            let cfg_owned = cfg.clone();
            thread::spawn(move || {
                let res = search_wiki_source_cached(&src, &q_owned, &cfg_owned);
                (src, res)
            })
        })
        .collect();

    let mut all_hits: Vec<WikiSearchHit> = Vec::new();
    let mut cf_blocked: Vec<CfChallengeInfo> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    for h in handles {
        if let Ok((_src, res)) = h.join() {
            match res {
                Ok(hits) => all_hits.extend(hits),
                Err(e) => {
                    if let Some(cf) = parse_cf_blocked_err(&e) {
                        cf_blocked.push(cf);
                    } else {
                        errors.push(e);
                    }
                }
            }
        }
    }

    if !all_hits.is_empty() {
        return AggregatedSearchOutcome {
            groups: merge_search_hits(all_hits),
            cf_blocked,
            from_local_index: false,
            error: None,
        };
    }

    // Offline / all-blocked fallback: check local cached page index
    let local_hits = search_local_cache_index(cfg, q, sources);
    if !local_hits.is_empty() {
        return AggregatedSearchOutcome {
            groups: merge_search_hits(local_hits),
            cf_blocked,
            from_local_index: true,
            error: None,
        };
    }

    let err_msg = if !cf_blocked.is_empty() {
        let first = &cf_blocked[0];
        Some(format_cf_blocked_err(
            &first.source_id,
            &first.source_name,
            &first.host,
            &first.page_url,
            &first.api_url,
            &first.detail,
        ))
    } else {
        errors.into_iter().next()
    };

    AggregatedSearchOutcome {
        groups: Vec::new(),
        cf_blocked,
        from_local_index: false,
        error: err_msg,
    }
}

/// Backwards-compatible page fetch for official Zh/En wiki.
pub fn fetch_wiki_page(
    lang: WikiLang,
    title: &str,
    force_refresh: bool,
) -> Result<WikiPage, String> {
    let source = find_wiki_source(lang.default_source_id(), &[]);
    fetch_wiki_page_for_source(&source, title, force_refresh, &WikiFetchConfig::default())
}

pub fn fetch_wiki_page_for_source(
    source: &WikiSource,
    title: &str,
    force_refresh: bool,
    cfg: &WikiFetchConfig,
) -> Result<WikiPage, String> {
    fetch_wiki_page_with(cfg, source, title, force_refresh, |clean_title| {
        fetch_json_with_source(&source.page_api_url(clean_title), &source.article_url(clean_title), source, cfg)
    })
}

fn fetch_wiki_page_with(
    cfg: &WikiFetchConfig, source: &WikiSource, title: &str, force_refresh: bool,
    fetch_json: impl Fn(&str) -> Result<Value, String>,
) -> Result<WikiPage, String> {
    let clean_title = title.split('#').next().unwrap_or_default().trim().replace('_', " ");
    let clean_title = if clean_title.is_empty() {
        source.home_title().replace('_', " ")
    } else {
        clean_title
    };

    if !force_refresh {
        if let Some(cached) = cfg.page(&source.id, &clean_title) {
            return Ok(cached);
        }
    }

    let fetched = fetch_json(&clean_title)
        .and_then(|resp| parse_page_response_for_source(&resp, source, &clean_title, false));

    let page = match fetched {
        Ok(page) => page,
        Err(e) => {
            if let Some(cached) = cfg.page(&source.id, &clean_title) {
                return Ok(cached);
            }
            return Err(e);
        }
    };

    cfg.remember(&clean_title, &page);
    Ok(page)
}

/// Fetches raw parsed MediaWiki HTML for a page using the existing source/proxy/CF session stack.
pub fn fetch_wiki_raw_html_for_source(
    source: &WikiSource,
    title: &str,
    cfg: &WikiFetchConfig,
) -> Result<String, String> {
    let clean_title = title.split('#').next().unwrap_or_default().trim().replace('_', " ");
    let api_url = source.page_api_url(&clean_title);
    let page_url = source.article_url(&clean_title);
    let resp = fetch_json_with_source(&api_url, &page_url, source, cfg)?;
    if let Some(err) = resp.get("error") {
        let info = err.get("info").and_then(|v| v.as_str()).unwrap_or("wiki api error");
        return Err(info.to_string());
    }
    let parse = resp.get("parse").ok_or_else(|| "missing parse payload".to_string())?;
    let html = parse
        .get("text")
        .and_then(|t| t.as_str().or_else(|| t.get("*").and_then(|v| v.as_str())))
        .unwrap_or_default();
    if html.is_empty() {
        return Err("empty wiki html".to_string());
    }
    Ok(html.to_string())
}

pub fn parse_page_response_for_source(
    resp: &Value,
    source: &WikiSource,
    clean_title: &str,
    via_webview: bool,
) -> Result<WikiPage, String> {
    let clean_title = clean_title.to_string();
    if let Some(err) = resp.get("error") {
        let code = err.get("code").and_then(|v| v.as_str()).unwrap_or_default();
        let info = err
            .get("info")
            .and_then(|v| v.as_str())
            .unwrap_or("未找到对应词条");
        if code == "missingtitle" || code == "invalidtitle" {
            return Err(format!("{MISSING_TITLE_MARKER} 百科里没有叫「{clean_title}」的词条"));
        }
        return Err(format!("Wiki 词条「{clean_title}」加载失败: {info}"));
    }

    let parse = resp
        .get("parse")
        .ok_or_else(|| "MediaWiki 返回数据缺少 parse 字段".to_string())?;

    let canonical_title = parse
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or(&clean_title)
        .to_string();
    let display_title = strip_html_tags(
        parse
            .get("displaytitle")
            .and_then(|v| v.as_str())
            .unwrap_or(&canonical_title),
    );
    let html = parse
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or_default();

    let mut sections = Vec::new();
    if let Some(arr) = parse.get("sections").and_then(|v| v.as_array()) {
        for s in arr {
            let level = s
                .get("level")
                .and_then(|v| v.as_str())
                .and_then(|v| v.parse::<u8>().ok())
                .unwrap_or(2);
            let number = s
                .get("number")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            let title_s = strip_html_tags(s.get("line").and_then(|v| v.as_str()).unwrap_or_default());
            let anchor = s
                .get("anchor")
                .and_then(|v| v.as_str())
                .unwrap_or_default()
                .to_string();
            if !title_s.is_empty() {
                sections.push(WikiSection {
                    level,
                    number,
                    title: title_s,
                    anchor,
                });
            }
        }
    }

    let mut langlinks = HashMap::new();
    if let Some(arr) = parse.get("langlinks").and_then(|v| v.as_array()) {
        for item in arr {
            if let (Some(l), Some(t)) = (
                item.get("lang").and_then(|v| v.as_str()),
                item.get("title").and_then(|v| v.as_str()),
            ) {
                langlinks.insert(l.to_string(), t.to_string());
            }
        }
    }

    let origin_base = source.origin_base();
    let (infobox, blocks, image_urls) = parse_mediawiki_html_with_base(html, &origin_base);

    let page = WikiPage {
        lang: source.lang,
        source_id: source.id.clone(),
        source_tag: source.short_tag.clone(),
        title: canonical_title.clone(),
        display_title: if display_title.is_empty() {
            canonical_title.clone()
        } else {
            display_title
        },
        source_url: source.article_url(&canonical_title),
        fetched_at: now_unix_secs(),
        from_cache: false,
        via_webview,
        infobox,
        sections,
        blocks,
        image_urls,
        langlinks,
    };

    Ok(page)
}

/// Download image bytes for the session texture cache; never reuse or persist a file.
pub fn fetch_or_load_cached_image(url: &str) -> Result<Vec<u8>, String> {
    fetch_or_load_cached_image_with_cfg(url, &WikiFetchConfig::default())
}

pub fn fetch_or_load_cached_image_with_cfg(
    url: &str,
    cfg: &WikiFetchConfig,
) -> Result<Vec<u8>, String> {
    let host = url_host(url);
    pace_host_request(&host);
    let referer = format!("https://{host}/");
    let attempts: Vec<bool> = match cfg.network_mode {
        WikiNetworkMode::Direct => vec![false],
        WikiNetworkMode::Proxy => vec![true],
        WikiNetworkMode::Auto => vec![false, true],
    };

    for use_proxy in attempts {
        if let Ok((status, bytes)) = curl_fetch_raw(
            url,
            "image/avif,image/webp,image/apng,image/*,*/*;q=0.8",
            "zh-CN,zh;q=0.9,en;q=0.8",
            &referer,
            use_proxy,
            &cfg.proxy_url,
        ) {
            if status == 200 && !bytes.is_empty() && bytes.len() <= 8 * 1024 * 1024 {
                return Ok(bytes);
            }
        }
    }

    if cfg.network_mode != WikiNetworkMode::Proxy {
        let agent = http_agent_direct(DEFAULT_WIKI_UA);
        if let Ok(resp) = agent.get(url).set("Referer", &referer).call() {
            let mut bytes = Vec::new();
            use std::io::Read;
            if resp
                .into_reader()
                .take(8 * 1024 * 1024)
                .read_to_end(&mut bytes)
                .is_ok()
                && !bytes.is_empty()
            {
                return Ok(bytes);
            }
        }
    }

    Err("拉取图片失败".to_string())
}

#[allow(dead_code)]
pub fn resolve_media_url(src: &str, lang: WikiLang) -> String {
    resolve_media_url_with_base(src, lang.base_url())
}

pub fn resolve_media_url_with_base(src: &str, base_url: &str) -> String {
    let s = src.trim();
    let base = base_url.trim_end_matches('/');
    if s.starts_with("https://") || s.starts_with("http://") {
        s.to_string()
    } else if s.starts_with("//") {
        format!("https:{s}")
    } else if s.starts_with('/') {
        format!("{base}{s}")
    } else {
        format!("{base}/{s}")
    }
}

#[cfg(test)]
pub fn parse_mediawiki_html(
    html: &str,
    lang: WikiLang,
) -> (Option<WikiInfobox>, Vec<WikiBlock>, Vec<String>) {
    parse_mediawiki_html_with_base(html, lang.base_url())
}

pub fn parse_mediawiki_html_with_base(
    html: &str,
    base_url: &str,
) -> (Option<WikiInfobox>, Vec<WikiBlock>, Vec<String>) {
    let cleaned = strip_noise_elements(html);
    let mut infobox: Option<WikiInfobox> = None;
    let mut blocks: Vec<WikiBlock> = Vec::new();
    let mut image_urls: Vec<String> = Vec::new();
    let mut seen_imgs: HashSet<String> = HashSet::new();

    let mut register_img = |u: String| {
        if !u.is_empty() && seen_imgs.insert(u.clone()) {
            image_urls.push(u);
        }
    };

    // 1. Extract Infobox table if present (`id="infoboxtable"` or `class="...infobox..."`)
    let mut body = cleaned.clone();
    if let Some((start, end, table_html)) = extract_first_table_matching(&body, |tag| {
        tag.contains("infoboxtable") || tag.contains("infobox")
    }) {
        let ib = parse_infobox_table(&table_html, base_url);
        if let Some(ref u) = ib.image_url {
            register_img(u.clone());
        }
        if !ib.rows.is_empty() || ib.image_url.is_some() {
            infobox = Some(ib);
        }
        body.replace_range(start..end, "\n");
    }

    // 2. Scan top-level semantic HTML blocks sequentially
    let bytes = body.as_bytes();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(lt_rel) = body[pos..].find('<') else {
            break;
        };
        let lt = pos + lt_rel;
        let Some(gt_rel) = body[lt..].find('>') else {
            break;
        };
        let gt = lt + gt_rel;
        let open_tag = &body[lt + 1..gt];
        let tag_lower = open_tag
            .split_whitespace()
            .next()
            .unwrap_or_default()
            .trim_start_matches('/')
            .to_ascii_lowercase();

        if open_tag.starts_with('/') || open_tag.starts_with('!') {
            pos = gt + 1;
            continue;
        }

        match tag_lower.as_str() {
            "h2" | "h3" | "h4" => {
                if let Some((inner, next_pos)) = extract_balanced_tag(&body, lt, &tag_lower) {
                    let level = tag_lower[1..].parse::<u8>().unwrap_or(2);
                    let text = normalize_whitespace(&strip_html_tags(&inner));
                    if !text.is_empty() && text != "目录" && text != "Contents" {
                        blocks.push(WikiBlock::Heading { level, text });
                    }
                    pos = next_pos;
                    continue;
                }
            }
            "p" => {
                if let Some((inner, next_pos)) = extract_balanced_tag(&body, lt, "p") {
                    let inlines = parse_inlines(&inner, base_url, &mut register_img);
                    if !inlines.is_empty() {
                        blocks.push(WikiBlock::Paragraph { inlines });
                    }
                    pos = next_pos;
                    continue;
                }
            }
            "ul" | "ol" => {
                if let Some((inner, next_pos)) = extract_balanced_tag(&body, lt, &tag_lower) {
                    let ordered = tag_lower == "ol";
                    let items = parse_list_items(&inner, base_url, &mut register_img);
                    if !items.is_empty() {
                        blocks.push(WikiBlock::List { ordered, items });
                    }
                    pos = next_pos;
                    continue;
                }
            }
            "blockquote" => {
                if let Some((inner, next_pos)) = extract_balanced_tag(&body, lt, "blockquote") {
                    let text = normalize_whitespace(&strip_html_tags(&inner));
                    if !text.is_empty() {
                        blocks.push(WikiBlock::Quote { text });
                    }
                    pos = next_pos;
                    continue;
                }
            }
            "table" => {
                if let Some((inner, next_pos)) = extract_balanced_tag(&body, lt, "table") {
                    // Skip navigation/footer boxes (`navbox`)
                    let open_low = open_tag.to_ascii_lowercase();
                    if !open_low.contains("navbox") {
                        let (headers, rows) = parse_wikitable(&inner);
                        if !headers.is_empty() || !rows.is_empty() {
                            blocks.push(WikiBlock::Table { headers, rows });
                        }
                    }
                    pos = next_pos;
                    continue;
                }
            }
            "figure" => {
                if let Some((inner, next_pos)) = extract_balanced_tag(&body, lt, "figure") {
                    if let Some((src, alt)) = extract_first_img(&inner) {
                        let url = resolve_media_url_with_base(&src, base_url);
                        register_img(url.clone());
                        let caption = extract_tag_text(&inner, "figcaption");
                        blocks.push(WikiBlock::Image { url, alt, caption });
                    }
                    pos = next_pos;
                    continue;
                }
            }
            _ => {}
        }
        pos = gt + 1;
    }

    (infobox, blocks, image_urls)
}

fn strip_noise_elements(html: &str) -> String {
    let mut s = html.to_string();
    for tag in ["script", "style", "noscript"] {
        loop {
            let low = s.to_ascii_lowercase();
            let open_pat = format!("<{tag}");
            let Some(start) = low.find(&open_pat) else {
                break;
            };
            let close_pat = format!("</{tag}>");
            if let Some(end_rel) = low[start..].find(&close_pat) {
                s.replace_range(start..start + end_rel + close_pat.len(), "");
            } else {
                break;
            }
        }
    }
    // Strip HTML comments
    while let Some(start) = s.find("<!--") {
        if let Some(end_rel) = s[start..].find("-->") {
            s.replace_range(start..start + end_rel + 3, "");
        } else {
            break;
        }
    }
    s
}

fn extract_balanced_tag(html: &str, start_lt: usize, tag: &str) -> Option<(String, usize)> {
    let open_gt = html[start_lt..].find('>')? + start_lt;
    let content_start = open_gt + 1;
    let open_prefix = format!("<{tag}");
    let close_prefix = format!("</{tag}");
    let low = html.to_ascii_lowercase();

    let mut depth = 1usize;
    let mut cursor = content_start;
    while cursor < low.len() {
        let next_open = low[cursor..].find(&open_prefix).map(|i| cursor + i);
        let next_close = low[cursor..].find(&close_prefix).map(|i| cursor + i);
        match (next_open, next_close) {
            (_, None) => return None,
            (Some(o), Some(c)) if o < c => {
                // Ensure tag boundary (`<p>` or `<p ` not `<pre>`)
                let after = low.as_bytes().get(o + open_prefix.len()).copied().unwrap_or(b' ');
                if matches!(after, b' ' | b'>' | b'/' | b'\n' | b'\r' | b'\t') {
                    depth += 1;
                }
                cursor = o + open_prefix.len();
            }
            (_, Some(c)) => {
                let close_gt = low[c..].find('>')? + c;
                depth -= 1;
                if depth == 0 {
                    return Some((html[content_start..c].to_string(), close_gt + 1));
                }
                cursor = close_gt + 1;
            }
        }
    }
    None
}

fn extract_first_table_matching(
    html: &str,
    predicate: impl Fn(&str) -> bool,
) -> Option<(usize, usize, String)> {
    let low = html.to_ascii_lowercase();
    let mut cursor = 0;
    while let Some(rel) = low[cursor..].find("<table") {
        let start = cursor + rel;
        let gt = low[start..].find('>')? + start;
        let open_tag = &low[start..=gt];
        if predicate(open_tag) {
            if let Some((inner, next_pos)) = extract_balanced_tag(html, start, "table") {
                return Some((start, next_pos, inner));
            }
        }
        cursor = gt + 1;
    }
    None
}

fn parse_infobox_table(table_inner: &str, base_url: &str) -> WikiInfobox {
    let mut title = String::new();
    let mut image_url = None;
    let mut rows = Vec::new();

    if let Some((src, _)) = extract_first_img(table_inner) {
        image_url = Some(resolve_media_url_with_base(&src, base_url));
    }

    let mut pos = 0;
    let low = table_inner.to_ascii_lowercase();
    while let Some(rel) = low[pos..].find("<tr") {
        let tr_start = pos + rel;
        let Some((tr_inner, next_pos)) = extract_balanced_tag(table_inner, tr_start, "tr") else {
            break;
        };
        let cells = extract_cells(&tr_inner);
        if cells.len() == 1 && title.is_empty() && !cells[0].1.is_empty() {
            title = cells[0].1.clone();
        } else if cells.len() >= 2 {
            let label = cells[0].1.clone();
            let value = cells[1..].iter().map(|c| c.1.as_str()).collect::<Vec<_>>().join(" / ");
            if !label.is_empty() && !value.is_empty() {
                rows.push(WikiInfoboxRow { label, value });
            }
        }
        pos = next_pos;
    }

    WikiInfobox {
        title,
        image_url,
        rows,
    }
}

fn parse_wikitable(table_inner: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let mut headers = Vec::new();
    let mut rows = Vec::new();
    let low = table_inner.to_ascii_lowercase();
    let mut pos = 0;

    while let Some(rel) = low[pos..].find("<tr") {
        let tr_start = pos + rel;
        let Some((tr_inner, next_pos)) = extract_balanced_tag(table_inner, tr_start, "tr") else {
            break;
        };
        let cells = extract_cells(&tr_inner);
        if !cells.is_empty() {
            let all_th = cells.iter().all(|(is_th, _)| *is_th);
            let texts: Vec<String> = cells.into_iter().map(|(_, t)| t).collect();
            if all_th && headers.is_empty() {
                headers = texts;
            } else if texts.iter().any(|t| !t.is_empty()) {
                rows.push(texts);
            }
        }
        pos = next_pos;
        if rows.len() >= 60 {
            break;
        }
    }

    (headers, rows)
}

fn extract_cells(tr_inner: &str) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let low = tr_inner.to_ascii_lowercase();
    let mut pos = 0;
    while pos < low.len() {
        let next_th = low[pos..].find("<th").map(|i| pos + i);
        let next_td = low[pos..].find("<td").map(|i| pos + i);
        let (is_th, start, tag) = match (next_th, next_td) {
            (Some(a), Some(b)) if a < b => (true, a, "th"),
            (Some(_), Some(b)) => (false, b, "td"),
            (Some(a), None) => (true, a, "th"),
            (None, Some(b)) => (false, b, "td"),
            (None, None) => break,
        };
        let Some((inner, next_pos)) = extract_balanced_tag(tr_inner, start, tag) else {
            break;
        };
        let text = normalize_whitespace(&strip_html_tags(&inner));
        out.push((is_th, text));
        pos = next_pos;
    }
    out
}

fn parse_list_items(
    list_inner: &str,
    base_url: &str,
    register_img: &mut impl FnMut(String),
) -> Vec<Vec<WikiInline>> {
    let mut items = Vec::new();
    let low = list_inner.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(rel) = low[pos..].find("<li") {
        let start = pos + rel;
        let Some((inner, next_pos)) = extract_balanced_tag(list_inner, start, "li") else {
            break;
        };
        let inlines = parse_inlines(&inner, base_url, register_img);
        if !inlines.is_empty() {
            items.push(inlines);
        }
        pos = next_pos;
        if items.len() >= 80 {
            break;
        }
    }
    items
}

fn parse_inlines(
    html: &str,
    base_url: &str,
    register_img: &mut impl FnMut(String),
) -> Vec<WikiInline> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    let bytes = html.as_bytes();

    while pos < bytes.len() {
        if let Some(lt_rel) = html[pos..].find('<') {
            if lt_rel > 0 {
                let raw = decode_html_entities(&html[pos..pos + lt_rel]);
                let clean = normalize_inline_space(&raw);
                if !clean.is_empty() {
                    out.push(WikiInline::Text { text: clean });
                }
            }
            let lt = pos + lt_rel;
            let Some(gt_rel) = html[lt..].find('>') else {
                break;
            };
            let gt = lt + gt_rel;
            let tag_content = &html[lt + 1..gt];
            let tag_name = tag_content
                .split_whitespace()
                .next()
                .unwrap_or_default()
                .trim_start_matches('/')
                .to_ascii_lowercase();

            if tag_content.starts_with('/') {
                pos = gt + 1;
                continue;
            }

            match tag_name.as_str() {
                "b" | "strong" => {
                    if let Some((inner, next_pos)) = extract_balanced_tag(html, lt, &tag_name) {
                        let t = normalize_whitespace(&strip_html_tags(&inner));
                        if !t.is_empty() {
                            out.push(WikiInline::Bold { text: t });
                        }
                        pos = next_pos;
                        continue;
                    }
                }
                "i" | "em" => {
                    if let Some((inner, next_pos)) = extract_balanced_tag(html, lt, &tag_name) {
                        let t = normalize_whitespace(&strip_html_tags(&inner));
                        if !t.is_empty() {
                            out.push(WikiInline::Italic { text: t });
                        }
                        pos = next_pos;
                        continue;
                    }
                }
                "code" => {
                    if let Some((inner, next_pos)) = extract_balanced_tag(html, lt, "code") {
                        let t = normalize_whitespace(&strip_html_tags(&inner));
                        if !t.is_empty() {
                            out.push(WikiInline::Code { text: t });
                        }
                        pos = next_pos;
                        continue;
                    }
                }
                "a" => {
                    let href = extract_attr(tag_content, "href").unwrap_or_default();
                    if let Some((inner, next_pos)) = extract_balanced_tag(html, lt, "a") {
                        if let Some((src, alt)) = extract_first_img(&inner) {
                            let url = resolve_media_url_with_base(&src, base_url);
                            register_img(url.clone());
                            out.push(WikiInline::InlineImage { url, alt });
                        }
                        let text = normalize_whitespace(&strip_html_tags(&inner));
                        if !text.is_empty() {
                            if let Some(wiki_target) = parse_internal_wiki_href(&href) {
                                out.push(WikiInline::Link {
                                    text,
                                    target: wiki_target,
                                    external: false,
                                });
                            } else if href.starts_with("http://") || href.starts_with("https://") {
                                out.push(WikiInline::Link {
                                    text,
                                    target: href,
                                    external: true,
                                });
                            } else {
                                out.push(WikiInline::Text { text });
                            }
                        }
                        pos = next_pos;
                        continue;
                    }
                }
                "img" => {
                    if let Some(src) = extract_attr(tag_content, "src") {
                        let alt = extract_attr(tag_content, "alt").unwrap_or_default();
                        let url = resolve_media_url_with_base(&src, base_url);
                        register_img(url.clone());
                        out.push(WikiInline::InlineImage { url, alt });
                    }
                }
                "br" => {
                    out.push(WikiInline::Text {
                        text: "\n".to_string(),
                    });
                }
                _ => {}
            }
            pos = gt + 1;
        } else {
            let raw = decode_html_entities(&html[pos..]);
            let clean = normalize_inline_space(&raw);
            if !clean.is_empty() {
                out.push(WikiInline::Text { text: clean });
            }
            break;
        }
    }

    out
}

fn parse_internal_wiki_href(href: &str) -> Option<String> {
    if !href.starts_with('/') || href.starts_with("//") || href.starts_with("/mediawiki/") {
        return None;
    }
    let raw_path = href.trim_start_matches('/').split('#').next().unwrap_or_default();
    let raw_path = raw_path.split('?').next().unwrap_or_default();
    let path = raw_path
        .strip_prefix("wiki/")
        .or_else(|| raw_path.strip_prefix("stardewvalley/"))
        .unwrap_or(raw_path);
    if path.is_empty()
        || path.starts_with("Special:")
        || path.starts_with("File:")
        || path.starts_with("index.php")
    {
        return None;
    }
    let decoded = url_decode(path).replace('_', " ");
    if decoded.is_empty() {
        None
    } else {
        Some(decoded)
    }
}

fn extract_first_img(html: &str) -> Option<(String, String)> {
    let low = html.to_ascii_lowercase();
    let idx = low.find("<img")?;
    let gt = html[idx..].find('>')? + idx;
    let tag = &html[idx + 1..gt];
    let src = extract_attr(tag, "src")?;
    let alt = extract_attr(tag, "alt").unwrap_or_default();
    Some((src, alt))
}

fn extract_tag_text(html: &str, tag: &str) -> String {
    let low = html.to_ascii_lowercase();
    let pat = format!("<{tag}");
    if let Some(idx) = low.find(&pat) {
        if let Some((inner, _)) = extract_balanced_tag(html, idx, tag) {
            return normalize_whitespace(&strip_html_tags(&inner));
        }
    }
    String::new()
}

fn extract_attr(tag: &str, attr: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    let pat_dq = format!("{attr}=\"");
    if let Some(idx) = low.find(&pat_dq) {
        let start = idx + pat_dq.len();
        if let Some(end_rel) = tag[start..].find('"') {
            return Some(decode_html_entities(&tag[start..start + end_rel]));
        }
    }
    let pat_sq = format!("{attr}='");
    if let Some(idx) = low.find(&pat_sq) {
        let start = idx + pat_sq.len();
        if let Some(end_rel) = tag[start..].find('\'') {
            return Some(decode_html_entities(&tag[start..start + end_rel]));
        }
    }
    None
}

pub fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_html_entities(&out)
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&nbsp;", " ")
        .replace("&#160;", " ")
        .replace("&mdash;", "—")
        .replace("&ndash;", "–")
}

fn normalize_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn normalize_inline_space(s: &str) -> String {
    if s.trim().is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(s.len());
    let mut last_space = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(ch);
            last_space = false;
        }
    }
    out
}


/// Async manager for egui native Wiki tab (non-blocking multi-source search, page fetch,
/// bounded image queue, and OS-native WebView closed-loop Cloudflare verification).
pub enum WikiImageState {
    Ready(egui::TextureHandle),
    Loading,
    Failed,
}

const MEM_PAGE_CAP: usize = 64;
const TEXTURE_CAP: usize = 48;

type PageResult = (String, String, Result<WikiPage, String>);

struct WebViewTaskResult {
    source: WikiSource,
    title: Option<String>,
    is_search: bool,
    res: Result<WebViewFetchResult, String>,
}

pub struct WikiManager {
    pub lang: WikiLang,
    pub active_source_id: String,
    pub query: String,
    pub search_groups: Vec<AggregatedSearchGroup>,
    pub search_cf_warnings: Vec<CfChallengeInfo>,
    pub searching: bool,
    pub current_page: Option<WikiPage>,
    /// Available versions of the currently viewed entry across different Wiki sources.
    pub current_variants: Vec<WikiPageVariant>,
    pub loading_page: bool,
    pub webview_verifying: bool,
    pub pending_cf: Option<CfChallengeInfo>,
    pub last_error: Option<String>,
    pub notice: Option<String>,
    pub history: Vec<(String, String)>,
    pub history_idx: Option<usize>,
    pub textures: HashMap<String, egui::TextureHandle>,
    texture_last_used: HashMap<String, u64>,
    frame: u64,
    in_flight_images: HashSet<String>,
    pending_images: VecDeque<String>,
    failed_images: HashSet<String>,
    pub at_home: bool,
    pub recent_searches: Vec<String>,
    fetch_cfg: WikiFetchConfig,
    display_mode: WikiDisplayMode,
    preferences: Option<(WikiDisplayMode, Option<String>)>,
    configured_search_source_id: Option<String>,
    active_sources: Vec<WikiSource>,
    all_custom_sources: Vec<CustomWikiSource>,
    search_rx: Option<Receiver<AggregatedSearchOutcome>>,
    page_rx: Option<Receiver<PageResult>>,
    webview_rx: Option<Receiver<WebViewTaskResult>>,
    img_tx: mpsc::Sender<(String, Option<egui::ColorImage>)>,
    img_rx: Receiver<(String, Option<egui::ColorImage>)>,
}

fn mem_key(source_id: &str, title: &str) -> String {
    format!("{source_id}|{}", normalize_title_key(title))
}

impl WikiManager {
    pub fn new(initial_lang: WikiLang) -> Self {
        let (img_tx, img_rx) = mpsc::channel();
        let active_sources = builtin_wiki_sources()
            .into_iter()
            .filter(|s| s.default_enabled)
            .collect();
        Self {
            lang: initial_lang,
            active_source_id: initial_lang.default_source_id().to_string(),
            query: String::new(),
            search_groups: Vec::new(),
            search_cf_warnings: Vec::new(),
            searching: false,
            current_page: None,
            current_variants: Vec::new(),
            loading_page: false,
            webview_verifying: false,
            pending_cf: None,
            last_error: None,
            notice: None,
            history: Vec::new(),
            history_idx: None,
            textures: HashMap::new(),
            texture_last_used: HashMap::new(),
            frame: 0,
            in_flight_images: HashSet::new(),
            pending_images: VecDeque::new(),
            failed_images: HashSet::new(),
            at_home: true,
            recent_searches: Vec::new(),
            fetch_cfg: WikiFetchConfig::default(),
            display_mode: WikiDisplayMode::Aggregate,
            preferences: None,
            configured_search_source_id: None,
            active_sources,
            all_custom_sources: Vec::new(),
            search_rx: None,
            page_rx: None,
            webview_rx: None,
            img_tx,
            img_rx,
        }
    }

    /// Synchronizes runtime Wiki network/source settings from `AppConfig`.
    pub fn sync_config(&mut self, cfg: &AppConfig) {
        self.fetch_cfg.network_mode = cfg.wiki_network_mode;
        self.fetch_cfg.proxy_url = cfg.wiki_proxy_url.trim().to_owned();
        let active_sources = active_wiki_sources(cfg);
        let preferences = (cfg.wiki_display_mode, cfg.wiki_selected_source_id.clone());
        // A network/font setting change must not silently broaden a single-site query.
        if self.preferences.as_ref() == Some(&preferences) && self.active_sources == active_sources
            && self.all_custom_sources == cfg.wiki_custom_sources {
            return;
        }
        self.preferences = Some(preferences);
        if self.active_sources != active_sources {
            self.clear_memory_cache();
            self.history.clear();
            self.history_idx = None;
            if !self.at_home { self.show_sources(); }
        }
        let selected = if cfg.wiki_display_mode == WikiDisplayMode::Selected {
            cfg.wiki_selected_source_id.as_deref()
                .map(canonical_wiki_builtin_source_id)
                .and_then(|id| active_sources.iter().find(|s| s.id == id))
        } else {
            None
        };
        let source = selected
            .or_else(|| active_sources.iter().find(|s| s.id == self.active_source_id))
            .or_else(|| active_sources.first());
        let source_changed = source.is_some_and(|source| source.id != self.active_source_id);
        if source_changed || self.display_mode != cfg.wiki_display_mode || self.active_sources != active_sources {
            self.clear_search_results();
        }
        if let Some(source) = source.filter(|_| source_changed) {
            self.active_source_id = source.id.clone();
            self.lang = source.lang;
            self.page_rx = None;
            self.loading_page = false;
            self.current_page = None;
            self.current_variants.clear();
            self.pending_cf = None;
            self.last_error = None;
            self.notice = None;
        }
        self.display_mode = cfg.wiki_display_mode;
        self.configured_search_source_id = selected.map(|s| s.id.clone());
        self.all_custom_sources = cfg.wiki_custom_sources.clone();
        self.active_sources = active_sources;
    }

    pub fn active_sources(&self) -> &[WikiSource] {
        &self.active_sources
    }

    pub fn current_source(&self) -> WikiSource {
        find_wiki_source(&self.active_source_id, &self.all_custom_sources)
    }

    pub fn clear_memory_cache(&mut self) {
        self.fetch_cfg.session = Default::default();
        self.textures.clear();
        self.texture_last_used.clear();
        self.failed_images.clear();
        self.pending_images.clear();
    }

    fn clear_search_results(&mut self) {
        self.search_rx = None;
        self.searching = false;
        self.search_groups.clear();
        self.search_cf_warnings.clear();
    }

    fn selected_search_source(&self) -> Option<&WikiSource> {
        self.configured_search_source_id.as_deref()
            .and_then(|id| self.active_sources.iter().find(|source| source.id == id))
            .or_else(|| self.active_sources.iter().find(|source| source.id == self.active_source_id))
            .or_else(|| self.active_sources.first())
    }

    fn sources_for_search(&self) -> Vec<WikiSource> {
        match self.display_mode {
            WikiDisplayMode::Aggregate => self.active_sources.clone(),
            WikiDisplayMode::Selected => self.selected_search_source().cloned().into_iter().collect(),
        }
    }

    pub fn single_source(&self) -> bool {
        self.display_mode == WikiDisplayMode::Selected
    }

    pub fn show_sources(&mut self) {
        self.at_home = true;
        self.page_rx = None;
        self.webview_rx = None;
        self.webview_verifying = false;
        self.loading_page = false;
        self.pending_images.clear();
        self.clear_search_results();
        self.query.clear();
        self.current_page = None;
        self.current_variants.clear();
        self.last_error = None;
        self.notice = None;
        self.pending_cf = None;
    }

    /// Home choices apply only to this session. Never subscribe to a source
    /// or issue a network request merely by displaying the picker.
    pub fn choose_source(&mut self, id: Option<&str>) -> bool {
        if let Some(id) = id {
            let Some(source) = self.active_sources.iter().find(|s| s.id == id) else {return false};
            self.active_source_id = source.id.clone();
            self.lang = source.lang;
            self.display_mode = WikiDisplayMode::Selected;
        } else {
            self.display_mode = WikiDisplayMode::Aggregate;
        }
        self.configured_search_source_id = id.map(str::to_owned);
        self.at_home = false;
        true
    }

    pub fn submit_query(&mut self) {
        let q = self.query.trim().to_owned();
        if q.is_empty() {return}
        self.at_home = false;
        self.recent_searches.retain(|old| old != &q);
        self.recent_searches.insert(0, q.clone());
        self.recent_searches.truncate(10);
        if !self.single_source() || !self.open_cached_search_result(&q) {
            self.trigger_search();
        }
    }

    pub fn trigger_search(&mut self) {
        let q = self.query.trim().to_string();
        if q.is_empty() {
            self.clear_search_results();
            return;
        }
        self.at_home = false;
        let sources = self.sources_for_search();
        let cfg = self.fetch_cfg.clone();
        let (tx, rx) = mpsc::channel();
        self.searching = true;
        self.last_error = None;
        self.pending_cf = None;
        self.search_rx = Some(rx);
        thread::spawn(move || {
            let _ = tx.send(search_sources_aggregated(&sources, &q, &cfg));
        });
    }

    pub fn local_matches(&self, query: &str) -> Vec<WikiSearchHit> {
        search_local_cache_index(&self.fetch_cfg, query, &self.sources_for_search())
    }

    fn has_cached_page_in(&self, source: &WikiSource, title: &str) -> bool {
        let key = mem_key(&source.id, title);
        self.fetch_cfg.session.lock().is_ok_and(|cache| cache.pages.iter().any(|(k,_)| *k == key))
    }

    #[allow(dead_code)]
    pub fn has_cached_page(&self, _lang: WikiLang, title: &str) -> bool {
        self.selected_search_source()
            .is_some_and(|source| self.has_cached_page_in(source, title))
    }

    /// Open an exact cached search hit in the configured wiki, not the last
    /// site visited via history/navigation. Returns false if a search is needed.
    pub fn open_cached_search_result(&mut self, title: &str) -> bool {
        let Some(source) = self.selected_search_source().cloned() else {
            return false;
        };
        if !self.has_cached_page_in(&source, title) {
            return false;
        }
        self.clear_search_results();
        self.open_page_in_source(&source.id, title.to_owned(), false, true, None);
        true
    }

    fn show_page(&mut self, page: WikiPage) {
        self.active_source_id = page.source_id.clone();
        self.lang = page.lang;
        let imgs = page.image_urls.clone();
        self.current_page = Some(page);
        for u in imgs.into_iter().take(16) {
            self.ensure_image_loaded(&u);
        }
    }

    pub fn open_page(&mut self, lang: WikiLang, title: String, force_refresh: bool, push_history: bool) {
        let source_id = if self.current_source().lang == lang {
            self.active_source_id.clone()
        } else {
            lang.default_source_id().to_string()
        };
        self.open_page_in_source(&source_id, title, force_refresh, push_history, None);
    }

    #[cfg(test)]
    pub(crate) fn remember_test_page(&self, page: &WikiPage) {
        self.fetch_cfg.remember(&page.title, page);
    }

    /// A source chip is an explicit site choice, not permission to silently
    /// show the same article from a different wiki.
    pub fn open_selected_variant(&mut self, source_id: &str, title: String, variants: Vec<WikiPageVariant>) {
        self.search_rx = None;
        self.searching = false;
        self.current_page = None;
        self.open_page_request(source_id, title, false, true, Some(variants), false);
    }

    pub fn open_page_in_source(
        &mut self,
        source_id: &str,
        title: String,
        force_refresh: bool,
        push_history: bool,
        variants: Option<Vec<WikiPageVariant>>,
    ) {
        self.open_page_request(source_id, title, force_refresh, push_history, variants, true);
    }

    fn open_page_request(
        &mut self,
        source_id: &str,
        title: String,
        force_refresh: bool,
        push_history: bool,
        variants: Option<Vec<WikiPageVariant>>,
        allow_automatic_recovery: bool,
    ) {
        self.at_home = false;
        let source = find_wiki_source(source_id, &self.all_custom_sources);
        if self.active_source_id != source.id {
            if self.display_mode == WikiDisplayMode::Selected {
                self.clear_search_results();
            }
            self.current_variants.clear();
        }
        self.active_source_id = source.id.clone();
        self.lang = source.lang;
        self.last_error = None;
        self.pending_cf = None;
        self.notice = None;
        if let Some(v) = variants {
            self.current_variants = v;
        }
        if push_history {
            if let Some(idx) = self.history_idx {
                self.history.truncate(idx + 1);
            }
            self.history.push((source.id.clone(), title.clone()));
            self.history_idx = Some(self.history.len() - 1);
        }
        if !force_refresh {
            if let Some(page) = self.fetch_cfg.page(&source.id, &title) {
                self.page_rx = None;
                self.loading_page = false;
                self.show_page(page);
                return;
            }
        }
        self.loading_page = true;
        let cfg = self.fetch_cfg.clone();
        let fallback_sources: Vec<WikiSource> = if allow_automatic_recovery
            && self.display_mode == WikiDisplayMode::Aggregate
            && !force_refresh && !source.is_expansion_source() {
            self.active_sources
                .iter()
                .filter(|s| s.id != source.id && s.lang == source.lang && !s.is_expansion_source())
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let (tx, rx) = mpsc::channel();
        self.page_rx = Some(rx);
        thread::spawn(move || {
            let res = fetch_wiki_page_for_source(&source, &title, force_refresh, &cfg);
            // Silent cross-source failover: if primary source hits CF 403, try same-language sibling source
            if let Err(ref e) = res {
                if parse_cf_blocked_err(e).is_some() {
                    for alt in fallback_sources {
                        if let Ok(alt_page) = fetch_wiki_page_for_source(&alt, &title, false, &cfg) {
                            let _ = tx.send((
                                title,
                                format!(
                                    "「{}」触发 Cloudflare 防护，已自动切换展示「{}」版本",
                                    source.short_tag, alt.short_tag
                                ),
                                Ok(alt_page),
                            ));
                            return;
                        }
                    }
                }
            }
            let res = if allow_automatic_recovery {
                res
            } else {
                // Render a missing article on the selected site as an error,
                // rather than starting a search that can overwrite the choice.
                res.map_err(|e| match e.strip_prefix(MISSING_TITLE_MARKER) {
                    Some(message) => message.trim().to_owned(),
                    None => e,
                })
            };
            let _ = tx.send((title, String::new(), res));
        });
    }

    /// Launches OS-native WebView closed-loop Cloudflare verification, fetches API JSON
    /// directly inside the WebView, and routes the result back to native egui rendering.
    pub fn start_webview_verify(&mut self, challenge: CfChallengeInfo, title: Option<String>, is_search: bool) {
        if self.webview_verifying {
            return;
        }
        let source = find_wiki_source(&challenge.source_id, &self.all_custom_sources);
        self.webview_verifying = true;
        self.notice = Some(format!(
            "已拉起系统原生 WebView 打开「{}」，完成人机验证后将自动抓取并回传渲染…",
            source.name
        ));
        let (tx, rx) = mpsc::channel();
        self.webview_rx = Some(rx);
        thread::spawn(move || {
            let res = fetch_via_native_webview(&challenge.page_url, &challenge.api_url, &challenge.host);
            let _ = tx.send(WebViewTaskResult {
                source,
                title,
                is_search,
                res,
            });
        });
    }

    pub fn switch_language(&mut self) {
        let target_lang = self.lang.opposite();
        let target_title = self
            .current_page
            .as_ref()
            .and_then(|p| p.langlinks.get(target_lang.code()).cloned())
            .unwrap_or_else(|| target_lang.default_home_page().to_string());
        self.search_groups.clear();
        self.current_variants.clear();
        self.clear_search_results();
        if self.single_source() && !self.choose_source(Some(target_lang.default_source_id())) {
            return;
        }
        self.open_page_in_source(target_lang.default_source_id(), target_title, false, true, None);
    }

    pub fn can_go_back(&self) -> bool {
        self.history_idx.map(|i| i > 0).unwrap_or(false)
    }

    pub fn can_go_forward(&self) -> bool {
        self.history_idx
            .map(|i| i + 1 < self.history.len())
            .unwrap_or(false)
    }

    pub fn go_back(&mut self) {
        if let Some(idx) = self.history_idx {
            if idx > 0 {
                let new_idx = idx - 1;
                self.history_idx = Some(new_idx);
                let (source_id, title) = self.history[new_idx].clone();
                if self.single_source() {self.choose_source(Some(&source_id));}
                self.open_page_in_source(&source_id, title, false, false, None);
            }
        }
    }

    pub fn go_forward(&mut self) {
        if let Some(idx) = self.history_idx {
            if idx + 1 < self.history.len() {
                let new_idx = idx + 1;
                self.history_idx = Some(new_idx);
                let (source_id, title) = self.history[new_idx].clone();
                if self.single_source() {self.choose_source(Some(&source_id));}
                self.open_page_in_source(&source_id, title, false, false, None);
            }
        }
    }

    fn pump_image_queue(&mut self) {
        while self.in_flight_images.len() < MAX_CONCURRENT_IMAGES {
            let Some(url_owned) = self.pending_images.pop_front() else {
                break;
            };
            if self.textures.contains_key(&url_owned)
                || self.in_flight_images.contains(&url_owned)
                || self.failed_images.contains(&url_owned)
            {
                continue;
            }
            self.in_flight_images.insert(url_owned.clone());
            let tx = self.img_tx.clone();
            let cfg = self.fetch_cfg.clone();
            thread::spawn(move || {
                let decoded = fetch_or_load_cached_image_with_cfg(&url_owned, &cfg)
                    .ok()
                    .and_then(|bytes| match image::load_from_memory(&bytes) {
                        Ok(img) => {
                            let rgba = img.to_rgba8();
                            let size = [rgba.width() as usize, rgba.height() as usize];
                            Some(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
                        }
                        Err(_) => None,
                    });
                let _ = tx.send((url_owned, decoded));
            });
        }
    }

    pub fn ensure_image_loaded(&mut self, url: &str) {
        if url.is_empty()
            || self.textures.contains_key(url)
            || self.in_flight_images.contains(url)
            || self.failed_images.contains(url)
            || self.pending_images.iter().any(|u| u == url)
        {
            return;
        }
        self.pending_images.push_back(url.to_string());
        self.pump_image_queue();
    }

    pub fn image_state(&mut self, url: &str) -> WikiImageState {
        if let Some(tex) = self.textures.get(url) {
            self.texture_last_used.insert(url.to_string(), self.frame);
            return WikiImageState::Ready(tex.clone());
        }
        if self.failed_images.contains(url) {
            return WikiImageState::Failed;
        }
        self.ensure_image_loaded(url);
        WikiImageState::Loading
    }

    pub fn image_state_if_visible(&mut self, url: &str, visible: bool) -> WikiImageState {
        if visible {
            return self.image_state(url);
        }
        match self.texture(url) {
            Some(tex) => WikiImageState::Ready(tex),
            None if self.failed_images.contains(url) => WikiImageState::Failed,
            None => WikiImageState::Loading,
        }
    }

    pub fn texture(&mut self, url: &str) -> Option<egui::TextureHandle> {
        let tex = self.textures.get(url).cloned();
        if tex.is_some() {
            self.texture_last_used.insert(url.to_string(), self.frame);
        }
        tex
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if self.searching || self.loading_page || self.webview_verifying {
            // A worker can finish while the app is idle and no input arrives.
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        self.frame = self.frame.wrapping_add(1);

        if let Some(rx) = &self.search_rx {
            if let Ok(outcome) = rx.try_recv() {
                self.searching = false;
                self.search_rx = None;
                self.search_cf_warnings = outcome.cf_blocked;
                if outcome.from_local_index {
                    self.notice = Some("当前在线源暂不可达，已从本地离线百科缓存中检索到相关词条".to_string());
                }
                if let Some(err) = outcome.error {
                    if let Some(cf) = parse_cf_blocked_err(&err) {
                        self.pending_cf = Some(cf);
                    }
                    self.last_error = Some(err);
                } else {
                    let q_low = self.query.trim().to_lowercase();
                    let auto_pick = outcome
                        .groups
                        .iter()
                        .find(|g| g.display_title.to_lowercase() == q_low)
                        .or_else(|| outcome.groups.first())
                        .cloned();
                    self.search_groups = outcome.groups;
                    if let Some(grp) = auto_pick {
                        let variants: Vec<WikiPageVariant> = grp
                            .variants
                            .iter()
                            .map(|v| WikiPageVariant {
                                source_id: v.source_id.clone(),
                                source_tag: v.source_tag.clone(),
                                title: v.title.clone(),
                            })
                            .collect();
                        if let Some(first) = grp.variants.first() {
                            self.open_page_in_source(
                                &first.source_id,
                                first.title.clone(),
                                false,
                                true,
                                Some(variants),
                            );
                        }
                    }
                }
                ctx.request_repaint();
            }
        }

        if let Some(rx) = &self.page_rx {
            if let Ok((requested, failover_note, res)) = rx.try_recv() {
                self.loading_page = false;
                self.page_rx = None;
                match res {
                    Ok(page) => {
                        if !failover_note.is_empty() {
                            self.notice = Some(failover_note);
                        }
                        self.show_page(page);
                    }
                    Err(e) if e.starts_with(MISSING_TITLE_MARKER) => {
                        let msg = e.trim_start_matches(MISSING_TITLE_MARKER).trim();
                        self.notice = Some(format!("{msg}，帮你搜了一下相近的词条"));
                        self.query = requested;
                        self.trigger_search();
                    }
                    Err(e) => {
                        if let Some(cf) = parse_cf_blocked_err(&e) {
                            self.pending_cf = Some(cf);
                        }
                        self.last_error = Some(e);
                    }
                }
                ctx.request_repaint();
            }
        }

        if let Some(rx) = &self.webview_rx {
            if let Ok(wv_task) = rx.try_recv() {
                self.webview_verifying = false;
                self.webview_rx = None;
                match wv_task.res {
                    Ok(fetched) => {
                        self.last_error = None;
                        self.pending_cf = None;
                        match serde_json::from_str::<Value>(&fetched.body) {
                            Ok(val) if !wv_task.is_search => {
                                let req_title = wv_task
                                    .title
                                    .unwrap_or_else(|| wv_task.source.lang.default_home_page().to_string());
                                match parse_page_response_for_source(&val, &wv_task.source, &req_title, true) {
                                    Ok(page) => {
                                        self.fetch_cfg.remember(&req_title, &page);
                                        self.show_page(page);
                                        self.notice = Some(format!(
                                            "原生 WebView 验证通过，已从「{}」回传渲染并缓存会话凭证",
                                            wv_task.source.short_tag
                                        ));
                                    }
                                    Err(e) => self.last_error = Some(e),
                                }
                            }
                            Ok(val) => {
                                let hits = parse_search_response(&val, &wv_task.source);
                                self.search_cf_warnings.retain(|c| c.source_id != wv_task.source.id);
                                if !hits.is_empty() {
                                    self.search_groups = merge_search_hits(hits);
                                    if let Some(first) = self.search_groups.first().and_then(|g| g.variants.first()).cloned() {
                                        self.open_page_in_source(&first.source_id, first.title, false, true, None);
                                    }
                                }
                                self.notice = Some(format!(
                                    "原生 WebView 验证通过，已更新「{}」搜索结果与会话凭证",
                                    wv_task.source.short_tag
                                ));
                            }
                            Err(e) => {
                                self.last_error = Some(format!("解析 WebView 回传内容失败: {e}"));
                            }
                        }
                    }
                    Err(e) => {
                        self.notice = None;
                        self.last_error = Some(e);
                    }
                }
                ctx.request_repaint();
            }
        }

        let mut drained = false;
        while let Ok((url, maybe_img)) = self.img_rx.try_recv() {
            drained = true;
            self.in_flight_images.remove(&url);
            let Some(color_img) = maybe_img else {
                self.failed_images.insert(url);
                ctx.request_repaint();
                continue;
            };
            while self.textures.len() >= TEXTURE_CAP {
                let oldest = self
                    .textures
                    .keys()
                    .min_by_key(|k| self.texture_last_used.get(*k).copied().unwrap_or(0))
                    .cloned();
                let Some(evict_key) = oldest else { break };
                self.textures.remove(&evict_key);
                self.texture_last_used.remove(&evict_key);
            }
            let handle = ctx.load_texture(
                format!("wiki_img_{}", fnv1a_hex(&url)),
                color_img,
                egui::TextureOptions::NEAREST,
            );
            self.texture_last_used.insert(url.clone(), self.frame);
            self.textures.insert(url, handle);
            ctx.request_repaint();
        }
        if drained {
            self.pump_image_queue();
        }
    }
}

pub fn active_cf_sessions() -> usize {
    wiki_webview::active_cf_session_count()
}

pub fn clear_cf_sessions() {
    wiki_webview::clear_all_cf_sessions();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expansion_wikis_are_opt_in_and_legacy_subscriptions_move_once() {
        let default: AppConfig = serde_json::from_str("{}").unwrap();
        let defaults = active_wiki_sources(&default);
        assert_eq!(defaults.len(), 4);
        assert!(defaults.iter().all(|source| !source.is_expansion_source()));

        let migrated: AppConfig = serde_json::from_value(serde_json::json!({
            "wiki_enabled_sources": ["stardew_zh", "sve_fandom", "ridgeside_fandom", "sve_wiki_gg"],
            "wiki_selected_source_id": "ridgeside_fandom"
        })).unwrap();
        assert_eq!(migrated.wiki_enabled_sources, ["stardew_zh", "sve_wiki_gg", "ridgeside_wiki_gg"]);
        assert_eq!(migrated.wiki_selected_source_id.as_deref(), Some("ridgeside_wiki_gg"));
        let sources = active_wiki_sources(&migrated);
        assert_eq!(sources.len(), 3);
        assert!(sources.iter().filter(|s| s.is_expansion_source()).all(|s| !s.default_enabled));
        assert_eq!(find_wiki_source("sve_fandom", &[]).host(), "stardewvalleyexpanded.wiki.gg");
        assert_eq!(find_wiki_source("ridgeside_fandom", &[]).host(), "ridgesidevillage.wiki.gg");
    }

    #[test]
    fn restart_drops_browsing_data_but_keeps_enabled_sites_and_user_preferences() {
        let cfg: AppConfig = serde_json::from_value(serde_json::json!({
            "wiki_recent_searches":["Past query"],
            "wiki_font_size":19.0,
            "wiki_enabled_sources":["stardew_en","sve_wiki_gg"],
            "wiki_selected_source_id":"stardew_en"
        })).unwrap();
        let mut first = WikiManager::new(WikiLang::En);
        first.sync_config(&cfg);
        assert!(first.at_home && first.recent_searches.is_empty());
        assert!(!first.choose_source(Some("ridgeside_wiki_gg")));
        assert!(first.choose_source(Some("sve_wiki_gg")));
        first.sync_config(&cfg);
        let site = first.current_source();
        assert_eq!(first.sources_for_search(), [site.clone()]);
        assert!(first.page_rx.is_none() && first.search_rx.is_none());
        let hits = search_wiki_cached_with(&first.fetch_cfg, &site, "Sophia", |_| {
            Ok(vec![WikiSearchHit { source_id: site.id.clone(), source_tag:site.short_tag.clone(),
                title:"Sophia".into(), snippet:String::new() }])
        }).unwrap();
        for title in ["Sophia","Festival"] {
            fetch_wiki_page_with(&first.fetch_cfg, &site, title, false, |_| Ok(parse_json(title,"<p>test</p>"))).unwrap();
            first.query = title.into();
            first.submit_query();
        }
        first.go_back();
        assert_eq!(first.current_page.as_ref().unwrap().title, "Sophia");
        first.go_forward();
        assert_eq!(first.current_page.as_ref().unwrap().title, "Festival");
        assert_eq!(first.recent_searches.len(), 2);
        assert_eq!(first.local_matches("Sophia").len(),1);
        first.search_groups = merge_search_hits(hits);
        assert!(!first.search_groups.is_empty());
        let config_json = serde_json::to_string(&cfg).unwrap();
        assert!(!config_json.contains("wiki_recent_searches") && !config_json.contains("Sophia"));
        let restored: AppConfig = serde_json::from_str(&config_json).unwrap();
        let mut fresh = WikiManager::new(WikiLang::En);
        fresh.sync_config(&restored);
        assert!(fresh.at_home && fresh.history_idx.is_none() && fresh.history.is_empty());
        assert!(fresh.recent_searches.is_empty() && fresh.query.is_empty() && fresh.search_groups.is_empty());
        assert!(fresh.current_page.is_none() && fresh.local_matches("Sophia").is_empty());
        assert!(fresh.page_rx.is_none() && fresh.search_rx.is_none());
        assert!(fresh.fetch_cfg.session.lock().unwrap().searches.is_empty());
        assert!(!fresh.has_cached_page_in(&site, "Sophia"));
        assert_eq!(fresh.active_sources(), first.active_sources());
        assert_eq!(restored.wiki_font_size, 19.0);
        assert_eq!(restored.wiki_selected_source_id.as_deref(), Some("stardew_en"));
        assert!(fresh.choose_source(None));
        assert_eq!(fresh.sources_for_search().len(),2);
    }

    #[test]
    fn selected_wiki_persists_and_searches_only_the_enabled_selection() {
        let mut config: AppConfig = serde_json::from_str("{}").unwrap();
        config.wiki_display_mode = WikiDisplayMode::Selected;
        config.wiki_selected_source_id = Some("sve_wiki_gg".into());

        let mut wiki = WikiManager::new(WikiLang::Zh);
        wiki.sync_config(&config);
        assert_eq!(wiki.current_source().id, "stardew_zh", "disabled source was selected");
        assert_eq!(wiki.sources_for_search().len(), 1);

        config.wiki_enabled_sources.extend(["sve_wiki_gg".into(), "ridgeside_wiki_gg".into()]);
        wiki.sync_config(&config);
        assert_eq!(wiki.current_source().id, "sve_wiki_gg");
        assert_eq!(wiki.current_source().home_title(), "Stardew Valley Expanded Wiki");
        assert_eq!(wiki.lang, WikiLang::En);
        assert_eq!(wiki.sources_for_search(), vec![wiki.current_source()]);

        config.wiki_selected_source_id = Some("ridgeside_wiki_gg".into());
        wiki.sync_config(&config);
        assert_eq!(wiki.current_source().id, "ridgeside_wiki_gg");
        assert_eq!(wiki.sources_for_search(), vec![wiki.current_source()]);
        wiki.active_source_id = "stardew_en".into(); // a Back/Forward history entry
        assert_eq!(wiki.sources_for_search()[0].id, "ridgeside_wiki_gg");

        config.wiki_display_mode = WikiDisplayMode::Aggregate;
        wiki.sync_config(&config);
        assert_eq!(wiki.sources_for_search().len(), 6);
        assert!(wiki.sources_for_search().iter().any(|s| s.id == "sve_wiki_gg"));
    }

    #[test]
    fn expansion_page_and_search_caches_are_scoped_to_the_current_wiki() {
        let wiki = WikiManager::new(WikiLang::En);
        let sve = find_wiki_source("sve_wiki_gg", &[]);
        let ridgeside = find_wiki_source("ridgeside_wiki_gg", &[]);
        let title = "Festival";
        let article = parse_page_response_for_source(
            &parse_json(title, r#"<p>SVE has its own <a href="/wiki/Sophia">villagers</a>.</p>"#),
            &sve,
            title,
            false,
        ).unwrap();
        assert_eq!(article.source_url, "https://stardewvalleyexpanded.wiki.gg/wiki/Festival");
        assert_eq!(article.source_id, "sve_wiki_gg");
        wiki.fetch_cfg.remember(title, &article);
        assert!(wiki.has_cached_page_in(&sve, title));
        assert!(!wiki.has_cached_page_in(&ridgeside, title));
        assert_ne!(mem_key(&sve.id, title), mem_key(&ridgeside.id, title));
        assert!(!WikiManager::new(WikiLang::En).has_cached_page_in(&sve, title));

        let hits = parse_search_response(&serde_json::json!({
            "query": {"search": [{"title": "Jio", "snippet": "Ridgeside villager"}]}
        }), &ridgeside);
        assert_eq!(hits[0].source_tag, "Ridgeside");
        assert_eq!(hits[0].source_id, "ridgeside_wiki_gg");
    }

    #[test]
    #[ignore = "requires network access to the expansion wikis"]
    fn loads_real_expansion_search_results_and_articles() {
        let fetch = WikiFetchConfig { network_mode: WikiNetworkMode::Direct, ..Default::default() };
        for (id, title) in [("sve_wiki_gg", "Sophia"), ("ridgeside_wiki_gg", "Jio")] {
            let source = find_wiki_source(id, &[]);
            let hits = search_wiki_source(&source, title, &fetch).unwrap();
            assert!(hits.iter().any(|h| h.title == title && h.source_id == id));
            let page = fetch_wiki_page_for_source(&source, title, true, &fetch).unwrap();
            assert!(!page.from_cache, "expected a direct fetch for {id}");
            assert_eq!(page.title, title);
            assert_eq!(page.source_id, id);
            assert_eq!(page.source_url, source.article_url(title));
            assert!(!page.sections.is_empty());
            assert!(!page.blocks.is_empty());
        }
    }

    #[test]
    fn parses_mediawiki_infobox_headings_links_and_tables() {
        let sample = r#"
        <table id="infoboxtable">
          <tr><td colspan="2">铱锭</td></tr>
          <tr><td colspan="2"><img src="/mediawiki/images/c/c4/Iridium_Bar.png" alt="Iridium Bar" /></td></tr>
          <tr><td>售价</td><td>1,000金</td></tr>
          <tr><td>来源</td><td>熔炉熔炼</td></tr>
        </table>
        <p><b>铱锭</b>是<a href="/%E6%98%9F%E9%9C%B2%E8%B0%B7%E7%89%A9%E8%AF%AD">星露谷</a>中的稀有金属。</p>
        <h2>用途</h2>
        <ul><li>制作<a href="/%E9%93%B1%E5%88%B6%E6%B4%92%E6%B0%B4%E5%99%A8">铱制洒水器</a></li></ul>
        <table class="wikitable">
          <tr><th>配方</th><th>材料</th></tr>
          <tr><td>铱锭</td><td>铱矿石 (5) + 煤炭 (1)</td></tr>
        </table>
        "#;
        let (ib, blocks, imgs) = parse_mediawiki_html(sample, WikiLang::Zh);
        let ib = ib.expect("infobox parsed");
        assert_eq!(ib.title, "铱锭");
        assert_eq!(ib.rows.len(), 2);
        assert_eq!(
            ib.image_url.as_deref(),
            Some("https://zh.stardewvalleywiki.com/mediawiki/images/c/c4/Iridium_Bar.png")
        );
        assert_eq!(imgs.len(), 1);
        assert!(blocks.iter().any(|b| matches!(b, WikiBlock::Heading { level: 2, text } if text == "用途")));
        assert!(blocks.iter().any(|b| matches!(b, WikiBlock::Table { headers, rows } if headers.len() == 2 && rows.len() == 1)));
    }

    fn parse_json(title: &str, html: &str) -> Value {
        serde_json::json!({
            "parse": {
                "title": title,
                "displaytitle": title,
                "text": html,
                "sections": [],
                "langlinks": [{"lang": "en", "title": "Fish"}]
            }
        })
    }

    fn no_network(_: &str) -> Result<Value, String> {
        panic!("a cached page must not go to the network")
    }

    #[test]
    fn opened_page_reopens_from_cache_without_network_even_when_old() {
        let cfg = WikiFetchConfig::default();
        let first = fetch_wiki_page_with(&cfg, &find_wiki_source(WikiLang::Zh.default_source_id(), &[]), "铱锭", false, |_| {
            Ok(parse_json("铱锭", "<p>稀有金属</p>"))
        })
        .expect("first load");
        assert!(!first.from_cache);

        let mut aged = first.clone();
        aged.fetched_at = 0;
        cfg.remember(&aged.title, &aged);

        let again = fetch_wiki_page_with(&cfg, &find_wiki_source(WikiLang::Zh.default_source_id(), &[]), "铱锭", false, no_network).expect("from cache");
        assert!(again.from_cache);
        assert_eq!(again.title, "铱锭");
        let via_link = fetch_wiki_page_with(&cfg, &find_wiki_source(WikiLang::Zh.default_source_id(), &[]), " 铱锭#用途", false, no_network).expect("anchor link");
        assert!(via_link.from_cache);
    }

    #[test]
    fn redirected_page_is_cached_under_its_real_title_too() {
        let cfg = WikiFetchConfig::default();
        fetch_wiki_page_with(&cfg, &find_wiki_source(WikiLang::Zh.default_source_id(), &[]), "鱼", false, |_| Ok(parse_json("鱼类", "<p>鱼</p>")))
            .expect("load via redirect");
        let by_real_name = fetch_wiki_page_with(&cfg, &find_wiki_source(WikiLang::Zh.default_source_id(), &[]), "鱼类", false, no_network)
            .expect("real title opens from cache");
        assert!(by_real_name.from_cache);
    }

    #[test]
    fn refresh_falls_back_to_cache_on_network_or_api_errors() {
        let cfg = WikiFetchConfig::default();
        fetch_wiki_page_with(&cfg, &find_wiki_source(WikiLang::En.default_source_id(), &[]), "Iridium Bar", false, |_| {
            Ok(parse_json("Iridium Bar", "<p>bar</p>"))
        })
        .expect("first load");
        let offline = fetch_wiki_page_with(&cfg, &find_wiki_source(WikiLang::En.default_source_id(), &[]), "Iridium Bar", true, |_| {
            Err("无法连接 Stardew Valley Wiki API: status code 429".to_string())
        })
        .expect("offline refresh keeps the cached copy");
        assert!(offline.from_cache);
        let api_err = fetch_wiki_page_with(&cfg, &find_wiki_source(WikiLang::En.default_source_id(), &[]), "Iridium Bar", true, |_| {
            Ok(serde_json::json!({"error": {"code": "ratelimited", "info": "slow down"}}))
        })
        .expect("API error keeps the cached copy");
        assert!(api_err.from_cache);
    }

    #[test]
    fn missing_title_is_reported_so_the_ui_can_search_instead() {
        let cfg = WikiFetchConfig::default();
        let err = fetch_wiki_page_with(&cfg, &find_wiki_source(WikiLang::Zh.default_source_id(), &[]), "鱼", false, |_| {
            Ok(serde_json::json!({"error": {"code": "missingtitle", "info": "The page you specified doesn't exist."}}))
        })
        .expect_err("no such page");
        assert!(err.starts_with(MISSING_TITLE_MARKER));
    }

    #[test]
    fn title_keys_match_the_old_cache_file_names() {
        for t in ["Iridium_Bar", "铱锭", "Modding:Player Guide/Getting Started", " Crops "] {
            let old = t.trim().replace('_', " ").to_lowercase();
            assert_eq!(normalize_title_key(t), old);
        }
        assert_eq!(normalize_title_key("Iridium  Bar#Uses"), "iridium bar");
    }

    #[test]
    fn repeated_search_answers_from_cache() {
        let cfg = WikiFetchConfig::default();
        let hits = search_wiki_cached_with(&cfg, &find_wiki_source(WikiLang::Zh.default_source_id(), &[]), "鱼", |_| {
            Ok(vec![WikiSearchHit {
                source_id: "stardew_zh".into(),
                source_tag: "官方中文".into(),
                title: "鱼类".into(),
                snippet: String::new(),
            }])
        })
        .expect("first search");
        assert_eq!(hits.len(), 1);
        let again = search_wiki_cached_with(&cfg, &find_wiki_source(WikiLang::Zh.default_source_id(), &[]), " 鱼 ", |_| -> Result<Vec<WikiSearchHit>, String> {
            panic!("a cached search must not go to the network")
        })
        .expect("cached search");
        assert_eq!(again[0].title, "鱼类");
    }

    #[test]
    fn merges_same_title_hits_across_multiple_wiki_sources() {
        let hits = vec![
            WikiSearchHit {
                source_id: "stardew_zh".into(),
                source_tag: "官方中文".into(),
                title: "铱锭".into(),
                snippet: "官方描述".into(),
            },
            WikiSearchHit {
                source_id: "bwiki_zh".into(),
                source_tag: "BWIKI".into(),
                title: " 铱锭 ".into(),
                snippet: "B站百科描述".into(),
            },
            WikiSearchHit {
                source_id: "stardew_en".into(),
                source_tag: "官方英文".into(),
                title: "Iridium Bar".into(),
                snippet: "English entry".into(),
            },
        ];
        let groups = merge_search_hits(hits);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].display_title, "铱锭");
        assert_eq!(groups[0].variants.len(), 2);
        assert_eq!(groups[1].display_title, "Iridium Bar");
        assert_eq!(groups[1].variants.len(), 1);
    }

    #[test]
    fn normalizes_custom_wiki_urls_and_parses_cf_marker() {
        let (api, base) = normalize_custom_wiki_urls("mywiki.example.com", "");
        assert_eq!(api, "https://mywiki.example.com/api.php");
        assert_eq!(base, "https://mywiki.example.com");

        let err = format_cf_blocked_err(
            "stardew_zh",
            "星露谷官方维基（中文）",
            "zh.stardewvalleywiki.com",
            "https://zh.stardewvalleywiki.com/铱锭",
            "https://zh.stardewvalleywiki.com/mediawiki/api.php?action=parse&page=%E9%93%B1%E9%94%AD",
            "HTTP 403",
        );
        let parsed = parse_cf_blocked_err(&err).expect("cf error parsed");
        assert_eq!(parsed.source_id, "stardew_zh");
        assert_eq!(parsed.host, "zh.stardewvalleywiki.com");

        let pipe_err = format_cf_blocked_err(
            "custom_1",
            "My Wiki | Stardew",
            "wiki.example.com",
            "https://wiki.example.com/A|B",
            "https://wiki.example.com/api.php?a=1|2",
            "HTTP 403",
        );
        let parsed_pipe = parse_cf_blocked_err(&pipe_err).expect("pipe cf error parsed");
        assert_eq!(parsed_pipe.host, "wiki.example.com");
        assert_eq!(parsed_pipe.detail, "HTTP 403");
    }

    #[test]
    fn enforces_strict_domain_matching_for_wiki_images() {
        assert!(is_allowed_wiki_image_url("https://zh.stardewvalleywiki.com/mediawiki/images/a.png", &[]));
        assert!(is_allowed_wiki_image_url("https://patchwiki.biligame.com/images/a.png", &[]));
        assert!(!is_allowed_wiki_image_url("https://evil-biligame.com/a.png", &[]));
        assert!(!is_allowed_wiki_image_url("file:///etc/passwd", &[]));
    }

    #[test]
    fn coalesces_concurrent_requests_into_one_call() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::Arc;

        let counter = Arc::new(AtomicUsize::new(0));
        let key = format!("test_coalesce_{}", std::process::id());
        let mut handles = Vec::new();
        for _ in 0..4 {
            let c = counter.clone();
            let k = key.clone();
            handles.push(thread::spawn(move || {
                coalesce_text_request(&k, || {
                    c.fetch_add(1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(40));
                    Ok("ok".to_string())
                })
            }));
        }
        for h in handles {
            assert_eq!(h.join().unwrap().unwrap(), "ok");
        }
        assert_eq!(counter.load(Ordering::SeqCst), 1);
    }
}
