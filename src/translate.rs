use crate::config::AppConfig;
use crate::i18n::AppLang;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

pub struct TranslateManager {
    tx: Sender<(AppLang, String)>,
    pub rx: Receiver<(AppLang, String, String)>,
    pub target_lang: AppLang,
    pub cache: HashMap<String, String>,
    inflight: HashSet<String>,
    dirty_since: Option<Instant>,
}

impl TranslateManager {
    pub fn new() -> Self {
        Self::new_for_lang(crate::i18n::active_lang())
    }

    pub fn new_for_lang(target_lang: AppLang) -> Self {
        let cache = Self::load_cache(target_lang);

        let (req_tx, req_rx) = mpsc::channel::<(AppLang, String)>();
        let (res_tx, res_rx) = mpsc::channel::<(AppLang, String, String)>();

        thread::spawn(move || {
            let agent = ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(4))
                .build();
            let mut ms_token: Option<(String, Instant)> = None;
            let mut google_failed_recently = false;

            while let Ok((lang, text)) = req_rx.recv() {
                let mut translated = None;
                if !google_failed_recently {
                    translated = translate_google(&agent, &text, lang);
                    if translated.is_none() {
                        google_failed_recently = true;
                    }
                }
                if translated.is_none() {
                    translated = translate_microsoft(&agent, &text, lang, &mut ms_token);
                }
                if translated.is_none() && google_failed_recently {
                    translated = translate_google(&agent, &text, lang);
                }
                if let Some(out) = translated {
                    let _ = res_tx.send((lang, text, out));
                }
            }
        });

        Self {
            tx: req_tx,
            rx: res_rx,
            target_lang,
            cache,
            inflight: HashSet::new(),
            dirty_since: None,
        }
    }

    /// Switch active translation target language, loading its isolated disk cache and clearing stale entries.
    pub fn flush_cache_now(&mut self) {
        if self.dirty_since.take().is_none() {
            return;
        }
        let p = Self::cache_path(self.target_lang);
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(&self.cache) {
            let _ = fs::write(p, json);
        }
    }

    pub fn set_target_lang(&mut self, lang: AppLang) {
        if self.target_lang == lang {
            return;
        }
        self.flush_cache_now();
        self.target_lang = lang;
        self.cache = Self::load_cache(lang);
        self.inflight.clear();
    }

    fn cache_path(lang: AppLang) -> PathBuf {
        let safe = lang.code().to_lowercase();
        AppConfig::data_root_dir().join(format!("translations_{safe}.json"))
    }

    fn load_cache(lang: AppLang) -> HashMap<String, String> {
        let path = Self::cache_path(lang);
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(map) = serde_json::from_str::<HashMap<String, String>>(&raw) {
                return map;
            }
        }
        // Migrate legacy Chinese cache only for Simplified Chinese
        if lang == AppLang::ZhHans {
            let legacy = AppConfig::data_root_dir().join("translations_zh.json");
            if let Ok(raw) = fs::read_to_string(&legacy) {
                if let Ok(map) = serde_json::from_str::<HashMap<String, String>>(&raw) {
                    return map;
                }
            }
        }
        HashMap::new()
    }

    /// Enqueues all provided strings for async background translation into the active UI language
    /// and returns (translated_count, total_count).
    pub fn enqueue_batch<'a>(&mut self, texts: impl IntoIterator<Item = &'a str>) -> (usize, usize) {
        let lang = self.target_lang;
        let mut total = 0usize;
        let mut done = 0usize;
        for raw in texts {
            let trimmed = raw.trim();
            if trimmed.is_empty() || already_in_target_lang(trimmed, lang) {
                continue;
            }
            total += 1;
            if self.cache.contains_key(trimmed) {
                done += 1;
            } else if !self.inflight.contains(trimmed) {
                let owned = trimmed.to_string();
                self.inflight.insert(owned.clone());
                let _ = self.tx.send((lang, owned));
            }
        }
        (done, total)
    }

    pub fn has_inflight(&self) -> bool {
        !self.inflight.is_empty()
    }

    pub fn poll(&mut self) {
        let mut updated = false;
        while let Ok((lang, src, out)) = self.rx.try_recv() {
            if lang != self.target_lang {
                continue;
            }
            self.inflight.remove(&src);
            self.cache.insert(src, out);
            updated = true;
        }
        if updated && self.dirty_since.is_none() {
            self.dirty_since = Some(Instant::now());
        }
        if let Some(since) = self.dirty_since {
            if self.inflight.is_empty() || since.elapsed() >= Duration::from_secs(2) {
                self.flush_cache_now();
            }
        }
    }

    /// Returns translated string for the active language if cached; otherwise queues async translation.
    pub fn get_or_request<'a>(&'a mut self, raw: &'a str, enabled: bool) -> &'a str {
        let lang = self.target_lang;
        if !enabled || raw.trim().is_empty() || already_in_target_lang(raw, lang) {
            return raw;
        }
        if let Some(tr) = self.cache.get(raw) {
            return tr.as_str();
        }
        if !self.inflight.contains(raw) {
            let owned = raw.to_string();
            self.inflight.insert(owned.clone());
            let _ = self.tx.send((lang, owned));
        }
        raw
    }

    /// Returns `(display_text, optional_original_text)` so callers can render the original
    /// string in a distinct secondary color whenever translation is active.
    pub fn get_pair(&mut self, raw: &str, enabled: bool) -> (String, Option<String>) {
        let lang = self.target_lang;
        if !enabled || raw.trim().is_empty() || already_in_target_lang(raw, lang) {
            return (raw.to_string(), None);
        }
        if let Some(tr) = self.cache.get(raw) {
            if !tr.eq_ignore_ascii_case(raw) {
                return (tr.clone(), Some(raw.to_string()));
            }
            return (raw.to_string(), None);
        }
        if !self.inflight.contains(raw) {
            let owned = raw.to_string();
            self.inflight.insert(owned.clone());
            let _ = self.tx.send((lang, owned));
        }
        (raw.to_string(), None)
    }
}

