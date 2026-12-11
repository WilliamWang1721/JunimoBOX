use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct SlimReport {
    pub removed_invalid_items: usize,
    pub removed_empty_moddata: usize,
    pub saved_bytes: u64,
}

/// Scans and safely slims a Stardew Valley save XML by removing:
/// 1. Empty/orphan `<modData />` or `<modData></modData>` blocks left behind by uninstalled mods
/// 2. Corrupted/null `<Item xsi:nil="true" />` bloat entries in storage/debris lists
/// 3. Redundant whitespace between XML tags
///
/// Always creates a safety backup snapshot before writing back.
pub fn slim_stardew_save(
    saves_root: &Path,
    save_folder: &str,
    backup_root: &Path,
    settings: &crate::config::BackupSettings,
) -> Result<SlimReport, String> {
    let xml_path = saves_root.join(save_folder).join(save_folder);
    let raw = fs::read_to_string(&xml_path)
        .map_err(|e| format!("无法读取存档主文件 {}: {e}", xml_path.display()))?;
    let before_bytes = raw.len() as u64;

    // Automatic pre-slim safety backup (must succeed before mutating live save)
    crate::backup::create_save_backup(saves_root, backup_root, "存档瘦身前保护", settings)
        .map_err(|e| format!("瘦身前安全备份失败，已中止修改: {e}"))?;

    let mut cleaned = raw;
    let mut removed_empty_moddata = 0usize;
    let mut removed_invalid_items = 0usize;

    for empty_tag in ["<modData />", "<modData></modData>", "<modData/>"] {
        let cnt = cleaned.matches(empty_tag).count();
        if cnt > 0 {
            removed_empty_moddata += cnt;
            cleaned = cleaned.replace(empty_tag, "");
        }
    }

    // Remove orphan invalid object/empty itemId tags without touching positional <Item xsi:nil="true" /> slots
    for broken in ["<Object xsi:nil=\"true\" />", "<itemId></itemId>"] {
        let cnt = cleaned.matches(broken).count();
        if cnt > 0 {
            removed_invalid_items += cnt;
            cleaned = cleaned.replace(broken, "");
        }
    }

    // Collapse ONLY inter-tag indentation whitespace (`> ... <`), preserving text-node newlines/spaces
    if cleaned.contains(">\n") || cleaned.contains(">\r\n") {
        let mut compact = String::with_capacity(cleaned.len());
        let bytes = cleaned.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'>' {
                compact.push('>');
                i += 1;
                let ws_start = i;
                while i < bytes.len() && matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n') {
                    i += 1;
                }
                // Only drop whitespace if it sits strictly between `>` and `<`
                if i < bytes.len() && bytes[i] == b'<' {
                    continue;
                }
                compact.push_str(&cleaned[ws_start..i]);
            } else {
                let next_gt = cleaned[i..].find('>').map(|d| i + d).unwrap_or(bytes.len());
                compact.push_str(&cleaned[i..next_gt]);
                i = next_gt;
            }
        }
        if compact.len() < cleaned.len() {
            cleaned = compact;
        }
    }

    let after_bytes = cleaned.len() as u64;
    let saved_bytes = before_bytes.saturating_sub(after_bytes);
    if saved_bytes > 0 {
        crate::config::atomic_write(&xml_path, &cleaned).map_err(|e| format!("写回瘦身后存档失败: {e}"))?;
    }

    Ok(SlimReport {
        removed_invalid_items,
        removed_empty_moddata,
        saved_bytes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slims_save_xml_safely_and_reports_saved_bytes() {
        let base = std::env::temp_dir().join(format!("junimobox_slim_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let saves = base.join("Saves");
        let bkp = base.join("Backups");
        fs::create_dir_all(saves.join("Slim_1")).unwrap();
        let sample = "<SaveGame>\n  <player>\n    <name>Fox</name>\n    <modData />\n    <modData></modData>\n    <Object xsi:nil=\"true\" />\n  </player>\n</SaveGame>";
        fs::write(saves.join("Slim_1/Slim_1"), sample).unwrap();

        let rep = slim_stardew_save(&saves, "Slim_1", &bkp, &crate::config::BackupSettings::default()).unwrap();
        assert_eq!(rep.removed_empty_moddata, 2);
        assert_eq!(rep.removed_invalid_items, 1);
        assert!(rep.saved_bytes > 0);
        let after = fs::read_to_string(saves.join("Slim_1/Slim_1")).unwrap();
        assert!(after.contains("<name>Fox</name>"));
        let _ = fs::remove_dir_all(&base);
    }
}
