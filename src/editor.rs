use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SaveGodFields {
    pub xml_path: PathBuf,
    pub player_name: String,
    pub farm_name: String,
    pub money: i64,
    pub total_money_earned: i64,
    pub max_stamina: i64,
    pub max_health: i64,
    pub max_items: i64,
    pub farming_level: i64,
    pub mining_level: i64,
    pub foraging_level: i64,
    pub fishing_level: i64,
    pub combat_level: i64,
}

fn read_xml_tag(xml: &str, tag: &str) -> Option<String> {
    crate::util::read_xml_tag(xml, tag).map(str::to_string)
}

fn decode_xml_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some((text, entity)) = rest.split_once('&') {
        out.push_str(text);
        let Some((name, tail)) = entity.split_once(';') else {
            out.push('&');
            rest = entity;
            break;
        };
        let decoded = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "apos" => Some(char::from(39)),
            "quot" => Some('"'),
            _ => name.strip_prefix("#x").and_then(|n| u32::from_str_radix(n, 16).ok()).and_then(char::from_u32)
                .or_else(|| name.strip_prefix('#').and_then(|n| n.parse::<u32>().ok()).and_then(char::from_u32)),
        };
        if let Some(ch) = decoded {
            out.push(ch);
        } else {
            out.push('&');
            out.push_str(name);
            out.push(';');
        }
        rest = tail;
    }
    out.push_str(rest);
    out
}

fn replace_xml_tag_in_place(xml: &mut String, tag: &str, new_val: &str) {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    if let Some(s) = xml.find(&open) {
        let val_start = s + open.len();
        if let Some(rel_end) = xml[val_start..].find(&close) {
            let val_end = val_start + rel_end;
            xml.replace_range(val_start..val_end, new_val);
        }
    }
}

pub fn load_save_god_fields(saves_dir: &Path, save_folder: &str) -> Result<SaveGodFields, String> {
    let xml_path = saves_dir.join(save_folder).join(save_folder);
    let xml = fs::read_to_string(&xml_path)
        .map_err(|e| format!("无法读取存档主文件 {}: {e}", xml_path.display()))?;

    // Limit player-level lookups to the <player>...</player> block so we never edit NPCs
    let player_slice = match (xml.find("<player>"), xml.find("</player>")) {
        (Some(a), Some(b)) if b > a => &xml[a..b],
        _ => &xml,
    };

    let parse_i64 = |tag: &str, default: i64| -> i64 {
        read_xml_tag(player_slice, tag)
            .and_then(|v| v.trim().parse::<i64>().ok())
            .unwrap_or(default)
    };

    Ok(SaveGodFields {
        xml_path,
        player_name: read_xml_tag(player_slice, "name").map(|v| decode_xml_text(&v)).unwrap_or_default(),
        farm_name: read_xml_tag(player_slice, "farmName").map(|v| decode_xml_text(&v)).unwrap_or_default(),
        money: parse_i64("money", 500),
        total_money_earned: parse_i64("totalMoneyEarned", 500),
        max_stamina: parse_i64("maxStamina", 270),
        max_health: parse_i64("maxHealth", 100),
        max_items: parse_i64("maxItems", 12),
        farming_level: parse_i64("farmingLevel", 0),
        mining_level: parse_i64("miningLevel", 0),
        foraging_level: parse_i64("foragingLevel", 0),
        fishing_level: parse_i64("fishingLevel", 0),
        combat_level: parse_i64("combatLevel", 0),
    })
}

