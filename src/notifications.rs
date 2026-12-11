//! Cross-platform desktop system notifications (macOS / Windows / Linux) and in-game
//! HUD alerts driven by live Companion Mod telemetry snapshots.
//! Zero external crates, zero GPL dependencies, non-blocking dispatch, smart per-day
//! deduplication and hysteresis to prevent alert spam.

use crate::companion::RawGameState;
use crate::config::AppConfig;
use crate::gift_guide::{GiftCatalog, OwnedItemIndex};
use std::collections::{HashSet, VecDeque};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlertEvent {
    pub title: String,
    pub body: String,
    pub urgent: bool,
}

#[derive(Debug, Clone)]
pub struct AlertHistoryItem {
    pub time_label: String,
    pub title: String,
    pub body: String,
    pub urgent: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DayKey {
    year: i32,
    season_idx: u8,
    day: i32,
}

impl DayKey {
    fn from_state(s: &RawGameState) -> Self {
        Self {
            year: s.year,
            season_idx: season_index(&s.season),
            day: s.day_of_month,
        }
    }
}

pub struct NotificationEngine {
    save_folder: String,
    day_key: Option<DayKey>,
    fired_today: HashSet<&'static str>,
    prev_machines_working: i32,
    hp_low_armed: bool,
    stamina_low_armed: bool,
    last_vital_alert: Option<Instant>,
    last_machine_alert: Option<Instant>,
    pub recent_alerts: VecDeque<AlertHistoryItem>,
}

impl Default for NotificationEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl NotificationEngine {
    pub fn new() -> Self {
        Self {
            save_folder: String::new(),
            day_key: None,
            fired_today: HashSet::new(),
            prev_machines_working: 0,
            hp_low_armed: true,
            stamina_low_armed: true,
            last_vital_alert: None,
            last_machine_alert: None,
            recent_alerts: VecDeque::with_capacity(6),
        }
    }

    pub fn reset(&mut self) {
        self.save_folder.clear();
        self.day_key = None;
        self.fired_today.clear();
        self.prev_machines_working = 0;
        self.hp_low_armed = true;
        self.stamina_low_armed = true;
        self.last_vital_alert = None;
        self.last_machine_alert = None;
    }

    pub fn record_alert(&mut self, time_label: &str, title: &str, body: &str, urgent: bool) {
        self.recent_alerts.push_front(AlertHistoryItem {
            time_label: time_label.to_string(),
            title: title.to_string(),
            body: body.to_string(),
            urgent,
        });
        while self.recent_alerts.len() > 5 {
            self.recent_alerts.pop_back();
        }
    }

