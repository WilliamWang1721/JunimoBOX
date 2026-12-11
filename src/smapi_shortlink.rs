use crate::config::user_home_dir;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, SystemTime};

const SMAPI_LOG_ENDPOINT: &str = "https://smapi.io/log";
const USER_AGENT: &str = "JunimoBox/3.4 (SMAPI Log Shortlink Client)";
/// Cap uploaded log payload at 12 MB (keeping the newest tail) so giant modpack crash loops never OOM or hit HTTP 413.
const MAX_LOG_UPLOAD_BYTES: u64 = 12 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct ShortlinkResult {
    pub url: String,
    pub source_label: String,
    pub bytes_uploaded: usize,
}

/// Locate the official SMAPI ErrorLogs directory on macOS, Linux, and Windows (Steam/GOG/Xbox).
pub fn find_smapi_error_logs_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
            dirs.push(appdata.join("StardewValley").join("ErrorLogs"));
        }
        if let Some(local) = std::env::var_os("LOCALAPPDATA").map(PathBuf::from) {
            dirs.push(
                local
                    .join("Packages")
                    .join("ConcernedApe.StardewValleyPC_0c8vynj4cqe4e")
                    .join("LocalCache")
                    .join("Roaming")
                    .join("StardewValley")
                    .join("ErrorLogs"),
            );
        }
    }
    if let Some(home) = user_home_dir() {
        dirs.push(home.join(".config").join("StardewValley").join("ErrorLogs"));
    }
    dirs
}

/// Find the best local SMAPI log file: `SMAPI-crash.txt` (if newer/recent) else `SMAPI-latest.txt`.
pub fn find_best_local_smapi_log() -> Option<PathBuf> {
    let mut candidates: Vec<(PathBuf, SystemTime)> = Vec::new();
    for dir in find_smapi_error_logs_dirs() {
        for name in ["SMAPI-crash.txt", "SMAPI-latest.txt"] {
            let p = dir.join(name);
            if p.is_file() {
                let mtime = p
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                candidates.push((p, mtime));
            }
        }
    }
    // Prefer the most recently modified log file (crash or latest)
    candidates.sort_by_key(|a| std::cmp::Reverse(a.1));
    candidates.into_iter().next().map(|(p, _)| p)
}

/// Safely read up to `MAX_LOG_UPLOAD_BYTES` from the tail of a log file (handles huge crash logs without OOM).
pub fn read_log_tail_bounded(path: &Path, max_bytes: u64) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| format!("无法读取日志文件: {e}"))?;
    let len = file
        .metadata()
        .map_err(|e| format!("无法获取日志文件大小: {e}"))?
        .len();
    if len == 0 {
        return Err("SMAPI 日志文件为空".to_string());
    }
    let mut buf = Vec::new();
    if len > max_bytes {
        file.seek(SeekFrom::Start(len - max_bytes))
            .map_err(|e| format!("定位日志尾部失败: {e}"))?;
        file.take(max_bytes)
            .read_to_end(&mut buf)
            .map_err(|e| format!("读取日志尾部失败: {e}"))?;
        let text = String::from_utf8_lossy(&buf);
        // Drop potentially partial first line after seek
        let clean = text
            .find('\n')
            .map(|i| &text[i + 1..])
            .unwrap_or(&text);
        Ok(format!(
            "[JunimoBox: 日志体积超过 {} MB，已自动截取最新尾部上传]\n{}",
            max_bytes / (1024 * 1024),
            clean
        ))
    } else {
        file.take(max_bytes)
            .read_to_end(&mut buf)
            .map_err(|e| format!("读取日志失败: {e}"))?;
        Ok(String::from_utf8_lossy(&buf).into_owned())
    }
}

/// Extract the final `https://smapi.io/log/<id>` URL from a Location header or redirected URL.
pub fn normalize_smapi_shortlink(location_or_url: &str) -> Option<String> {
    let trimmed = location_or_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    let full = if trimmed.starts_with("https://smapi.io/log/") {
        trimmed.to_string()
    } else if trimmed.starts_with("http://smapi.io/log/") {
        trimmed.replacen("http://", "https://", 1)
    } else {
        let rest = trimmed.strip_prefix("/log/")?;
        format!("https://smapi.io/log/{rest}")
    };
    // Ensure there is an actual log ID after `/log/`
    let id_part = full
        .strip_prefix("https://smapi.io/log/")?
        .split(['?', '#'])
        .next()
        .unwrap_or_default();
    if id_part.len() >= 6 && id_part.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        Some(format!("https://smapi.io/log/{id_part}"))
    } else {
        None
    }
}

