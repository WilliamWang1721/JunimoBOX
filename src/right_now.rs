//! 「此刻可做」实时决策引擎：
//! 1. 此刻可钓 (Fish Right Now) — 完整星露谷 1.6 鱼类数据库（64 种），按季节/天气/时间/地点/献祭/图鉴过滤与优先级排序。
//! 2. 作物种植倒计时 ("今天种还来得及收几茬") — 支持多季作物跨季计算、生长激素与农业学家职业加成。

use crate::checkup::ProfitSeason;
use serde::{Deserialize, Serialize};

/// 游戏内四季枚举（与存档和伴生 Mod 同步，也支持离线手动切换）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum GameSeason {
    Spring,
    Summer,
    Fall,
    Winter,
}

impl GameSeason {
    pub const ALL: [GameSeason; 4] = [
        GameSeason::Spring,
        GameSeason::Summer,
        GameSeason::Fall,
        GameSeason::Winter,
    ];

    pub fn next(self) -> Self {
        match self {
            GameSeason::Spring => GameSeason::Summer,
            GameSeason::Summer => GameSeason::Fall,
            GameSeason::Fall => GameSeason::Winter,
            GameSeason::Winter => GameSeason::Spring,
        }
    }

    pub fn label_zh(self) -> &'static str {
        match self {
            GameSeason::Spring => "春季",
            GameSeason::Summer => "夏季",
            GameSeason::Fall => "秋季",
            GameSeason::Winter => "冬季",
        }
    }

    pub fn short_zh(self) -> &'static str {
        match self {
            GameSeason::Spring => "春",
            GameSeason::Summer => "夏",
            GameSeason::Fall => "秋",
            GameSeason::Winter => "冬",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            GameSeason::Spring => "Spring",
            GameSeason::Summer => "Summer",
            GameSeason::Fall => "Fall",
            GameSeason::Winter => "Winter",
        }
    }

    pub fn from_str_loose(raw: &str) -> Option<Self> {
        let s = raw.trim().to_ascii_lowercase();
        match s.as_str() {
            "spring" | "春" | "春季" => Some(GameSeason::Spring),
            "summer" | "夏" | "夏季" => Some(GameSeason::Summer),
            "fall" | "autumn" | "秋" | "秋季" => Some(GameSeason::Fall),
            "winter" | "冬" | "冬季" => Some(GameSeason::Winter),
            _ => {
                if raw.contains('春') {
                    Some(GameSeason::Spring)
                } else if raw.contains('夏') {
                    Some(GameSeason::Summer)
                } else if raw.contains('秋') {
                    Some(GameSeason::Fall)
                } else if raw.contains('冬') {
                    Some(GameSeason::Winter)
                } else {
                    None
                }
            }
        }
    }

    pub fn to_profit_season(self) -> Option<ProfitSeason> {
        match self {
            GameSeason::Spring => Some(ProfitSeason::Spring),
            GameSeason::Summer => Some(ProfitSeason::Summer),
            GameSeason::Fall => Some(ProfitSeason::Fall),
            GameSeason::Winter => None,
        }
    }
}

/// 钓鱼天气条件（微风/下雪在游戏内视作晴天，雷雨/绿雨视作雨天）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WeatherReq {
    Any,
    Sunny,
    Rainy,
}

impl WeatherReq {
    pub const ALL: [WeatherReq; 3] = [WeatherReq::Any, WeatherReq::Sunny, WeatherReq::Rainy];

    pub fn label_zh(self) -> &'static str {
        match self {
            WeatherReq::Any => "任意天气",
            WeatherReq::Sunny => "晴天",
            WeatherReq::Rainy => "雨天/雷雨",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            WeatherReq::Any => "Any weather",
            WeatherReq::Sunny => "Sunny",
            WeatherReq::Rainy => "Rain or thunderstorms",
        }
    }

    pub fn from_live_str(raw: &str) -> Self {
        let s = raw.trim().to_ascii_lowercase();
        if s.contains("rain")
            || s.contains("storm")
            || s.contains("green")
            || raw.contains('雨')
            || raw.contains('雷')
        {
            WeatherReq::Rainy
        } else if s.contains("sun")
            || s.contains("wind")
            || s.contains("snow")
            || s.contains("clear")
            || raw.contains('晴')
            || raw.contains('风')
            || raw.contains('雪')
        {
            WeatherReq::Sunny
        } else {
            WeatherReq::Any
        }
    }

    pub fn matches(self, current: WeatherReq) -> bool {
        match (self, current) {
            (WeatherReq::Any, _) => true,
            (_, WeatherReq::Any) => true,
            (a, b) => a == b,
        }
    }
}

/// 格式化星露谷时间整数（600..=2600）为可读时钟字符串，如 `06:00`、`18:30`、`次日02:00`。
pub fn format_game_time(time_of_day: u32) -> String {
    format_game_time_with_next_day(time_of_day, "次日")
}

pub fn format_game_time_en(time_of_day: u32) -> String {
    format_game_time_with_next_day(time_of_day, "Next day ")
}

fn format_game_time_with_next_day(time_of_day: u32, next_day: &str) -> String {
    let clamped = time_of_day.clamp(600, 2600);
    let hour = clamped / 100;
    let min = (clamped % 100).min(59);
    if hour >= 24 {
        format!("{next_day}{:02}:{:02}", hour - 24, min)
    } else {
        format!("{:02}:{:02}", hour, min)
    }
}

// ============================================================================
// 1. 此刻可钓 (Fish Right Now)
// ============================================================================

#[derive(Debug, Clone, Copy)]
pub struct FishEntry {
    pub id: &'static str,
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub seasons: &'static [GameSeason],
    pub weather: WeatherReq,
    pub time_start: u32,
    pub time_end: u32,
    pub locations_zh: &'static str,
    pub locations_en: &'static str,
    pub difficulty: u8,
    pub bundle_zh: Option<&'static str>,
    pub is_legendary: bool,
}

const ALL_SEASONS: &[GameSeason] = &[
    GameSeason::Spring,
    GameSeason::Summer,
    GameSeason::Fall,
    GameSeason::Winter,
];
const SPRING: &[GameSeason] = &[GameSeason::Spring];
const SUMMER: &[GameSeason] = &[GameSeason::Summer];
const FALL: &[GameSeason] = &[GameSeason::Fall];
const WINTER: &[GameSeason] = &[GameSeason::Winter];
const SPRING_SUMMER: &[GameSeason] = &[GameSeason::Spring, GameSeason::Summer];
const SPRING_FALL: &[GameSeason] = &[GameSeason::Spring, GameSeason::Fall];
const SPRING_WINTER: &[GameSeason] = &[GameSeason::Spring, GameSeason::Winter];
const SUMMER_FALL: &[GameSeason] = &[GameSeason::Summer, GameSeason::Fall];
const SUMMER_WINTER: &[GameSeason] = &[GameSeason::Summer, GameSeason::Winter];
const FALL_WINTER: &[GameSeason] = &[GameSeason::Fall, GameSeason::Winter];
const SPRING_FALL_WINTER: &[GameSeason] =
    &[GameSeason::Spring, GameSeason::Fall, GameSeason::Winter];
