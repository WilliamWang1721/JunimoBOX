use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub const APP_USER_AGENT: &str = concat!("JunimoBox/", env!("CARGO_PKG_VERSION"));

static UNIQUE_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn next_unique_seq() -> u64 {
    UNIQUE_SEQ.fetch_add(1, Ordering::Relaxed)
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn unique_temp_path(prefix: &str, suffix: &str) -> PathBuf {
    let pid = std::process::id();
    let seq = next_unique_seq();
    let name = if suffix.is_empty() {
        format!("{prefix}_{pid}_{seq}")
    } else if suffix.starts_with('.') {
        format!("{prefix}_{pid}_{seq}{suffix}")
    } else {
        format!("{prefix}_{pid}_{seq}.{suffix}")
    };
    std::env::temp_dir().join(name)
}

pub struct TempPathGuard {
    path: PathBuf,
    active: bool,
}

impl TempPathGuard {
    pub fn new(path: PathBuf) -> Self {
        Self { path, active: true }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn disarm(&mut self) {
        self.active = false;
    }
}

impl Drop for TempPathGuard {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        if let Ok(meta) = fs::symlink_metadata(&self.path) {
            if meta.is_dir() && !is_symlink_or_reparse_point(&meta) {
                let _ = fs::remove_dir_all(&self.path);
            } else if meta.is_dir() {
                let _ = fs::remove_dir(&self.path);
            } else {
                let _ = fs::remove_file(&self.path);
            }
        }
    }
}

pub fn is_symlink_or_reparse_point(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return true;
        }
    }
    false
}

pub fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    copy_dir_recursive_depth(src, dst, 0)
}

fn copy_dir_recursive_depth(src: &Path, dst: &Path, depth: usize) -> Result<(), String> {
    if depth > 32 {
        return Err("目录层级过深（超过 32 层），已中止复制".into());
    }
    fs::create_dir_all(dst).map_err(|e| format!("创建目录失败 {}: {e}", dst.display()))?;
    let entries =
        fs::read_dir(src).map_err(|e| format!("读取目录失败 {}: {e}", src.display()))?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str == ".DS_Store" || name_str == "__MACOSX" {
            continue;
        }
        let from = entry.path();
        let to = dst.join(&name);
        let Ok(meta) = fs::symlink_metadata(&from) else {
            continue;
        };
        if is_symlink_or_reparse_point(&meta) {
            continue;
        }
        if meta.is_dir() {
            copy_dir_recursive_depth(&from, &to, depth + 1)?;
        } else if meta.is_file() {
            fs::copy(&from, &to).map_err(|e| format!("复制文件失败 {}: {e}", from.display()))?;
        }
    }
    Ok(())
}

pub fn read_xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)?;
    Some(xml[start..start + end].trim())
}

pub fn escape_xml_text(s: &str) -> Cow<'_, str> {
    if !s.bytes().any(|b| matches!(b, b'&' | b'<' | b'>' | b'"' | b'\'')) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    Cow::Owned(out)
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 16);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

pub fn desktop_or_temp_dir() -> PathBuf {
    crate::config::user_home_dir()
        .map(|h| h.join("Desktop"))
        .filter(|d| d.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escapes_xml_special_chars_and_borrows_clean_text() {
        assert!(matches!(escape_xml_text("Junimo"), Cow::Borrowed("Junimo")));
        assert_eq!(
            escape_xml_text(r#"A&B <C> "D" 'E'"#),
            "A&amp;B &lt;C&gt; &quot;D&quot; &apos;E&apos;"
        );
    }

    #[test]
    fn url_encodes_spaces_and_unicode() {
        assert_eq!(url_encode("hello world/a_b-c.d~"), "hello%20world%2Fa_b-c.d~");
        assert_eq!(url_encode("星露谷"), "%E6%98%9F%E9%9C%B2%E8%B0%B7");
    }
}
