use crate::config::BackupSettings;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

#[derive(Debug, Clone)]
pub struct BackupSnapshot {
    pub file_name: String,
    pub path: PathBuf,
    pub reason: String,
    pub size_bytes: u64,
    pub created_unix: u64,
}

pub fn stardew_saves_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA").map(PathBuf::from) {
            return Some(appdata.join("StardewValley").join("Saves"));
        }
        None
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()) {
            let p = PathBuf::from(xdg).join("StardewValley/Saves");
            if p.is_dir() {
                return Some(p);
            }
        }
        let home = crate::config::user_home_dir()?;
        let native = home.join(".config/StardewValley/Saves");
        if native.is_dir() {
            return Some(native);
        }
        let flatpak = home.join(".var/app/com.valvesoftware.Steam/.config/StardewValley/Saves");
        if flatpak.is_dir() {
            return Some(flatpak);
        }
        Some(native)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let home = crate::config::user_home_dir()?;
        Some(home.join(".config/StardewValley/Saves"))
    }
}

pub fn dir_size_bytes(dir: &Path) -> u64 {
    fn walk(dir: &Path, depth: usize) -> u64 {
        if depth > 32 {
            return 0;
        }
        let Ok(entries) = fs::read_dir(dir) else {
            return 0;
        };
        let mut total = 0u64;
        for entry in entries.flatten() {
            let p = entry.path();
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            // Never follow symlinks/junctions to prevent infinite recursion or double-counting
            if crate::util::is_symlink_or_reparse_point(&meta) {
                continue;
            }
            if meta.is_dir() {
                total = total.saturating_add(walk(&p, depth + 1));
            } else {
                total = total.saturating_add(meta.len());
            }
        }
        total
    }
    walk(dir, 0)
}

pub fn list_backups(backup_root: &Path) -> Vec<BackupSnapshot> {
    let Ok(entries) = fs::read_dir(backup_root) else {
        return Vec::new();
    };
    let mut list = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("zip") {
            continue;
        }
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let meta = entry.metadata().ok();
        let size_bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let created_unix = meta
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let reason = file_name
            .trim_end_matches(".zip")
            .split("__")
            .nth(1)
            .unwrap_or("手动备份")
            .to_string();

        list.push(BackupSnapshot {
            file_name,
            path,
            reason,
            size_bytes,
            created_unix,
        });
    }
    list.sort_by(|a, b| b.created_unix.cmp(&a.created_unix).then_with(|| b.file_name.cmp(&a.file_name)));
    list
}

pub fn create_save_backup(
    saves_dir: &Path,
    backup_root: &Path,
    reason: &str,
    settings: &BackupSettings,
) -> Result<BackupSnapshot, String> {
    if !saves_dir.is_dir() {
        return Err("未找到星露谷存档目录 (~/.config/StardewValley/Saves)".into());
    }
    fs::create_dir_all(backup_root).map_err(|e| format!("创建备份目录失败: {e}"))?;

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let safe_reason: String = reason
        .chars()
        .map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' })
        .collect();
    let file_name = format!("Saves_{now}__{safe_reason}.zip");
    let out_path = backup_root.join(&file_name);

    let tmp_path = backup_root.join(format!(
        ".{file_name}.{}.{}.tmp",
        std::process::id(),
        crate::util::next_unique_seq()
    ));
    let mut tmp_guard = crate::util::TempPathGuard::new(tmp_path.clone());
    let file = File::create(&tmp_path).map_err(|e| format!("创建备份文件失败: {e}"))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    add_dir_to_zip(&mut zip, saves_dir, saves_dir, opts)
        .map_err(|e| format!("压缩存档失败: {e}"))?;
    zip.finish().map_err(|e| format!("完成压缩失败: {e}"))?;
    fs::rename(&tmp_path, &out_path).map_err(|e| format!("提交备份文件失败: {e}"))?;
    tmp_guard.disarm();

    prune_old_backups(backup_root, settings.max_keep.max(1));

    let size_bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    Ok(BackupSnapshot {
        file_name,
        path: out_path,
        reason: reason.to_string(),
        size_bytes,
        created_unix: now,
    })
}

