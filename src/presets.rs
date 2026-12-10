use crate::config::AppConfig;
use crate::mods::ModEntry;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresetModItem {
    pub dir_name: String,
    pub name: String,
    pub unique_id: Option<String>,
    pub version: String,
    pub nexus_id: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModPreset {
    pub name: String,
    pub description: String,
    pub mods: Vec<PresetModItem>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PresetStore {
    pub presets: Vec<ModPreset>,
}

impl PresetStore {
    fn store_path() -> PathBuf {
        AppConfig::data_root_dir().join("presets.json")
    }

    pub fn load() -> Self {
        fs::read_to_string(Self::store_path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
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

    pub fn create_from_selection(
        &mut self,
        name: String,
        description: String,
        selected_mods: &[&ModEntry],
    ) -> ModPreset {
        let preset = ModPreset {
            name: name.clone(),
            description,
            mods: selected_mods
                .iter()
                .map(|m| PresetModItem {
                    dir_name: m.dir_name.clone(),
                    name: m.name.clone(),
                    unique_id: m.unique_ids.first().cloned(),
                    version: m.version.clone(),
                    nexus_id: m.nexus_id,
                })
                .collect(),
        };
        self.presets.retain(|p| p.name != name);
        self.presets.push(preset.clone());
        self.save();
        preset
    }

    pub fn delete_by_name(&mut self, name: &str) {
        self.presets.retain(|p| p.name != name);
        self.save();
    }
}

pub fn encode_preset_share_code(preset: &ModPreset) -> Result<String, String> {
    let json = serde_json::to_vec(preset).map_err(|e| format!("序列化预设失败: {e}"))?;
    let b64 = URL_SAFE_NO_PAD.encode(json);
    Ok(format!("JUNIMO_PRESET_V1:{b64}"))
}

pub fn decode_preset_share_code(input: &str) -> Result<ModPreset, String> {
    let trimmed = input.trim();
    if trimmed.starts_with('{') {
        return serde_json::from_str(trimmed).map_err(|e| format!("解析预设 JSON 失败: {e}"));
    }
    let b64 = trimmed
        .strip_prefix("JUNIMO_PRESET_V1:")
        .ok_or_else(|| "无效的预设分享码（应以 JUNIMO_PRESET_V1: 开头）".to_string())?;
    let bytes = URL_SAFE_NO_PAD
        .decode(b64)
        .map_err(|e| format!("预设分享码 Base64 解码失败: {e}"))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("解析预设内容失败: {e}"))
}

pub fn export_preset_to_file(preset: &ModPreset, path: &Path) -> Result<(), String> {
    let pretty = serde_json::to_string_pretty(preset).map_err(|e| format!("序列化失败: {e}"))?;
    fs::write(path, pretty).map_err(|e| format!("导出预设文件失败: {e}"))
}

pub fn import_preset_from_file(path: &Path) -> Result<ModPreset, String> {
    let raw = fs::read_to_string(path).map_err(|e| format!("读取预设文件失败: {e}"))?;
    decode_preset_share_code(&raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_preset_share_code() {
        let preset = ModPreset {
            name: "周末联机精简包".into(),
            description: "4人联机无卡顿".into(),
            mods: vec![PresetModItem {
                dir_name: "ContentPatcher".into(),
                name: "Content Patcher".into(),
                unique_id: Some("Pathoschild.ContentPatcher".into()),
                version: "2.4.0".into(),
                nexus_id: Some(1915),
            }],
        };
        let code = encode_preset_share_code(&preset).unwrap();
        assert!(code.starts_with("JUNIMO_PRESET_V1:"));
        let decoded = decode_preset_share_code(&code).unwrap();
        assert_eq!(decoded.name, "周末联机精简包");
        assert_eq!(decoded.mods[0].nexus_id, Some(1915));
    }
}
