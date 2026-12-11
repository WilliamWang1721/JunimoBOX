use crate::mods::{is_smapi_builtin_mod, ModEntry};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeybindOwnerKind {
    System,
    Vanilla,
    Mod,
}

#[derive(Debug, Clone)]
pub struct KeybindEntry {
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

/// Scans JunimoBox system shortcuts, Stardew Valley vanilla bindings, and every enabled Mod's `config.json`
/// to build a complete keybind heatmap map (`KEY_CAP -> Vec<KeybindEntry>`).
pub fn scan_all_keybinds(mods: &[ModEntry]) -> HashMap<String, Vec<KeybindEntry>> {
    let mut map: HashMap<String, Vec<KeybindEntry>> = HashMap::new();
    let mut push = |raw_key: &str, owner: &str, action: &str, kind: KeybindOwnerKind| {
        for cap in normalize_key_cap(raw_key) {
            map.entry(cap).or_default().push(KeybindEntry {
                key: raw_key.to_string(),
                owner: owner.to_string(),
                action: action.to_string(),
                kind: kind.clone(),
            });
        }
    };

    // 1. JunimoBox System Shortcuts
    for (k, act) in [
        ("F7", "切换游戏内实时浮屏 HUD"),
        ("I", "Cmd/Ctrl+I 添加 Mod"),
        ("R", "Cmd/Ctrl+R 刷新与查更新"),
        ("B", "Cmd/Ctrl+B 立即备份存档"),
        ("ENTER", "Cmd/Ctrl+Enter 启动游戏"),
    ] {
        push(k, "JunimoBox 系统", act, KeybindOwnerKind::System);
    }

    // 2. Stardew Valley Vanilla Controls
    for (k, act) in [
        ("W", "向上移动"),
        ("A", "向左移动"),
        ("S", "向下移动"),
        ("D", "向右移动"),
        ("E", "打开背包 / 菜单"),
        ("ESC", "关闭菜单"),
        ("M", "打开地图"),
        ("F", "打开任务日志"),
        ("C", "使用工具"),
        ("X", "互动 / 确认"),
        ("SHIFT", "切换奔跑/步行"),
        ("TAB", "切换背包栏"),
    ] {
        push(k, "星露谷原版", act, KeybindOwnerKind::Vanilla);
    }

    // 3. Enabled Mods `config.json` keybind fields
    for m in mods.iter().filter(|m| m.enabled && !is_smapi_builtin_mod(m)) {
        let cfg_path = m.path.join("config.json");
        let Ok(raw) = fs::read_to_string(&cfg_path) else {
            continue;
        };
        let Ok(val) = json5::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
            continue;
        };
        extract_keybinds_from_json(&val, &m.name, "", &mut push);
    }

    map
}

fn extract_keybinds_from_json<F>(val: &Value, mod_name: &str, prefix: &str, push: &mut F)
where
    F: FnMut(&str, &str, &str, KeybindOwnerKind),
{
    if let Value::Object(obj) = val {
        for (k, v) in obj {
            let full_k = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            let low = k.to_lowercase();
            let looks_like_key = low.contains("key")
                || low.contains("hotkey")
                || low.contains("button")
                || low.contains("bind")
                || low.contains("shortcut")
                || low.contains("toggle");
            match v {
                Value::String(s) if looks_like_key && !s.trim().is_empty() && s.len() <= 32 => {
                    push(s, mod_name, &full_k, KeybindOwnerKind::Mod);
                }
                Value::Object(_) => extract_keybinds_from_json(v, mod_name, &full_k, push),
                _ => {}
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
        fs::write(mod_dir.join("config.json"), r#"{"OpenMenuKey": "P", "FreezeTimeKey": "F7"}"#).unwrap();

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
            category: crate::mods::ModCategory::Utility,
            translations: vec![],
            attached_translations: vec![],
            is_unmatched_translation: false,
            search_haystack: String::new(),
            has_config_json: false,
            has_previewable_skins: false,
            modified_unix: 0,
        };
        let map = scan_all_keybinds(&[entry]);
        assert!(map.get("P").map(|v| v.len()).unwrap_or(0) >= 1);
        // F7 has both JunimoBox HUD and CJBCheats -> conflict hotspot (len >= 2)!
        assert!(map.get("F7").map(|v| v.len()).unwrap_or(0) >= 2);

        let _ = fs::remove_dir_all(&base);
    }
}
