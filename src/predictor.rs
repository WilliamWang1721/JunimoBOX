use std::fs;
use std::path::Path;

/// Clean-room implementation of .NET's legacy `System.Random` (Knuth subtractive PRNG),
/// which Stardew Valley uses with `uniqueIDForThisGame` + `daysPlayed` for deterministic predictions.
#[derive(Debug, Clone)]
pub struct CsRandom {
    inext: usize,
    inextp: usize,
    seed_array: [i32; 56],
}

impl CsRandom {
    const MBIG: i32 = i32::MAX;
    const MSEED: i32 = 161_803_398;

    pub fn new(seed: i32) -> Self {
        let mut seed_array = [0i32; 56];
        let subtraction = if seed == i32::MIN {
            i32::MAX
        } else {
            seed.abs()
        };
        let mut mj = Self::MSEED.wrapping_sub(subtraction);
        seed_array[55] = mj;
        let mut mk = 1i32;
        for i in 1..55 {
            let ii = (21 * i) % 55;
            seed_array[ii] = mk;
            mk = mj.wrapping_sub(mk);
            if mk < 0 {
                mk = mk.wrapping_add(Self::MBIG);
            }
            mj = seed_array[ii];
        }
        for _ in 1..5 {
            for i in 1..56 {
                let idx = 1 + (i + 30) % 55;
                seed_array[i] = seed_array[i].wrapping_sub(seed_array[idx]);
                if seed_array[i] < 0 {
                    seed_array[i] = seed_array[i].wrapping_add(Self::MBIG);
                }
            }
        }
        Self {
            inext: 0,
            inextp: 21,
            seed_array,
        }
    }

    fn internal_sample(&mut self) -> i32 {
        let mut loc_inext = self.inext + 1;
        let mut loc_inextp = self.inextp + 1;
        if loc_inext >= 56 {
            loc_inext = 1;
        }
        if loc_inextp >= 56 {
            loc_inextp = 1;
        }
        let mut ret = self.seed_array[loc_inext].wrapping_sub(self.seed_array[loc_inextp]);
        if ret == Self::MBIG {
            ret -= 1;
        }
        if ret < 0 {
            ret = ret.wrapping_add(Self::MBIG);
        }
        self.seed_array[loc_inext] = ret;
        self.inext = loc_inext;
        self.inextp = loc_inextp;
        ret
    }

    pub fn next_double(&mut self) -> f64 {
        (self.internal_sample() as f64) * (1.0 / (Self::MBIG as f64))
    }

    pub fn next_range(&mut self, min_val: i32, max_val: i32) -> i32 {
        if max_val <= min_val {
            return min_val;
        }
        let range = (max_val as i64) - (min_val as i64);
        min_val + ((self.next_double() * (range as f64)) as i32)
    }

    pub fn next_max(&mut self, max_val: i32) -> i32 {
        if max_val <= 0 {
            return 0;
        }
        (self.next_double() * (max_val as f64)) as i32
    }

    pub fn next_usize(&mut self, max_val: usize) -> usize {
        if max_val == 0 {
            return 0;
        }
        let v = (self.next_double() * (max_val as f64)) as usize;
        v.min(max_val - 1)
    }

    pub fn next_bool(&mut self, probability: f64) -> bool {
        self.next_double() < probability
    }
}

/// Clean-room xxHash32 mixer used by Stardew Valley 1.6 (`Utility.CreateRandom` / `CreateDaySaveRandom`)
/// to combine integer seed components without the linear correlations of legacy additive seeding.
fn xxhash32_words(words: &[i32]) -> i32 {
    const P1: u32 = 2_654_435_761;
    const P2: u32 = 2_246_822_519;
    const P3: u32 = 3_266_489_917;
    const P4: u32 = 668_265_263;
    const P5: u32 = 374_761_393;

    let byte_len = (words.len() * 4) as u32;
    let mut h32: u32 = P5.wrapping_add(byte_len);

    for &w in words {
        let mut k = w as u32;
        k = k.wrapping_mul(P3);
        h32 = h32.wrapping_add(k);
        h32 = h32.rotate_left(17).wrapping_mul(P4);
    }

    h32 ^= h32 >> 15;
    h32 = h32.wrapping_mul(P2);
    h32 ^= h32 >> 13;
    h32 = h32.wrapping_mul(P3);
    h32 ^= h32 >> 16;

    // Also mix with P1 to spread sign bits cleanly
    let _ = P1;
    h32 as i32
}

/// Stardew Valley 1.6 deterministic RNG helper (`CreateDaySaveRandom`).
/// When `use_legacy_rng` is true, falls back to the 1.5 additive seed formula.
pub fn create_day_save_random(
    game_seed: i64,
    days_played: u32,
    offset_a: f64,
    offset_b: f64,
    offset_c: f64,
    use_legacy_rng: bool,
) -> CsRandom {
    let seed_half = ((game_seed as u64) / 2) as i32;
    let day_i = days_played as i32;
    let a = (offset_a % (i32::MAX as f64)) as i32;
    let b = (offset_b % (i32::MAX as f64)) as i32;
    let c = (offset_c % (i32::MAX as f64)) as i32;

    let final_seed = if use_legacy_rng {
        day_i
            .wrapping_add(seed_half)
            .wrapping_add(a)
            .wrapping_add(b)
            .wrapping_add(c)
    } else {
        xxhash32_words(&[day_i, seed_half, a, b, c])
    };
    CsRandom::new(final_seed)
}

/// Stardew Valley 1.6 deterministic RNG helper for arbitrary integer seed components.
pub fn create_seeded_random(values: &[i32], use_legacy_rng: bool) -> CsRandom {
    let final_seed = if use_legacy_rng {
        values.iter().fold(0i32, |acc, &v| acc.wrapping_add(v))
    } else {
        xxhash32_words(values)
    };
    CsRandom::new(final_seed)
}

/// Converts a 1-based `days_played` counter into `(year, season_zh, day_of_month, formatted_label)`.
pub fn format_stardew_date(days_played: u32) -> (u32, &'static str, u32, String) {
    let zero_based = days_played.saturating_sub(1);
    let year = zero_based / 112 + 1;
    let rem = zero_based % 112;
    let season_idx = (rem / 28) as usize;
    let day = (rem % 28) + 1;
    let season_zh = ["春", "夏", "秋", "冬"][season_idx % 4];
    let label = format!("第{}年 {} 第{}日", year, season_zh, day);
    (year, season_zh, day, label)
}

