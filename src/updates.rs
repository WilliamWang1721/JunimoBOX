use crate::mods::{is_smapi_builtin_mod, ModEntry};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver};
use std::thread;

#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModUpdateInfo {
    unique_id: String,
    nexus_id: Option<u64>,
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

// Numeric SMAPI versions may omit trailing zeros or include a fourth revision.
// Ignore build metadata, not prereleases. Never discard a malformed component:
// e.g. parsing 2.6.1+local as 2.6 would invent an update to 2.6.1.
fn mod_version(raw: &str) -> Option<([u64; 4], semver::Prerelease)> {
    let raw = raw.trim();
    let raw = raw.strip_prefix(['v', 'V']).unwrap_or(raw);
    let version = match raw.split_once('+') {
        Some((version, build)) => {
            if build.is_empty() { return None; }
            semver::BuildMetadata::new(build).ok()?;
            version
        }
        None => raw,
    };
    let (core, pre) = match version.split_once('-') {
        Some((_, "")) => return None,
        Some((core, pre)) => (core, semver::Prerelease::new(&pre.to_ascii_lowercase()).ok()?),
        None => (version, semver::Prerelease::EMPTY),
    };
    let mut nums = [0; 4];
    for (i, part) in core.split('.').enumerate() {
        if !part.bytes().all(|c| c.is_ascii_digit()) { return None; }
        *nums.get_mut(i)? = part.parse().ok()?;
    }
    Some((nums, pre))
}

pub(crate) fn compare_mod_versions(latest: &str, installed: &str) -> Option<std::cmp::Ordering> {
    Some(mod_version(latest)?.cmp(&mod_version(installed)?))
}

pub(crate) fn is_newer_mod_version(latest: &str, installed: &str) -> bool {
    compare_mod_versions(latest, installed) == Some(std::cmp::Ordering::Greater)
}

// The Nexus project ID by itself doesn't identify a Mod or a file variant.
// Never suppress an install on the basis of a fuzzy name or a multi-Mod pack.
fn installed_main<'a>(
    mods: &'a [ModEntry],
    name: &str,
    nexus_id: u64,
) -> Option<&'a ModEntry> {
    let mut candidates = mods.iter().filter(|m| m.nexus_id == Some(nexus_id));
    let entry = candidates.next()?;
    if candidates.next().is_some()
        || !entry.name.eq_ignore_ascii_case(name)
        || !matches!(entry.unique_ids.as_slice(), [id] if !id.trim().is_empty())
    {
        return None;
    }
    Some(entry)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct NexusCheck {
    profile: String,
    path: std::path::PathBuf,
    dir: String,
    id: String,
    nexus: u64,
    pub version: String,
    offer: Option<ModUpdateInfo>,
}

impl NexusCheck {
    pub fn capture(mods: &[ModEntry], profile: &str, name: &str, nexus: u64,
        updates: &HashMap<String, ModUpdateInfo>) -> Option<Self> {
        let m = installed_main(mods, name, nexus)?;
        Some(Self {
            profile: profile.to_owned(), path: m.path.clone(), dir: m.dir_name.clone(),
            id: m.unique_ids[0].clone(), nexus, version: m.version.clone(),
            offer: updates.get(&m.dir_name).cloned(),
        })
    }

    // Only retire the exact offer behind this request. A concurrent check
    // may have found a different version, project or distribution source.
    pub fn reconcile(&self, mods: &[ModEntry], profile: &str, name: &str, version: &str,
        updates: &mut HashMap<String, ModUpdateInfo>) -> bool {
        if self.version != version
            || Self::capture(mods, profile, name, self.nexus, updates).as_ref() != Some(self)
        {
            return false;
        }
        if let Some(offer) = &self.offer {
            let url = offer.url.trim().to_ascii_lowercase();
            let project = url.split(['?', '#']).next().unwrap_or_default().trim_end_matches('/');
            if offer.nexus_id != Some(self.nexus)
                || !offer.unique_id.eq_ignore_ascii_case(self.id.trim())
                || !["https://www.nexusmods.com", "https://nexusmods.com"].iter()
                    .any(|host| project == format!("{host}/stardewvalley/mods/{}", self.nexus))
            {
                return false;
            }
            updates.remove(&self.dir);
        }
        true
    }
}

