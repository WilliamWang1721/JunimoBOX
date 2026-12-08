use crate::config::AppConfig;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const WIKI_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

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

    pub fn api_url(self) -> &'static str {
        match self {
            Self::Zh => "https://zh.stardewvalleywiki.com/mediawiki/api.php",
            Self::En => "https://stardewvalleywiki.com/mediawiki/api.php",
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

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WikiSearchHit {
    pub title: String,
    pub snippet: String,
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
    pub title: String,
    pub display_title: String,
    pub source_url: String,
    pub fetched_at: u64,
    pub from_cache: bool,
    pub infobox: Option<WikiInfobox>,
    pub sections: Vec<WikiSection>,
    pub blocks: Vec<WikiBlock>,
    pub image_urls: Vec<String>,
    pub langlinks: HashMap<String, String>,
}

pub fn wiki_cache_root() -> PathBuf {
    let dir = AppConfig::data_root_dir().join("wiki_cache");
    let _ = fs::create_dir_all(dir.join("pages"));
    let _ = fs::create_dir_all(dir.join("images"));
    dir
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

fn http_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(8))
        .timeout_read(Duration::from_secs(15))
        .user_agent(WIKI_UA)
        .build()
}

/// Fetches JSON from Stardew Valley Wiki API with browser-compatible headers,
/// automatically falling back to OS-native `curl` (macOS SecureTransport / Windows Schannel)
/// whenever Cloudflare WAF blocks rustls TLS fingerprints with HTTP 403/429.
fn fetch_wiki_json(url: &str, lang: WikiLang) -> Result<Value, String> {
    let accept_lang = match lang {
        WikiLang::Zh => "zh-CN,zh;q=0.9,en;q=0.8",
        WikiLang::En => "en-US,en;q=0.9",
    };
    let referer = format!("{}/", lang.base_url());
    let agent = http_agent();
    let ureq_err = match agent
        .get(url)
        .set("Accept", "application/json, text/plain, */*")
        .set("Accept-Language", accept_lang)
        .set("Referer", &referer)
        .call()
    {
        Ok(resp) => {
            return resp
                .into_json::<Value>()
                .map_err(|e| format!("解析 Wiki JSON 失败: {e}"));
        }
        Err(e) => format!("{e}"),
    };

    // Fallback: OS-native curl uses native system TLS stack & HTTP/2, bypassing 403 WAF blocks
    let mut cmd = std::process::Command::new("curl");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.args([
        "-fsSL",
        "--compressed",
        "--max-time",
        "12",
        "-A",
        WIKI_UA,
        "-H",
        "Accept: application/json, text/plain, */*",
        "-H",
        &format!("Accept-Language: {accept_lang}"),
        "-H",
        &format!("Referer: {referer}"),
        url,
    ]);
    if let Ok(out) = cmd.output() {
        if out.status.success() {
            if let Ok(val) = serde_json::from_slice::<Value>(&out.stdout) {
                return Ok(val);
            }
        }
    }

    Err(format!("无法连接 Stardew Valley Wiki API: {ureq_err}"))
}

/// Search Stardew Valley Wiki via MediaWiki OpenSearch + Search API (zero browser engine).
pub fn search_wiki(lang: WikiLang, query: &str) -> Result<Vec<WikiSearchHit>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let url = format!(
        "{}?action=query&list=search&srsearch={}&srlimit=12&utf8=1&format=json&formatversion=2",
        lang.api_url(),
        url_encode(q)
    );
    let resp: Value = fetch_wiki_json(&url, lang)?;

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
                    title,
                    snippet: strip_html_tags(raw_snip),
                });
            }
        }
    }

    // Fallback to opensearch if full-text search returned empty
    if hits.is_empty() {
        let open_url = format!(
            "{}?action=opensearch&search={}&limit=10&format=json",
            lang.api_url(),
            url_encode(q)
        );
        if let Ok(val) = fetch_wiki_json(&open_url, lang) {
            if let Some(titles) = val.get(1).and_then(|v| v.as_array()) {
                for t in titles {
                    if let Some(s) = t.as_str() {
                        hits.push(WikiSearchHit {
                            title: s.to_string(),
                            snippet: String::new(),
                        });
                    }
                }
            }
        }
    }
    Ok(hits)
}

/// Marker put in the error text when the wiki says the requested title does not exist,
/// so the UI can turn it into a search instead of a dead end.
pub const MISSING_TITLE_MARKER: &str = "[missingtitle]";

