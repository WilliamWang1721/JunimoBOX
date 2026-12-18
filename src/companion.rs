use crate::config::{AppConfig, ConfigBridgeMode};
use crate::gmcm::GmcmModSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const COMPANION_GATEWAY_BASE: &str = "http://127.0.0.1:24649";
pub const COMPANION_MOD_FOLDER: &str = "JunimoBox.Companion";
const COMPANION_MANIFEST_JSON: &str =
    match std::str::from_utf8(include_bytes!("../companion_mod/manifest.json")) {
        Ok(json) => json,
        Err(_) => panic!("Companion manifest must be UTF-8"),
    };

const COMPANION_NOTICES: &str = include_str!("../companion_mod/THIRD_PARTY_NOTICES.md");
const EMBEDDED_COMPANION_DLL: Option<&[u8]> = {
    const BYTES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/JunimoBox.Companion.dll"));
    if BYTES.is_empty() { None } else { Some(BYTES) }
};

// Serialize startup checks, managed launches and manual repairs in this app.
static COMPANION_INSTALL_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

const fn parse_manifest_version(json: &'static str) -> &'static str {
    let bytes = json.as_bytes();
    let needle = b"\"Version\"";
    let mut i = 0;
    while i + needle.len() < bytes.len() {
        let mut matched = true;
        let mut j = 0;
        while j < needle.len() {
            if bytes[i + j] != needle[j] {
                matched = false;
                break;
            }
            j += 1;
        }
        if matched {
            let mut k = i + needle.len();
            while k < bytes.len() && bytes[k] != b':' {
                k += 1;
            }
            k += 1;
            while k < bytes.len() && bytes[k] != b'"' {
                k += 1;
            }
            let start = k + 1;
            let mut end = start;
            while end < bytes.len() && bytes[end] != b'"' {
                end += 1;
            }
            if start <= end && end <= bytes.len() {
                if let Ok(s) = std::str::from_utf8(bytes.split_at(end).0.split_at(start).1) {
                    return s;
                }
            }
            break;
        }
        i += 1;
    }
    "0.0.0"
}

pub const COMPANION_VERSION: &str = parse_manifest_version(COMPANION_MANIFEST_JSON);
/// UniqueID of the standalone third-party config-menu mod (MIT, credited in the licenses page).
pub const STANDALONE_CONFIG_MENU_ID: &str = "spacechase0.GenericModConfigMenu";
/// Nexus Mods page id of the standalone config menu, used to install it for sync mode.
pub const STANDALONE_CONFIG_MENU_NEXUS_ID: u64 = 5098;
/// File in the companion folder that tells the C# side which settings-hub mode to run.
pub const COMPANION_MODE_FILE: &str = "junimo_config_mode.txt";
/// The companion's own UniqueID, used in every mode.
pub const COMPANION_UNIQUE_ID: &str = "JunimoBox.Companion";

// ==================== Raw Telemetry DTOs (1:1 with C# Companion Mod) ====================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawGameState {
    #[serde(default)]
    pub snapshot_seq: u64,
    #[serde(default)]
    pub captured_at_unix: i64,
    #[serde(default)]
    pub is_loaded: bool,
    #[serde(default)]
    pub is_paused: bool,
    #[serde(default)]
    pub is_multiplayer: bool,
    #[serde(default)]
    pub hud_enabled: bool,
    #[serde(default)]
    pub time_frozen: bool,
    #[serde(default)]
    pub loaded_mod_count: i32,

    #[serde(default)]
    pub save_folder: String,
    #[serde(default)]
    pub player_name: String,
    #[serde(default)]
    pub farm_name: String,
    #[serde(default)]
    pub farm_type: i32,
    #[serde(default)]
    pub year: i32,
    #[serde(default)]
    pub season: String,
    #[serde(default)]
    pub day_of_month: i32,
    #[serde(default)]
    pub day_of_week: i32,
    #[serde(default)]
    pub time_of_day: i32,
    #[serde(default)]
    pub current_location: String,

    #[serde(default)]
    pub daily_luck: f64,
    #[serde(default)]
    pub luck_level: i32,
    #[serde(default)]
    pub weather_today: String,
    #[serde(default)]
    pub weather_tomorrow: String,
    #[serde(default)]
    pub weather_island_tomorrow: String,
    #[serde(default)]
    pub is_green_rain_tomorrow: bool,

    #[serde(default)]
    pub festival_today: String,
    #[serde(default)]
    pub is_wedding_today: bool,
    #[serde(default)]
    pub traveling_cart_today: bool,
    #[serde(default)]
    pub bookseller_today: bool,
    #[serde(default)]
    pub queen_of_sauce_today: bool,
    #[serde(default)]
    pub birthday_npcs: Vec<String>,

    #[serde(default)]
    pub money: i64,
    #[serde(default)]
    pub total_money_earned: i64,
    #[serde(default)]
    pub qi_gems: i64,
    #[serde(default)]
    pub club_coins: i64,
    #[serde(default)]
    pub stamina: i64,
    #[serde(default)]
    pub max_stamina: i64,
    #[serde(default)]
    pub health: i64,
    #[serde(default)]
    pub max_health: i64,
    #[serde(default)]
    pub max_items: i64,
    #[serde(default)]
    pub farming_level: i64,
    #[serde(default)]
    pub mining_level: i64,
    #[serde(default)]
    pub foraging_level: i64,
    #[serde(default)]
    pub fishing_level: i64,
    #[serde(default)]
    pub combat_level: i64,
    #[serde(default)]
    pub deepest_mine_level: i32,
    #[serde(default)]
    pub stardrops_found: i32,
    #[serde(default)]
    pub golden_walnuts: i32,
    #[serde(default)]
    pub museum_donations: i32,
    #[serde(default)]
    pub is_joja_member: bool,

    #[serde(default)]
    pub shipping_bin_count: i32,
    #[serde(default)]
    pub shipping_bin_value: i64,
    #[serde(default)]
    pub farm_crops_total: i32,
    #[serde(default)]
    pub farm_crops_ready: i32,
    #[serde(default)]
    pub farm_crops_need_water: i32,
    #[serde(default)]
    pub greenhouse_crops_total: i32,
    #[serde(default)]
    pub greenhouse_crops_ready: i32,
    #[serde(default)]
    pub machines_ready: i32,
    #[serde(default)]
    pub machines_working: i32,
    #[serde(default)]
    pub animals_total: i32,
    #[serde(default)]
    pub animals_unpetted: i32,
    #[serde(default)]
    pub animals_produce_ready: i32,

    #[serde(default)]
    pub bundle_rooms: Vec<RawBundleRoom>,
    #[serde(default)]
    pub bundles: Vec<RawBundleInfo>,
    #[serde(default)]
    pub npcs: Vec<RawNpcInfo>,
    #[serde(default)]
    pub quests: Vec<RawQuestInfo>,
    #[serde(default)]
    pub owned_items: Vec<RawOwnedItem>,

    #[serde(default)]
    pub game_seed: u64,
    #[serde(default)]
    pub days_played: u32,
    #[serde(default)]
    pub tool_being_upgraded: Option<RawToolUpgrade>,
    #[serde(default)]
    pub geodes: RawGeodeInventory,
    #[serde(default)]
    pub special_orders: Vec<RawSpecialOrder>,
    #[serde(default)]
    pub fish_caught_ids: Vec<String>,
    #[serde(default)]
    pub farmhands: Vec<RawFarmhandInfo>,
    #[serde(default)]
    pub god_mode_audit: RawGodModeAudit,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawOwnedItem {
    #[serde(default)]
    pub item_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub bag_count: i32,
    #[serde(default)]
    pub chest_count: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawBundleRoom {
    #[serde(default)]
    pub room_id: i32,
    #[serde(default)]
    pub complete: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawBundleInfo {
    #[serde(default)]
    pub bundle_id: i32,
    #[serde(default)]
    pub room_key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub required_count: i32,
    #[serde(default)]
    pub completed_slots: i32,
    #[serde(default)]
    pub is_complete: bool,
    #[serde(default)]
    pub items: Vec<RawBundleItem>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawBundleItem {
    #[serde(default)]
    pub item_id: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub count: i32,
    #[serde(default)]
    pub quality: i32,
    #[serde(default)]
    pub submitted: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawNpcInfo {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub points: i32,
    #[serde(default)]
    pub hearts: i32,
    #[serde(default)]
    pub max_hearts: i32,
    #[serde(default)]
    pub talked_today: bool,
    #[serde(default)]
    pub gifts_today: i32,
    #[serde(default)]
    pub gifts_this_week: i32,
    #[serde(default)]
    pub birthday_season: String,
    #[serde(default)]
    pub birthday_day: i32,
    #[serde(default)]
    pub is_birthday_today: bool,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub location: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawQuestInfo {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub objective: String,
    #[serde(default)]
    pub days_left: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawToolUpgrade {
    #[serde(default)]
    pub tool_name: String,
    #[serde(default)]
    pub display_name: String,
    #[serde(default)]
    pub upgrade_level: i32,
    #[serde(default)]
    pub days_left: i32,
    #[serde(default)]
    pub ready_to_pickup: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawGeodeInventory {
    #[serde(default)]
    pub geode: i32,
    #[serde(default)]
    pub frozen_geode: i32,
    #[serde(default)]
    pub magma_geode: i32,
    #[serde(default)]
    pub omni_geode: i32,
    #[serde(default)]
    pub artifact_trove: i32,
    #[serde(default)]
    pub golden_coconut: i32,
    #[serde(default)]
    pub mystery_box: i32,
    #[serde(default)]
    pub golden_mystery_box: i32,
    #[serde(default)]
    pub total_in_inventory: i32,
    #[serde(default)]
    pub total_cracked: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawSpecialOrderObjective {
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub current_count: i32,
    #[serde(default)]
    pub max_count: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawSpecialOrder {
    #[serde(default)]
    pub quest_key: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub requester: String,
    #[serde(default)]
    pub order_type: String,
    #[serde(default)]
    pub days_left: i32,
    #[serde(default)]
    pub is_complete: bool,
    #[serde(default)]
    pub objectives: Vec<RawSpecialOrderObjective>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawFarmhandInfo {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub is_main_player: bool,
    #[serde(default)]
    pub is_online: bool,
    #[serde(default)]
    pub location: String,
    #[serde(default)]
    pub money: i64,
    #[serde(default)]
    pub health: i32,
    #[serde(default)]
    pub max_health: i32,
    #[serde(default)]
    pub stamina: i32,
    #[serde(default)]
    pub max_stamina: i32,
    #[serde(default)]
    pub tool_upgrading: String,
    #[serde(default)]
    pub tool_days_left: i32,
    #[serde(default)]
    pub fish_caught_count: i32,
    #[serde(default)]
    pub quests_count: i32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RawGodModeAudit {
    #[serde(default)]
    pub used: bool,
    #[serde(default)]
    pub action_count: i32,
    #[serde(default)]
    pub last_action: String,
    #[serde(default)]
    pub last_utc: String,
}

// ==================== God Edit & Command Payloads ====================

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GodEditPayload {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub save_folder: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub money: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub money_delta: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_money_earned: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub qi_gems: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub club_coins: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stamina: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_stamina: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub health: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_health: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refill_vitals: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_items: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub farming_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mining_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub foraging_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fishing_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub combat_level: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub farm_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time_of_day: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub freeze_time: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weather_tomorrow: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedCommandPayload {
    pub command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bool_value: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub int_value: Option<i32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub string_value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GiveItemPayload {
    pub item_id: String,
    pub count: i32,
    pub quality: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameItemEntry {
    pub qualified_id: String,
    pub display_name: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub price: i64,
}

pub fn builtin_stardew_items() -> Vec<GameItemEntry> {
    let raw: &[(&str, &str, &str)] = &[
        ("(O)74", "五彩碎片 (Prismatic Shard)", "稀有神器"),
        ("(O)434", "星之果实 (Stardrop)", "稀有神器"),
        ("(O)279", "魔法糖冰棍 (Magic Rock Candy)", "稀有神器"),
        ("(O)373", "黄金南瓜 (Golden Pumpkin)", "稀有神器"),
        ("(O)797", "珍珠 (Pearl)", "稀有神器"),
        ("(O)858", "齐钻 (Qi Gem)", "稀有神器"),
        ("(O)910", "放射性矿石 (Radioactive Ore)", "矿物材料"),
        ("(O)909", "放射性矿锭 (Radioactive Bar)", "矿物材料"),
        ("(O)337", "铱锭 (Iridium Bar)", "矿物材料"),
        ("(O)386", "铱矿石 (Iridium Ore)", "矿物材料"),
        ("(O)336", "金锭 (Gold Bar)", "矿物材料"),
        ("(O)335", "铁锭 (Iron Bar)", "矿物材料"),
        ("(O)334", "铜锭 (Copper Bar)", "矿物材料"),
        ("(O)787", "电池组 (Battery Pack)", "矿物材料"),
        ("(O)382", "煤炭 (Coal)", "矿物材料"),
        ("(O)388", "木材 (Wood)", "矿物材料"),
        ("(O)709", "硬木 (Hardwood)", "矿物材料"),
        ("(O)390", "石头 (Stone)", "矿物材料"),
        ("(O)72", "钻石 (Diamond)", "矿物材料"),
        ("(O)454", "上古水果 (Ancient Fruit)", "作物与酒"),
        ("(O)499", "上古种子 (Ancient Seeds)", "作物与酒"),
        ("(O)268", "杨桃 (Starfruit)", "作物与酒"),
        ("(O)486", "杨桃种子 (Starfruit Seeds)", "作物与酒"),
        ("(O)417", "宝石甜莓 (Sweet Gem Berry)", "作物与酒"),
        ("(O)348", "果酒 (Wine)", "作物与酒"),
        ("(O)253", "三倍浓缩咖啡 (Triple Shot Espresso)", "作物与酒"),
        ("(O)226", "香辣鳗鱼 (Spicy Eel)", "作物与酒"),
        ("(O)645", "铱制洒水器 (Iridium Sprinkler)", "农具机器"),
        ("(O)915", "加压喷头 (Pressure Nozzle)", "农具机器"),
        ("(BC)12", "小桶 (Keg)", "农具机器"),
        ("(BC)15", "罐头瓶 (Preserves Jar)", "农具机器"),
        ("(BC)163", "木桶/陈酿桶 (Cask)", "农具机器"),
        ("(BC)21", "宝石复制机 (Crystalarium)", "农具机器"),
        ("(BC)272", "自动抚摸机 (Auto-Petter)", "农具机器"),
        ("(BC)165", "自动采集器 (Auto-Grabber)", "农具机器"),
        ("(BC)9", "避雷针 (Lightning Rod)", "农具机器"),
        ("(BC)231", "太阳能板 (Solar Panel)", "农具机器"),
        ("(W)4", "银河剑 (Galaxy Sword)", "武器装备"),
        ("(W)62", "无限之刃 (Infinity Blade)", "武器装备"),
        ("(O)527", "铱环 (Iridium Band)", "武器装备"),
        ("(O)859", "幸运戒指 (Lucky Ring)", "武器装备"),
        ("(O)163", "传说之鱼 (Legend)", "鱼类图鉴"),
    ];
    raw.iter()
        .map(|(id, name, cat)| GameItemEntry {
            qualified_id: (*id).to_string(),
            display_name: (*name).to_string(),
            category: (*cat).to_string(),
            price: 0,
        })
        .collect()
}

// ==================== Pure-Rust Derived Analytics (Zero Computation in C#) ====================

#[derive(Debug, Clone)]
pub struct BundleRoomSummary {
    pub room_label: String,
    pub completed: usize,
    pub total: usize,
    pub bundles: Vec<RawBundleInfo>,
}


#[derive(Debug, Clone)]
pub struct DerivedDashboard {
    pub calendar_label: String,
    pub time_label: String,
    pub luck_tier: u8, // 0=worst .. 4=best
    pub luck_label: &'static str,
    pub luck_percent_label: String,
    pub weather_today_label: &'static str,
    pub weather_tomorrow_label: &'static str,
    pub weather_island_label: &'static str,
    pub today_reminders: Vec<String>,
    pub farm_todo_count: i32,
    pub room_summaries: Vec<BundleRoomSummary>,
    pub total_bundles: usize,
    pub completed_bundles: usize,
    pub missing_bundle_count: usize,
    pub npcs_sorted: Vec<RawNpcInfo>,
    pub npc_talked_today: usize,
    pub npc_gifted_today: usize,
    pub npc_maxed_hearts: usize,

    pub tool_upgrade: Option<RawToolUpgrade>,
    pub tool_upgrade_tier_label: String,
    pub tool_upgrade_status_label: String,
    pub tool_upgrade_pickup_hint: String,
    pub tool_upgrade_urgent: bool,

    pub geodes: RawGeodeInventory,
    pub geodes_total_inventory: i32,
    pub geodes_total_cracked: i32,

    pub town_special_orders: Vec<RawSpecialOrder>,
    pub qi_special_orders: Vec<RawSpecialOrder>,
    pub special_orders_active_count: usize,
    pub special_orders_urgent_count: usize,
    pub special_orders_summary: String,

    pub god_mode_used: bool,
    pub god_mode_audit: RawGodModeAudit,

    pub farmhands: Vec<RawFarmhandInfo>,
    pub farmhands_online_count: usize,
    pub farmhands_summary: String,

    pub fish_caught_ids: Vec<String>,
    pub fish_caught_count: usize,
}

pub fn format_stardew_time(time_of_day: i32) -> String {
    let h = (time_of_day / 100) % 24;
    let m = (time_of_day % 100).clamp(0, 59);
    format!("{h:02}:{m:02}")
}

pub fn season_to_cn(season: &str) -> &'static str {
    use crate::i18n::tr;
    match season.to_lowercase().as_str() {
        "spring" | "0" => tr("春季", "春季", "Spring"),
        "summer" | "1" => tr("夏季", "夏季", "Summer"),
        "fall" | "autumn" | "2" => tr("秋季", "秋季", "Fall"),
        "winter" | "3" => tr("冬季", "冬季", "Winter"),
        _ => tr("春季", "春季", "Spring"),
    }
}

pub fn weekday_to_cn(day_of_month: i32) -> &'static str {
    use crate::i18n::tr;
    match day_of_month % 7 {
        1 => tr("周一", "週一", "Mon"),
        2 => tr("周二", "週二", "Tue"),
        3 => tr("周三", "週三", "Wed"),
        4 => tr("周四", "週四", "Thu"),
        5 => tr("周五", "週五", "Fri"),
        6 => tr("周六", "週六", "Sat"),
        0 => tr("周日", "週日", "Sun"),
        _ => "",
    }
}

pub fn weather_to_cn(raw: &str) -> &'static str {
    use crate::i18n::tr;
    match raw.trim().to_lowercase().as_str() {
        "sun" | "sunny" | "0" => tr("晴天", "晴天", "Sunny"),
        "rain" | "1" => tr("下雨", "下雨", "Rain"),
        "wind" | "debris" | "2" => tr("微风", "微風", "Windy"),
        "storm" | "lightning" | "3" => tr("雷雨", "雷雨", "Storm"),
        "festival" | "4" => tr("节日晴天", "節日晴天", "Festival"),
        "snow" | "5" => tr("下雪", "下雪", "Snow"),
        "wedding" | "6" => tr("婚礼晴天", "婚禮晴天", "Wedding"),
        "greenrain" | "green_rain" => tr("绿雨", "綠雨", "Green Rain"),
        "" => tr("未知", "未知", "Unknown"),
        _ => tr("晴天", "晴天", "Sunny"),
    }
}

pub fn luck_analysis(daily_luck: f64) -> (u8, &'static str, String) {
    use crate::i18n::tr;
    let pct = (daily_luck * 100.0).round() as i32;
    let pct_label = if pct >= 0 {
        format!("+{pct}%")
    } else {
        format!("{pct}%")
    };
    if daily_luck >= 0.07 {
        (4, tr("极佳 · 星灵非常高兴", "極佳 · 星靈非常高興", "Very Happy · Best luck"), pct_label)
    } else if daily_luck >= 0.02 {
        (3, tr("良好 · 星灵心情不错", "良好 · 星靈心情不錯", "Good Humor · Good luck"), pct_label)
    } else if daily_luck > -0.02 {
        (2, tr("平平 · 星灵情绪稳定", "平平 · 星靈情緒穩定", "Neutral · Normal luck"), pct_label)
    } else if daily_luck > -0.07 {
        (1, tr("欠佳 · 星灵有点烦躁", "欠佳 · 星靈有點煩躁", "Displeased · Bad luck"), pct_label)
    } else {
        (0, tr("极差 · 星灵非常不满", "極差 · 星靈非常不滿", "Very Displeased · Worst luck"), pct_label)
    }
}

/// A bundle item whose name the game could not resolve because the mod that added it is
/// gone, so all we have is its raw ID (e.g. `FlashShifter.StardewValleyExpandedCP_Minnow`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrphanModItem {
    /// UniqueID of the mod that added the item, e.g. `FlashShifter.StardewValleyExpandedCP`.
    pub mod_id: String,
    /// Readable guess at the mod's name, e.g. `Stardew Valley Expanded`.
    pub mod_label: String,
    /// Readable item name, e.g. `Minnow`.
    pub name: String,
}

fn looks_like_raw_mod_id(s: &str) -> bool {
    !s.is_empty() && s.is_ascii() && !s.contains(' ') && s.contains('.') && s.contains('_')
}

/// Recognises an unresolved modded item from its display name (or its ID when the name is empty).
pub fn orphan_mod_item(item_id: &str, display_name: &str) -> Option<OrphanModItem> {
    let raw = if looks_like_raw_mod_id(display_name) {
        display_name
    } else if display_name.trim().is_empty() || display_name == item_id {
        item_id
    } else {
        return None;
    };
    // Drop a type qualifier such as "(O)".
    let raw = match raw.strip_prefix('(') {
        Some(rest) => rest.split_once(')').map(|(_, r)| r).unwrap_or(raw),
        None => raw,
    };
    if !looks_like_raw_mod_id(raw) {
        return None;
    }
    let (mod_id, item) = raw.split_once('_')?;
    if !mod_id.contains('.') || item.is_empty() {
        return None;
    }
    let name = item.replace('_', " ").split_whitespace().collect::<Vec<_>>().join(" ");
    let short = mod_id.rsplit('.').next().unwrap_or(mod_id);
    let short = ["CP", "JA", "DGA", "FTM", "MFM"]
        .iter()
        .find_map(|suf| short.strip_suffix(suf).filter(|r| r.chars().last().map(|c| c.is_lowercase()).unwrap_or(false)))
        .unwrap_or(short);
    Some(OrphanModItem { mod_id: mod_id.to_string(), mod_label: split_camel(short), name })
}

fn split_camel(s: &str) -> String {
    let mut out = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if i > 0 && c.is_uppercase() {
            let prev = chars[i - 1];
            let next_lower = chars.get(i + 1).map(|n| n.is_lowercase()).unwrap_or(false);
            if prev.is_lowercase() || prev.is_ascii_digit() || (prev.is_uppercase() && next_lower) {
                out.push(' ');
            }
        }
        out.push(c);
    }
    out
}

pub fn room_key_to_cn(room_key: &str) -> &'static str {
    match room_key.trim().to_lowercase().as_str() {
        "crafts room" | "craftsroom" => "工艺室",
        "pantry" => "茶水间",
        "fish tank" | "fishtank" => "鱼缸",
        "boiler room" | "boilerroom" => "锅炉房",
        "bulletin board" | "bulletinboard" => "布告栏",
        "vault" => "金库",
        "abandoned jojamart" | "abandonedjojamart" => "废弃 Joja 超市",
        _ => "其他房间",
    }
}

pub fn quality_to_cn(q: i32) -> &'static str {
    match q {
        1 => "银星",
        2 => "金星",
        4 => "铱星",
        _ => "普通",
    }
}

pub fn upgrade_level_to_cn(level: i32) -> &'static str {
    use crate::i18n::tr;
    match level {
        1 => tr("铜质", "銅質", "Copper"),
        2 => tr("钢质", "鋼質", "Steel"),
        3 => tr("金质", "金質", "Gold"),
        4 => tr("铱质", "銥質", "Iridium"),
        _ => tr("升级中", "升級中", "Upgrading"),
    }
}

fn next_season_key(season: &str) -> &'static str {
    match season.to_lowercase().as_str() {
        "spring" | "0" => "summer",
        "summer" | "1" => "fall",
        "fall" | "autumn" | "2" => "winter",
        "winter" | "3" => "spring",
        _ => "summer",
    }
}

/// Pure-Rust analytics engine: transforms raw C# API telemetry into complete dashboard metrics.
pub fn compute_derived_with_gifts(
    raw: &RawGameState,
    gifts: &crate::gift_guide::GiftCatalog,
) -> DerivedDashboard {
    let time_label = format_stardew_time(raw.time_of_day);
    let year = raw.year.max(1);
    let day = raw.day_of_month.max(1);
    let season_lbl = season_to_cn(&raw.season);
    let wk_lbl = weekday_to_cn(day);
    let calendar_label = if crate::i18n::active_lang().is_chinese() {
        format!("第 {year} 年 · {season_lbl} 第 {day} 日（{wk_lbl}）")
    } else {
        format!("Year {year} · {season_lbl} {day} ({wk_lbl})")
    };

    let (luck_tier, luck_label, luck_percent_label) = luck_analysis(raw.daily_luck);
    let weather_today_label = weather_to_cn(&raw.weather_today);
    let weather_tomorrow_label = if raw.is_green_rain_tomorrow {
        crate::i18n::tr("绿雨", "綠雨", "Green Rain")
    } else {
        weather_to_cn(&raw.weather_tomorrow)
    };
    let weather_island_label = weather_to_cn(&raw.weather_island_tomorrow);

    let mut today_reminders = Vec::new();
    if !raw.festival_today.is_empty() {
        today_reminders.push(format!("{} {}", crate::i18n::tr("今日节日：", "今日節日：", "Festival today:"), raw.festival_today));
    }
    if raw.is_wedding_today {
        today_reminders.push(crate::i18n::tr("今日婚礼", "今日婚禮", "Wedding today").into());
    }
    if !raw.birthday_npcs.is_empty() {
        let is_zh = crate::i18n::active_lang().is_chinese();
        let sep = if is_zh { "、" } else { ", " };
        let owned_idx = crate::gift_guide::OwnedItemIndex::from_raw(&raw.owned_items);
        let bring_lbl = crate::i18n::tr("推荐带：", "推薦帶：", "Bring: ");
        let entries: Vec<String> = raw
            .birthday_npcs
            .iter()
            .map(|bname| {
                let canonical = raw
                    .npcs
                    .iter()
                    .find(|n| {
                        n.is_birthday_today
                            && (n.display_name.eq_ignore_ascii_case(bname)
                                || n.name.eq_ignore_ascii_case(bname))
                    })
                    .map(|n| n.name.as_str())
                    .unwrap_or(bname.as_str());
                match gifts.birthday_recommendation(canonical, bname, &owned_idx, is_zh) {
                    Some(rec) => {
                        if is_zh {
                            format!("{bname}（{bring_lbl}{rec}）")
                        } else {
                            format!("{bname} ({bring_lbl}{rec})")
                        }
                    }
                    None => bname.clone(),
                }
            })
            .collect();
        today_reminders.push(format!(
            "{} {}",
            crate::i18n::tr("今日生日：", "今日生日：", "Birthday today:"),
            entries.join(sep)
        ));
    }
    if raw.traveling_cart_today {
        today_reminders.push(crate::i18n::tr("旅行货车（猪车）今日营业", "旅行貨車今日營業", "Traveling Cart is open today").into());
    }
    if raw.bookseller_today {
        today_reminders.push(crate::i18n::tr("书商今日在镇上营业", "書商今日在鎮上營業", "Bookseller is in town today").into());
    }
    if raw.queen_of_sauce_today {
        today_reminders.push(crate::i18n::tr("电视「酱料女皇」今日播出", "電視「醬料女皇」今日播出", "The Queen of Sauce airs on TV today").into());
    }
    if raw.is_green_rain_tomorrow {
        today_reminders.push(crate::i18n::tr("明日将迎来特殊天气：绿雨", "明日將迎來特殊天氣：綠雨", "Special weather tomorrow: Green Rain").into());
    }
    if let Some(ref tu) = raw.tool_being_upgraded {
        if tu.ready_to_pickup || tu.days_left <= 0 {
            let name = if tu.display_name.is_empty() { &tu.tool_name } else { &tu.display_name };
            today_reminders.push(if crate::i18n::active_lang().is_chinese() {
                format!("克林特铁匠铺：{name} 升级已完工，可前往领取")
            } else {
                format!("Clint's Blacksmith: {name} upgrade is ready for pickup")
            });
        }
    }

    let farm_todo_count = raw.farm_crops_ready
        + raw.farm_crops_need_water
        + raw.greenhouse_crops_ready
        + raw.machines_ready
        + raw.animals_unpetted
        + raw.animals_produce_ready;

    // Group bundles by room in Rust
    let mut room_map: BTreeMap<String, Vec<RawBundleInfo>> = BTreeMap::new();
    let mut missing_bundle_count = 0usize;
    let mut completed_bundles = 0usize;
    for b in &raw.bundles {
        if b.is_complete {
            completed_bundles += 1;
        } else {
            for item in &b.items {
                if !item.submitted {
                    missing_bundle_count += 1;
                }
            }
        }
        room_map.entry(b.room_key.clone()).or_default().push(b.clone());
    }

    let mut room_summaries: Vec<BundleRoomSummary> = room_map
        .into_iter()
        .map(|(rk, mut bundles)| {
            bundles.sort_by_key(|b| (b.is_complete, b.bundle_id));
            let done = bundles.iter().filter(|b| b.is_complete).count();
            let tot = bundles.len();
            BundleRoomSummary {
                room_label: room_key_to_cn(&rk).to_string(),
                completed: done,
                total: tot,
                bundles,
            }
        })
        .collect();
    room_summaries.sort_by_key(|r| (r.completed == r.total, r.room_label.clone()));

    let mut npcs_sorted = raw.npcs.clone();
    npcs_sorted.sort_by(|a, b| {
        b.is_birthday_today
            .cmp(&a.is_birthday_today)
            .then_with(|| b.points.cmp(&a.points))
            .then_with(|| a.display_name.cmp(&b.display_name))
    });

    let npc_talked_today = npcs_sorted.iter().filter(|n| n.talked_today).count();
    let npc_gifted_today = npcs_sorted.iter().filter(|n| n.gifts_today > 0).count();
    let npc_maxed_hearts = npcs_sorted
        .iter()
        .filter(|n| n.max_hearts > 0 && n.hearts >= n.max_hearts)
        .count();

    let is_zh = crate::i18n::active_lang().is_chinese();

    // Tool upgrade summary
    let (tool_upgrade, tool_upgrade_tier_label, tool_upgrade_status_label, tool_upgrade_pickup_hint, tool_upgrade_urgent) =
        if let Some(tu) = raw.tool_being_upgraded.clone() {
            let tier = upgrade_level_to_cn(tu.upgrade_level).to_string();
            let ready = tu.ready_to_pickup || tu.days_left <= 0;
            let name = if tu.display_name.is_empty() { tu.tool_name.clone() } else { tu.display_name.clone() };
            if ready {
                let status = if is_zh {
                    format!("{name}（{tier}）已完工！可前往克林特铁匠铺领取")
                } else {
                    format!("{name} ({tier}) is ready at Clint's!")
                };
                let hint = crate::i18n::tr(
                    "今日 09:00–16:00 可在铁匠铺领取（社区中心完工后周五休业）",
                    "今日 09:00–16:00 可在鐵匠鋪領取（社區中心完工後週五休業）",
                    "Pick up at Blacksmith 09:00–16:00 (closed Fri after CC)",
                )
                .to_string();
                (Some(tu), tier, status, hint, true)
            } else {
                let rem = tu.days_left.max(1);
                let target_total = day + rem;
                let (pick_season, pick_day) = if target_total <= 28 {
                    (season_lbl, target_total)
                } else {
                    (season_to_cn(next_season_key(&raw.season)), ((target_total - 1) % 28) + 1)
                };
                let pick_wk = weekday_to_cn(pick_day);
                let status = if is_zh {
                    format!("{name}（{tier}）升级中 · 剩余 {rem} 天")
                } else {
                    format!("{name} ({tier}) upgrading · {rem}d left")
                };
                let hint = if is_zh {
                    format!("预计 {pick_season} 第 {pick_day} 日（{pick_wk}）可取")
                } else {
                    format!("Est. pickup: {pick_season} {pick_day} ({pick_wk})")
                };
                (Some(tu), tier, status, hint, false)
            }
        } else {
            (
                None,
                String::new(),
                crate::i18n::tr("当前无升级中工具", "目前無升級中工具", "No tool upgrading").to_string(),
                String::new(),
                false,
            )
        };

    // Geode inventory summary
    let geodes = raw.geodes.clone();
    let geodes_sum = geodes.geode
        + geodes.frozen_geode
        + geodes.magma_geode
        + geodes.omni_geode
        + geodes.artifact_trove
        + geodes.golden_coconut
        + geodes.mystery_box
        + geodes.golden_mystery_box;
    let geodes_total_inventory = geodes.total_in_inventory.max(geodes_sum);
    let geodes_total_cracked = geodes.total_cracked;

    // Special orders (Town vs Qi)
    let mut town_special_orders = Vec::new();
    let mut qi_special_orders = Vec::new();
    for order in &raw.special_orders {
        if order.order_type.eq_ignore_ascii_case("qi") {
            qi_special_orders.push(order.clone());
        } else {
            town_special_orders.push(order.clone());
        }
    }
    town_special_orders.sort_by_key(|o| (o.is_complete, o.days_left));
    qi_special_orders.sort_by_key(|o| (o.is_complete, o.days_left));
    let special_orders_active_count = town_special_orders.len() + qi_special_orders.len();
    let special_orders_urgent_count = town_special_orders
        .iter()
        .chain(qi_special_orders.iter())
        .filter(|o| !o.is_complete && o.days_left <= 2)
        .count();
    let special_orders_summary = if special_orders_active_count == 0 {
        crate::i18n::tr("当前无进行中的特殊订单", "目前無進行中的特殊訂單", "No active special orders").to_string()
    } else if is_zh {
        let mut s = format!("城镇 {} · 齐先生 {}", town_special_orders.len(), qi_special_orders.len());
        if special_orders_urgent_count > 0 {
            s.push_str(&format!("（{special_orders_urgent_count} 项即将到期）"));
        }
        s
    } else {
        let mut s = format!("Town {} · Qi {}", town_special_orders.len(), qi_special_orders.len());
        if special_orders_urgent_count > 0 {
            s.push_str(&format!(" ({special_orders_urgent_count} urgent)"));
        }
        s
    };

    // God-mode audit
    let god_mode_audit = raw.god_mode_audit.clone();
    let god_mode_used = god_mode_audit.used || god_mode_audit.action_count > 0;

    // Farmhands summary
    let farmhands = raw.farmhands.clone();
    let farmhands_online_count = farmhands.iter().filter(|f| f.is_online).count();
    let farmhands_summary = if farmhands.is_empty() {
        String::new()
    } else if is_zh {
        format!("共 {} 位农夫 · {} 人在线", farmhands.len(), farmhands_online_count)
    } else {
        format!("{} farmers · {} online", farmhands.len(), farmhands_online_count)
    };

    // Caught fish
    let fish_caught_ids = raw.fish_caught_ids.clone();
    let fish_caught_count = fish_caught_ids.len();

    DerivedDashboard {
        calendar_label,
        time_label,
        luck_tier,
        luck_label,
        luck_percent_label,
        weather_today_label,
        weather_tomorrow_label,
        weather_island_label,
        today_reminders,
        farm_todo_count,
        room_summaries,
        total_bundles: raw.bundles.len(),
        completed_bundles,
        missing_bundle_count,
        npcs_sorted,
        npc_talked_today,
        npc_gifted_today,
        npc_maxed_hearts,
        tool_upgrade,
        tool_upgrade_tier_label,
        tool_upgrade_status_label,
        tool_upgrade_pickup_hint,
        tool_upgrade_urgent,
        geodes,
        geodes_total_inventory,
        geodes_total_cracked,
        town_special_orders,
        qi_special_orders,
        special_orders_active_count,
        special_orders_urgent_count,
        special_orders_summary,
        god_mode_used,
        god_mode_audit,
        farmhands,
        farmhands_online_count,
        farmhands_summary,
        fish_caught_ids,
        fish_caught_count,
    }
}

// ==================== Save-MTIME-Aware Persistent Cache ====================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheFreshness {
    /// Live stream from running game
    Live,
    /// Offline cache matches save file mtime exactly (instant resume without opening save!)
    ExactMatch,
    /// Save file was modified after last cache capture
    SaveUpdated,
    /// Cached save folder no longer exists on disk
    SaveMissing,
}

impl CacheFreshness {
    pub fn badge_label(self) -> &'static str {
        match self {
            Self::Live => "● 实时同步中",
            Self::ExactMatch => "离线缓存 · 存档未变",
            Self::SaveUpdated => "存档已更新 · 进入游戏自动同步",
            Self::SaveMissing => "历史缓存",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedCompanionRecord {
    pub save_folder: String,
    pub save_mtime_secs: u64,
    pub cached_at_unix: u64,
    pub state: RawGameState,
}

pub fn companion_cache_dir() -> PathBuf {
    let dir = AppConfig::data_root_dir().join("companion_cache");
    let _ = fs::create_dir_all(&dir);
    dir
}

/// Computes the latest modification timestamp (Unix seconds) of a Stardew Valley save folder
/// by checking its main save XML and SaveGameInfo files.
pub fn compute_save_mtime(save_roots: &[PathBuf], save_folder: &str) -> Option<u64> {
    if save_folder.is_empty() {
        return None;
    }
    let mut newest: Option<u64> = None;
    for root in save_roots {
        let dir = root.join(save_folder);
        if !dir.is_dir() {
            continue;
        }
        for candidate in [dir.join(save_folder), dir.join("SaveGameInfo")] {
            if let Ok(meta) = fs::metadata(&candidate) {
                if let Ok(modified) = meta.modified() {
                    if let Ok(dur) = modified.duration_since(UNIX_EPOCH) {
                        let secs = dur.as_secs();
                        newest = Some(newest.map_or(secs, |prev| prev.max(secs)));
                    }
                }
            }
        }
    }
    newest
}

pub fn sanitize_cache_filename(save_folder: &str) -> String {
    save_folder
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

pub fn save_cached_state(
    cache_dir: &Path,
    save_roots: &[PathBuf],
    state: &RawGameState,
) -> Result<(), String> {
    if !state.is_loaded || state.save_folder.trim().is_empty() {
        return Ok(());
    }
    let _ = fs::create_dir_all(cache_dir);
    let mtime = compute_save_mtime(save_roots, &state.save_folder).unwrap_or(0);
    let now_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let record = CachedCompanionRecord {
        save_folder: state.save_folder.clone(),
        save_mtime_secs: mtime,
        cached_at_unix: now_unix,
        state: state.clone(),
    };
    let filename = format!("{}.json", sanitize_cache_filename(&state.save_folder));
    let target = cache_dir.join(filename);
    let json = serde_json::to_string(&record).map_err(|e| format!("缓存序列化失败: {e}"))?;
    fs::write(&target, json).map_err(|e| format!("写入看板缓存失败: {e}"))
}

pub fn load_all_cached_states(
    cache_dir: &Path,
    save_roots: &[PathBuf],
) -> Vec<(CachedCompanionRecord, CacheFreshness)> {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&p) else {
            continue;
        };
        let Ok(rec) = serde_json::from_str::<CachedCompanionRecord>(&raw) else {
            continue;
        };
        let freshness = match compute_save_mtime(save_roots, &rec.save_folder) {
            None => CacheFreshness::SaveMissing,
            Some(cur_mtime) if rec.save_mtime_secs == 0 || cur_mtime == rec.save_mtime_secs => {
                CacheFreshness::ExactMatch
            }
            Some(_) => CacheFreshness::SaveUpdated,
        };
        out.push((rec, freshness));
    }
    out.sort_by_key(|a| std::cmp::Reverse(a.0.cached_at_unix));
    out
}

// ==================== Companion Mod Installation (Direct to Game Dir) ====================

/// Local install compared with this app's Companion, not the running game's handshake
/// or a remote release. Matching manifest versions alone do not verify the DLL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompanionVersionStatus {
    Current,
    Older,
    Newer,
    DifferentBuild,
    VersionOnly,
    Unknown,
    MissingDll,
    IncompatibleDll,
}

#[derive(Debug, Clone)]
pub enum CompanionInstallStatus {
    Installed {
        path: PathBuf,
        version: Option<semver::Version>,
        version_status: CompanionVersionStatus,
        /// Mode the companion was last installed with ("sync", "standalone" or "off").
        bridge_mode: String,
    },
    NotInstalled {
        target_path: PathBuf,
    },
    NoGameDir,
}

fn companion_source_candidates() -> Vec<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // The portable updater replaces this sidecar alongside the binary.
            candidates.push(dir.join("Companion"));
            if let Some(contents) = dir.parent() {
                candidates.push(contents.join("Resources/Companion"));
                candidates.push(contents.join("share/junimobox/Companion"));
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(data) = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()) {
            candidates.push(data.join("junimobox/Companion"));
        } else if let Some(home) = std::env::var_os("HOME") {
            candidates.push(PathBuf::from(home).join(".local/share/junimobox/Companion"));
        }
    }
    candidates.push(PathBuf::from("companion_mod/bin/Release/net6.0"));
    candidates.push(PathBuf::from("companion_mod/prebuilt"));
    candidates.push(PathBuf::from("dist/Companion"));
    candidates.push(PathBuf::from("companion_mod"));

    candidates
}

struct DiskCompanion<'a> {
    path: &'a Path,
    dll: Vec<u8>,
    manifest: String,
    version: semver::Version,
}

fn read_disk_companion(dir: &Path, allow_source_manifest: bool) -> Option<DiskCompanion<'_>> {
    let dll = fs::read(dir.join(COMPANION_DLL)).ok()?;
    let manifest = match fs::read_to_string(dir.join("manifest.json")) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && allow_source_manifest => {
            // Local dotnet output usually contains the DLL but not a manifest.
            COMPANION_MANIFEST_JSON.to_owned()
        }
        Err(_) => return None,
    };
    let value: Value = serde_json::from_str(manifest.trim_start_matches('\u{feff}')).ok()?;
    if value["UniqueID"] != COMPANION_UNIQUE_ID || value["EntryDll"] != COMPANION_DLL {
        return None;
    }
    let version = value["Version"].as_str()?.trim();
    // A dev package may intentionally include an older prebuilt. Never label
    // the old DLL with the newer source manifest if they get mixed on disk.
    if !companion_bytes_support_latest(&dll) || !contains_utf16le_ascii(&dll, version) {
        return None;
    }
    let version = semver::Version::parse(version).ok()?;
    Some(DiskCompanion { path: dir, dll, manifest, version })
}

