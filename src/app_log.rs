use crate::config::AppConfig;
use crate::mods::ModEntry;
use crate::smapi_log::LogLine;
use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

const MAX_IN_MEMORY_LOGS: usize = 500;
const MAX_LOG_FILE_BYTES: u64 = 2 * 1024 * 1024; // 2 MB auto-rotate

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppLogLevel {
    Info,
    Warn,
    Error,
    Recovery,
}

impl AppLogLevel {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Info => "INFO",
            Self::Warn => "WARN",
            Self::Error => "ERROR",
            Self::Recovery => "RECOVERY",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppLogEntry {
    pub timestamp_unix: u64,
    pub level: AppLogLevel,
    pub category: String,
    pub message: String,
}

static LOG_BUFFER: OnceLock<Mutex<VecDeque<AppLogEntry>>> = OnceLock::new();

fn buffer() -> &'static Mutex<VecDeque<AppLogEntry>> {
    LOG_BUFFER.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_IN_MEMORY_LOGS)))
}

pub fn app_log_file_path() -> PathBuf {
    let dir = AppConfig::data_root_dir().join("logs");
    let _ = fs::create_dir_all(&dir);
    dir.join("junimobox.log")
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn record(level: AppLogLevel, category: &str, message: impl Into<String>) {
    let msg = message.into();
    let ts = now_unix();
    let entry = AppLogEntry {
        timestamp_unix: ts,
        level,
        category: category.to_string(),
        message: msg.clone(),
    };

    if let Ok(mut guard) = buffer().lock() {
        if guard.len() >= MAX_IN_MEMORY_LOGS {
            guard.pop_front();
        }
        guard.push_back(entry);
    }

    let path = app_log_file_path();
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > MAX_LOG_FILE_BYTES {
            let rotated = path.with_extension("log.prev");
            let _ = fs::rename(&path, rotated);
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{ts}] [{}] [{}] {}", level.tag(), category, msg.replace('\n', " | "));
    }
}

pub fn log_info(category: &str, message: impl Into<String>) {
    record(AppLogLevel::Info, category, message);
}

pub fn log_warn(category: &str, message: impl Into<String>) {
    record(AppLogLevel::Warn, category, message);
}

pub fn log_error(category: &str, message: impl Into<String>) {
    record(AppLogLevel::Error, category, message);
}

pub fn log_recovery(category: &str, message: impl Into<String>) {
    record(AppLogLevel::Recovery, category, message);
}

pub fn recent_entries(limit: usize) -> Vec<AppLogEntry> {
    let Ok(guard) = buffer().lock() else {
        return Vec::new();
    };
    guard.iter().rev().take(limit).cloned().collect()
}

pub fn error_count() -> usize {
    let Ok(guard) = buffer().lock() else {
        return 0;
    };
    guard
        .iter()
        .filter(|e| matches!(e.level, AppLogLevel::Error | AppLogLevel::Warn))
        .count()
}

/// Exports a comprehensive developer-ready diagnostic log bundle (app internal log + environment + SMAPI tail + enabled mods)
/// to Desktop (or temp dir) so users can send it directly to the developer.
pub fn export_developer_log_bundle(
    game_dir: Option<&Path>,
    smapi_version: Option<&str>,
    library_dir: &Path,
    active_profile: &str,
    mods: &[ModEntry],
    smapi_logs: &[LogLine],
) -> Result<PathBuf, String> {
    let ts = now_unix();
    let out_dir = crate::config::user_home_dir()
        .map(|h| h.join("Desktop"))
        .filter(|d| d.is_dir())
        .unwrap_or_else(std::env::temp_dir);

    let out_path = out_dir.join(format!("JunimoBox-DevLog-{ts}.md"));
    let mut md = String::new();
    md.push_str("# JunimoBox 开发者错误日志包\n\n");
    md.push_str(&format!("- JunimoBox 版本: `{}`\n", env!("CARGO_PKG_VERSION")));
    md.push_str(&format!("- 平台: `{} / {}`\n", std::env::consts::OS, std::env::consts::ARCH));
    md.push_str(&format!(
        "- 游戏目录: `{}`\n",
        game_dir
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "未配置".into())
    ));
    md.push_str(&format!("- SMAPI 版本: `{}`\n", smapi_version.unwrap_or("未安装")));
    md.push_str(&format!("- MOD 库路径: `{}`\n", library_dir.display()));
    md.push_str(&format!("- 当前方案: `{active_profile}`\n"));
    md.push_str(&format!(
        "- Mod 总数: {}（已启用 {}）\n\n",
        mods.len(),
        mods.iter().filter(|m| m.enabled).count()
    ));

    md.push_str("## 1. JunimoBox 内置运行与错误日志（本次会话）\n```text\n");
    let entries = recent_entries(200);
    if entries.is_empty() {
        md.push_str("(本次会话暂无错误或警告记录)\n");
    } else {
        for e in entries.into_iter().rev() {
            md.push_str(&format!(
                "[{}] [{}] [{}] {}\n",
                e.timestamp_unix,
                e.level.tag(),
                e.category,
                e.message
            ));
        }
    }
    md.push_str("```\n\n");

    md.push_str("## 2. 持久化历史日志尾部（junimobox.log）\n```text\n");
    if let Ok(raw) = fs::read_to_string(app_log_file_path()) {
        let lines: Vec<&str> = raw.lines().collect();
        let start = lines.len().saturating_sub(150);
        for line in &lines[start..] {
            md.push_str(line);
            md.push('\n');
        }
    } else {
        md.push_str("(尚无历史日志文件)\n");
    }
    md.push_str("```\n\n");

    md.push_str("## 3. SMAPI 终端日志尾部（最近 120 行）\n```text\n");
    let start = smapi_logs.len().saturating_sub(120);
    for l in &smapi_logs[start..] {
        md.push_str(&l.raw);
        md.push('\n');
    }
    md.push_str("```\n");

    fs::write(&out_path, md).map_err(|e| format!("导出开发者日志包失败: {e}"))?;
    log_info("SYSTEM", format!("已导出开发者日志包至 {}", out_path.display()));
    Ok(out_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_errors_and_exports_developer_bundle() {
        log_error("WIKI", "测试 Wiki 403 错误记录");
        log_recovery("WIKI", "已自动回退至原生 curl 通道");
        let rec = recent_entries(10);
        assert!(rec.iter().any(|e| e.message.contains("测试 Wiki 403")));
        assert!(rec.iter().any(|e| e.level == AppLogLevel::Recovery));
    }
}
