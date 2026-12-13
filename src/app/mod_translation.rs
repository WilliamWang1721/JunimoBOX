//! Library-driven Mod label translation. No config values, paths, IDs, or
//! free-form runtime text are inputs to the network provider.
use super::{
    mod_setting_controls::collect_config_labels, AppLang, GmcmModSchema, JunimoApp,
    TranslateManager,
};
use crate::util::is_symlink_or_reparse_point;
use serde_json::Value;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    io::Read,
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
};

const MAX_LABELS: usize = 16_384;
const MAX_BYTES: u64 = 512 * 1024;
type Pack = Arc<HashMap<String, String>>;

#[derive(Default)]
struct Catalog {
    labels: HashSet<String>,
    names: HashSet<String>,
    packages: HashMap<String, Pack>,
}

fn directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !is_symlink_or_reparse_point(&m))
}

fn read_json(path: &Path) -> Option<Value> {
    let m = fs::symlink_metadata(path).ok()?;
    if !m.is_file() || is_symlink_or_reparse_point(&m) || m.len() > MAX_BYTES {
        return None;
    }
    let mut raw = String::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_BYTES + 1)
        .read_to_string(&mut raw)
        .ok()?;
    if raw.len() as u64 > MAX_BYTES {
        return None;
    }
    let raw = raw.trim_start_matches('\u{feff}');
    // A recursively nested JSON5 document must not exhaust the scanner stack.
    // Be conservative about brackets inside string literals for the fallback.
    serde_json::from_str(raw).ok().or_else(|| {
        let mut depth = 0_usize;
        for b in raw.bytes() {
            match b {
                b'{' | b'[' => {
                    depth += 1;
                    if depth > 48 {
                        return None;
                    }
                }
                b'}' | b']' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
        json5::from_str(raw).ok()
    })
}

// Only declared, short, static package text, never a directory fallback.
fn display_text(s: &str) -> bool {
    (2..=180).contains(&s.len())
        && s.chars().any(char::is_alphabetic)
        && s.chars()
            .all(|c| c.is_alphabetic() || " -'(),.!?".contains(c))
        && s.split_whitespace().all(|word| word.len() <= 48)
}

// Config objects can be user dictionaries. A plausible-looking CamelCase
// string is not enough to treat a dictionary key or a runtime value as public.
fn setting_words(text: &str) -> bool {
    const WORDS: &str = "a add adjust advanced all allow always amount animal animals animation animations area arrow auto automate automatic automatically axis background bar base basic block bonus border box building buildings button buttons camera can change chest chests click collect collection color colour combat configuration controls cost count craft crafting crop crops cursor custom day days debug default delay disable disabled display distance duration each effect effects enable enabled energy every extra farm farmer farming fast field fish fishing font force for fruit full game grid grow growth harvest harvesting height hide high hotkey hud icon icons id in index info information input interval inventory item items key keys level limit list location lock low machine machines map max maximum menu min minimum mode mod move movement multiplier name never no normal number of off on only open option options overlay panel pause player position price quality quick radius random range rate reset right scale screen season seed seeds setting settings show size sound speed stamina start status style support text the time timer to toggle tool toolbar tools top tractor tree trees type ui update use value version visible volume walk walking water watering weather when width window world yes zoom";
    static VOCAB: std::sync::OnceLock<HashSet<&str>> = std::sync::OnceLock::new();
    let vocab = VOCAB.get_or_init(|| WORDS.split_ascii_whitespace().collect());
    display_text(text)
        && text
            .split_whitespace()
            .all(|word| vocab.contains(word.to_ascii_lowercase().as_str()))
}

fn inspect(dir: &Path, lang: AppLang, catalog: &mut Catalog) {
    let Some(manifest) = read_json(&dir.join("manifest.json")) else {
        return;
    };
    let Ok(meta) = serde_json::from_value::<crate::mods::RawManifest>(manifest) else {
        return;
    };
    let Some(id) = meta
        .unique_id
        .filter(|id| !id.trim().is_empty())
        .map(|id| id.to_ascii_lowercase())
    else {
        return;
    };
    let mut labels = Vec::new();
    if let Some(name) = meta.name.filter(|s| display_text(s.trim())) {
        if catalog.names.len() < MAX_LABELS {
            catalog.names.insert(name.trim().to_owned());
        }
    }
    if let Some(config) = read_json(&dir.join("config.json")) {
        let mut keys = Vec::new();
        collect_config_labels(&config, &mut keys, 0);
        labels.extend(keys.into_iter().filter(|key| setting_words(key)));
    }
    let mut local = HashMap::new();
    let folder = dir.join("i18n");
    if directory(&folder) {
        if let Some(Value::Object(source)) = read_json(&folder.join("default.json")) {
            let code = lang.code();
            let short = if lang == AppLang::ZhHant {
                code
            } else {
                code.split('-').next().unwrap_or(code)
            };
            let translated = [code.to_string(), code.to_lowercase(), short.to_string()]
                .into_iter()
                .find_map(|tag| read_json(&folder.join(format!("{tag}.json"))));
            for (key, value) in source {
                let Some(text) = value
                    .as_str()
                    .map(str::trim)
                    .filter(|s| !s.is_empty() && s.len() <= 2048)
                else {
                    continue;
                };
                let key_tokens: Vec<_> = key.split(['.', '-', '_']).collect();
                if !key_tokens.iter().any(|s| {
                    matches!(
                        s.to_ascii_lowercase().as_str(),
                        "config" | "gmcm" | "settings" | "option" | "options"
                    )
                }) {
                    continue;
                }
                if let Some(t) = translated
                    .as_ref()
                    .and_then(|v| v.get(&key))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| {
                        !s.is_empty() && s.len() <= 2048 && !s.chars().any(char::is_control)
                    })
                {
                    local.insert(text.to_owned(), t.to_owned());
                } else if display_text(text) {
                    labels.push(text.to_owned());
                }
            }
        }
    }
    for label in labels {
        if catalog.labels.len() >= MAX_LABELS {
            break;
        }
        if !local.contains_key(label.trim()) {
            catalog.labels.insert(label.trim().to_owned());
        }
    }
    catalog.packages.insert(id, Arc::new(local));
}