// Prefer the app's declared version and otherwise the newest honest dev source.
fn find_compatible_companion(candidates: &[PathBuf]) -> Option<DiskCompanion<'_>> {
    let expected = semver::Version::parse(COMPANION_VERSION).ok();
    let mut best: Option<DiskCompanion<'_>> = None;
    for dir in candidates {
        let Some(candidate) = read_disk_companion(dir, true) else { continue };
        if expected.as_ref() == Some(&candidate.version) {
            return Some(candidate);
        }
        if best.as_ref().is_none_or(|old| candidate.version.cmp_precedence(&old.version).is_gt()) {
            best = Some(candidate);
        }
    }
    best
}

/// Show the embedded source as available even when a legacy updater copied
/// only the executable and left obsolete package sidecars next to it.
pub fn companion_payload_available() -> bool {
    EMBEDDED_COMPANION_DLL.is_some()
        || find_compatible_companion(&companion_source_candidates()).is_some()
}

// A carry-forward Nightly must not undo a newer, working installation just
// because its intentionally older embedded DLL has different bytes.
fn keep_newer_for_transition(current: Option<&DiskCompanion<'_>>, tag: Option<&str>, version: &str) -> bool {
    tag == Some("v4.3.5-nightly.20261218")
        && version == "4.3.5-nightly.20261218"
        && current.is_some_and(|installed| {
            semver::Version::parse(COMPANION_VERSION)
                .is_ok_and(|bundled| installed.version.cmp_precedence(&bundled).is_gt())
        })
}