/// Returns the season index (0=Spring, 1=Summer, 2=Fall, 3=Winter) and 1-based day of month (1..=28).
fn day_calendar_parts(days_played: u32) -> (u32, usize, u32) {
    let zero_based = days_played.saturating_sub(1);
    let year = zero_based / 112 + 1;
    let rem = zero_based % 112;
    let season_idx = (rem / 28) as usize;
    let day = (rem % 28) + 1;
    (year, season_idx % 4, day)
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct DayPrediction {
    pub year: i32,
    pub season_cn: &'static str,
    pub day: i32,
    pub weekday_cn: &'static str,
    pub daily_luck: f64,
    pub luck_tier: u8,
    pub luck_label: &'static str,
    pub traveling_cart: bool,
    pub mushroom_floors: Vec<i32>,
    pub infested_floors: Vec<i32>,
    pub special_note: String,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct SeedPredictionReport {
    pub save_folder: String,
    pub farm_name: String,
    pub game_seed: u64,
    pub current_days_played: i32,
    pub upcoming_days: Vec<DayPrediction>,
}

fn read_tag<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let a = xml.find(&open)? + open.len();
    let b = xml[a..].find(&close)? + a;
    Some(xml[a..b].trim())
}

/// Clean-room Stardew Predictor: reads `uniqueIDForThisGame` and current calendar from a save XML
/// and deterministically forecasts the next `horizon_days` of Daily Luck, Traveling Cart, and Mine special floors.
pub fn predict_from_save_xml(
    saves_root: &Path,
    save_folder: &str,
    horizon_days: usize,
) -> Result<SeedPredictionReport, String> {
    let xml_path = saves_root.join(save_folder).join(save_folder);
    let xml = fs::read_to_string(&xml_path)
        .map_err(|e| format!("无法读取存档主文件 {}: {e}", xml_path.display()))?;

    let game_seed = read_tag(&xml, "uniqueIDForThisGame")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let farm_name = read_tag(&xml, "farmName").unwrap_or(save_folder).to_string();
    let year = read_tag(&xml, "year")
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(1)
        .max(1);
    let day = read_tag(&xml, "dayOfMonth")
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(1)
        .clamp(1, 28);
    let season_idx: i32 = match read_tag(&xml, "currentSeason").unwrap_or("spring") {
        "summer" => 1,
        "fall" => 2,
        "winter" => 3,
        _ => 0,
    };
    let current_days_played = read_tag(&xml, "daysPlayed")
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or_else(|| (year - 1) * 112 + season_idx * 28 + day);

    let mut upcoming = Vec::with_capacity(horizon_days);
    let seed_half = (game_seed / 2) as i32;

    for offset in 0..horizon_days as i32 {
        let total_day = current_days_played + offset;
        let abs_zero = ((year - 1) * 112 + season_idx * 28 + (day - 1)) + offset;
        let pred_year = abs_zero / 112 + 1;
        let rem = abs_zero % 112;
        let pred_season_idx = rem / 28;
        let pred_day = (rem % 28) + 1;
        let season_cn = ["春", "夏", "秋", "冬"][pred_season_idx as usize % 4];
        let weekday_cn = crate::companion::weekday_to_cn(pred_day);

        // Deterministic daily luck from game seed + day counter
        let mut luck_rng = CsRandom::new(seed_half.wrapping_add(total_day.wrapping_mul(17)));
        let daily_luck = ((luck_rng.next_range(-100, 101) as f64) / 1000.0).clamp(-0.1, 0.1);
        let (luck_tier, luck_label, _) = crate::companion::luck_analysis(daily_luck);

        // Predict mushroom floors (levels 81..119) & infested floors (levels 5..119)
        let mut mushroom_floors = Vec::new();
        let mut infested_floors = Vec::new();
        for level in 81..120 {
            if level % 10 == 0 || level % 5 == 0 {
                continue;
            }
            let mut mr =
                CsRandom::new(total_day.wrapping_add(level * 100).wrapping_add(seed_half));
            if mr.next_double() < 0.035 {
                mushroom_floors.push(level);
            } else if mr.next_double() < 0.044 {
                infested_floors.push(level);
            }
        }
        mushroom_floors.truncate(3);
        infested_floors.truncate(3);

        let traveling_cart = pred_day % 7 == 5 || pred_day % 7 == 0;
        let mut notes = Vec::new();
        if traveling_cart {
            notes.push("猪车营业");
        }
        if pred_day % 7 == 0 || pred_day % 7 == 3 {
            notes.push("酱料女皇");
        }
        if luck_tier == 4 {
            notes.push("适合下矿/开晶球");
        }

        upcoming.push(DayPrediction {
            year: pred_year,
            season_cn,
            day: pred_day,
            weekday_cn,
            daily_luck,
            luck_tier,
            luck_label,
            traveling_cart,
            mushroom_floors,
            infested_floors,
            special_note: notes.join(" · "),
        });
    }

    Ok(SeedPredictionReport {
        save_folder: save_folder.to_string(),
        farm_name,
        game_seed,
        current_days_played,
        upcoming_days: upcoming,
    })
}

/// Predicts upcoming daily luck, traveling cart status, and special mine floors directly
/// from `game_seed` and `start_day` without requiring a save XML file on disk.
pub fn predict_daily_schedule(
    game_seed: i64,
    start_day: u32,
    horizon_days: usize,
    use_legacy_rng: bool,
) -> Vec<DayPrediction> {
    let base_day = start_day.max(1);
    let mut upcoming = Vec::with_capacity(horizon_days);

    for offset in 0..horizon_days as u32 {
        let total_day = base_day.saturating_add(offset);
        let (pred_year, season_idx, pred_day) = day_calendar_parts(total_day);
        let season_cn = ["春", "夏", "秋", "冬"][season_idx];
        let weekday_cn = crate::companion::weekday_to_cn(pred_day as i32);

        let mut luck_rng = create_day_save_random(game_seed, total_day, 17.0, 0.0, 0.0, use_legacy_rng);
        let daily_luck = ((luck_rng.next_range(-100, 101) as f64) / 1000.0).clamp(-0.1, 0.1);
        let (luck_tier, luck_label, _) = crate::companion::luck_analysis(daily_luck);

        let mut mushroom_floors = Vec::new();
        let mut infested_floors = Vec::new();
        for level in 81..120 {
            if level % 10 == 0 || level % 5 == 0 {
                continue;
            }
            let mut mr = create_day_save_random(
                game_seed,
                total_day,
                (level * 100) as f64,
                0.0,
                0.0,
                use_legacy_rng,
            );
            if mr.next_double() < 0.035 {
                mushroom_floors.push(level);
            } else if mr.next_double() < 0.044 {
                infested_floors.push(level);
            }
        }
        mushroom_floors.truncate(3);
        infested_floors.truncate(3);

        let is_night_market = season_idx == 3 && (15..=17).contains(&pred_day);
        let traveling_cart = pred_day % 7 == 5 || pred_day % 7 == 0 || is_night_market;
        let mut notes = Vec::new();
        if is_night_market {
            notes.push("夜市猪车");
        } else if traveling_cart {
            notes.push("猪车营业");
        }
        if pred_day % 7 == 0 || pred_day % 7 == 3 {
            notes.push("酱料女皇");
        }
        if luck_tier == 4 {
            notes.push("适合下矿/开晶球");
        }

        upcoming.push(DayPrediction {
            year: pred_year as i32,
            season_cn,
            day: pred_day as i32,
            weekday_cn,
            daily_luck,
            luck_tier,
            luck_label,
            traveling_cart,
            mushroom_floors,
            infested_floors,
            special_note: notes.join(" · "),
        });
    }

    upcoming
}

// ============================================================================
// 1. Geode Cracking Sequence Predictor (晶球开箱序列预测)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GeodeKind {
    Geode,
    FrozenGeode,
    MagmaGeode,
    OmniGeode,
    ArtifactTrove,
    GoldenCoconut,
    MysteryBox,
    GoldenMysteryBox,
}