// An update check runs on a snapshot. Recheck its identity and version both
// when a response arrives and whenever the live library is rescanned.
pub(crate) fn retain_applicable_updates(
    updates: &mut HashMap<String, ModUpdateInfo>,
    mods: &[ModEntry],
) {
    if updates.is_empty() {
        return;
    }
    let by_dir: HashMap<_, _> = mods.iter().map(|m| (m.dir_name.as_str(), m)).collect();
    updates.retain(|dir, suggestion| {
        by_dir.get(dir.as_str()).is_some_and(|m| {
            m.unique_ids.first().is_some_and(|id| id.trim().eq_ignore_ascii_case(&suggestion.unique_id))
                && m.nexus_id == suggestion.nexus_id
                && is_newer_mod_version(&suggestion.latest_version, &m.version)
        })
    });
}

fn collect_updates(
    mods: &[ModEntry],
    items: Vec<SmapiCheckResponseItem>,
) -> HashMap<String, ModUpdateInfo> {
    // A UniqueID can occur in multiple directories. A last-writer-wins
    // ID -> directory map can assign the old copy's update to the current one.
    let mut suggestions = HashMap::new();
    for item in items {
        if let Some(update) = item.suggested_update {
            suggestions.entry(item.id.trim().to_ascii_lowercase())
                .and_modify(|stored: &mut Option<SmapiSuggestedUpdate>| {
                    if stored.as_ref().is_some_and(|s| s.version != update.version || s.url != update.url) {
                        *stored = None; // conflicting suggestions for one ID
                    }
                })
                .or_insert(Some(update));
        }
    }
    let mut out = HashMap::new();
    for m in mods {
        let Some(id) = m.unique_ids.first().map(|s| s.trim()).filter(|id| !id.is_empty()) else { continue };
        let Some(Some(update)) = suggestions.get(&id.to_ascii_lowercase()) else { continue };
        if !is_smapi_builtin_mod(m) && is_newer_mod_version(&update.version, &m.version) {
            out.insert(m.dir_name.clone(), ModUpdateInfo {
                unique_id: id.to_owned(),
                nexus_id: m.nexus_id,
                latest_version: update.version.clone(),
                url: update.url.clone(),
            });
        }
    }
    out
}