fn add_dir_to_zip(
    zip: &mut ZipWriter<File>,
    root: &Path,
    current: &Path,
    opts: SimpleFileOptions,
) -> io::Result<()> {
    fn walk(
        zip: &mut ZipWriter<File>,
        root: &Path,
        current: &Path,
        opts: SimpleFileOptions,
        depth: usize,
    ) -> io::Result<()> {
        if depth > 32 {
            return Ok(());
        }
        for entry in fs::read_dir(current)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name();
            if name.to_string_lossy() == ".DS_Store" {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if crate::util::is_symlink_or_reparse_point(&meta) {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if meta.is_dir() {
                zip.add_directory(format!("{rel}/"), opts)?;
                walk(zip, root, &path, opts, depth + 1)?;
            } else if meta.is_file() {
                zip.start_file(rel, opts)?;
                let mut f = File::open(&path)?;
                io::copy(&mut f, zip)?;
            }
        }
        Ok(())
    }
    walk(zip, root, current, opts, 0)
}

fn prune_old_backups(backup_root: &Path, max_keep: usize) {
    let list = list_backups(backup_root);
    for old in list.into_iter().skip(max_keep) {
        let _ = fs::remove_file(old.path);
    }
}

pub fn restore_save_backup(
    snapshot_path: &Path,
    saves_dir: &Path,
    backup_root: &Path,
    settings: &BackupSettings,
) -> Result<(), String> {
    if !snapshot_path.is_file() {
        return Err("备份文件不存在".into());
    }
    // Always protect current saves before rollback
    if saves_dir.is_dir() {
        create_save_backup(saves_dir, backup_root, "回滚前自动保护", settings)
            .map_err(|e| format!("回滚前自动保护备份失败，已中止覆盖: {e}"))?;
    }

    let file = File::open(snapshot_path).map_err(|e| format!("打开备份包失败: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("备份包损坏: {e}"))?;

    fs::create_dir_all(saves_dir).map_err(|e| format!("准备存档目录失败: {e}"))?;
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(|e| format!("读取备份条目失败: {e}"))?;
        let Some(rel) = f.enclosed_name() else {
            continue;
        };
        let dst = saves_dir.join(rel);
        if f.is_dir() {
            fs::create_dir_all(&dst).map_err(|e| format!("创建目录失败: {e}"))?;
        } else {
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("创建父目录失败: {e}"))?;
            }
            let mut out = File::create(&dst).map_err(|e| format!("恢复存档文件失败: {e}"))?;
            io::copy(&mut f, &mut out).map_err(|e| format!("写入存档失败: {e}"))?;
        }
    }
    Ok(())
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_048_576 {
        format!("{:.1} MB", bytes as f64 / 1_048_576.0)
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}


/// Packs Mod-specific data & configs (config.json, data/*.json, etc.) that Steam Cloud does NOT back up.
pub fn create_mod_data_backup(
    library_dir: &Path,
    backup_root: &Path,
    full_mods: bool,
) -> Result<BackupSnapshot, String> {
    if !library_dir.is_dir() {
        return Err("当前 MOD 库目录不存在".into());
    }
    fs::create_dir_all(backup_root).map_err(|e| format!("创建备份目录失败: {e}"))?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let label = if full_mods { "Mod全量打包" } else { "Mod数据与配置" };
    let file_name = format!("ModData_{now}__{label}.zip");
    let out_path = backup_root.join(&file_name);

    let file = File::create(&out_path).map_err(|e| format!("创建 Mod 数据备份失败: {e}"))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

    add_mod_data_to_zip(&mut zip, library_dir, library_dir, full_mods, opts)
        .map_err(|e| format!("打包 Mod 数据失败: {e}"))?;
    zip.finish().map_err(|e| format!("完成压缩失败: {e}"))?;

    let size_bytes = fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
    Ok(BackupSnapshot {
        file_name,
        path: out_path,
        reason: label.to_string(),
        size_bytes,
        created_unix: now,
    })
}

fn is_mod_data_file(path: &Path) -> bool {
    let fname = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();
    if fname == "config.json" || fname == "config.user.json" || fname.ends_with(".cfg") || fname.ends_with(".ini") {
        return true;
    }
    let full = path.to_string_lossy().replace('\\', "/").to_lowercase();
    (full.contains("/data/") || full.contains("/savedata/") || full.contains("/saves/"))
        && (fname.ends_with(".json") || fname.ends_with(".xml") || fname.ends_with(".txt"))
}

fn add_mod_data_to_zip(
    zip: &mut ZipWriter<File>,
    root: &Path,
    current: &Path,
    full_mods: bool,
    opts: SimpleFileOptions,
) -> io::Result<()> {
    fn walk(
        zip: &mut ZipWriter<File>,
        root: &Path,
        current: &Path,
        full_mods: bool,
        opts: SimpleFileOptions,
        depth: usize,
    ) -> io::Result<()> {
        if depth > 32 {
            return Ok(());
        }
        for entry in fs::read_dir(current)? {
            let entry = entry?;
            let path = entry.path();
            let name = entry.file_name();
            if name.to_string_lossy() == ".DS_Store" {
                continue;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if crate::util::is_symlink_or_reparse_point(&meta) {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            if meta.is_dir() {
                walk(zip, root, &path, full_mods, opts, depth + 1)?;
            } else if meta.is_file() && (full_mods || is_mod_data_file(&path)) {
                zip.start_file(rel, opts)?;
                let mut f = File::open(&path)?;
                io::copy(&mut f, zip)?;
            }
        }
        Ok(())
    }
    walk(zip, root, current, full_mods, opts, 0)
}

pub fn restore_mod_data_backup(snapshot_path: &Path, library_dir: &Path) -> Result<usize, String> {
    let file = File::open(snapshot_path).map_err(|e| format!("打开 Mod 备份包失败: {e}"))?;
    let mut archive = ZipArchive::new(file).map_err(|e| format!("Mod 备份包损坏: {e}"))?;
    let mut count = 0usize;
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(|e| format!("读取失败: {e}"))?;
        let Some(rel) = f.enclosed_name() else {
            continue;
        };
        let dst = library_dir.join(rel);
        if f.is_dir() {
            fs::create_dir_all(&dst).map_err(|e| format!("创建目录失败: {e}"))?;
        } else {
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
            }
            let mut out = File::create(&dst).map_err(|e| format!("恢复 Mod 数据失败: {e}"))?;
            io::copy(&mut f, &mut out).map_err(|e| format!("写入失败: {e}"))?;
            count += 1;
        }
    }
    Ok(count)
}


#[derive(Debug, Clone)]
pub struct YesterdaySaveInfo {
    pub saves_root: PathBuf,
    pub save_folder: String,
    pub farm_name: String,
    pub current_date_label: String,
    pub yesterday_date_label: String,
}

fn quick_xml_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let a = xml.find(&open)? + open.len();
    let b = xml[a..].find(&close)? + a;
    Some(xml[a..b].trim())
}