fn scan(dirs: Vec<PathBuf>, lang: AppLang) -> Catalog {
    let mut result = Catalog::default();
    for dir in dirs {
        if !directory(&dir) {
            continue;
        }
        inspect(&dir, lang, &mut result);
        // Match the editor's supported one-layer package wrappers.
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten().take(256) {
                let path = entry.path();
                if directory(&path) && path.join("manifest.json").is_file() {
                    inspect(&path, lang, &mut result);
                }
            }
        }
    }
    result
}

#[derive(Default)]
pub(super) struct Warmup {
    state: Option<(AppLang, bool, bool)>,
    scan: Option<mpsc::Receiver<Catalog>>,
    rescan: bool,
    catalog: Catalog,
    pending: VecDeque<String>,
    live: HashSet<String>,
}

impl Warmup {
    pub(super) fn invalidate(&mut self) {
        self.rescan = true;
    }
    pub(super) fn package(&self, id: &str) -> Option<Pack> {
        self.catalog.packages.get(&id.to_ascii_lowercase()).cloned()
    }
    fn replace(&mut self, catalog: Catalog, names: bool, enabled: bool) {
        self.pending.clear();
        self.live.clear();
        if names {
            self.pending.extend(catalog.names.iter().cloned());
        }
        if enabled {
            self.pending.extend(
                catalog
                    .labels
                    .iter()
                    .filter(|l| !names || !catalog.names.contains(*l))
                    .cloned(),
            );
        }
        self.catalog = catalog;
    }
    pub(super) fn live_schema(&mut self, mods: &[GmcmModSchema]) {
        // The Companion is a local capability-checked gateway, not a source of
        // arbitrary trusted text. Only accept known public words for installed
        // IDs. Do not inspect value, fallback choices, field ID or save data.
        if !matches!(self.state, Some((_, _, true))) || self.rescan || self.scan.is_some() {
            return;
        }
        for m in mods {
            let Some(pack) = self.package(&m.mod_id) else {
                continue;
            };
            for option in &m.options {
                let texts = [&option.name, &option.tooltip]
                    .into_iter()
                    .chain(option.choice_labels.iter().flat_map(|map| map.values()));
                for text in texts {
                    if self.live.len() + self.catalog.labels.len() >= MAX_LABELS {
                        return;
                    }
                    let text = text.trim();
                    if !self.catalog.labels.contains(text)
                        && !self.live.contains(text)
                        && !pack.contains_key(text)
                        && setting_words(text)
                    {
                        self.live.insert(text.to_owned());
                        self.pending.push_back(text.to_owned());
                    }
                }
            }
        }
    }
    fn drain(&mut self, translator: &mut TranslateManager) {
        for _ in 0..128 {
            if translator.warming() {
                break;
            }
            let Some(label) = self.pending.pop_front() else {
                break;
            };
            translator.warm_label(label);
        }
    }
}

