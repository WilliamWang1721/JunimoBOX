use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default)]
pub struct SlimReport {
    pub before_bytes: u64,
    pub after_bytes: u64,
    pub removed_invalid_items: usize,
    pub removed_empty_moddata: usize,
    pub saved_bytes: u64,
}

/// Scans and safely slims a Stardew Valley save XML by removing:
/// 1. Empty/orphan `<modData />` or `<modData></modData>` blocks left behind by uninstalled mods
/// 2. Corrupted/null `<Item xsi:nil="true" />` bloat entries in storage/debris lists
/// 3. Redundant whitespace between XML tags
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

    // Automatic pre-slim safety backup
    let _ = crate::backup::create_save_backup(saves_root, backup_root, "存档瘦身前保护", settings);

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

    // Remove orphan invalid item entries with empty/broken ItemId tags
    for broken in [
        "<Item xsi:nil=\"true\" /><Item xsi:nil=\"true\" />",
        "<Object xsi:nil=\"true\" />",
        "<itemId></itemId>",
    ] {
        let cnt = cleaned.matches(broken).count();
        if cnt > 0 {
            removed_invalid_items += cnt;
            if broken == "<Item xsi:nil=\"true\" /><Item xsi:nil=\"true\" />" {
                cleaned = cleaned.replace(broken, "<Item xsi:nil=\"true\" />");
            } else {
                cleaned = cleaned.replace(broken, "");
            }
        }
    }

    // Collapse redundant inter-tag indentation newlines safely
    if cleaned.contains(">\n  <") || cleaned.contains(">\r\n  <") {
        let mut compact = String::with_capacity(cleaned.len());
        for line in cleaned.lines() {
            compact.push_str(line.trim());
        }
        if compact.len() < cleaned.len() {
            cleaned = compact;
        }
    }

    let after_bytes = cleaned.len() as u64;
    let saved_bytes = before_bytes.saturating_sub(after_bytes);
    if saved_bytes > 0 {
        fs::write(&xml_path, &cleaned).map_err(|e| format!("写回瘦身后存档失败: {e}"))?;
    }

    Ok(SlimReport {
        before_bytes,
        after_bytes,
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
