use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SaveGodFields {
    pub save_folder: String,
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
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].to_string())
}

fn replace_xml_tag(xml: &str, tag: &str, new_val: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    if let Some(s) = xml.find(&open) {
        let val_start = s + open.len();
        if let Some(rel_end) = xml[val_start..].find(&close) {
            let val_end = val_start + rel_end;
            let mut out = String::with_capacity(xml.len() + new_val.len());
            out.push_str(&xml[..val_start]);
            out.push_str(new_val);
            out.push_str(&xml[val_end..]);
            return out;
        }
    }
    xml.to_string()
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
        save_folder: save_folder.to_string(),
        xml_path,
        player_name: read_xml_tag(player_slice, "name").unwrap_or_default(),
        farm_name: read_xml_tag(player_slice, "farmName").unwrap_or_default(),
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

    let mut player_block = xml[a..b].to_string();
    player_block = replace_xml_tag(&player_block, "name", &fields.player_name);
    player_block = replace_xml_tag(&player_block, "farmName", &fields.farm_name);
    player_block = replace_xml_tag(&player_block, "money", &fields.money.to_string());
    player_block = replace_xml_tag(
        &player_block,
        "totalMoneyEarned",
        &fields.total_money_earned.max(fields.money).to_string(),
    );
    player_block = replace_xml_tag(&player_block, "maxStamina", &fields.max_stamina.to_string());
    player_block = replace_xml_tag(&player_block, "maxHealth", &fields.max_health.to_string());
    player_block = replace_xml_tag(&player_block, "maxItems", &fields.max_items.to_string());
    player_block = replace_xml_tag(
        &player_block,
        "farmingLevel",
        &fields.farming_level.clamp(0, 10).to_string(),
    );
    player_block = replace_xml_tag(
        &player_block,
        "miningLevel",
        &fields.mining_level.clamp(0, 10).to_string(),
    );
    player_block = replace_xml_tag(
        &player_block,
        "foragingLevel",
        &fields.foraging_level.clamp(0, 10).to_string(),
    );
    player_block = replace_xml_tag(
        &player_block,
        "fishingLevel",
        &fields.fishing_level.clamp(0, 10).to_string(),
    );
    player_block = replace_xml_tag(
        &player_block,
        "combatLevel",
        &fields.combat_level.clamp(0, 10).to_string(),
    );

    let mut updated = String::with_capacity(xml.len() + 64);
    updated.push_str(&xml[..a]);
    updated.push_str(&player_block);
    updated.push_str(&xml[b..]);

    fs::write(&fields.xml_path, updated).map_err(|e| format!("写回存档失败: {e}"))?;

    // Sync SaveGameInfo preview file if present
    let info_path = fields
        .xml_path
        .parent()
        .map(|p| p.join("SaveGameInfo"));
    if let Some(ip) = info_path {
        if let Ok(mut info_xml) = fs::read_to_string(&ip) {
            info_xml = replace_xml_tag(&info_xml, "name", &fields.player_name);
            info_xml = replace_xml_tag(&info_xml, "farmName", &fields.farm_name);
            info_xml = replace_xml_tag(&info_xml, "money", &fields.money.to_string());
            let _ = fs::write(ip, info_xml);
        }
    }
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
    fs::write(path, pretty).map_err(|e| format!("写入 config.json 失败: {e}"))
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