impl JunimoApp {
    pub(super) fn poll_mod_translations(&mut self) {
        let lang = self.translator.target_lang;
        let names = self.config.auto_translate_zh;
        let enabled = self.config.auto_translate_mod_labels;
        let warm = &mut self.mod_translations;
        if warm.state != Some((lang, names, enabled)) {
            warm.state = Some((lang, names, enabled));
            warm.rescan = true;
            warm.replace(Catalog::default(), false, false);
            self.translator.cancel_mod_translation();
        }
        if let Some(rx) = &warm.scan {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => return,
                Ok(catalog) if !warm.rescan => warm.replace(catalog, names, enabled),
                _ => {}
            }
            warm.scan = None;
        }
        if warm.rescan {
            warm.rescan = false;
            self.translator.cancel_mod_translation();
            let dirs = self.mods.iter().map(|m| m.path.clone()).collect::<Vec<_>>();
            let (tx, rx) = mpsc::sync_channel(1);
            warm.scan = Some(rx);
            std::thread::spawn(move || {
                let _ = tx.send(scan(dirs, lang));
            });
        } else if enabled || names {
            warm.drain(&mut self.translator);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn startup_install_schema_and_locale_are_incremental_without_opening_editor() {
        let dir = std::env::temp_dir().join(format!(
            "jbox-labels-{}-{}",
            std::process::id(),
            crate::util::next_unique_seq()
        ));
        fs::create_dir_all(dir.join("i18n")).unwrap();
        let collect = |lang| scan(vec![dir.clone()], lang);
        assert!(collect(AppLang::ZhHans).labels.is_empty());
        fs::write(
            dir.join("manifest.json"),
            r#"{"Name":"Tractor Mod","UniqueID":"example.Mod"}"#,
        )
        .unwrap();
        fs::write(dir.join("config.json"),r#"{"TractorSpeed":1,"ApiKey":"secret","PlayerNames":{"JohnDoe":"hidden"},"Item":["private"]}"#).unwrap();
        fs::write(dir.join("i18n/default.json"),r#"{"config.speed.name":"Tractor Speed","config.foo.name":"Polyphonic control","message":"Other content"}"#).unwrap();
        fs::write(
            dir.join("i18n/zh.json"),
            r#"{"config.speed.name":"拖拉机速度"}"#,
        )
        .unwrap();
        let initial = collect(AppLang::ZhHans);
        assert_eq!(
            initial.labels,
            HashSet::from(["Polyphonic control".into(), "Item".into()])
        );
        assert_eq!(
            initial.packages["example.mod"]["Tractor Speed"],
            "拖拉机速度"
        );
        fs::write(dir.join("config.json"), r#"{"Item":[],"TractorSpeed":9}"#).unwrap();
        assert_eq!(initial.labels, collect(AppLang::ZhHans).labels);
        assert!(collect(AppLang::Fr).labels.contains("Tractor Speed"));
        fs::write(
            dir.join("config.json"),
            r#"{"Item":[],"TractorSpeed":9,"HarvestRadius":2}"#,
        )
        .unwrap();
        let next = collect(AppLang::ZhHans);
        assert_eq!(
            next.labels.difference(&initial.labels).collect::<Vec<_>>(),
            vec!["Harvest Radius"]
        );
        let mut w = Warmup::default();
        w.replace(initial, true, false);
        assert_eq!(w.pending, ["Tractor Mod"]);
        w.replace(next, false, false);
        assert!(w.pending.is_empty());
        assert!(w.package("Example.Mod").is_some());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn runtime_requires_installed_id_and_only_new_public_labels() {
        let mut w = Warmup::default();
        let mut m: GmcmModSchema = serde_json::from_value(json!({
            "modId":"M","name":"Player Name",
            "options":[{"fieldId":"private","kind":"int","name":"Movement Speed",
                "value":3,"tooltip":"John Doe","allowedValues":["Unknown"],
                "choiceLabels":{"private":"High"}}]
        }))
        .unwrap();
        w.state = Some((AppLang::ZhHans, false, true));
        w.live_schema(&[m.clone()]);
        assert!(w.pending.is_empty());
        w.catalog.packages.insert("m".into(), Arc::default());
        w.live_schema(&[m.clone()]);
        assert_eq!(w.pending, ["Movement Speed", "High"]);
        w.pending.clear();
        m.options[0].value = Some(json!(9));
        w.live_schema(&[m.clone()]);
        assert!(w.pending.is_empty());
        m.options[0].name = "Collection Range".into();
        w.live_schema(&[m]);
        assert_eq!(w.pending, ["Collection Range"]);
    }
}
