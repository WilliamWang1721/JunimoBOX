//! Read-only game maintenance. Compare version numbers, never Steam build IDs.
//! No release link or command from the feed is executed.
use super::*;
use semver::Version;
use std::io::Read;
use std::path::Path;
use std::sync::mpsc::{self, Receiver};
use std::time::{SystemTime, UNIX_EPOCH};

const STEAM_NEWS: &str = "https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/?appid=413150&feeds=steam_community_announcements&count=20&maxlength=1&format=json";
const STEAM_HELP: &str = "https://help.steampowered.com/en/faqs/view/0C48-FCBD-DA71-93EB/";
const GOG_HELP: &str = "https://support.gog.com/hc/en-us/articles/360003930017-My-game-data-is-corrupt-How-can-I-repair-my-game";
const FRESH_FOR: u64 = 90 * 86400;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Store {
    Steam,
    SteamBranch,
    Gog,
    Unknown,
}

fn stable(raw: &str) -> Option<Version> {
    let v = Version::parse(raw).ok()?;
    (v.major > 0 && v.pre.is_empty() && v.build.is_empty()).then_some(v)
}

// Only from the launcher-owned primary process, not uploaded logs, previous
// sessions or SMAPI's version number. Matches LogManager.LogIntro.
fn header_version(line: &LogLine) -> Option<Version> {
    if line.level != crate::smapi_log::LogLevel::Info {
        return None;
    }
    let message = if line.source == "SMAPI" {
        line.message.as_str()
    } else {
        line.raw.strip_prefix("[SMAPI] ")?
    };
    let (loader, tail) = message
        .strip_prefix("SMAPI ")?
        .split_once(" with Stardew Valley ")?;
    Version::parse(loader).ok()?;
    let (version, platform) = tail.split_once(" on ")?;
    if platform.trim().is_empty() {
        return None;
    }
    let version = match version.split_once(" build ") {
        Some((v, build)) if build.parse::<u64>().is_ok() => v,
        _ => version,
    };
    stable(version)
}

fn bounded(reader: impl Read, limit: u64) -> Option<String> {
    let mut raw = String::new();
    reader.take(limit + 1).read_to_string(&mut raw).ok()?;
    (raw.len() as u64 <= limit).then_some(raw)
}

fn local_text(path: &Path) -> Option<String> {
    let info = path.symlink_metadata().ok()?;
    if !info.is_file() || info.len() > 1_048_576 {
        return None;
    }
    bounded(std::fs::File::open(path).ok()?, 1_048_576)
}

// StardewModdingAPI.deps.json can be a copy, so inspect only the game's own
// project entry. Discard default .NET project versions and dependency names.
fn project_version(dir: &Path) -> Option<Version> {
    let raw = local_text(&dir.join("Stardew Valley.deps.json"))?;
    let doc: Value = serde_json::from_str(&raw).ok()?;
    let runtime = doc["runtimeTarget"]["name"].as_str()?;
    let mut projects = doc["libraries"]
        .as_object()?
        .iter()
        .filter(|(id, entry)| id.starts_with("Stardew Valley/") && entry["type"] == "project");
    let (id, _) = projects.next()?;
    if projects.next().is_some()
        || doc["targets"][runtime][id]["runtime"]
            .get("Stardew Valley.dll")
            .is_none()
    {
        return None;
    }
    let version = stable(id.strip_prefix("Stardew Valley/")?)?;
    (version != Version::new(1, 0, 0)).then_some(version)
}

