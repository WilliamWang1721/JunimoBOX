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

/// Injects or removes the bundled MIT `SinZ.Profiler` mod in the active isolated Mods directory.
pub fn ensure_profiler_injected(isolated_mods_dir: &Path, enabled: bool) -> Result<(), String> {
    ensure_embedded_mod(isolated_mods_dir, "Profiler", "JunimoBoxProfiler", "Profiler.dll", enabled)
}

/// Injects or removes the bundled MIT `Pathoschild.DebugMode` mod in the active isolated Mods directory.
pub fn ensure_debug_mode_injected(isolated_mods_dir: &Path, enabled: bool) -> Result<(), String> {
    ensure_embedded_mod(isolated_mods_dir, "DebugMode", "JunimoBoxDebugMode", "DebugMode.dll", enabled)
}

fn ensure_embedded_mod(
    isolated_mods_dir: &Path,
    resource_subdir: &str,
    target_folder: &str,
    expected_dll: &str,
    enabled: bool,
) -> Result<(), String> {
    let dest = isolated_mods_dir.join(target_folder);
    if !enabled {
        if dest.exists() {
            let _ = fs::remove_dir_all(&dest);
        }
        return Ok(());
    }
    let Some(src) = locate_embedded_mod_dir(resource_subdir, expected_dll) else {
        return Ok(());
    };
    fs::create_dir_all(&dest).map_err(|e| format!("创建内置模块目录失败: {e}"))?;
    copy_dir_recursive(&src, &dest)?;
    Ok(())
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
        .find(|p| p.join("manifest.json").is_file() && p.join(expected_dll).is_file())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    copy_dir_recursive_depth(src, dst, 0)
}

fn copy_dir_recursive_depth(src: &Path, dst: &Path, depth: usize) -> Result<(), String> {
    if depth > 64 {
        return Ok(());
    }
    let entries = fs::read_dir(src).map_err(|e| format!("读取内置模块失败: {e}"))?;
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let p = entry.path();
        let out = dst.join(entry.file_name());
        if ft.is_dir() {
            fs::create_dir_all(&out).map_err(|e| format!("创建子目录失败: {e}"))?;
            copy_dir_recursive_depth(&p, &out, depth + 1)?;
        } else if ft.is_file() {
            let _ = fs::copy(&p, &out);
        }
    }
    Ok(())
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
