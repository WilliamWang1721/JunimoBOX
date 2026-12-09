use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmcmModSchema {
    pub mod_id: String,
    pub name: String,
    pub options: Vec<GmcmOption>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmcmOption {
    pub field_id: String,
    pub kind: String,
    pub name: String,
    #[serde(default)]
    pub tooltip: String,
    pub value: Option<Value>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub allowed_values: Option<Vec<String>>,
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
