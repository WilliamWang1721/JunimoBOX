use crate::mods::ModEntry;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver};
use std::thread;

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct ModUpdateInfo {
    pub latest_version: String,
    pub url: String,
}

#[derive(Serialize)]
struct SmapiCheckRequest {
    mods: Vec<SmapiCheckMod>,
    #[serde(rename = "includeExtendedMetadata")]
    include_extended_metadata: bool,
}

#[derive(Serialize)]
struct SmapiCheckMod {
    id: String,
    #[serde(rename = "installedVersion")]
    installed_version: String,
    #[serde(rename = "updateKeys")]
    update_keys: Vec<String>,
}

#[derive(Deserialize)]
struct SmapiCheckResponseItem {
    id: String,
    #[serde(rename = "suggestedUpdate")]
    suggested_update: Option<SmapiSuggestedUpdate>,
}

#[derive(Deserialize)]
struct SmapiSuggestedUpdate {
    version: String,
    url: String,
}

/// Silent background batch update checker via official SMAPI Web API v3.0.
pub fn spawn_batch_update_check(
    mods: Vec<ModEntry>,
) -> Receiver<Result<HashMap<String, ModUpdateInfo>, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(check_updates_blocking(&mods));
    });
    rx
}

fn check_updates_blocking(mods: &[ModEntry]) -> Result<HashMap<String, ModUpdateInfo>, String> {
    let mut payload_mods = Vec::new();
    let mut id_to_dir: HashMap<String, String> = HashMap::new();

    for m in mods {
        if m.unique_ids.is_empty() || m.version.is_empty() {
            continue;
        }
        let primary_id = m.unique_ids[0].clone();
        let mut keys = Vec::new();
        if let Some(nid) = m.nexus_id {
            keys.push(format!("Nexus:{nid}"));
        }
        id_to_dir.insert(primary_id.to_lowercase(), m.dir_name.clone());
        payload_mods.push(SmapiCheckMod {
            id: primary_id,
            installed_version: m.version.clone(),
            update_keys: keys,
        });
    }

    if payload_mods.is_empty() {
        return Ok(HashMap::new());
    }

    let req = SmapiCheckRequest {
        mods: payload_mods,
        include_extended_metadata: false,
    };

    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(8))
        .timeout_read(std::time::Duration::from_secs(15))
        .build();
    let resp = agent.post("https://smapi.io/api/v3.0/mods")
        .set("User-Agent", crate::util::APP_USER_AGENT)
        .set("Content-Type", "application/json")
        .send_json(serde_json::to_value(&req).map_err(|e| format!("序列化更新请求失败: {e}"))?)
        .map_err(|e| format!("连接 SMAPI 官方更新接口失败: {e}"))?;

    let items: Vec<SmapiCheckResponseItem> = resp
        .into_json()
        .map_err(|e| format!("解析 SMAPI 更新结果失败: {e}"))?;

    let mut out = HashMap::new();
    for item in items {
        if let Some(upd) = item.suggested_update {
            if let Some(dir_name) = id_to_dir.get(&item.id.to_lowercase()) {
                out.insert(
                    dir_name.clone(),
                    ModUpdateInfo {
                        latest_version: upd.version,
                        url: upd.url,
                    },
                );
            }
        }
    }
    Ok(out)
}
