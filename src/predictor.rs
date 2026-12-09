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
    let year = read_tag(&xml, "year").and_then(|s| s.parse::<i32>().ok()).unwrap_or(1).max(1);
    let day = read_tag(&xml, "dayOfMonth").and_then(|s| s.parse::<i32>().ok()).unwrap_or(1).clamp(1, 28);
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
            let mut mr = CsRandom::new(total_day.wrapping_add(level * 100).wrapping_add(seed_half));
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
        assert_eq!(r1.upcoming_days[5].mushroom_floors, r2.upcoming_days[5].mushroom_floors);

        let _ = fs::remove_dir_all(&base);
    }
}