/// Normalizes a page title the way MediaWiki treats it for lookups: trims, drops any
/// `#anchor`, turns `_` into spaces, collapses runs of whitespace and ignores case.
/// Plain titles normalize exactly as the cache key always did, so old cache files still hit.
pub fn normalize_title_key(title: &str) -> String {
    let no_anchor = title.split('#').next().unwrap_or_default();
    no_anchor
        .replace('_', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

fn page_cache_path(root: &Path, lang: WikiLang, title: &str) -> PathBuf {
    let key = format!("{}_{}", lang.code(), fnv1a_hex(&normalize_title_key(title)));
    root.join("pages").join(format!("{key}.json"))
}

fn read_cached_page(path: &Path) -> Option<WikiPage> {
    let raw = fs::read_to_string(path).ok()?;
    let mut page = serde_json::from_str::<WikiPage>(&raw).ok()?;
    page.from_cache = true;
    Some(page)
}

/// Returns a page that was saved before, however old, without touching the network.
pub fn load_cached_page(lang: WikiLang, title: &str) -> Option<WikiPage> {
    read_cached_page(&page_cache_path(&wiki_cache_root(), lang, title))
}

fn search_cache_path(root: &Path, lang: WikiLang, query: &str) -> PathBuf {
    let key = format!("{}_{}", lang.code(), fnv1a_hex(&normalize_title_key(query)));
    root.join("searches").join(format!("{key}.json"))
}

/// Search with a local cache in front: a query searched before answers from disk at once;
/// the wiki is only asked for new queries, and a cached answer covers a failed request.
pub fn search_wiki_cached(lang: WikiLang, query: &str) -> Result<Vec<WikiSearchHit>, String> {
    search_wiki_cached_with(&wiki_cache_root(), lang, query, |q| search_wiki(lang, q))
}

fn search_wiki_cached_with(
    root: &Path,
    lang: WikiLang,
    query: &str,
    search: impl Fn(&str) -> Result<Vec<WikiSearchHit>, String>,
) -> Result<Vec<WikiSearchHit>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let path = search_cache_path(root, lang, q);
    let cached = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<Vec<WikiSearchHit>>(&raw).ok())
        .filter(|hits| !hits.is_empty());
    if let Some(hits) = cached.clone() {
        return Ok(hits);
    }
    match search(q) {
        Ok(hits) => {
            if !hits.is_empty() {
                if let Ok(raw) = serde_json::to_string(&hits) {
                    let _ = fs::create_dir_all(root.join("searches"));
                    let _ = fs::write(&path, raw);
                }
            }
            Ok(hits)
        }
        Err(e) => Err(e),
    }
}

/// Fetch a Stardew Valley Wiki page via MediaWiki `action=parse` API with local JSON disk caching.
///
/// A page that was opened before always opens from the local cache, whatever its age; only
/// `force_refresh` (the 刷新 button) goes back to the wiki. If the wiki can't be reached or
/// answers with an error, any cached copy is shown instead of an error.
pub fn fetch_wiki_page(
    lang: WikiLang,
    title: &str,
    force_refresh: bool,
) -> Result<WikiPage, String> {
    fetch_wiki_page_with(&wiki_cache_root(), lang, title, force_refresh, |url| {
        fetch_wiki_json(url, lang)
    })
}

fn fetch_wiki_page_with(
    root: &Path,
    lang: WikiLang,
    title: &str,
    force_refresh: bool,
    fetch_json: impl Fn(&str) -> Result<Value, String>,
) -> Result<WikiPage, String> {
    let clean_title = title.split('#').next().unwrap_or_default().trim().replace('_', " ");
    let clean_title = if clean_title.is_empty() {
        lang.default_home_page().replace('_', " ")
    } else {
        clean_title
    };

    let cache_path = page_cache_path(root, lang, &clean_title);

    if !force_refresh {
        if let Some(cached) = read_cached_page(&cache_path) {
            return Ok(cached);
        }
    }

    let url = format!(
        "{}?action=parse&page={}&prop=text%7Cdisplaytitle%7Csections%7Clanglinks&redirects=1&disableeditsection=1&disabletoc=1&format=json&formatversion=2",
        lang.api_url(),
        url_encode(&clean_title)
    );

    let fetched = fetch_json(&url).and_then(|resp| parse_page_response(&resp, lang, &clean_title));
    let page = match fetched {
        Ok(page) => page,
        Err(e) => {
            // Offline / rate-limited / API hiccup: a copy we already have beats an error.
            if let Some(cached) = read_cached_page(&cache_path) {
                return Ok(cached);
            }
            return Err(e);
        }
    };

    if let Ok(serialized) = serde_json::to_string(&page) {
        let _ = fs::create_dir_all(root.join("pages"));
        let _ = fs::write(&cache_path, &serialized);
        // Also file it under the title the wiki redirected to, so opening it by that name
        // (links, the language switch, the refresh button) finds it in the cache too.
        let canonical_path = page_cache_path(root, lang, &page.title);
        if canonical_path != cache_path {
            let _ = fs::write(&canonical_path, &serialized);
        }
    }

    Ok(page)
}