fn steam_store(raw: &str, folder: &str) -> Option<Store> {
    let mut depth = 0usize;
    let mut app = None;
    let mut installed = None;
    let mut branch = false;
    let mut lines = raw.lines().map(str::trim).filter(|line| !line.is_empty());
    if lines.next()? != "\"AppState\"" || lines.next()? != "{" {
        return None;
    }
    for line in lines {
        match line {
            "{" => depth += 1,
            "}" if depth == 0 => {
                return (app == Some("413150") && installed == Some(folder)).then_some(if branch {
                    Store::SteamBranch
                } else {
                    Store::Steam
                })
            }
            "}" => depth -= 1,
            _ => {
                let (key, rest) = line.strip_prefix('"')?.split_once('"')?;
                let rest = rest.trim_start();
                if rest.is_empty() {
                    continue;
                }
                let val = rest.strip_prefix('"')?.strip_suffix('"')?;
                match key.to_ascii_lowercase().as_str() {
                    "appid" if depth == 0 => {
                        if app.replace(val).is_some() {
                            return None;
                        }
                    }
                    "installdir" if depth == 0 => {
                        if installed.replace(val).is_some() {
                            return None;
                        }
                    }
                    "betakey" | "betaname" | "branch" if !val.is_empty() && val != "public" => {
                        branch = true
                    }
                    _ => {}
                }
            }
        }
    }
    None
}

fn store(dir: &Path) -> Store {
    let base = if dir.ends_with("Contents/MacOS") {
        dir.parent().and_then(Path::parent).unwrap_or(dir)
    } else {
        dir
    };
    let root = if base.ends_with("Stardew Valley.app") || base.ends_with("game") {
        base.parent().unwrap_or(base)
    } else {
        base
    };
    let steam = root
        .parent()
        .filter(|p| p.ends_with("common"))
        .and_then(Path::parent)
        .filter(|p| p.ends_with("steamapps"))
        .and_then(|p| local_text(&p.join("appmanifest_413150.acf")))
        .and_then(|raw| steam_store(&raw, root.file_name()?.to_str()?));
    let gog = [dir, root].iter().any(|path| {
        let Ok(entries) = std::fs::read_dir(path) else {
            return false;
        };
        entries.take(256).flatten().any(|e| {
            let name = e.file_name();
            let Some(id) = name
                .to_str()
                .and_then(|s| s.strip_prefix("goggame-"))
                .and_then(|s| s.strip_suffix(".info"))
            else {
                return false;
            };
            if id.parse::<u64>().is_err() {
                return false;
            }
            let Some(raw) = local_text(&e.path()) else {
                return false;
            };
            let Ok(doc) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else {
                return false;
            };
            doc["name"] == "Stardew Valley" && doc["gameId"] == id
        })
    });
    match (steam, gog) {
        (Some(s), false) => s,
        (None, true) => Store::Gog,
        _ => Store::Unknown,
    }
}

// The publisher uses headlines like "Stardew Valley 1.6.15 Patch now available".
// A news feed is NOT a latest-version endpoint: accept only a fresh, explicit
// stable announcement. A missing or equal result cannot certify currency.
fn announcement(raw: &str, now: u64) -> Option<Version> {
    let doc: Value = serde_json::from_str(raw).ok()?;
    let app = &doc["appnews"];
    if app["appid"] != 413150 {
        return None;
    }
    app["newsitems"]
        .as_array()?
        .iter()
        .filter_map(|item| {
            if item["appid"] != 413150
                || item["feedname"] != "steam_community_announcements"
                || item["feed_type"] != 1
                || item["is_external_url"] != false
                || now.checked_sub(item["date"].as_u64()?)? > FRESH_FOR
            {
                return None;
            }
            let title = item["title"]
                .as_str()?
                .trim_end_matches('!')
                .strip_prefix("Stardew Valley ")?;
            let (version, action) = title.split_once(' ')?;
            if !matches!(
                action.to_ascii_lowercase().as_str(),
                "patch now available"
                    | "patch is now available"
                    | "is now available on pc"
                    | "is now live on pc"
                    | "is now available on steam"
            ) {
                return None;
            }
            Some((item["date"].as_u64()?, stable(version)?))
        })
        .max_by_key(|(date, _)| *date)
        .map(|(_, v)| v)
}

