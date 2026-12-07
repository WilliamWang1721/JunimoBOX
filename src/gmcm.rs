use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

pub const GMCM_IPC_BASE: &str = "http://127.0.0.1:24649";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmcmModSchema {
    pub mod_id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub options: Vec<GmcmOption>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmcmOption {
    pub field_id: String,
    pub kind: String, // section, paragraph, bool, int, float, text, keybind
    pub name: String,
    #[serde(default)]
    pub tooltip: String,
    pub value: Option<Value>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub interval: Option<f64>,
    pub allowed_values: Option<Vec<String>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SetPayload<'a> {
    mod_id: &'a str,
    field_id: &'a str,
    value: Value,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ResetPayload<'a> {
    mod_id: &'a str,
}

/// Locates the bundled JunimoBox.GmcmBridge compiled SMAPI mod folder (inside .app Resources or dev build).
pub fn locate_gmcm_bridge_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        // Inside macOS JunimoBox.app/Contents/MacOS/junimobox -> ../Resources/GmcmBridge
        if let Some(contents) = exe.parent().and_then(|p| p.parent()) {
            candidates.push(contents.join("Resources/GmcmBridge"));
        }
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("GmcmBridge"));
        }
    }
    candidates.push(PathBuf::from("gmcm_bridge/bin/Release/net6.0"));
    candidates.push(PathBuf::from("dist/GmcmBridge"));

    candidates
        .into_iter()
        .find(|p| p.join("JunimoBox.GmcmBridge.dll").is_file() && p.join("manifest.json").is_file())
}

/// Auto-injects JunimoBox.GmcmBridge into the isolated profile Mods/ directory before SMAPI launch,
/// unless the user already enabled a standalone GenericModConfigMenu in that profile.
pub fn ensure_bridge_injected(profile_mods_dir: &Path) -> Result<bool, String> {
    let Some(bridge_src) = locate_gmcm_bridge_dir() else {
        return Ok(false);
    };

    // Check if user manually enabled their own GenericModConfigMenu in this profile
    if let Ok(entries) = fs::read_dir(profile_mods_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if name.contains("genericmodconfigmenu") && name != "junimobox.gmcmbridge" {
                return Ok(false);
            }
        }
    }

    let dst = profile_mods_dir.join("JunimoBox.GmcmBridge");
    if fs::symlink_metadata(&dst).is_ok() {
        return Ok(true);
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&bridge_src, &dst)
            .map_err(|e| format!("注入内置 GMCM 桥接模组失败: {e}"))?;
    }
    #[cfg(target_os = "windows")]
    {
        crate::profiles::create_windows_junction_or_copy(&bridge_src, &dst)
            .map_err(|e| format!("注入内置 GMCM 桥接模组失败: {e}"))?;
    }
    Ok(true)
}

pub fn spawn_fetch_gmcm_mods() -> Receiver<Result<Vec<GmcmModSchema>, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = ureq::AgentBuilder::new()
            .timeout(Duration::from_millis(800))
            .build()
            .get(&format!("{GMCM_IPC_BASE}/gmcm/mods"))
            .call()
            .map_err(|e| format!("{e}"))
            .and_then(|r| r.into_json::<Vec<GmcmModSchema>>().map_err(|e| format!("{e}")));
        let _ = tx.send(res);
    });
    rx
}

pub fn send_gmcm_set_async(mod_id: String, field_id: String, value: Value) {
    thread::spawn(move || {
        let payload = SetPayload {
            mod_id: &mod_id,
            field_id: &field_id,
            value,
        };
        let _ = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(2))
            .build()
            .post(&format!("{GMCM_IPC_BASE}/gmcm/set"))
            .send_json(serde_json::to_value(payload).unwrap_or(Value::Null));
    });
}

pub fn send_gmcm_reset_async(mod_id: String) {
    thread::spawn(move || {
        let payload = ResetPayload { mod_id: &mod_id };
        let _ = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(2))
            .build()
            .post(&format!("{GMCM_IPC_BASE}/gmcm/reset"))
            .send_json(serde_json::to_value(payload).unwrap_or(Value::Null));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deserializes_live_gmcm_mod_schema_json() {
        let sample = r#"[{
            "modId": "Pathoschild.Automate",
            "name": "Automate",
            "author": "Pathoschild",
            "version": "2.3.0",
            "options": [
                {"fieldId": "opt_0", "kind": "section", "name": "General", "tooltip": ""},
                {"fieldId": "enabled", "kind": "bool", "name": "Enabled", "tooltip": "Toggle automate", "value": true},
                {"fieldId": "ticks", "kind": "int", "name": "Automation Interval", "value": 60, "min": 1, "max": 600, "interval": 10}
            ]
        }]"#;
        let mods: Vec<GmcmModSchema> = serde_json::from_str(sample).unwrap();
        assert_eq!(mods.len(), 1);
        assert_eq!(mods[0].options.len(), 3);
        assert_eq!(mods[0].options[1].value, Some(Value::Bool(true)));
        assert_eq!(mods[0].options[2].max, Some(600.0));
    }
}