fn transition_carries_older(current: Option<&DiskCompanion<'_>>) -> bool {
    keep_newer_for_transition(current, option_env!("JUNIMO_TRANSITION_NIGHTLY"), env!("CARGO_PKG_VERSION"))
}

fn companion_needs_sync(
    embedded: Option<&[u8]>,
    candidates: &[PathBuf],
    installed_dir: &Path,
) -> bool {
    let installed = read_disk_companion(installed_dir, false);
    if let Some(bytes) = embedded {
        if transition_carries_older(installed.as_ref()) { return false; }
        return installed.is_none_or(|current| {
            current.version.to_string() != COMPANION_VERSION || current.dll != bytes
        });
    }
    match (installed, find_compatible_companion(candidates)) {
        (None, _) => true,
        (Some(current), Some(bundle)) if !current.version.cmp_precedence(&bundle.version).is_gt() => {
            current.dll != bundle.dll || current.version != bundle.version
        }
        _ => false, // A development fallback must not downgrade a working newer install.
    }
}

/// Best-effort on-demand build when running from a source tree without a prebuilt DLL
/// and the user has the .NET SDK + Stardew Valley installed locally.
fn try_build_companion_on_demand(game_dir: &Path) -> Option<(PathBuf, crate::util::TempPathGuard)> {
    let mut src_candidates = vec![PathBuf::from("companion_mod")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(contents) = exe.parent().and_then(|p| p.parent()) {
            src_candidates.push(contents.join("Resources/Companion/src"));
        }
        if let Some(dir) = exe.parent() {
            src_candidates.push(dir.join("Companion/src"));
        }
    }
    let src_dir = src_candidates
        .into_iter()
        .find(|d| d.join("JunimoBox.Companion.csproj").is_file())?;

    let dotnet = ["dotnet", "/opt/homebrew/bin/dotnet", "/usr/local/share/dotnet/dotnet"]
        .into_iter()
        .find(|bin| {
            std::process::Command::new(bin)
                .arg("--version")
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        })?;

    // Copy C# source into a writable temp directory so building works even inside a read-only .app bundle
    let build_dir = crate::util::unique_temp_path("junimobox_companion_build", "");
    fs::create_dir(&build_dir).ok()?;
    let guard = crate::util::TempPathGuard::new(build_dir.clone());
    for fname in [
        "JunimoBox.Companion.csproj",
        "ModEntry.cs",
        "IGenericModConfigMenuApi.cs",
        "manifest.json",
        "THIRD_PARTY_NOTICES.md",
    ] {
        let from = src_dir.join(fname);
        fs::copy(&from, build_dir.join(fname)).ok()?;
    }
    let csproj = build_dir.join("JunimoBox.Companion.csproj");
    let game_arg = format!("-p:GamePath={}", game_dir.display());
    let ok = std::process::Command::new(dotnet)
        .args(["build", &csproj.to_string_lossy(), "-c", "Release", &game_arg])
        .status()
        .map(|st| st.success())
        .unwrap_or(false);
    if ok {
        let out_dir = build_dir.join("bin/Release/net6.0");
        if companion_dll_supports_latest(&out_dir.join(COMPANION_DLL)) {
            return Some((out_dir, guard));
        }
    }
    None
}