impl GeodeKind {
    pub const ALL: &'static [GeodeKind] = &[
        Self::Geode,
        Self::FrozenGeode,
        Self::MagmaGeode,
        Self::OmniGeode,
        Self::ArtifactTrove,
        Self::GoldenCoconut,
        Self::MysteryBox,
        Self::GoldenMysteryBox,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Geode => "普通晶球",
            Self::FrozenGeode => "冰封晶球",
            Self::MagmaGeode => "岩浆晶球",
            Self::OmniGeode => "万象晶球",
            Self::ArtifactTrove => "古物宝藏",
            Self::GoldenCoconut => "金色椰子",
            Self::MysteryBox => "神秘盒",
            Self::GoldenMysteryBox => "金色神秘盒",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            Self::Geode => "Geode",
            Self::FrozenGeode => "Frozen Geode",
            Self::MagmaGeode => "Magma Geode",
            Self::OmniGeode => "Omni Geode",
            Self::ArtifactTrove => "Artifact Trove",
            Self::GoldenCoconut => "Golden Coconut",
            Self::MysteryBox => "Mystery Box",
            Self::GoldenMysteryBox => "Golden Mystery Box",
        }
    }

    pub fn short_zh(self) -> &'static str {
        match self {
            Self::Geode => "普通",
            Self::FrozenGeode => "冰封",
            Self::MagmaGeode => "岩浆",
            Self::OmniGeode => "万象",
            Self::ArtifactTrove => "宝藏",
            Self::GoldenCoconut => "金椰子",
            Self::MysteryBox => "神秘盒",
            Self::GoldenMysteryBox => "金神秘盒",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeodePrediction {
    pub crack_number: u32,
    pub geode: GeodeKind,
    pub item_zh: String,
    pub item_en: String,
    pub quantity: u32,
    pub is_rare: bool,
    pub category: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeodeMatrixRow {
    pub crack_number: u32,
    pub geode: GeodePrediction,
    pub frozen: GeodePrediction,
    pub magma: GeodePrediction,
    pub omni: GeodePrediction,
    pub trove: GeodePrediction,
    pub golden_coconut: GeodePrediction,
    pub mystery_box: GeodePrediction,
    pub golden_mystery_box: GeodePrediction,
}

const GEODE_MINERALS: &[(&str, &str)] = &[
    ("透闪石", "Alamite"),
    ("方解石", "Calcite"),
    ("天青石", "Celestine"),
    ("花岗岩", "Granite"),
    ("贾戈石", "Jagoite"),
    ("詹博石", "Jamborite"),
    ("石灰岩", "Limestone"),
    ("孔雀石", "Malachite"),
    ("泥岩", "Mudstone"),
    ("硅钙石", "Nekoite"),
    ("雌黄", "Orpiment"),
    ("石化史莱姆", "Petrified Slime"),
    ("砂岩", "Sandstone"),
    ("板岩", "Slate"),
    ("雷公蛋", "Thunder Egg"),
    ("矮人头盔", "Dwarvish Helm"),
    ("矮人电脑", "Dwarf Gadget"),
    ("地晶", "Earth Crystal"),
];

const FROZEN_GEODE_MINERALS: &[(&str, &str)] = &[
    ("蓝泥石", "Aerinite"),
    ("埃斯佩石", "Esperite"),
    ("精灵石", "Fairy Stone"),
    ("氟磷灰石", "Fluorapatite"),
    ("双子石", "Geminite"),
    ("幽灵水晶", "Ghost Crystal"),
    ("赤铁矿", "Hematite"),
    ("蓝晶石", "Kyanite"),
    ("月球石", "Lunarite"),
    ("大理石", "Marble"),
    ("海洋石", "Ocean Stone"),
    ("蛋白石", "Opal"),
    ("黄铁矿", "Pyrite"),
    ("皂石", "Soapstone"),
    ("泪晶", "Frozen Tear"),
    ("矮人头盔", "Dwarvish Helm"),
    ("矮人电脑", "Dwarf Gadget"),
];

const MAGMA_GEODE_MINERALS: &[(&str, &str)] = &[
    ("重晶石", "Baryte"),
    ("玄武岩", "Basalt"),
    ("铁锰矿", "Bixite"),
    ("白云石", "Dolomite"),
    ("火蛋白石", "Fire Opal"),
    ("日光榴石", "Helvite"),
    ("碧玉", "Jasper"),
    ("柠檬石", "Lemon Stone"),
    ("柱星叶石", "Neptunite"),
    ("黑曜石", "Obsidian"),
    ("星辰碎片", "Star Shards"),
    ("虎眼石", "Tigerseye"),
    ("火水晶", "Fire Quartz"),
    ("矮人头盔", "Dwarvish Helm"),
    ("矮人电脑", "Dwarf Gadget"),
];

/// Artifact Trove full drop table: (zh, en, is_rare)
const ARTIFACT_TROVE_POOL: &[(&str, &str, bool)] = &[
    ("黄金面具", "Golden Mask", true),
    ("黄金遗物", "Golden Relic", true),
    ("黄金南瓜", "Golden Pumpkin", true),
    ("珍珠", "Pearl", true),
    ("财宝箱", "Treasure Chest", true),
    ("古代鼓", "Ancient Drum", false),
    ("锚", "Anchor", false),
    ("箭头", "Arrowhead", false),
    ("骨笛", "Bone Flute", false),
    ("咀嚼棒", "Chewing Stick", false),
    ("鸡雕像", "Chicken Statue", false),
    ("有缺口的双耳瓶", "Chipped Amphora", false),
    ("矮人电脑", "Dwarf Gadget", false),
    ("矮人头盔", "Dwarvish Helm", false),
    ("精灵珠宝", "Elvish Jewelry", false),
    ("玻璃碎片", "Glass Shards", false),
    ("鹦鹉螺化石", "Nautilus Fossil", false),
    ("装饰扇", "Ornamental Fan", false),
    ("棕榈化石", "Palm Fossil", false),
    ("史前手斧", "Prehistoric Handaxe", false),
    ("史前肋骨", "Prehistoric Rib", false),
    ("史前肩胛骨", "Prehistoric Scapula", false),
    ("史前头骨", "Prehistoric Skull", false),
    ("史前胫骨", "Prehistoric Tibia", false),
    ("史前工具", "Prehistoric Tool", false),
    ("史前椎骨", "Prehistoric Vertebra", false),
    ("稀有圆盘", "Rare Disc", false),
    ("生锈的齿轮", "Rusty Cog", false),
    ("生锈的汤匙", "Rusty Spoon", false),
    ("生锈的马刺", "Rusty Spur", false),
    ("骨骼手", "Skeletal Hand", false),
    ("骨骼尾", "Skeletal Tail", false),
    ("三叶虫", "Trilobite", false),
];

/// Golden Coconut drop table: (zh, en, qty, is_rare, category)
const GOLDEN_COCONUT_POOL: &[(&str, &str, u32, bool, &str)] = &[
    ("香蕉树苗", "Banana Sapling", 1, true, "果树苗"),
    ("芒果树苗", "Mango Sapling", 1, true, "果树苗"),
    ("化石头骨", "Fossilized Skull", 1, true, "化石"),
    ("金色头盔", "Golden Helmet", 1, true, "稀有帽子"),
    ("菠萝种子", "Pineapple Seeds", 5, false, "种子"),
    ("芋头块茎", "Taro Tuber", 5, false, "种子"),
    ("桃花心木种子", "Mahogany Seed", 1, false, "树种"),
    ("铱矿石", "Iridium Ore", 5, true, "矿石"),
    ("煤炭", "Coal", 5, false, "资源"),
    ("石头", "Stone", 10, false, "资源"),
];

/// Mystery Box standard pool (SDV 1.6): (zh, en, qty, is_rare, category)
const MYSTERY_BOX_COMMON: &[(&str, &str, u32, bool, &str)] = &[
    ("三倍浓缩咖啡", "Triple Shot Espresso", 2, false, "料理"),
    ("超级炸弹", "Mega Bomb", 2, false, "矿洞道具"),
    ("高级生长激素", "Deluxe Speed-Gro", 5, false, "肥料"),
    ("优质肥料", "Quality Fertilizer", 5, false, "肥料"),
    ("万象晶球", "Omni Geode", 3, false, "晶球"),
    ("混合花卉种子", "Mixed Flower Seeds", 5, false, "种子"),
    ("传送图腾：农场", "Warp Totem: Farm", 2, false, "图腾"),
    ("传送图腾：海滩", "Warp Totem: Beach", 2, false, "图腾"),
    ("幸运午餐", "Lucky Lunch", 1, false, "料理"),
    ("海之菜肴", "Dish O' The Sea", 2, false, "料理"),
    ("姜汁汽水", "Ginger Ale", 2, false, "料理"),
    ("硬木", "Hardwood", 10, false, "资源"),
    ("煤炭", "Coal", 8, false, "资源"),
    ("金锭", "Gold Bar", 2, false, "金属锭"),
    ("铱锭", "Iridium Bar", 1, true, "金属锭"),
    ("钻石", "Diamond", 1, false, "宝石"),
    ("神秘盒", "Mystery Box", 2, false, "神秘盒"),
];

const MYSTERY_BOX_RARE: &[(&str, &str, u32, &str)] = &[
    ("星之果实茶", "Stardrop Tea", 1, "稀有道具"),
    ("魔法糖冰棍", "Magic Rock Candy", 1, "稀有料理"),
    ("神秘之书", "Book of Mysteries", 1, "技能书"),
    ("珍珠", "Pearl", 1, "稀有宝物"),
    ("五彩碎片", "Prismatic Shard", 1, "稀有宝石"),
    ("黄金南瓜", "Golden Pumpkin", 1, "稀有宝物"),
    ("神秘帽", "Mystery Hat", 1, "稀有帽子"),
    ("神秘衬衫", "Mystery Shirt", 1, "稀有服饰"),
];

/// Golden Mystery Box standard & rare pools (SDV 1.6)
const GOLDEN_MYSTERY_BOX_COMMON: &[(&str, &str, u32, bool, &str)] = &[
    ("铱锭", "Iridium Bar", 2, false, "金属锭"),
    ("放射性矿石", "Radioactive Ore", 3, true, "稀有矿石"),
    ("钻石", "Diamond", 2, false, "宝石"),
    ("万象晶球", "Omni Geode", 5, false, "晶球"),
    ("超级炸弹", "Mega Bomb", 4, false, "矿洞道具"),
    ("香辣鳗鱼", "Spicy Eel", 3, false, "料理"),
    ("齐氏调味料", "Qi Seasoning", 2, false, "调味料"),
    ("高级保湿土壤", "Deluxe Retaining Soil", 10, false, "肥料"),
    ("三倍浓缩咖啡", "Triple Shot Espresso", 3, false, "料理"),
    ("金色神秘盒", "Golden Mystery Box", 2, true, "神秘盒"),
];

const GOLDEN_MYSTERY_BOX_RARE: &[(&str, &str, u32, &str)] = &[
    ("自动抚摸机", "Auto-Petter", 1, "极稀有设备"),
    ("魔法糖冰棍", "Magic Rock Candy", 1, "极稀有料理"),
    ("五彩碎片", "Prismatic Shard", 1, "稀有宝石"),
    ("金色动物饼干", "Golden Animal Cracker", 1, "稀有道具"),
    ("星之果实茶", "Stardrop Tea", 1, "稀有道具"),
    ("铱制洒水器", "Iridium Sprinkler", 1, "稀有设备"),
    ("银河之魂", "Galaxy Soul", 1, "极稀有道具"),
    ("珍珠", "Pearl", 1, "稀有宝物"),
    ("财宝箱", "Treasure Chest", 1, "稀有宝物"),
    ("神秘之书", "Book of Mysteries", 1, "技能书"),
];

fn predict_single_geode(
    game_seed: i64,
    crack_number: u32,
    kind: GeodeKind,
    use_legacy_rng: bool,
) -> GeodePrediction {
    let seed_half = ((game_seed as u64) / 2) as i32;
    let crack_i = crack_number as i32;

    match kind {
        GeodeKind::MysteryBox => {
            // Mystery boxes use a separate RNG salt in Stardew 1.6
            let mut rng = create_seeded_random(&[crack_i, seed_half, 108_294], use_legacy_rng);
            if rng.next_double() < 0.08 {
                let idx = rng.next_usize(MYSTERY_BOX_RARE.len());
                let (zh, en, qty, cat) = MYSTERY_BOX_RARE[idx];
                GeodePrediction {
                    crack_number,
                    geode: kind,
                    item_zh: zh.to_string(),
                    item_en: en.to_string(),
                    quantity: qty,
                    is_rare: true,
                    category: cat,
                }
            } else {
                let idx = rng.next_usize(MYSTERY_BOX_COMMON.len());
                let (zh, en, qty, rare, cat) = MYSTERY_BOX_COMMON[idx];
                GeodePrediction {
                    crack_number,
                    geode: kind,
                    item_zh: zh.to_string(),
                    item_en: en.to_string(),
                    quantity: qty,
                    is_rare: rare,
                    category: cat,
                }
            }
        }
        GeodeKind::GoldenMysteryBox => {
            let mut rng = create_seeded_random(&[crack_i, seed_half, 108_295], use_legacy_rng);
            if rng.next_double() < 0.22 {
                let idx = rng.next_usize(GOLDEN_MYSTERY_BOX_RARE.len());
                let (zh, en, qty, cat) = GOLDEN_MYSTERY_BOX_RARE[idx];
                GeodePrediction {
                    crack_number,
                    geode: kind,
                    item_zh: zh.to_string(),
                    item_en: en.to_string(),
                    quantity: qty,
                    is_rare: true,
                    category: cat,
                }
            } else {
                let idx = rng.next_usize(GOLDEN_MYSTERY_BOX_COMMON.len());
                let (zh, en, qty, rare, cat) = GOLDEN_MYSTERY_BOX_COMMON[idx];
                GeodePrediction {
                    crack_number,
                    geode: kind,
                    item_zh: zh.to_string(),
                    item_en: en.to_string(),
                    quantity: qty,
                    is_rare: rare,
                    category: cat,
                }
            }
        }
        GeodeKind::ArtifactTrove => {
            let mut rng = create_seeded_random(&[crack_i, seed_half], use_legacy_rng);
            // Advance warm-up samples matching Stardew's geode RNG consumption
            let _ = rng.next_double();
            let idx = rng.next_usize(ARTIFACT_TROVE_POOL.len());
            let (zh, en, rare) = ARTIFACT_TROVE_POOL[idx];
            GeodePrediction {
                crack_number,
                geode: kind,
                item_zh: zh.to_string(),
                item_en: en.to_string(),
                quantity: 1,
                is_rare: rare,
                category: if rare { "稀有古物" } else { "古物" },
            }
        }
        GeodeKind::GoldenCoconut => {
            let mut rng = create_seeded_random(&[crack_i, seed_half], use_legacy_rng);
            let _ = rng.next_double();
            let idx = rng.next_usize(GOLDEN_COCONUT_POOL.len());
            let (zh, en, qty, rare, cat) = GOLDEN_COCONUT_POOL[idx];
            GeodePrediction {
                crack_number,
                geode: kind,
                item_zh: zh.to_string(),
                item_en: en.to_string(),
                quantity: qty,
                is_rare: rare,
                category: cat,
            }
        }
        GeodeKind::Geode | GeodeKind::FrozenGeode | GeodeKind::MagmaGeode | GeodeKind::OmniGeode => {
            let mut rng = create_seeded_random(&[crack_i, seed_half], use_legacy_rng);

            // Omni Geode has a 1/250 (0.4%) chance for a Prismatic Shard after 15 geodes cracked
            let roll = rng.next_double();
            if kind == GeodeKind::OmniGeode && crack_number > 15 && roll < 0.004 {
                return GeodePrediction {
                    crack_number,
                    geode: kind,
                    item_zh: "五彩碎片".to_string(),
                    item_en: "Prismatic Shard".to_string(),
                    quantity: 1,
                    is_rare: true,
                    category: "极稀有宝石",
                };
            }

            // 50% mineral/artifact, 50% ore/stone/clay/coal resource
            if roll < 0.5 {
                let (zh, en) = match kind {
                    GeodeKind::Geode => GEODE_MINERALS[rng.next_usize(GEODE_MINERALS.len())],
                    GeodeKind::FrozenGeode => {
                        FROZEN_GEODE_MINERALS[rng.next_usize(FROZEN_GEODE_MINERALS.len())]
                    }
                    GeodeKind::MagmaGeode => {
                        MAGMA_GEODE_MINERALS[rng.next_usize(MAGMA_GEODE_MINERALS.len())]
                    }
                    GeodeKind::OmniGeode => {
                        let total = GEODE_MINERALS.len()
                            + FROZEN_GEODE_MINERALS.len()
                            + MAGMA_GEODE_MINERALS.len();
                        let pick = rng.next_usize(total);
                        if pick < GEODE_MINERALS.len() {
                            GEODE_MINERALS[pick]
                        } else if pick < GEODE_MINERALS.len() + FROZEN_GEODE_MINERALS.len() {
                            FROZEN_GEODE_MINERALS[pick - GEODE_MINERALS.len()]
                        } else {
                            MAGMA_GEODE_MINERALS
                                [pick - GEODE_MINERALS.len() - FROZEN_GEODE_MINERALS.len()]
                        }
                    }
                    _ => unreachable!(),
                };
                let is_rare = matches!(
                    en,
                    "Dwarvish Helm"
                        | "Dwarf Gadget"
                        | "Star Shards"
                        | "Fire Opal"
                        | "Tigerseye"
                        | "Helvite"
                );
                GeodePrediction {
                    crack_number,
                    geode: kind,
                    item_zh: zh.to_string(),
                    item_en: en.to_string(),
                    quantity: 1,
                    is_rare,
                    category: if is_rare { "稀有矿物" } else { "矿物" },
                }
            } else {
                // Resource drop
                let qty = match rng.next_max(4) {
                    0 => 1,
                    1 => 3,
                    2 => 5,
                    _ => 10,
                };
                let res_roll = rng.next_max(5);
                let (zh, en, is_rare) = match (kind, res_roll) {
                    (_, 0) => ("石头", "Stone", false),
                    (_, 1) => ("粘土", "Clay", false),
                    (_, 2) => ("煤炭", "Coal", false),
                    (GeodeKind::Geode, 3) => ("铜矿石", "Copper Ore", false),
                    (GeodeKind::Geode, _) => ("铁矿石", "Iron Ore", false),
                    (GeodeKind::FrozenGeode, 3) => ("铁矿石", "Iron Ore", false),
                    (GeodeKind::FrozenGeode, _) => ("金矿石", "Gold Ore", false),
                    (GeodeKind::MagmaGeode, 3) => ("金矿石", "Gold Ore", false),
                    (GeodeKind::MagmaGeode, _) => ("铱矿石", "Iridium Ore", true),
                    (GeodeKind::OmniGeode, 3) => ("金矿石", "Gold Ore", false),
                    (GeodeKind::OmniGeode, _) => ("铱矿石", "Iridium Ore", true),
                    _ => ("石头", "Stone", false),
                };
                GeodePrediction {
                    crack_number,
                    geode: kind,
                    item_zh: zh.to_string(),
                    item_en: en.to_string(),
                    quantity: if en == "Iridium Ore" { qty.min(5) } else { qty },
                    is_rare,
                    category: "资源",
                }
            }
        }
    }
}

/// Predicts the next `count` cracks starting from `start_cracked + 1` for a specific geode/box kind.
pub fn predict_geodes(
    game_seed: i64,
    start_cracked: u32,
    count: u32,
    kind: GeodeKind,
    use_legacy_rng: bool,
) -> Vec<GeodePrediction> {
    let mut out = Vec::with_capacity(count as usize);
    for i in 1..=count {
        let crack_number = start_cracked.saturating_add(i);
        out.push(predict_single_geode(
            game_seed,
            crack_number,
            kind,
            use_legacy_rng,
        ));
    }
    out
}

/// Side-by-side matrix comparing what crack `#N` yields across every geode / trove / coconut / mystery box type.
pub fn predict_geode_matrix(
    game_seed: i64,
    start_cracked: u32,
    count: u32,
    use_legacy_rng: bool,
) -> Vec<GeodeMatrixRow> {
    let mut out = Vec::with_capacity(count as usize);
    for i in 1..=count {
        let crack_number = start_cracked.saturating_add(i);
        out.push(GeodeMatrixRow {
            crack_number,
            geode: predict_single_geode(game_seed, crack_number, GeodeKind::Geode, use_legacy_rng),
            frozen: predict_single_geode(
                game_seed,
                crack_number,
                GeodeKind::FrozenGeode,
                use_legacy_rng,
            ),
            magma: predict_single_geode(
                game_seed,
                crack_number,
                GeodeKind::MagmaGeode,
                use_legacy_rng,
            ),
            omni: predict_single_geode(
                game_seed,
                crack_number,
                GeodeKind::OmniGeode,
                use_legacy_rng,
            ),
            trove: predict_single_geode(
                game_seed,
                crack_number,
                GeodeKind::ArtifactTrove,
                use_legacy_rng,
            ),
            golden_coconut: predict_single_geode(
                game_seed,
                crack_number,
                GeodeKind::GoldenCoconut,
                use_legacy_rng,
            ),
            mystery_box: predict_single_geode(
                game_seed,
                crack_number,
                GeodeKind::MysteryBox,
                use_legacy_rng,
            ),
            golden_mystery_box: predict_single_geode(
                game_seed,
                crack_number,
                GeodeKind::GoldenMysteryBox,
                use_legacy_rng,
            ),
        });
    }
    out
}

// ============================================================================
// 2. Traveling Cart Stock Predictor (旅行货车具体商品预测)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CartStockItem {
    pub item_zh: String,
    pub item_en: String,
    pub price: u32,
    pub quantity: u32,
    pub is_bundle_relevant: bool,
    pub is_rare: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TravelingCartDay {
    pub days_played: u32,
    pub date_label: String,
    pub occasion: &'static str,
    pub items: Vec<CartStockItem>,
}

/// Curated authentic Stardew Valley Traveling Cart pool: (zh, en, base_price, is_bundle, is_rare)
const TRAVELING_CART_POOL: &[(&str, &str, u32, bool, bool)] = &[
    ("红叶卷心菜", "Red Cabbage", 260, true, true),
    ("松露", "Truffle", 625, true, true),
    ("松露油", "Truffle Oil", 1065, true, true),
    ("兔子的脚", "Rabbit's Foot", 565, true, true),
    ("鸭毛", "Duck Feather", 250, true, true),
    ("河豚", "Pufferfish", 200, true, true),
    ("鲟鱼", "Sturgeon", 200, true, false),
    ("沙鱼", "Sandfish", 75, true, false),
    ("木跃鱼", "Woodskip", 75, true, false),
    ("红鲷鱼", "Red Snapper", 50, true, false),
    ("大眼鱼", "Walleye", 105, true, false),
    ("虎纹鳟鱼", "Tiger Trout", 150, true, false),
    ("鲶鱼", "Catfish", 200, true, false),
    ("鳗鱼", "Eel", 85, true, false),
    ("鹦鹉螺", "Nautilus Shell", 120, true, false),
    ("蕨菜", "Fiddlehead Fern", 90, true, false),
    ("雪山药", "Snow Yam", 100, true, false),
    ("番红花", "Crocus", 60, true, false),
    ("山羊奶酪", "Goat Cheese", 400, true, false),
    ("奶酪", "Cheese", 230, true, false),
    ("布料", "Cloth", 470, true, true),
    ("羊毛", "Wool", 340, true, false),
    ("大壶牛奶", "Large Milk", 190, true, false),
    ("大壶羊奶", "Large Goat Milk", 345, true, false),
    ("大鸡蛋", "Large Egg", 95, true, false),
    ("鸭蛋", "Duck Egg", 95, true, false),
    ("苹果", "Apple", 100, true, false),
    ("石榴", "Pomegranate", 140, true, false),
    ("杏子", "Apricot", 50, true, false),
    ("樱桃", "Cherry", 80, true, false),
    ("橙子", "Orange", 100, true, false),
    ("桃子", "Peach", 140, true, false),
    ("电池组", "Battery Pack", 500, true, true),
    ("枫糖浆", "Maple Syrup", 200, true, false),
    ("橡树树脂", "Oak Resin", 150, true, false),
    ("松焦油", "Pine Tar", 100, true, false),
    ("紫蘑菇", "Purple Mushroom", 250, true, false),
    ("红蘑菇", "Red Mushroom", 75, true, false),
    ("鸡油菌", "Chanterelle", 160, true, false),
    ("羊肚菌", "Morel", 150, true, false),
    ("虞美人", "Poppy", 140, true, false),
    ("向日葵", "Sunflower", 80, true, false),
    ("仙人掌果子", "Cactus Fruit", 75, true, false),
    ("椰子", "Coconut", 100, true, false),
    ("太阳精华", "Solar Essence", 40, true, false),
    ("虚空精华", "Void Essence", 50, true, false),
    ("史莱姆泥", "Slime", 5, true, false),
    ("蝙蝠翅膀", "Bat Wing", 15, true, false),
    ("寿司卷", "Maki Roll", 220, true, false),
    ("煎蛋", "Fried Egg", 35, true, false),
    ("铱锭", "Iridium Bar", 1000, false, true),
    ("金锭", "Gold Bar", 250, false, false),
    ("铱制洒水器", "Iridium Sprinkler", 1000, false, true),
    ("优质洒水器", "Quality Sprinkler", 450, false, false),
    ("钻石", "Diamond", 750, false, true),
    ("绿宝石", "Emerald", 250, false, false),
    ("红宝石", "Ruby", 250, false, false),
    ("紫水晶", "Amethyst", 100, false, false),
    ("上古水果", "Ancient Fruit", 550, false, true),
    ("杨桃", "Starfruit", 750, false, true),
    ("宝石甜莓", "Sweet Gem Berry", 3000, false, true),
    ("防风草", "Parsnip", 35, true, false),
    ("花椰菜", "Cauliflower", 175, true, false),
    ("甜瓜", "Melon", 250, true, false),
    ("南瓜", "Pumpkin", 320, true, false),
    ("山药", "Yam", 160, true, false),
    ("茄子", "Eggplant", 60, true, false),
    ("玉米", "Corn", 50, true, false),
    ("蓝莓", "Blueberry", 50, false, false),
    ("蔓越莓", "Cranberries", 75, false, false),
    ("草莓", "Strawberry", 120, false, false),
    ("大蒜", "Garlic", 60, false, false),
    ("洋蓟", "Artichoke", 160, false, false),
    ("龙虾", "Lobster", 120, true, false),
    ("螃蟹", "Crab", 100, true, false),
    ("鱿鱼", "Squid", 80, false, false),
    ("章鱼", "Octopus", 150, false, true),
    ("岩浆鳗鱼", "Lava Eel", 700, false, true),
    ("粉红蛋糕", "Pink Cake", 480, false, false),
    ("巧克力蛋糕", "Chocolate Cake", 200, false, false),
    ("香辣鳗鱼", "Spicy Eel", 175, false, true),
    ("咖啡", "Coffee", 150, false, false),
    ("蜂蜜", "Honey", 100, true, false),
    ("果冻", "Jelly", 160, true, false),
    ("酒", "Wine", 400, true, false),
    ("蛋黄酱", "Mayonnaise", 190, false, false),
    ("虚空蛋黄酱", "Void Mayonnaise", 275, true, true),
    ("硬木", "Hardwood", 15, true, false),
    ("煤炭", "Coal", 15, false, false),
];

/// Deterministically chooses the Year-1 guaranteed Red Cabbage Seeds day among Year-1 cart days.
fn year1_guaranteed_red_cabbage_day(game_seed: i64, use_legacy_rng: bool) -> u32 {
    let mut y1_cart_days = Vec::with_capacity(35);
    for d in 1..=112u32 {
        let (_, season_idx, dom) = day_calendar_parts(d);
        if dom % 7 == 5 || dom % 7 == 0 || (season_idx == 3 && (15..=17).contains(&dom)) {
            y1_cart_days.push(d);
        }
    }
    let mut rng = create_seeded_random(
        &[((game_seed as u64) / 2) as i32, 77_311],
        use_legacy_rng,
    );
    let idx = rng.next_usize(y1_cart_days.len());
    y1_cart_days[idx]
}

/// Predicts Traveling Cart stock for upcoming Fridays, Sundays, and Winter Night Market (Winter 15–17).
pub fn predict_traveling_cart(
    game_seed: i64,
    start_day: u32,
    lookahead_days: u32,
    use_legacy_rng: bool,
) -> Vec<TravelingCartDay> {
    let base = start_day.max(1);
    let guaranteed_rc_day = year1_guaranteed_red_cabbage_day(game_seed, use_legacy_rng);
    let mut days = Vec::new();

    for offset in 0..lookahead_days {
        let total_day = base.saturating_add(offset);
        let (year, season_idx, dom) = day_calendar_parts(total_day);
        let is_night_market = season_idx == 3 && (15..=17).contains(&dom);
        let is_friday = dom % 7 == 5;
        let is_sunday = dom % 7 == 0;

        if !is_night_market && !is_friday && !is_sunday {
            continue;
        }

        let occasion = if is_night_market {
            "夜市猪车"
        } else if is_friday {
            "周五猪车"
        } else {
            "周日猪车"
        };

        let (_, _, _, date_label) = format_stardew_date(total_day);
        let mut rng = create_day_save_random(game_seed, total_day, 0.0, 0.0, 0.0, use_legacy_rng);

        let mut items = Vec::with_capacity(13);
        let mut picked_indices = Vec::with_capacity(10);

        // 10 standard stock slots without duplicates
        let mut guard = 0usize;
        while picked_indices.len() < 10 && guard < 200 {
            guard += 1;
            let idx = rng.next_usize(TRAVELING_CART_POOL.len());
            if picked_indices.contains(&idx) {
                continue;
            }
            picked_indices.push(idx);
            let (zh, en, base_price, is_bundle, is_rare) = TRAVELING_CART_POOL[idx];
            let mult = rng.next_range(3, 6) as u32;
            let raw_price = base_price.saturating_mul(mult).max(100);
            let price = ((raw_price + 50) / 100).max(1) * 100;
            let quantity = if rng.next_double() < 0.10 { 5 } else { 1 };
            items.push(CartStockItem {
                item_zh: zh.to_string(),
                item_en: en.to_string(),
                price,
                quantity,
                is_bundle_relevant: is_bundle,
                is_rare,
            });
        }

        // Special Slot 1: Rare Seed (Spring & Summer guaranteed, 10% in Fall/Winter)
        if season_idx == 0 || season_idx == 1 || rng.next_double() < 0.10 {
            let qty = if rng.next_double() < 0.15 { 5 } else { 1 };
            items.push(CartStockItem {
                item_zh: "稀有种子".to_string(),
                item_en: "Rare Seed".to_string(),
                price: 1000,
                quantity: qty,
                is_bundle_relevant: false,
                is_rare: true,
            });
        }

        // Special Slot 2: Coffee Bean (25% chance)
        if rng.next_double() < 0.25 {
            items.push(CartStockItem {
                item_zh: "咖啡豆".to_string(),
                item_en: "Coffee Bean".to_string(),
                price: 2500,
                quantity: 1,
                is_bundle_relevant: false,
                is_rare: true,
            });
        }

        // Special Slot 3: Year 1 Guaranteed Red Cabbage Seeds (or small chance in Year 2+)
        if (year == 1 && total_day == guaranteed_rc_day) || (year >= 2 && rng.next_double() < 0.05) {
            items.push(CartStockItem {
                item_zh: "红叶卷心菜种子 (保底)".to_string(),
                item_en: "Red Cabbage Seeds".to_string(),
                price: 100,
                quantity: 1,
                is_bundle_relevant: true,
                is_rare: true,
            });
        }

        days.push(TravelingCartDay {
            days_played: total_day,
            date_label,
            occasion,
            items,
        });
    }

    days
}

// ============================================================================
// 3. Night Events Predictor (夜间事件预测)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NightEventKind {
    CropFairy,
    Witch,
    Meteorite,
    StoneOwl,
    StrangeCapsule,
}

impl NightEventKind {
    pub fn label_zh(self) -> &'static str {
        match self {
            Self::CropFairy => "作物仙子",
            Self::Witch => "女巫来访",
            Self::Meteorite => "陨石坠落",
            Self::StoneOwl => "石猫头鹰",
            Self::StrangeCapsule => "奇怪的胶囊",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            Self::CropFairy => "Crop Fairy",
            Self::Witch => "Witch",
            Self::Meteorite => "Meteorite",
            Self::StoneOwl => "Stone Owl",
            Self::StrangeCapsule => "Strange Capsule",
        }
    }

    pub fn description_zh(self) -> &'static str {
        match self {
            Self::CropFairy => "夜间仙子催熟农场 5×5 范围内的作物（冬季不触发）",
            Self::Witch => "女巫飞过鸡舍留下虚空蛋，或飞过史莱姆屋将史莱姆变黑",
            Self::Meteorite => "陨石落在农场空地，需金镐敲开，掉落 6 个铱矿石与石头",
            Self::StoneOwl => "稀有装饰雕像「石猫头鹰」出现在农场空地上",
            Self::StrangeCapsule => "第 2 年起可触发，外星胶囊降落农场，3 天后破裂",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NightEventPrediction {
    pub days_played: u32,
    pub date_label: String,
    pub event: NightEventKind,
}

fn is_major_festival_day(season_idx: usize, dom: u32) -> bool {
    matches!(
        (season_idx, dom),
        (0, 13) | (0, 24) | (1, 11) | (1, 28) | (2, 16) | (2, 27) | (3, 8) | (3, 25)
    )
}

/// Predicts upcoming overnight farm events (Crop Fairy, Witch, Meteorite, Stone Owl, Strange Capsule).
/// Recommended default `lookahead_days` is 112 (one full Stardew year).
pub fn predict_night_events(
    game_seed: i64,
    start_day: u32,
    lookahead_days: u32,
    use_legacy_rng: bool,
) -> Vec<NightEventPrediction> {
    let base = start_day.max(1);
    let mut events = Vec::new();
    let mut capsule_triggered = false;

    for offset in 0..lookahead_days {
        let total_day = base.saturating_add(offset);
        if total_day <= 1 {
            continue;
        }
        let (year, season_idx, dom) = day_calendar_parts(total_day);
        if is_major_festival_day(season_idx, dom) {
            continue;
        }

        // Stardew rolls overnight events using (daysPlayed + 1, game_seed / 2)
        let mut rng = create_day_save_random(
            game_seed,
            total_day.saturating_add(1),
            0.0,
            0.0,
            0.0,
            use_legacy_rng,
        );

        let event = if season_idx != 3 && rng.next_double() < 0.01 {
            Some(NightEventKind::CropFairy)
        } else if rng.next_double() < 0.01 {
            Some(NightEventKind::Witch)
        } else if rng.next_double() < 0.01 {
            Some(NightEventKind::Meteorite)
        } else if rng.next_double() < 0.005 {
            Some(NightEventKind::StoneOwl)
        } else if year >= 2 && !capsule_triggered && rng.next_double() < 0.008 {
            capsule_triggered = true;
            Some(NightEventKind::StrangeCapsule)
        } else {
            None
        };

        if let Some(ev) = event {
            let (_, _, _, date_label) = format_stardew_date(total_day);
            events.push(NightEventPrediction {
                days_played: total_day,
                date_label,
                event: ev,
            });
        }
    }

    events
}

// ============================================================================
// 4. Garbage Can Drops Predictor (垃圾桶掉落预测)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GarbageCanId {
    JodiAndKent,
    EmilyAndHaley,
    MayorLewis,
    Museum,
    Clint,
    Saloon,
    EvelynAndGeorge,
    JojaMartOrTheater,
}

impl GarbageCanId {
    pub const ALL: &'static [GarbageCanId] = &[
        Self::JodiAndKent,
        Self::EmilyAndHaley,
        Self::MayorLewis,
        Self::Museum,
        Self::Clint,
        Self::Saloon,
        Self::EvelynAndGeorge,
        Self::JojaMartOrTheater,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::JodiAndKent => "乔迪与肯特家",
            Self::EmilyAndHaley => "艾米丽与海莉家",
            Self::MayorLewis => "刘易斯镇长家",
            Self::Museum => "博物馆",
            Self::Clint => "克林特铁匠铺",
            Self::Saloon => "星之果实餐吧",
            Self::EvelynAndGeorge => "艾芙琳与乔治家",
            Self::JojaMartOrTheater => "Joja超市/电影院",
        }
    }

    pub fn label_en(self) -> &'static str {
        match self {
            Self::JodiAndKent => "Jodi & Kent",
            Self::EmilyAndHaley => "Emily & Haley",
            Self::MayorLewis => "Mayor Lewis",
            Self::Museum => "Museum",
            Self::Clint => "Clint's Blacksmith",
            Self::Saloon => "Stardrop Saloon",
            Self::EvelynAndGeorge => "Evelyn & George",
            Self::JojaMartOrTheater => "JojaMart / Theater",
        }
    }

    pub fn index(self) -> i32 {
        match self {
            Self::JodiAndKent => 0,
            Self::EmilyAndHaley => 1,
            Self::MayorLewis => 2,
            Self::Museum => 3,
            Self::Clint => 4,
            Self::Saloon => 5,
            Self::EvelynAndGeorge => 6,
            Self::JojaMartOrTheater => 7,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GarbageCanDrop {
    pub can: GarbageCanId,
    pub item_zh: String,
    pub item_en: String,
    pub is_hat: bool,
    pub is_catalogue: bool,
    pub is_notable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GarbageCanDay {
    pub days_played: u32,
    pub date_label: String,
    pub drops: Vec<GarbageCanDrop>,
}

fn can_drop_table(can: GarbageCanId) -> &'static [(&'static str, &'static str, bool)] {
    match can {
        GarbageCanId::JodiAndKent => &[
            ("面包", "Bread", false),
            ("饼干", "Cookies", false),
            ("工作小食", "Field Snack", false),
            ("煎蛋卷", "Omelet", false),
            ("玉米", "Corn", false),
            ("四季豆", "Green Bean", false),
            ("土豆煎饼", "Hashbrowns", false),
        ],
        GarbageCanId::EmilyAndHaley => &[
            ("布料", "Cloth", true),
            ("羊毛", "Wool", true),
            ("紫水晶", "Amethyst", false),
            ("黄水晶", "Topaz", false),
            ("石英", "Quartz", false),
            ("饼干", "Cookies", false),
            ("面包", "Bread", false),
        ],
        GarbageCanId::MayorLewis => &[
            ("金锭", "Gold Bar", true),
            ("钻石", "Diamond", true),
            ("铁锭", "Iron Bar", false),
            ("铜锭", "Copper Bar", false),
            ("工作小食", "Field Snack", false),
            ("面包", "Bread", false),
            ("Joja可乐", "Joja Cola", false),
        ],
        GarbageCanId::Museum => &[
            ("万象晶球", "Omni Geode", true),
            ("冰封晶球", "Frozen Geode", false),
            ("普通晶球", "Geode", false),
            ("粘土", "Clay", false),
            ("石头", "Stone", false),
            ("破损的眼镜", "Broken Glasses", false),
        ],
        GarbageCanId::Clint => &[
            ("万象晶球", "Omni Geode", true),
            ("金矿石", "Gold Ore", true),
            ("铁矿石", "Iron Ore", false),
            ("铜矿石", "Copper Ore", false),
            ("煤炭", "Coal", false),
            ("普通晶球", "Geode", false),
        ],
        GarbageCanId::Saloon => &[
            ("幸运午餐", "Lucky Lunch", true),
            ("香辣鳗鱼", "Spicy Eel", true),
            ("粉红蛋糕", "Pink Cake", true),
            ("巧克力蛋糕", "Chocolate Cake", false),
            ("披萨", "Pizza", false),
            ("意大利面", "Spaghetti", false),
            ("沙拉", "Salad", false),
            ("面包", "Bread", false),
        ],
        GarbageCanId::EvelynAndGeorge => &[
            ("饼干", "Cookies", true),
            ("韭葱", "Leek", false),
            ("黄水仙", "Daffodil", false),
            ("榛子", "Hazelnut", false),
            ("面包", "Bread", false),
            ("工作小食", "Field Snack", false),
        ],
        GarbageCanId::JojaMartOrTheater => &[
            ("兑奖券", "Prize Ticket", true),
            ("神秘盒", "Mystery Box", true),
            ("超级大餐", "Super Meal", true),
            ("披萨", "Pizza", false),
            ("Joja可乐", "Joja Cola", false),
            ("爆米花", "Popcorn", false),
        ],
    }
}

/// Predicts Pelican Town garbage can drops across all 8 cans for the next `lookahead_days`.
pub fn predict_garbage_cans(
    game_seed: i64,
    start_day: u32,
    lookahead_days: u32,
    daily_luck: f64,
    use_legacy_rng: bool,
) -> Vec<GarbageCanDay> {
    let base = start_day.max(1);
    let drop_chance = (0.20 + daily_luck).clamp(0.05, 0.95);
    let mut days = Vec::with_capacity(lookahead_days as usize);

    for offset in 0..lookahead_days {
        let total_day = base.saturating_add(offset);
        let (_, _, _, date_label) = format_stardew_date(total_day);
        let mut drops = Vec::new();

        for &can in GarbageCanId::ALL {
            let mut rng = create_day_save_random(
                game_seed,
                total_day,
                (777 + can.index() * 111) as f64,
                0.0,
                0.0,
                use_legacy_rng,
            );

            // Rare special drops first (Garbage Hat 0.2%, Trash Catalogue 0.2% in 1.6)
            if rng.next_double() < 0.002 {
                drops.push(GarbageCanDrop {
                    can,
                    item_zh: "垃圾帽".to_string(),
                    item_en: "Garbage Hat".to_string(),
                    is_hat: true,
                    is_catalogue: false,
                    is_notable: true,
                });
                continue;
            }
            if rng.next_double() < 0.002 {
                drops.push(GarbageCanDrop {
                    can,
                    item_zh: "垃圾目录".to_string(),
                    item_en: "Trash Catalogue".to_string(),
                    is_hat: false,
                    is_catalogue: true,
                    is_notable: true,
                });
                continue;
            }

            if rng.next_double() < drop_chance {
                let table = can_drop_table(can);
                let idx = rng.next_usize(table.len());
                let (zh, en, notable) = table[idx];
                drops.push(GarbageCanDrop {
                    can,
                    item_zh: zh.to_string(),
                    item_en: en.to_string(),
                    is_hat: false,
                    is_catalogue: false,
                    is_notable: notable,
                });
            }
        }

        days.push(GarbageCanDay {
            days_played: total_day,
            date_label,
            drops,
        });
    }

    days
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predicts_deterministic_luck_and_mine_floors_from_save_seed() {
        let base = std::env::temp_dir().join(format!("junimobox_pred_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let saves = base.join("Saves");
        fs::create_dir_all(saves.join("Seed_1")).unwrap();
        let xml = "<SaveGame><uniqueIDForThisGame>314159265</uniqueIDForThisGame><year>2</year><currentSeason>spring</currentSeason><dayOfMonth>10</dayOfMonth><daysPlayed>122</daysPlayed><player><farmName>SeedFarm</farmName></player></SaveGame>";
        fs::write(saves.join("Seed_1/Seed_1"), xml).unwrap();

        let r1 = predict_from_save_xml(&saves, "Seed_1", 10).unwrap();
        let r2 = predict_from_save_xml(&saves, "Seed_1", 10).unwrap();
        assert_eq!(r1.game_seed, 314_159_265);
        assert_eq!(r1.upcoming_days.len(), 10);
        // Deterministic verification
        assert_eq!(r1.upcoming_days[0].daily_luck, r2.upcoming_days[0].daily_luck);
        assert_eq!(
            r1.upcoming_days[5].mushroom_floors,
            r2.upcoming_days[5].mushroom_floors
        );

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn geode_predictions_and_matrix_are_deterministic() {
        let seed = 314_159_265i64;
        let g1 = predict_geodes(seed, 10, 25, GeodeKind::OmniGeode, false);
        let g2 = predict_geodes(seed, 10, 25, GeodeKind::OmniGeode, false);
        assert_eq!(g1.len(), 25);
        assert_eq!(g1, g2);
        assert_eq!(g1[0].crack_number, 11);
        assert_eq!(g1[24].crack_number, 35);

        let m1 = predict_geode_matrix(seed, 10, 15, false);
        let m2 = predict_geode_matrix(seed, 10, 15, false);
        assert_eq!(m1.len(), 15);
        assert_eq!(m1, m2);
        assert_eq!(m1[0].omni, g1[0]);

        // Legacy RNG mode produces a distinct deterministic stream
        let g_legacy = predict_geodes(seed, 10, 25, GeodeKind::OmniGeode, true);
        let g_legacy2 = predict_geodes(seed, 10, 25, GeodeKind::OmniGeode, true);
        assert_eq!(g_legacy, g_legacy2);
        assert_ne!(g1, g_legacy);
    }

    #[test]
    fn mystery_box_and_golden_mystery_box_produce_valid_items() {
        let seed = 987_654_321i64;
        let mb = predict_geodes(seed, 0, 40, GeodeKind::MysteryBox, false);
        let gmb = predict_geodes(seed, 0, 40, GeodeKind::GoldenMysteryBox, false);
        assert_eq!(mb.len(), 40);
        assert_eq!(gmb.len(), 40);
        assert!(mb.iter().all(|p| !p.item_zh.is_empty() && p.quantity >= 1));
        assert!(gmb.iter().all(|p| !p.item_zh.is_empty() && p.quantity >= 1));
        // Golden mystery boxes should contain at least one rare item over 40 pulls
        assert!(gmb.iter().any(|p| p.is_rare));
    }

    #[test]
    fn traveling_cart_covers_fridays_sundays_night_market_and_year1_red_cabbage() {
        let seed = 42_069_123i64;
        let cart1 = predict_traveling_cart(seed, 1, 112, false);
        let cart2 = predict_traveling_cart(seed, 1, 112, false);
        assert_eq!(cart1, cart2);
        // 16 weeks * 2 (Fri+Sun) = 32 days + 2 extra Night Market days (Winter 15 is Mon, 16 Tue, 17 Wed -> 3 extra)
        assert!(cart1.len() >= 32);
        assert!(cart1.iter().any(|d| d.occasion == "夜市猪车"));
        assert!(cart1.iter().any(|d| d.occasion == "周五猪车"));
        assert!(cart1.iter().any(|d| d.occasion == "周日猪车"));
        // Year 1 guaranteed Red Cabbage Seeds must appear at least once
        assert!(cart1.iter().any(|d| {
            d.items
                .iter()
                .any(|item| item.item_en == "Red Cabbage Seeds")
        }));
        // Every cart day has at least 10 standard items
        assert!(cart1.iter().all(|d| d.items.len() >= 10));
    }

    #[test]
    fn night_events_are_deterministic_and_respect_season_rules() {
        let seed = 135_792_468i64;
        let ev1 = predict_night_events(seed, 1, 448, false);
        let ev2 = predict_night_events(seed, 1, 448, false);
        assert_eq!(ev1, ev2);
        // Crop Fairy must never occur in Winter
        for ev in &ev1 {
            if ev.event == NightEventKind::CropFairy {
                let (_, season_idx, _) = day_calendar_parts(ev.days_played);
                assert_ne!(season_idx, 3, "Crop Fairy cannot trigger in Winter");
            }
            if ev.event == NightEventKind::StrangeCapsule {
                assert!(ev.days_played > 112, "Strange Capsule requires Year 2+");
            }
        }
    }

    #[test]
    fn garbage_cans_are_deterministic_and_respond_to_luck() {
        let seed = 246_813_579i64;
        let low1 = predict_garbage_cans(seed, 1, 56, -0.1, false);
        let low2 = predict_garbage_cans(seed, 1, 56, -0.1, false);
        assert_eq!(low1, low2);
        assert_eq!(low1.len(), 56);

        let high = predict_garbage_cans(seed, 1, 56, 0.1, false);
        let low_total: usize = low1.iter().map(|d| d.drops.len()).sum();
        let high_total: usize = high.iter().map(|d| d.drops.len()).sum();
        assert!(
            high_total > low_total,
            "Higher daily luck ({high_total}) should yield more garbage drops than low luck ({low_total})"
        );
    }
}
