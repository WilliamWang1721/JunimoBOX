use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// Aggregates per-mod performance timing telemetry emitted by the embedded MIT `SinZ.Profiler` mod
/// (parsing `[RawMetrics]`, `[RawWaterfall]`, and `[<ms>][Fast/Slow]` stage lines from SMAPI logs).
#[derive(Debug, Default, Clone)]
pub struct ModProfilerData {
    /// Cumulative milliseconds spent per ModId (or Mod display name)
    pub mod_ms: HashMap<String, f64>,
    /// Stage milestones captured by Profiler's PlayerLogger (label -> elapsed ms)
    pub stages: Vec<(String, f64)>,
    /// Recent Debug Mode / Profiler diagnostic lines for technical reports
    pub debug_notes: Vec<String>,
    pub profiler_detected: bool,
    /// Files staged for the last successful launch, not proof SMAPI loaded the mod.
    pub debug_mode_injected: bool,
    /// Fallback wall-clock milliseconds attributed via SMAPI [HH:MM:SS] log timestamps
    pub smapi_wall_ms: HashMap<String, f64>,
    last_log_secs: Option<f64>,
    last_log_mod: Option<String>,
}

impl ModProfilerData {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn ingest_log_line(&mut self, raw: &str) {
        if raw.contains("[Debug Mode]")
            && self.debug_notes.len() < 120 {
                self.debug_notes.push(raw.to_string());
            }

        if let Some(idx) = raw.find("[RawMetrics]") {
            self.profiler_detected = true;
            let json_str = raw[idx + "[RawMetrics]".len()..].trim();
            if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(json_str) {
                for item in arr {
                    let mod_id = item
                        .get("ModId")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    let val = item.get("Value").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    if !mod_id.is_empty() && val > 0.0 && !mod_id.eq_ignore_ascii_case("SinZ.Profiler") {
                        *self.mod_ms.entry(mod_id.to_string()).or_insert(0.0) += val;
                    }
                }
            }
            return;
        }

        if let Some(idx) = raw.find("[RawWaterfall]") {
            self.profiler_detected = true;
            let json_str = raw[idx + "[RawWaterfall]".len()..].trim();
            if let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(json_str) {
                for item in arr {
                    let mod_id = item
                        .get("ModId")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    let dur = item
                        .get("Duration")
                        .or_else(|| item.get("Value"))
                        .and_then(|v| v.as_f64())
                        .unwrap_or(0.0);
                    if !mod_id.is_empty() && dur > 0.0 && !mod_id.eq_ignore_ascii_case("SinZ.Profiler") {
                        *self.mod_ms.entry(mod_id.to_string()).or_insert(0.0) += dur;
                    }
                }
            }
            return;
        }

        // Fallback real-time timing: parse SMAPI `[HH:MM:SS INFO  ModName]` wall-clock intervals
        // so Mod timing analytics ALWAYS work even when SinZ.Profiler DLL is not compiled/loaded!
        if raw.starts_with('[') && raw.len() > 16 {
            if let Some(close_br) = raw.find(']') {
                let header = &raw[1..close_br];
                let mut parts = header.split_whitespace();
                if let (Some(hms), Some(_lvl)) = (parts.next(), parts.next()) {
                    let mod_name: String = parts.collect::<Vec<_>>().join(" ");
                    if let Some(secs) = parse_hms_seconds(hms) {
                        if let (Some(prev_s), Some(prev_mod)) = (self.last_log_secs, self.last_log_mod.as_deref()) {
                            let delta_ms = (secs - prev_s) * 1000.0;
                            if delta_ms > 0.0 && delta_ms < 60_000.0 && !prev_mod.eq_ignore_ascii_case("SMAPI") && !prev_mod.is_empty() {
                                *self.smapi_wall_ms.entry(prev_mod.to_string()).or_insert(0.0) += delta_ms;
                            }
                        }
                        self.last_log_secs = Some(secs);
                        self.last_log_mod = if mod_name.is_empty() { None } else { Some(mod_name) };
                    }
                }
            }
        }