fn steam_notice() -> Option<Version> {
    let response = ureq::AgentBuilder::new()
        .redirects(0)
        .timeout(Duration::from_secs(7))
        .build()
        .get(STEAM_NEWS)
        .call()
        .ok()?;
    if response.status() != 200 {
        return None;
    }
    let body = bounded(response.into_reader(), 128 * 1024)?;
    announcement(
        &body,
        SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs(),
    )
}

#[derive(Debug, Clone, PartialEq)]
struct Inspection {
    channel: Store,
    version: Option<Version>,
    newer: Option<Version>,
}

fn inspect(
    dir: &Path,
    live: Option<Version>,
    fetch: impl FnOnce() -> Option<Version>,
) -> Inspection {
    let present = dir.join("Stardew Valley.dll").is_file();
    let channel = store(dir);
    let version = if present {
        live.or_else(|| project_version(dir))
    } else {
        None
    };
    let newer = match (&version, channel) {
        (Some(local), Store::Steam) => fetch().filter(|v| v > local),
        _ => None,
    };
    Inspection {
        channel,
        version,
        newer,
    }
}

struct Pending {
    started: Instant,
    auto: bool,
    rx: Receiver<Inspection>,
}

#[derive(Default)]
pub(super) struct GameCare {
    path: Option<PathBuf>,
    running: Option<Version>,
    pending: Option<Pending>,
    result: Option<(Instant, Inspection)>,
    deferred: Option<Version>,
    startup: bool,
    await_launch: bool,
}

impl GameCare {
    pub(super) fn new(startup: bool) -> Self {
        Self {
            startup,
            ..Self::default()
        }
    }
    pub(super) fn observe(&mut self, path: &Path, line: &LogLine) {
        if self.running.is_none() && self.path.as_deref() == Some(path) {
            if let Some(v) = header_version(line) {
                self.running = Some(v.clone());
                if self
                    .result
                    .as_ref()
                    .is_some_and(|(_, r)| r.version.as_ref() != Some(&v))
                {
                    self.result = None;
                    self.deferred = None;
                }
            }
        }
    }
    fn begin(&mut self, auto: bool) {
        let Some(dir) = self.path.clone() else {
            return;
        };
        if self.pending.is_some() {
            return;
        }
        if !auto {
            self.await_launch = false;
        }
        let live = self.running.clone();
        let (tx, rx) = mpsc::channel();
        self.result = None;
        self.deferred = None;
        self.pending = Some(Pending {
            started: Instant::now(),
            auto,
            rx,
        });
        let _ = std::thread::Builder::new()
            .name("game-update-check".into())
            .spawn(move || {
                let _ = tx.send(inspect(&dir, live, steam_notice));
            });
    }

    fn sync(&mut self, path: Option<&Path>, auto_enabled: bool, ctx: &egui::Context) {
        if !auto_enabled {
            self.deferred = None;
            self.await_launch = false;
        }
        if self.path.as_deref() != path {
            self.await_launch = false;
            self.path = path.map(Path::to_owned);
            self.running = None;
            self.pending = None;
            self.result = None;
            self.deferred = None;
        }
        if self.await_launch && self.running.is_some() {
            self.await_launch = false;
            self.begin(true);
        }
        if std::mem::take(&mut self.startup) && auto_enabled {
            self.begin(true);
        }
        if self
            .result
            .as_ref()
            .is_some_and(|(at, _)| at.elapsed() > Duration::from_secs(300))
        {
            self.result = None;
            self.deferred = None;
        }
        let Some(task) = &self.pending else {
            return;
        };
        if task.auto && !auto_enabled {
            self.pending = None;
            return;
        }
        let report = match task.rx.try_recv() {
            Ok(result) if task.started.elapsed() < Duration::from_secs(12) => result,
            Err(mpsc::TryRecvError::Empty) if task.started.elapsed() < Duration::from_secs(12) => {
                ctx.request_repaint_after(Duration::from_millis(180));
                return;
            }
            _ => Inspection {
                channel: Store::Unknown,
                version: None,
                newer: None,
            },
        };
        if self
            .running
            .as_ref()
            .is_some_and(|v| report.version.as_ref() != Some(v))
        {
            let retry = task.auto && report.version.is_none() && report.channel == Store::Steam;
            self.pending = None;
            if retry {
                self.begin(true);
            }
            return;
        }
        if task.auto {
            self.await_launch = report.channel == Store::Steam && report.version.is_none();
            self.deferred = report.newer.clone();
        }
        self.result = Some((Instant::now(), report));
        self.pending = None;
    }
}