/// Finds every standalone config-menu mod under `mods_dir`, the way SMAPI does:
/// any folder (including nested ones such as `Mods/Frameworks/...`, renamed folders and
/// symlinked/junctioned library entries) whose manifest.json declares its UniqueID.
/// Folders starting with `.` are ignored, like SMAPI ignores them.
pub fn find_standalone_config_menu(mods_dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    scan_for_config_menu(mods_dir, 0, &mut found);
    found
}

fn scan_for_config_menu(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    const MAX_DEPTH: usize = 5;
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.')
            || name.eq_ignore_ascii_case(COMPANION_MOD_FOLDER)
            || name.eq_ignore_ascii_case("JunimoBox.GmcmBridge")
        {
            continue;
        }
        let manifest = path.join("manifest.json");
        if manifest.is_file() {
            // A folder with a manifest is a mod; SMAPI does not look inside it for more mods.
            if manifest_unique_id(&manifest)
                .map(|id| id.eq_ignore_ascii_case(STANDALONE_CONFIG_MENU_ID))
                .unwrap_or(false)
            {
                found.push(path);
            }
        } else if depth < MAX_DEPTH {
            scan_for_config_menu(&path, depth + 1, found);
        }
    }
}

fn manifest_unique_id(manifest: &Path) -> Option<String> {
    let raw = fs::read_to_string(manifest).ok()?;
    let raw = raw.trim_start_matches('\u{feff}');
    let v: Value = json5::from_str(raw).ok()?;
    v.as_object()?
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("UniqueID"))
        .and_then(|(_, v)| v.as_str())
        .map(|s| s.trim().to_string())
}

/// Mode string written to [`COMPANION_MODE_FILE`] for the companion to read at startup.
/// The companion's UniqueID never changes; only how it serves config menus does.
pub fn resolve_companion_mode(mode: Option<ConfigBridgeMode>, standalone_present: bool) -> &'static str {
    match mode {
        Some(ConfigBridgeMode::Off) => "off",
        // A standalone menu that is actually installed always wins: mirror it.
        _ if standalone_present => "sync",
        Some(ConfigBridgeMode::Sync) => "sync",
        Some(ConfigBridgeMode::Standalone) | None => "standalone",
    }
}

fn copy_dir_contents(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("创建目录失败: {e}"))?;
    let entries = fs::read_dir(src).map_err(|e| format!("读取伴生模组源目录失败: {e}"))?;
    for entry in entries.flatten() {
        let p = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        // Skip source/build junk if copying from dev tree
        if matches!(
            name_str.as_ref(),
            "bin" | "obj" | ".DS_Store" | "ModEntry.cs" | "IGenericModConfigMenuApi.cs" | "JunimoBox.Companion.csproj"
                | "config.json" | COMPANION_MODE_FILE
        ) {
            continue;
        }
        let target = dst.join(&name);
        if p.is_file() {
            fs::copy(&p, &target).map_err(|e| format!("复制伴生模组文件失败: {e}"))?;
        }
    }
    Ok(())
}

// The desktop owns the mode file, but a user's config is not bundle content.
// Carry only this allowlisted ordinary file into the new installation.
fn preserve_companion_config(previous: &Path, stage: &Path) -> Result<(), String> {
    let dir = match fs::symlink_metadata(previous) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("无法读取现有伴生模组目录: {e}")),
    };
    if !dir.is_dir() || crate::util::is_symlink_or_reparse_point(&dir) {
        return Err("现有伴生模组目录不是普通目录，未替换该路径。".into());
    }
    let path = previous.join("config.json");
    let meta = match fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(format!("无法读取伴生模组配置: {e}")),
    };
    if !meta.is_file() || crate::util::is_symlink_or_reparse_point(&meta) {
        return Err("现有伴生模组配置不是普通文件，未替换该模组。".into());
    }
    fs::copy(path, stage.join("config.json"))
        .map_err(|e| format!("无法保留伴生模组配置，未替换该模组: {e}"))?;
    Ok(())
}

fn write_companion_manifest(
    dst_dir: &Path,
    mode: Option<ConfigBridgeMode>,
    standalone_present: bool,
    manifest_json: &str,
) -> Result<&'static str, String> {
    let companion_mode = resolve_companion_mode(mode, standalone_present);
    // Preserve the shipped manifest's actual ID, version, and requirements.
    // Only the optional GMCM dependency is a per-install adjustment.
    let mut manifest: Value = serde_json::from_str(manifest_json.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("读取随附的伴生模组 manifest.json 失败: {e}"))?;
    if manifest["UniqueID"] != COMPANION_UNIQUE_ID || manifest["EntryDll"] != COMPANION_DLL {
        return Err("随附的伴生模组清单与入口文件不匹配。".into());
    }
    let mut deps = manifest.get("Dependencies").and_then(Value::as_array)
        .cloned().unwrap_or_default();
    if companion_mode == "off" {
        // Keep every non-GMCM dependency specified by the bundle.
        deps.retain(|dep| dep["UniqueID"] != STANDALONE_CONFIG_MENU_ID);
    } else if !deps.iter().any(|dep| dep["UniqueID"] == STANDALONE_CONFIG_MENU_ID) {
        deps.push(serde_json::json!({ "UniqueID": STANDALONE_CONFIG_MENU_ID, "IsRequired": false }));
    }
    if deps.is_empty() {
        manifest.as_object_mut().expect("checked manifest object").remove("Dependencies");
    } else {
        manifest["Dependencies"] = deps.into();
    }
    let pretty = serde_json::to_string_pretty(&manifest).map_err(|e| format!("{e}"))?;
    fs::write(dst_dir.join("manifest.json"), pretty)
        .map_err(|e| format!("写入伴生模组 manifest.json 失败: {e}"))?;
    fs::write(dst_dir.join(COMPANION_MODE_FILE), companion_mode)
        .map_err(|e| format!("写入伴生模组模式文件失败: {e}"))?;
    Ok(companion_mode)
}

fn remove_path_safely(p: &Path) -> Result<(), String> {
    let Ok(meta) = fs::symlink_metadata(p) else {
        return Ok(());
    };
    if crate::util::is_symlink_or_reparse_point(&meta) {
        #[cfg(target_os = "windows")]
        {
            fs::remove_dir(p)
                .or_else(|_| fs::remove_file(p))
                .map_err(|e| format!("移除链接失败: {e}"))?;
        }
        #[cfg(not(target_os = "windows"))]
        {
            fs::remove_file(p).map_err(|e| format!("移除符号链接失败: {e}"))?;
        }
    } else if meta.is_dir() {
        fs::remove_dir_all(p).map_err(|e| format!("移除目录失败: {e}"))?;
    } else {
        fs::remove_file(p).map_err(|e| format!("移除文件失败: {e}"))?;
    }
    Ok(())
}

/// Installs JunimoBox.Companion directly into `<game_dir>/Mods/JunimoBox.Companion`.
pub fn install_companion_to_game_dir(
    game_dir: &Path,
    mode: Option<ConfigBridgeMode>,
) -> Result<CompanionInstallStatus, String> {
    let _lock = COMPANION_INSTALL_LOCK
        .lock()
        .map_err(|_| "伴生模组安装锁不可用。".to_owned())?;
    if crate::process_ctrl::is_stardew_process_running() {
        return Err("请关闭游戏后再安装伴生模组。".into());
    }
    install_selected_companion(
        game_dir,
        mode,
        EMBEDDED_COMPANION_DLL,
        &companion_source_candidates(),
    )
}

enum CompanionSource<'a> {
    Embedded(&'a [u8]),
    Directory(DiskCompanion<'a>),
}

fn install_selected_companion(
    game_dir: &Path,
    mode: Option<ConfigBridgeMode>,
    embedded: Option<&[u8]>,
    candidates: &[PathBuf],
) -> Result<CompanionInstallStatus, String> {
    // Do not fall back to an unrelated on-disk DLL. A compatible newer
    // installation in this game's own Mods folder is preserved on this Nightly.
    if let Some(bytes) = embedded {
        if option_env!("JUNIMO_TRANSITION_NIGHTLY") == Some("v4.3.5-nightly.20261218") {
            let dst = game_dir.join("Mods").join(COMPANION_MOD_FOLDER);
            if transition_carries_older(read_disk_companion(&dst, false).as_ref()) {
                return Ok(inspect_companion_status(Some(game_dir)));
            }
        }
        return install_companion_from_source(game_dir, mode, CompanionSource::Embedded(bytes));
    }

    let dst = game_dir.join("Mods").join(COMPANION_MOD_FOLDER);
    let available = find_compatible_companion(candidates);
    let installed = read_disk_companion(&dst, false);
    let should_build = available.as_ref().is_none_or(|source| source.version.to_string() != COMPANION_VERSION)
        && installed.as_ref().is_none_or(|current| current.version.to_string() != COMPANION_VERSION);
    let built = should_build.then(|| try_build_companion_on_demand(game_dir)).flatten();
    let built_source = built.as_ref().and_then(|(dir, _)| read_disk_companion(dir, true));
    let mut chosen = built_source.or(available);
    if let Some(current) = installed {
        if chosen.as_ref().is_none_or(|candidate| current.version.cmp_precedence(&candidate.version).is_gt()) {
            chosen = Some(current);
        }
    }
    let chosen = chosen.ok_or_else(|| "未找到兼容的伴生模组 DLL。请安装 .NET SDK 并从包含 SMAPI 的游戏目录构建伴生模组；现有模组未被修改。".to_string())?;
    install_companion_from_source(game_dir, mode, CompanionSource::Directory(chosen))
}

fn install_companion_from_source(
    game_dir: &Path,
    mode: Option<ConfigBridgeMode>,
    source: CompanionSource<'_>,
) -> Result<CompanionInstallStatus, String> {
    let (expected_dll, manifest_json) = match &source {
        CompanionSource::Embedded(bytes) => {
            if !companion_bytes_support_latest(bytes)
                || !contains_utf16le_ascii(bytes, COMPANION_VERSION)
            {
                return Err("内置伴生模组 DLL 与清单不匹配，现有模组未被修改。".into());
            }
            (*bytes, COMPANION_MANIFEST_JSON)
        }
        CompanionSource::Directory(disk) => (disk.dll.as_slice(), disk.manifest.as_str()),
    };
    let mods_dir = game_dir.join("Mods");
    fs::create_dir_all(&mods_dir).map_err(|e| format!("无法创建游戏 Mods 目录: {e}"))?;
    let token = format!("{}-{}", std::process::id(), crate::util::next_unique_seq());
    let dst = mods_dir.join(COMPANION_MOD_FOLDER);
    let stage = mods_dir.join(format!(".junimobox-companion-stage-{token}"));
    let previous = mods_dir.join(format!(".junimobox-companion-previous-{token}"));
    fs::create_dir(&stage).map_err(|e| format!("创建伴生模组暂存目录失败: {e}"))?;
    let _stage_guard = crate::util::TempPathGuard::new(stage.clone());
    match &source {
        CompanionSource::Embedded(_) => {
            fs::write(stage.join(COMPANION_DLL), expected_dll)
                .map_err(|e| format!("写入内置伴生模组失败: {e}"))?;
            fs::write(stage.join("THIRD_PARTY_NOTICES.md"), COMPANION_NOTICES)
                .map_err(|e| format!("写入伴生模组许可说明失败: {e}"))?;
        }
        CompanionSource::Directory(disk) => copy_dir_contents(disk.path, &stage)?,
    }
    if fs::read(stage.join(COMPANION_DLL)).map_or(true, |bytes| bytes != expected_dll) {
        return Err("暂存伴生模组 DLL 校验失败。".into());
    }
    write_companion_manifest(
        &stage, mode, !find_standalone_config_menu(&mods_dir).is_empty(), manifest_json,
    )?;
    preserve_companion_config(&dst, &stage)?;

    let had_previous = match fs::symlink_metadata(&dst) {
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        Err(e) => return Err(format!("无法读取现有伴生模组目录: {e}")),
    };
    if had_previous {
        fs::rename(&dst, &previous).map_err(|e| format!("保留现有伴生模组失败: {e}"))?;
    }
    if let Err(e) = fs::rename(&stage, &dst) {
        if had_previous {
            fs::rename(&previous, &dst).map_err(|restore| {
                format!("安装伴生模组失败: {e}；恢复原目录失败: {restore}；原目录保存在 {}", previous.display())
            })?;
        }
        return Err(format!("安装伴生模组失败: {e}"));
    }
    if had_previous {
        let _ = remove_path_safely(&previous);
    }
    let _ = remove_path_safely(&mods_dir.join("JunimoBox.GmcmBridge"));
    Ok(inspect_companion_status(Some(game_dir)))
}

/// Uninstalls JunimoBox.Companion directly from `<game_dir>/Mods/JunimoBox.Companion`.
pub fn uninstall_companion_from_game_dir(game_dir: &Path) -> Result<(), String> {
    let _lock = COMPANION_INSTALL_LOCK
        .lock()
        .map_err(|_| "伴生模组安装锁不可用。".to_owned())?;
    if crate::process_ctrl::is_stardew_process_running() {
        return Err("请关闭游戏后再移除伴生模组。".into());
    }
    let mods_dir = game_dir.join("Mods");
    remove_path_safely(&mods_dir.join(COMPANION_MOD_FOLDER))?;
    let _ = remove_path_safely(&mods_dir.join("JunimoBox.GmcmBridge"));
    Ok(())
}

/// Ensures JunimoBox.Companion is linked into an isolated `--mods-path` profile directory
/// from the game directory's `Mods/JunimoBox.Companion` when enabled, or removed when disabled.
pub fn ensure_companion_in_profile(
    game_dir: &Path,
    profile_mods_dir: &Path,
    enabled: bool,
    mode: Option<ConfigBridgeMode>,
) -> Result<bool, String> {
    let _lock = COMPANION_INSTALL_LOCK
        .lock()
        .map_err(|_| "伴生模组安装锁不可用。".to_owned())?;
    if crate::process_ctrl::is_stardew_process_running() {
        return Err("请关闭游戏后再同步伴生模组。".into());
    }
    let profile_dst = profile_mods_dir.join(COMPANION_MOD_FOLDER);
    let _ = remove_path_safely(&profile_mods_dir.join("JunimoBox.GmcmBridge"));

    if !enabled {
        let _ = remove_path_safely(&profile_dst);
        return Ok(false);
    }

    let game_companion = game_dir.join("Mods").join(COMPANION_MOD_FOLDER);
    // Refresh the game-folder copy whenever it is missing, lacks the DLL, or differs from the
    // DLL bundled with this JunimoBox build (an older install must never shadow a newer one).
    let candidates = companion_source_candidates();
    if companion_needs_sync(EMBEDDED_COMPANION_DLL, &candidates, &game_companion) {
        if let Err(error) = install_selected_companion(game_dir, mode, EMBEDDED_COMPANION_DLL, &candidates) {
            // A failed upgrade must not let an earlier projected DLL shadow it
            // on this launch; leave the original game-folder installation alone.
            remove_path_safely(&profile_dst)?;
            return Err(error);
        }
    }
    if !game_companion.join(COMPANION_DLL).is_file() {
        // Don't break the SMAPI launch, but say why the companion is missing.
        let _ = remove_path_safely(&profile_dst);
        return Err(format!(
            "找不到编译好的伴生 Mod（{COMPANION_DLL}）：安装包里没有它，游戏目录 {} 里也没有。",
            game_companion.display()
        ));
    }

    // Never share a UniqueID with a standalone config menu loaded by this profile
    // (nested or renamed folders included).
    let standalone_present = !find_standalone_config_menu(profile_mods_dir).is_empty();
    let manifest_json = fs::read_to_string(game_companion.join("manifest.json"))
        .map_err(|e| format!("读取伴生模组清单失败: {e}"))?;
    write_companion_manifest(&game_companion, mode, standalone_present, &manifest_json)?;

    let _ = remove_path_safely(&profile_dst);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&game_companion, &profile_dst)
            .map_err(|e| format!("链接伴生模组到方案目录失败: {e}"))?;
    }
    #[cfg(target_os = "windows")]
    {
        crate::profiles::create_windows_junction_or_copy(&game_companion, &profile_dst)
            .map_err(|e| format!("链接伴生模组到方案目录失败: {e}"))?;
    }
    if !profile_dst.join(COMPANION_DLL).is_file() {
        return Err(format!("伴生 Mod 没能放进方案目录 {}", profile_mods_dir.display()));
    }
    Ok(true)
}