        // Parse PlayerLogger stage milestones: `[Profiler] [8,842.78][Slow] Game Launched`
        if raw.contains("[Profiler]") && (raw.contains("][Slow]") || raw.contains("][Fast]")) {
            self.profiler_detected = true;
            if let Some(tag_pos) = raw.find("][Slow]").or_else(|| raw.find("][Fast]")) {
                let before = &raw[..tag_pos];
                if let Some(open_b) = before.rfind('[') {
                    let num_str = before[open_b + 1..].replace(',', "");
                    if let Ok(ms) = num_str.trim().parse::<f64>() {
                        let rest = raw[tag_pos + 7..].trim();
                        if !rest.is_empty() && self.stages.len() < 40 {
                            self.stages.push((rest.to_string(), ms));
                        }
                    }
                }
            }
        }
    }

    /// Returns Top-N slowest mods sorted descending by total milliseconds.
    pub fn top_mods(&self, limit: usize) -> Vec<(String, f64)> {
        let mut rows: Vec<(String, f64)> = self
            .mod_ms
            .iter()
            .filter(|(_, &ms)| ms > 0.05)
            .map(|(k, &v)| (k.clone(), v))
            .collect();
        rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        rows.truncate(limit);
        rows
    }

}

/// Profiler's SMAPI timestamp fallback still works without the optional DLL.
pub fn ensure_profiler_injected(isolated_mods_dir: &Path, enabled: bool) -> Result<(), String> {
    let dest = isolated_mods_dir.join("JunimoBoxProfiler");
    if !enabled {
        return remove_embedded_mod(&dest);
    }
    if let Some(src) = locate_embedded_mod_dir("Profiler", "Profiler.dll") {
        crate::util::copy_dir_recursive(&src, &dest)?;
    }
    Ok(())
}

fn remove_embedded_mod(dest: &Path) -> Result<(), String> {
    match fs::remove_dir_all(dest) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("{}: {err}", dest.display())),
    }
}

pub fn debug_mode_available() -> bool {
    locate_embedded_mod_dir("DebugMode", "DebugMode.dll").is_some()
}

pub fn debug_mode_unavailable_message() -> String {
    crate::i18n::localize_str("缺少 DebugMode.dll 或 manifest.json，无法启用调试模式。").into_owned()
}

/// An opt-in Debug Mode has no fallback: never report a missing bundle as installed.
pub fn ensure_debug_mode_injected(isolated_mods_dir: &Path, enabled: bool) -> Result<(), String> {
    ensure_debug_mode_from(isolated_mods_dir, enabled, || {
        locate_embedded_mod_dir("DebugMode", "DebugMode.dll")
    })
}

fn ensure_debug_mode_from(
    isolated_mods_dir: &Path,
    enabled: bool,
    locate: impl FnOnce() -> Option<PathBuf>,
) -> Result<(), String> {
    let dest = isolated_mods_dir.join("JunimoBoxDebugMode");
    if !enabled {
        return remove_embedded_mod(&dest);
    }
    let src = locate().ok_or_else(debug_mode_unavailable_message)?;
    crate::mods::install_folder_as(&src, isolated_mods_dir, "JunimoBoxDebugMode", false, |staged| {
        // Never count a DLL left by a previous launch as part of the new bundle.
        if !embedded_files_present(staged, "DebugMode.dll") {
            return Err(debug_mode_unavailable_message());
        }
        Ok(())
    })?;
    Ok(())
}

/// On an unexpected setup failure, keep a prior injection (including player
/// settings) outside Mods. This is not the explicit "disable and remove" path.
pub fn preserve_stale_debug_mode(mods: &Path) -> Result<Option<PathBuf>, String> {
    let old = mods.join("JunimoBoxDebugMode");
    match fs::symlink_metadata(&old) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(format!("{}: {err}", old.display())),
        Ok(meta) if !meta.is_dir() || crate::util::is_symlink_or_reparse_point(&meta) => {
            return Err(format!("{}: expected a regular directory", old.display()));
        }
        Ok(_) => {}
    }
    let backup = mods.with_file_name(format!(
        "DebugMode-backup-{}-{}-{}",
        crate::util::now_unix_secs(), std::process::id(), crate::util::next_unique_seq()
    ));
    fs::create_dir(&backup).map_err(|err| format!("{}: {err}", backup.display()))?;
    let saved = backup.join("JunimoBoxDebugMode");
    if let Err(err) = fs::rename(&old, &saved) {
        let _ = fs::remove_dir(backup);
        return Err(format!("{}: {err}", old.display()));
    }
    Ok(Some(saved))
}