    /// Evaluates a fresh live telemetry snapshot and returns any newly triggered alerts.
    pub fn evaluate(
        &mut self,
        raw: &RawGameState,
        cfg: &AppConfig,
        gifts: &GiftCatalog,
        is_zh: bool,
    ) -> Vec<AlertEvent> {
        if !raw.is_loaded || (!cfg.notify_desktop_enabled && !cfg.notify_ingame_enabled) {
            return Vec::new();
        }

        let day = DayKey::from_state(raw);
        let save_changed = self.save_folder != raw.save_folder;
        let day_changed = self.day_key != Some(day);
        if save_changed || day_changed {
            self.save_folder = raw.save_folder.clone();
            self.day_key = Some(day);
            self.fired_today.clear();
            self.hp_low_armed = true;
            self.stamina_low_armed = true;
            if save_changed {
                self.prev_machines_working = raw.machines_working;
            }
        }

        let mut alerts = Vec::new();
        let now = Instant::now();

        // 1. Farm chores: crops needing water, Day 28 withering warning, machines all done, shipping bin threshold
        if cfg.notify_crops_and_machines {
            // Day 28 seasonal crop withering warning
            if raw.day_of_month == 28
                && raw.farm_crops_total > 0
                && self.fired_today.insert("crop_wither_day28")
            {
                let (title, body) = if is_zh {
                    let ready_note = if raw.farm_crops_ready > 0 {
                        format!("（其中 {} 株已成熟可收）", raw.farm_crops_ready)
                    } else {
                        String::new()
                    };
                    (
                        "换季枯萎预警".to_string(),
                        format!(
                            "今天是本季最后一天，农场还有 {} 株作物{}，换季后将枯萎！",
                            raw.farm_crops_total, ready_note
                        ),
                    )
                } else {
                    (
                        "Season-End Crop Warning".to_string(),
                        format!(
                            "Day 28: {} farm crops remain ({} ready) and will wither tomorrow!",
                            raw.farm_crops_total, raw.farm_crops_ready
                        ),
                    )
                };
                alerts.push(AlertEvent {
                    title,
                    body,
                    urgent: true,
                });
            }

            // Evening unwatered crops reminder (18:00+)
            if raw.farm_crops_need_water > 0
                && raw.time_of_day >= 1800
                && self.fired_today.insert("crops_need_water")
            {
                let (title, body) = if is_zh {
                    (
                        "作物待浇水".to_string(),
                        format!("农场还有 {} 株作物今天尚未浇水，记得睡前浇完。", raw.farm_crops_need_water),
                    )
                } else {
                    (
                        "Crops Need Water".to_string(),
                        format!("{} crops still need watering before bed.", raw.farm_crops_need_water),
                    )
                };
                alerts.push(AlertEvent {
                    title,
                    body,
                    urgent: false,
                });
            }

            // All machines finished (edge-triggered: working > 0 -> working == 0 && ready > 0)
            let machine_cooldown_ok = self
                .last_machine_alert
                .map(|t| now.duration_since(t) >= Duration::from_secs(30))
                .unwrap_or(true);
            if self.prev_machines_working > 0
                && raw.machines_working == 0
                && raw.machines_ready > 0
                && machine_cooldown_ok
            {
                self.last_machine_alert = Some(now);
                let (title, body) = if is_zh {
                    (
                        "机器全部完工".to_string(),
                        format!("农场与建筑内全部机器已完工，共 {} 台可收获。", raw.machines_ready),
                    )
                } else {
                    (
                        "All Machines Finished".to_string(),
                        format!("All machines finished — {} ready to collect.", raw.machines_ready),
                    )
                };
                alerts.push(AlertEvent {
                    title,
                    body,
                    urgent: false,
                });
            }
        }
        self.prev_machines_working = raw.machines_working;

        // Shipping bin gold threshold (independent configurable gold target)
        if cfg.notify_shipping_threshold > 0
            && raw.shipping_bin_value >= cfg.notify_shipping_threshold
            && self.fired_today.insert("shipping_threshold")
        {
            let (title, body) = if is_zh {
                (
                    "出货箱达标".to_string(),
                    format!(
                        "今日出货箱价值已达 {}g（{} 件），超过设定目标 {}g。",
                        format_gold(raw.shipping_bin_value),
                        raw.shipping_bin_count,
                        format_gold(cfg.notify_shipping_threshold)
                    ),
                )
            } else {
                (
                    "Shipping Bin Target Reached".to_string(),
                    format!(
                        "Shipping bin reached {}g ({} items), above target {}g.",
                        format_gold(raw.shipping_bin_value),
                        raw.shipping_bin_count,
                        format_gold(cfg.notify_shipping_threshold)
                    ),
                )
            };
            alerts.push(AlertEvent {
                title,
                body,
                urgent: false,
            });
        }

        // 2. Late-night 01:50 pass-out & low HP / Stamina (mine safety)
        if cfg.notify_late_night_and_vitals {
            if raw.time_of_day >= 2550
                && !raw.time_frozen
                && self.fired_today.insert("late_night_0150")
            {
                let (title, body) = if is_zh {
                    (
                        "凌晨 1:50 快晕倒！".to_string(),
                        "距离凌晨 2:00 仅剩 10 分钟，请立刻回家睡觉或使用回床退出。".to_string(),
                    )
                } else {
                    (
                        "1:50 AM — Pass-out Warning!".to_string(),
                        "Only 10 in-game minutes until 2:00 AM! Head to bed now.".to_string(),
                    )
                };
                alerts.push(AlertEvent {
                    title,
                    body,
                    urgent: true,
                });
            }

            let pct = cfg.notify_low_vital_pct.clamp(5, 60) as i64;
            let rearm_pct = (pct + 12).min(90);
            let vital_cooldown_ok = self
                .last_vital_alert
                .map(|t| now.duration_since(t) >= Duration::from_secs(45))
                .unwrap_or(true);

            let hp_pct = if raw.max_health > 0 {
                (raw.health * 100) / raw.max_health
            } else {
                100
            };
            let stam_pct = if raw.max_stamina > 0 {
                (raw.stamina * 100) / raw.max_stamina
            } else {
                100
            };

            if hp_pct >= rearm_pct {
                self.hp_low_armed = true;
            }
            if stam_pct >= rearm_pct {
                self.stamina_low_armed = true;
            }

            let hp_low = raw.max_health > 0 && raw.health > 0 && hp_pct <= pct && self.hp_low_armed;
            let stam_low =
                raw.max_stamina > 0 && stam_pct <= pct && self.stamina_low_armed;

            if (hp_low || stam_low) && vital_cooldown_ok {
                if hp_low {
                    self.hp_low_armed = false;
                }
                if stam_low {
                    self.stamina_low_armed = false;
                }
                self.last_vital_alert = Some(now);
                let (title, body) = match (hp_low, stam_low, is_zh) {
                    (true, true, true) => (
                        "生命与体力过低！".to_string(),
                        format!(
                            "当前生命 {}/{}（{}%）、体力 {}/{}（{}%），注意及时补给！",
                            raw.health, raw.max_health, hp_pct, raw.stamina, raw.max_stamina, stam_pct
                        ),
                    ),
                    (true, false, true) => (
                        "生命值过低！".to_string(),
                        format!(
                            "当前生命仅剩 {}/{}（{}%），下矿注意补血避免昏迷！",
                            raw.health, raw.max_health, hp_pct
                        ),
                    ),
                    (false, true, true) => (
                        "体力过低！".to_string(),
                        format!(
                            "当前体力仅剩 {}/{}（{}%），注意补充食物避免力竭。",
                            raw.stamina, raw.max_stamina, stam_pct
                        ),
                    ),
                    (true, true, false) => (
                        "Low Health & Energy!".to_string(),
                        format!(
                            "HP {}/{} ({}%) · Energy {}/{} ({}%). Eat food soon!",
                            raw.health, raw.max_health, hp_pct, raw.stamina, raw.max_stamina, stam_pct
                        ),
                    ),
                    (true, false, false) => (
                        "Low Health Warning!".to_string(),
                        format!("HP is down to {}/{} ({}%). Heal up!", raw.health, raw.max_health, hp_pct),
                    ),
                    (false, true, false) => (
                        "Low Energy Warning!".to_string(),
                        format!(
                            "Energy is down to {}/{} ({}%). Grab a snack!",
                            raw.stamina, raw.max_stamina, stam_pct
                        ),
                    ),
                    _ => unreachable!(),
                };
                alerts.push(AlertEvent {
                    title,
                    body,
                    urgent: true,
                });
            }
        }

        // 3. Tomorrow preview (batched into one clean alert per day): rain, Traveling Cart, birthday
        if cfg.notify_tomorrow_preview && self.fired_today.insert("tomorrow_preview") {
            if let Some(evt) = build_tomorrow_preview(raw, gifts, is_zh) {
                alerts.push(evt);
            }
        }

        alerts
    }
}

fn build_tomorrow_preview(
    raw: &RawGameState,
    gifts: &GiftCatalog,
    is_zh: bool,
) -> Option<AlertEvent> {
    let mut parts: Vec<String> = Vec::new();

    // Tomorrow rain / storm / green rain
    if raw.is_green_rain_tomorrow {
        parts.push(if is_zh {
            "明天绿雨（无需浇水，适合收苔藓）".to_string()
        } else {
            "Green Rain tomorrow (no watering needed)".to_string()
        });
    } else if raw.weather_tomorrow.eq_ignore_ascii_case("Rain")
        || raw.weather_tomorrow.eq_ignore_ascii_case("Storm")
    {
        let storm = raw.weather_tomorrow.eq_ignore_ascii_case("Storm");
        parts.push(if is_zh {
            if storm {
                "明天雷雨（无需浇水）".to_string()
            } else {
                "明天下雨（无需浇水）".to_string()
            }
        } else if storm {
            "Storm tomorrow (no watering needed)".to_string()
        } else {
            "Rain tomorrow (no watering needed)".to_string()
        });
    }

    // Tomorrow Traveling Cart (Friday = day % 7 == 5, Sunday = day % 7 == 0)
    let (next_season, next_day) = tomorrow_date(&raw.season, raw.day_of_month);
    if next_day > 0 && (next_day % 7 == 5 || next_day % 7 == 0) {
        parts.push(if is_zh {
            "明天旅行货车（猪车）营业".to_string()
        } else {
            "Traveling Cart visits tomorrow".to_string()
        });
    }

    // Tomorrow villager birthday(s) with GiftCatalog recommendation
    let bday_npcs: Vec<_> = raw
        .npcs
        .iter()
        .filter(|n| n.birthday_day == next_day && n.birthday_season.eq_ignore_ascii_case(next_season))
        .collect();
    if !bday_npcs.is_empty() {
        let owned = OwnedItemIndex::from_raw(&raw.owned_items);
        let sep = if is_zh { "、" } else { ", " };
        let entries: Vec<String> = bday_npcs
            .iter()
            .map(|n| {
                let name = if n.display_name.is_empty() {
                    &n.name
                } else {
                    &n.display_name
                };
                match gifts.birthday_recommendation(&n.name, name, &owned, is_zh) {
                    Some(rec) => {
                        if is_zh {
                            format!("{name}（可备：{rec}）")
                        } else {
                            format!("{name} (Prep: {rec})")
                        }
                    }
                    None => name.clone(),
                }
            })
            .collect();
        parts.push(if is_zh {
            format!("明天生日：{}", entries.join(sep))
        } else {
            format!("Birthday tomorrow: {}", entries.join(sep))
        });
    }

    if parts.is_empty() {
        return None;
    }

    Some(AlertEvent {
        title: if is_zh {
            "明日预告".to_string()
        } else {
            "Tomorrow's Preview".to_string()
        },
        body: parts.join(" · "),
        urgent: false,
    })
}

fn season_index(season: &str) -> u8 {
    match season.to_ascii_lowercase().as_str() {
        "spring" => 0,
        "summer" => 1,
        "fall" => 2,
        "winter" => 3,
        _ => 4,
    }
}

pub fn tomorrow_date(season: &str, day_of_month: i32) -> (&'static str, i32) {
    let cur = match season.to_ascii_lowercase().as_str() {
        "spring" => "spring",
        "summer" => "summer",
        "fall" => "fall",
        "winter" => "winter",
        _ => "spring",
    };
    if day_of_month < 28 {
        (cur, day_of_month + 1)
    } else {
        let next_s = match cur {
            "spring" => "summer",
            "summer" => "fall",
            "fall" => "winter",
            _ => "spring",
        };
        (next_s, 1)
    }
}

fn format_gold(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    let rev: String = out.chars().rev().collect();
    if n < 0 {
        format!("-{rev}")
    } else {
        rev
    }
}

// ==================== Native OS System Notification Dispatch ====================

/// Sends a non-blocking native desktop notification on macOS, Windows, and Linux.
pub fn send_desktop_notification(title: &str, body: &str, urgent: bool) {
    let full_title = if title.starts_with("JunimoBOX") {
        title.to_string()
    } else {
        format!("JunimoBOX · {title}")
    };
    let body = body.to_string();
    thread::spawn(move || {
        dispatch_os_notification(&full_title, &body, urgent);
    });
}

#[cfg(target_os = "macos")]
fn dispatch_os_notification(title: &str, body: &str, urgent: bool) {
    let script = if urgent {
        "on run argv\ndisplay notification (item 2 of argv) with title (item 1 of argv) sound name \"Glass\"\nend run"
    } else {
        "on run argv\ndisplay notification (item 2 of argv) with title (item 1 of argv) sound name \"Pop\"\nend run"
    };
    let _ = std::process::Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .arg(title)
        .arg(body)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(target_os = "windows")]
fn dispatch_os_notification(title: &str, body: &str, _urgent: bool) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let ps = r#"
$t = [System.Security.SecurityElement]::Escape($env:JBOX_NOTIFY_TITLE)
$b = [System.Security.SecurityElement]::Escape($env:JBOX_NOTIFY_BODY)
try {
  [Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null
  [Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null
  $xml = New-Object Windows.Data.Xml.Dom.XmlDocument
  $xml.LoadXml("<toast><visual><binding template='ToastText02'><text id='1'>$t</text><text id='2'>$b</text></binding></visual></toast>")
  $toast = [Windows.UI.Notifications.ToastNotification]::new($xml)
  [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('JunimoBOX').Show($toast)
} catch {
  Add-Type -AssemblyName System.Windows.Forms
  $ni = New-Object System.Windows.Forms.NotifyIcon
  $ni.Icon = [System.Drawing.SystemIcons]::Information
  $ni.Visible = $true
  $ni.ShowBalloonTip(5000, $env:JBOX_NOTIFY_TITLE, $env:JBOX_NOTIFY_BODY, [System.Windows.Forms.ToolTipIcon]::Info)
  Start-Sleep -Milliseconds 5200
  $ni.Dispose()
}
"#;
    let _ = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", ps])
        .env("JBOX_NOTIFY_TITLE", title)
        .env("JBOX_NOTIFY_BODY", body)
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

#[cfg(target_os = "linux")]
fn dispatch_os_notification(title: &str, body: &str, urgent: bool) {
    let urgency = if urgent { "critical" } else { "normal" };
    let ok = std::process::Command::new("notify-send")
        .args(["-a", "JunimoBOX", "-u", urgency, "--", title, body])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ok {
        let _ = std::process::Command::new("gdbus")
            .args([
                "call",
                "--session",
                "--dest",
                "org.freedesktop.Notifications",
                "--object-path",
                "/org/freedesktop/Notifications",
                "--method",
                "org.freedesktop.Notifications.Notify",
                "JunimoBOX",
                "0",
                "",
                title,
                body,
                "[]",
                "{}",
                "5000",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
fn dispatch_os_notification(_title: &str, _body: &str, _urgent: bool) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion::{RawNpcInfo, RawOwnedItem};

    fn test_cfg() -> AppConfig {
        AppConfig {
            notify_desktop_enabled: true,
            notify_ingame_enabled: true,
            notify_crops_and_machines: true,
            notify_shipping_threshold: 10_000,
            notify_late_night_and_vitals: true,
            notify_low_vital_pct: 20,
            notify_tomorrow_preview: true,
            ..Default::default()
        }
    }

    #[test]
    fn fires_day28_wither_water_shipping_and_tomorrow_preview() {
        let mut eng = NotificationEngine::new();
        let cfg = test_cfg();
        let gifts = GiftCatalog::builtin();
        let raw = RawGameState {
            is_loaded: true,
            save_folder: "Farm_1".into(),
            year: 1,
            season: "spring".into(),
            day_of_month: 28,
            time_of_day: 1830,
            farm_crops_total: 12,
            farm_crops_ready: 4,
            farm_crops_need_water: 3,
            shipping_bin_count: 10,
            shipping_bin_value: 15_000,
            weather_tomorrow: "Rain".into(),
            max_health: 100,
            health: 100,
            max_stamina: 270,
            stamina: 200,
            npcs: vec![RawNpcInfo {
                name: "Maru".into(),
                display_name: "玛鲁".into(),
                birthday_season: "summer".into(),
                birthday_day: 1,
                ..Default::default()
            }],
            owned_items: vec![RawOwnedItem {
                item_id: "400".into(),
                name: "Strawberry".into(),
                display_name: "草莓".into(),
                bag_count: 2,
                chest_count: 0,
            }],
            ..Default::default()
        };

        let alerts = eng.evaluate(&raw, &cfg, &gifts, true);
        assert!(alerts.iter().any(|a| a.title.contains("换季枯萎")));
        assert!(alerts.iter().any(|a| a.title.contains("作物待浇水")));
        assert!(alerts.iter().any(|a| a.title.contains("出货箱达标")));
        let prev = alerts.iter().find(|a| a.title == "明日预告").unwrap();
        assert!(prev.body.contains("明天下雨"));
        assert!(prev.body.contains("玛鲁"));
        assert!(prev.body.contains("草莓[背包×2]"));

        // Same day re-evaluation should not duplicate any of those alerts
        let alerts2 = eng.evaluate(&raw, &cfg, &gifts, true);
        assert!(alerts2.is_empty());
    }

    #[test]
    fn fires_machines_finished_edge_and_late_night_and_vitals_with_hysteresis() {
        let mut eng = NotificationEngine::new();
        let cfg = test_cfg();
        let gifts = GiftCatalog::builtin();

        let mut raw = RawGameState {
            is_loaded: true,
            save_folder: "Farm_1".into(),
            year: 1,
            season: "spring".into(),
            day_of_month: 4, // Thu -> tomorrow is Fri (Traveling Cart!)
            time_of_day: 1000,
            machines_working: 5,
            machines_ready: 0,
            max_health: 100,
            health: 80,
            max_stamina: 200,
            stamina: 150,
            ..Default::default()
        };

        let a1 = eng.evaluate(&raw, &cfg, &gifts, true);
        assert!(a1.iter().any(|a| a.body.contains("旅行货车")));
        assert!(!a1.iter().any(|a| a.title.contains("机器")));

        // Machines finish + 1:50 AM + low HP
        raw.machines_working = 0;
        raw.machines_ready = 5;
        raw.time_of_day = 2550;
        raw.health = 15;
        let a2 = eng.evaluate(&raw, &cfg, &gifts, true);
        assert!(a2.iter().any(|a| a.title.contains("机器全部完工")));
        assert!(a2.iter().any(|a| a.title.contains("1:50") && a.urgent));
        assert!(a2.iter().any(|a| a.title.contains("生命值过低") && a.urgent));

        // Staying at 15 HP should not re-trigger
        let a3 = eng.evaluate(&raw, &cfg, &gifts, true);
        assert!(a3.is_empty());
    }

    #[test]
    fn tomorrow_date_wraps_seasons_correctly() {
        assert_eq!(tomorrow_date("spring", 14), ("spring", 15));
        assert_eq!(tomorrow_date("spring", 28), ("summer", 1));
        assert_eq!(tomorrow_date("winter", 28), ("spring", 1));
    }
}
