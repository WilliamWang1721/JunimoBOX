//! 「献祭 / 完美度 购物清单」模式：
//! 将社区中心献祭与完美度目标（全出货、全鱼类图鉴、全烹饪、全打造、博物馆）合并去重，
//! 按季节或获取方式分组，自动高亮「错过本季再等一年」的限时目标，并持久化勾选进度。

use crate::checkup::CheckupReport;
use crate::right_now::{is_fish_caught, GameSeason, WeatherReq, FISH_DB};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

const CHECKED_FILE_NAME: &str = "shopping_list_checked.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum AcquireMethod {
    Fishing,
    Farming,
    Foraging,
    Shop,
    Livestock,
    Mining,
    Crafting,
}

impl AcquireMethod {
    pub const ALL: [AcquireMethod; 7] = [
        AcquireMethod::Fishing,
        AcquireMethod::Farming,
        AcquireMethod::Foraging,
        AcquireMethod::Shop,
        AcquireMethod::Livestock,
        AcquireMethod::Mining,
        AcquireMethod::Crafting,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            AcquireMethod::Fishing => "钓鱼",
            AcquireMethod::Farming => "耕种",
            AcquireMethod::Foraging => "采集",
            AcquireMethod::Shop => "商店购买",
            AcquireMethod::Livestock => "畜牧",
            AcquireMethod::Mining => "采矿/战斗",
            AcquireMethod::Crafting => "打造/加工",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShoppingGroupBy {
    Season,
    AcquireMethod,
}

impl ShoppingGroupBy {
    pub fn label_zh(self) -> &'static str {
        match self {
            ShoppingGroupBy::Season => "按季节分组",
            ShoppingGroupBy::AcquireMethod => "按获取方式分组",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShoppingItem {
    pub key: String,
    pub name_zh: String,
    pub name_en: String,
    pub seasons: Vec<GameSeason>,
    pub method: AcquireMethod,
    pub reasons: Vec<String>,
    pub hint_zh: String,
    pub miss_this_season_wait_year: bool,
    pub checked: bool,
}

#[derive(Debug, Clone)]
pub struct ShoppingListState {
    pub items: Vec<ShoppingItem>,
    pub checked_keys: HashSet<String>,
    pub group_by: ShoppingGroupBy,
    pub filter_season: Option<GameSeason>,
    pub only_miss_wait_year: bool,
    pub hide_checked: bool,
    pub search: String,
    pub loaded_from_disk: bool,
}

impl Default for ShoppingListState {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            checked_keys: HashSet::new(),
            group_by: ShoppingGroupBy::Season,
            filter_season: None,
            only_miss_wait_year: false,
            hide_checked: false,
            search: String::new(),
            loaded_from_disk: false,
        }
    }
}

/// 生成规范化去重键（忽略大小写与空白/标点差异）。
pub fn canonical_item_key(name_en: &str) -> String {
    name_en
        .trim()
        .to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// 判断物品是否「错过当前季节就要再等一年」：
/// 当前季节可获取 && 下一个季节不可获取 && 非全季节通用。
pub fn is_miss_this_season_wait_year(seasons: &[GameSeason], current_season: GameSeason) -> bool {
    if seasons.is_empty() || seasons.len() >= 4 {
        return false;
    }
    seasons.contains(&current_season) && !seasons.contains(&current_season.next())
}

struct StaticNeedSpec {
    name_zh: &'static str,
    name_en: &'static str,
    seasons: &'static [GameSeason],
    method: AcquireMethod,
    reason: &'static str,
    hint_zh: &'static str,
}

const ALL: &[GameSeason] = &[
    GameSeason::Spring,
    GameSeason::Summer,
    GameSeason::Fall,
    GameSeason::Winter,
];
const SPR: &[GameSeason] = &[GameSeason::Spring];
const SUM: &[GameSeason] = &[GameSeason::Summer];
const FAL: &[GameSeason] = &[GameSeason::Fall];
const WIN: &[GameSeason] = &[GameSeason::Winter];
const SPR_SUM: &[GameSeason] = &[GameSeason::Spring, GameSeason::Summer];
const SUM_FAL: &[GameSeason] = &[GameSeason::Summer, GameSeason::Fall];
const SPR_SUM_FAL: &[GameSeason] = &[GameSeason::Spring, GameSeason::Summer, GameSeason::Fall];

/// 社区中心献祭核心必留清单（鱼类由 `FISH_DB` 自动合并去重，此处涵盖耕种/采集/畜牧/加工/商店/采矿）。
const COMMUNITY_CENTER_ITEMS: &[StaticNeedSpec] = &[
    // 春季作物与采集
    StaticNeedSpec { name_zh: "防风草", name_en: "Parsnip", seasons: SPR, method: AcquireMethod::Farming, reason: "献祭 · 春季作物 / 品质作物(金星×5)", hint_zh: "皮埃尔杂货店购买种子（4天成熟）" },
    StaticNeedSpec { name_zh: "青豆", name_en: "Green Bean", seasons: SPR, method: AcquireMethod::Farming, reason: "献祭 · 春季作物收集包", hint_zh: "皮埃尔杂货店（架子作物，10天成熟）" },
    StaticNeedSpec { name_zh: "花椰菜", name_en: "Cauliflower", seasons: SPR, method: AcquireMethod::Farming, reason: "献祭 · 春季作物收集包", hint_zh: "皮埃尔杂货店（12天成熟，注意别错过春16）" },
    StaticNeedSpec { name_zh: "土豆", name_en: "Potato", seasons: SPR, method: AcquireMethod::Farming, reason: "献祭 · 春季作物收集包", hint_zh: "皮埃尔杂货店（6天成熟）" },
    StaticNeedSpec { name_zh: "野山葵", name_en: "Wild Horseradish", seasons: SPR, method: AcquireMethod::Foraging, reason: "献祭 · 春季觅食收集包", hint_zh: "春季全图地面采集" },
    StaticNeedSpec { name_zh: "黄水仙", name_en: "Daffodil", seasons: SPR, method: AcquireMethod::Foraging, reason: "献祭 · 春季觅食收集包", hint_zh: "春季全图地面采集或花舞节购买" },
    StaticNeedSpec { name_zh: "韭葱", name_en: "Leek", seasons: SPR, method: AcquireMethod::Foraging, reason: "献祭 · 春季觅食收集包", hint_zh: "春季巴士站/后山小路采集" },
    StaticNeedSpec { name_zh: "蒲公英", name_en: "Dandelion", seasons: SPR, method: AcquireMethod::Foraging, reason: "献祭 · 春季觅食收集包", hint_zh: "春季全图地面采集" },
    StaticNeedSpec { name_zh: "羊肚菌", name_en: "Morel", seasons: SPR, method: AcquireMethod::Foraging, reason: "献祭 · 异域觅食收集包", hint_zh: "秘密森林春季采集或蘑菇洞" },
    // 夏季作物与采集
    StaticNeedSpec { name_zh: "西红柿", name_en: "Tomato", seasons: SUM, method: AcquireMethod::Farming, reason: "献祭 · 夏季作物收集包", hint_zh: "皮埃尔杂货店（11天成熟，可反复收获）" },
    StaticNeedSpec { name_zh: "辣椒", name_en: "Hot Pepper", seasons: SUM, method: AcquireMethod::Farming, reason: "献祭 · 夏季作物收集包", hint_zh: "皮埃尔杂货店（5天成熟）" },
    StaticNeedSpec { name_zh: "蓝莓", name_en: "Blueberry", seasons: SUM, method: AcquireMethod::Farming, reason: "献祭 · 夏季作物收集包", hint_zh: "皮埃尔杂货店（13天成熟）" },
    StaticNeedSpec { name_zh: "甜瓜", name_en: "Melon", seasons: SUM, method: AcquireMethod::Farming, reason: "献祭 · 夏季作物 / 品质作物(金星×5)", hint_zh: "皮埃尔杂货店（12天成熟，注意夏16前种下）" },
    StaticNeedSpec { name_zh: "红叶卷心菜", name_en: "Red Cabbage", seasons: SUM, method: AcquireMethod::Farming, reason: "献祭 · 染料收集包", hint_zh: "第2年夏季皮埃尔开售，第1年可盯猪车/骷髅洞穴木乃伊" },
    StaticNeedSpec { name_zh: "虞美人花", name_en: "Poppy", seasons: SUM, method: AcquireMethod::Farming, reason: "献祭 · 大厨收集包", hint_zh: "皮埃尔杂货店（7天成熟）" },
    StaticNeedSpec { name_zh: "蕨菜", name_en: "Fiddlehead Fern", seasons: SUM, method: AcquireMethod::Foraging, reason: "献祭 · 大厨收集包", hint_zh: "夏季秘密森林采集 / 姜岛丛林 / 绿雨砍蕨树" },
    StaticNeedSpec { name_zh: "葡萄", name_en: "Grape", seasons: SUM_FAL, method: AcquireMethod::Foraging, reason: "献祭 · 夏季觅食收集包", hint_zh: "夏季野外采集，或秋季皮埃尔买种子种植" },
    StaticNeedSpec { name_zh: "玉米", name_en: "Corn", seasons: SUM_FAL, method: AcquireMethod::Farming, reason: "献祭 · 秋季作物 / 品质作物(金星×5)", hint_zh: "夏秋两季均可种（14天成熟，每4天再收）" },
    StaticNeedSpec { name_zh: "向日葵", name_en: "Sunflower", seasons: SUM_FAL, method: AcquireMethod::Farming, reason: "献祭 · 染料收集包", hint_zh: "夏秋两季均可种（8天成熟）" },
    // 秋季作物与采集
    StaticNeedSpec { name_zh: "茄子", name_en: "Eggplant", seasons: FAL, method: AcquireMethod::Farming, reason: "献祭 · 秋季作物收集包", hint_zh: "皮埃尔杂货店（5天成熟）" },
    StaticNeedSpec { name_zh: "南瓜", name_en: "Pumpkin", seasons: FAL, method: AcquireMethod::Farming, reason: "献祭 · 秋季作物 / 品质作物(金星×5)", hint_zh: "皮埃尔杂货店（13天成熟，秋15前种下）" },
    StaticNeedSpec { name_zh: "山药", name_en: "Yam", seasons: FAL, method: AcquireMethod::Farming, reason: "献祭 · 秋季作物收集包", hint_zh: "皮埃尔杂货店（10天成熟）" },
    StaticNeedSpec { name_zh: "小麦", name_en: "Wheat", seasons: SUM_FAL, method: AcquireMethod::Farming, reason: "献祭 · 饲料收集包(×10)", hint_zh: "夏秋两季均可种（4天成熟）" },
    StaticNeedSpec { name_zh: "苹果", name_en: "Apple", seasons: FAL, method: AcquireMethod::Farming, reason: "献祭 · 饲料收集包(×3) / 工匠收集包", hint_zh: "夏季中旬前种下苹果树苗（28天长成），或水果洞碰运气" },
    StaticNeedSpec { name_zh: "石榴", name_en: "Pomegranate", seasons: FAL, method: AcquireMethod::Farming, reason: "献祭 · 魔法师收集包 / 工匠收集包", hint_zh: "夏季中旬前种下石榴树苗（28天长成），或水果洞" },
    StaticNeedSpec { name_zh: "榛子", name_en: "Hazelnut", seasons: FAL, method: AcquireMethod::Foraging, reason: "献祭 · 秋季觅食收集包", hint_zh: "秋季野外采集（煤矿森林/后山）" },
    // 冬季采集
    StaticNeedSpec { name_zh: "冬根", name_en: "Winter Root", seasons: WIN, method: AcquireMethod::Foraging, reason: "献祭 · 冬季觅食收集包", hint_zh: "冬季锄蚯蚓斑点或矿井 41-79 层蓝史莱姆掉落" },
    StaticNeedSpec { name_zh: "水晶果", name_en: "Crystal Fruit", seasons: WIN, method: AcquireMethod::Foraging, reason: "献祭 · 冬季觅食收集包", hint_zh: "冬季地面采集或矿井 41-79 层尘埃精灵掉落" },
    StaticNeedSpec { name_zh: "雪山药", name_en: "Snow Yam", seasons: WIN, method: AcquireMethod::Foraging, reason: "献祭 · 冬季觅食收集包", hint_zh: "冬季在沙滩/农田外锄蚯蚓斑点" },
    StaticNeedSpec { name_zh: "番红花", name_en: "Crocus", seasons: WIN, method: AcquireMethod::Foraging, reason: "献祭 · 冬季觅食收集包", hint_zh: "冬季全图地面采集" },
    StaticNeedSpec { name_zh: "鹦鹉螺", name_en: "Nautilus Shell", seasons: WIN, method: AcquireMethod::Foraging, reason: "献祭 · 实地研究收集包", hint_zh: "冬季海滩拾取（或德米特里厄斯好感邮寄）" },
    // 畜牧 / 加工 / 采矿
    StaticNeedSpec { name_zh: "松露", name_en: "Truffle", seasons: SPR_SUM_FAL, method: AcquireMethod::Livestock, reason: "献祭 · 大厨收集包", hint_zh: "高级畜棚养猪在晴天户外拱出（冬季不产出！）" },
    StaticNeedSpec { name_zh: "兔子脚", name_en: "Rabbit's Foot", seasons: ALL, method: AcquireMethod::Livestock, reason: "献祭 · 魔法师收集包", hint_zh: "高级鸡舍养兔子产出，或骷髅洞穴飞蛇低概率掉落" },
    StaticNeedSpec { name_zh: "鸭毛", name_en: "Duck Feather", seasons: ALL, method: AcquireMethod::Livestock, reason: "献祭 · 染料收集包", hint_zh: "大鸡舍养鸭子产出，或猪车购买" },
    StaticNeedSpec { name_zh: "大壶羊奶", name_en: "Large Goat Milk", seasons: ALL, method: AcquireMethod::Livestock, reason: "献祭 · 动物收集包", hint_zh: "大畜棚养山羊提升好感产出" },
    StaticNeedSpec { name_zh: "电池组", name_en: "Battery Pack", seasons: SUM, method: AcquireMethod::Crafting, reason: "献祭 · 冒险家/解锁姜岛船", hint_zh: "夏季雷雨天多放避雷针，或太阳能板收集" },
    StaticNeedSpec { name_zh: "铱锭", name_en: "Iridium Bar", seasons: ALL, method: AcquireMethod::Mining, reason: "献祭 · 铁匠收集包", hint_zh: "骷髅洞穴采铱矿石熔炼，或爷爷完美雕像产出" },
];

/// 完美度（出货 / 烹饪 / 打造 / 博物馆）高优先级季节性与卡进度关键物品。
const PERFECTION_SHIPPING_COOKING_ITEMS: &[StaticNeedSpec] = &[
    StaticNeedSpec { name_zh: "草莓", name_en: "Strawberry", seasons: SPR, method: AcquireMethod::Shop, reason: "完美度 · 出货图鉴", hint_zh: "春13 复活节摊位限购种子（100G），错过等明年！" },
    StaticNeedSpec { name_zh: "大蒜", name_en: "Garlic", seasons: SPR, method: AcquireMethod::Farming, reason: "完美度 · 出货 / 烹饪食谱(蒜油/意面)", hint_zh: "第2年起春季皮埃尔杂货店购买种子" },
    StaticNeedSpec { name_zh: "蓝爵", name_en: "Blue Jazz", seasons: SPR, method: AcquireMethod::Farming, reason: "完美度 · 出货 / 烹饪食谱(幸运午餐)", hint_zh: "春季皮埃尔购买种子（7天成熟）" },
    StaticNeedSpec { name_zh: "大黄", name_en: "Rhubarb", seasons: SPR, method: AcquireMethod::Shop, reason: "完美度 · 出货 / 烹饪食谱(大黄派)", hint_zh: "沙漠绿洲桑迪商店购买种子（13天成熟）" },
    StaticNeedSpec { name_zh: "咖啡豆", name_en: "Coffee Bean", seasons: SPR_SUM, method: AcquireMethod::Farming, reason: "完美度 · 出货图鉴", hint_zh: "春夏可种，矿井尘埃精灵掉落或猪车购买" },
    StaticNeedSpec { name_zh: "红叶卷心菜", name_en: "Red Cabbage", seasons: SUM, method: AcquireMethod::Farming, reason: "完美度 · 出货 / 烹饪食谱(卷心菜沙拉)", hint_zh: "第2年夏季皮埃尔开售种子（9天成熟）" },
    StaticNeedSpec { name_zh: "杨桃", name_en: "Starfruit", seasons: SUM, method: AcquireMethod::Shop, reason: "完美度 · 出货图鉴 / 高价值酿酒", hint_zh: "沙漠绿洲桑迪商店 400G 购种子（13天成熟）" },
    StaticNeedSpec { name_zh: "萝卜", name_en: "Radish", seasons: SUM, method: AcquireMethod::Farming, reason: "完美度 · 出货 / 烹饪食谱(萝卜沙拉)", hint_zh: "夏季皮埃尔购买种子（6天成熟）" },
    StaticNeedSpec { name_zh: "蕨菜", name_en: "Fiddlehead Fern", seasons: SUM, method: AcquireMethod::Foraging, reason: "完美度 · 出货 / 烹饪食谱(蕨菜烩饭)", hint_zh: "夏季秘密森林采集，建议至少留 2 根" },
    StaticNeedSpec { name_zh: "洋蓟", name_en: "Artichoke", seasons: FAL, method: AcquireMethod::Farming, reason: "完美度 · 出货 / 烹饪食谱(洋蓟蘸酱)", hint_zh: "第2年起秋季皮埃尔购买种子（8天成熟）" },
    StaticNeedSpec { name_zh: "蔓越莓", name_en: "Cranberries", seasons: FAL, method: AcquireMethod::Farming, reason: "完美度 · 出货 / 烹饪食谱(蔓越莓糖果等)", hint_zh: "秋季皮埃尔购买种子（7天成熟）" },
    StaticNeedSpec { name_zh: "甜宝石莓", name_en: "Sweet Gem Berry", seasons: FAL, method: AcquireMethod::Shop, reason: "完美度 · 出货图鉴 / 秘密森林星之果实", hint_zh: "春夏猪车买稀有种子，秋1-4前种下（24天成熟）" },
    StaticNeedSpec { name_zh: "玫瑰仙子", name_en: "Fairy Rose", seasons: FAL, method: AcquireMethod::Farming, reason: "完美度 · 出货 / 仙尘打造材料", hint_zh: "秋季皮埃尔购买种子（12天成熟）" },
    StaticNeedSpec { name_zh: "霜瓜", name_en: "Powdermelon", seasons: WIN, method: AcquireMethod::Farming, reason: "完美度 · 1.6出货图鉴", hint_zh: "冬季挖蚯蚓/砸箱子获得种子（7天成熟）" },
    StaticNeedSpec { name_zh: "上古水果", name_en: "Ancient Fruit", seasons: SPR_SUM_FAL, method: AcquireMethod::Farming, reason: "完美度 · 出货图鉴", hint_zh: "博物馆捐献上古种子解锁配方，28天成熟" },
    StaticNeedSpec { name_zh: "菠萝", name_en: "Pineapple", seasons: SUM, method: AcquireMethod::Farming, reason: "完美度 · 出货 / 烹饪食谱(热带咖喱)", hint_zh: "姜岛商人兑换种子或火山宝箱掉落" },
    StaticNeedSpec { name_zh: "仙人掌果子", name_en: "Cactus Fruit", seasons: ALL, method: AcquireMethod::Foraging, reason: "完美度 · 出货图鉴", hint_zh: "卡利科沙漠地面采集或温室种植" },
];

const PERFECTION_CRAFTING_MUSEUM_ITEMS: &[StaticNeedSpec] = &[
    StaticNeedSpec { name_zh: "苔藓", name_en: "Moss", seasons: SPR_SUM_FAL, method: AcquireMethod::Foraging, reason: "完美度 · 1.6打造配方材料", hint_zh: "用镰刀收割长苔藓的树木，夏季绿雨日海量获取（冬季休眠）" },
    StaticNeedSpec { name_zh: "龙牙", name_en: "Dragon Tooth", seasons: ALL, method: AcquireMethod::Mining, reason: "完美度 · 姜岛图腾柱 / 打造配方", hint_zh: "姜岛火山地牢龙骨旁拾取或熔岩潜伏怪掉落" },
    StaticNeedSpec { name_zh: "放射性矿锭", name_en: "Radioactive Bar", seasons: ALL, method: AcquireMethod::Mining, reason: "完美度 · 出货 / 打造配方", hint_zh: "开启危险矿井或危险骷髅洞穴采集熔炼" },
    StaticNeedSpec { name_zh: "硬木", name_en: "Hardwood", seasons: ALL, method: AcquireMethod::Foraging, reason: "完美度 · 打造配方 / 农舍与姜岛修复", hint_zh: "秘密森林每日6根树桩或种植桃花心木" },
    StaticNeedSpec { name_zh: "电池组", name_en: "Battery Pack", seasons: SUM, method: AcquireMethod::Crafting, reason: "完美度 · 打造配方(铱洒水器/水晶复制机)", hint_zh: "夏季雷雨天避雷针收集，或制作太阳能板" },
    StaticNeedSpec { name_zh: "五彩碎片", name_en: "Prismatic Shard", seasons: ALL, method: AcquireMethod::Mining, reason: "完美度 · 博物馆捐献 / 银河剑", hint_zh: "骷髅洞穴深层铱矿节点、神秘石或火山第10层宝箱" },
    StaticNeedSpec { name_zh: "恐龙蛋", name_en: "Dinosaur Egg", seasons: ALL, method: AcquireMethod::Mining, reason: "完美度 · 博物馆捐献 / 蛋黄酱出货", hint_zh: "骷髅洞穴史前层霸王龙掉落、钓鱼宝箱或后山蚯蚓（先孵化再捐！）" },
];

fn merge_item(
    map: &mut BTreeMap<String, ShoppingItem>,
    name_zh: &str,
    name_en: &str,
    seasons: &[GameSeason],
    method: AcquireMethod,
    reason: String,
    hint_zh: &str,
    current_season: GameSeason,
    checked_keys: &HashSet<String>,
) {
    let key = canonical_item_key(name_en);
    if let Some(existing) = map.get_mut(&key) {
        if !existing.reasons.iter().any(|r| r == &reason) {
            existing.reasons.push(reason);
        }
        for &s in seasons {
            if !existing.seasons.contains(&s) {
                existing.seasons.push(s);
            }
        }
        existing.seasons.sort();
        existing.miss_this_season_wait_year =
            is_miss_this_season_wait_year(&existing.seasons, current_season);
        return;
    }

    let mut season_vec = seasons.to_vec();
    season_vec.sort();
    season_vec.dedup();
    let miss = is_miss_this_season_wait_year(&season_vec, current_season);
    let checked = checked_keys.contains(&key);

    map.insert(
        key.clone(),
        ShoppingItem {
            key,
            name_zh: name_zh.to_string(),
            name_en: name_en.to_string(),
            seasons: season_vec,
            method,
            reasons: vec![reason],
            hint_zh: hint_zh.to_string(),
            miss_this_season_wait_year: miss,
            checked,
        },
    );
}

fn perfection_category_incomplete(report: Option<&CheckupReport>, label: &str) -> bool {
    let Some(rep) = report else {
        return true;
    };
    rep.perfection_items
        .iter()
        .find(|i| i.label == label)
        .map(|i| i.current < i.target)
        .unwrap_or(true)
}

/// 合并社区中心献祭缺口与完美度目标（出货/鱼类/烹饪/打造/博物馆），按规范键去重并计算「错过本季等一年」预警。
pub fn build_shopping_list(
    report: Option<&CheckupReport>,
    current_season: GameSeason,
    caught_fish_ids: &[String],
    checked_keys: &HashSet<String>,
) -> Vec<ShoppingItem> {
    let mut map: BTreeMap<String, ShoppingItem> = BTreeMap::new();

    let need_cc = report.map(|r| !r.community_center_complete).unwrap_or(true);
    let need_fish = perfection_category_incomplete(report, "全鱼类图鉴");
    let need_ship_or_cook = perfection_category_incomplete(report, "出货图鉴")
        || perfection_category_incomplete(report, "全烹饪食谱");
    let need_craft_or_museum = perfection_category_incomplete(report, "全打造配方")
        || report.map(|r| r.museum_donations < 95).unwrap_or(true);

    // 1. 社区中心献祭（非鱼类）
    if need_cc {
        for spec in COMMUNITY_CENTER_ITEMS {
            merge_item(
                &mut map,
                spec.name_zh,
                spec.name_en,
                spec.seasons,
                spec.method,
                spec.reason.to_string(),
                spec.hint_zh,
                current_season,
                checked_keys,
            );
        }
    }

    // 2. 鱼类（社区中心献祭鱼 + 完美度全鱼类图鉴，自动去重合并原因）
    // 排除 1.6 果冻与齐先生二代鱼王（它们不计入基础全鱼图鉴）
    const NON_PERFECTION_FISH_IDS: &[&str] = &[
        "CaveJelly",
        "RiverJelly",
        "SeaJelly",
        "898",
        "899",
        "900",
        "901",
        "902",
    ];
    for fish in FISH_DB {
        if NON_PERFECTION_FISH_IDS.contains(&fish.id) {
            continue;
        }
        let caught = is_fish_caught(fish, caught_fish_ids);
        let weather_note = match fish.weather {
            WeatherReq::Any => "任意天气",
            WeatherReq::Sunny => "仅晴天",
            WeatherReq::Rainy => "仅雨天",
        };
        let hint = format!(
            "{} · {} · {:02}:{:02}-{:02}:{:02}",
            fish.locations_zh,
            weather_note,
            fish.time_start / 100,
            fish.time_start % 100,
            fish.time_end / 100,
            fish.time_end % 100
        );

        if need_cc {
            if let Some(bundle) = fish.bundle_zh {
                merge_item(
                    &mut map,
                    fish.name_zh,
                    fish.name_en,
                    fish.seasons,
                    AcquireMethod::Fishing,
                    format!("献祭 · {bundle}"),
                    &hint,
                    current_season,
                    checked_keys,
                );
            }
        }
        if need_fish && !caught {
            let reason = if fish.is_legendary {
                "完美度 · 全鱼类图鉴（鱼王）".to_string()
            } else {
                "完美度 · 全鱼类图鉴".to_string()
            };
            merge_item(
                &mut map,
                fish.name_zh,
                fish.name_en,
                fish.seasons,
                AcquireMethod::Fishing,
                reason,
                &hint,
                current_season,
                checked_keys,
            );
        }
    }

    // 3. 完美度：出货与烹饪
    if need_ship_or_cook {
        for spec in PERFECTION_SHIPPING_COOKING_ITEMS {
            merge_item(
                &mut map,
                spec.name_zh,
                spec.name_en,
                spec.seasons,
                spec.method,
                spec.reason.to_string(),
                spec.hint_zh,
                current_season,
                checked_keys,
            );
        }
    }

    // 4. 完美度：打造与博物馆
    if need_craft_or_museum {
        for spec in PERFECTION_CRAFTING_MUSEUM_ITEMS {
            merge_item(
                &mut map,
                spec.name_zh,
                spec.name_en,
                spec.seasons,
                spec.method,
                spec.reason.to_string(),
                spec.hint_zh,
                current_season,
                checked_keys,
            );
        }
    }

    let mut items: Vec<ShoppingItem> = map.into_values().collect();
    items.sort_by(|a, b| {
        a.checked
            .cmp(&b.checked)
            .then_with(|| b.miss_this_season_wait_year.cmp(&a.miss_this_season_wait_year))
            .then_with(|| b.reasons.len().cmp(&a.reasons.len()))
            .then_with(|| a.name_zh.cmp(&b.name_zh))
    });
    items
}

/// 将筛选后的购物清单按「季节」或「获取方式」分组，供面板渲染与测试使用。
pub fn group_shopping_items<'a>(
    items: &'a [ShoppingItem],
    group_by: ShoppingGroupBy,
) -> Vec<(String, Vec<&'a ShoppingItem>)> {
    match group_by {
        ShoppingGroupBy::Season => {
            let mut groups: Vec<(String, Vec<&'a ShoppingItem>)> = Vec::new();
            for season in GameSeason::ALL {
                let bucket: Vec<&'a ShoppingItem> = items
                    .iter()
                    .filter(|it| it.seasons.len() < 4 && it.seasons.contains(&season))
                    .collect();
                if !bucket.is_empty() {
                    groups.push((season.label_zh().to_string(), bucket));
                }
            }
            let all_year: Vec<&'a ShoppingItem> = items
                .iter()
                .filter(|it| it.seasons.len() >= 4 || it.seasons.is_empty())
                .collect();
            if !all_year.is_empty() {
                groups.push(("全季节通用".to_string(), all_year));
            }
            groups
        }
        ShoppingGroupBy::AcquireMethod => {
            let mut groups: Vec<(String, Vec<&'a ShoppingItem>)> = Vec::new();
            for method in AcquireMethod::ALL {
                let bucket: Vec<&'a ShoppingItem> =
                    items.iter().filter(|it| it.method == method).collect();
                if !bucket.is_empty() {
                    groups.push((method.label_zh().to_string(), bucket));
                }
            }
            groups
        }
    }
}

/// 从配置目录读取已勾选的购物清单键集合。
pub fn load_checked_keys(config_dir: &Path) -> HashSet<String> {
    let path = config_dir.join(CHECKED_FILE_NAME);
    let Ok(raw) = fs::read_to_string(&path) else {
        return HashSet::new();
    };
    serde_json::from_str::<Vec<String>>(&raw)
        .map(|list| list.into_iter().collect())
        .unwrap_or_default()
}

/// 将已勾选的购物清单键集合持久化至配置目录。
pub fn save_checked_keys(config_dir: &Path, keys: &HashSet<String>) {
    let _ = fs::create_dir_all(config_dir);
    let mut sorted: Vec<&String> = keys.iter().collect();
    sorted.sort();
    if let Ok(json) = serde_json::to_string_pretty(&sorted) {
        let _ = fs::write(config_dir.join(CHECKED_FILE_NAME), json);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicates_items_shared_between_bundles_and_perfection() {
        let items = build_shopping_list(None, GameSeason::Summer, &[], &HashSet::new());
        // Red Cabbage appears in both Community Center (Dye Bundle) and Perfection (Shipping/Cooking)
        let red_cabbages: Vec<&ShoppingItem> = items
            .iter()
            .filter(|i| i.key == canonical_item_key("Red Cabbage"))
            .collect();
        assert_eq!(red_cabbages.len(), 1, "Red Cabbage must be deduplicated");
        assert!(
            red_cabbages[0].reasons.len() >= 2,
            "deduplicated item should merge all reasons"
        );

        // Pufferfish appears in both Specialty Fish Bundle and Perfection Fishing
        let puffers: Vec<&ShoppingItem> = items
            .iter()
            .filter(|i| i.key == canonical_item_key("Pufferfish"))
            .collect();
        assert_eq!(puffers.len(), 1);
        assert!(puffers[0].reasons.len() >= 2);
    }

    #[test]
    fn miss_this_season_wait_year_logic_is_accurate() {
        // Spring-only in Spring -> true
        assert!(is_miss_this_season_wait_year(&[GameSeason::Spring], GameSeason::Spring));
        // Spring+Summer in Spring -> false (still available next season!)
        assert!(!is_miss_this_season_wait_year(
            &[GameSeason::Spring, GameSeason::Summer],
            GameSeason::Spring
        ));
        // Spring+Summer in Summer -> true (not available in Fall!)
        assert!(is_miss_this_season_wait_year(
            &[GameSeason::Spring, GameSeason::Summer],
            GameSeason::Summer
        ));
        // All 4 seasons -> never true
        assert!(!is_miss_this_season_wait_year(&GameSeason::ALL, GameSeason::Spring));
        // Fall-only while in Spring -> false
        assert!(!is_miss_this_season_wait_year(&[GameSeason::Fall], GameSeason::Spring));
    }

    #[test]
    fn grouping_by_season_and_acquire_method_works() {
        let items = build_shopping_list(None, GameSeason::Spring, &[], &HashSet::new());
        let by_season = group_shopping_items(&items, ShoppingGroupBy::Season);
        assert!(by_season.iter().any(|(title, _)| title == "春季"));
        assert!(by_season.iter().any(|(title, _)| title == "全季节通用"));

        let by_method = group_shopping_items(&items, ShoppingGroupBy::AcquireMethod);
        assert!(by_method.iter().any(|(title, _)| title == "钓鱼"));
        assert!(by_method.iter().any(|(title, _)| title == "耕种"));
        assert!(by_method.iter().any(|(title, _)| title == "采集"));
    }

    #[test]
    fn checked_keys_round_trip_persistence() {
        let tmp = std::env::temp_dir().join(format!("junimobox_shop_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let mut set = HashSet::new();
        set.insert("pufferfish".to_string());
        set.insert("redcabbage".to_string());
        save_checked_keys(&tmp, &set);

        let loaded = load_checked_keys(&tmp);
        assert_eq!(loaded, set);
        let _ = fs::remove_dir_all(&tmp);
    }
}