fn format_xml_date(xml: &str) -> String {
    let y = quick_xml_tag(xml, "yearForSaveGame")
        .or_else(|| quick_xml_tag(xml, "year"))
        .unwrap_or("1");
    let d = quick_xml_tag(xml, "dayOfMonthForSaveGame")
        .or_else(|| quick_xml_tag(xml, "dayOfMonth"))
        .unwrap_or("1");
    let s = match quick_xml_tag(xml, "seasonForSaveGame")
        .or_else(|| quick_xml_tag(xml, "currentSeason"))
        .unwrap_or("0")
    {
        "1" | "summer" => "夏",
        "2" | "fall" => "秋",
        "3" | "winter" => "冬",
        _ => "春",
    };
    format!("第{y}年 {s}季第{d}日")
}

/// Scans all save roots for Stardew Valley saves that have a native `_old` yesterday backup.
pub fn list_yesterday_rollbacks(save_roots: &[PathBuf]) -> Vec<YesterdaySaveInfo> {
    let mut out = Vec::new();
    for root in save_roots {
        let Ok(entries) = fs::read_dir(root) else { continue };
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() { continue; }
            let folder = entry.file_name().to_string_lossy().into_owned();
            if folder.starts_with('.') { continue; }
            let old_main = dir.join(format!("{folder}_old"));
            if !old_main.is_file() { continue; }

            let cur_xml = fs::read_to_string(dir.join("SaveGameInfo"))
                .or_else(|_| fs::read_to_string(dir.join(&folder)))
                .unwrap_or_default();
            let old_xml = fs::read_to_string(dir.join("SaveGameInfo_old"))
                .or_else(|_| fs::read_to_string(&old_main))
                .unwrap_or_default();
            let farm_name = quick_xml_tag(&cur_xml, "farmName")
                .or_else(|| quick_xml_tag(&old_xml, "farmName"))
                .unwrap_or(&folder)
                .to_string();

            out.push(YesterdaySaveInfo {
                saves_root: root.clone(),
                save_folder: folder,
                farm_name,
                current_date_label: format_xml_date(&cur_xml),
                yesterday_date_label: format_xml_date(&old_xml),
            });
        }
    }
    out.sort_by(|a, b| a.farm_name.cmp(&b.farm_name));
    out
}