const SPRING_SUMMER_FALL: &[GameSeason] =
    &[GameSeason::Spring, GameSeason::Summer, GameSeason::Fall];
const SPRING_SUMMER_WINTER: &[GameSeason] =
    &[GameSeason::Spring, GameSeason::Summer, GameSeason::Winter];

/// 星露谷物语 1.6 完整鱼类数据库（64 种：四季水域、矿井、沙漠、下水道、虫穴、沼泽、夜市、姜岛、1.6 瀑布与果冻、经典鱼王及齐先生大家族）。
pub const FISH_DB: &[FishEntry] = &[
    // --- 海洋 / 河流 / 湖泊常规鱼 ---
    FishEntry { id: "128", name_zh: "河豚", name_en: "Pufferfish", seasons: SUMMER, weather: WeatherReq::Sunny, time_start: 1200, time_end: 1600, locations_zh: "海洋 · 姜岛海洋", locations_en: "Ocean · Ginger Island ocean", difficulty: 80, bundle_zh: Some("特色鱼类收集包"), is_legendary: false },
    FishEntry { id: "129", name_zh: "鳀鱼", name_en: "Anchovy", seasons: SPRING_FALL, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "海洋", locations_en: "Ocean", difficulty: 30, bundle_zh: None, is_legendary: false },
    FishEntry { id: "130", name_zh: "金枪鱼", name_en: "Tuna", seasons: SUMMER_WINTER, weather: WeatherReq::Any, time_start: 600, time_end: 1900, locations_zh: "海洋 · 姜岛海洋", locations_en: "Ocean · Ginger Island ocean", difficulty: 70, bundle_zh: Some("海洋鱼类收集包"), is_legendary: false },
    FishEntry { id: "131", name_zh: "沙丁鱼", name_en: "Sardine", seasons: SPRING_FALL_WINTER, weather: WeatherReq::Any, time_start: 600, time_end: 1900, locations_zh: "海洋", locations_en: "Ocean", difficulty: 30, bundle_zh: Some("海洋鱼类收集包"), is_legendary: false },
    FishEntry { id: "132", name_zh: "鲷鱼", name_en: "Bream", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 1800, time_end: 2600, locations_zh: "河流（小镇/煤矿森林）", locations_en: "River (Town/Cindersap Forest)", difficulty: 35, bundle_zh: Some("夜间垂钓收集包"), is_legendary: false },
    FishEntry { id: "136", name_zh: "大嘴鲈鱼", name_en: "Largemouth Bass", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 1900, locations_zh: "深山湖泊", locations_en: "Mountain lake", difficulty: 50, bundle_zh: Some("湖鱼收集包"), is_legendary: false },
    FishEntry { id: "137", name_zh: "小嘴鲈鱼", name_en: "Smallmouth Bass", seasons: SPRING_FALL, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "小镇河流 · 煤矿森林池塘", locations_en: "Town river · Cindersap Forest pond", difficulty: 28, bundle_zh: None, is_legendary: false },
    FishEntry { id: "138", name_zh: "虹鳟鱼", name_en: "Rainbow Trout", seasons: SUMMER, weather: WeatherReq::Sunny, time_start: 600, time_end: 1900, locations_zh: "河流 · 深山湖泊", locations_en: "River · Mountain lake", difficulty: 45, bundle_zh: None, is_legendary: false },
    FishEntry { id: "139", name_zh: "鲑鱼", name_en: "Salmon", seasons: FALL, weather: WeatherReq::Any, time_start: 600, time_end: 1900, locations_zh: "河流（小镇/煤矿森林）", locations_en: "River (Town/Cindersap Forest)", difficulty: 50, bundle_zh: None, is_legendary: false },
    FishEntry { id: "140", name_zh: "大眼鱼", name_en: "Walleye", seasons: FALL_WINTER, weather: WeatherReq::Rainy, time_start: 1200, time_end: 2600, locations_zh: "河流 · 深山湖泊 · 森林池塘（冬需雨水图腾）", locations_en: "River · Mountain lake · Forest pond (Rain Totem required in winter)", difficulty: 45, bundle_zh: Some("夜间垂钓收集包"), is_legendary: false },
    FishEntry { id: "141", name_zh: "河鲈", name_en: "Perch", seasons: WINTER, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "河流 · 深山湖泊 · 森林池塘", locations_en: "River · Mountain lake · Forest pond", difficulty: 35, bundle_zh: None, is_legendary: false },
    FishEntry { id: "142", name_zh: "鲤鱼", name_en: "Carp", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "深山湖泊 · 秘密森林 · 下水道", locations_en: "Mountain lake · Secret Woods · Sewers", difficulty: 15, bundle_zh: Some("湖鱼收集包"), is_legendary: false },
    FishEntry { id: "143", name_zh: "鲶鱼", name_en: "Catfish", seasons: SPRING_FALL, weather: WeatherReq::Rainy, time_start: 600, time_end: 2400, locations_zh: "河流 · 秘密森林（夏雨也可）· 女巫沼泽", locations_en: "River · Secret Woods (also in summer when raining) · Witch’s Swamp", difficulty: 75, bundle_zh: Some("河鱼收集包"), is_legendary: false },
    FishEntry { id: "144", name_zh: "狗鱼", name_en: "Pike", seasons: SUMMER_WINTER, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "河流 · 森林池塘", locations_en: "River · Forest pond", difficulty: 60, bundle_zh: None, is_legendary: false },
    FishEntry { id: "145", name_zh: "太阳鱼", name_en: "Sunfish", seasons: SPRING_SUMMER, weather: WeatherReq::Sunny, time_start: 600, time_end: 1900, locations_zh: "河流（小镇/煤矿森林）", locations_en: "River (Town/Cindersap Forest)", difficulty: 30, bundle_zh: Some("河鱼收集包"), is_legendary: false },
    FishEntry { id: "146", name_zh: "红鲻鱼", name_en: "Red Mullet", seasons: SUMMER_WINTER, weather: WeatherReq::Any, time_start: 600, time_end: 1900, locations_zh: "海洋", locations_en: "Ocean", difficulty: 55, bundle_zh: None, is_legendary: false },
    FishEntry { id: "147", name_zh: "鲱鱼", name_en: "Herring", seasons: SPRING_WINTER, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "海洋", locations_en: "Ocean", difficulty: 25, bundle_zh: None, is_legendary: false },
    FishEntry { id: "148", name_zh: "鳗鱼", name_en: "Eel", seasons: SPRING_FALL, weather: WeatherReq::Rainy, time_start: 1600, time_end: 2600, locations_zh: "海洋", locations_en: "Ocean", difficulty: 70, bundle_zh: Some("夜间垂钓收集包"), is_legendary: false },
    FishEntry { id: "149", name_zh: "章鱼", name_en: "Octopus", seasons: SUMMER, weather: WeatherReq::Any, time_start: 600, time_end: 1300, locations_zh: "海洋 · 夜市潜艇", locations_en: "Ocean · Night Market submarine", difficulty: 95, bundle_zh: None, is_legendary: false },
    FishEntry { id: "150", name_zh: "红鲷鱼", name_en: "Red Snapper", seasons: SUMMER_FALL, weather: WeatherReq::Rainy, time_start: 600, time_end: 1900, locations_zh: "海洋", locations_en: "Ocean", difficulty: 40, bundle_zh: Some("海洋鱼类收集包"), is_legendary: false },
    FishEntry { id: "151", name_zh: "鱿鱼", name_en: "Squid", seasons: WINTER, weather: WeatherReq::Any, time_start: 1800, time_end: 2600, locations_zh: "海洋", locations_en: "Ocean", difficulty: 75, bundle_zh: None, is_legendary: false },
    FishEntry { id: "154", name_zh: "海参", name_en: "Sea Cucumber", seasons: FALL_WINTER, weather: WeatherReq::Any, time_start: 600, time_end: 1900, locations_zh: "海洋 · 夜市潜艇", locations_en: "Ocean · Night Market submarine", difficulty: 40, bundle_zh: None, is_legendary: false },
    FishEntry { id: "155", name_zh: "大海参", name_en: "Super Cucumber", seasons: SUMMER_FALL, weather: WeatherReq::Any, time_start: 1800, time_end: 2600, locations_zh: "海洋 · 姜岛海洋 · 夜市潜艇", locations_en: "Ocean · Ginger Island ocean · Night Market submarine", difficulty: 80, bundle_zh: None, is_legendary: false },
    FishEntry { id: "267", name_zh: "比目鱼", name_en: "Flounder", seasons: SPRING_SUMMER, weather: WeatherReq::Any, time_start: 600, time_end: 2000, locations_zh: "海洋 · 姜岛海洋", locations_en: "Ocean · Ginger Island ocean", difficulty: 50, bundle_zh: None, is_legendary: false },
    FishEntry { id: "269", name_zh: "午夜鲤鱼", name_en: "Midnight Carp", seasons: FALL_WINTER, weather: WeatherReq::Any, time_start: 2200, time_end: 2600, locations_zh: "深山湖泊 · 森林池塘 · 姜岛河流", locations_en: "Mountain lake · Forest pond · Ginger Island river", difficulty: 55, bundle_zh: None, is_legendary: false },
    FishEntry { id: "698", name_zh: "鲟鱼", name_en: "Sturgeon", seasons: SUMMER_WINTER, weather: WeatherReq::Any, time_start: 600, time_end: 1900, locations_zh: "深山湖泊", locations_en: "Mountain lake", difficulty: 78, bundle_zh: Some("湖鱼收集包"), is_legendary: false },
    FishEntry { id: "699", name_zh: "虎纹鳟鱼", name_en: "Tiger Trout", seasons: FALL_WINTER, weather: WeatherReq::Any, time_start: 600, time_end: 1900, locations_zh: "河流（小镇/煤矿森林）", locations_en: "River (Town/Cindersap Forest)", difficulty: 60, bundle_zh: Some("河鱼收集包"), is_legendary: false },
    FishEntry { id: "700", name_zh: "大头鱼", name_en: "Bullhead", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "深山湖泊", locations_en: "Mountain lake", difficulty: 46, bundle_zh: Some("湖鱼收集包"), is_legendary: false },
    FishEntry { id: "701", name_zh: "罗非鱼", name_en: "Tilapia", seasons: SUMMER_FALL, weather: WeatherReq::Any, time_start: 600, time_end: 1400, locations_zh: "海洋 · 姜岛河流", locations_en: "Ocean · Ginger Island river", difficulty: 50, bundle_zh: Some("海洋鱼类收集包"), is_legendary: false },
    FishEntry { id: "702", name_zh: "鲢鱼", name_en: "Chub", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "煤矿森林河流 · 深山湖泊", locations_en: "Cindersap Forest river · Mountain lake", difficulty: 35, bundle_zh: Some("实地研究收集包"), is_legendary: false },
    FishEntry { id: "704", name_zh: "麻哈脂鲤", name_en: "Dorado", seasons: SUMMER, weather: WeatherReq::Any, time_start: 600, time_end: 1900, locations_zh: "煤矿森林河流", locations_en: "Cindersap Forest river", difficulty: 78, bundle_zh: None, is_legendary: false },
    FishEntry { id: "705", name_zh: "青花鱼", name_en: "Albacore", seasons: FALL_WINTER, weather: WeatherReq::Any, time_start: 600, time_end: 1100, locations_zh: "海洋（06:00-11:00 / 18:00-02:00）", locations_en: "Ocean (06:00–11:00 / 18:00–02:00)", difficulty: 60, bundle_zh: None, is_legendary: false },
    FishEntry { id: "706", name_zh: "西鲱", name_en: "Shad", seasons: SPRING_SUMMER_FALL, weather: WeatherReq::Rainy, time_start: 900, time_end: 2600, locations_zh: "河流（小镇/煤矿森林）", locations_en: "River (Town/Cindersap Forest)", difficulty: 45, bundle_zh: Some("河鱼收集包"), is_legendary: false },
    FishEntry { id: "707", name_zh: "蛇齿单线鱼", name_en: "Lingcod", seasons: WINTER, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "河流 · 深山湖泊", locations_en: "River · Mountain lake", difficulty: 85, bundle_zh: None, is_legendary: false },
    FishEntry { id: "708", name_zh: "大比目鱼", name_en: "Halibut", seasons: SPRING_SUMMER_WINTER, weather: WeatherReq::Any, time_start: 600, time_end: 1100, locations_zh: "海洋（06:00-11:00 / 19:00-02:00）", locations_en: "Ocean (06:00–11:00 / 19:00–02:00)", difficulty: 50, bundle_zh: None, is_legendary: false },
    // --- 秘密森林 / 矿井 / 沙漠 / 沼泽 / 虫穴 ---
    FishEntry { id: "734", name_zh: "木跃鱼", name_en: "Woodskip", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "秘密森林池塘 · 森林农场", locations_en: "Secret Woods pond · Forest Farm", difficulty: 50, bundle_zh: Some("特色鱼类收集包"), is_legendary: false },
    FishEntry { id: "156", name_zh: "鬼鱼", name_en: "Ghostfish", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "矿井 20/60 层", locations_en: "Mines, floors 20/60", difficulty: 50, bundle_zh: Some("特色鱼类收集包"), is_legendary: false },
    FishEntry { id: "158", name_zh: "石鱼", name_en: "Stonefish", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "矿井 20 层（需钓鱼3级）", locations_en: "Mines, floor 20 (Fishing 3 required)", difficulty: 65, bundle_zh: None, is_legendary: false },
    FishEntry { id: "161", name_zh: "冰柱鱼", name_en: "Ice Pip", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "矿井 60 层（需钓鱼5级）", locations_en: "Mines, floor 60 (Fishing 5 required)", difficulty: 85, bundle_zh: None, is_legendary: false },
    FishEntry { id: "162", name_zh: "岩浆鳗鱼", name_en: "Lava Eel", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "矿井 100 层 · 姜岛火山口（需钓鱼7级）", locations_en: "Mines, floor 100 · Ginger Island volcano (Fishing 7 required)", difficulty: 90, bundle_zh: None, is_legendary: false },
    FishEntry { id: "164", name_zh: "沙鱼", name_en: "Sandfish", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2000, locations_zh: "卡利科沙漠池塘", locations_en: "Calico Desert pond", difficulty: 65, bundle_zh: Some("特色鱼类收集包"), is_legendary: false },
    FishEntry { id: "165", name_zh: "蝎鲤鱼", name_en: "Scorpion Carp", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2000, locations_zh: "卡利科沙漠池塘（需钓鱼4级）", locations_en: "Calico Desert pond (Fishing 4 required)", difficulty: 90, bundle_zh: None, is_legendary: false },
    FishEntry { id: "795", name_zh: "虚空鲑鱼", name_en: "Void Salmon", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "女巫沼泽", locations_en: "Witch’s Swamp", difficulty: 80, bundle_zh: Some("遗失的收集包"), is_legendary: false },
    FishEntry { id: "796", name_zh: "史莱姆鱼", name_en: "Slimejack", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "突变虫穴", locations_en: "Mutant Bug Lair", difficulty: 55, bundle_zh: None, is_legendary: false },
    // --- 夜市潜艇 (冬 15-17) ---
    FishEntry { id: "798", name_zh: "午夜鱿鱼", name_en: "Midnight Squid", seasons: WINTER, weather: WeatherReq::Any, time_start: 1700, time_end: 2600, locations_zh: "夜市潜艇（冬季 15-17 日）", locations_en: "Night Market submarine (Winter 15–17)", difficulty: 55, bundle_zh: None, is_legendary: false },
    FishEntry { id: "799", name_zh: "幽灵鱼", name_en: "Spook Fish", seasons: WINTER, weather: WeatherReq::Any, time_start: 1700, time_end: 2600, locations_zh: "夜市潜艇（冬季 15-17 日）", locations_en: "Night Market submarine (Winter 15–17)", difficulty: 60, bundle_zh: None, is_legendary: false },
    FishEntry { id: "800", name_zh: "水滴鱼", name_en: "Blobfish", seasons: WINTER, weather: WeatherReq::Any, time_start: 1700, time_end: 2600, locations_zh: "夜市潜艇（冬季 15-17 日）", locations_en: "Night Market submarine (Winter 15–17)", difficulty: 75, bundle_zh: None, is_legendary: false },
    // --- 姜岛专属 ---
    FishEntry { id: "836", name_zh: "黄貂鱼", name_en: "Stingray", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "姜岛海盗湾", locations_en: "Ginger Island Pirate Cove", difficulty: 80, bundle_zh: None, is_legendary: false },
    FishEntry { id: "837", name_zh: "狮子鱼", name_en: "Lionfish", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "姜岛海洋（南/西）", locations_en: "Ginger Island ocean (south/west)", difficulty: 50, bundle_zh: None, is_legendary: false },
    FishEntry { id: "838", name_zh: "蓝铁饼鱼", name_en: "Blue Discus", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "姜岛河流与池塘", locations_en: "Ginger Island river and pond", difficulty: 60, bundle_zh: None, is_legendary: false },
    // --- 1.6 新增 ---
    FishEntry { id: "Goby", name_zh: "虾虎鱼", name_en: "Goby", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "煤矿森林瀑布底部（1.6新增）", locations_en: "Base of the Cindersap Forest waterfall (added in 1.6)", difficulty: 55, bundle_zh: None, is_legendary: false },
    FishEntry { id: "CaveJelly", name_zh: "洞穴果冻", name_en: "Cave Jelly", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "矿井 20/60/100 层（1.6熏鱼机材料）", locations_en: "Mines, floors 20/60/100 (Fish Smoker ingredient)", difficulty: 25, bundle_zh: None, is_legendary: false },
    FishEntry { id: "RiverJelly", name_zh: "河水冻", name_en: "River Jelly", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "河流 · 姜岛河流（1.6熏鱼机材料）", locations_en: "River · Ginger Island river (Fish Smoker ingredient)", difficulty: 25, bundle_zh: None, is_legendary: false },
    FishEntry { id: "SeaJelly", name_zh: "海水冻", name_en: "Sea Jelly", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "海洋 · 姜岛海洋（1.6熏鱼机材料）", locations_en: "Ocean · Ginger Island ocean (Fish Smoker ingredient)", difficulty: 25, bundle_zh: None, is_legendary: false },
    // --- 五大经典鱼王 ---
    FishEntry { id: "163", name_zh: "传说之鱼", name_en: "Legend", seasons: SPRING, weather: WeatherReq::Rainy, time_start: 600, time_end: 2600, locations_zh: "深山湖泊原木旁（需钓鱼10级）", locations_en: "Mountain lake near the log (Fishing 10 required)", difficulty: 110, bundle_zh: None, is_legendary: true },
    FishEntry { id: "159", name_zh: "绯红鱼", name_en: "Crimsonfish", seasons: SUMMER, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "海滩东侧码头（需钓鱼5级）", locations_en: "East beach pier (Fishing 5 required)", difficulty: 95, bundle_zh: None, is_legendary: true },
    FishEntry { id: "160", name_zh: "鮟鱇鱼", name_en: "Angler", seasons: FALL, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "Joja超市北侧木桥（需钓鱼3级）", locations_en: "Wooden bridge north of JojaMart (Fishing 3 required)", difficulty: 85, bundle_zh: None, is_legendary: true },
    FishEntry { id: "775", name_zh: "冰川鱼", name_en: "Glacierfish", seasons: WINTER, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "煤矿森林箭头岛南端（需钓鱼6级）", locations_en: "South tip of Arrowhead Island in Cindersap Forest (Fishing 6 required)", difficulty: 100, bundle_zh: None, is_legendary: true },
    FishEntry { id: "682", name_zh: "变种鲤鱼", name_en: "Mutant Carp", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "下水道", locations_en: "Sewers", difficulty: 80, bundle_zh: None, is_legendary: true },
    // --- 齐先生「大家族」五条二代鱼王 ---
    FishEntry { id: "900", name_zh: "传说之鱼二代", name_en: "Legend II", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "深山湖泊原木旁（齐先生大家族任务）", locations_en: "Mountain lake near the log (Mr. Qi’s Extended Family quest)", difficulty: 110, bundle_zh: None, is_legendary: true },
    FishEntry { id: "898", name_zh: "绯红鱼之子", name_en: "Son of Crimsonfish", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "海滩东侧码头（齐先生大家族任务）", locations_en: "East beach pier (Mr. Qi’s Extended Family quest)", difficulty: 95, bundle_zh: None, is_legendary: true },
    FishEntry { id: "899", name_zh: "雌鮟鱇鱼", name_en: "Ms. Angler", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "Joja超市北侧木桥（齐先生大家族任务）", locations_en: "Wooden bridge north of JojaMart (Mr. Qi’s Extended Family quest)", difficulty: 85, bundle_zh: None, is_legendary: true },
    FishEntry { id: "902", name_zh: "小冰川鱼", name_en: "Glacierfish Jr.", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "煤矿森林箭头岛南端（齐先生大家族任务）", locations_en: "South tip of Arrowhead Island in Cindersap Forest (Mr. Qi’s Extended Family quest)", difficulty: 100, bundle_zh: None, is_legendary: true },
    FishEntry { id: "901", name_zh: "放射性鲤鱼", name_en: "Radioactive Carp", seasons: ALL_SEASONS, weather: WeatherReq::Any, time_start: 600, time_end: 2600, locations_zh: "下水道（齐先生大家族任务）", locations_en: "Sewers (Mr. Qi’s Extended Family quest)", difficulty: 80, bundle_zh: None, is_legendary: true },
];