fn check_updates_blocking(mods: &[ModEntry]) -> Result<HashMap<String, ModUpdateInfo>, String> {
    let mut payload_mods = Vec::new();
    for m in mods {
        let Some(id) = m.unique_ids.first().map(|s| s.trim()).filter(|id| !id.is_empty()) else { continue };
        if mod_version(&m.version).is_none() || is_smapi_builtin_mod(m) {
            continue;
        }
        let mut keys = Vec::new();
        if let Some(nid) = m.nexus_id {
            keys.push(format!("Nexus:{nid}"));
        }
        payload_mods.push(SmapiCheckMod {
            id: id.to_owned(),
            installed_version: m.version.trim().to_owned(),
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

    Ok(collect_updates(mods, items))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mods::scan_mods;
    use crate::util::{unique_temp_path, TempPathGuard};
    use std::fs;

    fn library() -> TempPathGuard {
        let root = TempPathGuard::new(unique_temp_path("junimo_mod_update", ""));
        fs::create_dir(root.path()).unwrap();
        root
    }

    fn write_mod(root: &TempPathGuard, dir: &str, version: &str, id: &str) {
        let dest = root.path().join(dir);
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("manifest.json"), serde_json::json!({
            "Name":"Automate", "Version":version, "UniqueID":id,
            "UpdateKeys":["Nexus:1063"],
        }).to_string()).unwrap();
    }

    fn offers(version: &str) -> Vec<SmapiCheckResponseItem> {
        serde_json::from_value(serde_json::json!([
            {"id":"pathoschild.automate","suggestedUpdate":{
                "version":version,"url":"https://www.nexusmods.com/stardewvalley/mods/1063"
            }}
        ])).unwrap()
    }

    #[test]
    fn equivalent_older_and_unparseable_versions_are_not_updates() {
        for (latest, installed) in [
            ("2.6.1", "2.6.1"),
            (" v2.6.1 ", "V2.6.1.0"),
            ("2.6", "2.6.0"),
            ("2.6.1", "2.6.1+local.4"),
            ("2.6.1+ci.11", "2.6.1+ci.7"),
            ("2.6.1-RC.1", "2.6.1-rc.1+ci.12"),
            ("2.6.1-beta.3", "2.6.1"),
            ("2.6.1", "2.6.2"),
            ("2.6.1", "2.6.dev"),
            ("2.6.1", ""),
            ("3.bad.1", "2.6.1"),
            ("3.0+", "2.6.1"),
            ("3.0-", "2.6.1"),
            ("3..1", "2.6.1"),
        ] {
            assert!(!is_newer_mod_version(latest, installed), "{installed} -> {latest}");
        }
    }

    #[test]
    fn strictly_newer_mod_versions_use_numeric_and_prerelease_order() {
        for (latest, installed) in [
            ("v2.10.0", "2.9.9"),
            ("2.6.1.1", "2.6.1"),
            ("2.6.1", "2.6.1-beta.3"),
            ("2.6.1-beta.10", "2.6.1-beta.2"),
            ("2.6.2-alpha.1", "2.6.1+local"),
        ] {
            assert!(is_newer_mod_version(latest, installed), "{installed} -> {latest}");
        }
    }

    #[test]
    fn update_target_must_match_a_single_nexus_install() {
        fn installed_main_version<'a>(mods: &'a [ModEntry], name: &str, nexus: u64) -> Option<&'a str> {
            installed_main(mods, name, nexus).map(|m| m.version.as_str())
        }
        let root = library();
        write_mod(&root, "Current", "2.6.1", "Pathoschild.Automate");
        let mut mods = scan_mods(root.path());
        assert_eq!(installed_main_version(&mods, "Automate", 1063), Some("2.6.1"));
        assert_eq!(installed_main_version(&mods, "NexusMod #1063", 1063), None);
        assert_eq!(installed_main_version(&mods, "Another mod", 1063), None);
        assert_eq!(installed_main_version(&mods, "Automate", 123), None);
        assert_eq!(installed_main_version(&[], "Missing dependency", 1063), None);
        mods.push(mods[0].clone());
        assert_eq!(installed_main_version(&mods, "Automate", 1063), None);
        mods.pop();
        mods[0].unique_ids.push("Another.Pack".into());
        assert_eq!(installed_main_version(&mods, "Automate", 1063), None);
    }

    #[test]
    fn only_the_outdated_copy_of_a_duplicate_id_gets_a_badge() {
        let root = library();
        write_mod(&root, "Current", "2.6.1", "Pathoschild.Automate");
        let mods = scan_mods(root.path());
        assert!(collect_updates(&mods, offers("2.6.1")).is_empty());
        assert!(collect_updates(&mods, offers("2.6.0")).is_empty());
        write_mod(&root, "Older", "2.5.0", "Pathoschild.Automate");
        let mods = scan_mods(root.path());
        let updates = collect_updates(&mods, offers("2.6.1"));
        assert_eq!(updates.len(), 1);
        assert!(updates.contains_key("Older"));
        let mut conflicting = offers("2.6.1");
        conflicting.extend(offers("2.7.0"));
        assert!(collect_updates(&mods, conflicting).is_empty());
    }

    #[test]
    fn manual_current_result_retires_only_the_exact_nexus_offer_and_its_late_replay() {
        let root = library();
        write_mod(&root, "Automate", "2.6.1", "Pathoschild.Automate");
        let mods = scan_mods(root.path());
        let mut badges = collect_updates(&mods, offers("2.7.0-beta.1"));
        badges.insert("Unrelated".into(), badges["Automate"].clone());
        let check = NexusCheck::capture(&mods, "Farm", "Automate", 1063, &badges).unwrap();
        let mut delayed = badges.clone();
        for map in [&mut badges, &mut delayed] {
            assert!(check.reconcile(&mods, "Farm", "Automate", "2.6.1", map));
            assert!(!map.contains_key("Automate"));
            assert!(map.contains_key("Unrelated"));
        }
        let mut newer = collect_updates(&mods, offers("2.7.0"));
        assert!(!check.reconcile(&mods, "Farm", "Automate", "2.6.1", &mut newer));
        assert_eq!(newer["Automate"].latest_version, "2.7.0");
    }

    #[test]
    fn manual_current_result_rejects_stale_ambiguous_or_unrelated_sources() {
        let root = library();
        write_mod(&root, "Automate", "2.6.1", "Pathoschild.Automate");
        let mods = scan_mods(root.path());
        let mut badges = collect_updates(&mods, offers("2.7.0"));
        let check = NexusCheck::capture(&mods, "Farm", "Automate", 1063, &badges).unwrap();
        assert!(!check.reconcile(&mods, "Other", "Automate", "2.6.1", &mut badges));
        assert!(!check.reconcile(&mods, "Farm", "Automate", "2.6.0", &mut badges));
        let mut changed = mods.clone();
        changed[0].path.push("another-library");
        assert!(!check.reconcile(&changed, "Farm", "Automate", "2.6.1", &mut badges));
        changed = mods.clone();
        changed[0].unique_ids[0] = "Replacement".into();
        assert!(!check.reconcile(&changed, "Farm", "Automate", "2.6.1", &mut badges));
        changed = mods.clone();
        changed.push(mods[0].clone());
        assert!(!check.reconcile(&changed, "Farm", "Automate", "2.6.1", &mut badges));
        for url in ["https://www.nexusmods.com/stardewvalley/mods/10630", "https://example.org/another-source", ""] {
            badges.get_mut("Automate").unwrap().url = url.to_owned();
            let other = NexusCheck::capture(&mods, "Farm", "Automate", 1063, &badges).unwrap();
            assert!(!other.reconcile(&mods, "Farm", "Automate", "2.6.1", &mut badges));
            assert!(badges.contains_key("Automate"));
        }
    }

    #[test]
    fn library_rescan_and_late_responses_drop_stale_badges() {
        let root = library();
        let uid = "Pathoschild.Automate";
        write_mod(&root, "Custom folder", "2.5.0", uid);
        let old_snapshot = scan_mods(root.path());
        for (installed, id, expected) in [
            ("2.6.0", uid, true),
            ("v2.6.1+linux", uid, false),
            ("2.7.0", uid, false),
            ("1.0.0", "Other.Mod", false),
        ] {
            let mut updates = collect_updates(&old_snapshot, offers("2.6.1"));
            write_mod(&root, "Custom folder", installed, id);
            retain_applicable_updates(&mut updates, &scan_mods(root.path()));
            assert_eq!(updates.contains_key("Custom folder"), expected);
        }
        let mut removed = collect_updates(&old_snapshot, offers("2.6.1"));
        retain_applicable_updates(&mut removed, &[]);
        assert!(removed.is_empty());
    }

    #[test]
    fn runtime_log_alert_expires_when_library_is_updated_but_errors_do_not() {
        use crate::smapi_log::{parse_log_line, RuntimeModStatus};
        let root = library();
        let mut status = RuntimeModStatus::default();
        status.ingest(&parse_log_line("[22:10:14 ALERT SMAPI] You can update 1 mod:"));
        for v in ["2.6.1", "v2.6.1+build", "2.6.0", "invalid"] {
            assert!(status.ingest(&parse_log_line(&format!(
                "[22:10:14 ALERT SMAPI]    Automate 2.6.1 -> {v}: https://example.org"
            ))).is_none());
        }
        let mut alert = status.ingest(&parse_log_line(
            "[22:10:14 ALERT SMAPI]    Automate v2.6.0 -> 2.6.1: https://www.nexusmods.com/stardewvalley/mods/1063"
        )).unwrap();
        write_mod(&root, "Custom", "2.6.0", "Pathoschild.Automate");
        alert.resolve_installed_update(&scan_mods(root.path()));
        assert!(!alert.resolved);
        write_mod(&root, "Custom", "2.6.1", "Pathoschild.Automate");
        alert.resolve_installed_update(&scan_mods(root.path()));
        assert!(alert.resolved);
        let mut error = status.ingest(&parse_log_line(
            "[22:10:15 ERROR SMAPI] Automate 2.6.1 because it's no longer compatible."
        )).unwrap();
        error.resolve_installed_update(&scan_mods(root.path()));
        assert!(!error.resolved);
    }
}
