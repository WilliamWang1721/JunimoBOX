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
    resources: HashMap<PathBuf, Vec<String>>,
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

// The game's generic zh.json is Simplified Chinese. Traditional Chinese
// requires an explicit Traditional tag. default.json declares no language.
fn locale_rank(lang: AppLang, file: &str) -> Option<usize> {
    let normalized = file.to_ascii_lowercase().replace('_', "-");
    let tag = normalized.strip_suffix(".json")?;
    let aliases: &[&str] = match lang {
        AppLang::ZhHans => &["zh-cn", "zh-hans", "zh-hans-cn", "zh-sg", "zh"],
        AppLang::ZhHant => &["zh-tw", "zh-hant", "zh-hant-tw", "zh-hk", "zh-mo"],
        AppLang::En => &["en", "en-us", "en-gb", "en-ca", "en-au"],
        AppLang::Fr => &["fr", "fr-fr", "fr-ca"],
        AppLang::Ru => &["ru", "ru-ru"],
        AppLang::Es => &["es", "es-es", "es-mx", "es-419"],
        AppLang::Ja => &["ja", "ja-jp"],
        AppLang::Ko => &["ko", "ko-kr"],
        AppLang::De => &["de", "de-de"],
        AppLang::PtBr => &["pt-br", "pt"],
    };
    aliases.iter().position(|candidate| *candidate == tag)
}

fn locale_document(folder: &Path, lang: AppLang) -> Option<(String, Value)> {
    let mut choices: Vec<_> = fs::read_dir(folder)
        .ok()?
        .flatten()
        .take(512)
        .filter_map(|entry| {
            let file = entry.file_name().into_string().ok()?;
            Some((locale_rank(lang, &file)?, file))
        })
        .collect();
    choices.sort_unstable();
    choices.into_iter().find_map(|(_, file)| {
        let doc = read_json(&folder.join(&file))?;
        doc.as_object()?
            .iter()
            .any(|(key, value)| {
                !key.trim().is_empty() && value.as_str().is_some_and(|s| !s.trim().is_empty())
            })
            .then_some((file, doc))
    })
}

fn record_resource(catalog: &mut Catalog, owner: &Path, dir: &Path, file: &str) {
    let name = dir.file_name().unwrap_or_default().to_string_lossy();
    catalog
        .resources
        .entry(owner.to_owned())
        .or_default()
        .push(format!("{name}/i18n/{file}"));
}

// Linked packs are scanned only for badge evidence: never add their names,
// config keys, or translated strings to the automatic translation queue.
fn linked_resources(owner: &Path, pack: &Path, lang: AppLang, catalog: &mut Catalog) {
    if !directory(pack) {
        return;
    }
    let inspect = |dir: &Path, catalog: &mut Catalog| {
        let folder = dir.join("i18n");
        if !directory(&folder)
            || !read_json(&dir.join("manifest.json"))
                .and_then(|m| serde_json::from_value::<crate::mods::RawManifest>(m).ok())
                .and_then(|m| m.unique_id)
                .is_some_and(|id| !id.trim().is_empty())
        {
            return;
        }
        if let Some((file, _)) = locale_document(&folder, lang) {
            record_resource(catalog, owner, dir, &file);
        }
    };
    if pack.join("manifest.json").is_file() {
        inspect(pack, catalog);
    } else if let Ok(entries) = fs::read_dir(pack) {
        for entry in entries.flatten().take(256) {
            if directory(&entry.path()) {
                inspect(&entry.path(), catalog);
            }
        }
    }
}

