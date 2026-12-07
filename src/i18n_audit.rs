use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ModI18nAuditReport {
    pub mod_name: String,
    pub mod_dir_name: String,
    pub target_file: String,
    pub total_default_keys: usize,
    pub translated_keys: usize,
    pub missing_keys: Vec<String>,
    pub extra_keys: Vec<String>,
    pub broken_token_keys: Vec<String>,
    pub syntax_error: Option<String>,
}

impl ModI18nAuditReport {
    pub fn coverage_pct(&self) -> f32 {
        if self.total_default_keys == 0 {
            return 100.0;
        }
        ((self.translated_keys as f32) / (self.total_default_keys as f32) * 100.0).clamp(0.0, 100.0)
    }

    pub fn has_issues(&self) -> bool {
        self.syntax_error.is_some()
            || !self.missing_keys.is_empty()
            || !self.broken_token_keys.is_empty()
    }
}

fn extract_tokens(s: &str) -> BTreeSet<String> {
    let mut tokens = BTreeSet::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == b'{' && bytes[i + 1] == b'{' {
            if let Some(end_rel) = s[i + 2..].find("}}") {
                let inner = s[i + 2..i + 2 + end_rel].trim().to_string();
                if !inner.is_empty() {
                    tokens.insert(inner);
                }
                i = i + 2 + end_rel + 2;
                continue;
            }
        }
        i += 1;
    }
    tokens
}

fn load_flat_i18n_map(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("读取失败: {e}"))?;
    let clean = raw.trim_start_matches('\u{feff}');
    let val: serde_json::Value =
        json5::from_str(clean).map_err(|e| format!("JSON 语法错误: {e}"))?;
    let Some(obj) = val.as_object() else {
        return Err("根节点不是 JSON 对象".into());
    };
    let mut map = BTreeMap::new();
    for (k, v) in obj {
        let s = match v {
            serde_json::Value::String(st) => st.clone(),
            other => other.to_string(),
        };
        map.insert(k.clone(), s);
    }
    Ok(map)
}

/// Clean-room Stardew Mod i18n Validator: audits `i18n/default.json` against `zh.json` / `zh-CN.json`
/// for missing keys, stale extra keys, broken `{{token}}` placeholders, and JSON syntax errors.
pub fn audit_mod_i18n(mod_name: &str, mod_dir: &Path) -> Option<ModI18nAuditReport> {
    let i18n_dir = mod_dir.join("i18n");
    let default_path = i18n_dir.join("default.json");
    if !default_path.is_file() {
        return None;
    }

    let mod_dir_name = mod_dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| mod_name.to_string());

    let default_map = match load_flat_i18n_map(&default_path) {
        Ok(m) => m,
        Err(err) => {
            return Some(ModI18nAuditReport {
                mod_name: mod_name.to_string(),
                mod_dir_name,
                target_file: "default.json".into(),
                total_default_keys: 0,
                translated_keys: 0,
                missing_keys: Vec::new(),
                extra_keys: Vec::new(),
                broken_token_keys: Vec::new(),
                syntax_error: Some(format!("default.json {err}")),
            });
        }
    };

    let zh_candidates = ["zh.json", "zh-CN.json", "zh-cn.json"];
    let target_path = zh_candidates
        .iter()
        .map(|f| i18n_dir.join(f))
        .find(|p| p.is_file());

    let Some(zh_path) = target_path else {
        return Some(ModI18nAuditReport {
            mod_name: mod_name.to_string(),
            mod_dir_name,
            target_file: "缺少 zh.json".into(),
            total_default_keys: default_map.len(),
            translated_keys: 0,
            missing_keys: default_map.keys().take(12).cloned().collect(),
            extra_keys: Vec::new(),
            broken_token_keys: Vec::new(),
            syntax_error: None,
        });
    };

    let target_file = zh_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "zh.json".into());

    let zh_map = match load_flat_i18n_map(&zh_path) {
        Ok(m) => m,
        Err(err) => {
            return Some(ModI18nAuditReport {
                mod_name: mod_name.to_string(),
                mod_dir_name,
                target_file: target_file.clone(),
                total_default_keys: default_map.len(),
                translated_keys: 0,
                missing_keys: Vec::new(),
                extra_keys: Vec::new(),
                broken_token_keys: Vec::new(),
                syntax_error: Some(format!("{target_file} {err}")),
            });
        }
    };

    let mut missing_keys = Vec::new();
    let mut broken_token_keys = Vec::new();
    let mut translated_keys = 0usize;

    for (k, def_val) in &default_map {
        match zh_map.get(k) {
            Some(zh_val) if !zh_val.trim().is_empty() => {
                translated_keys += 1;
                let def_toks = extract_tokens(def_val);
                let zh_toks = extract_tokens(zh_val);
                if def_toks != zh_toks {
                    broken_token_keys.push(k.clone());
                }
            }
            _ => missing_keys.push(k.clone()),
        }
    }

    let extra_keys: Vec<String> = zh_map
        .keys()
        .filter(|k| !default_map.contains_key(*k))
        .cloned()
        .collect();

    Some(ModI18nAuditReport {
        mod_name: mod_name.to_string(),
        mod_dir_name,
        target_file,
        total_default_keys: default_map.len(),
        translated_keys,
        missing_keys,
        extra_keys,
        broken_token_keys,
        syntax_error: None,
    })
}

pub fn scan_all_mods_i18n(mods: &[(String, std::path::PathBuf)]) -> Vec<ModI18nAuditReport> {
    let mut reports: Vec<ModI18nAuditReport> = mods
        .iter()
        .filter_map(|(name, dir)| audit_mod_i18n(name, dir))
        .collect();
    reports.sort_by(|a, b| {
        b.has_issues()
            .cmp(&a.has_issues())
            .then_with(|| a.coverage_pct().total_cmp(&b.coverage_pct()))
            .then_with(|| a.mod_name.cmp(&b.mod_name))
    });
    reports
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_missing_keys_and_broken_tokens() {
        let dir = std::env::temp_dir().join(format!("junimobox_i18n_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("i18n")).unwrap();
        fs::write(
            dir.join("i18n/default.json"),
            r#"{"hello": "Hi {{name}}!", "bye": "Goodbye"}"#,
        )
        .unwrap();
        fs::write(
            dir.join("i18n/zh.json"),
            r#"{"hello": "你好 {{wrong}}!", "stale": "旧词条"}"#,
        )
        .unwrap();

        let rep = audit_mod_i18n("DemoMod", &dir).unwrap();
        assert_eq!(rep.total_default_keys, 2);
        assert_eq!(rep.translated_keys, 1);
        assert_eq!(rep.missing_keys, vec!["bye"]);
        assert_eq!(rep.extra_keys, vec!["stale"]);
        assert_eq!(rep.broken_token_keys, vec!["hello"]);

        let _ = fs::remove_dir_all(&dir);
    }
}