pub fn save_god_fields(fields: &SaveGodFields) -> Result<(), String> {
    let xml = fs::read_to_string(&fields.xml_path)
        .map_err(|e| format!("读取存档失败: {e}"))?;

    let (Some(a), Some(b)) = (xml.find("<player>"), xml.find("</player>")) else {
        return Err("未在存档 XML 中找到 <player> 节点".into());
    };
    if b <= a {
        return Err("存档 <player> 结构异常".into());
    }

    let safe_player = crate::util::escape_xml_text(&fields.player_name);
    let safe_farm = crate::util::escape_xml_text(&fields.farm_name);
    let mut player_block = xml[a..b].to_string();
    let name_changed = read_xml_tag(&player_block, "name")
        .is_some_and(|old| decode_xml_text(&old) != fields.player_name);
    let farm_changed = read_xml_tag(&player_block, "farmName")
        .is_some_and(|old| decode_xml_text(&old) != fields.farm_name);
    if name_changed {
        replace_xml_tag_in_place(&mut player_block, "name", &safe_player);
    }
    if farm_changed {
        replace_xml_tag_in_place(&mut player_block, "farmName", &safe_farm);
    }
    replace_xml_tag_in_place(&mut player_block, "money", &fields.money.to_string());
    replace_xml_tag_in_place(
        &mut player_block,
        "totalMoneyEarned",
        &fields.total_money_earned.max(fields.money).to_string(),
    );
    replace_xml_tag_in_place(&mut player_block, "maxStamina", &fields.max_stamina.to_string());
    replace_xml_tag_in_place(&mut player_block, "maxHealth", &fields.max_health.to_string());
    replace_xml_tag_in_place(&mut player_block, "maxItems", &fields.max_items.to_string());
    replace_xml_tag_in_place(
        &mut player_block,
        "farmingLevel",
        &fields.farming_level.clamp(0, 10).to_string(),
    );
    replace_xml_tag_in_place(
        &mut player_block,
        "miningLevel",
        &fields.mining_level.clamp(0, 10).to_string(),
    );
    replace_xml_tag_in_place(
        &mut player_block,
        "foragingLevel",
        &fields.foraging_level.clamp(0, 10).to_string(),
    );
    replace_xml_tag_in_place(
        &mut player_block,
        "fishingLevel",
        &fields.fishing_level.clamp(0, 10).to_string(),
    );
    replace_xml_tag_in_place(
        &mut player_block,
        "combatLevel",
        &fields.combat_level.clamp(0, 10).to_string(),
    );

    let mut updated = String::with_capacity(xml.len() + 64);
    updated.push_str(&xml[..a]);
    updated.push_str(&player_block);
    updated.push_str(&xml[b..]);

    let farm = fields.xml_path.parent().ok_or("Cannot identify the farm directory.")?;
    let filename = fields.xml_path.file_name().ok_or("Cannot identify the save filename.")?;
    let staged = crate::backup::stage_restore(farm)?;
    let staged_save = staged.path().join(filename);
    crate::config::atomic_write(&staged_save.with_extension("junimobox.bak"), xml.as_bytes())
        .map_err(|e| format!("保存编辑前保护文件失败: {e}"))?;
    crate::config::atomic_write(&staged_save, updated).map_err(|e| format!("写回存档失败: {e}"))?;

    // Validate and write the preview in the same transaction as the primary save.
    let info_path = staged.path().join("SaveGameInfo");
    match fs::read_to_string(&info_path) {
        Ok(mut info_xml) => {
            if name_changed {
                replace_xml_tag_in_place(&mut info_xml, "name", &safe_player);
            }
            if farm_changed {
                replace_xml_tag_in_place(&mut info_xml, "farmName", &safe_farm);
            }
            replace_xml_tag_in_place(&mut info_xml, "money", &fields.money.to_string());
            crate::config::atomic_write(&info_path, info_xml)
                .map_err(|e| format!("写回存档摘要失败: {e}"))?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("读取存档摘要失败: {e}")),
    }
    crate::backup::commit_restore(staged.path(), farm)?;

    Ok(())
}

pub fn load_mod_config_json(mod_dir: &Path) -> Option<(PathBuf, Value)> {
    let direct = mod_dir.join("config.json");
    if let Ok(raw) = fs::read_to_string(&direct) {
        if let Ok(val) = json5::from_str::<Value>(raw.trim_start_matches('\u{feff}')) {
            return Some((direct, val));
        }
    }
    if let Ok(entries) = fs::read_dir(mod_dir) {
        for entry in entries.flatten() {
            let sub = entry.path().join("config.json");
            if let Ok(raw) = fs::read_to_string(&sub) {
                if let Ok(val) = json5::from_str::<Value>(raw.trim_start_matches('\u{feff}')) {
                    return Some((sub, val));
                }
            }
        }
    }
    None
}

pub fn save_mod_config_json(path: &Path, val: &Value) -> Result<(), String> {
    let pretty = serde_json::to_string_pretty(val).map_err(|e| format!("序列化失败: {e}"))?;
    crate::config::atomic_write(path, pretty).map_err(|e| format!("写入 config.json 失败: {e}"))
}

pub fn list_editable_code_files(mod_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(mod_dir) else {
        return Vec::new();
    };
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_lowercase();
            if matches!(ext.as_str(), "json" | "txt" | "cfg" | "ini" | "yaml" | "yml") {
                files.push(p);
            }
        }
    }
    files.sort();
    files
}


#[derive(Debug, Clone)]
pub struct SavePreviewCard {
    pub save_folder: String,
    pub saves_root: PathBuf,
    pub player_name: String,
    pub farm_name: String,
    pub money: i64,
    pub season_label: String,
    pub hair_rgb: [u8; 3],
    pub shirt_rgb: [u8; 3],
}

