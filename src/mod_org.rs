//! User-defined Mod Tags (with custom RGB colors), manual Custom Categories,
//! and preset Stardew pixel-art Mod Icons, persisted in `mod_organization.json`.

use crate::config::AppConfig;
use crate::pixel_icons::ModBadgeIcon;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModTagDef {
    pub id: String,
    pub name: String,
    pub color: [u8; 3],
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct ModUserMeta {
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub custom_category: Option<String>,
    #[serde(default)]
    pub icon: Option<ModBadgeIcon>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModOrgStore {
    #[serde(default)]
    pub tags: Vec<ModTagDef>,
    #[serde(default)]
    pub custom_categories: Vec<String>,
    #[serde(default)]
    pub mod_meta: HashMap<String, ModUserMeta>,
}

/// Stardew-harmonized preset tag color palette.
pub const PRESET_TAG_COLORS: &[(&str, [u8; 3])] = &[
    ("祝尼魔绿", [76, 158, 52]),
    ("铱锭紫", [132, 78, 178]),
    ("金币黄", [214, 146, 28]),
    ("浆果红", [198, 62, 46]),
    ("海蓝", [56, 132, 196]),
    ("樱花粉", [214, 96, 138]),
    ("胡萝卜橙", [216, 110, 42]),
    ("橡木棕", [126, 78, 42]),
];

pub const BUILTIN_CATEGORIES: &[&str] = &["核心必装", "玩法扩展", "美化贴图", "联机专用"];

pub fn is_builtin_category(name: &str) -> bool {
    BUILTIN_CATEGORIES.contains(&name)
}

/// Built-in default categories follow the active UI language; user-created categories are kept verbatim.
pub fn display_category(name: &str) -> String {
    if is_builtin_category(name) {
        crate::i18n::localize_str(name).into_owned()
    } else {
        name.to_string()
    }
}

impl Default for ModOrgStore {
    fn default() -> Self {
        Self {
            tags: Vec::new(),
            custom_categories: BUILTIN_CATEGORIES.iter().map(|s| (*s).to_string()).collect(),
            mod_meta: HashMap::new(),
        }
    }
}

impl ModOrgStore {
    fn store_path() -> PathBuf {
        AppConfig::data_root_dir().join("mod_organization.json")
    }

    pub fn load() -> Self {
        let p = Self::store_path();
        if let Ok(raw) = fs::read_to_string(&p) {
            if let Ok(store) = serde_json::from_str::<Self>(&raw) {
                return store;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let p = Self::store_path();
        if let Some(parent) = p.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = crate::config::atomic_write(&p, json);
        }
    }

    pub fn add_tag(&mut self, name: &str, color: [u8; 3]) -> Option<String> {
        let clean = name.trim();
        if clean.is_empty() {
            return None;
        }
        if let Some(existing) = self.tags.iter_mut().find(|t| t.name.eq_ignore_ascii_case(clean)) {
            existing.color = color;
            let id = existing.id.clone();
            self.save();
            return Some(id);
        }
        let id = format!(
            "tag_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        );
        self.tags.push(ModTagDef {
            id: id.clone(),
            name: clean.to_string(),
            color,
        });
        self.save();
        Some(id)
    }

    pub fn remove_tag(&mut self, tag_id: &str) {
        self.tags.retain(|t| t.id != tag_id);
        for meta in self.mod_meta.values_mut() {
            meta.tags.retain(|id| id != tag_id);
        }
        self.save();
    }

    pub fn add_category(&mut self, name: &str) {
        let clean = name.trim();
        if clean.is_empty() || self.custom_categories.iter().any(|c| c.eq_ignore_ascii_case(clean)) {
            return;
        }
        self.custom_categories.push(clean.to_string());
        self.save();
    }

    pub fn remove_category(&mut self, name: &str) {
        self.custom_categories.retain(|c| c != name);
        for meta in self.mod_meta.values_mut() {
            if meta.custom_category.as_deref() == Some(name) {
                meta.custom_category = None;
            }
        }
        self.save();
    }

    pub fn toggle_mod_tag(&mut self, mod_key: &str, tag_id: &str) {
        let entry = self.mod_meta.entry(mod_key.to_lowercase()).or_default();
        if let Some(pos) = entry.tags.iter().position(|id| id == tag_id) {
            entry.tags.remove(pos);
        } else {
            entry.tags.push(tag_id.to_string());
        }
        self.save();
    }

    pub fn set_mod_category(&mut self, mod_key: &str, category: Option<String>) {
        let entry = self.mod_meta.entry(mod_key.to_lowercase()).or_default();
        entry.custom_category = category;
        self.save();
    }

    pub fn set_mod_icon(&mut self, mod_key: &str, icon: Option<ModBadgeIcon>) {
        let entry = self.mod_meta.entry(mod_key.to_lowercase()).or_default();
        entry.icon = icon;
        self.save();
    }

    pub fn get_meta(&self, mod_key: &str) -> Option<&ModUserMeta> {
        self.mod_meta.get(&mod_key.to_lowercase())
    }
}
