use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GmcmModSchema {
    pub mod_id: String,
    pub name: String,
    #[serde(default)]
    pub title_screen_only: bool,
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
    pub interval: Option<f64>,
    pub keybind_list: Option<bool>,
    pub allowed_values: Option<Vec<String>>,
    pub choice_labels: Option<std::collections::BTreeMap<String, String>>,
}

impl GmcmOption {
    pub fn choice_label<'a>(&'a self, value: &'a str) -> &'a str {
        self.choice_labels.as_ref()
            .and_then(|labels| labels.get(value))
            .filter(|label| !label.trim().is_empty())
            .map_or(value, String::as_str)
    }

    /// Never show a synthetic 0, false or empty string when a mod's getter failed.
    pub fn is_editable(&self) -> bool {
        match (self.kind.as_str(), self.value.as_ref()) {
            ("bool", Some(value)) => value.is_boolean(),
            ("int", Some(value)) => value.as_i64().is_some(),
            ("float", Some(value)) => value.is_number(),
            ("text" | "keybind", Some(value)) => value.is_string(),
            _ => false,
        }
    }
}

impl GmcmModSchema {
    pub fn has_controls(&self) -> bool {
        self.options.iter().any(GmcmOption::is_editable)
    }
}

/// A translated or duplicated display name is not an identity. Use the name only
/// for a manifest-less entry and only if there is one unambiguous match.
pub fn find_live_schema(mods: &[GmcmModSchema], ids: &[String], name: &str) -> Option<usize> {
    let has_ids = ids.iter().any(|id| !id.is_empty());
    let mut matches = mods.iter().enumerate().filter(|(_, m)| {
        if has_ids {
            ids.iter().any(|id| !id.is_empty() && id.eq_ignore_ascii_case(&m.mod_id))
        } else {
            !name.is_empty() && m.name.eq_ignore_ascii_case(name)
        }
    });
    let (first, _) = matches.next()?;
    matches.next().is_none().then_some(first)
}

/// The 3.9.0 bridge only acknowledged enqueueing. Never report that as applied.
#[derive(Deserialize)]
pub struct WriteAck {
    ok: bool,
    applied: Option<bool>,
}

#[derive(Debug, PartialEq)]
pub enum WriteState {
    Queued,
    Applied,
    Unconfirmed,
}

impl WriteAck {
    pub fn state(self) -> WriteState {
        match (self.ok, self.applied) {
            (true, Some(true)) => WriteState::Applied,
            (true, None) => WriteState::Queued,
            _ => WriteState::Unconfirmed,
        }
    }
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
        assert_eq!(mods[0].options[2].interval, Some(10.0));
    }

    #[test]
    fn distinguishes_title_only_from_unavailable_or_older_bridge() {
        let live: Vec<GmcmModSchema> = serde_json::from_str(r#"[
            {"modId":"Test.Title","name":"Title","titleScreenOnly":true,"options":[]},
            {"modId":"Test.Legacy","name":"Legacy","options":[]}
        ]"#).unwrap();
        assert!(live[0].title_screen_only && !live[0].has_controls());
        assert!(!live[1].title_screen_only && !live[1].has_controls());
    }

    #[test]
    fn does_not_render_unreadable_or_mismatched_control_values() {
        let schema: GmcmModSchema = serde_json::from_str(r#"{
            "modId":"Test.Unreadable","name":"Unreadable","options":[
                {"fieldId":"missing","kind":"bool","name":"Missing","value":null},
                {"fieldId":"mismatch","kind":"int","name":"Mismatch","value":"5"}
            ]
        }"#).unwrap();
        assert!(!schema.has_controls());
    }

    #[test]
    fn tractor_uses_manifest_id_even_if_an_earlier_menu_has_the_same_name() {
        let mods: Vec<GmcmModSchema> = serde_json::from_str(r#"[
            {"modId":"Other.Tractor","name":"Tractor Mod","options":[
                {"fieldId":"caption","kind":"section","name":"General"}]},
            {"modId":"Pathoschild.TractorMod","name":"Tractor Mod","options":[
                {"fieldId":"distance","kind":"int","name":"Distance","min":0,"max":10,"value":3}]}
        ]"#).unwrap();
        let ids = ["pathoschild.tractormod".to_string()];
        assert_eq!(find_live_schema(&mods, &ids, "Tractor Mod"), Some(1));
        assert!(mods[1].has_controls());
        assert!(!mods[0].has_controls());
        assert_eq!(find_live_schema(&mods, &[], "Tractor Mod"), None);
        assert_eq!(find_live_schema(&mods[..1], &ids, "Tractor Mod"), None);
        assert_eq!(find_live_schema(&mods[1..], &[], "Tractor Mod"), Some(0));
    }

    #[test]
    fn distinguishes_enqueued_applied_and_failed_gmcm_writes() {
        let state = |body| serde_json::from_str::<WriteAck>(body).unwrap().state();
        assert_eq!(state(r#"{"ok":true}"#), WriteState::Queued);
        assert_eq!(state(r#"{"ok":true,"applied":true}"#), WriteState::Applied);
        assert_eq!(state(r#"{"ok":true,"applied":false}"#), WriteState::Unconfirmed);
        assert_eq!(state(r#"{"ok":false}"#), WriteState::Unconfirmed);
    }
}
