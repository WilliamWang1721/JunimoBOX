use crate::mods::{is_smapi_builtin_mod, ModEntry};
use crate::{
    gmcm::GmcmModSchema,
    hotkey_mapping::{cap_button, config_binding, unlink},
};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeybindOwnerKind {
    System,
    Vanilla,
    Mod,
}

#[derive(Debug, Clone)]
pub struct KeybindEntry {
    pub dir: String,
    source: Source,
    pub key: String,
    pub owner: String,
    pub action: String,
    pub kind: KeybindOwnerKind,
}

/// Normalizes SMAPI SButton / shortcut strings into visual keyboard cap labels (e.g. "F7", "K", "SPACE").
pub fn normalize_key_cap(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in raw.split([',', '+', ' ']) {
        let p = part.trim();
        if p.is_empty() || p.eq_ignore_ascii_case("none") {
            continue;
        }
        let up = p.to_uppercase();
        let mapped = match up.as_str() {
            "LEFTWINDOWS" | "RIGHTWINDOWS" => {
                if cfg!(target_os = "macos") {
                    "CMD".to_owned()
                } else {
                    "WIN".to_owned()
                }
            }
            "LEFTSHIFT" | "RIGHTSHIFT" | "SHIFT" => "SHIFT".to_string(),
            "LEFTCONTROL" | "RIGHTCONTROL" | "CTRL" | "CONTROL" => "CTRL".to_string(),
            "LEFTALT" | "RIGHTALT" | "ALT" => "ALT".to_string(),
            "ESCAPE" | "ESC" => "ESC".to_string(),
            "RETURN" | "ENTER" => "ENTER".to_string(),
            "OEMTILDE" | "GRAVE" => "`".to_string(),
            "D0" => "0".to_string(),
            "D1" => "1".to_string(),
            "D2" => "2".to_string(),
            "D3" => "3".to_string(),
            "D4" => "4".to_string(),
            "D5" => "5".to_string(),
            "D6" => "6".to_string(),
            "D7" => "7".to_string(),
            "D8" => "8".to_string(),
            "D9" => "9".to_string(),
            other => other.to_string(),
        };
        if !out.contains(&mapped) {
            out.push(mapped);
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
    Fixed,
    File {
        pointer: String,
        path: PathBuf,
        digest: Vec<u8>,
        editable: bool,
    },
    Live {
        mid: String,
        field: String,
        list: Option<bool>,
        editable: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub row: usize,
    pub alt: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlap {
    None,
    Component,
    Exact,
}

#[derive(Default)]
pub struct Heatmap {
    scanned: bool,
    received_live: Option<Instant>,
    live_photo_hotkey: String,
    disk: Vec<KeybindEntry>,
    pub rows: Vec<KeybindEntry>,
    pub caps: HashMap<String, Vec<Slot>>,
    // Only infer support for a final None when the same installed field
    // previously supplied it; never infer from a value merely looking like F7.
    accepts_none: HashSet<(PathBuf, String)>,
    pending: Option<(Source, String, Instant)>,
    pub search: String,
}

impl KeybindEntry {
    pub fn editable(&self) -> bool {
        matches!(
            self.source,
            Source::File { editable: true, .. } | Source::Live { editable: true, .. }
        )
    }
    pub fn live(&self) -> bool {
        matches!(self.source, Source::Live { .. })
    }
    pub fn chord(&self, alt: usize) -> &str {
        self.key.split(',').nth(alt).unwrap_or("").trim()
    }
    fn identity(&self) -> Option<(PathBuf, String)> {
        match &self.source {
            Source::File { path, pointer, .. } => Some((path.clone(), pointer.clone())),
            _ => None,
        }
    }
}

fn chord_id(chord: &str) -> Vec<String> {
    let mut parts = chord
        .split('+')
        .map(|s| s.trim().to_ascii_uppercase())
        .collect::<Vec<_>>();
    parts.sort_unstable();
    parts
}

fn file_content(path: &Path) -> Option<(String, Vec<u8>)> {
    let dir = fs::symlink_metadata(path.parent()?).ok()?;
    let file = fs::symlink_metadata(path).ok()?;
    if !dir.is_dir()
        || !file.is_file()
        || file.len() > 1024 * 1024
        || crate::util::is_symlink_or_reparse_point(&dir)
        || crate::util::is_symlink_or_reparse_point(&file)
    {
        return None;
    }
    let raw = fs::read_to_string(path).ok()?;
    let digest = ring::digest::digest(&ring::digest::SHA256, raw.as_bytes())
        .as_ref()
        .to_vec();
    Some((raw, digest))
}

fn visit(
    value: &Value,
    field: &str,
    pointer: &str,
    out: &mut impl FnMut(&str, &str, &str),
    depth: usize,
) {
    if depth > 32 {
        return;
    }
    match value {
        Value::String(raw) if config_binding(field, raw) => out(field, pointer, raw),
        Value::Array(list) => {
            for (n, v) in list.iter().enumerate() {
                visit(
                    v,
                    &format!("{field}[{n}]"),
                    &format!("{pointer}/{n}"),
                    out,
                    depth + 1,
                );
            }
        }
        Value::Object(obj) => {
            for (name, v) in obj {
                let segment = name.replace('~', "~0").replace('/', "~1");
                let label = if field.is_empty() {
                    name.clone()
                } else {
                    format!("{field}.{name}")
                };
                visit(v, &label, &format!("{pointer}/{segment}"), out, depth + 1);
            }
        }
        _ => {}
    }
}

fn fixed() -> Vec<KeybindEntry> {
    let mut rows = vec![];
    let mut push = |key: &str, owner: &str, action: &str, kind| {
        rows.push(KeybindEntry {
            key: key.into(),
            owner: owner.into(),
            action: action.into(),
            dir: String::new(),
            kind,
            source: Source::Fixed,
        })
    };
    // 1. JunimoBox System Shortcuts
    for (k, act) in [
        ("F7", "切换游戏内实时浮屏 HUD"),
        ("LeftControl + I", "Cmd/Ctrl+I 添加 Mod"),
        ("LeftControl + R", "Cmd/Ctrl+R 刷新与查更新"),
        ("LeftControl + B", "Cmd/Ctrl+B 立即备份存档"),
        ("LeftControl + Enter", "Cmd/Ctrl+Enter 启动游戏"),
    ] {
        let k = if cfg!(target_os = "macos") {
            k.replace("LeftControl", "LeftWindows")
        } else {
            k.to_string()
        };
        push(&k, "JunimoBox 系统", act, KeybindOwnerKind::System);
    }

    // 2. Stardew Valley Vanilla Controls
    for (k, act) in [
        ("W", "向上移动"),
        ("A", "向左移动"),
        ("S", "向下移动"),
        ("D", "向右移动"),
        ("E", "打开背包 / 菜单"),
        ("Escape", "关闭菜单"),
        ("M", "打开地图"),
        ("F", "打开任务日志"),
        ("C", "使用工具"),
        ("X", "互动 / 确认"),
        ("LeftShift", "切换奔跑/步行"),
        ("TAB", "切换背包栏"),
    ] {
        push(k, "星露谷原版", act, KeybindOwnerKind::Vanilla);
    }

    rows
}

pub enum Commit {
    Saved,
    Live(String, String, String),
}

impl Heatmap {
    pub fn clear(&mut self) {
        self.scanned = false;
        self.received_live = None;
        self.rows.clear();
        self.caps.clear();
        self.disk.clear();
    }

    pub fn set_live_photo_hotkey(&mut self, hotkey: &str) {
        let next = if hotkey.trim().is_empty() { "F8" } else { hotkey.trim() };
        if self.live_photo_hotkey.eq_ignore_ascii_case(next) {
            return;
        }
        self.live_photo_hotkey = next.to_string();
        if self.scanned {
            if let Some(row) = self.rows.iter_mut().find(|r| {
                r.kind == KeybindOwnerKind::System && r.action.starts_with("Live Photo")
            }) {
                row.key = self.live_photo_hotkey.clone();
            } else {
                self.rows.insert(
                    0,
                    KeybindEntry {
                        key: self.live_photo_hotkey.clone(),
                        owner: "JunimoBOX 系统".into(),
                        action: "Live Photo 实况截图（单击倒计时 / 双击直录）".into(),
                        dir: String::new(),
                        kind: KeybindOwnerKind::System,
                        source: Source::Fixed,
                    },
                );
            }
            self.caps.clear();
            for (row, e) in self.rows.iter().enumerate() {
                for (alt, chord) in e.key.split(',').enumerate() {
                    for cap in normalize_key_cap(chord) {
                        self.caps.entry(cap).or_default().push(Slot { row, alt });
                    }
                }
            }
        }
    }

    /// Important: gmcm_mods may contain optimistic edits from the details panel.
    /// Build from disk, then request a new getter snapshot instead of copying drafts.
    pub fn ensure(&mut self, mods: &[ModEntry]) -> bool {
        if self.scanned {
            return false;
        }
        self.scanned = true;
        for m in mods
            .iter()
            .filter(|m| m.enabled && !is_smapi_builtin_mod(m))
        {
            let path = m.path.join("config.json");
            let Some((raw, digest)) = file_content(&path) else {
                continue;
            };
            let json = raw.trim_start_matches('\u{feff}');
            let strict = serde_json::from_str::<Value>(json).ok();
            // Nonstandard syntax needs its own editor: don't silently strip comments.
            let editable = strict.is_some() && !raw.starts_with('\u{feff}');
            let Some(value) = strict.or_else(|| json5::from_str(json).ok()) else {
                continue;
            };
            visit(
                &value,
                "",
                "",
                &mut |field, ptr, binding| {
                    let item = KeybindEntry {
                        dir: m.dir_name.clone(),
                        owner: m.name.clone(),
                        action: field.into(),
                        kind: KeybindOwnerKind::Mod,
                        key: binding.into(),
                        source: Source::File {
                            path: path.clone(),
                            digest: digest.clone(),
                            pointer: ptr.into(),
                            editable,
                        },
                    };
                    if binding == "None" {
                        self.accepts_none.insert(item.identity().unwrap());
                    }
                    self.disk.push(item);
                },
                0,
            );
        }
        self.reindex(mods, &[], false);
        true
    }

    // Refresh from actual getters, not optimistic editor drafts. A live schema
    // with keybinds is authoritative for its Mod: never show duplicate disk rows.
    pub fn refresh_live(&mut self, mods: &[ModEntry], live: &[GmcmModSchema], loaded: bool) {
        if !self.scanned {
            return;
        }
        self.received_live = Some(Instant::now());
        self.reindex(mods, live, loaded);
    }

    pub fn fresh_live(&self) -> bool {
        self.received_live
            .is_some_and(|time| time.elapsed() < Duration::from_secs(9))
    }

    fn reindex(&mut self, mods: &[ModEntry], live: &[GmcmModSchema], loaded: bool) {
        self.rows = fixed();
        let lp_key = if self.live_photo_hotkey.trim().is_empty() {
            "F8"
        } else {
            self.live_photo_hotkey.as_str()
        };
        self.rows.insert(
            0,
            KeybindEntry {
                key: lp_key.to_string(),
                owner: "JunimoBOX 系统".into(),
                action: "Live Photo 实况截图（单击倒计时 / 双击直录）".into(),
                dir: String::new(),
                kind: KeybindOwnerKind::System,
                source: Source::Fixed,
            },
        );
        let mut shadow = HashSet::new();
        let mut owners: HashMap<String, Option<&ModEntry>> = HashMap::new();
        for m in mods
            .iter()
            .filter(|m| m.enabled && !is_smapi_builtin_mod(m))
        {
            for uid in &m.unique_ids {
                owners
                    .entry(uid.to_ascii_lowercase())
                    .and_modify(|owner| *owner = None)
                    .or_insert(Some(m));
            }
        }
        for schema in live.iter().filter(|s| !s.mod_id.is_empty()) {
            let Some(Some(m)) = owners.get(&schema.mod_id.to_ascii_lowercase()) else {
                continue;
            };
            let unique = live
                .iter()
                .filter(|s| s.mod_id.eq_ignore_ascii_case(&schema.mod_id))
                .count()
                == 1;
            for option in schema.options.iter().filter(|o| o.kind == "keybind") {
                shadow.insert(m.dir_name.as_str());
                let Some(raw) = option.value.as_ref().and_then(Value::as_str) else {
                    continue;
                };
                if !config_binding("Hotkey", raw) {
                    continue;
                }
                let editable = unique
                    && !option.field_id.is_empty()
                    && (!schema.title_screen_only || !loaded)
                    && schema
                        .options
                        .iter()
                        .filter(|o| o.field_id == option.field_id)
                        .count()
                        == 1;
                self.rows.push(KeybindEntry {
                    dir: m.dir_name.clone(),
                    owner: m.name.clone(),
                    action: if schema
                        .options
                        .iter()
                        .filter(|o| o.kind == "keybind" && o.name == option.name)
                        .take(2)
                        .count()
                        > 1
                        || option.name.is_empty()
                    {
                        format!("{} [{}]", option.name, option.field_id)
                    } else {
                        option.name.clone()
                    },
                    kind: KeybindOwnerKind::Mod,
                    key: raw.to_owned(),
                    source: Source::Live {
                        mid: schema.mod_id.clone(),
                        field: option.field_id.clone(),
                        list: option.keybind_list,
                        editable,
                    },
                });
            }
        }
        self.rows.extend(
            self.disk
                .iter()
                .filter(|r| !shadow.contains(r.dir.as_str()))
                .cloned(),
        );
        self.caps.clear();
        for (row, e) in self.rows.iter().enumerate() {
            for (alt, chord) in e.key.split(',').enumerate() {
                for cap in normalize_key_cap(chord) {
                    self.caps.entry(cap).or_default().push(Slot { row, alt });
                }
            }
            if self
                .pending
                .as_ref()
                .is_some_and(|(src, value, _)| src == &e.source && value == &e.key)
            {
                self.pending = None;
            }
        }
    }

    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    pub fn timed_out(&mut self) -> bool {
        if self
            .pending
            .as_ref()
            .is_some_and(|(_, _, at)| at.elapsed() >= Duration::from_secs(10))
        {
            self.pending = None;
            return true;
        }
        false
    }
    pub fn overlap(&self, cap: &str) -> Overlap {
        let Some(slots) = self.caps.get(cap) else {
            return Overlap::None;
        };
        if slots.len() < 2 {
            return Overlap::None;
        }
        let mut seen = HashSet::new();
        if slots
            .iter()
            .any(|s| !seen.insert(chord_id(self.rows[s.row].chord(s.alt))))
        {
            Overlap::Exact
        } else {
            Overlap::Component
        }
    }
    pub fn change(&self, slot: Slot, cap: &str, remove: bool) -> Option<String> {
        let row = self.rows.get(slot.row)?;
        if !row.editable() {
            return None;
        }
        let mut values = row.key.split(',').map(str::trim).collect::<Vec<_>>();
        let old = *values.get(slot.alt)?;
        if remove {
            unlink(old, cap)?;
            if values.len() == 1 {
                if !matches!(
                    row.source,
                    Source::Live {
                        list: Some(false),
                        ..
                    }
                ) && !row
                    .identity()
                    .is_some_and(|id| self.accepts_none.contains(&id))
                {
                    return None;
                }
                return Some("None".into());
            }
            values.remove(slot.alt);
        } else {
            let button = cap_button(cap)?;
            if values.iter().any(|v| v.eq_ignore_ascii_case(button)) {
                return None;
            }
            // Replace precisely the chosen alternative. Other shortcuts remain intact.
            values[slot.alt] = button;
        }
        Some(values.join(", "))
    }

    pub fn commit(
        &mut self,
        slot: Slot,
        cap: &str,
        remove: bool,
        mods: &[ModEntry],
        root: &Path,
        in_game: bool,
    ) -> Option<Commit> {
        if self.pending() {
            return None;
        }
        let replacement = self.change(slot, cap, remove)?;
        let row = self.rows.get(slot.row)?;
        let mut owners = mods
            .iter()
            .filter(|m| m.enabled && m.dir_name == row.dir && !is_smapi_builtin_mod(m));
        let owner = owners.next()?;
        if owners.next().is_some()
            || owner.path != root.join(&owner.dir_name)
            || owner.path.parent() != Some(root)
        {
            return None;
        }
        match &row.source {
            Source::Fixed => None,
            Source::Live { mid, field, .. } => {
                if !self.fresh_live() {
                    return None;
                }
                if !owner
                    .unique_ids
                    .iter()
                    .any(|id| id.eq_ignore_ascii_case(mid))
                {
                    return None;
                }
                self.pending = Some((row.source.clone(), replacement.clone(), Instant::now()));
                Some(Commit::Live(mid.clone(), field.clone(), replacement))
            }
            Source::File {
                pointer,
                path,
                digest,
                ..
            } => {
                if in_game || *path != owner.path.join("config.json") {
                    return None;
                }
                let (raw, actual) = file_content(path)?;
                if &actual != digest || fs::metadata(path).ok()?.permissions().readonly() {
                    return None;
                }
                let mut config: Value = serde_json::from_str(&raw).ok()?;
                let node = config.pointer_mut(pointer)?;
                if node.as_str() != Some(row.key.as_str())
                    || !config_binding(&row.action, &replacement)
                {
                    return None;
                }
                *node = Value::String(replacement);
                crate::editor::save_mod_config_json(path, &config).ok()?;
                self.clear();
                Some(Commit::Saved)
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_mod_config_keybinds_and_detects_hotspots() {
        let base = std::env::temp_dir().join(format!("junimobox_kb_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let mod_dir = base.join("CJBCheats");
        fs::create_dir_all(&mod_dir).unwrap();
        fs::write(
            mod_dir.join("config.json"),
            r#"{"OpenMenuKey": "P", "FreezeTimeKey": "F7"}"#,
        )
        .unwrap();

        let entry = ModEntry {
            dir_name: "CJBCheats".into(),
            path: mod_dir,
            enabled: true,
            name: "CJB Cheats".into(),
            author: String::new(),
            version: "1.0".into(),
            description: String::new(),
            unique_ids: vec!["CJB.Cheats".into()],
            required_deps: vec![],
            missing_deps: vec![],
            nexus_id: None,
            cover_nexus_id: None,
            category: crate::mods::ModCategory::Utility,
            translations: vec![],
            attached_translations: vec![],
            is_unmatched_translation: false,
            search_haystack: String::new(),
            has_config_json: false,
            has_previewable_skins: false,
            modified_unix: 0,
        };
        let mut heatmap = Heatmap::default();
        heatmap.ensure(&[entry]);
        let map = heatmap.caps;
        assert!(map.get("P").map(|v| v.len()).unwrap_or(0) >= 1);
        // F7 has both JunimoBox HUD and CJBCheats -> conflict hotspot (len >= 2)!
        assert!(map.get("F7").map(|v| v.len()).unwrap_or(0) >= 2);

        let _ = fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod heatmap_tests {
    use super::*;
    use serde_json::json;

    fn library(raw: &str) -> (crate::util::TempPathGuard, Vec<ModEntry>) {
        let guard =
            crate::util::TempPathGuard::new(crate::util::unique_temp_path("jbox-heatmap", ""));
        let dir = guard.path().join("One");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("config.json"), raw).unwrap();
        fs::write(
            dir.join("manifest.json"),
            r#"{"Name":"Duplicate","UniqueID":"example.One","Version":"1.0"}"#,
        )
        .unwrap();
        let list = crate::mods::scan_library_mods(guard.path(), &["One".into()]);
        (guard, list)
    }

    #[test]
    fn real_conflict_not_just_a_component_and_navigation_writes_nothing() {
        let raw = r#"{"OpenKey":"LeftControl + F7, P","ApiKey":"F7","EmptyHotkey":"None"}"#;
        let (root, mods) = library(raw);
        let mut map = Heatmap::default();
        map.ensure(&mods);
        assert_eq!(map.overlap("F7"), Overlap::Component);
        assert_eq!(map.caps["F7"].len(), 2);
        let slot = map.caps["P"][0];
        assert_eq!(
            map.change(slot, "F7", false).as_deref(),
            Some("LeftControl + F7, F7")
        );
        assert_eq!(
            map.change(slot, "P", true).as_deref(),
            Some("LeftControl + F7")
        );
        assert_eq!(
            fs::read_to_string(root.path().join("One/config.json")).unwrap(),
            raw
        );
        assert!(matches!(
            map.commit(slot, "F7", false, &mods, root.path(), false),
            Some(Commit::Saved)
        ));
        map.ensure(&mods);
        assert_eq!(map.overlap("F7"), Overlap::Exact);
        assert!(!map.caps.contains_key("P"));
        assert!(map
            .commit(map.caps["F7"][1], "F7", true, &mods, root.path(), false)
            .is_some());
        let parsed: Value =
            serde_json::from_slice(&fs::read(root.path().join("One/config.json")).unwrap())
                .unwrap();
        assert_eq!(
            parsed,
            json!({"OpenKey":"F7","ApiKey":"F7","EmptyHotkey":"None"})
        );
    }

    #[test]
    fn nested_slot_integrity_stale_disabled_running_and_unlink_guards() {
        let (root, mut mods) = library(r#"{"A/B~":{"Hotkeys":["None","P"]},"OpenKey":"K"}"#);
        let mut map = Heatmap::default();
        map.ensure(&mods);
        let slot = Slot {
            row: map.rows.iter().position(|r| r.key == "None").unwrap(),
            alt: 0,
        };
        assert!(map
            .commit(slot, "6", false, &mods, root.path(), true)
            .is_none());
        assert!(map
            .commit(slot, "6", false, &mods, root.path(), false)
            .is_some());
        map.ensure(&mods);
        let slot = map.caps["6"][0];
        assert!(map.change(map.caps["P"][0], "P", true).is_none());
        assert!(map
            .commit(slot, "6", true, &mods, root.path(), false)
            .is_some());
        map.ensure(&mods);
        let path = root.path().join("One/config.json");
        let actual: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(actual["A/B~"]["Hotkeys"], json!(["None", "P"]));
        let slot = map.caps["P"][0];
        mods[0].enabled = false;
        assert!(map
            .commit(slot, "6", false, &mods, root.path(), false)
            .is_none());
        mods[0].enabled = true;
        fs::write(&path, r#"{"OpenKey":"L"}"#).unwrap();
        assert!(map
            .commit(slot, "6", false, &mods, root.path(), false)
            .is_none());
        assert_eq!(fs::read_to_string(&path).unwrap(), r#"{"OpenKey":"L"}"#);
    }

    #[test]
    fn live_is_authoritative_and_only_confirmed_on_new_matching_snapshot() {
        let (root, mods) = library(r#"{"OpenKey":"K"}"#);
        let mut live: Vec<GmcmModSchema> = serde_json::from_value(json!([{
            "modId":"example.One","name":"Example","options":[
            {"fieldId":"open","name":"Open","kind":"keybind","keybindList":false,"value":"P"}]
        }]))
        .unwrap();
        let mut map = Heatmap::default();
        map.ensure(&mods);
        map.refresh_live(&mods, &live, false);
        assert!(!map.caps.contains_key("K"));
        let slot = map.caps["P"][0];
        assert_eq!(map.change(slot, "P", true).as_deref(), Some("None"));
        assert!(
            matches!(map.commit(slot,"9",false,&mods,root.path(),true),Some(Commit::Live(_,_,v)) if v=="D9")
        );
        assert!(map.pending());
        map.refresh_live(&mods, &live, false);
        assert!(map.pending() && !map.caps.contains_key("9"));
        live[0].options[0].value = Some(json!("D9"));
        map.refresh_live(&mods, &live, false);
        assert!(!map.pending() && !map.caps.contains_key("P"));
        let slot = map.caps["9"][0];
        map.received_live = Some(Instant::now() - Duration::from_secs(12));
        assert!(map
            .commit(slot, "6", false, &mods, root.path(), true)
            .is_none());
        live[0].options[0].keybind_list = None;
        map.refresh_live(&mods, &live, false);
        assert!(map.change(slot, "9", true).is_none());
        let duplicate = live[0].options[0].clone();
        live[0].options.push(duplicate);
        map.refresh_live(&mods, &live, false);
        assert!(map.change(slot, "6", false).is_none());
        assert_eq!(
            fs::read_to_string(root.path().join("One/config.json")).unwrap(),
            r#"{"OpenKey":"K"}"#
        );
    }
}