fn parse_page_response(resp: &Value, lang: WikiLang, clean_title: &str) -> Result<WikiPage, String> {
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

    let (infobox, blocks, image_urls) = parse_mediawiki_html(html, lang);

    let page = WikiPage {
        lang,
        title: canonical_title.clone(),
        display_title: if display_title.is_empty() {
            canonical_title.clone()
        } else {
            display_title
        },
        source_url: format!("{}/{}", lang.base_url(), url_encode(&canonical_title.replace(' ', "_"))),
        fetched_at: now_unix_secs(),
        from_cache: false,
        infobox,
        sections,
        blocks,
        image_urls,
        langlinks,
    };

    Ok(page)
}

/// Download & locally cache a Wiki image by URL (returns raw bytes + local path).
pub fn fetch_or_load_cached_image(url: &str) -> Result<(Vec<u8>, PathBuf), String> {
    let key = fnv1a_hex(url);
    let ext = if url.to_ascii_lowercase().ends_with(".jpg")
        || url.to_ascii_lowercase().ends_with(".jpeg")
    {
        "jpg"
    } else if url.to_ascii_lowercase().ends_with(".gif") {
        "gif"
    } else {
        "png"
    };
    let path = wiki_cache_root()
        .join("images")
        .join(format!("{key}.{ext}"));

    if path.is_file() {
        if let Ok(bytes) = fs::read(&path) {
            if !bytes.is_empty() {
                return Ok((bytes, path));
            }
        }
    }

    let agent = http_agent();
    let resp = agent
        .get(url)
        .call()
        .map_err(|e| format!("拉取图片失败: {e}"))?;
    let mut bytes = Vec::new();
    use std::io::Read;
    resp.into_reader()
        .take(8 * 1024 * 1024)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("读取图片流失败: {e}"))?;
    let _ = fs::write(&path, &bytes);
    Ok((bytes, path))
}

pub fn resolve_media_url(src: &str, lang: WikiLang) -> String {
    let s = src.trim();
    if s.starts_with("https://") || s.starts_with("http://") {
        s.to_string()
    } else if s.starts_with("//") {
        format!("https:{s}")
    } else if s.starts_with('/') {
        format!("{}{}", lang.base_url(), s)
    } else {
        format!("{}/{}", lang.base_url(), s)
    }
}