pub fn contains_cjk(s: &str) -> bool {
    s.chars()
        .any(|c| ('\u{4E00}'..='\u{9FFF}').contains(&c) || ('\u{3400}'..='\u{4DBF}').contains(&c))
}

fn contains_kana(s: &str) -> bool {
    s.chars().any(|c| ('\u{3040}'..='\u{30FF}').contains(&c))
}

fn contains_hangul(s: &str) -> bool {
    s.chars().any(|c| ('\u{AC00}'..='\u{D7AF}').contains(&c) || ('\u{1100}'..='\u{11FF}').contains(&c))
}

fn contains_cyrillic(s: &str) -> bool {
    s.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
}

/// Fast heuristic to avoid translating text that is already written in the target language's script.
pub fn already_in_target_lang(s: &str, lang: AppLang) -> bool {
    match lang {
        AppLang::ZhHans | AppLang::ZhHant => contains_cjk(s),
        AppLang::En => !contains_cjk(s) && !contains_kana(s) && !contains_hangul(s) && !contains_cyrillic(s) && s.is_ascii(),
        AppLang::Ja => contains_kana(s),
        AppLang::Ko => contains_hangul(s),
        AppLang::Ru => contains_cyrillic(s),
        AppLang::Fr | AppLang::Es | AppLang::De | AppLang::PtBr => false,
    }
}

fn google_lang_code(lang: AppLang) -> &'static str {
    match lang {
        AppLang::ZhHans => "zh-CN",
        AppLang::ZhHant => "zh-TW",
        AppLang::En => "en",
        AppLang::Fr => "fr",
        AppLang::Ru => "ru",
        AppLang::Es => "es",
        AppLang::Ja => "ja",
        AppLang::Ko => "ko",
        AppLang::De => "de",
        AppLang::PtBr => "pt",
    }
}

fn microsoft_lang_code(lang: AppLang) -> &'static str {
    match lang {
        AppLang::ZhHans => "zh-Hans",
        AppLang::ZhHant => "zh-Hant",
        AppLang::En => "en",
        AppLang::Fr => "fr",
        AppLang::Ru => "ru",
        AppLang::Es => "es",
        AppLang::Ja => "ja",
        AppLang::Ko => "ko",
        AppLang::De => "de",
        AppLang::PtBr => "pt",
    }
}

/// Converts CamelCase / snake_case config keys into readable words before translating.
pub fn humanize_key(key: &str) -> String {
    if contains_cjk(key) || key.contains(' ') {
        return key.to_string();
    }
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

fn translate_google(agent: &ureq::Agent, text: &str, lang: AppLang) -> Option<String> {
    let clean = humanize_key(text);
    let encoded = url_encode(&clean);
    let tl = google_lang_code(lang);
    let url = format!(
        "https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={tl}&dt=t&q={encoded}"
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
fn translate_microsoft(
    agent: &ureq::Agent,
    text: &str,
    lang: AppLang,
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
    let to = microsoft_lang_code(lang);
    let url = format!(
        "https://api-edge.cognitive.microsofttranslator.com/translate?to={to}&api-version=3.0"
    );
    let resp = agent
        .post(&url)
        .set("Authorization", &format!("Bearer {token}"))
        .set("Content-Type", "application/json")
        .set("User-Agent", "Mozilla/5.0")
        .send_json(body)
        .ok()?;
    let val: serde_json::Value = resp.into_json().ok()?;
    let tr = val
        .get(0)?
        .get("translations")?
        .get(0)?
        .get("text")?
        .as_str()?
        .trim();
    if tr.is_empty() {
        None
    } else {
        Some(tr.to_string())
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

impl Drop for TranslateManager {
    fn drop(&mut self) {
        self.flush_cache_now();
    }
}
