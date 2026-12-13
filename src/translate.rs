use crate::config::AppConfig;
use crate::i18n::AppLang;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc,
};
use std::thread;
use std::time::{Duration, Instant};

// None identifies foreground requests (e.g. the changelog), which must not
// depend on a player's Mod translation preference or block on a whole library.
type Request = (AppLang, String, Option<usize>);
type Reply = (AppLang, String, Option<usize>, Option<String>);

pub struct TranslateManager {
    tx: Sender<Request>,
    rx: Receiver<Reply>,
    generation: Arc<AtomicUsize>,
    warming: Option<String>,
    pub mod_package: Option<Arc<HashMap<String, String>>>,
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

        let (req_tx, req_rx) = mpsc::channel::<Request>();
        let (res_tx, res_rx) = mpsc::channel::<Reply>();

        let generation = Arc::new(AtomicUsize::new(0));
        let current = generation.clone();
        thread::spawn(move || {
            let agent = ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(4))
                .build();
            let mut ms_token: Option<(String, Instant)> = None;
            let mut google_failed_at: Option<Instant> = None;

            while let Ok((lang, text, ticket)) = req_rx.recv() {
                let stale = || ticket.is_some_and(|id| current.load(Ordering::Acquire) != id);
                if stale() {
                    continue;
                }
                let try_google_first = google_failed_at
                    .map(|t| t.elapsed() >= Duration::from_secs(60))
                    .unwrap_or(true);
                let mut translated = None;
                if try_google_first {
                    translated = translate_google(&agent, &text, lang);
                    if translated.is_none() {
                        google_failed_at = Some(Instant::now());
                    } else {
                        google_failed_at = None;
                    }
                }
                if translated.is_none() && !stale() {
                    translated = translate_microsoft(&agent, &text, lang, &mut ms_token);
                }
                let _ = res_tx.send((lang, text, ticket, translated));
            }
        });

        Self {
            generation,
            warming: None,
            mod_package: None,
            tx: req_tx,
            rx: res_rx,
            target_lang,
            cache,
            inflight: HashSet::new(),
            dirty_since: None,
        }
    }

    pub fn flush_cache_now(&mut self) {
        if self.dirty_since.take().is_none() {
            return;
        }
        let p = Self::cache_path(self.target_lang);
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(&self.cache) {
            let _ = crate::config::atomic_write(&p, json.as_bytes());
        }
    }

    pub fn set_target_lang(&mut self, lang: AppLang) {
        if self.target_lang == lang {
            return;
        }
        self.flush_cache_now();
        self.cancel_mod_translation();
        self.mod_package = None;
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
    pub fn enqueue_batch<'a>(
        &mut self,
        texts: impl IntoIterator<Item = &'a str>,
    ) -> (usize, usize) {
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
                let _ = self.tx.send((lang, owned, None));
            }
        }
        (done, total)
    }

    pub fn has_inflight(&self) -> bool {
        !self.inflight.is_empty()
    }

    pub fn poll(&mut self) {
        let mut updated = false;
        while let Ok((lang, src, ticket, out)) = self.rx.try_recv() {
            if lang != self.target_lang {
                continue;
            }
            if let Some(id) = ticket {
                if self.generation.load(Ordering::Acquire) != id
                    || self.warming.as_ref() != Some(&src)
                {
                    continue;
                }
                self.warming = None;
                if self.cache.contains_key(&src) {
                    continue;
                }
            } else {
                self.inflight.remove(&src);
            }
            if let Some(tr) = out.filter(|text| {
                ticket.is_none()
                    || (!text.trim().is_empty()
                        && text.len() <= 2048
                        && !text.chars().any(char::is_control))
            }) {
                self.cache.insert(src, tr);
                updated = true;
            }
        }
        if updated && self.dirty_since.is_none() {
            self.dirty_since = Some(Instant::now());
        }
        if let Some(since) = self.dirty_since {
            if since.elapsed() >= Duration::from_secs(2) {
                self.flush_cache_now();
            }
        }
    }

    /// Returns translated string for the active language if cached; otherwise queues async translation.
    pub fn get_or_request<'a>(&'a mut self, raw: &'a str, enabled: bool) -> &'a str {
        let lang = self.target_lang;
        let trimmed = raw.trim();
        if !enabled || trimmed.is_empty() || already_in_target_lang(trimmed, lang) {
            return raw;
        }
        if let Some(tr) = self.cache.get(trimmed) {
            return tr.as_str();
        }
        if !self.inflight.contains(trimmed) {
            let owned = trimmed.to_string();
            self.inflight.insert(owned.clone());
            let _ = self.tx.send((lang, owned, None));
        }
        raw
    }

    // Only the library scanner may enqueue Mod data. Drawing a config editor,
    // including a dynamic choice or a key which is actually a player name,
    // must never implicitly send arbitrary text to the provider.
    pub fn cached_label<'a>(&'a self, raw: &'a str, enabled: bool) -> &'a str {
        if enabled {
            self.mod_package
                .as_ref()
                .and_then(|pack| pack.get(raw.trim()))
                .or_else(|| self.cache.get(raw.trim()))
                .map(String::as_str)
                .unwrap_or(raw)
        } else {
            raw
        }
    }

    pub fn get_pair(&self, raw: &str, enabled: bool) -> (String, Option<String>) {
        let translated = self.cached_label(raw, enabled);
        if translated.eq_ignore_ascii_case(raw.trim()) {
            (raw.to_owned(), None)
        } else {
            (translated.to_owned(), Some(raw.to_owned()))
        }
    }

    pub fn cancel_mod_translation(&mut self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
        self.warming = None;
    }

    pub fn warming(&self) -> bool {
        self.warming.is_some()
    }

    /// At most one outstanding background job. The canonical fingerprint is
    /// the full source label itself within a target-language-specific cache.
    pub fn warm_label(&mut self, label: String) {
        let lang = self.target_lang;
        if self.warming.is_some()
            || self.cache.contains_key(&label)
            || self.inflight.contains(&label)
            || already_in_target_lang(&label, lang)
        {
            return;
        }
        let ticket = self.generation.load(Ordering::Acquire);
        if self.tx.send((lang, label.clone(), Some(ticket))).is_ok() {
            self.warming = Some(label);
        }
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
    s.chars()
        .any(|c| ('\u{AC00}'..='\u{D7AF}').contains(&c) || ('\u{1100}'..='\u{11FF}').contains(&c))
}

