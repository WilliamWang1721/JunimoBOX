use crate::config::AppConfig;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

pub struct TranslateManager {
    tx: Sender<String>,
    pub rx: Receiver<(String, String)>,
    pub cache: HashMap<String, String>,
    inflight: HashSet<String>,
}

impl TranslateManager {
    pub fn new() -> Self {
        let cache_path = Self::cache_path();
        let cache: HashMap<String, String> = fs::read_to_string(&cache_path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();

        let (req_tx, req_rx) = mpsc::channel::<String>();
        let (res_tx, res_rx) = mpsc::channel::<(String, String)>();

        thread::spawn(move || {
            let agent = ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(3))
                .build();
            let mut ms_token: Option<(String, Instant)> = None;
            let mut google_failed_recently = false;

            while let Ok(text) = req_rx.recv() {
                let mut translated = None;
                if !google_failed_recently {
                    translated = translate_google_zh(&agent, &text);
                    if translated.is_none() {
                        google_failed_recently = true;
                    }
                }
                if translated.is_none() {
                    translated = translate_microsoft_zh(&agent, &text, &mut ms_token);
                }
                if translated.is_none() && google_failed_recently {
                    translated = translate_google_zh(&agent, &text);
                }
                if let Some(zh) = translated {
                    let _ = res_tx.send((text, zh));
                }
            }
        });

        Self {
            tx: req_tx,
            rx: res_rx,
            cache,
            inflight: HashSet::new(),
        }
    }

    
    /// Enqueues all provided strings (including collapsed/unexpanded GMCM or JSON entries)
    /// for async background translation and returns (translated_count, total_count).
    pub fn enqueue_batch<'a>(&mut self, texts: impl IntoIterator<Item = &'a str>) -> (usize, usize) {
        let mut total = 0usize;
        let mut done = 0usize;
        for raw in texts {
            let trimmed = raw.trim();
            if trimmed.is_empty() || trimmed.chars().any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c)) {
                continue;
            }
            total += 1;
            if self.cache.contains_key(trimmed) {
                done += 1;
            } else if self.inflight.insert(trimmed.to_string()) {
                let _ = self.tx.send(trimmed.to_string());
            }
        }
        (done, total)
    }

    pub fn has_inflight(&self) -> bool {
        !self.inflight.is_empty()
    }

    fn cache_path() -> PathBuf {
        AppConfig::data_root_dir().join("translations_zh.json")
    }

    pub fn poll(&mut self) {
        let mut updated = false;
        while let Ok((src, zh)) = self.rx.try_recv() {
            self.inflight.remove(&src);
            self.cache.insert(src, zh);
            updated = true;
        }
        if updated {
            let p = Self::cache_path();
            if let Some(parent) = p.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string_pretty(&self.cache) {
                let _ = fs::write(p, json);
            }
        }
    }

    /// Returns translated Chinese string if cached; otherwise queues async translation and returns original.
    pub fn get_or_request<'a>(&'a mut self, raw: &'a str, enabled: bool) -> &'a str {
        if !enabled || raw.trim().is_empty() || contains_cjk(raw) {
            return raw;
        }
        if let Some(zh) = self.cache.get(raw) {
            return zh.as_str();
        }
        if self.inflight.insert(raw.to_string()) {
            let _ = self.tx.send(raw.to_string());
        }
        raw
    }

    /// Returns `(display_text, optional_original_text)` so callers can render the original English
    /// string in a distinct secondary color whenever translation is active.
    pub fn get_pair(&mut self, raw: &str, enabled: bool) -> (String, Option<String>) {
        if !enabled || raw.trim().is_empty() || contains_cjk(raw) {
            return (raw.to_string(), None);
        }
        if let Some(zh) = self.cache.get(raw) {
            if !zh.eq_ignore_ascii_case(raw) {
                return (zh.clone(), Some(raw.to_string()));
            }
            return (raw.to_string(), None);
        }
        if self.inflight.insert(raw.to_string()) {
            let _ = self.tx.send(raw.to_string());
        }
        (raw.to_string(), None)
    }
}

pub fn contains_cjk(s: &str) -> bool {
    s.chars()
        .any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c) || ('\u{3400}'..='\u{4DBF}').contains(&c))
}

/// Converts CamelCase / snake_case config keys into readable English words before translating.
pub fn humanize_key(key: &str) -> String {
    let mut out = String::with_capacity(key.len() + 6);
    let mut prev_lower = false;
    for ch in key.chars() {
        if ch == '_' || ch == '-' {
            out.push(' ');
            prev_lower = false;
        } else if ch.is_uppercase() && prev_lower {
            out.push(' ');
            out.push(ch);
            prev_lower = false;
        } else {
            out.push(ch);
            prev_lower = ch.is_lowercase();
        }
    }
    out
}

fn translate_google_zh(agent: &ureq::Agent, text: &str) -> Option<String> {
    let clean = humanize_key(text);
    let encoded = url_encode(&clean);
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=zh-CN&dt=t&q={encoded}"
    );
    let resp = agent
        .get(&url)
        .set("User-Agent", "Mozilla/5.0")
        .call()
        .ok()?;
    let val: serde_json::Value = resp.into_json().ok()?;
    let arr = val.get(0)?.as_array()?;
    let mut out = String::new();
    for seg in arr {
        if let Some(part) = seg.get(0).and_then(|v| v.as_str()) {
            out.push_str(part);
        }
    }
    let trimmed = out.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

/// Automatic Microsoft Edge Translator fallback (works reliably without VPN when Google Translate is unreachable).
fn translate_microsoft_zh(
    agent: &ureq::Agent,
    text: &str,
    cached_token: &mut Option<(String, Instant)>,
) -> Option<String> {
    let need_refresh = match cached_token {
        Some((_, t)) => t.elapsed() >= Duration::from_secs(480),
        None => true,
    };
    if need_refresh {
        let tok_resp = agent
            .get("https://edge.microsoft.com/translate/auth")
            .set("User-Agent", "Mozilla/5.0")
            .call()
            .ok()?;
        let tok = tok_resp.into_string().ok()?.trim().to_string();
        if tok.is_empty() {
            return None;
        }
        *cached_token = Some((tok, Instant::now()));
    }
    let (token, _) = cached_token.as_ref()?;
    let clean = humanize_key(text);
    let body = serde_json::json!([{ "Text": clean }]);
    let resp = agent
        .post("https://api-edge.cognitive.microsofttranslator.com/translate?from=en&to=zh-Hans&api-version=3.0")
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json")
        .set("User-Agent", "Mozilla/5.0")
        .send_json(body)
        .ok()?;
    let val: serde_json::Value = resp.into_json().ok()?;
    let zh = val
        .get(0)?
        .get("translations")?
        .get(0)?
        .get("text")?
        .as_str()?
        .trim();
    if zh.is_empty() {
        None
    } else {
        Some(zh.to_string())
    }
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            b' ' => out.push_str("%20"),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}
