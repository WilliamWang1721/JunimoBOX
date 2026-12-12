use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

const SMAPI_COMPAT_MODS_URL: &str =
    "https://raw.githubusercontent.com/Pathoschild/SmapiCompatibilityList/develop/data/mods.jsonc";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompatStatus {
    Ok,
    UnofficialUpdate,
    Obsolete,
    Broken,
}

impl CompatStatus {
    pub fn label_cn(self) -> &'static str {
        match self {
            CompatStatus::Ok => "兼容",
            CompatStatus::UnofficialUpdate => "需非官方更新",
            CompatStatus::Obsolete => "已废弃/原版内置",
            CompatStatus::Broken => "已失效/损坏",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompatEntry {
    pub unique_id: String,
    pub name: String,
    pub status: CompatStatus,
    pub summary: String,
    pub unofficial_url: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CompatDatabase {
    pub entries_by_id: HashMap<String, CompatEntry>,
    pub source_label: String,
    pub fetched_count: usize,
}

impl CompatDatabase {
    /// Built-in zero-latency baseline of high-frequency broken/obsolete Stardew 1.6 mods
    /// so warnings work immediately even offline.
    pub fn builtin_baseline() -> Self {
        let mut map = HashMap::new();
        let seeds = [
            (
                "platonymous.toolkit",
                "PyTK - Platonymous Toolkit",
                CompatStatus::Obsolete,
                "1.6 版本已不再需要 PyTK，请改用 Content Patcher 或寻找替代 Mod。",
            ),
            (
                "platonymous.tmxloader",
                "TMXL Map Toolkit",
                CompatStatus::Broken,
                "在星露谷 1.6 中已失效，多数依赖它的地图 Mod 已迁移至 Content Patcher。",
            ),
            (
                "platonymous.customfurniture",
                "Custom Furniture",
                CompatStatus::Obsolete,
                "星露谷 1.6 已原生支持自定义家具与 Content Patcher，请勿继续使用旧版。",
            ),
            (
                "entorarox.framework",
                "Entoarox Framework",
                CompatStatus::Broken,
                "已停止维护且不兼容 SMAPI 4.x / 星露谷 1.6。",
            ),
            (
                "ommeg.saveanywhere",
                "Save Anywhere",
                CompatStatus::Broken,
                "在 1.6 中容易导致 NPC 日程与存档损坏，建议改用 1.6 适配版或 JunimoBox 回档。",
            ),
            (
                "spacechase0.customnpcexclusions",
                "Custom NPC Exclusions",
                CompatStatus::Obsolete,
                "星露谷 1.6 原版已内置 NPC 排除机制，可安全移除。",
            ),
            (
                "pathoschild.contentpatcheranimations",
                "Content Patcher Animations",
                CompatStatus::UnofficialUpdate,
                "请确认已更新至 1.6 兼容版本，旧版会导致贴图动画异常。",
            ),
            (
                "cat.betterartisan",
                "Better Artisan Good Icons",
                CompatStatus::Obsolete,
                "1.6 原版已支持按原料着色果酱/腌菜/果酒图标，旧版已废弃。",
            ),
            (
                "janavarro95.contentpatcher",
                "Shop Tile Framework",
                CompatStatus::Obsolete,
                "1.6 已原生支持 Data/Shops，建议迁移至纯 Content Patcher 商店包。",
            ),
            (
                "cherry.shoptileframework",
                "Shop Tile Framework",
                CompatStatus::Obsolete,
                "1.6 已原生支持 Data/Shops，旧版框架已逐步淘汰。",
            ),
            (
                "digus.producerframeworkmod",
                "Producer Framework Mod",
                CompatStatus::Obsolete,
                "1.6 已原生支持 Data/Machines，除非老扩展强制依赖，否则可精简。",
            ),
            (
                "paritee.betterfarmanimalvariety",
                "Better Farm Animal Variety (BFAV)",
                CompatStatus::Broken,
                "在星露谷 1.6 已彻底失效，原版已直接支持自定义动物数据。",
            ),
        ];
        for (id, name, status, summary) in seeds {
            map.insert(
                id.to_lowercase(),
                CompatEntry {
                    unique_id: id.to_string(),
                    name: name.to_string(),
                    status,
                    summary: summary.to_string(),
                    unofficial_url: None,
                },
            );
        }
        Self {
            fetched_count: map.len(),
            entries_by_id: map,
            source_label: "内置 1.6 离线兼容性规则库".into(),
        }
    }

    pub fn lookup_any(&self, unique_ids: &[String]) -> Option<&CompatEntry> {
        unique_ids.iter().find_map(|id| self.lookup(id))
    }

    pub fn lookup(&self, unique_id: &str) -> Option<&CompatEntry> {
        let key = unique_id.trim().to_lowercase();
        if key.is_empty() {
            return None;
        }
        self.entries_by_id.get(&key)
    }

    pub fn load_cached_or_baseline() -> Self {
        let path = cache_file_path();
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(db) = serde_json::from_str::<CompatDatabase>(&raw) {
                if !db.entries_by_id.is_empty() {
                    return db;
                }
            }
        }
        Self::builtin_baseline()
    }

    pub fn save_cache(&self) {
        let path = cache_file_path();
        if let Some(p) = path.parent() {
            let _ = fs::create_dir_all(p);
        }
        if let Ok(json) = serde_json::to_string(self) {
            let _ = crate::config::atomic_write(&path, json);
        }
    }
}

fn cache_file_path() -> PathBuf {
    crate::config::AppConfig::data_root_dir().join("smapi_compat_cache.json")
}

/// Parses Pathoschild/SmapiCompatibilityList `mods.jsonc` content cleanly using json5.
pub fn parse_smapi_compat_jsonc(raw: &str) -> Result<CompatDatabase, String> {
    let val: serde_json::Value =
        json5::from_str(raw).map_err(|e| format!("解析 SMAPI 兼容性 JSONC 失败: {e}"))?;
    let mods_arr = val
        .get("mods")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "SMAPI 兼容性数据缺少 mods 数组".to_string())?;

    let mut db = CompatDatabase::builtin_baseline();
    let mut parsed_non_ok = 0usize;

    for item in mods_arr {
        let status_str = item
            .get("compatibility")
            .and_then(|c| c.get("status"))
            .and_then(|s| s.as_str())
            .unwrap_or("ok")
            .to_lowercase();

        let status = match status_str.as_str() {
            "broken" => CompatStatus::Broken,
            "abandoned" | "obsolete" => CompatStatus::Obsolete,
            "unofficial" => CompatStatus::UnofficialUpdate,
            "ok" => {
                if let Some(ids) = item.get("id").and_then(|v| v.as_array()) {
                    for id in ids.iter().filter_map(|v| v.as_str()) {
                        db.entries_by_id.remove(&id.to_lowercase());
                    }
                } else if let Some(id) = item.get("id").and_then(|v| v.as_str()) {
                    db.entries_by_id.remove(&id.to_lowercase());
                }
                continue;
            }
            _ => continue,
        };

        let name = item
            .get("name")
            .and_then(|s| s.as_str())
            .unwrap_or("Unknown Mod")
            .to_string();
        let summary = item
            .get("compatibility")
            .and_then(|c| c.get("summary"))
            .and_then(|s| s.as_str())
            .unwrap_or(status.label_cn())
            .to_string();
        let unofficial_url = item
            .get("compatibility")
            .and_then(|c| c.get("unofficialUpdate"))
            .and_then(|u| u.get("url"))
            .and_then(|s| s.as_str())
            .map(|s| s.to_string());

        let id_field = item.get("id");
        let mut ids: Vec<String> = Vec::new();
        if let Some(s) = id_field.and_then(|v| v.as_str()) {
            for part in s.split(',') {
                let p = part.trim();
                if !p.is_empty() {
                    ids.push(p.to_string());
                }
            }
        } else if let Some(arr) = id_field.and_then(|v| v.as_array()) {
            for v in arr {
                if let Some(s) = v.as_str() {
                    let p = s.trim();
                    if !p.is_empty() {
                        ids.push(p.to_string());
                    }
                }
            }
        }

        for uid in ids {
            parsed_non_ok += 1;
            db.entries_by_id.insert(
                uid.to_lowercase(),
                CompatEntry {
                    unique_id: uid,
                    name: name.clone(),
                    status,
                    summary: summary.clone(),
                    unofficial_url: unofficial_url.clone(),
                },
            );
        }
    }

    db.fetched_count = db.entries_by_id.len();
    db.source_label = format!("SMAPI 官方兼容性数据库（已收录 {parsed_non_ok} 条异常/废弃预警）");
    Ok(db)
}

/// Spawns a background thread to fetch & cache the latest SMAPI Compatibility List.
pub fn spawn_sync_compat_db() -> Receiver<Result<CompatDatabase, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = (|| -> Result<CompatDatabase, String> {
            let resp = ureq::get(SMAPI_COMPAT_MODS_URL)
                .set("User-Agent", concat!("JunimoBox/", env!("CARGO_PKG_VERSION")))
                .timeout(Duration::from_secs(20))
                .call()
                .map_err(|e| format!("{}: {e}", crate::i18n::localize_str("拉取 SMAPI 兼容性数据库失败")))?;
            let raw = resp
                .into_string()
                .map_err(|e| format!("读取兼容性数据失败: {e}"))?;
            let db = parse_smapi_compat_jsonc(&raw)?;
            db.save_cache();
            Ok(db)
        })();
        let _ = tx.send(res);
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_smapi_compat_jsonc_alerts() {
        let sample = r#"{
            // comment
            "mods": [
                {
                    "name": "Broken Mod",
                    "id": "author.brokenmod",
                    "compatibility": { "status": "broken", "summary": "Breaks in 1.6" }
                },
                {
                    "name": "Good Mod",
                    "id": "author.goodmod",
                    "compatibility": { "status": "ok" }
                }
            ]
        }"#;
        let db = parse_smapi_compat_jsonc(sample).unwrap();
        let entry = db.lookup("Author.BrokenMod").expect("should match case-insensitively");
        assert_eq!(entry.status, CompatStatus::Broken);
        assert!(db.lookup("author.goodmod").is_none());
    }
}