fn contains_cyrillic(s: &str) -> bool {
    s.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c))
}

/// Fast heuristic to avoid translating text that is already written in the target language's script.
pub fn already_in_target_lang(s: &str, lang: AppLang) -> bool {
    match lang {
        AppLang::ZhHans | AppLang::ZhHant => contains_cjk(s),
        AppLang::En => {
            !contains_cjk(s)
                && !contains_kana(s)
                && !contains_hangul(s)
                && !contains_cyrillic(s)
                && s.is_ascii()
        }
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
    let encoded = crate::util::url_encode(&clean);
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

impl Drop for TranslateManager {
    fn drop(&mut self) {
        self.cancel_mod_translation();
        self.flush_cache_now();
    }
}

#[cfg(test)]
mod mod_translation_tests {
    use super::*;

    fn harness(lang: AppLang) -> (TranslateManager, Receiver<Request>, Sender<Reply>) {
        let (tx, requests) = mpsc::channel();
        let (replies, rx) = mpsc::channel();
        (
            TranslateManager {
                tx,
                rx,
                target_lang: lang,
                cache: HashMap::new(),
                inflight: HashSet::new(),
                generation: Arc::default(),
                warming: None,
                mod_package: None,
                dirty_since: None,
            },
            requests,
            replies,
        )
    }

    #[test]
    fn cache_hit_never_sends_and_stale_invalid_or_failed_replies_never_replace() {
        let (mut t, requests, replies) = harness(AppLang::Fr);
        t.cache.insert("Speed".into(), "Vitesse".into());
        t.warm_label("Speed".into());
        assert!(requests.try_recv().is_err());
        assert_eq!(t.cached_label("Speed", true), "Vitesse");
        assert_eq!(t.cached_label("Speed", false), "Speed");
        assert_eq!(t.cached_label("Untrusted", true), "Untrusted");
        assert!(requests.try_recv().is_err());
        t.warm_label("Distance".into());
        let (lang, label, old) = requests.try_recv().unwrap();
        t.cancel_mod_translation();
        t.warm_label(label.clone());
        let (_, _, new) = requests.try_recv().unwrap();
        replies
            .send((lang, label.clone(), old, Some("stale".into())))
            .unwrap();
        replies
            .send((
                AppLang::De,
                label.clone(),
                new,
                Some("wrong language".into()),
            ))
            .unwrap();
        t.poll();
        assert!(t.warming());
        assert_eq!(t.cache.len(), 1);
        for invalid in [
            None,
            Some("  ".into()),
            Some("bad\0reply".into()),
            Some("x".repeat(2049)),
        ] {
            replies.send((lang, label.clone(), new, invalid)).unwrap();
            t.poll();
            assert!(!t.warming());
            assert_eq!(t.cache.len(), 1);
            t.warm_label(label.clone());
            requests.try_recv().unwrap();
        }
        t.cache.insert(label.clone(), "manual".into());
        replies
            .send((lang, label.clone(), new, Some("online".into())))
            .unwrap();
        t.poll();
        assert_eq!(t.cached_label(&label, true), "manual");
    }

    #[test]
    fn one_background_slot_does_not_hold_foreground_dialog_open() {
        let (mut t, requests, replies) = harness(AppLang::ZhHans);
        t.warm_label("Speed".into());
        t.warm_label("Distance".into());
        assert!(!t.has_inflight());
        let (lang, label, ticket) = requests.try_recv().unwrap();
        assert_eq!(lang, AppLang::ZhHans);
        assert!(requests.try_recv().is_err());
        replies
            .send((lang, label, ticket, Some("速度".into())))
            .unwrap();
        t.poll();
        t.dirty_since = None; // No disk access during this test.
        assert_eq!(t.cached_label("Speed", true), "速度");
        t.warm_label("Speed".into());
        assert!(requests.try_recv().is_err());
        drop(requests);
        t.warm_label("New".into());
        assert!(!t.warming());
    }
}