const COMPANION_DLL: &str = "JunimoBox.Companion.dll";

/// Required gateway capabilities verified during launch handshake self-check.
pub const REQUIRED_COMPANION_CAPABILITIES: &[&str] = &[
    "livephoto",
    "gmcm",
    "hud",
    "quick_sleep_exit",
    "god",
];

/// Fast UTF-16LE marker scan inside a compiled .NET DLL to verify it actually contains
/// the latest routes (e.g. `/v1/livephoto/start` and `/v1/handshake`) rather than a stale build.
pub fn companion_dll_supports_latest(dll_path: &Path) -> bool {
    let Ok(bytes) = fs::read(dll_path) else {
        return false;
    };
    companion_bytes_support_latest(&bytes)
}

fn companion_bytes_support_latest(bytes: &[u8]) -> bool {
    bytes.starts_with(b"MZ")
        && contains_utf16le_ascii(bytes, "/v1/livephoto/start")
        && contains_utf16le_ascii(bytes, "/v1/handshake")
}

fn contains_utf16le_ascii(haystack: &[u8], ascii_needle: &str) -> bool {
    let needle: Vec<u8> = ascii_needle.bytes().flat_map(|b| [b, 0u8]).collect();
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack.windows(needle.len()).any(|w| w == needle.as_slice())
}

pub fn read_installed_companion_version(companion_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(companion_dir.join("manifest.json")).ok()?;
    let v: Value = serde_json::from_str(raw.trim_start_matches('\u{feff}')).ok()?;
    v.get("Version").and_then(|x| x.as_str()).map(|s| s.trim().to_string())
}

/// Silently checks the installed Companion Mod version & DLL capability markers on startup
/// and updates in place if missing, outdated, or mismatched. Returns `Ok(true)` if updated.
pub fn silent_sync_companion_if_outdated(
    game_dir: &Path,
    enabled: bool,
    mode: Option<ConfigBridgeMode>,
) -> Result<bool, String> {
    if !enabled {
        return Ok(false);
    }
    let _lock = COMPANION_INSTALL_LOCK
        .lock()
        .map_err(|_| "伴生模组安装锁不可用。".to_owned())?;
    if crate::process_ctrl::is_stardew_process_running() {
        // Nothing can replace the DLL already loaded into a running SMAPI.
        return Ok(false);
    }
    sync_selected_companion_if_outdated(
        game_dir,
        mode,
        EMBEDDED_COMPANION_DLL,
        &companion_source_candidates(),
    )
}

fn sync_selected_companion_if_outdated(
    game_dir: &Path,
    mode: Option<ConfigBridgeMode>,
    embedded: Option<&[u8]>,
    candidates: &[PathBuf],
) -> Result<bool, String> {
    let dst = game_dir.join("Mods").join(COMPANION_MOD_FOLDER);
    let needs_update = companion_needs_sync(embedded, candidates, &dst);
    if needs_update {
        install_selected_companion(game_dir, mode, embedded, candidates)?;
    }
    Ok(needs_update)
}

/// Why the companion gateway is not answering, worked out from what JunimoBox already knows
/// about this launch (no need for the user to read the SMAPI console).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompanionDiagnosis {
    /// Turned off in settings.
    Disabled,
    /// The game is not running through JunimoBox.
    GameNotRunning,
    /// No compiled DLL anywhere (neither bundled nor in the game folder).
    MissingDll,
    /// The companion was not placed in the mods folder SMAPI used for this launch.
    NotInProfile(String),
    /// SMAPI has not finished loading mods yet.
    StillLoading,
    /// SMAPI skipped the companion and said why.
    Skipped(String),
    /// SMAPI finished loading but the companion is not in its loaded-mods list.
    NotLoaded,
    /// The companion loaded but reported an error (e.g. the gateway port could not be opened).
    CompanionError(String),
    /// Loaded without errors, yet the gateway does not answer.
    Unreachable,
}

pub struct CompanionFacts<'a> {
    pub enabled: bool,
    pub game_running: bool,
    pub dll_available: bool,
    /// `Err(reason)` when the launch could not put the companion into the profile.
    pub linked: Result<(), &'a str>,
    pub mods_loaded: bool,
    pub loaded_mod_names: Vec<&'a str>,
    pub skipped_mods: Vec<(&'a str, &'a str)>,
    /// Warning/error lines the companion itself printed to the SMAPI console.
    pub companion_errors: Vec<&'a str>,
}

pub fn diagnose_companion(f: &CompanionFacts) -> CompanionDiagnosis {
    let is_companion = |name: &str| {
        let n = name.to_lowercase();
        n.contains("junimobox companion") || n.contains("junimobox.companion")
    };
    if !f.enabled {
        return CompanionDiagnosis::Disabled;
    }
    if !f.dll_available {
        return CompanionDiagnosis::MissingDll;
    }
    if !f.game_running {
        return CompanionDiagnosis::GameNotRunning;
    }
    if let Err(reason) = f.linked {
        return CompanionDiagnosis::NotInProfile(reason.to_string());
    }
    if let Some((_, reason)) = f.skipped_mods.iter().find(|(n, _)| is_companion(n)) {
        return CompanionDiagnosis::Skipped(reason.to_string());
    }
    if !f.mods_loaded {
        return CompanionDiagnosis::StillLoading;
    }
    if !f.loaded_mod_names.iter().any(|n| is_companion(n)) {
        return CompanionDiagnosis::NotLoaded;
    }
    if let Some(err) = f.companion_errors.last() {
        return CompanionDiagnosis::CompanionError(err.to_string());
    }
    CompanionDiagnosis::Unreachable
}

impl CompanionDiagnosis {
    /// One plain sentence for the user, plus what JunimoBox will do / what to do next.
    pub fn message(&self) -> String {
        match self {
            Self::Disabled => "伴生 Mod 已在「系统设置 → 伴生 Mod」中关闭。打开后重启游戏即可。".into(),
            Self::GameNotRunning => "游戏还没有通过 JunimoBox 启动。启动游戏后会自动连接。".into(),
            Self::MissingDll => "这个 JunimoBox 安装包里没有编译好的伴生 Mod。请重新下载完整安装包。".into(),
            Self::NotInProfile(reason) => format!(
                "本次启动时伴生 Mod 没有装进 Mod 方案（{reason}）。点「修复」后重启游戏即可生效。"
            ),
            Self::StillLoading => "SMAPI 还在加载 Mod，加载完成后会自动连接，请稍等。".into(),
            Self::Skipped(reason) => format!("SMAPI 跳过了伴生 Mod：{reason}。点「修复」会重新安装，重启游戏后生效。"),
            Self::NotLoaded => "SMAPI 已加载完 Mod，但列表里没有伴生 Mod。点「修复」后重启游戏即可生效。".into(),
            Self::CompanionError(err) => format!("伴生 Mod 已加载，但启动时报错：{err}"),
            Self::Unreachable => "伴生 Mod 已加载且没有报错，但 127.0.0.1:24649 没有回应。可能被防火墙或其他程序拦截，重启游戏通常能恢复。".into(),
        }
    }

    /// Whether reinstalling the companion (and restarting the game) can fix it.
    pub fn repairable(&self) -> bool {
        matches!(self, Self::NotInProfile(_) | Self::Skipped(_) | Self::NotLoaded | Self::Unreachable)
    }
}

fn companion_version_status(
    dll_path: &Path,
    installed: Option<&semver::Version>,
    embedded: Option<&[u8]>,
    candidates: &[PathBuf],
) -> CompanionVersionStatus {
    use std::cmp::Ordering;
    use CompanionVersionStatus::*;

    let dll = match fs::read(dll_path) {
        Ok(bytes) if companion_bytes_support_latest(&bytes) => bytes,
        Ok(_) => return IncompatibleDll,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return MissingDll,
        Err(_) => return Unknown,
    };
    let (Some(version), Ok(bundled)) = (installed, semver::Version::parse(COMPANION_VERSION)) else {
        return Unknown;
    };
    if COMPANION_VERSION == "0.0.0" {
        return Unknown; // parse_manifest_version fallback
    }
    match version.cmp_precedence(&bundled) {
        Ordering::Less => Older,
        Ordering::Greater => Newer,
        Ordering::Equal if version != &bundled => DifferentBuild, // e.g. +local
        Ordering::Equal => {
            let external = if embedded.is_none() {
                find_compatible_companion(candidates).map(|disk| disk.dll)
            } else {
                None
            };
            match embedded.or(external.as_deref()) {
                Some(bytes) if bytes == dll => Current,
                Some(_) => DifferentBuild,
                None => VersionOnly,
            }
        }
    }
}

pub fn inspect_companion_status(game_dir: Option<&Path>) -> CompanionInstallStatus {
    let Some(gd) = game_dir else {
        return CompanionInstallStatus::NoGameDir;
    };
    let dst = gd.join("Mods").join(COMPANION_MOD_FOLDER);
    let manifest_path = dst.join("manifest.json");
    if !manifest_path.is_file() {
        return CompanionInstallStatus::NotInstalled { target_path: dst };
    }
    let version = read_installed_companion_version(&dst)
        .and_then(|v| semver::Version::parse(&v).ok());
    let version_status = companion_version_status(
        &dst.join(COMPANION_DLL),
        version.as_ref(),
        EMBEDDED_COMPANION_DLL,
        &companion_source_candidates(),
    );
    let bridge_mode = fs::read_to_string(dst.join(COMPANION_MODE_FILE))
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    CompanionInstallStatus::Installed {
        path: dst,
        version,
        version_status,
        bridge_mode,
    }
}

// ==================== Single-Channel Unified Gateway Client + Push Receiver ====================

#[derive(Debug, Clone, Default)]
pub struct CompanionHandshakeState {
    pub completed: bool,
    pub mod_version: String,
    pub protocol_version: u32,
    pub capabilities: Vec<String>,
    pub missing_capabilities: Vec<String>,
    pub version_mismatch: bool,
    pub latency_ms: u32,
}

impl CompanionHandshakeState {
    pub fn supports(&self, cap: &str) -> bool {
        self.capabilities.iter().any(|c| c.eq_ignore_ascii_case(cap))
    }

    pub fn is_healthy_for_current(&self) -> bool {
        self.completed && !self.version_mismatch && self.missing_capabilities.is_empty()
    }
}