pub fn scan_save_previews(roots: &[PathBuf]) -> Vec<SavePreviewCard> {
    let mut out = Vec::new();
    for root in roots {
        let Ok(entries) = fs::read_dir(root) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let folder = entry.file_name().to_string_lossy().into_owned();
            if folder.starts_with('.') {
                continue;
            }
            let info_xml = fs::read_to_string(p.join("SaveGameInfo"))
                .or_else(|_| fs::read_to_string(p.join(&folder)));
            let Ok(xml) = info_xml else {
                continue;
            };
            let player_name = read_xml_tag(&xml, "name").unwrap_or_else(|| folder.clone());
            let farm_name = read_xml_tag(&xml, "farmName").unwrap_or_else(|| "星露谷".into());
            let money = read_xml_tag(&xml, "money")
                .and_then(|s| s.trim().parse::<i64>().ok())
                .unwrap_or(0);
            let day = read_xml_tag(&xml, "dayOfMonthForSaveGame")
                .or_else(|| read_xml_tag(&xml, "dayOfMonth"))
                .unwrap_or_else(|| "1".into());
            let year = read_xml_tag(&xml, "yearForSaveGame")
                .or_else(|| read_xml_tag(&xml, "year"))
                .unwrap_or_else(|| "1".into());
            let season_raw = read_xml_tag(&xml, "seasonForSaveGame")
                .or_else(|| read_xml_tag(&xml, "currentSeason"))
                .unwrap_or_else(|| "0".into());
            let season_cn = match season_raw.trim() {
                "0" | "spring" => "春",
                "1" | "summer" => "夏",
                "2" | "fall" => "秋",
                "3" | "winter" => "冬",
                _ => "春",
            };
            let hair_rgb = parse_xml_color(&xml, "hairstyleColor").unwrap_or([124, 68, 34]);
            let shirt_rgb = parse_xml_color(&xml, "pantsColor").unwrap_or([68, 128, 188]);
            out.push(SavePreviewCard {
                save_folder: folder,
                saves_root: root.clone(),
                player_name,
                farm_name,
                money,
                season_label: format!("第 {year} 年 · {season_cn}季 第 {day} 日"),
                hair_rgb,
                shirt_rgb,
            });
        }
    }
    out.sort_by(|a, b| a.farm_name.cmp(&b.farm_name));
    out
}

fn parse_xml_color(xml: &str, tag: &str) -> Option<[u8; 3]> {
    let block = read_xml_tag(xml, tag)?;
    let r = read_xml_tag(&block, "R")?.trim().parse::<u8>().ok()?;
    let g = read_xml_tag(&block, "G")?.trim().parse::<u8>().ok()?;
    let b = read_xml_tag(&block, "B")?.trim().parse::<u8>().ok()?;
    Some([r, g, b])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_stardew_save_xml_money_and_skills_safely() {
        let base = std::env::temp_dir().join(format!("junimobox_god_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let save_dir = base.join("StarFox_123");
        fs::create_dir_all(&save_dir).unwrap();
        fs::write(
            save_dir.join("StarFox_123"),
            "<SaveGame><player><name>StarFox</name><farmName>Pelican</farmName><money>500</money><totalMoneyEarned>500</totalMoneyEarned><maxStamina>270</maxStamina><maxHealth>100</maxHealth><maxItems>12</maxItems><farmingLevel>1</farmingLevel></player><NPC><name>Abigail</name></NPC></SaveGame>",
        )
        .unwrap();

        let mut f = load_save_god_fields(&base, "StarFox_123").unwrap();
        assert_eq!(f.money, 500);
        f.money = 999999;
        f.max_items = 36;
        f.farming_level = 10;
        save_god_fields(&f).unwrap();

        let reloaded = load_save_god_fields(&base, "StarFox_123").unwrap();
        assert_eq!(reloaded.money, 999999);
        assert_eq!(reloaded.max_items, 36);
        assert_eq!(reloaded.farming_level, 10);
        // Ensure NPC block untouched
        let raw = fs::read_to_string(save_dir.join("StarFox_123")).unwrap();
        assert!(raw.contains("<NPC><name>Abigail</name></NPC>"));

        let _ = fs::remove_dir_all(&base);
    }
}


#[cfg(test)]
mod review_regressions {
    use super::*;

    #[test]
    fn money_only_edit_does_not_reencode_the_saved_names() {
        let saves = crate::util::unique_temp_path("junimobox-editor", "");
        let _guard = crate::util::TempPathGuard::new(saves.clone());
        let farm = saves.join("Farm_1");
        fs::create_dir_all(&farm).unwrap();
        let main = farm.join("Farm_1");
        let original = "<SaveGame><player><name>A &amp; B</name><farmName>Hi &#x26; Bye</farmName><money>10</money></player></SaveGame>";
        fs::write(&main, original).unwrap();
        fs::write(farm.join("SaveGameInfo"), "<name>A &amp; B</name><money>10</money>").unwrap();
        let mut fields = load_save_god_fields(&saves, "Farm_1").unwrap();
        assert_eq!(fields.player_name, "A & B");
        assert_eq!(fields.farm_name, "Hi & Bye");
        fields.money = 11;
        save_god_fields(&fields).unwrap();
        assert_eq!(fs::read_to_string(&main).unwrap(), original.replace(">10<", ">11<"));
        assert_eq!(fs::read_to_string(farm.join("SaveGameInfo")).unwrap(), "<name>A &amp; B</name><money>11</money>");
    }
}