/// Safely rolls back a Stardew Valley save to its native `_old` yesterday snapshot.
/// Automatically creates a full safety backup snapshot first before overwriting today's save!
pub fn rollback_save_to_yesterday(
    saves_root: &Path,
    save_folder: &str,
    backup_root: &Path,
    settings: &BackupSettings,
) -> Result<String, String> {
    let save_dir = saves_root.join(save_folder);
    let main_file = save_dir.join(save_folder);
    let old_file = save_dir.join(format!("{save_folder}_old"));
    if !old_file.is_file() {
        return Err(format!("存档「{save_folder}」未找到昨天的 _old 备份文件"));
    }

    // Safety protection: snapshot today's save before rolling back
    create_save_backup(saves_root, backup_root, "返回昨天前自动保护", settings)
        .map_err(|e| format!("返回昨天前自动保护备份失败，已中止覆盖: {e}"))?;

    fs::copy(&old_file, &main_file)
        .map_err(|e| format!("回档主存档文件失败: {e}"))?;

    let old_info = save_dir.join("SaveGameInfo_old");
    let main_info = save_dir.join("SaveGameInfo");
    if old_info.is_file() {
        let _ = fs::copy(&old_info, &main_info);
    }

    Ok(format!("已将「{save_folder}」一键回档至昨天的存档（已自动保护今日存档）"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backs_up_prunes_and_restores_saves() {
        let base = std::env::temp_dir().join(format!("junimobox_bkp_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let saves = base.join("Saves");
        let backups = base.join("Backups");
        fs::create_dir_all(saves.join("Farm_1")).unwrap();
        fs::write(saves.join("Farm_1/Farm_1"), "<SaveGame><money>500</money></SaveGame>").unwrap();

        let settings = BackupSettings {
            max_keep: 2,
            ..Default::default()
        };
        let snap = create_save_backup(&saves, &backups, "启动前", &settings).unwrap();
        assert!(snap.path.is_file());

        // Corrupt save then roll back
        fs::write(saves.join("Farm_1/Farm_1"), "CORRUPTED").unwrap();
        restore_save_backup(&snap.path, &saves, &backups, &settings).unwrap();
        let restored = fs::read_to_string(saves.join("Farm_1/Farm_1")).unwrap();
        assert!(restored.contains("<money>500</money>"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn backs_up_and_restores_mod_data_configs_without_assets() {
        let base = std::env::temp_dir().join(format!("junimobox_moddata_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let lib = base.join("library");
        let bkp = base.join("backups");
        fs::create_dir_all(lib.join("TestMod/assets")).unwrap();
        fs::write(lib.join("TestMod/config.json"), r#"{"Speed": 2}"#).unwrap();
        fs::write(lib.join("TestMod/assets/big.png"), vec![0u8; 1024]).unwrap();

        let snap = create_mod_data_backup(&lib, &bkp, false).unwrap();
        fs::write(lib.join("TestMod/config.json"), r#"{"Speed": 1}"#).unwrap();
        let restored = restore_mod_data_backup(&snap.path, &lib).unwrap();
        assert_eq!(restored, 1);
        assert!(fs::read_to_string(lib.join("TestMod/config.json")).unwrap().contains("2"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn rolls_back_stardew_save_to_yesterday_old_snapshot() {
        let base = std::env::temp_dir().join(format!("junimobox_yday_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let saves_root = base.join("Saves");
        let save_dir = saves_root.join("Pelican_7");
        let backup_root = base.join("Backups");
        fs::create_dir_all(&save_dir).unwrap();
        fs::write(save_dir.join("Pelican_7"), "<SaveGame><farmName>Pelican</farmName><year>2</year><currentSeason>spring</currentSeason><dayOfMonth>15</dayOfMonth></SaveGame>").unwrap();
        fs::write(save_dir.join("Pelican_7_old"), "<SaveGame><farmName>Pelican</farmName><year>2</year><currentSeason>spring</currentSeason><dayOfMonth>14</dayOfMonth></SaveGame>").unwrap();

        let list = list_yesterday_rollbacks(std::slice::from_ref(&saves_root));
        assert_eq!(list.len(), 1);
        assert!(list[0].current_date_label.contains("15"));
        assert!(list[0].yesterday_date_label.contains("14"));

        let settings = BackupSettings::default();
        rollback_save_to_yesterday(&saves_root, "Pelican_7", &backup_root, &settings).unwrap();
        let after = fs::read_to_string(save_dir.join("Pelican_7")).unwrap();
        assert!(after.contains("<dayOfMonth>14</dayOfMonth>"));

        let _ = fs::remove_dir_all(&base);
    }
}