fn inspect(owner: &Path, dir: &Path, lang: AppLang, catalog: &mut Catalog) {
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
        let translated = locale_document(&folder, lang).map(|(file, doc)| {
            if dir == owner || !owner.join("manifest.json").exists() {
                record_resource(catalog, owner, dir, &file);
            }
            doc
        });
        if let Some(Value::Object(source)) = read_json(&folder.join("default.json")) {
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
        inspect(&dir, &dir, lang, &mut result);
        // Match the editor's supported one-layer package wrappers.
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten().take(256) {
                let path = entry.path();
                if directory(&path) && path.join("manifest.json").is_file() {
                    inspect(&dir, &path, lang, &mut result);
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
        self.catalog.resources.clear();
    }

    pub(super) fn locale_resources(&self, owner: &Path, lang: AppLang) -> Option<&[String]> {
        if self.rescan || self.scan.is_some() || self.state?.0 != lang {
            return None;
        }
        Some(self.catalog.resources.get(owner).map_or(&[], Vec::as_slice))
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
            let linked: Vec<_> = self
                .mods
                .iter()
                .flat_map(|m| {
                    m.attached_translations
                        .iter()
                        .filter(|tr| tr.verified_target)
                        .filter_map(|tr| {
                            Some((m.path.clone(), m.path.parent()?.join(&tr.dir_name)))
                        })
                })
                .collect();
            let (tx, rx) = mpsc::sync_channel(1);
            warm.scan = Some(rx);
            std::thread::spawn(move || {
                let mut catalog = scan(dirs, lang);
                for (owner, pack) in linked {
                    linked_resources(&owner, &pack, lang, &mut catalog);
                }
                let _ = tx.send(catalog);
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
    fn local_resources_require_a_real_language_file_and_invalidate_without_network() {
        let tmp =
            crate::util::TempPathGuard::new(crate::util::unique_temp_path("resource_lang", ""));
        let owner = tmp.path();
        let i18n = owner.join("i18n");
        fs::create_dir_all(&i18n).unwrap();
        fs::write(
            owner.join("manifest.json"),
            r#"{"Name":"Engine","UniqueID":"core.demo"}"#,
        )
        .unwrap();
        fs::write(
            i18n.join("default.json"),
            r#"{"config.name":"English text"}"#,
        )
        .unwrap();
        fs::write(i18n.join("zh.json"), r#"{"config.name":"简体"}"#).unwrap();
        let check = |lang| scan(vec![owner.to_owned()], lang);
        assert!(check(AppLang::En).resources.is_empty());
        assert!(check(AppLang::ZhHant).resources.is_empty());
        assert!(check(AppLang::ZhHans).resources.contains_key(owner));
        for raw in ["{}", "not-json", r#"{"hello":42}"#, r#"{"hello":"   "}"#] {
            fs::write(i18n.join("en.json"), raw).unwrap();
            assert!(check(AppLang::En).resources.is_empty());
        }
        for (tag, lang) in [
            ("zh_TW", AppLang::ZhHant),
            ("EN-us", AppLang::En),
            ("fr", AppLang::Fr),
            ("ru", AppLang::Ru),
            ("es", AppLang::Es),
            ("ja-JP", AppLang::Ja),
            ("ko", AppLang::Ko),
            ("de", AppLang::De),
            ("pt_BR", AppLang::PtBr),
        ] {
            let file = format!("{tag}.json");
            fs::write(i18n.join(&file), r#"{"config.name":"Example"}"#).unwrap();
            let mut warm = Warmup::default();
            warm.state = Some((lang, false, false));
            warm.replace(check(lang), false, false);
            assert!(warm.locale_resources(owner, lang).unwrap()[0].ends_with(&file));
            assert!(warm.pending.is_empty());
            assert!(warm.locale_resources(owner, AppLang::ZhHans).is_none());
            warm.invalidate();
            assert!(warm.locale_resources(owner, lang).is_none());
        }
    }

    #[test]
    fn matched_names_are_not_language_proof_and_linked_text_is_never_queued() {
        let tmp =
            crate::util::TempPathGuard::new(crate::util::unique_temp_path("linked_locale", ""));
        let parent = tmp.path().join("Lantern");
        let pack = tmp.path().join("Lantern Translation");
        fs::create_dir_all(&parent).unwrap();
        fs::create_dir_all(pack.join("i18n")).unwrap();
        fs::write(
            parent.join("manifest.json"),
            r#"{"Name":"Lantern","UniqueID":"test.lantern"}"#,
        )
        .unwrap();
        fs::write(pack.join("i18n/zh-CN.json"), r#"{"config.label":"名称"}"#).unwrap();
        for (target, ok) in [
            ("unknown.id", false),
            ("Pathoschild.ContentPatcher", false),
            ("TEST.LANTERN", true),
        ] {
            fs::write(
                pack.join("manifest.json"),
                json!({
                    "UniqueID":"fan.resources","Name":"Lantern Translation",
                    "Dependencies":[{"UniqueID":target}]
                })
                .to_string(),
            )
            .unwrap();
            let mods = crate::mods::scan_mods(tmp.path());
            let owner = mods.iter().find(|m| m.dir_name == "Lantern").unwrap();
            assert_eq!(owner.translations, ["Lantern Translation"]);
            assert_eq!(owner.attached_translations[0].verified_target, ok);
            let mut catalog = Catalog::default();
            if owner.attached_translations[0].verified_target {
                linked_resources(&parent, &pack, AppLang::En, &mut catalog);
                assert!(catalog.resources.is_empty());
                linked_resources(&parent, &pack, AppLang::ZhHans, &mut catalog);
            }
            assert_eq!(catalog.resources.contains_key(&parent), ok);
            assert!(catalog.labels.is_empty() && catalog.names.is_empty());
        }
    }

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