fn embedded_files_present(dir: &Path, dll: &str) -> bool {
    ["manifest.json", dll].iter().all(|name| {
        fs::symlink_metadata(dir.join(name)).is_ok_and(|meta| {
            meta.is_file() && meta.len() > 0 && !crate::util::is_symlink_or_reparse_point(&meta)
        })
    })
}

fn locate_embedded_mod_dir(resource_subdir: &str, expected_dll: &str) -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("../Resources").join(resource_subdir));
            candidates.push(dir.join(resource_subdir));
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd.join("embedded_mods").join(resource_subdir).join("bin/Release/net6.0"));
        candidates.push(cwd.join("embedded_mods").join(resource_subdir));
    }
    candidates
        .into_iter()
        .find(|p| embedded_files_present(p, expected_dll))
}

fn parse_hms_seconds(hms: &str) -> Option<f64> {
    let mut it = hms.split(':');
    let h: f64 = it.next()?.parse().ok()?;
    let m: f64 = it.next()?.parse().ok()?;
    let s: f64 = it.next()?.parse().ok()?;
    Some(h * 3600.0 + m * 60.0 + s)
}

impl ModProfilerData {
    /// Returns ranked (mod_name, score_ms, source_label) preferring:
    /// 1. Exact `SinZ.Profiler` metrics (ms)
    /// 2. Live SMAPI `[HH:MM:SS]` wall-clock interval timing (ms)
    pub fn best_live_metrics(&self, limit: usize) -> (Vec<(String, f64)>, &'static str) {
        let prof = self.top_mods(limit);
        if !prof.is_empty() {
            return (prof, "Profiler 实测");
        }
        let mut wall: Vec<(String, f64)> = self
            .smapi_wall_ms
            .iter()
            .map(|(k, v)| (k.clone(), *v))
            .collect();
        wall.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        wall.truncate(limit);
        (wall, "SMAPI 时间戳实测")
    }
}

/// Static load-weight analyzer for enabled Mods (disk asset size + content.json weight),
/// ensuring the Mod Performance Analysis card ALWAYS provides real actionable ranking.
pub fn estimate_mod_load_weights(mods: &[crate::mods::ModEntry], limit: usize) -> Vec<(String, f64)> {
    let mut rows: Vec<(String, f64)> = mods
        .iter()
        .filter(|m| m.enabled && !crate::mods::is_smapi_builtin_mod(m))
        .map(|m| {
            let bytes = quick_dir_bytes(&m.path, 0);
            let mb = (bytes as f64) / (1024.0 * 1024.0);
            let cp_bonus = if m.path.join("content.json").is_file() { 0.8 } else { 0.3 };
            (m.name.clone(), (mb + cp_bonus).max(0.1))
        })
        .collect();
    rows.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    rows.truncate(limit);
    rows
}