pub enum GatewayRequest {
    PollState { since_seq: u64 },
    Handshake,
    TestConnection,
    ApplyGodEdit(Box<GodEditPayload>),
    GiveItem(GiveItemPayload),
    FetchGameItems,
    SendCommand(UnifiedCommandPayload),
    TakeScreenshot,
    StartLivePhoto(crate::live_photo::LivePhotoCaptureRequest),
    CancelLivePhoto,
    SyncLivePhotoConfig(crate::live_photo::LivePhotoCompanionConfig),
    PollLivePhotoStatus,
    AckLivePhotoJob(String),
    FetchGmcmMods,
    SetGmcmOption { mod_id: String, field_id: String, value: Value },
    ResetGmcmMod { mod_id: String },
    TerrainReset(TerrainResetRequest),
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TerrainResetRequest {
    pub scope: String,
    pub dry_run: bool,
    pub reset_bushes: bool,
    pub clean_out_of_bounds_terrain: bool,
    pub clean_out_of_bounds_clumps: bool,
    pub clean_out_of_bounds_objects: bool,
    pub clean_water_blocked: bool,
}

impl Default for TerrainResetRequest {
    fn default() -> Self {
        Self {
            scope: "current".to_string(),
            dry_run: true,
            reset_bushes: true,
            clean_out_of_bounds_terrain: true,
            clean_out_of_bounds_clumps: true,
            clean_out_of_bounds_objects: true,
            clean_water_blocked: false,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TerrainResetResponse {
    #[serde(default)]
    pub ok: bool,
    #[serde(default)]
    pub dry_run: bool,
    #[serde(default)]
    pub locations_scanned: usize,
    #[serde(default)]
    pub bushes_reset: usize,
    #[serde(default)]
    pub terrain_cleaned: usize,
    #[serde(default)]
    pub clumps_cleaned: usize,
    #[serde(default)]
    pub objects_cleaned: usize,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub error: Option<String>,
}

pub enum CompanionEvent {
    StateUpdated {
        state: Box<RawGameState>,
        latency_ms: u32,
        via_push: bool,
    },
    PollUnchanged {
        latency_ms: u32,
    },
    Disconnected,
    HandshakeDone(CompanionHandshakeState),
    TestResult(Result<String, String>),
    GodEditDone(Result<String, String>),
    GiveItemDone(Result<String, String>),
    GameItemsLoaded(Vec<GameItemEntry>),
    CommandDone(Result<String, String>),
    StatusSynced {
        hud_enabled: bool,
        time_frozen: bool,
    },
    CommandNeedsRepair {
        command: String,
        detail: String,
    },
    ScreenshotDone(Result<String, String>),
    LivePhotoStatusUpdated(crate::live_photo::LivePhotoStatus),
    LivePhotoStartResult(Result<(), String>),
    GmcmMods(Result<Vec<GmcmModSchema>, String>),
    GmcmWrite { reset: bool, state: crate::gmcm::WriteState },
    TerrainResetResult(Result<TerrainResetResponse, String>),
}

pub struct CompanionGatewayClient {
    req_tx: Sender<GatewayRequest>,
    evt_rx: Receiver<CompanionEvent>,
    pub connected: bool,
    pub latency_ms: u32,
    pub snapshot_seq: u64,
    pub push_events_count: u64,
    pub last_poll_at: Instant,
    pub live_state: Option<RawGameState>,
    last_live_snapshot_at: Option<Instant>,
    pub last_cached_seq: u64,
    pub handshake: CompanionHandshakeState,
}

fn gmcm_write_state(response: Result<ureq::Response, ureq::Error>) -> crate::gmcm::WriteState {
    response.ok()
        .and_then(|r| r.into_json::<crate::gmcm::WriteAck>().ok())
        .map(crate::gmcm::WriteAck::state)
        .unwrap_or(crate::gmcm::WriteState::Unconfirmed)
}

impl CompanionGatewayClient {
    pub fn start() -> Self {
        let (req_tx, req_rx) = mpsc::channel::<GatewayRequest>();
        let (evt_tx, evt_rx) = mpsc::channel::<CompanionEvent>();

        // 1. Start lightweight loopback push receiver (ephemeral port, zero conflicts!)
        let push_port = Self::spawn_push_receiver(evt_tx.clone()).unwrap_or(0);
        let push_url = if push_port > 0 {
            Some(format!("http://127.0.0.1:{push_port}/companion/push"))
        } else {
            None
        };

        // 2. Start single persistent Keep-Alive HTTP worker thread
        thread::spawn(move || {
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_millis(350))
                .timeout_read(Duration::from_millis(1200))
                .timeout_write(Duration::from_millis(800))
                .build();

            let mut subscribed = false;
            let mut last_health_sync = Instant::now() - Duration::from_secs(10);

            while let Ok(req) = req_rx.recv() {
                match req {
                    GatewayRequest::Handshake => {
                        let t0 = Instant::now();
                        let resp = agent
                            .get(&format!("{COMPANION_GATEWAY_BASE}/v1/handshake"))
                            .call()
                            .or_else(|_| agent.get(&format!("{COMPANION_GATEWAY_BASE}/v1/health")).call());
                        if let Ok(r) = resp {
                            let ms = t0.elapsed().as_millis().min(9999) as u32;
                            let v: Value = r.into_json().unwrap_or(Value::Null);
                            let mod_ver = v
                                .get("modVersion")
                                .and_then(|x| x.as_str())
                                .unwrap_or("unknown")
                                .to_string();
                            let proto = v
                                .get("protocolVersion")
                                .and_then(|x| x.as_u64())
                                .unwrap_or(1) as u32;
                            let mut caps: Vec<String> = v
                                .get("capabilities")
                                .and_then(|x| x.as_array())
                                .map(|arr| {
                                    arr.iter()
                                        .filter_map(|x| x.as_str().map(|s| s.to_string()))
                                        .collect()
                                })
                                .unwrap_or_default();
                            if caps.is_empty() {
                                caps.extend(["health", "state", "gmcm", "hud", "god"].iter().map(|s| s.to_string()));
                                if agent.get(&format!("{COMPANION_GATEWAY_BASE}/v1/livephoto/status")).call().is_ok() {
                                    caps.push("livephoto".to_string());
                                }
                            }
                            let missing: Vec<String> = REQUIRED_COMPANION_CAPABILITIES
                                .iter()
                                .filter(|req_cap| !caps.iter().any(|c| c.eq_ignore_ascii_case(req_cap)))
                                .map(|s| s.to_string())
                                .collect();
                            let version_mismatch = mod_ver != COMPANION_VERSION || !missing.is_empty();
                            let _ = evt_tx.send(CompanionEvent::HandshakeDone(CompanionHandshakeState {
                                completed: true,
                                mod_version: mod_ver,
                                protocol_version: proto,
                                capabilities: caps,
                                missing_capabilities: missing,
                                version_mismatch,
                                latency_ms: ms,
                            }));
                        }
                    }
                    GatewayRequest::TestConnection => {
                        let t0 = Instant::now();
                        match agent.get(&format!("{COMPANION_GATEWAY_BASE}/v1/health")).call() {
                            Ok(resp) => {
                                let ms = t0.elapsed().as_millis().min(9999) as u32;
                                let v: Value = resp.into_json().unwrap_or(Value::Null);
                                let ver = v.get("modVersion").and_then(|x| x.as_str()).unwrap_or("3.x");
                                let loaded = v.get("saveLoaded").and_then(|x| x.as_bool()).unwrap_or(false);
                                let msg = format!(
                                    "✓ 伴生网关连接正常（v{ver} · 延迟 {ms}ms · {}）",
                                    if loaded { "已进入存档" } else { "标题界面/未载入存档" }
                                );
                                if let (Some(hud), Some(tf)) = (
                                    v.get("hudEnabled").and_then(|x| x.as_bool()),
                                    v.get("timeFrozen").and_then(|x| x.as_bool()),
                                ) {
                                    let _ = evt_tx.send(CompanionEvent::StatusSynced {
                                        hud_enabled: hud,
                                        time_frozen: tf,
                                    });
                                }
                                let _ = evt_tx.send(CompanionEvent::PollUnchanged { latency_ms: ms });
                                let _ = evt_tx.send(CompanionEvent::TestResult(Ok(msg)));
                            }
                            Err(ureq::Error::Status(404, _)) => {
                                // Legacy GmcmBridge listening on 24649
                                let ms = t0.elapsed().as_millis().min(9999) as u32;
                                let _ = evt_tx.send(CompanionEvent::PollUnchanged { latency_ms: ms });
                                let _ = evt_tx.send(CompanionEvent::TestResult(Ok(
                                    format!("✓ 检测到旧版设置桥接在线（延迟 {ms}ms），建议重新安装新版伴生 MOD 以启用实时看板")
                                )));
                            }
                            Err(e) => {
                                let _ = evt_tx.send(CompanionEvent::Disconnected);
                                let _ = evt_tx.send(CompanionEvent::TestResult(Err(format!("{e}"))));
                            }
                        }
                    }
                    GatewayRequest::PollState { since_seq } => {
                        let t0 = Instant::now();
                        let url = format!("{COMPANION_GATEWAY_BASE}/v1/state?since={since_seq}");
                        match agent.get(&url).call() {
                            Ok(resp) => {
                                let latency_ms = t0.elapsed().as_millis().min(9999) as u32;
                                if resp.status() == 304 {
                                    let _ = evt_tx.send(CompanionEvent::PollUnchanged { latency_ms });
                                } else if let Ok(state) = resp.into_json::<RawGameState>() {
                                    let _ = evt_tx.send(CompanionEvent::StatusSynced {
                                        hud_enabled: state.hud_enabled,
                                        time_frozen: state.time_frozen,
                                    });
                                    let _ = evt_tx.send(CompanionEvent::StateUpdated {
                                        state: Box::new(state),
                                        latency_ms,
                                        via_push: false,
                                    });
                                }
                                if !subscribed {
                                    if let Some(ref pu) = push_url {
                                        if agent
                                            .post(&format!("{COMPANION_GATEWAY_BASE}/v1/subscribe"))
                                            .send_json(serde_json::json!({ "pushUrl": pu }))
                                            .is_ok()
                                        {
                                            subscribed = true;
                                        }
                                    }
                                }
                            }
                            Err(ureq::Error::Status(304, _)) => {
                                let latency_ms = t0.elapsed().as_millis().min(9999) as u32;
                                if last_health_sync.elapsed() >= Duration::from_secs(2) {
                                    last_health_sync = Instant::now();
                                    if let Ok(hr) = agent.get(&format!("{COMPANION_GATEWAY_BASE}/v1/health")).call() {
                                        if let Ok(hv) = hr.into_json::<Value>() {
                                            if let (Some(hud), Some(tf)) = (
                                                hv.get("hudEnabled").and_then(|x| x.as_bool()),
                                                hv.get("timeFrozen").and_then(|x| x.as_bool()),
                                            ) {
                                                let _ = evt_tx.send(CompanionEvent::StatusSynced {
                                                    hud_enabled: hud,
                                                    time_frozen: tf,
                                                });
                                            }
                                        }
                                    }
                                }
                                let _ = evt_tx.send(CompanionEvent::PollUnchanged { latency_ms });
                            }
                            Err(_) => {
                                subscribed = false;
                                let _ = evt_tx.send(CompanionEvent::Disconnected);
                            }
                        }
                    }
                    GatewayRequest::GiveItem(payload) => {
                        let res = agent
                            .post(&format!("{COMPANION_GATEWAY_BASE}/v1/god/give"))
                            .send_json(serde_json::to_value(&payload).unwrap_or(Value::Null))
                            .map_err(|e| format!("发放物品请求失败: {e}"))
                            .and_then(|r| {
                                let v: Value = r.into_json().unwrap_or(Value::Null);
                                if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                                    Ok(format!("已实时发放物品 {} ×{}", payload.item_id, payload.count))
                                } else {
                                    Err(v.get("error").and_then(|x| x.as_str()).unwrap_or("游戏未载入存档").to_string())
                                }
                            });
                        let _ = evt_tx.send(CompanionEvent::GiveItemDone(res));
                    }
                    GatewayRequest::FetchGameItems => {
                        let item_agent = ureq::AgentBuilder::new()
                            .timeout_connect(Duration::from_millis(400))
                            .timeout_read(Duration::from_secs(4))
                            .build();
                        if let Ok(r) = item_agent.get(&format!("{COMPANION_GATEWAY_BASE}/v1/items")).call() {
                            if let Ok(list) = r.into_json::<Vec<GameItemEntry>>() {
                                if !list.is_empty() {
                                    let _ = evt_tx.send(CompanionEvent::GameItemsLoaded(list));
                                }
                            }
                        }
                    }
                    GatewayRequest::ApplyGodEdit(payload) => {
                        let res = agent
                            .post(&format!("{COMPANION_GATEWAY_BASE}/v1/god/apply"))
                            .send_json(serde_json::to_value(&payload).unwrap_or(Value::Null))
                            .map_err(|e| format!("实时修改请求失败: {e}"))
                            .and_then(|r| {
                                let v: Value = r.into_json().unwrap_or(Value::Null);
                                if v.get("ok").and_then(|x| x.as_bool()) == Some(true) {
                                    Ok("已通过 UpdateTicked 实时生效".to_string())
                                } else {
                                    Err(v
                                        .get("error")
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("游戏端拒绝修改")
                                        .to_string())
                                }
                            });
                        let _ = evt_tx.send(CompanionEvent::GodEditDone(res));
                    }
                    GatewayRequest::SendCommand(payload) => {
                        let is_quiet_notice =
                            matches!(payload.command.as_str(), "hud_notify" | "livephoto_saved");
                        let mut body = serde_json::json!({ "command": payload.command });
                        if let Some(bv) = payload.bool_value {
                            body["boolValue"] = serde_json::json!(bv);
                        }
                        if let Some(iv) = payload.int_value {
                            body["intValue"] = serde_json::json!(iv);
                        }
                        if let Some(sv) = &payload.string_value {
                            body["stringValue"] = serde_json::json!(sv);
                        }
                        let url = format!("{COMPANION_GATEWAY_BASE}/v1/command");
                        match agent.post(&url).send_json(body) {
                            Ok(resp) => {
                                if let Ok(v) = resp.into_json::<Value>() {
                                    if let (Some(hud), Some(tf)) = (
                                        v.get("hudEnabled").and_then(|x| x.as_bool()),
                                        v.get("timeFrozen").and_then(|x| x.as_bool()),
                                    ) {
                                        let _ = evt_tx.send(CompanionEvent::StatusSynced {
                                            hud_enabled: hud,
                                            time_frozen: tf,
                                        });
                                    }
                                }
                                if !is_quiet_notice {
                                    let _ = evt_tx.send(CompanionEvent::CommandDone(Ok("指令已执行".to_string())));
                                }
                            }
                            Err(ureq::Error::Status(400, resp)) => {
                                if !is_quiet_notice {
                                    let srv_err = resp
                                        .into_json::<Value>()
                                        .ok()
                                        .and_then(|v| v.get("error").and_then(|x| x.as_str()).map(ToString::to_string))
                                        .unwrap_or_else(|| "伴生 MOD 版本过旧或拒绝了该指令 (HTTP 400)".to_string());
                                    let _ = evt_tx.send(CompanionEvent::CommandNeedsRepair {
                                        command: payload.command.clone(),
                                        detail: srv_err,
                                    });
                                }
                            }
                            Err(e) => {
                                if !is_quiet_notice {
                                    let _ = evt_tx.send(CompanionEvent::CommandDone(Err(format!("指令下发失败: {e}"))));
                                }
                            }
                        }
                    }
                    GatewayRequest::TakeScreenshot => {
                        let shot_agent = ureq::AgentBuilder::new()
                            .timeout_connect(Duration::from_millis(500))
                            .timeout_read(Duration::from_secs(5))
                            .build();
                        let res = shot_agent
                            .get(&format!("{COMPANION_GATEWAY_BASE}/v1/screenshot"))
                            .call()
                            .map_err(|e| format!("截图请求失败: {e}"))
                            .and_then(|r| {
                                let v: Value = r.into_json().unwrap_or(Value::Null);
                                if let Some(p) = v.get("path").and_then(|x| x.as_str()) {
                                    Ok(p.to_string())
                                } else {
                                    Err(v
                                        .get("error")
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("截图失败")
                                        .to_string())
                                }
                            });
                        let _ = evt_tx.send(CompanionEvent::ScreenshotDone(res));
                    }
                    GatewayRequest::StartLivePhoto(req) => {
                        let res = agent
                            .post(&format!("{COMPANION_GATEWAY_BASE}/v1/livephoto/start"))
                            .send_json(serde_json::to_value(&req).unwrap_or(Value::Null))
                            .map_err(|e| match e {
                                ureq::Error::Status(404, _) => {
                                    let _ = evt_tx.send(CompanionEvent::CommandNeedsRepair {
                                        command: "livephoto/start".to_string(),
                                        detail: "HTTP 404（运行中的伴生 MOD 版本过旧，缺少 Live Photo 接口）".to_string(),
                                    });
                                    "当前运行中的伴生 MOD 版本过旧，尚不支持 Live Photo；已在后台自动更新伴生 MOD，重启游戏即可使用。".to_string()
                                }
                                other => format!("启动 Live Photo 失败: {other}"),
                            })
                            .and_then(|r| {
                                let v: Value = r.into_json().unwrap_or(Value::Null);
                                if v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false) {
                                    Ok(())
                                } else {
                                    Err(v
                                        .get("error")
                                        .and_then(|x| x.as_str())
                                        .unwrap_or("伴生 MOD 拒绝启动 Live Photo")
                                        .to_string())
                                }
                            });
                        let _ = evt_tx.send(CompanionEvent::LivePhotoStartResult(res));
                    }
                    GatewayRequest::CancelLivePhoto => {
                        let _ = agent
                            .post(&format!("{COMPANION_GATEWAY_BASE}/v1/livephoto/cancel"))
                            .send_string("");
                    }
                    GatewayRequest::SyncLivePhotoConfig(cfg) => {
                        let _ = agent
                            .post(&format!("{COMPANION_GATEWAY_BASE}/v1/livephoto/config"))
                            .send_json(serde_json::to_value(&cfg).unwrap_or(Value::Null));
                    }
                    GatewayRequest::PollLivePhotoStatus => {
                        if let Ok(r) = agent
                            .get(&format!("{COMPANION_GATEWAY_BASE}/v1/livephoto/status"))
                            .call()
                        {
                            if let Ok(st) = r.into_json::<crate::live_photo::LivePhotoStatus>() {
                                let _ = evt_tx.send(CompanionEvent::LivePhotoStatusUpdated(st));
                            }
                        }
                    }
                    GatewayRequest::AckLivePhotoJob(job_id) => {
                        let _ = agent
                            .post(&format!("{COMPANION_GATEWAY_BASE}/v1/livephoto/ack"))
                            .send_json(serde_json::json!({ "jobId": job_id }));
                    }
                    GatewayRequest::FetchGmcmMods => {
                        let res = agent
                            .get(&format!("{COMPANION_GATEWAY_BASE}/v1/gmcm/mods"))
                            .call()
                            .map_err(|e| format!("{e}"))
                            .and_then(|r| r.into_json::<Vec<GmcmModSchema>>().map_err(|e| format!("{e}")));
                        let _ = evt_tx.send(CompanionEvent::GmcmMods(res));
                    }
                    GatewayRequest::SetGmcmOption { mod_id, field_id, value } => {
                        let response = agent
                            .post(&format!("{COMPANION_GATEWAY_BASE}/v1/gmcm/set"))
                            .send_json(serde_json::json!({
                                "modId": mod_id,
                                "fieldId": field_id,
                                "value": value,
                            }));
                        let _ = evt_tx.send(CompanionEvent::GmcmWrite {
                            reset: false,
                            state: gmcm_write_state(response),
                        });
                    }
                    GatewayRequest::ResetGmcmMod { mod_id } => {
                        let response = agent
                            .post(&format!("{COMPANION_GATEWAY_BASE}/v1/gmcm/reset"))
                            .send_json(serde_json::json!({ "modId": mod_id }));
                        let _ = evt_tx.send(CompanionEvent::GmcmWrite {
                            reset: true,
                            state: gmcm_write_state(response),
                        });
                    }
                    GatewayRequest::TerrainReset(req) => {
                        let res = agent
                            .post(&format!("{COMPANION_GATEWAY_BASE}/v1/terrain/reset"))
                            .send_json(&req)
                            .map_err(|e| format!("{e}"))
                            .and_then(|r| r.into_json::<TerrainResetResponse>().map_err(|e| format!("{e}")))
                            .and_then(|resp| {
                                if resp.ok {
                                    Ok(resp)
                                } else {
                                    Err(resp.error.unwrap_or_else(|| "地形清理失败".to_string()))
                                }
                            });
                        let _ = evt_tx.send(CompanionEvent::TerrainResetResult(res));
                    }
                }
            }
        });

        Self {
            req_tx,
            evt_rx,
            connected: false,
            latency_ms: 0,
            snapshot_seq: 0,
            push_events_count: 0,
            last_poll_at: Instant::now() - Duration::from_secs(5),
            live_state: None,
            last_live_snapshot_at: None,
            last_cached_seq: 0,
            handshake: CompanionHandshakeState::default(),
        }
    }

