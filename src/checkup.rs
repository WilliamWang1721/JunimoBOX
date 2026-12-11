use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Default)]
pub struct CheckupItem {
    pub label: &'static str,
    pub current: usize,
    pub target: usize,
    pub weight_pct: f32,
    pub detail: String,
}

impl CheckupItem {
    pub fn ratio(&self) -> f32 {
        if self.target == 0 {
            1.0
        } else {
            (self.current as f32 / self.target as f32).clamp(0.0, 1.0)
        }
    }
}

#[derive(Debug, Clone)]
pub struct GrandpaCriterion {
    pub label: &'static str,
    pub earned: u8,
    pub max_points: u8,
    pub note: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct CheckupReport {
    pub save_folder: String,
    pub xml_path: PathBuf,
    pub file_mtime_secs: u64,
    pub player_name: String,
    pub farm_name: String,
    pub year: i32,
    pub season_cn: &'static str,
    pub day: i32,
    pub money: i64,
    pub total_money_earned: i64,
    pub milliseconds_played: u64,

    pub perfection_pct: f32,
    pub perfection_items: Vec<CheckupItem>,

    pub grandpa_score: u8,
    pub grandpa_candles: u8,
    pub grandpa_criteria: Vec<GrandpaCriterion>,

    pub museum_donations: usize,
    pub obelisks_built: usize,
    pub has_gold_clock: bool,
    pub community_center_complete: bool,
    pub rusty_key: bool,
    pub skull_key: bool,
    pub max_heart_friends: usize,
    pub eight_heart_friends: usize,
    // Modern 1.6 Perfection additions
    pub masteries: Vec<(&'static str, bool)>,
    pub stardrops: Vec<(&'static str, bool)>,
    pub secret_notes_found: usize,
    pub journal_scraps_found: usize,
}

impl CheckupReport {
    pub fn play_hours_label(&self) -> String {
        let mins = self.milliseconds_played / 60_000;
        let h = mins / 60;
        let m = mins % 60;
        format!("{h} 小时 {m} 分")
    }
}

/// Computes modification timestamp of a save file for automatic live watching.
pub fn save_file_mtime(path: &Path) -> u64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn read_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(xml[start..end].trim())
}

fn count_tag_occurrences(slice: &str, needle: &str) -> usize {
    slice.matches(needle).count()
}

/// Pure-Rust Stardew Checkup save XML analyzer:
/// parses Perfection Tracker (100%), Grandpa's Evaluation (21 pts), Obelisks, Gold Clock,
/// Shipping, Fishing, Cooking, Crafting, Stardrops, Friendships, Museum, and Golden Walnuts.
pub fn parse_save_checkup(saves_root: &Path, save_folder: &str) -> Result<CheckupReport, String> {
    let xml_path = saves_root.join(save_folder).join(save_folder);
    let mtime = save_file_mtime(&xml_path);
    let xml = fs::read_to_string(&xml_path)
        .map_err(|e| format!("无法读取存档文件 {}: {e}", xml_path.display()))?;

    let player = match (xml.find("<player>"), xml.find("</player>")) {
        (Some(a), Some(b)) if b > a => &xml[a..b],
        _ => &xml,
    };

    let parse_i64 = |src: &str, tag: &str, def: i64| -> i64 {
        read_tag(src, tag)
            .and_then(|v| v.parse::<i64>().ok())
            .unwrap_or(def)
    };

    let player_name = read_tag(player, "name").unwrap_or(save_folder).to_string();
    let farm_name = read_tag(player, "farmName").unwrap_or("星露谷").to_string();
    let year = parse_i64(&xml, "year", 1).max(1) as i32;
    let day = parse_i64(&xml, "dayOfMonth", 1).max(1) as i32;
    let season_cn = match read_tag(&xml, "currentSeason").unwrap_or("spring") {
        "summer" => "夏",
        "fall" => "秋",
        "winter" => "冬",
        _ => "春",
    };
    let money = parse_i64(player, "money", 0);
    let total_money_earned = parse_i64(player, "totalMoneyEarned", money).max(money);
    let milliseconds_played = parse_i64(player, "millisecondsPlayed", 0).max(0) as u64;

    let farming = parse_i64(player, "farmingLevel", 0).clamp(0, 10) as usize;
    let mining = parse_i64(player, "miningLevel", 0).clamp(0, 10) as usize;
    let foraging = parse_i64(player, "foragingLevel", 0).clamp(0, 10) as usize;
    let fishing = parse_i64(player, "fishingLevel", 0).clamp(0, 10) as usize;
    let combat = parse_i64(player, "combatLevel", 0).clamp(0, 10) as usize;
    let skill_total = farming + mining + foraging + fishing + combat;
    let house_upgrade = parse_i64(player, "houseUpgradeLevel", 0);
    let is_married = read_tag(player, "spouse").map(|s| !s.is_empty()).unwrap_or(false);

    // Mail flags (Stardrops, Community Center, Keys)
    let mail_block = read_tag(player, "mailReceived").unwrap_or("");
    let stardrop_keys = [
        "CF_Fair",
        "CF_Fish",
        "CF_Mines",
        "CF_Sewer",
        "CF_Spouse",
        "CF_Statue",
        "museumComplete",
    ];
    let stardrops = stardrop_keys
        .iter()
        .filter(|k| mail_block.contains(&format!("<string>{k}</string>")))
        .count()
        .min(7);
    let cc_complete = mail_block.contains("<string>ccIsComplete</string>");
    let cc_ceremony = mail_block.contains("<string>ccBoilerRoom</string>") && cc_complete;
    let rusty_key = mail_block.contains("<string>HasRustyKey</string>")
        || read_tag(player, "hasRustyKey") == Some("true");
    let skull_key = mail_block.contains("<string>HasSkullKey</string>")
        || read_tag(player, "hasSkullKey") == Some("true");

    // Collection dictionary counts
    let shipped = read_tag(player, "basicShipped")
        .map(|b| count_tag_occurrences(b, "<item>"))
        .unwrap_or(0);
    let fish_caught = read_tag(player, "fishCaught")
        .map(|b| count_tag_occurrences(b, "<item>"))
        .unwrap_or(0);
    let cooked = read_tag(player, "recipesCooked")
        .map(|b| count_tag_occurrences(b, "<item>"))
        .unwrap_or(0);
    // Count crafting recipes crafted at least once (<int>N</int> where N > 0)
    let crafted = read_tag(player, "craftingRecipes")
        .map(|b| {
            b.split("<item>")
                .skip(1)
                .filter(|chunk| {
                    read_tag(chunk, "int")
                        .and_then(|v| v.parse::<i64>().ok())
                        .map(|n| n > 0)
                        .unwrap_or(false)
                })
                .count()
        })
        .unwrap_or(0);

    // Friendships (8-heart & max-heart counts)
    let mut eight_heart_friends = 0usize;
    let mut max_heart_friends = 0usize;
    if let Some(fs_block) = read_tag(player, "friendshipData") {
        for chunk in fs_block.split("<item>").skip(1) {
            let pts = read_tag(chunk, "Points")
                .and_then(|v| v.parse::<i64>().ok())
                .unwrap_or(0);
            if pts >= 2000 {
                eight_heart_friends += 1;
            }
            if pts >= 2500 {
                max_heart_friends += 1;
            }
        }
    }

    // Museum donations & Golden Walnuts
    let museum_donations = read_tag(&xml, "museumPieces")
        .map(|b| count_tag_occurrences(b, "<item>"))
        .unwrap_or(0);
    let golden_walnuts = parse_i64(&xml, "goldenWalnutsFound", 0).clamp(0, 130) as usize;

    // Farm Obelisks & Gold Clock
    let mut obelisk_set: HashSet<&str> = HashSet::new();
    for ob in ["Earth Obelisk", "Water Obelisk", "Desert Obelisk", "Island Obelisk"] {
        if xml.contains(&format!("<buildingType>{ob}</buildingType>")) {
            obelisk_set.insert(ob);
        }
    }
    let obelisks_built = obelisk_set.len();
    let has_gold_clock = xml.contains("<buildingType>Gold Clock</buildingType>");

    // Monster eradication progress (approximate via achievement/kill categories)
    let monster_done = if mail_block.contains("<string>Gil_Slime Charmer Ring</string>") { 4 } else { 0 }
        + if mail_block.contains("<string>Gil_Savage Ring</string>") { 4 } else { 0 }
        + if mail_block.contains("<string>Gil_Burglar's Ring</string>") { 4 } else { 0 };
    let monster_done = monster_done.min(12);

    // Official Stardew Valley 1.6 Perfection Tracker (100% total weight)
    let perfection_items = vec![
        CheckupItem {
            label: "出货图鉴",
            current: shipped.min(145),
            target: 145,
            weight_pct: 15.0,
            detail: format!("已出货 {shipped} / 145 种物品"),
        },
        CheckupItem {
            label: "四座传送图腾柱",
            current: obelisks_built,
            target: 4,
            weight_pct: 4.0,
            detail: format!("已建造 {obelisks_built} / 4 座"),
        },
        CheckupItem {
            label: "黄金时钟",
            current: usize::from(has_gold_clock),
            target: 1,
            weight_pct: 10.0,
            detail: if has_gold_clock { "已建造 (10,000,000 G)".into() } else { "尚未建造（需 10,000,000 G）".into() },
        },
        CheckupItem {
            label: "怪物讨伐目标",
            current: monster_done,
            target: 12,
            weight_pct: 15.0,
            detail: format!("已完成 {monster_done} / 12 项讨伐指标"),
        },
        CheckupItem {
            label: "村民满心好感",
            current: max_heart_friends.min(34),
            target: 34,
            weight_pct: 11.0,
            detail: format!("满心 {max_heart_friends} 位（8心+ {eight_heart_friends} 位）"),
        },
        CheckupItem {
            label: "五大技能总等级",
            current: skill_total.min(50),
            target: 50,
            weight_pct: 5.0,
            detail: format!("耕{farming} 矿{mining} 采{foraging} 钓{fishing} 战{combat}（共 {skill_total}/50）"),
        },
        CheckupItem {
            label: "全星之果实",
            current: stardrops,
            target: 7,
            weight_pct: 10.0,
            detail: format!("已收集 {stardrops} / 7 颗"),
        },
        CheckupItem {
            label: "全烹饪食谱",
            current: cooked.min(81),
            target: 81,
            weight_pct: 10.0,
            detail: format!("已烹饪 {cooked} / 81 道"),
        },
        CheckupItem {
            label: "全打造配方",
            current: crafted.min(149),
            target: 149,
            weight_pct: 10.0,
            detail: format!("已打造 {crafted} / 149 种"),
        },
        CheckupItem {
            label: "全鱼类图鉴",
            current: fish_caught.min(72),
            target: 72,
            weight_pct: 10.0,
            detail: format!("已钓获 {fish_caught} / 72 种"),
        },
        CheckupItem {
            label: "姜岛黄金核桃",
            current: golden_walnuts,
            target: 130,
            weight_pct: 5.0,
            detail: format!("已找到 {golden_walnuts} / 130 颗"),
        },
    ];

    let total_w: f32 = perfection_items.iter().map(|i| i.weight_pct).sum();
    let earned_w: f32 = perfection_items
        .iter()
        .map(|i| i.ratio() * i.weight_pct)
        .sum();
    let perfection_pct = if total_w > 0.0 {
        (earned_w / total_w * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    // Official Grandpa's Evaluation (21 pts max; 12+ pts = 4 candles & Statue of Perfection)
    let earn_pts: u8 = if total_money_earned >= 1_000_000 {
        7
    } else if total_money_earned >= 500_000 {
        5
    } else if total_money_earned >= 300_000 {
        4
    } else if total_money_earned >= 200_000 {
        3
    } else if total_money_earned >= 100_000 {
        2
    } else if total_money_earned >= 50_000 {
        1
    } else {
        0
    };
    let skill_pts: u8 = if skill_total >= 50 { 2 } else if skill_total >= 30 { 1 } else { 0 };
    let museum_pts: u8 = u8::from(museum_donations >= 95);
    let fish_pts: u8 = u8::from(fish_caught >= 72);
    let ship_pts: u8 = u8::from(shipped >= 145);
    let married_pts: u8 = u8::from(is_married && house_upgrade >= 2);
    let friend_pts: u8 = if eight_heart_friends >= 10 { 2 } else if eight_heart_friends >= 5 { 1 } else { 0 };
    let cc_pts: u8 = u8::from(cc_complete) + if cc_ceremony { 2 } else { 0 };
    let key_pts: u8 = u8::from(rusty_key) + u8::from(skull_key);

    let grandpa_criteria = vec![
        GrandpaCriterion { label: "累计总收益", earned: earn_pts, max_points: 7, note: format!("累计 {} G（100万满7分）", total_money_earned) },
        GrandpaCriterion { label: "技能总等级", earned: skill_pts, max_points: 2, note: format!("{skill_total} 级（30级1分 / 50级2分）") },
        GrandpaCriterion { label: "社区中心献祭", earned: cc_pts, max_points: 3, note: if cc_complete { "已完成社区中心".into() } else { "尚未完成社区中心".into() } },
        GrandpaCriterion { label: "村民 8 心好友", earned: friend_pts, max_points: 2, note: format!("{eight_heart_friends} 位（5位1分 / 10位2分）") },
        GrandpaCriterion { label: "结婚与农舍升级", earned: married_pts, max_points: 1, note: if married_pts == 1 { "已结婚且农舍≥2级".into() } else { "需结婚且农舍升至2级".into() } },
        GrandpaCriterion { label: "生锈钥匙与头骨钥匙", earned: key_pts, max_points: 2, note: format!("下水道:{} · 沙漠矿井:{}", if rusty_key { "✓" } else { "✗" }, if skull_key { "✓" } else { "✗" }) },
        GrandpaCriterion { label: "博物馆全收集", earned: museum_pts, max_points: 1, note: format!("{museum_donations}/95 件") },
        GrandpaCriterion { label: "全鱼类图鉴", earned: fish_pts, max_points: 1, note: format!("{fish_caught}/72 种") },
        GrandpaCriterion { label: "全出货图鉴", earned: ship_pts, max_points: 1, note: format!("{shipped}/145 种") },
    ];
    let grandpa_score: u8 = grandpa_criteria.iter().map(|c| c.earned).sum();
    let grandpa_candles: u8 = if grandpa_score >= 12 {
        4
    } else if grandpa_score >= 8 {
        3
    } else if grandpa_score >= 4 {
        2
    } else {
        1
    };

    Ok(CheckupReport {
        save_folder: save_folder.to_string(),
        xml_path,
        file_mtime_secs: mtime,
        player_name,
        farm_name,
        year,
        season_cn,
        day,
        money,
        total_money_earned,
        milliseconds_played,
        perfection_pct,
        perfection_items,
        grandpa_score,
        grandpa_candles,
        grandpa_criteria,
        museum_donations,
        obelisks_built,
        has_gold_clock,
        community_center_complete: cc_complete,
        rusty_key,
        skull_key,
        max_heart_friends,
        eight_heart_friends,
        masteries: vec![
            ("耕种精通", player.contains("<string>mastery_0</string>")),
            ("钓鱼精通", player.contains("<string>mastery_1</string>")),
            ("采集精通", player.contains("<string>mastery_2</string>")),
            ("采矿精通", player.contains("<string>mastery_3</string>")),
            ("战斗精通", player.contains("<string>mastery_4</string>")),
        ],
        stardrops: vec![
            ("星露谷展览会", player.contains("<string>CF_Fair</string>")),
            ("矿井第 100 层", player.contains("<string>CF_Mines</string>")),
            ("伴侣 12.5 心", player.contains("<string>CF_Spouse</string>")),
            ("下水道科罗布斯", player.contains("<string>CF_Sewer</string>")),
            ("秘密森林老大师", player.contains("<string>CF_Statue</string>")),
            ("全鱼类图鉴威利", player.contains("<string>CF_Fish</string>")),
            ("博物馆全收集", player.contains("<string>museumComplete</string>")),
        ],
        secret_notes_found: read_tag(player, "secretNotesSeen")
            .map(|s| count_tag_occurrences(s, "<int>").min(25))
            .unwrap_or(0),
        journal_scraps_found: read_tag(player, "secretNotesSeen")
            .map(|s| {
                s.split("<int>")
                    .skip(1)
                    .filter_map(|part| part.split("</int>").next()?.trim().parse::<u32>().ok())
                    .filter(|&id| (1001..=1011).contains(&id))
                    .count()
                    .min(11)
            })
            .unwrap_or(0),
    })
}

/// Battery Pack / Solar Panel & Lightning Rod Charging Calculator
#[derive(Debug, Clone)]
pub struct BatteryCalcResult {
    pub batteries_per_week: f32,
    pub days_to_target: u32,
    pub total_value_gold: i64,
}

pub fn calculate_battery_charging(
    lightning_rods: u32,
    solar_panels: u32,
    storm_days_per_season: u32,
    target_batteries: u32,
) -> BatteryCalcResult {
    // Solar panel produces 1 battery every 7 sunny days; lightning rod ~0.85 battery per storm day
    let solar_per_season = (solar_panels as f32) * ((28u32.saturating_sub(storm_days_per_season)) as f32 / 7.0);
    let storm_per_season = (lightning_rods as f32) * (storm_days_per_season as f32) * 0.85;
    let per_season = solar_per_season + storm_per_season;
    let per_week = per_season / 4.0;
    let per_day = per_season / 28.0;
    let days_to_target = if per_day > 0.001 {
        ((target_batteries as f32) / per_day).ceil() as u32
    } else {
        0
    };
    let total_value_gold = (target_batteries as i64) * 500;
    BatteryCalcResult {
        batteries_per_week: per_week,
        days_to_target,
        total_value_gold,
    }
}

/// Keg Wine Profit & Gold Clock Countdown Calculator
#[derive(Debug, Clone)]
pub struct KegProfitResult {
    pub wine_unit_price: i64,
    pub weekly_revenue: i64,
    pub weeks_to_gold_clock: u32,
}

pub fn calculate_keg_profit(
    keg_count: u32,
    base_fruit_price: i64,
    has_artisan: bool,
    current_money: i64,
) -> KegProfitResult {
    let raw_wine = base_fruit_price * 3;
    let wine_unit_price = if has_artisan {
        ((raw_wine as f64) * 1.4).round() as i64
    } else {
        raw_wine
    };
    let weekly_revenue = (keg_count as i64) * wine_unit_price;
    let remaining = (10_000_000 - current_money).max(0);
    let weeks_to_gold_clock = if weekly_revenue > 0 && remaining > 0 {
        ((remaining as f64) / (weekly_revenue as f64)).ceil() as u32
    } else {
        0
    };
    KegProfitResult {
        wine_unit_price,
        weekly_revenue,
        weeks_to_gold_clock,
    }
}


/// Crop & Artisan Profit Calculation Engine (JunimoBox Farm Profit Actuary)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfitSeason {
    Spring,
    Summer,
    Fall,
    Greenhouse,
}

impl ProfitSeason {
    pub fn label_cn(self) -> &'static str {
        match self {
            ProfitSeason::Spring => "春季 (28天)",
            ProfitSeason::Summer => "夏季 (28天)",
            ProfitSeason::Fall => "秋季 (28天)",
            ProfitSeason::Greenhouse => "温室/姜岛 (112天)",
        }
    }
    pub fn default_days(self) -> u32 {
        match self {
            ProfitSeason::Greenhouse => 112,
            _ => 28,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FertilizerKind {
    None,
    SpeedGro,
    DeluxeSpeedGro,
    HyperSpeedGro,
}

impl FertilizerKind {
    pub fn label_cn(self) -> &'static str {
        match self {
            FertilizerKind::None => "无肥料",
            FertilizerKind::SpeedGro => "生长激素 (-10%)",
            FertilizerKind::DeluxeSpeedGro => "高级生长激素 (-25%)",
            FertilizerKind::HyperSpeedGro => "顶级生长激素 (-33%)",
        }
    }
    pub fn speed_mult(self) -> f64 {
        match self {
            FertilizerKind::None => 1.0,
            FertilizerKind::SpeedGro => 0.90,
            FertilizerKind::DeluxeSpeedGro => 0.75,
            FertilizerKind::HyperSpeedGro => 0.67,
        }
    }
    pub fn seed_cost_add(self) -> i64 {
        match self {
            FertilizerKind::None => 0,
            FertilizerKind::SpeedGro => 100,
            FertilizerKind::DeluxeSpeedGro => 150,
            FertilizerKind::HyperSpeedGro => 220,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessMethod {
    Raw,
    PreservesJar,
    Keg,
    Dehydrator,
    IridiumCask,
}

impl ProcessMethod {
    pub fn label_cn(self) -> &'static str {
        match self {
            ProcessMethod::Raw => "原果直卖",
            ProcessMethod::PreservesJar => "罐头瓶加工",
            ProcessMethod::Keg => "小桶酿酒/果汁",
            ProcessMethod::Dehydrator => "1.6 烘干机(5合1)",
            ProcessMethod::IridiumCask => "小桶+木桶铱星陈酿",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CropProfitRow {
    pub name: &'static str,
    pub seed_cost: i64,
    pub harvests: u32,
    pub unit_sell_price: i64,
    pub net_profit_per_tile: i64,
    pub gold_per_day: f64,
    pub roi_pct: f64,
}

struct CropSpec {
    name: &'static str,
    seasons: &'static [ProfitSeason],
    seed_cost: i64,
    grow_days: u32,
    regrow_days: Option<u32>,
    yield_per_harvest: f64,
    base_sell: i64,
    is_fruit: bool,
    keg_override: Option<i64>,
}

const CROP_SPECS: &[CropSpec] = &[
    CropSpec { name: "上古水果", seasons: &[ProfitSeason::Spring, ProfitSeason::Summer, ProfitSeason::Fall, ProfitSeason::Greenhouse], seed_cost: 0, grow_days: 28, regrow_days: Some(7), yield_per_harvest: 1.0, base_sell: 550, is_fruit: true, keg_override: None },
    CropSpec { name: "杨桃", seasons: &[ProfitSeason::Summer, ProfitSeason::Greenhouse], seed_cost: 400, grow_days: 13, regrow_days: None, yield_per_harvest: 1.0, base_sell: 750, is_fruit: true, keg_override: None },
    CropSpec { name: "草莓", seasons: &[ProfitSeason::Spring, ProfitSeason::Greenhouse], seed_cost: 100, grow_days: 8, regrow_days: Some(4), yield_per_harvest: 1.02, base_sell: 120, is_fruit: true, keg_override: None },
    CropSpec { name: "大黄", seasons: &[ProfitSeason::Spring, ProfitSeason::Greenhouse], seed_cost: 100, grow_days: 13, regrow_days: None, yield_per_harvest: 1.0, base_sell: 220, is_fruit: true, keg_override: None },
    CropSpec { name: "花椰菜", seasons: &[ProfitSeason::Spring], seed_cost: 80, grow_days: 12, regrow_days: None, yield_per_harvest: 1.0, base_sell: 175, is_fruit: false, keg_override: None },
    CropSpec { name: "防风草", seasons: &[ProfitSeason::Spring], seed_cost: 20, grow_days: 4, regrow_days: None, yield_per_harvest: 1.0, base_sell: 35, is_fruit: false, keg_override: None },
    CropSpec { name: "土豆", seasons: &[ProfitSeason::Spring], seed_cost: 50, grow_days: 6, regrow_days: None, yield_per_harvest: 1.25, base_sell: 80, is_fruit: false, keg_override: None },
    CropSpec { name: "蓝莓", seasons: &[ProfitSeason::Summer, ProfitSeason::Greenhouse], seed_cost: 80, grow_days: 13, regrow_days: Some(4), yield_per_harvest: 3.02, base_sell: 50, is_fruit: true, keg_override: None },
    CropSpec { name: "甜瓜", seasons: &[ProfitSeason::Summer, ProfitSeason::Greenhouse], seed_cost: 80, grow_days: 12, regrow_days: None, yield_per_harvest: 1.0, base_sell: 250, is_fruit: true, keg_override: None },
    CropSpec { name: "啤酒花", seasons: &[ProfitSeason::Summer, ProfitSeason::Greenhouse], seed_cost: 60, grow_days: 11, regrow_days: Some(1), yield_per_harvest: 1.0, base_sell: 25, is_fruit: false, keg_override: Some(300) },
    CropSpec { name: "菠萝", seasons: &[ProfitSeason::Summer, ProfitSeason::Greenhouse], seed_cost: 0, grow_days: 14, regrow_days: Some(7), yield_per_harvest: 1.0, base_sell: 300, is_fruit: true, keg_override: None },
    CropSpec { name: "甜宝石莓", seasons: &[ProfitSeason::Fall, ProfitSeason::Greenhouse], seed_cost: 1000, grow_days: 24, regrow_days: None, yield_per_harvest: 1.0, base_sell: 3000, is_fruit: false, keg_override: None },
    CropSpec { name: "南瓜", seasons: &[ProfitSeason::Fall, ProfitSeason::Greenhouse], seed_cost: 100, grow_days: 13, regrow_days: None, yield_per_harvest: 1.0, base_sell: 320, is_fruit: false, keg_override: None },
    CropSpec { name: "蔓越莓", seasons: &[ProfitSeason::Fall, ProfitSeason::Greenhouse], seed_cost: 240, grow_days: 7, regrow_days: Some(5), yield_per_harvest: 2.02, base_sell: 75, is_fruit: true, keg_override: None },
    CropSpec { name: "葡萄", seasons: &[ProfitSeason::Fall], seed_cost: 60, grow_days: 10, regrow_days: Some(3), yield_per_harvest: 1.0, base_sell: 80, is_fruit: true, keg_override: None },
];

pub fn calculate_crop_profits(
    season: ProfitSeason,
    days_available: u32,
    fertilizer: FertilizerKind,
    method: ProcessMethod,
    has_tiller: bool,
    has_artisan: bool,
) -> Vec<CropProfitRow> {
    let days = days_available.max(1);
    let mut rows = Vec::new();
    for spec in CROP_SPECS {
        if !spec.seasons.contains(&season) {
            continue;
        }
        let eff_grow = ((spec.grow_days as f64) * fertilizer.speed_mult()).floor().max(1.0) as u32;
        if eff_grow > days {
            continue;
        }
        let (harvests, plantings) = if let Some(regrow) = spec.regrow_days {
            let rem = days.saturating_sub(eff_grow);
            (1 + rem / regrow.max(1), 1u32)
        } else {
            let n = days / eff_grow;
            (n, n)
        };
        if harvests == 0 {
            continue;
        }

        let base = spec.base_sell as f64;
        let artisan_mult = if has_artisan { 1.4 } else { 1.0 };
        let tiller_mult = if has_tiller { 1.1 } else { 1.0 };

        let unit_sell = match method {
            ProcessMethod::Raw => (base * tiller_mult).round() as i64,
            ProcessMethod::PreservesJar => ((base * 2.0 + 50.0) * artisan_mult).round() as i64,
            ProcessMethod::Keg => {
                let raw_keg = if let Some(ov) = spec.keg_override {
                    ov as f64
                } else if spec.is_fruit {
                    base * 3.0
                } else {
                    base * 2.25
                };
                (raw_keg * artisan_mult).round() as i64
            }
            ProcessMethod::Dehydrator => {
                if spec.is_fruit {
                    // 5 fruits -> (7.5 * base + 25), so per-fruit value is (1.5 * base + 5)
                    ((base * 1.5 + 5.0) * artisan_mult).round() as i64
                } else {
                    (base * tiller_mult).round() as i64
                }
            }
            ProcessMethod::IridiumCask => {
                let raw_keg = if let Some(ov) = spec.keg_override {
                    ov as f64
                } else if spec.is_fruit {
                    base * 3.0
                } else {
                    base * 2.25
                };
                (raw_keg * 2.0 * artisan_mult).round() as i64
            }
        };

        let total_units = (harvests as f64) * spec.yield_per_harvest;
        let gross = (total_units * (unit_sell as f64)).round() as i64;
        let total_cost = (plantings as i64) * spec.seed_cost + fertilizer.seed_cost_add();
        let net = gross - total_cost;
        let gold_per_day = (net as f64) / (days as f64);
        let roi_pct = if total_cost > 0 {
            (net as f64) / (total_cost as f64) * 100.0
        } else {
            999.0
        };

        rows.push(CropProfitRow {
            name: spec.name,
            seed_cost: spec.seed_cost,
            harvests,
            unit_sell_price: unit_sell,
            net_profit_per_tile: net,
            gold_per_day,
            roi_pct,
        });
    }
    rows.sort_by(|a, b| b.gold_per_day.total_cmp(&a.gold_per_day));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_save_xml_for_checkup_perfection_and_grandpa() {
        let base = std::env::temp_dir().join(format!("junimobox_checkup_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let save_dir = base.join("Pelican_42");
        fs::create_dir_all(&save_dir).unwrap();
        let sample_xml = r#"<SaveGame>
            <year>3</year><currentSeason>fall</currentSeason><dayOfMonth>12</dayOfMonth>
            <goldenWalnutsFound>65</goldenWalnutsFound>
            <player>
                <name>StarFox</name><farmName>Pelican</farmName>
                <money>250000</money><totalMoneyEarned>1200000</totalMoneyEarned>
                <millisecondsPlayed>7200000</millisecondsPlayed>
                <farmingLevel>10</farmingLevel><miningLevel>10</miningLevel>
                <foragingLevel>10</foragingLevel><fishingLevel>10</fishingLevel><combatLevel>10</combatLevel>
                <houseUpgradeLevel>2</houseUpgradeLevel><spouse>Abigail</spouse>
                <mailReceived>
                    <string>CF_Fair</string><string>CF_Mines</string>
                    <string>ccIsComplete</string><string>ccBoilerRoom</string>
                    <string>HasRustyKey</string><string>HasSkullKey</string>
                </mailReceived>
                <basicShipped><item>a</item><item>b</item></basicShipped>
                <fishCaught><item>f1</item></fishCaught>
                <recipesCooked><item>c1</item></recipesCooked>
                <craftingRecipes><item><int>3</int></item><item><int>0</int></item></craftingRecipes>
                <friendshipData>
                    <item><Points>2500</Points></item>
                    <item><Points>2100</Points></item>
                </friendshipData>
            </player>
            <buildingType>Earth Obelisk</buildingType>
            <buildingType>Gold Clock</buildingType>
            <museumPieces><item>m1</item><item>m2</item></museumPieces>
        </SaveGame>"#;
        fs::write(save_dir.join("Pelican_42"), sample_xml).unwrap();

        let rep = parse_save_checkup(&base, "Pelican_42").unwrap();
        assert_eq!(rep.player_name, "StarFox");
        assert_eq!(rep.grandpa_score, 15); // 7(earn)+2(skill)+3(cc)+1(married)+2(keys)
        assert_eq!(rep.grandpa_candles, 4);
        assert!(rep.has_gold_clock);
        assert_eq!(rep.obelisks_built, 1);
        assert!(rep.perfection_pct > 20.0);

        let bat = calculate_battery_charging(10, 14, 4, 50);
        assert!(bat.batteries_per_week > 10.0);
        assert!(bat.days_to_target > 0);

        let keg = calculate_keg_profit(100, 550, true, 1_000_000);
        assert_eq!(keg.wine_unit_price, 2310);
        assert_eq!(keg.weekly_revenue, 231_000);
        assert_eq!(keg.weeks_to_gold_clock, 39);

        let _ = fs::remove_dir_all(&base);
    }
}
