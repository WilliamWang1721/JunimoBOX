use crate::config::AppConfig;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const WIKI_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const CACHE_TTL_SECS: u64 = 60 * 60 * 24 * 7; // 7 days local cache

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

/// Fetch a Stardew Valley Wiki page via MediaWiki `action=parse` API with local JSON disk caching.
pub fn fetch_wiki_page(
    lang: WikiLang,
    title: &str,
    force_refresh: bool,
) -> Result<WikiPage, String> {
    let clean_title = title.trim().replace('_', " ");
    let clean_title = if clean_title.is_empty() {
        lang.default_home_page().replace('_', " ")
    } else {
        clean_title
    };

    let cache_key = format!("{}_{}", lang.code(), fnv1a_hex(&clean_title.to_lowercase()));
    let cache_path = wiki_cache_root().join("pages").join(format!("{cache_key}.json"));

    if !force_refresh && cache_path.is_file() {
        if let Ok(raw) = fs::read_to_string(&cache_path) {
            if let Ok(mut cached) = serde_json::from_str::<WikiPage>(&raw) {
                let age = now_unix_secs().saturating_sub(cached.fetched_at);
                if age < CACHE_TTL_SECS {
                    cached.from_cache = true;
                    return Ok(cached);
                }
            }
        }
    }

    let url = format!(
        "{}?action=parse&page={}&prop=text%7Cdisplaytitle%7Csections%7Clanglinks&redirects=1&disableeditsection=1&disabletoc=1&format=json&formatversion=2",
        lang.api_url(),
        url_encode(&clean_title)
    );

    let resp: Value = match fetch_wiki_json(&url, lang) {
        Ok(v) => v,
        Err(e) => {
            // Offline graceful fallback to stale cache if available
            if cache_path.is_file() {
                if let Ok(raw) = fs::read_to_string(&cache_path) {
                    if let Ok(mut cached) = serde_json::from_str::<WikiPage>(&raw) {
                        cached.from_cache = true;
                        return Ok(cached);
                    }
                }
            }
            return Err(e);
        }
    };

    if let Some(err) = resp.get("error") {
        let info = err
            .get("info")
            .and_then(|v| v.as_str())
            .unwrap_or("未找到对应词条");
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

    if let Ok(serialized) = serde_json::to_string(&page) {
        let _ = fs::write(&cache_path, serialized);
    }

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
pub struct WikiManager {
    pub lang: WikiLang,
    pub query: String,
    pub search_hits: Vec<WikiSearchHit>,
    pub searching: bool,
    pub current_page: Option<WikiPage>,
    pub loading_page: bool,
    pub last_error: Option<String>,
    pub history: Vec<(WikiLang, String)>,
    pub history_idx: Option<usize>,
    pub textures: HashMap<String, egui::TextureHandle>,
    in_flight_images: HashSet<String>,
    search_rx: Option<Receiver<Result<Vec<WikiSearchHit>, String>>>,
    page_rx: Option<Receiver<Result<WikiPage, String>>>,
    img_tx: mpsc::Sender<(String, Option<egui::ColorImage>)>,
    img_rx: Receiver<(String, Option<egui::ColorImage>)>,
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
            history: Vec::new(),
            history_idx: None,
            textures: HashMap::new(),
            in_flight_images: HashSet::new(),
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
            let _ = tx.send(search_wiki(lang, &q));
        });
    }

    pub fn open_page(&mut self, lang: WikiLang, title: String, force_refresh: bool, push_history: bool) {
        self.lang = lang;
        self.loading_page = true;
        self.last_error = None;
        if push_history {
            if let Some(idx) = self.history_idx {
                self.history.truncate(idx + 1);
            }
            self.history.push((lang, title.clone()));
            self.history_idx = Some(self.history.len() - 1);
        }
        let (tx, rx) = mpsc::channel();
        self.page_rx = Some(rx);
        thread::spawn(move || {
            let _ = tx.send(fetch_wiki_page(lang, &title, force_refresh));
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
        {
            return;
        }
        self.in_flight_images.insert(url.to_string());
        let url_owned = url.to_string();
        let tx = self.img_tx.clone();
        thread::spawn(move || {
            let decoded = fetch_or_load_cached_image(&url_owned)
                .ok()
                .and_then(|(bytes, _)| image::load_from_memory(&bytes).ok())
                .map(|img| {
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw())
                });
            let _ = tx.send((url_owned, decoded));
        });
    }

    pub fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.search_rx {
            if let Ok(res) = rx.try_recv() {
                self.searching = false;
                self.search_rx = None;
                match res {
                    Ok(hits) => self.search_hits = hits,
                    Err(e) => self.last_error = Some(e),
                }
                ctx.request_repaint();
            }
        }
        if let Some(rx) = &self.page_rx {
            if let Ok(res) = rx.try_recv() {
                self.loading_page = false;
                self.page_rx = None;
                match res {
                    Ok(page) => {
                        let imgs = page.image_urls.clone();
                        self.current_page = Some(page);
                        for u in imgs.into_iter().take(24) {
                            self.ensure_image_loaded(&u);
                        }
                    }
                    Err(e) => self.last_error = Some(e),
                }
                ctx.request_repaint();
            }
        }
        while let Ok((url, maybe_img)) = self.img_rx.try_recv() {
            if let Some(color_img) = maybe_img {
                if self.textures.len() >= 48 {
                    if let Some(evict_key) = self.textures.keys().next().cloned() {
                        self.textures.remove(&evict_key);
                    }
                }
                let handle = ctx.load_texture(
                    format!("wiki_img_{}", fnv1a_hex(&url)),
                    color_img,
                    egui::TextureOptions::NEAREST,
                );
                self.textures.insert(url, handle);
                ctx.request_repaint();
            }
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
}