fn should_remind(last: &str, current: &Version) -> bool {
    stable(last).is_none_or(|v| &v < current)
}

impl JunimoApp {
    pub(super) fn poll_game_care(&mut self, ctx: &egui::Context) {
        self.game_care.sync(
            self.paths.game_dir.as_deref(),
            self.config.check_game_updates_on_start,
            ctx,
        );
        if self.smapi_proc.is_none() {
            self.game_care.running = None;
        }
        if self.game_care.deferred.is_none()
            || self.is_fullscreen_or_modal_active()
            || self
                .toast_expires_at
                .is_some_and(|until| until > Instant::now())
        {
            return;
        }
        if let Some(v) = self.game_care.deferred.take() {
            if self.config.check_game_updates_on_start
                && should_remind(&self.config.last_game_notice, &v)
            {
                self.set_status(
                    format!("{} {v}", i18n::localize_str("Steam 已发布新版星露谷物语")),
                    false,
                );
                self.config.last_game_notice = v.to_string();
                self.config.save();
            }
        }
    }

    pub(super) fn render_game_care(&mut self, ui: &mut egui::Ui) {
        let care = &mut self.game_care;
        if self.paths.game_dir.is_none() {
            ui.label(i18n::localize_str("未设置游戏目录").as_ref());
            return;
        }
        if care.path.as_deref() != self.paths.game_dir.as_deref() {
            ui.ctx().request_repaint();
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let label = if care.pending.is_some() {
                "正在检查…"
            } else {
                "检查游戏更新"
            };
            if ui
                .add_enabled_ui(care.pending.is_none(), |ui| {
                    pixel_chip_button(ui, label, PixelBtnStyle::Green)
                })
                .inner
                .clicked()
            {
                care.begin(false);
                ui.ctx().request_repaint();
            }
            if toggle_switch(ui, self.config.check_game_updates_on_start).clicked() {
                self.config.check_game_updates_on_start = !self.config.check_game_updates_on_start;
                self.config.save();
            }
            ui.label(i18n::localize_str("启动时检查游戏更新（Steam）").as_ref());
        });
        if let Some((_, report)) = &care.result {
            ui.horizontal_wrapped(|ui| {
                if let Some(v) = &report.version {
                    ui.label(format!("{} {v}", i18n::localize_str("已安装版本")));
                } else {
                    ui.label(i18n::localize_str("无法确认版本").as_ref());
                }
                if let Some(v) = &report.newer {
                    ui.colored_label(
                        JUNIMO_LO,
                        format!("{} {v}", i18n::localize_str("Steam 已发布新版星露谷物语")),
                    );
                } else {
                    ui.label(i18n::localize_str("请在游戏平台查看更新").as_ref());
                }
                let help = match report.channel {
                    Store::Steam | Store::SteamBranch => Some(("Steam", STEAM_HELP)),
                    Store::Gog => Some(("GOG", GOG_HELP)),
                    Store::Unknown => None,
                };
                if let Some((platform, url)) = help {
                    if ui
                        .link(format!(
                            "{platform} · {}",
                            i18n::localize_str("文件修复指南")
                        ))
                        .clicked()
                    {
                        open_url_in_browser(url);
                    }
                }
            });
        }
        ui.small(
            i18n::localize_str("更新或修复前请退出游戏、备份存档并检查 SMAPI 兼容性。").as_ref(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    const NOW: u64 = 1781000000;
    const ACF: &str = r#""AppState"
{
    "appid"   "413150"
    "installdir"   "Stardew Valley"
    "buildid" "9999999999"
    "UserConfig"
    {
        "language" "english"
    }
}"#;
    fn news(title: &str) -> Value {
        json!({"appnews":{"appid":413150,"newsitems":[{
            "appid":413150,"feedname":"steam_community_announcements",
            "feed_type":1,"is_external_url":false,"date":NOW-10,"title":title}]}})
    }
    fn v(patch: u64) -> Version {
        Version::new(1, 6, patch)
    }
    #[test]
    fn only_recent_first_party_stable_announcements() {
        let accepted = "Stardew Valley 1.6.15 Patch now available";
        assert_eq!(announcement(&news(accepted).to_string(), NOW), Some(v(15)));
        for title in [
            "Stardew Valley 1.6.15 for mobile",
            "Stardew Valley 1.6.15 Preview now available",
            "Stardew Valley 1.6.15-beta Patch now available",
            "Stardew Valley 1.6.15 Patch coming soon",
            "Stardew Valley 1.6.15 Patch now available on Switch",
            "Stardew Valley 1.6.15 Patch Notes",
            "Stardew Valley 1.6.15 Patch now available for Android",
            "Stardew Valley 1.6.15.0 Patch now available",
            "Review: Stardew Valley 1.6.15 Patch now available",
        ] {
            assert_eq!(announcement(&news(title).to_string(), NOW), None, "{title}");
        }
        for (key, val) in [
            ("date", json!(NOW + 1)),
            ("date", json!(NOW - FRESH_FOR - 1)),
            ("feedname", json!("press")),
            ("feed_type", json!(0)),
            ("appid", json!(1)),
            ("is_external_url", json!(true)),
        ] {
            let mut item = news(accepted);
            item["appnews"]["newsitems"][0][key] = val;
            assert_eq!(announcement(&item.to_string(), NOW), None, "{key}");
        }
        assert!(announcement("not JSON", NOW).is_none());
        assert!(bounded("abcdef".as_bytes(), 5).is_none());
    }

    #[test]
    fn primary_launch_header_is_not_the_loader_version() {
        let header = "SMAPI 4.3.1 with Stardew Valley 1.6.15 build 24356 on Microsoft Windows 11";
        for prefix in ["[SMAPI] ", "[16:12:01 INFO SMAPI] "] {
            assert_eq!(
                header_version(&parse_log_line(&format!("{prefix}{header}"))),
                Some(v(15))
            );
        }
        assert!(
            header_version(&parse_log_line(&format!("[16:12:01 INFO Other] {header}"))).is_none()
        );
        assert!(header_version(&parse_log_line(&format!(
            "[SMAPI] {}",
            header.replace("1.6.15", "1.6.15-beta")
        )))
        .is_none());
        assert!(header_version(&parse_log_line(&format!(
            "[SMAPI] {}",
            header.replace("24356", "forty")
        )))
        .is_none());
    }

    #[test]
    fn local_game_only_fetches_for_eligible_steam_installs() {
        let root = std::env::temp_dir().join(format!(
            "junimo-care-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let library = root.join("steamapps");
        let dir = library.join("common/Stardew Valley");
        fs::create_dir_all(&dir).unwrap();
        let manifest = library.join("appmanifest_413150.acf");
        let deps = dir.join("Stardew Valley.deps.json");
        let dll = dir.join("Stardew Valley.dll");
        fs::write(&manifest, ACF).unwrap();
        let offline = || panic!("no Steam query permitted");
        assert_eq!(inspect(&dir, None, offline).version, None);
        fs::write(&dll, "fixture").unwrap();
        fs::write(
            dir.join("StardewModdingAPI.deps.json"),
            r#"{"SMAPI/4.3.1":{}}"#,
        )
        .unwrap();
        assert_eq!(inspect(&dir, None, offline).version, None);
        let package = json!({"runtimeTarget":{"name":"net6"},
            "libraries":{"Stardew Valley/1.6.12":{"type":"project"},"SMAPI/4.3.1":{"type":"package"}},
            "targets":{"net6":{"Stardew Valley/1.6.12":{"runtime":{"Stardew Valley.dll":{}}}}}});
        fs::write(&deps, package.to_string().replace("1.6.12", "1.0.0")).unwrap();
        assert_eq!(inspect(&dir, None, offline).version, None);
        fs::write(&deps, package.to_string()).unwrap();
        let current = inspect(&dir, None, || Some(v(15)));
        assert_eq!(
            current,
            Inspection {
                channel: Store::Steam,
                version: Some(v(12)),
                newer: Some(v(15))
            }
        );
        assert!(inspect(&dir, Some(v(15)), || Some(v(15))).newer.is_none());
        assert!(inspect(&dir, None, || None).newer.is_none());
        assert!(inspect(&dir, None, || Some(v(8))).newer.is_none());
        assert_eq!(store(&dir.join("Contents/MacOS")), Store::Steam);
        assert_eq!(
            store(&dir.join("Stardew Valley.app/Contents/MacOS")),
            Store::Steam
        );
        fs::write(&manifest, ACF.replace("language", "BetaKey")).unwrap();
        assert_eq!(inspect(&dir, None, offline).channel, Store::SteamBranch);
        for invalid in [
            ACF.replace("413150", "42"),
            ACF.replace("Stardew Valley", "Other"),
            ACF.trim_end_matches('}').to_owned(),
        ] {
            fs::write(&manifest, invalid).unwrap();
            assert_eq!(inspect(&dir, None, offline).channel, Store::Unknown);
        }
        fs::write(
            dir.join("goggame-345.info"),
            r#"{"gameId":"345","name":"Stardew Valley"}"#,
        )
        .unwrap();
        assert_eq!(inspect(&dir, None, offline).channel, Store::Gog);
        fs::write(&manifest, ACF).unwrap();
        assert_eq!(inspect(&dir, None, offline).channel, Store::Unknown);
        assert_eq!(fs::read_to_string(&dll).unwrap(), "fixture");
        assert_eq!(fs::read_to_string(&deps).unwrap(), package.to_string());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn background_notices_do_not_repeat_or_cross_installs() {
        let ctx = egui::Context::default();
        let a = Path::new("fixture-a");
        let b = Path::new("fixture-b");
        let mut care = GameCare::new(false);
        care.sync(Some(a), false, &ctx);
        assert!(care.pending.is_none());
        let queue = |auto| {
            let (tx, rx) = mpsc::channel();
            tx.send(Inspection {
                channel: Store::Steam,
                version: Some(v(13)),
                newer: Some(v(15)),
            })
            .unwrap();
            Pending {
                started: Instant::now(),
                auto,
                rx,
            }
        };
        care.pending = Some(queue(true));
        care.sync(Some(b), true, &ctx);
        assert!(care.result.is_none() && care.deferred.is_none());
        care.pending = Some(queue(true));
        care.sync(Some(b), false, &ctx);
        assert!(care.result.is_none() && care.deferred.is_none());
        care.pending = Some(queue(false));
        care.sync(Some(b), false, &ctx);
        assert!(care.result.is_some() && care.deferred.is_none());
        care.pending = Some(queue(true));
        care.sync(Some(b), true, &ctx);
        assert_eq!(care.deferred.take(), Some(v(15)));
        assert!(should_remind("", &v(15)));
        assert!(!should_remind("1.6.15", &v(15)));
        assert!(!should_remind("1.6.15", &v(14)));
        assert!(should_remind("1.6.15", &v(16)));
    }
}