    fn spawn_push_receiver(evt_tx: Sender<CompanionEvent>) -> Option<u16> {
        let listener = TcpListener::bind("127.0.0.1:0").ok()?;
        let port = listener.local_addr().ok()?.port();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_millis(800)));
                let _ = stream.set_write_timeout(Some(Duration::from_millis(500)));
                let mut reader = BufReader::new(stream);
                const MAX_HDR_LINE: u64 = 8 * 1024;
                let mut req_line = String::new();
                if (&mut reader).take(MAX_HDR_LINE).read_line(&mut req_line).is_err() {
                    continue;
                }
                let mut content_len: usize = 0;
                for _ in 0..64 {
                    let mut line = String::new();
                    if (&mut reader).take(MAX_HDR_LINE).read_line(&mut line).unwrap_or(0) == 0 {
                        break;
                    }
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = trimmed.split_once(':') {
                        if k.eq_ignore_ascii_case("content-length") {
                            content_len = v.trim().parse().unwrap_or(0);
                        }
                    }
                }
                if content_len > 0 && content_len <= 4 * 1024 * 1024 {
                    let mut body = vec![0u8; content_len];
                    if reader.read_exact(&mut body).is_ok() {
                        if let Ok(state) = serde_json::from_slice::<RawGameState>(&body) {
                            let _ = evt_tx.send(CompanionEvent::StateUpdated {
                                state: Box::new(state),
                                latency_ms: 1,
                                via_push: true,
                            });
                        }
                    }
                }
                let mut stream = reader.into_inner();
                let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
            }
        });
        Some(port)
    }

    pub fn poll_if_due(&mut self, game_running: bool) {
        let interval = if game_running || self.connected {
            Duration::from_millis(1200)
        } else {
            Duration::from_millis(3000)
        };
        if self.last_poll_at.elapsed() >= interval {
            self.last_poll_at = Instant::now();
            let _ = self.req_tx.send(GatewayRequest::PollState {
                since_seq: self.snapshot_seq,
            });
        }
    }

    pub fn force_poll(&mut self) {
        self.last_poll_at = Instant::now();
        let _ = self.req_tx.send(GatewayRequest::PollState { since_seq: 0 });
    }

    pub fn request_handshake(&self) {
        let _ = self.req_tx.send(GatewayRequest::Handshake);
    }

    pub fn test_connection(&mut self) {
        self.last_poll_at = Instant::now();
        let _ = self.req_tx.send(GatewayRequest::Handshake);
        let _ = self.req_tx.send(GatewayRequest::TestConnection);
    }

    pub fn send_god_edit(&self, mut payload: GodEditPayload) {
        let Some(state) = self.live_state.as_ref().filter(|s| self.connected && s.is_loaded && !s.save_folder.is_empty()) else {
            return;
        };
        payload.save_folder = Some(state.save_folder.clone());
        let _ = self.req_tx.send(GatewayRequest::ApplyGodEdit(Box::new(payload)));
    }

    pub fn give_item(&self, payload: GiveItemPayload) {
        let _ = self.req_tx.send(GatewayRequest::GiveItem(payload));
    }

    pub fn request_game_items(&self) {
        let _ = self.req_tx.send(GatewayRequest::FetchGameItems);
    }

    pub fn send_command(&self, command: &str, bool_value: Option<bool>) {
        let _ = self.req_tx.send(GatewayRequest::SendCommand(UnifiedCommandPayload {
            command: command.to_string(),
            bool_value,
            int_value: None,
            string_value: None,
        }));
    }

    pub fn send_hud_notify(&self, message: impl Into<String>, urgent: bool) {
        let _ = self.req_tx.send(GatewayRequest::SendCommand(UnifiedCommandPayload {
            command: "hud_notify".to_string(),
            bool_value: None,
            int_value: Some(if urgent { 3 } else { 2 }),
            string_value: Some(message.into()),
        }));
    }

    pub fn send_live_photo_saved(&self, completion_token: &str, key_frame_only: bool) {
        if !self.connected || completion_token.is_empty() {
            return;
        }
        let _ = self.req_tx.send(GatewayRequest::SendCommand(UnifiedCommandPayload {
            command: "livephoto_saved".to_string(),
            bool_value: Some(key_frame_only),
            int_value: None,
            string_value: Some(completion_token.to_owned()),
        }));
    }

    pub fn request_screenshot(&self) {
        let _ = self.req_tx.send(GatewayRequest::TakeScreenshot);
    }

    pub fn start_live_photo(&self, req: crate::live_photo::LivePhotoCaptureRequest) {
        let _ = self.req_tx.send(GatewayRequest::StartLivePhoto(req));
    }

    pub fn cancel_live_photo(&self) {
        let _ = self.req_tx.send(GatewayRequest::CancelLivePhoto);
    }

    pub fn sync_live_photo_config(&self, cfg: crate::live_photo::LivePhotoCompanionConfig) {
        let _ = self.req_tx.send(GatewayRequest::SyncLivePhotoConfig(cfg));
    }

    pub fn poll_live_photo_status(&self) {
        let _ = self.req_tx.send(GatewayRequest::PollLivePhotoStatus);
    }

    pub fn ack_live_photo_job(&self, job_id: String) {
        let _ = self.req_tx.send(GatewayRequest::AckLivePhotoJob(job_id));
    }

    pub fn request_gmcm_mods(&self) {
        let _ = self.req_tx.send(GatewayRequest::FetchGmcmMods);
    }

    pub fn request_terrain_reset(&self, req: TerrainResetRequest) {
        let _ = self.req_tx.send(GatewayRequest::TerrainReset(req));
    }

    pub fn set_gmcm_option(&self, mod_id: String, field_id: String, value: Value) {
        let _ = self
            .req_tx
            .send(GatewayRequest::SetGmcmOption { mod_id, field_id, value });
    }

    pub fn reset_gmcm_mod(&self, mod_id: String) {
        let _ = self.req_tx.send(GatewayRequest::ResetGmcmMod { mod_id });
    }

    pub fn drain_events(&mut self) -> Vec<CompanionEvent> {
        let mut out = Vec::new();
        while let Ok(evt) = self.evt_rx.try_recv() {
            match &evt {
                CompanionEvent::StateUpdated {
                    state,
                    latency_ms,
                    via_push,
                } => {
                    self.connected = true;
                    self.latency_ms = *latency_ms;
                    self.snapshot_seq = state.snapshot_seq;
                    if *via_push {
                        self.push_events_count += 1;
                    }
                    self.live_state = Some((**state).clone());
                    self.last_live_snapshot_at = Some(Instant::now());
                }
                CompanionEvent::PollUnchanged { latency_ms } => {
                    self.connected = true;
                    self.latency_ms = *latency_ms;
                }
                CompanionEvent::Disconnected => {
                    self.connected = false;
                    self.last_live_snapshot_at = None;
                    self.handshake = CompanionHandshakeState::default();
                }
                CompanionEvent::HandshakeDone(ref hs) => {
                    self.handshake = hs.clone();
                }
                _ => {}
            }
            out.push(evt);
        }
        out
    }

    #[cfg(test)]
    pub(crate) fn set_fixture_live_snapshot(&mut self, state: RawGameState, at: Instant) {
        self.connected = true;
        self.last_live_snapshot_at = Some(at);
        self.live_state = Some(state);
    }

    pub fn multiplayer_snapshot_after(&self, granted_at: Instant) -> Option<&RawGameState> {
        self.last_live_snapshot_at.filter(|at| *at >= granted_at)?;
        self.live_state.as_ref().filter(|state| self.connected && state.is_loaded && state.is_multiplayer)
    }

    pub fn is_live_save_loaded(&self) -> bool {
        self.connected
            && self
                .live_state
                .as_ref()
                .map(|s| s.is_loaded)
                .unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_derived_dashboard_analytics_in_rust() {
        let raw = RawGameState {
            is_loaded: true,
            save_folder: "Pelican_12345".into(),
            player_name: "Farmer".into(),
            farm_name: "Pelican".into(),
            year: 2,
            season: "spring".into(),
            day_of_month: 14,
            time_of_day: 930,
            daily_luck: 0.085,
            weather_today: "Sun".into(),
            weather_tomorrow: "Storm".into(),
            weather_island_tomorrow: "Rain".into(),
            traveling_cart_today: true,
            birthday_npcs: vec!["Haley".into()],
            money: 45200,
            shipping_bin_value: 8400,
            farm_crops_ready: 12,
            machines_ready: 5,
            animals_unpetted: 3,
            bundles: vec![
                RawBundleInfo {
                    bundle_id: 0,
                    room_key: "Crafts Room".into(),
                    name: "春季觅食收集包".into(),
                    required_count: 4,
                    completed_slots: 2,
                    is_complete: false,
                    items: vec![
                        RawBundleItem {
                            item_id: "16".into(),
                            display_name: "野山葵".into(),
                            count: 1,
                            quality: 0,
                            submitted: true,
                        },
                        RawBundleItem {
                            item_id: "18".into(),
                            display_name: "黄水仙".into(),
                            count: 1,
                            quality: 0,
                            submitted: false,
                        },
                    ],
                },
                RawBundleInfo {
                    bundle_id: 1,
                    room_key: "Vault".into(),
                    name: "2,500G 收集包".into(),
                    required_count: 1,
                    completed_slots: 1,
                    is_complete: true,
                    items: vec![],
                },
            ],
            npcs: vec![
                RawNpcInfo {
                    name: "Lewis".into(),
                    display_name: "刘易斯".into(),
                    points: 1000,
                    hearts: 4,
                    max_hearts: 10,
                    talked_today: true,
                    ..Default::default()
                },
                RawNpcInfo {
                    name: "Haley".into(),
                    display_name: "海莉".into(),
                    points: 500,
                    hearts: 2,
                    max_hearts: 10,
                    is_birthday_today: true,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let d = compute_derived_with_gifts(&raw, &crate::gift_guide::GiftCatalog::builtin());
        assert_eq!(d.time_label, "09:30");
        assert!(d.calendar_label.contains("第 2 年") && d.calendar_label.contains("春季 第 14 日"));
        assert_eq!(d.luck_tier, 4);
        assert_eq!(d.luck_percent_label, "+9%");
        assert_eq!(d.weather_tomorrow_label, "雷雨");
        assert_eq!(d.weather_island_label, "下雨");
        assert_eq!(d.farm_todo_count, 20);
        assert_eq!(d.completed_bundles, 1);
        assert_eq!(d.total_bundles, 2);
        assert_eq!(d.missing_bundle_count, 1);
        // Birthday NPC sorted first
        assert_eq!(d.npcs_sorted[0].name, "Haley");
    }

    #[test]
    fn deserializes_tracker_and_audit_telemetry_backward_compatibly() {
        // Legacy JSON missing all new fields must still deserialize cleanly.
        let legacy: RawGameState = serde_json::from_str(r#"{"isLoaded":true,"farmName":"OldFarm"}"#).unwrap();
        assert!(legacy.tool_being_upgraded.is_none());
        assert_eq!(legacy.geodes.total_in_inventory, 0);
        assert!(legacy.special_orders.is_empty());
        assert!(!legacy.god_mode_audit.used);

        let full: RawGameState = serde_json::from_str(
            r#"{
                "isLoaded": true,
                "year": 2,
                "season": "spring",
                "dayOfMonth": 14,
                "gameSeed": 424242,
                "daysPlayed": 126,
                "toolBeingUpgraded": {
                    "toolName": "Iridium Pickaxe",
                    "displayName": "铱镐",
                    "upgradeLevel": 4,
                    "daysLeft": 0,
                    "readyToPickup": true
                },
                "geodes": {
                    "geode": 2,
                    "omniGeode": 5,
                    "mysteryBox": 3,
                    "totalInInventory": 10,
                    "totalCracked": 48
                },
                "specialOrders": [
                    {
                        "questKey": "Clint",
                        "title": "洞穴巡逻",
                        "requester": "Clint",
                        "orderType": "Town",
                        "daysLeft": 2,
                        "isComplete": false,
                        "objectives": [{"description": "击杀蝙蝠", "currentCount": 30, "maxCount": 50}]
                    },
                    {
                        "questKey": "QiChallenge2",
                        "title": "齐先生的作物",
                        "requester": "Qi",
                        "orderType": "Qi",
                        "daysLeft": 10,
                        "isComplete": false,
                        "objectives": [{"description": "出货齐瓜", "currentCount": 120, "maxCount": 500}]
                    }
                ],
                "fishCaughtIds": ["(O)128", "(O)163"],
                "farmhands": [
                    {"name": "Host", "isMainPlayer": true, "isOnline": true, "money": 50000}
                ],
                "godModeAudit": {
                    "used": true,
                    "actionCount": 2,
                    "lastAction": "give_item: (O)74 x1",
                    "lastUtc": "2026-12-11T00:00:00Z"
                }
            }"#,
        )
        .unwrap();
        let d = compute_derived_with_gifts(&full, &crate::gift_guide::GiftCatalog::builtin());
        assert!(d.tool_upgrade_urgent);
        assert_eq!(d.geodes_total_inventory, 10);
        assert_eq!(d.geodes_total_cracked, 48);
        assert_eq!(d.town_special_orders.len(), 1);
        assert_eq!(d.qi_special_orders.len(), 1);
        assert_eq!(d.special_orders_urgent_count, 1);
        assert!(d.god_mode_used);
        assert_eq!(d.farmhands_online_count, 1);
        assert_eq!(d.fish_caught_count, 2);
    }

    #[test]
    fn caches_telemetry_and_validates_save_mtime_offline() {
        let base = std::env::temp_dir().join(format!("junimobox_comp_cache_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let saves_root = base.join("Saves");
        let save_dir = saves_root.join("StarFarm_999");
        let cache_dir = base.join("cache");
        fs::create_dir_all(&save_dir).unwrap();
        let main_xml = save_dir.join("StarFarm_999");
        fs::write(&main_xml, "<SaveGame/>").unwrap();

        let state = RawGameState {
            is_loaded: true,
            save_folder: "StarFarm_999".into(),
            farm_name: "StarFarm".into(),
            money: 12345,
            ..Default::default()
        };
        save_cached_state(&cache_dir, std::slice::from_ref(&saves_root), &state).unwrap();

        let loaded = load_all_cached_states(&cache_dir, std::slice::from_ref(&saves_root));
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].0.state.money, 12345);
        assert_eq!(loaded[0].1, CacheFreshness::ExactMatch);

        // Removing the save marks cache as SaveMissing (still readable!)
        let _ = fs::remove_dir_all(&save_dir);
        let loaded2 = load_all_cached_states(&cache_dir, &[saves_root]);
        assert_eq!(loaded2.len(), 1);
        assert_eq!(loaded2[0].1, CacheFreshness::SaveMissing);

        let _ = fs::remove_dir_all(&base);
    }

    pub(super) fn companion_dll_fixture() -> Vec<u8> {
        // Synthetic file for testing the install transaction, not an executable fixture.
        let mut fixture = b"MZ".to_vec();
        for route in ["/v1/livephoto/start", "/v1/handshake", COMPANION_VERSION] {
            fixture.extend(route.encode_utf16().flat_map(u16::to_le_bytes));
        }
        fixture
    }

    #[test]
    fn companion_version_never_invents_the_installed_version() {
        use crate::util::{unique_temp_path, TempPathGuard};
        use CompanionInstallStatus::*;
        let game = TempPathGuard::new(unique_temp_path("junimo_companion_version", ""));
        let dst = game.path().join("Mods").join(COMPANION_MOD_FOLDER);
        fs::create_dir_all(&dst).unwrap();
        let inspect = || inspect_companion_status(Some(game.path()));
        assert!(matches!(inspect_companion_status(None), NoGameDir));
        assert!(matches!(inspect(), NotInstalled { .. }));
        let manifest = dst.join("manifest.json");
        fs::write(&manifest, format!("\u{feff}{{\"Version\": \" {COMPANION_VERSION} \"}}")).unwrap();
        let Installed { version, version_status, .. } = inspect() else { panic!() };
        assert_eq!(version.unwrap().to_string(), COMPANION_VERSION);
        assert_eq!(version_status, CompanionVersionStatus::MissingDll);
        fs::write(dst.join(COMPANION_DLL), b"MZ stale").unwrap();
        assert!(matches!(inspect(), Installed { version_status: CompanionVersionStatus::IncompatibleDll, .. }));

        fs::write(dst.join(COMPANION_DLL), companion_dll_fixture()).unwrap();
        for invalid in ["{", "{}", r#"{"Version": ""}"#, r#"{"Version": "bogus"}"#] {
            fs::write(&manifest, invalid).unwrap();
            assert!(matches!(inspect(), Installed {
                version: None,
                version_status: CompanionVersionStatus::Unknown,
                ..
            }));
        }
    }

    #[test]
    fn companion_version_compares_semver_and_verifies_the_actual_bundle() {
        use crate::util::{unique_temp_path, TempPathGuard};
        use CompanionVersionStatus::*;
        let root = TempPathGuard::new(unique_temp_path("junimo_companion_build", ""));
        let candidates = [root.path().join("source"), root.path().join("prebuilt")];
        for dir in &candidates {
            fs::create_dir_all(dir).unwrap();
        }
        let installed = root.path().join(COMPANION_DLL);
        let fixture = companion_dll_fixture();
        fs::write(&installed, &fixture).unwrap();
        let check = |v: &str| {
            let version = semver::Version::parse(v).unwrap();
            companion_version_status(&installed, Some(&version), None, &candidates)
        };
        assert_eq!(check("0.0.1"), Older);
        assert_eq!(check("9999.0.0"), Newer);
        let current = semver::Version::parse(COMPANION_VERSION).unwrap();
        if current.pre.is_empty() && current.build.is_empty() {
            assert_eq!(check(&format!("{current}-rc.1")), Older);
            assert_eq!(check(&format!("{current}+local")), DifferentBuild);
        }
        assert_eq!(check(COMPANION_VERSION), VersionOnly);
        fs::write(candidates[0].join(COMPANION_DLL), b"MZ stale").unwrap();
        assert_eq!(check(COMPANION_VERSION), VersionOnly);
        // The first compatible prebuilt DLL wins, even without an adjacent manifest.
        fs::write(candidates[1].join(COMPANION_DLL), &fixture).unwrap();
        assert_eq!(check(COMPANION_VERSION), Current);
        let mut changed = fixture;
        changed.push(0);
        fs::write(&installed, changed).unwrap();
        assert_eq!(check(COMPANION_VERSION), DifferentBuild);
    }

    #[test]
    fn installs_and_uninstalls_companion_mod_directly_in_game_dir() {
        let base = std::env::temp_dir().join(format!("junimobox_comp_inst_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let game_dir = base.join("StardewValley");
        fs::create_dir_all(&game_dir).unwrap();

        let source = base.join("component_fixture");
        fs::create_dir(&source).unwrap();
        let fixture = companion_dll_fixture();
        fs::write(source.join(COMPANION_DLL), fixture).unwrap();

        let st = install_companion_from_source(&game_dir, None, CompanionSource::Directory(read_disk_companion(&source, true).unwrap())).unwrap();
        match st {
            CompanionInstallStatus::Installed { path, bridge_mode, .. } => {
                assert!(path.join("manifest.json").is_file());
                assert_eq!(bridge_mode, "standalone");
                let manifest: Value =
                    serde_json::from_str(&fs::read_to_string(path.join("manifest.json")).unwrap()).unwrap();
                assert_eq!(manifest["UniqueID"], COMPANION_UNIQUE_ID);
            }
            other => panic!("expected Installed, got {other:?}"),
        }

        // A standalone config menu, even renamed and nested, switches the Companion to sync mode
        let nested = game_dir.join("Mods/Frameworks/Some Renamed Menu");
        fs::create_dir_all(&nested).unwrap();
        fs::write(
            nested.join("manifest.json"),
            "\u{feff}{ /* comment */ \"uniqueId\": \"spacechase0.GenericModConfigMenu\", \"EntryDll\": \"x.dll\" }",
        )
        .unwrap();
        assert_eq!(find_standalone_config_menu(&game_dir.join("Mods")), vec![nested.clone()]);
        let st2 = install_companion_from_source(&game_dir, None, CompanionSource::Directory(read_disk_companion(&source, true).unwrap())).unwrap();
        match st2 {
            CompanionInstallStatus::Installed { bridge_mode, .. } => {
                assert_eq!(bridge_mode, "sync");
            }
            other => panic!("expected Installed, got {other:?}"),
        }

        let mode_file = game_dir.join("Mods").join(COMPANION_MOD_FOLDER).join(COMPANION_MODE_FILE);
        assert_eq!(fs::read_to_string(&mode_file).unwrap(), "sync");

        // Off mode: no dependency; sync mode: own UniqueID plus an optional dependency
        install_companion_from_source(&game_dir, Some(ConfigBridgeMode::Off), CompanionSource::Directory(read_disk_companion(&source, true).unwrap())).unwrap();
        assert_eq!(fs::read_to_string(&mode_file).unwrap(), "off");
        install_companion_from_source(&game_dir, Some(ConfigBridgeMode::Sync), CompanionSource::Directory(read_disk_companion(&source, true).unwrap())).unwrap();
        assert_eq!(fs::read_to_string(&mode_file).unwrap(), "sync");
        let manifest = fs::read_to_string(game_dir.join("Mods").join(COMPANION_MOD_FOLDER).join("manifest.json")).unwrap();
        assert!(manifest.contains("\"JunimoBox.Companion\""));
        assert!(manifest.contains("\"IsRequired\": false"));

        let installed_dll = game_dir.join("Mods").join(COMPANION_MOD_FOLDER).join(COMPANION_DLL);
        let before = fs::read(&installed_dll).unwrap();
        fs::write(source.join(COMPANION_DLL), b"MZ stale fixture").unwrap();
        assert!(read_disk_companion(&source, true).is_none());
        assert_eq!(fs::read(&installed_dll).unwrap(), before);
        assert_eq!(fs::read_to_string(&mode_file).unwrap(), "sync");

        uninstall_companion_from_game_dir(&game_dir).unwrap();
        assert!(!game_dir.join("Mods").join(COMPANION_MOD_FOLDER).exists());
        let _ = fs::remove_dir_all(&base);
    }
}

#[cfg(test)]
mod config_bridge_mode_tests {
    use super::*;

    #[test]
    fn resolves_companion_mode_for_every_choice() {
        use ConfigBridgeMode::*;
        assert_eq!(resolve_companion_mode(None, false), "standalone");
        assert_eq!(resolve_companion_mode(None, true), "sync");
        assert_eq!(resolve_companion_mode(Some(Sync), false), "sync");
        assert_eq!(resolve_companion_mode(Some(Sync), true), "sync");
        assert_eq!(resolve_companion_mode(Some(Standalone), false), "standalone");
        assert_eq!(resolve_companion_mode(Some(Standalone), true), "sync");
        assert_eq!(resolve_companion_mode(Some(Off), true), "off");
        assert_eq!(resolve_companion_mode(Some(Off), false), "off");
    }

    #[test]
    fn old_saved_modes_still_load() {
        let m: ConfigBridgeMode = serde_json::from_str("\"mirror\"").unwrap();
        assert_eq!(m, ConfigBridgeMode::Sync);
        let m: ConfigBridgeMode = serde_json::from_str("\"builtin\"").unwrap();
        assert_eq!(m, ConfigBridgeMode::Standalone);
    }
}

#[cfg(test)]
mod companion_diagnosis_tests {
    use super::*;

    fn facts<'a>() -> CompanionFacts<'a> {
        CompanionFacts {
            enabled: true,
            game_running: true,
            dll_available: true,
            linked: Ok(()),
            mods_loaded: true,
            loaded_mod_names: vec!["Automate", "JunimoBox Companion"],
            skipped_mods: vec![],
            companion_errors: vec![],
        }
    }

    #[test]
    fn missing_from_profile_is_reported_first() {
        let mut f = facts();
        f.linked = Err("找不到 DLL");
        f.loaded_mod_names = vec!["Automate"];
        assert_eq!(diagnose_companion(&f), CompanionDiagnosis::NotInProfile("找不到 DLL".into()));
        assert!(diagnose_companion(&f).repairable());
    }

    #[test]
    fn not_in_loaded_list_after_loading() {
        let mut f = facts();
        f.loaded_mod_names = vec!["Automate", "Content Patcher"];
        assert_eq!(diagnose_companion(&f), CompanionDiagnosis::NotLoaded);
        f.mods_loaded = false;
        assert_eq!(diagnose_companion(&f), CompanionDiagnosis::StillLoading);
    }

    #[test]
    fn skipped_reason_and_companion_errors_are_surfaced() {
        let mut f = facts();
        f.skipped_mods = vec![("JunimoBox Companion", "requires SMAPI 9.0")];
        assert_eq!(diagnose_companion(&f), CompanionDiagnosis::Skipped("requires SMAPI 9.0".into()));
        let mut g = facts();
        g.companion_errors = vec!["gateway failed: address in use"];
        assert_eq!(diagnose_companion(&g), CompanionDiagnosis::CompanionError("gateway failed: address in use".into()));
        assert_eq!(diagnose_companion(&facts()), CompanionDiagnosis::Unreachable);
    }

    #[test]
    fn transitional_build_keeps_only_compatible_strictly_newer_installations() {
        let root = crate::util::TempPathGuard::new(crate::util::unique_temp_path("junimobox_carry_forward", ""));
        fs::create_dir_all(root.path()).unwrap();
        let tag = Some("v4.3.5-nightly.20261218");
        let app = "4.3.5-nightly.20261218";
        for (version, should_keep) in [(COMPANION_VERSION, false), ("4.3.2", false), ("4.3.6", true)] {
            let mut dll = super::tests::companion_dll_fixture();
            dll.extend(version.encode_utf16().flat_map(u16::to_le_bytes));
            fs::write(root.path().join(COMPANION_DLL), &dll).unwrap();
            fs::write(root.path().join("manifest.json"), COMPANION_MANIFEST_JSON.replace(COMPANION_VERSION, version)).unwrap();
            let disk = read_disk_companion(root.path(), false).unwrap();
            assert_eq!(keep_newer_for_transition(Some(&disk), tag, app), should_keep);
            assert!(!keep_newer_for_transition(Some(&disk), None, app));
            assert!(!keep_newer_for_transition(Some(&disk), tag, "4.3.5"));
        }
        fs::write(root.path().join(COMPANION_DLL), b"unusable").unwrap();
        assert!(!keep_newer_for_transition(read_disk_companion(root.path(), false).as_ref(), tag, app));
    }

    #[test]
    fn a_compatible_old_dev_binary_keeps_its_own_version_on_install() {
        let root = crate::util::TempPathGuard::new(crate::util::unique_temp_path(
            "junimobox_legacy_companion_fixture", "",
        ));
        let game_dir = root.path().join("game");
        let legacy_dir = root.path().join("legacy");
        fs::create_dir_all(&legacy_dir).unwrap();
        let old = "0.9.1";
        let mut bytes = b"MZ".to_vec();
        for marker in ["/v1/livephoto/start", "/v1/handshake", old] {
            bytes.extend(marker.encode_utf16().flat_map(u16::to_le_bytes));
        }
        fs::write(legacy_dir.join(COMPANION_DLL), &bytes).unwrap();
        assert!(read_disk_companion(&legacy_dir, true).is_none());
        let manifest = COMPANION_MANIFEST_JSON.replace(COMPANION_VERSION, old);
        fs::write(legacy_dir.join("manifest.json"), manifest).unwrap();
        let disk = read_disk_companion(&legacy_dir, true).unwrap();
        install_companion_from_source(&game_dir, None, CompanionSource::Directory(disk)).unwrap();
        let installed = game_dir.join("Mods").join(COMPANION_MOD_FOLDER);
        assert_eq!(read_installed_companion_version(&installed).as_deref(), Some(old));
        assert_eq!(fs::read(installed.join(COMPANION_DLL)).unwrap(), bytes);
        assert!(!sync_selected_companion_if_outdated(&game_dir, None, None, &[legacy_dir]).unwrap());
    }

    #[test]
    fn invalid_existing_companion_config_leaves_old_bundle_intact() {
        let root = crate::util::TempPathGuard::new(crate::util::unique_temp_path(
            "junimobox_invalid_companion_config", "",
        ));
        let game_dir = root.path().join("game");
        let installed = game_dir.join("Mods").join(COMPANION_MOD_FOLDER);
        fs::create_dir_all(installed.join("config.json")).unwrap();
        let current = super::tests::companion_dll_fixture();
        let mut fresh = current.clone();
        fresh.push(51);
        fs::write(installed.join(COMPANION_DLL), &current).unwrap();
        fs::write(installed.join("manifest.json"), COMPANION_MANIFEST_JSON).unwrap();
        assert!(sync_selected_companion_if_outdated(&game_dir, None, Some(&fresh), &[]).is_err());
        assert_eq!(fs::read(installed.join(COMPANION_DLL)).unwrap(), current);
        assert!(installed.join("config.json").is_dir());
    }

    #[test]
    fn first_run_after_binary_only_upgrade_syncs_the_embedded_payload() {
        let root = crate::util::TempPathGuard::new(crate::util::unique_temp_path(
            "junimobox_embedded_companion_fixture", "",
        ));
        let game_dir = root.path().join("game");
        let stale_sidecar = root.path().join("sidecar");
        let installed = game_dir.join("Mods").join(COMPANION_MOD_FOLDER);
        fs::create_dir_all(&stale_sidecar).unwrap();
        fs::create_dir_all(&installed).unwrap();
        let stale = super::tests::companion_dll_fixture();
        let mut fresh = stale.clone();
        fresh.push(37);
        for dir in [&stale_sidecar, &installed] {
            fs::write(dir.join(COMPANION_DLL), &stale).unwrap();
            fs::write(dir.join("manifest.json"), COMPANION_MANIFEST_JSON).unwrap();
        }
        let user_config = br#"{"userSetting":true}"#;
        fs::write(installed.join("config.json"), user_config).unwrap();
        fs::write(stale_sidecar.join("config.json"), b"not user state").unwrap();
        let sources = [stale_sidecar.clone()];
        assert!(sync_selected_companion_if_outdated(&game_dir, None, Some(&fresh), &sources).unwrap());
        assert_eq!(fs::read(installed.join(COMPANION_DLL)).unwrap(), fresh);
        assert_eq!(fs::read(stale_sidecar.join(COMPANION_DLL)).unwrap(), stale);
        assert_eq!(fs::read(installed.join("config.json")).unwrap(), user_config);
        assert_eq!(read_installed_companion_version(&installed).as_deref(), Some(COMPANION_VERSION));
        assert!(!sync_selected_companion_if_outdated(&game_dir, None, Some(&fresh), &sources).unwrap());
    }
}

#[cfg(test)]
mod orphan_item_tests {
    use super::*;

    #[test]
    fn recognises_items_from_removed_mods() {
        let o = orphan_mod_item("FlashShifter.StardewValleyExpandedCP_Minnow", "FlashShifter.StardewValleyExpandedCP_Minnow").unwrap();
        assert_eq!(o.mod_id, "FlashShifter.StardewValleyExpandedCP");
        assert_eq!(o.mod_label, "Stardew Valley Expanded");
        assert_eq!(o.name, "Minnow");
        let o = orphan_mod_item("(O)FlashShifter.StardewValleyExpandedCP_Butternut_Squash", "").unwrap();
        assert_eq!(o.name, "Butternut Squash");
    }

    #[test]
    fn leaves_normal_items_alone() {
        assert_eq!(orphan_mod_item("24", "防风草"), None);
        assert_eq!(orphan_mod_item("(O)128", "Pufferfish"), None);
        assert_eq!(orphan_mod_item("Some.Mod_Item", "Lovely Item"), None);
    }
}