fn quick_dir_bytes(dir: &Path, depth: u8) -> u64 {
    if depth > 3 {
        return 0;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let mut sum = 0u64;
    for e in entries.flatten().take(120) {
        let p = e.path();
        if let Ok(meta) = fs::symlink_metadata(&p) {
            if meta.is_file() {
                sum = sum.saturating_add(meta.len());
            } else if meta.is_dir() {
                sum = sum.saturating_add(quick_dir_bytes(&p, depth + 1));
            }
        }
    }
    sum
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::{unique_temp_path, TempPathGuard};

    fn fixture() -> TempPathGuard {
        let root = TempPathGuard::new(unique_temp_path("junimobox_debug_mode", ""));
        fs::create_dir(root.path()).unwrap();
        root
    }

    #[test]
    fn missing_debug_mode_bundle_is_not_a_successful_injection() {
        let root = fixture();
        let err = ensure_debug_mode_from(root.path(), true, || None).unwrap_err();
        assert!(err.contains("DebugMode.dll") && err.contains("manifest.json"));
        assert!(!root.path().join("JunimoBoxDebugMode").exists());
    }

    #[test]
    fn debug_mode_requires_both_files_and_checks_the_copy() {
        let root = fixture();
        let src = root.path().join("DebugMode");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("manifest.json"), b"{}").unwrap();
        assert!(!embedded_files_present(&src, "DebugMode.dll"));
        // Simulate a DLL disappearing between discovery and copy.
        assert!(ensure_debug_mode_from(root.path(), true, || Some(src.clone())).is_err());
        fs::write(src.join("DebugMode.dll"), b"").unwrap();
        assert!(!embedded_files_present(&src, "DebugMode.dll"));
        fs::write(src.join("DebugMode.dll"), b"fixture").unwrap();
        assert!(embedded_files_present(&src, "DebugMode.dll"));
        ensure_debug_mode_from(root.path(), true, || Some(src.clone())).unwrap();
        let dest = root.path().join("JunimoBoxDebugMode");
        assert_eq!(fs::read(dest.join("DebugMode.dll")).unwrap(), b"fixture");
        assert_eq!(fs::read(dest.join("manifest.json")).unwrap(), b"{}");
        fs::remove_file(src.join("manifest.json")).unwrap();
        assert!(!embedded_files_present(&src, "DebugMode.dll"));
    }

    #[test]
    fn stale_debug_mode_files_never_satisfy_a_new_bundle() {
        let root = fixture();
        let src = root.path().join("DebugMode");
        let dest = root.path().join("JunimoBoxDebugMode");
        fs::create_dir(&src).unwrap();
        fs::create_dir(&dest).unwrap();
        fs::write(src.join("manifest.json"), b"new").unwrap();
        fs::write(dest.join("manifest.json"), b"old").unwrap();
        fs::write(dest.join("DebugMode.dll"), b"old DLL").unwrap();
        fs::write(dest.join("config.json"), b"custom").unwrap();
        let result = ensure_debug_mode_from(root.path(), true, || Some(src.clone()));
        assert!(result.unwrap_err().contains("DebugMode.dll"));
        assert_eq!(fs::read(dest.join("manifest.json")).unwrap(), b"old");
        assert_eq!(fs::read(dest.join("DebugMode.dll")).unwrap(), b"old DLL");
        fs::write(src.join("DebugMode.dll"), b"new DLL").unwrap();
        ensure_debug_mode_from(root.path(), true, || Some(src)).unwrap();
        assert_eq!(fs::read(dest.join("DebugMode.dll")).unwrap(), b"new DLL");
        assert_eq!(fs::read(dest.join("config.json")).unwrap(), b"custom");
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 2);
    }

    #[test]
    fn fallback_preserves_stale_injection_and_config_outside_mods() {
        let root = fixture();
        let mods = root.path().join("Mods");
        let dest = mods.join("JunimoBoxDebugMode");
        fs::create_dir_all(&dest).unwrap();
        fs::write(dest.join("DebugMode.dll"), b"old DLL").unwrap();
        fs::write(dest.join("config.json"), b"custom").unwrap();
        let saved = preserve_stale_debug_mode(&mods).unwrap().unwrap();
        assert!(!dest.exists() && !saved.starts_with(&mods));
        assert_eq!(fs::read(saved.join("config.json")).unwrap(), b"custom");
        assert_eq!(fs::read(saved.join("DebugMode.dll")).unwrap(), b"old DLL");
        assert_eq!(preserve_stale_debug_mode(&mods).unwrap(), None);
    }

    #[test]
    fn debug_mode_disable_cleans_stale_files_without_a_bundle_and_is_idempotent() {
        let root = fixture();
        let dest = root.path().join("JunimoBoxDebugMode");
        fs::create_dir(&dest).unwrap();
        fs::write(dest.join("DebugMode.dll"), b"stale").unwrap();
        ensure_debug_mode_injected(root.path(), false).unwrap();
        assert!(!dest.exists());
        ensure_debug_mode_injected(root.path(), false).unwrap();
    }

    #[test]
    fn debug_mode_copy_and_cleanup_errors_are_not_hidden() {
        let root = fixture();
        let dest = root.path().join("JunimoBoxDebugMode");
        fs::write(&dest, b"keep").unwrap();
        assert!(ensure_debug_mode_from(root.path(), true, || Some(root.path().into())).is_err());
        assert!(preserve_stale_debug_mode(root.path()).is_err());
        assert!(ensure_debug_mode_injected(root.path(), false).is_err());
        assert_eq!(fs::read(dest).unwrap(), b"keep");
    }
}