#[derive(Debug, Clone)]
pub struct FishFilterQuery {
    pub season: GameSeason,
    pub weather: WeatherReq,
    pub time_of_day: u32,
    pub location_keyword: String,
    pub only_uncaught: bool,
    pub only_bundle_needed: bool,
}

impl Default for FishFilterQuery {
    fn default() -> Self {
        Self {
            season: GameSeason::Spring,
            weather: WeatherReq::Any,
            time_of_day: 900,
            location_keyword: String::new(),
            only_uncaught: false,
            only_bundle_needed: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct FishRightNowRow {
    pub fish: &'static FishEntry,
    pub is_caught: bool,
    pub needed_for_bundle: bool,
    pub closing_soon: bool,
}

pub fn is_fish_caught(fish: &FishEntry, caught_ids: &[String]) -> bool {
    caught_ids.iter().any(|raw| {
        let trimmed = raw.trim();
        let stripped = trimmed.strip_prefix("(O)").unwrap_or(trimmed);
        stripped.eq_ignore_ascii_case(fish.id)
            || stripped.eq_ignore_ascii_case(fish.name_en)
            || trimmed == fish.name_zh
    })
}

fn is_fish_needed_for_bundle(fish: &FishEntry, missing_bundle_names: &[String]) -> bool {
    if missing_bundle_names.is_empty() {
        return fish.bundle_zh.is_some();
    }
    let en_low = fish.name_en.to_ascii_lowercase();
    missing_bundle_names.iter().any(|entry| {
        let low = entry.trim().to_ascii_lowercase();
        let stripped = low.strip_prefix("(o)").unwrap_or(&low);
        stripped == fish.id.to_ascii_lowercase()
            || low.contains(&en_low)
            || entry.contains(fish.name_zh)
            || fish
                .bundle_zh
                .map(|b| entry.contains(b))
                .unwrap_or(false)
    })
}

fn fish_in_time_window(fish: &FishEntry, time_of_day: u32) -> bool {
    if time_of_day < fish.time_start {
        return false;
    }
    if fish.time_end >= 2600 {
        time_of_day <= 2600
    } else {
        time_of_day < fish.time_end
    }
}

/// 查询当前时刻（季节 + 天气 + 时间 + 地点关键词）可钓的鱼类，并按「献祭急需 → 未钓图鉴 → 即将收口 → 名称」排序。
pub fn query_fish_right_now(
    query: &FishFilterQuery,
    caught_ids: &[String],
    missing_bundle_names: &[String],
) -> Vec<FishRightNowRow> {
    let kw = query.location_keyword.trim().to_ascii_lowercase();
    let mut rows = Vec::new();

    for fish in FISH_DB {
        if !fish.seasons.contains(&query.season) {
            continue;
        }
        if !fish.weather.matches(query.weather) {
            continue;
        }
        if !fish_in_time_window(fish, query.time_of_day) {
            continue;
        }
        if !kw.is_empty() {
            // Search the same bilingual location descriptions used by the results.
            let loc_match = fish.locations_zh.to_ascii_lowercase().contains(&kw)
                || fish.locations_en.to_ascii_lowercase().contains(&kw);
            let name_match = fish.name_zh.to_ascii_lowercase().contains(&kw)
                || fish.name_en.to_ascii_lowercase().contains(&kw);
            if !loc_match && !name_match {
                continue;
            }
        }

        let is_caught = is_fish_caught(fish, caught_ids);
        let needed_for_bundle = is_fish_needed_for_bundle(fish, missing_bundle_names);
        if query.only_uncaught && is_caught {
            continue;
        }
        if query.only_bundle_needed && !needed_for_bundle {
            continue;
        }

        let closing_soon = fish.time_end.saturating_sub(query.time_of_day) <= 200;

        rows.push(FishRightNowRow {
            fish,
            is_caught,
            needed_for_bundle,
            closing_soon,
        });
    }

    rows.sort_by(|a, b| {
        b.needed_for_bundle
            .cmp(&a.needed_for_bundle)
            .then_with(|| a.is_caught.cmp(&b.is_caught))
            .then_with(|| b.closing_soon.cmp(&a.closing_soon))
            .then_with(|| a.fish.name_zh.cmp(b.fish.name_zh))
    });
    rows
}

// ============================================================================
// 2. 作物种植倒计时 ("今天种还来得及收几茬")
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlantUrgency {
    TooLate,
    LastDayToday,
    UrgentSoon(u32),
    Safe,
}

impl PlantUrgency {
    pub fn sort_rank(self) -> u8 {
        match self {
            PlantUrgency::LastDayToday => 0,
            PlantUrgency::UrgentSoon(_) => 1,
            PlantUrgency::Safe => 2,
            PlantUrgency::TooLate => 3,
        }
    }

    pub fn badge_zh(self) -> String {
        match self {
            PlantUrgency::TooLate => "来不及了".to_string(),
            PlantUrgency::LastDayToday => "今天最后一天！".to_string(),
            PlantUrgency::UrgentSoon(d) => format!("仅剩 {d} 天可种"),
            PlantUrgency::Safe => "充裕可种".to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct CropCountdownQuery {
    pub season: GameSeason,
    pub day_of_month: u32,
    pub speed_gro_pct: u32,
    pub agriculturist: bool,
    pub hide_too_late: bool,
}

impl Default for CropCountdownQuery {
    fn default() -> Self {
        Self {
            season: GameSeason::Spring,
            day_of_month: 1,
            speed_gro_pct: 0,
            agriculturist: false,
            hide_too_late: false,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CropCountdownRow {
    pub name_zh: &'static str,
    pub name_en: &'static str,
    pub seed_cost: i64,
    pub sell_price: i64,
    pub base_grow_days: u32,
    pub effective_grow_days: u32,
    pub regrow_days: Option<u32>,
    pub multi_season_days_left: u32,
    pub harvests_possible: u32,
    pub last_plant_day: u32,
    pub days_until_last_plant: i32,
    pub est_total_profit: i64,
    pub status: PlantUrgency,
}

struct CountdownCropSpec {
    name_zh: &'static str,
    name_en: &'static str,
    seasons: &'static [GameSeason],
    seed_cost: i64,
    sell_price: i64,
    grow_days: u32,
    regrow_days: Option<u32>,
    yield_per_harvest: f64,
}

/// 与 `src/checkup.rs` 作物数据对齐，并补全多季作物（玉米/小麦/向日葵/咖啡豆/上古水果）及 1.6 作物（胡萝卜/夏南瓜/西兰花/霜瓜）。
const COUNTDOWN_CROPS: &[CountdownCropSpec] = &[
    // --- 春季 ---
    CountdownCropSpec { name_zh: "胡萝卜", name_en: "Carrot", seasons: SPRING, seed_cost: 0, sell_price: 35, grow_days: 3, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "防风草", name_en: "Parsnip", seasons: SPRING, seed_cost: 20, sell_price: 35, grow_days: 4, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "大蒜", name_en: "Garlic", seasons: SPRING, seed_cost: 40, sell_price: 60, grow_days: 4, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "土豆", name_en: "Potato", seasons: SPRING, seed_cost: 50, sell_price: 80, grow_days: 6, regrow_days: None, yield_per_harvest: 1.25 },
    CountdownCropSpec { name_zh: "甘蓝菜", name_en: "Kale", seasons: SPRING, seed_cost: 70, sell_price: 110, grow_days: 6, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "郁金香", name_en: "Tulip", seasons: SPRING, seed_cost: 20, sell_price: 30, grow_days: 6, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "蓝爵", name_en: "Blue Jazz", seasons: SPRING, seed_cost: 30, sell_price: 50, grow_days: 7, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "草莓", name_en: "Strawberry", seasons: SPRING, seed_cost: 100, sell_price: 120, grow_days: 8, regrow_days: Some(4), yield_per_harvest: 1.02 },
    CountdownCropSpec { name_zh: "青豆", name_en: "Green Bean", seasons: SPRING, seed_cost: 60, sell_price: 40, grow_days: 10, regrow_days: Some(3), yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "花椰菜", name_en: "Cauliflower", seasons: SPRING, seed_cost: 80, sell_price: 175, grow_days: 12, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "大黄", name_en: "Rhubarb", seasons: SPRING, seed_cost: 100, sell_price: 220, grow_days: 13, regrow_days: None, yield_per_harvest: 1.0 },
    // --- 春夏跨季 ---
    CountdownCropSpec { name_zh: "咖啡豆", name_en: "Coffee Bean", seasons: SPRING_SUMMER, seed_cost: 2500, sell_price: 15, grow_days: 10, regrow_days: Some(2), yield_per_harvest: 4.0 },
    // --- 夏季 ---
    CountdownCropSpec { name_zh: "辣椒", name_en: "Hot Pepper", seasons: SUMMER, seed_cost: 40, sell_price: 40, grow_days: 5, regrow_days: Some(3), yield_per_harvest: 1.03 },
    CountdownCropSpec { name_zh: "夏南瓜", name_en: "Summer Squash", seasons: SUMMER, seed_cost: 0, sell_price: 45, grow_days: 6, regrow_days: Some(3), yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "萝卜", name_en: "Radish", seasons: SUMMER, seed_cost: 40, sell_price: 90, grow_days: 6, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "虞美人花", name_en: "Poppy", seasons: SUMMER, seed_cost: 100, sell_price: 140, grow_days: 7, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "夏季亮片", name_en: "Summer Spangle", seasons: SUMMER, seed_cost: 50, sell_price: 90, grow_days: 8, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "红叶卷心菜", name_en: "Red Cabbage", seasons: SUMMER, seed_cost: 100, sell_price: 260, grow_days: 9, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "西红柿", name_en: "Tomato", seasons: SUMMER, seed_cost: 50, sell_price: 60, grow_days: 11, regrow_days: Some(4), yield_per_harvest: 1.05 },
    CountdownCropSpec { name_zh: "啤酒花", name_en: "Hops", seasons: SUMMER, seed_cost: 60, sell_price: 25, grow_days: 11, regrow_days: Some(1), yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "甜瓜", name_en: "Melon", seasons: SUMMER, seed_cost: 80, sell_price: 250, grow_days: 12, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "蓝莓", name_en: "Blueberry", seasons: SUMMER, seed_cost: 80, sell_price: 50, grow_days: 13, regrow_days: Some(4), yield_per_harvest: 3.02 },
    CountdownCropSpec { name_zh: "杨桃", name_en: "Starfruit", seasons: SUMMER, seed_cost: 400, sell_price: 750, grow_days: 13, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "菠萝", name_en: "Pineapple", seasons: SUMMER, seed_cost: 0, sell_price: 300, grow_days: 14, regrow_days: Some(7), yield_per_harvest: 1.0 },
    // --- 夏秋跨季 ---
    CountdownCropSpec { name_zh: "小麦", name_en: "Wheat", seasons: SUMMER_FALL, seed_cost: 10, sell_price: 25, grow_days: 4, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "向日葵", name_en: "Sunflower", seasons: SUMMER_FALL, seed_cost: 200, sell_price: 80, grow_days: 8, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "玉米", name_en: "Corn", seasons: SUMMER_FALL, seed_cost: 150, sell_price: 50, grow_days: 14, regrow_days: Some(4), yield_per_harvest: 1.0 },
    // --- 春夏秋跨三季 ---
    CountdownCropSpec { name_zh: "上古水果", name_en: "Ancient Fruit", seasons: SPRING_SUMMER_FALL, seed_cost: 0, sell_price: 550, grow_days: 28, regrow_days: Some(7), yield_per_harvest: 1.0 },
    // --- 秋季 ---
    CountdownCropSpec { name_zh: "小白菜", name_en: "Bok Choy", seasons: FALL, seed_cost: 50, sell_price: 80, grow_days: 4, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "茄子", name_en: "Eggplant", seasons: FALL, seed_cost: 20, sell_price: 60, grow_days: 5, regrow_days: Some(5), yield_per_harvest: 1.002 },
    CountdownCropSpec { name_zh: "苋菜", name_en: "Amaranth", seasons: FALL, seed_cost: 70, sell_price: 150, grow_days: 7, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "蔓越莓", name_en: "Cranberries", seasons: FALL, seed_cost: 240, sell_price: 75, grow_days: 7, regrow_days: Some(5), yield_per_harvest: 2.02 },
    CountdownCropSpec { name_zh: "洋蓟", name_en: "Artichoke", seasons: FALL, seed_cost: 30, sell_price: 160, grow_days: 8, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "西兰花", name_en: "Broccoli", seasons: FALL, seed_cost: 0, sell_price: 70, grow_days: 8, regrow_days: Some(4), yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "山药", name_en: "Yam", seasons: FALL, seed_cost: 60, sell_price: 160, grow_days: 10, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "葡萄", name_en: "Grape", seasons: FALL, seed_cost: 60, sell_price: 80, grow_days: 10, regrow_days: Some(3), yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "玫瑰仙子", name_en: "Fairy Rose", seasons: FALL, seed_cost: 200, sell_price: 290, grow_days: 12, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "南瓜", name_en: "Pumpkin", seasons: FALL, seed_cost: 100, sell_price: 320, grow_days: 13, regrow_days: None, yield_per_harvest: 1.0 },
    CountdownCropSpec { name_zh: "甜宝石莓", name_en: "Sweet Gem Berry", seasons: FALL, seed_cost: 1000, sell_price: 3000, grow_days: 24, regrow_days: None, yield_per_harvest: 1.0 },
    // --- 冬季 (1.6 新增霜瓜) ---
    CountdownCropSpec { name_zh: "霜瓜", name_en: "Powdermelon", seasons: WINTER, seed_cost: 0, sell_price: 60, grow_days: 7, regrow_days: None, yield_per_harvest: 1.0 },
];

/// 计算从 `start` 季节开始的连续可生长后续整季数（不含当前季，最多 2 季，如春季种上古水果可连长夏+秋两季）。
fn contiguous_following_seasons(seasons: &[GameSeason], start: GameSeason) -> u32 {
    let mut extra = 0u32;
    let mut cur = start.next();
    for _ in 0..3 {
        if seasons.contains(&cur) && cur != start {
            extra += 1;
            cur = cur.next();
        } else {
            break;
        }
    }
    extra
}

/// 计算指定季节和日期下所有应季作物的剩余可收茬数、最晚播种日与紧迫度。
pub fn compute_crop_countdowns(query: &CropCountdownQuery) -> Vec<CropCountdownRow> {
    let day = query.day_of_month.clamp(1, 28);
    let total_speed_pct = (query.speed_gro_pct + if query.agriculturist { 10 } else { 0 }).min(80);
    let speed_mult = 1.0 - (total_speed_pct as f64 / 100.0);

    let mut rows = Vec::new();
    for spec in COUNTDOWN_CROPS {
        if !spec.seasons.contains(&query.season) {
            continue;
        }

        let effective_grow_days = ((spec.grow_days as f64) * speed_mult).floor().max(1.0) as u32;
        let extra_days = contiguous_following_seasons(spec.seasons, query.season) * 28;
        let total_window_days = 28 + extra_days;
        let multi_season_days_left = total_window_days.saturating_sub(day);

        let (harvests_possible, plantings) = if effective_grow_days > multi_season_days_left {
            (0u32, 0u32)
        } else if let Some(regrow) = spec.regrow_days {
            let rem = multi_season_days_left - effective_grow_days;
            (1 + rem / regrow.max(1), 1u32)
        } else {
            let n = multi_season_days_left / effective_grow_days;
            (n, n)
        };

        let est_total_profit = if harvests_possible == 0 {
            0
        } else {
            let gross = ((harvests_possible as f64)
                * spec.yield_per_harvest
                * (spec.sell_price as f64))
                .round() as i64;
            gross - (plantings as i64) * spec.seed_cost
        };

        let max_plant_day_abs = total_window_days.saturating_sub(effective_grow_days);
        let last_plant_day = max_plant_day_abs.min(28);
        let days_until_last_plant = (max_plant_day_abs as i32) - (day as i32);

        let status = if harvests_possible == 0 {
            PlantUrgency::TooLate
        } else if days_until_last_plant == 0 {
            PlantUrgency::LastDayToday
        } else if days_until_last_plant > 0 && days_until_last_plant <= 3 {
            PlantUrgency::UrgentSoon(days_until_last_plant as u32)
        } else {
            PlantUrgency::Safe
        };

        if query.hide_too_late && status == PlantUrgency::TooLate {
            continue;
        }

        rows.push(CropCountdownRow {
            name_zh: spec.name_zh,
            name_en: spec.name_en,
            seed_cost: spec.seed_cost,
            sell_price: spec.sell_price,
            base_grow_days: spec.grow_days,
            effective_grow_days,
            regrow_days: spec.regrow_days,
            multi_season_days_left,
            harvests_possible,
            last_plant_day,
            days_until_last_plant,
            est_total_profit,
            status,
        });
    }

    rows.sort_by(|a, b| {
        a.status
            .sort_rank()
            .cmp(&b.status.sort_rank())
            .then_with(|| b.est_total_profit.cmp(&a.est_total_profit))
            .then_with(|| a.name_zh.cmp(b.name_zh))
    });
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fish_database_has_comprehensive_1_6_entries() {
        assert!(FISH_DB.len() >= 60, "expected 60+ fish, got {}", FISH_DB.len());
        assert!(FISH_DB.iter().any(|f| f.id == "Goby"));
        assert!(FISH_DB.iter().any(|f| f.id == "163" && f.is_legendary));
        assert!(FISH_DB.iter().any(|f| f.id == "836")); // Stingray (Ginger Island)
    }

    #[test]
    fn fish_location_examples_select_the_same_rows_in_english_and_chinese() {
        let ids_for = |keyword: &str| {
            let query = FishFilterQuery {
                location_keyword: keyword.to_string(),
                ..Default::default()
            };
            query_fish_right_now(&query, &[], &[])
                .into_iter()
                .map(|row| row.fish.id)
                .collect::<Vec<_>>()
        };
        for (zh, en) in [("海洋", " Ocean "), ("河流", "River"), ("矿井", "Mines"), ("姜岛", "GINGER ISLAND")] {
            let zh_ids = ids_for(zh);
            assert!(!zh_ids.is_empty(), "expected matches for {zh}");
            assert_eq!(ids_for(en), zh_ids, "{en} should use the same records as {zh}");
        }
        for fish in FISH_DB {
            assert!(!fish.locations_en.is_empty(), "missing English location for {}", fish.id);
            assert!(!fish.locations_en.chars().any(|ch| matches!(ch, '\u{3400}'..='\u{9fff}')));
        }
        assert_eq!(WeatherReq::Rainy.label_en(), "Rain or thunderstorms");
        assert_eq!(format_game_time_en(2600), "Next day 02:00");
    }

    #[test]
    fn fish_weather_and_time_window_filtering_works() {
        // Summer sunny at 14:00 -> Pufferfish (1200-1600, Sunny) is catchable & closing_soon (1600 - 1400 == 200)
        let q = FishFilterQuery {
            season: GameSeason::Summer,
            weather: WeatherReq::Sunny,
            time_of_day: 1400,
            location_keyword: String::new(),
            only_uncaught: false,
            only_bundle_needed: false,
        };
        let rows = query_fish_right_now(&q, &[], &[]);
        let puffer = rows.iter().find(|r| r.fish.id == "128").expect("Pufferfish should be available");
        assert!(puffer.closing_soon);
        assert!(puffer.needed_for_bundle);
        // Red Snapper (Rainy only) should NOT appear on sunny day
        assert!(rows.iter().all(|r| r.fish.id != "150"));
        // Octopus (600-1300) should NOT appear at 14:00
        assert!(rows.iter().all(|r| r.fish.id != "149"));

        // Spring rainy at 10:00 -> Legend & Catfish appear
        let q_rain = FishFilterQuery {
            season: GameSeason::Spring,
            weather: WeatherReq::Rainy,
            time_of_day: 1000,
            location_keyword: String::new(),
            only_uncaught: true,
            only_bundle_needed: false,
        };
        let rain_rows = query_fish_right_now(&q_rain, &["(O)143".to_string()], &[]);
        assert!(rain_rows.iter().any(|r| r.fish.id == "163")); // Legend
        assert!(rain_rows.iter().all(|r| r.fish.id != "143")); // Catfish filtered out because caught
        assert!(rain_rows.iter().all(|r| r.fish.id != "145")); // Sunfish is Sunny-only
    }

    #[test]
    fn crop_regrow_and_speed_gro_math() {
        // Spring day 1, no fertilizer: Strawberry (8d grow, 4d regrow) -> 27 days left -> 1 + (27-8)/4 = 5 harvests
        let q = CropCountdownQuery {
            season: GameSeason::Spring,
            day_of_month: 1,
            speed_gro_pct: 0,
            agriculturist: false,
            hide_too_late: false,
        };
        let rows = compute_crop_countdowns(&q);
        let sb = rows.iter().find(|r| r.name_en == "Strawberry").unwrap();
        assert_eq!(sb.effective_grow_days, 8);
        assert_eq!(sb.harvests_possible, 5);
        assert_eq!(sb.last_plant_day, 20);
        assert_eq!(sb.status, PlantUrgency::Safe);

        // Spring day 24: Parsnip (4d) -> 28 - 24 = 4 days left -> LastDayToday!
        let q24 = CropCountdownQuery {
            season: GameSeason::Spring,
            day_of_month: 24,
            speed_gro_pct: 0,
            agriculturist: false,
            hide_too_late: false,
        };
        let rows24 = compute_crop_countdowns(&q24);
        let parsnip = rows24.iter().find(|r| r.name_en == "Parsnip").unwrap();
        assert_eq!(parsnip.harvests_possible, 1);
        assert_eq!(parsnip.status, PlantUrgency::LastDayToday);
    }

    #[test]
    fn multi_season_corn_in_summer_and_day_28_edge_cases() {
        // Summer day 28: single-season Melon is TooLate, but Corn (Summer+Fall) still has 28 days in Fall!
        let q = CropCountdownQuery {
            season: GameSeason::Summer,
            day_of_month: 28,
            speed_gro_pct: 0,
            agriculturist: false,
            hide_too_late: false,
        };
        let rows = compute_crop_countdowns(&q);
        let melon = rows.iter().find(|r| r.name_en == "Melon").unwrap();
        assert_eq!(melon.harvests_possible, 0);
        assert_eq!(melon.status, PlantUrgency::TooLate);

        let corn = rows.iter().find(|r| r.name_en == "Corn").unwrap();
        assert_eq!(corn.multi_season_days_left, 28);
        // 14d grow + (28-14)/4 = 1 + 3 = 4 harvests in Fall
        assert_eq!(corn.harvests_possible, 4);
        assert_eq!(corn.status, PlantUrgency::Safe);

        // Winter Powdermelon on day 21 -> 7 days left -> LastDayToday
        let q_win = CropCountdownQuery {
            season: GameSeason::Winter,
            day_of_month: 21,
            speed_gro_pct: 0,
            agriculturist: false,
            hide_too_late: false,
        };
        let win_rows = compute_crop_countdowns(&q_win);
        let pm = win_rows.iter().find(|r| r.name_en == "Powdermelon").unwrap();
        assert_eq!(pm.harvests_possible, 1);
        assert_eq!(pm.status, PlantUrgency::LastDayToday);
    }
}