/// Pure-Rust MediaWiki HTML → structured rich-text AST parser (zero Chromium/WebView).
pub fn parse_mediawiki_html(
    html: &str,
    lang: WikiLang,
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
        let ib = parse_infobox_table(&table_html, lang);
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
                    let inlines = parse_inlines(&inner, lang, &mut register_img);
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
                    let items = parse_list_items(&inner, lang, &mut register_img);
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
                        let url = resolve_media_url(&src, lang);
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

fn parse_infobox_table(table_inner: &str, lang: WikiLang) -> WikiInfobox {
    let mut title = String::new();
    let mut image_url = None;
    let mut rows = Vec::new();

    if let Some((src, _)) = extract_first_img(table_inner) {
        image_url = Some(resolve_media_url(&src, lang));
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
    lang: WikiLang,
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
        let inlines = parse_inlines(&inner, lang, register_img);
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
    lang: WikiLang,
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
                            let url = resolve_media_url(&src, lang);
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
                        let url = resolve_media_url(&src, lang);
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
    let path = href.trim_start_matches('/').split('#').next().unwrap_or_default();
    if path.is_empty() || path.contains(':') && path.starts_with("Special:") {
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

/// Async manager for egui native Wiki tab (non-blocking search, page fetch, and image decoding).
/// What the article view should draw for one wiki image.
pub enum WikiImageState {
    Ready(egui::TextureHandle),
    Loading,
    Failed,
}

/// Most pages kept in memory for instant back/forward and re-opening in one session.
const MEM_PAGE_CAP: usize = 64;
/// GPU texture cap for wiki images (least recently drawn are dropped first).
const TEXTURE_CAP: usize = 48;

type PageResult = (String, Result<WikiPage, String>);

pub struct WikiManager {
    pub lang: WikiLang,
    pub query: String,
    pub search_hits: Vec<WikiSearchHit>,
    pub searching: bool,
    pub current_page: Option<WikiPage>,
    pub loading_page: bool,
    pub last_error: Option<String>,
    /// A friendly, non-alarming note (e.g. "no such entry, searched for you instead").
    pub notice: Option<String>,
    pub history: Vec<(WikiLang, String)>,
    pub history_idx: Option<usize>,
    pub textures: HashMap<String, egui::TextureHandle>,
    texture_last_used: HashMap<String, u64>,
    frame: u64,
    in_flight_images: HashSet<String>,
    failed_images: HashSet<String>,
    mem_pages: HashMap<String, WikiPage>,
    mem_order: Vec<String>,
    search_rx: Option<Receiver<Result<Vec<WikiSearchHit>, String>>>,
    page_rx: Option<Receiver<PageResult>>,
    img_tx: mpsc::Sender<(String, Option<egui::ColorImage>)>,
    img_rx: Receiver<(String, Option<egui::ColorImage>)>,
}

fn mem_key(lang: WikiLang, title: &str) -> String {
    format!("{}|{}", lang.code(), normalize_title_key(title))
}

impl WikiManager {
    pub fn new(initial_lang: WikiLang) -> Self {
        let (img_tx, img_rx) = mpsc::channel();
        Self {
            lang: initial_lang,
            query: String::new(),
            search_hits: Vec::new(),
            searching: false,
            current_page: None,
            loading_page: false,
            last_error: None,
            notice: None,
            history: Vec::new(),
            history_idx: None,
            textures: HashMap::new(),
            texture_last_used: HashMap::new(),
            frame: 0,
            in_flight_images: HashSet::new(),
            failed_images: HashSet::new(),
            mem_pages: HashMap::new(),
            mem_order: Vec::new(),
            search_rx: None,
            page_rx: None,
            img_tx,
            img_rx,
        }
    }

    pub fn trigger_search(&mut self) {
        let q = self.query.trim().to_string();
        if q.is_empty() {
            self.search_hits.clear();
            return;
        }
        let lang = self.lang;
        let (tx, rx) = mpsc::channel();
        self.searching = true;
        self.search_rx = Some(rx);
        thread::spawn(move || {
            let _ = tx.send(search_wiki_cached(lang, &q));
        });
    }

    /// True when this title was opened before (this session or any earlier one).
    pub fn has_cached_page(&self, lang: WikiLang, title: &str) -> bool {
        self.mem_pages.contains_key(&mem_key(lang, title))
            || page_cache_path(&wiki_cache_root(), lang, title).is_file()
    }

    fn remember_page(&mut self, requested_title: &str, page: &WikiPage) {
        for title in [requested_title, page.title.as_str()] {
            let key = mem_key(page.lang, title);
            if !self.mem_pages.contains_key(&key) {
                self.mem_order.push(key.clone());
            }
            self.mem_pages.insert(key, page.clone());
        }
        while self.mem_order.len() > MEM_PAGE_CAP {
            let oldest = self.mem_order.remove(0);
            self.mem_pages.remove(&oldest);
        }
    }

    fn show_page(&mut self, page: WikiPage) {
        let imgs = page.image_urls.clone();
        self.current_page = Some(page);
        for u in imgs.into_iter().take(24) {
            self.ensure_image_loaded(&u);
        }
    }

    pub fn open_page(&mut self, lang: WikiLang, title: String, force_refresh: bool, push_history: bool) {
        self.lang = lang;
        self.last_error = None;
        self.notice = None;
        if push_history {
            if let Some(idx) = self.history_idx {
                self.history.truncate(idx + 1);
            }
            self.history.push((lang, title.clone()));
            self.history_idx = Some(self.history.len() - 1);
        }
        // Opened before in this session: show it at once, no loading screen, no request.
        if !force_refresh {
            if let Some(page) = self.mem_pages.get(&mem_key(lang, &title)).cloned() {
                self.page_rx = None;
                self.loading_page = false;
                self.show_page(page);
                return;
            }
        }
        self.loading_page = true;
        let (tx, rx) = mpsc::channel();
        self.page_rx = Some(rx);
        thread::spawn(move || {
            let res = fetch_wiki_page(lang, &title, force_refresh);
            let _ = tx.send((title, res));
        });
    }

    pub fn switch_language(&mut self) {
        let target_lang = self.lang.opposite();
        let target_title = self
            .current_page
            .as_ref()
            .and_then(|p| p.langlinks.get(target_lang.code()).cloned())
            .unwrap_or_else(|| target_lang.default_home_page().to_string());
        self.search_hits.clear();
        self.open_page(target_lang, target_title, false, true);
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
                let (lang, title) = self.history[new_idx].clone();
                self.open_page(lang, title, false, false);
            }
        }
    }

    pub fn go_forward(&mut self) {
        if let Some(idx) = self.history_idx {
            if idx + 1 < self.history.len() {
                let new_idx = idx + 1;
                self.history_idx = Some(new_idx);
                let (lang, title) = self.history[new_idx].clone();
                self.open_page(lang, title, false, false);
            }
        }
    }

    pub fn ensure_image_loaded(&mut self, url: &str) {
        if url.is_empty()
            || self.textures.contains_key(url)
            || self.in_flight_images.contains(url)
            || self.failed_images.contains(url)
        {
            return;
        }
        self.in_flight_images.insert(url.to_string());
        let url_owned = url.to_string();
        let tx = self.img_tx.clone();
        thread::spawn(move || {
            let decoded = fetch_or_load_cached_image(&url_owned).ok().and_then(|(bytes, path)| {
                match image::load_from_memory(&bytes) {
                    Ok(img) => {
                        let rgba = img.to_rgba8();
                        let size = [rgba.width() as usize, rgba.height() as usize];
                        Some(egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
                    }
                    Err(_) => {
                        // A cut-off or bad download would otherwise fail forever: drop it so
                        // the next session fetches it again (gif/svg just aren't supported).
                        let low = url_owned.to_ascii_lowercase();
                        if !low.ends_with(".gif") && !low.ends_with(".svg") {
                            let _ = fs::remove_file(&path);
                        }
                        None
                    }
                }
            });
            let _ = tx.send((url_owned, decoded));
        });
    }

    /// Texture for `url` if loaded; otherwise starts loading it and says whether it's coming.
    /// Call this only for images on screen, so long pages don't load everything at once.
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

    /// Like [`image_state`], but only starts a download when the image is on screen,
    /// so a long article doesn't fetch (and evict) every picture at once.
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

    /// Texture for `url` only if it is already loaded (no request is made).
    pub fn texture(&mut self, url: &str) -> Option<egui::TextureHandle> {
        let tex = self.textures.get(url).cloned();
        if tex.is_some() {
            self.texture_last_used.insert(url.to_string(), self.frame);
        }
        tex
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        self.frame = self.frame.wrapping_add(1);
        if let Some(rx) = &self.search_rx {
            if let Ok(res) = rx.try_recv() {
                self.searching = false;
                self.search_rx = None;
                match res {
                    Ok(hits) => {
                        let q_low = self.query.trim().to_lowercase();
                        let auto_title = hits
                            .iter()
                            .find(|h| h.title.to_lowercase() == q_low)
                            .or_else(|| hits.first())
                            .map(|h| h.title.clone());
                        self.search_hits = hits;
                        if let Some(title) = auto_title {
                            let lang = self.lang;
                            self.open_page(lang, title, false, true);
                        }
                    }
                    Err(e) => self.last_error = Some(e),
                }
                ctx.request_repaint();
            }
        }
        if let Some(rx) = &self.page_rx {
            if let Ok((requested, res)) = rx.try_recv() {
                self.loading_page = false;
                self.page_rx = None;
                match res {
                    Ok(page) => {
                        self.remember_page(&requested, &page);
                        self.show_page(page);
                    }
                    Err(e) if e.starts_with(MISSING_TITLE_MARKER) => {
                        // Not a real failure: the name just isn't a page title. Search for it.
                        let msg = e.trim_start_matches(MISSING_TITLE_MARKER).trim();
                        self.notice = Some(format!("{msg}，帮你搜了一下相近的词条"));
                        self.query = requested;
                        self.trigger_search();
                    }
                    Err(e) => self.last_error = Some(e),
                }
                ctx.request_repaint();
            }
        }
        while let Ok((url, maybe_img)) = self.img_rx.try_recv() {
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("junimobox_wiki_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("pages")).expect("temp cache dir");
        dir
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
        let root = temp_root("reopen");
        let first = fetch_wiki_page_with(&root, WikiLang::Zh, "铱锭", false, |_| {
            Ok(parse_json("铱锭", "<p>稀有金属</p>"))
        })
        .expect("first load");
        assert!(!first.from_cache);

        // Age the file well past the old 7-day limit: it must still open from disk.
        let path = page_cache_path(&root, WikiLang::Zh, "铱锭");
        let mut aged: WikiPage = serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        aged.fetched_at = 0;
        fs::write(&path, serde_json::to_string(&aged).unwrap()).unwrap();

        let again = fetch_wiki_page_with(&root, WikiLang::Zh, "铱锭", false, no_network).expect("from cache");
        assert!(again.from_cache);
        assert_eq!(again.title, "铱锭");
        // Same entry reached through a link written differently still hits the cache.
        let via_link = fetch_wiki_page_with(&root, WikiLang::Zh, " 铱锭#用途", false, no_network).expect("anchor link");
        assert!(via_link.from_cache);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn redirected_page_is_cached_under_its_real_title_too() {
        let root = temp_root("redirect");
        fetch_wiki_page_with(&root, WikiLang::Zh, "鱼", false, |_| Ok(parse_json("鱼类", "<p>鱼</p>")))
            .expect("load via redirect");
        let by_real_name = fetch_wiki_page_with(&root, WikiLang::Zh, "鱼类", false, no_network)
            .expect("real title opens from cache");
        assert!(by_real_name.from_cache);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn refresh_falls_back_to_cache_on_network_or_api_errors() {
        let root = temp_root("fallback");
        fetch_wiki_page_with(&root, WikiLang::En, "Iridium Bar", false, |_| {
            Ok(parse_json("Iridium Bar", "<p>bar</p>"))
        })
        .expect("first load");
        let offline = fetch_wiki_page_with(&root, WikiLang::En, "Iridium Bar", true, |_| {
            Err("无法连接 Stardew Valley Wiki API: status code 429".to_string())
        })
        .expect("offline refresh keeps the cached copy");
        assert!(offline.from_cache);
        let api_err = fetch_wiki_page_with(&root, WikiLang::En, "Iridium Bar", true, |_| {
            Ok(serde_json::json!({"error": {"code": "ratelimited", "info": "slow down"}}))
        })
        .expect("API error keeps the cached copy");
        assert!(api_err.from_cache);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_title_is_reported_so_the_ui_can_search_instead() {
        let root = temp_root("missing");
        let err = fetch_wiki_page_with(&root, WikiLang::Zh, "鱼", false, |_| {
            Ok(serde_json::json!({"error": {"code": "missingtitle", "info": "The page you specified doesn't exist."}}))
        })
        .expect_err("no such page");
        assert!(err.starts_with(MISSING_TITLE_MARKER));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn title_keys_match_the_old_cache_file_names() {
        // Old builds hashed `title.trim().replace('_', " ").to_lowercase()`; keep finding those files.
        for t in ["Iridium_Bar", "铱锭", "Modding:Player Guide/Getting Started", " Crops "] {
            let old = t.trim().replace('_', " ").to_lowercase();
            assert_eq!(normalize_title_key(t), old);
        }
        assert_eq!(normalize_title_key("Iridium  Bar#Uses"), "iridium bar");
    }

    #[test]
    fn repeated_search_answers_from_cache() {
        let root = temp_root("search");
        let hits = search_wiki_cached_with(&root, WikiLang::Zh, "鱼", |_| {
            Ok(vec![WikiSearchHit { title: "鱼类".into(), snippet: String::new() }])
        })
        .expect("first search");
        assert_eq!(hits.len(), 1);
        let again = search_wiki_cached_with(&root, WikiLang::Zh, " 鱼 ", |_| -> Result<Vec<WikiSearchHit>, String> {
            panic!("a cached search must not go to the network")
        })
        .expect("cached search");
        assert_eq!(again[0].title, "鱼类");
        let _ = fs::remove_dir_all(&root);
    }
}