/// Upload raw SMAPI log text directly to `https://smapi.io/log` and return the official shortlink.
pub fn upload_log_to_smapi(log_text: &str, source_label: String) -> Result<ShortlinkResult, String> {
    let trimmed = log_text.trim();
    if trimmed.is_empty() {
        return Err("没有可上传的 SMAPI 日志内容（请先启动过一次游戏或确认 ErrorLogs 存在）".into());
    }

    // Use redirects(0) to grab the 302 Location header in 1 fast round-trip without downloading the full HTML page!
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(30))
        .redirects(0)
        .user_agent(USER_AGENT)
        .build();

    let resp = agent
        .post(SMAPI_LOG_ENDPOINT)
        .set("Accept", "text/html,application/xhtml+xml")
        .send_form(&[("input", trimmed)]);

    match resp {
        Ok(r) => {
            if let Some(loc) = r.header("location") {
                if let Some(url) = normalize_smapi_shortlink(loc) {
                    return Ok(ShortlinkResult {
                        url,
                        source_label,
                        bytes_uploaded: trimmed.len(),
                    });
                }
            }
            if let Some(url) = normalize_smapi_shortlink(r.get_url()) {
                return Ok(ShortlinkResult {
                    url,
                    source_label,
                    bytes_uploaded: trimmed.len(),
                });
            }
            Err(format!(
                "smapi.io 返回状态 {}，未能提取短链（请确认日志为完整 SMAPI 日志格式）",
                r.status()
            ))
        }
        Err(ureq::Error::Status(code, r)) => {
            if (300..400).contains(&code) {
                if let Some(loc) = r.header("location") {
                    if let Some(url) = normalize_smapi_shortlink(loc) {
                        return Ok(ShortlinkResult {
                            url,
                            source_label,
                            bytes_uploaded: trimmed.len(),
                        });
                    }
                }
            }
            Err(format!("smapi.io 拒绝上传（HTTP {code}），请稍后重试"))
        }
        Err(ureq::Error::Transport(e)) => Err(format!("连接 smapi.io 失败: {e}")),
    }
}

/// Spawn a non-blocking background thread to locate local SMAPI log (or fallback console buffer) and generate a shortlink.
pub fn spawn_generate_smapi_shortlink(
    fallback_console_text: String,
) -> Receiver<Result<ShortlinkResult, String>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let res = if let Some(path) = find_best_local_smapi_log() {
            let label = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "SMAPI-latest.txt".into());
            match read_log_tail_bounded(&path, MAX_LOG_UPLOAD_BYTES) {
                Ok(content) => upload_log_to_smapi(&content, label),
                Err(e) => {
                    if !fallback_console_text.trim().is_empty() {
                        upload_log_to_smapi(&fallback_console_text, "内置终端日志".into())
                    } else {
                        Err(e)
                    }
                }
            }
        } else if !fallback_console_text.trim().is_empty() {
            upload_log_to_smapi(&fallback_console_text, "内置终端日志".into())
        } else {
            Err("未在 ErrorLogs 目录找到 SMAPI-latest.txt / SMAPI-crash.txt，且当前终端无日志".into())
        };
        let _ = tx.send(res);
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_smapi_shortlink_variants() {
        assert_eq!(
            normalize_smapi_shortlink("/log/a1b2c3d4e5f64789a0b1c2d3e4f5a6b7"),
            Some("https://smapi.io/log/a1b2c3d4e5f64789a0b1c2d3e4f5a6b7".into())
        );
        assert_eq!(
            normalize_smapi_shortlink("https://smapi.io/log/abc12345?raw=1"),
            Some("https://smapi.io/log/abc12345".into())
        );
        assert_eq!(normalize_smapi_shortlink("https://smapi.io/log"), None);
        assert_eq!(normalize_smapi_shortlink("https://evil.example/log/abc12345"), None);
    }

    #[test]
    fn bounded_log_tail_reads_safely() {
        let tmp = std::env::temp_dir().join("junimobox_test_smapi_log.txt");
        let content = "line1\nline2\nline3\nline4\n";
        fs::write(&tmp, content).unwrap();
        let full = read_log_tail_bounded(&tmp, 1024).unwrap();
        assert_eq!(full, content);
        let tail = read_log_tail_bounded(&tmp, 14).unwrap();
        assert!(tail.contains("line4"));
        let _ = fs::remove_file(&tmp);
    }
}
