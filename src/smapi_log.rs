use crate::nexus::lookup_known_prereq_nexus_id;
use crate::updates::{compare_mod_versions, is_newer_mod_version};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Alert,
    Warn,
    Error,
}

#[derive(Debug, Clone)]
pub struct LogLine {
    pub level: LogLevel,
    pub source: String,
    pub message: String,
    pub raw: String,
    pub raw_lower: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertSeverity {
    Info,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoFix {
    None,
    UpdateSmapi,
    DisableMod(String),
    UpdateMod {
        mod_name: String,
        nexus_id: Option<u64>,
    },
    InstallDependency {
        dep_name: String,
        nexus_id: Option<u64>,
    },
    DeduplicateMod(String),
    FixPermissions,
    /// Reinstall the JunimoBox companion into the game folder and the active profile.
    RepairCompanion,
}

#[derive(Debug, Clone)]
pub struct SmartAlert {
    pub severity: AlertSeverity,
    pub mod_name: String,
    pub title: String,
    pub suggestion: String,
    pub fix: AutoFix,
    pub resolved: bool,
    pub raw: String,
}
impl SmartAlert {
    // The running game may report its old version after the user updated the
    // library. Resolve only update notices, never actual compatibility errors.
    pub(crate) fn resolve_installed_update(&mut self, mods: &[crate::mods::ModEntry]) {
        if self.resolved || self.severity != AlertSeverity::Warning {
            return;
        }
        let AutoFix::UpdateMod { mod_name, .. } = &self.fix else { return };
        let Some((_, _, latest)) = mod_update_line(&self.raw) else { return };
        let nexus_id = extract_nexus_id_from_url(&self.raw);
        let mut matching = mods.iter().filter(|m| {
            m.name.eq_ignore_ascii_case(mod_name)
                && !m.nexus_id.zip(nexus_id).is_some_and(|(a, b)| a != b)
        });
        if let Some(m) = matching.next() {
            if matching.next().is_none() && compare_mod_versions(latest, &m.version).is_some_and(|ord| !ord.is_gt()) {
                self.resolved = true;
            }
        }
    }

    /// Returns (category_badge, plain_explanation, step_by_step_fix) for the interactive error modal.
    pub fn plain_diagnosis(&self) -> (&'static str, String, Vec<String>) {
        let en = !crate::i18n::active_lang().is_chinese();
        match &self.fix {
            AutoFix::InstallDependency { dep_name, .. } => {
                if en {
                    (
                        "Missing Dependency",
                        format!("{} cannot load because its required framework '{}' is missing or disabled.", self.mod_name, dep_name),
                        vec![
                            format!("Click 'Auto-Fix Now' below to download & install {} directly.", dep_name),
                            "If you already have it in your Mod Library, make sure it is toggled ON.".into(),
                            "Restart Stardew Valley through SMAPI to verify.".into(),
                        ],
                    )
                } else {
                    (
                        "缺失前置模组",
                        format!("模组「{}」依赖前置框架「{}」，但当前未安装或未启用，所以 SMAPI 跳过了它。", self.mod_name, dep_name),
                        vec![
                            format!("点击下方「一键自动修复」直接前往或安装「{}」。", dep_name),
                            "如果 MOD 库中已存在该前置模组，请确认它的开关已打开。".into(),
                            "重新通过 SMAPI 启动游戏即可生效。".into(),
                        ],
                    )
                }
            }
            AutoFix::UpdateSmapi => {
                if en {
                    (
                        "Outdated SMAPI",
                        "One or more mods require a newer SMAPI version than the one currently installed.".into(),
                        vec![
                            "Close Stardew Valley first if it is running.".into(),
                            "Click 'Auto-Fix Now' to install the latest SMAPI automatically.".into(),
                        ],
                    )
                } else {
                    (
                        "SMAPI 版本过旧",
                        "部分模组需要更新版本的 SMAPI 才能加载，当前 SMAPI 版本偏低。".into(),
                        vec![
                            "先关闭正在运行的星露谷物语窗口。".into(),
                            "点击下方「一键自动修复」自动下载并升级到最新版 SMAPI。".into(),
                        ],
                    )
                }
            }
            AutoFix::UpdateMod { mod_name, .. } => {
                if en {
                    (
                        "Mod Needs Update",
                        format!("'{}' is incompatible with the current Stardew Valley / SMAPI version.", mod_name),
                        vec![
                            "Click 'Auto-Fix Now' to open or fetch the latest compatible release.".into(),
                            "Keep old version backup enabled in case you need to roll back.".into(),
                        ],
                    )
                } else {
                    (
                        "模组需要更新",
                        format!("模组「{}」与当前星露谷或 SMAPI 版本不兼容，需要更新到新版。", mod_name),
                        vec![
                            "点击下方「一键自动修复」前往 Nexus 获取最新版本。".into(),
                            "如暂无更新，可在 MOD 库中暂时关闭该模组以避免启动报错。".into(),
                        ],
                    )
                }
            }
            AutoFix::DeduplicateMod(name) => {
                if en {
                    (
                        "Duplicate Mod",
                        format!("Multiple copies of '{}' were found in Mods/, causing SMAPI to skip both.", name),
                        vec![
                            "Click 'Auto-Fix Now' to automatically keep the newest copy and remove duplicates.".into(),
                        ],
                    )
                } else {
                    (
                        "重复安装冲突",
                        format!("Mods 目录中存在多份「{}」，SMAPI 为防冲突已全部跳过。", name),
                        vec![
                            "点击下方「一键自动修复」自动保留最新版本并清理重复文件夹。".into(),
                        ],
                    )
                }
            }
            AutoFix::FixPermissions => {
                if en {
                    (
                        "Permission / Quarantine",
                        "macOS Gatekeeper quarantine or file permissions blocked a mod DLL from loading.".into(),
                        vec![
                            "Click 'Auto-Fix Now' to clear macOS quarantine attributes automatically.".into(),
                            "Relaunch the game through SMAPI.".into(),
                        ],
                    )
                } else {
                    (
                        "系统权限拦截",
                        "系统隔离属性或文件权限阻止了模组 DLL 的正常加载。".into(),
                        vec![
                            "点击下方「一键自动修复」自动解除隔离属性并修复权限。".into(),
                            "完成后重新启动游戏即可。".into(),
                        ],
                    )
                }
            }
            AutoFix::RepairCompanion => {
                if en {
                    (
                        "Companion Gateway",
                        "JunimoBox.Companion failed to start or connect on localhost:24649.".into(),
                        vec![
                            "Click 'Auto-Fix Now' to reinstall JunimoBox.Companion cleanly.".into(),
                            "Restart the game so SMAPI loads the refreshed Companion DLL.".into(),
                        ],
                    )
                } else {
                    (
                        "伴生模组异常",
                        "伴生模组（JunimoBox.Companion）未正常加载或本地网关 24649 端口未就绪。".into(),
                        vec![
                            "点击下方「一键自动修复」重新安装伴生模组文件。".into(),
                            "重新启动游戏，待主界面加载完成后即可自动连接。".into(),
                        ],
                    )
                }
            }
            AutoFix::DisableMod(name) => {
                if en {
                    (
                        "Broken Mod",
                        format!("'{}' threw a runtime error or failed to load cleanly.", name),
                        vec![
                            "Click 'Auto-Fix Now' to safely disable this mod so the rest of your pack runs smoothly.".into(),
                            "Check Nexus Mods for a 1.6-compatible update later.".into(),
                        ],
                    )
                } else {
                    (
                        "模组运行报错",
                        format!("模组「{}」在加载或运行期间抛出异常。", name),
                        vec![
                            "点击下方「一键自动修复」先安全停用该模组，保障游戏稳定运行。".into(),
                            "随后可在 MOD 库检查更新或查看依赖关系。".into(),
                        ],
                    )
                }
            }
            AutoFix::None => {
                let expl = if !self.suggestion.trim().is_empty() {
                    self.suggestion.clone()
                } else if en {
                    format!("SMAPI reported an issue from {}: {}", self.mod_name, self.title)
                } else {
                    format!("SMAPI 检测到来自「{}」的异常：{}", self.mod_name, self.title)
                };
                let steps = if en {
                    vec![
                        "Open the SMAPI Terminal to inspect surrounding log lines.".into(),
                        "Check Mod Library for missing dependencies or outdated mods.".into(),
                    ]
                } else {
                    vec![
                        "点击首页「SMAPI 终端」查看上下文完整日志。".into(),
                        "在 MOD 库中检查该模组是否有缺失前置或可更新版本。".into(),
                    ]
                };
                (if en { "SMAPI Alert" } else { "运行诊断" }, expl, steps)
            }
        }
    }
}


#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct ActiveModItem {
    pub name: String,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct SkippedModItem {
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Default, Clone)]
pub struct RuntimeModStatus {
    pub expected_loaded_count: Option<usize>,
    pub active_mods: Vec<ActiveModItem>,
    pub skipped_mods: Vec<SkippedModItem>,
    pub game_ready: bool,
    section: ParseSection,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum ParseSection {
    #[default]
    None,
    LoadedMods,
    LoadedPacks,
    SkippedMods,
    Updates,
}

impl RuntimeModStatus {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn ingest(&mut self, line: &LogLine) -> Option<SmartAlert> {
        let msg = line.message.trim();
        let lower = msg.to_lowercase();

        if lower.starts_with("loaded ") && lower.contains(" mods:") {
            self.section = ParseSection::LoadedMods;
            self.expected_loaded_count = msg
                .split_whitespace()
                .nth(1)
                .and_then(|n| n.parse::<usize>().ok());
            return translate_alert(line);
        }
        if lower.starts_with("loaded ") && lower.contains(" content packs:") {
            self.section = ParseSection::LoadedPacks;
            return None;
        }
        if lower == "skipped mods" || lower.starts_with("skipped mods:") {
            self.section = ParseSection::SkippedMods;
            return None;
        }
        if lower.starts_with("you can update ") && lower.contains(" mod") {
            self.section = ParseSection::Updates;
            return translate_alert(line);
        }
        if lower.contains("type 'help' for help") {
            self.section = ParseSection::None;
            self.game_ready = true;
            return translate_alert(line);
        }

        // Indented list items belong to the active SMAPI section
        let is_indented = line.message.starts_with("   ") || line.message.starts_with('\t');
        if is_indented && !msg.is_empty() {
            match self.section {
                ParseSection::LoadedMods | ParseSection::LoadedPacks => {
                    if !lower.starts_with("these ") && !lower.starts_with("you can ") {
                        let (name, detail) = split_loaded_mod_line(msg);
                        if !name.is_empty()
                            && !self.active_mods.iter().any(|m| m.name == name)
                        {
                            self.active_mods.push(ActiveModItem { name, detail });
                        }
                    }
                    return None;
                }
                ParseSection::SkippedMods => {
                    if msg.starts_with('-') {
                        let clean = msg.trim_start_matches(['-', ' ']);
                        let (name, reason) = match clean.split_once(" because ") {
                            Some((n, r)) => (strip_trailing_version(n), r.to_string()),
                            None => (strip_trailing_version(clean), clean.to_string()),
                        };
                        if !name.is_empty()
                            && !self.skipped_mods.iter().any(|m| m.name == name)
                        {
                            self.skipped_mods.push(SkippedModItem { name, reason });
                        }
                    }
                    return translate_alert(line);
                }
                ParseSection::Updates => {
                    let (name, installed, latest) = mod_update_line(msg)?;
                    if !is_newer_mod_version(latest, installed) {
                        return None;
                    }
                    return Some(SmartAlert {
                        severity: AlertSeverity::Warning,
                        mod_name: name.to_owned(),
                        title: format!("「{name}」有新版本可更新"),
                        suggestion: "点击右侧按钮即可通过 Nexus 一键更新。".into(),
                        fix: AutoFix::UpdateMod {
                            mod_name: name.to_owned(),
                            nexus_id: extract_nexus_id_from_url(msg),
                        },
                        resolved: false,
                        raw: line.raw.clone(),
                    });
                }
                ParseSection::None => {}
            }
        } else if !msg.is_empty() && !lower.starts_with("these mods ") {
            self.section = ParseSection::None;
        }

        translate_alert(line)
    }

}

pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            for next in chars.by_ref() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else if c != '\r' {
            out.push(c);
        }
    }
    out
}

pub fn parse_log_line(raw_line: &str) -> LogLine {
    let clean = strip_ansi(raw_line);
    let trimmed = clean.trim_end();

    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some(end_bracket) = rest.find(']') {
            let header = &rest[..end_bracket];
            let message = rest[end_bracket + 1..].trim_start_matches(' ');
            // Keep leading indentation after the single space separating `]` and message
            let preserved = rest[end_bracket + 1..]
                .strip_prefix(' ')
                .unwrap_or(message)
                .to_string();
            let mut parts = header.split_whitespace();
            let _time = parts.next().unwrap_or("");
            let level = match parts.next().unwrap_or("") {
                "TRACE" => LogLevel::Trace,
                "DEBUG" => LogLevel::Debug,
                "ALERT" => LogLevel::Alert,
                "WARN" => LogLevel::Warn,
                "ERROR" => LogLevel::Error,
                _ => LogLevel::Info,
            };
            let source = parts.collect::<Vec<_>>().join(" ");
            return LogLine {
                level,
                source,
                message: preserved,
                raw_lower: trimmed.to_lowercase(),
                raw: trimmed.to_string(),
            };
        }
    }

    let lower = trimmed.to_lowercase();
    let level = if lower.contains("error") || lower.contains("exception") {
        LogLevel::Error
    } else if lower.contains("warn") {
        LogLevel::Warn
    } else {
        LogLevel::Info
    };

    LogLine {
        level,
        source: String::new(),
        message: trimmed.to_string(),
        raw: trimmed.to_string(),
        raw_lower: lower,
    }
}

pub fn translate_alert(line: &LogLine) -> Option<SmartAlert> {
    let msg = line.message.trim();
    if msg.is_empty() {
        return None;
    }
    let lower = msg.to_lowercase();
    let src = if line.source.is_empty() {
        "SMAPI".to_string()
    } else {
        line.source.clone()
    };

    if lower.starts_with("smapi ") && lower.contains("with stardew valley") {
        let ver = msg.split_whitespace().nth(1).unwrap_or("");
        return Some(SmartAlert {
            severity: AlertSeverity::Info,
            mod_name: "SMAPI".into(),
            title: format!("SMAPI {ver} 已启动，正在载入星露谷物语"),
            suggestion: "自动托管中，稍候片刻即可进入农场。".into(),
            fix: AutoFix::None,
            resolved: false,
            raw: line.raw.clone(),
        });
    }

    if lower.starts_with("loaded ") && lower.contains(" mods:") {
        let count = msg.split_whitespace().nth(1).unwrap_or("0");
        return Some(SmartAlert {
            severity: AlertSeverity::Info,
            mod_name: "SMAPI".into(),
            title: format!("成功加载 {count} 个模组"),
            suggestion: "可在上方「MOD 运行状态面板」查看完整已激活列表。".into(),
            fix: AutoFix::None,
            resolved: false,
            raw: line.raw.clone(),
        });
    }

    if lower.contains("type 'help' for help") {
        return Some(SmartAlert {
            severity: AlertSeverity::Info,
            mod_name: "SMAPI".into(),
            title: "游戏控制台已就绪".into(),
            suggestion: "可直接游玩，或在下方输入框发送 SMAPI 指令。".into(),
            fix: AutoFix::None,
            resolved: false,
            raw: line.raw.clone(),
        });
    }

    if lower.contains("a new version of smapi is available") || lower.contains("you can update smapi")
    {
        return Some(SmartAlert {
            severity: AlertSeverity::Warning,
            mod_name: "SMAPI".into(),
            title: "检测到 SMAPI 有新版本可用".into(),
            suggestion: "点击右侧按钮即可全自动下载并更新 SMAPI。".into(),
            fix: AutoFix::UpdateSmapi,
            resolved: false,
            raw: line.raw.clone(),
        });
    }

    if lower.contains("requires mods which aren't installed")
        || lower.contains("requires a newer version of")
    {
        let mod_name = extract_leading_mod(msg).unwrap_or_else(|| src.clone());
        let dep_name = extract_parenthesized(msg).unwrap_or_else(|| "所需前置模组".into());
        let nexus_id = lookup_known_prereq_nexus_id(&dep_name);
        return Some(SmartAlert {
            severity: AlertSeverity::Error,
            mod_name: mod_name.clone(),
            title: format!("「{mod_name}」缺少前置：{dep_name}"),
            suggestion: "点击右侧「一键去装前置」，在网页点 Mod Manager Download 即可自动装回。".into(),
            fix: AutoFix::InstallDependency { dep_name, nexus_id },
            resolved: false,
            raw: line.raw.clone(),
        });
    }

    if lower.contains("no longer compatible") || lower.contains("not compatible") {
        let mod_name = extract_leading_mod(msg).unwrap_or_else(|| src.clone());
        let nexus_id = extract_nexus_id_from_url(msg);
        return Some(SmartAlert {
            severity: AlertSeverity::Error,
            mod_name: mod_name.clone(),
            title: format!("「{mod_name}」版本过旧，与当前游戏不兼容"),
            suggestion: "支持直接一键更新到最新版，或点击「一键自动修复」先安全禁用。".into(),
            fix: AutoFix::UpdateMod { mod_name, nexus_id },
            resolved: false,
            raw: line.raw.clone(),
        });
    }

    if lower.contains("multiple copies of this mod") {
        let mod_name = extract_leading_mod(msg).unwrap_or_else(|| src.clone());
        return Some(SmartAlert {
            severity: AlertSeverity::Error,
            mod_name: mod_name.clone(),
            title: format!("检测到重复安装了「{mod_name}」"),
            suggestion: "点击右侧按钮可自动保留最新版本并禁用多余旧副本。".into(),
            fix: AutoFix::DeduplicateMod(mod_name),
            resolved: false,
            raw: line.raw.clone(),
        });
    }

    if lower.contains("manifest.json")
        && (lower.contains("invalid")
            || lower.contains("couldn't be parsed")
            || lower.contains("missing"))
    {
        let mod_name = extract_leading_mod(msg).unwrap_or_else(|| src.clone());
        return Some(SmartAlert {
            severity: AlertSeverity::Error,
            mod_name: mod_name.clone(),
            title: format!("「{mod_name}」的配置文件 manifest.json 损坏"),
            suggestion: "点击右侧按钮可先自动禁用此损坏模组，避免影响其他 Mod 启动。".into(),
            fix: AutoFix::DisableMod(mod_name),
            resolved: false,
            raw: line.raw.clone(),
        });
    }

    if lower.contains("cannot be opened because the developer cannot be verified")
        || lower.contains("permission denied")
    {
        return Some(SmartAlert {
            severity: AlertSeverity::Error,
            mod_name: "macOS 安全权限".into(),
            title: "macOS 安全策略拦截了执行权限".into(),
            suggestion: "点击右侧按钮可自动清除目录隔离属性（xattr）。".into(),
            fix: AutoFix::FixPermissions,
            resolved: false,
            raw: line.raw.clone(),
        });
    }

    if line.level == LogLevel::Error
        && (lower.contains("an error occurred")
            || lower.contains("exception")
            || lower.contains("failed"))
    {
        return Some(SmartAlert {
            severity: AlertSeverity::Error,
            mod_name: src.clone(),
            title: format!("「{src}」运行时发生报错"),
            suggestion: "若导致游戏闪退，可点击右侧按钮一键安全禁用此模组排查。".into(),
            fix: if src != "SMAPI" && src != "game" {
                AutoFix::DisableMod(src.clone())
            } else {
                AutoFix::None
            },
            resolved: false,
            raw: line.raw.clone(),
        });
    }

    None
}

// "Mod Name 1.0 -> 1.2: https://..." (including GitHub and Nexus links).
fn mod_update_line(msg: &str) -> Option<(&str, &str, &str)> {
    let (left, right) = msg.split_once("->")?;
    let (name, installed) = left.trim().rsplit_once(char::is_whitespace)?;
    let latest = right.split_once(':').map_or(right, |(v, _)| v).trim();
    let name = name.trim();
    (!name.is_empty()).then_some((name, installed, latest))
}

fn split_loaded_mod_line(msg: &str) -> (String, String) {
    if let Some((left, right)) = msg.split_once(" by ") {
        let name = strip_trailing_version(left);
        let detail = right.split('|').next().unwrap_or(right).trim().to_string();
        (name, format!("by {detail}"))
    } else {
        (strip_trailing_version(msg), String::new())
    }
}

fn strip_trailing_version(s: &str) -> String {
    let parts: Vec<&str> = s.split_whitespace().collect();
    if parts.len() >= 2
        && parts
            .last()
            .map(|p| p.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false))
            .unwrap_or(false)
    {
        parts[..parts.len() - 1].join(" ")
    } else {
        s.trim().to_string()
    }
}

fn extract_leading_mod(msg: &str) -> Option<String> {
    let trimmed = msg.trim_start_matches(['-', ' ', '*']);
    let end = trimmed.find(" because ").or_else(|| trimmed.find(':'))?;
    let name = strip_trailing_version(&trimmed[..end]);
    if !name.is_empty() && name.len() <= 64 {
        Some(name)
    } else {
        None
    }
}

fn extract_parenthesized(msg: &str) -> Option<String> {
    let start = msg.rfind('(')?;
    let end = msg[start + 1..].find(')')?;
    let inner = msg[start + 1..start + 1 + end].trim();
    if !inner.is_empty() {
        Some(inner.to_string())
    } else {
        None
    }
}

fn extract_nexus_id_from_url(msg: &str) -> Option<u64> {
    let marker = "nexusmods.com/stardewvalley/mods/";
    let lower = msg.to_lowercase();
    let idx = lower.find(marker)?;
    let rest = &lower[idx + marker.len()..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok()
}


#[derive(Debug, Clone, Default)]
pub struct SmapiHealthSummary {
    pub active_count: usize,
    pub warning_count: usize,
    pub error_or_skipped_count: usize,
    pub health_score: u8,
    pub headline: String,
}

pub fn summarize_smapi_health(
    status: &RuntimeModStatus,
    alerts: &[SmartAlert],
) -> SmapiHealthSummary {
    let active_count = status.active_mods.len();
    let skipped = status.skipped_mods.len();
    let unresolved_err = alerts
        .iter()
        .filter(|a| !a.resolved && a.severity == AlertSeverity::Error)
        .count();
    let unresolved_warn = alerts
        .iter()
        .filter(|a| !a.resolved && a.severity == AlertSeverity::Warning)
        .count();
    let error_or_skipped_count = skipped.max(unresolved_err);
    let penalty = (error_or_skipped_count * 18 + unresolved_warn * 5).min(95);
    let health_score = (100usize.saturating_sub(penalty)) as u8;
    let headline = if error_or_skipped_count > 0 {
        format!("发现 {error_or_skipped_count} 项严重异常或跳过 Mod，建议优先点击下方一键解决")
    } else if unresolved_warn > 0 {
        format!("运行正常，但有 {unresolved_warn} 项待关注提醒（如可更新或轻度警告）")
    } else if active_count > 0 {
        format!("SMAPI 状态极佳：已稳定加载 {active_count} 个 Mod，零错误零跳过")
    } else {
        "启动游戏后将在此实时可视化解读 SMAPI 加载健康度与可疑错误".to_string()
    };
    SmapiHealthSummary {
        active_count,
        warning_count: unresolved_warn,
        error_or_skipped_count,
        health_score,
        headline,
    }
}


#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct WebLogParseResult {
    pub source_url: String,
    pub total_lines: usize,
    pub status: RuntimeModStatus,
    pub alerts: Vec<SmartAlert>,
    pub summary: SmapiHealthSummary,
    pub raw_preview: String,
}

/// Normalizes a `https://smapi.io/log/<id>` URL or raw log ID into the raw download endpoint.
pub fn normalize_smapi_log_raw_url(input: &str) -> Result<String, String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("请输入 smapi.io/log/ 链接或日志 ID".into());
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let base = trimmed.split('?').next().unwrap_or(trimmed).trim_end_matches('/');
        let lower = base.to_lowercase();
        let after = lower
            .strip_prefix("https://smapi.io/log/")
            .or_else(|| lower.strip_prefix("http://smapi.io/log/"))
            .or_else(|| lower.strip_prefix("https://www.smapi.io/log/"))
            .or_else(|| lower.strip_prefix("http://www.smapi.io/log/"));
        let Some(id_part) = after else {
            return Err("链接必须是 https://smapi.io/log/<id> 格式".into());
        };
        if id_part.is_empty() || id_part.contains('/') {
            return Err("链接必须是 https://smapi.io/log/<id> 格式".into());
        }
        return Ok(format!("https://smapi.io/log/{id_part}?format=RawDownload"));
    }
    let clean_id: String = trimmed
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    if clean_id.len() < 6 {
        return Err("无效的 SMAPI 日志 ID".into());
    }
    Ok(format!("https://smapi.io/log/{clean_id}?format=RawDownload"))
}

/// Parses a full SMAPI log text (local or downloaded from smapi.io) into structured health, mods, and alerts.
pub fn parse_full_smapi_log_text(source_url: String, raw_text: &str) -> WebLogParseResult {
    let mut status = RuntimeModStatus::default();
    let mut alerts = Vec::new();
    let mut seen_alerts: std::collections::HashSet<(String, String)> =
        std::collections::HashSet::new();
    let mut total_lines = 0usize;
    let mut preview_lines = Vec::new();

    for line in raw_text.lines() {
        total_lines += 1;
        if preview_lines.len() < 60 {
            preview_lines.push(line);
        }
        let parsed = parse_log_line(line);
        if let Some(alert) = status.ingest(&parsed) {
            if seen_alerts.insert((alert.title.clone(), alert.mod_name.clone())) {
                alerts.push(alert);
            }
        }
    }

    let summary = summarize_smapi_health(&status, &alerts);
    WebLogParseResult {
        source_url,
        total_lines,
        status,
        alerts,
        summary,
        raw_preview: preview_lines.join("
"),
    }
}

/// Spawns a background thread to fetch & parse a SMAPI Web Log (`smapi.io/log/<id>`).
pub fn spawn_fetch_smapi_web_log(
    url_or_id: String,
) -> std::sync::mpsc::Receiver<Result<WebLogParseResult, String>> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let res = (|| -> Result<WebLogParseResult, String> {
            let raw_url = normalize_smapi_log_raw_url(&url_or_id)?;
            let resp = ureq::get(&raw_url)
                .set("User-Agent", concat!("JunimoBox/", env!("CARGO_PKG_VERSION")))
                .timeout(std::time::Duration::from_secs(18))
                .call()
                .map_err(|e| format!("拉取 SMAPI 网页日志失败: {e}"))?;
            let body = resp
                .into_string()
                .map_err(|e| format!("读取日志内容失败: {e}"))?;
            if body.trim().is_empty() {
                return Err("返回日志为空，请检查链接或日志是否已过期".into());
            }
            if body.trim_start().starts_with("<!DOCTYPE html") || body.trim_start().starts_with("<html") {
                return Err("未能获取纯文本日志，请确认 smapi.io/log/ 链接有效".into());
            }
            Ok(parse_full_smapi_log_text(url_or_id.trim().to_string(), &body))
        })();
        let _ = tx.send(res);
    });
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tracks_active_and_skipped_mods_and_generates_autofix() {
        let mut status = RuntimeModStatus::default();
        status.ingest(&parse_log_line("[22:10:01 INFO SMAPI] Loaded 2 mods:"));
        status.ingest(&parse_log_line(
            "[22:10:01 INFO SMAPI]    Content Patcher 2.4.0 by Pathoschild | Loads content packs.",
        ));
        status.ingest(&parse_log_line(
            "[22:10:01 INFO SMAPI]    SpaceCore 1.25.0 by spacechase0 | Framework.",
        ));
        status.ingest(&parse_log_line("[22:10:02 ERROR SMAPI] Skipped mods"));
        let alert = status
            .ingest(&parse_log_line(
                "[22:10:02 ERROR SMAPI]    - OldMod 1.0.0 because it's no longer compatible. Please check for a new version at https://www.nexusmods.com/stardewvalley/mods/5098",
            ))
            .expect("should emit incompatible alert");

        assert_eq!(status.active_mods.len(), 2);
        assert_eq!(status.skipped_mods.len(), 1);
        assert!(!status.skipped_mods.is_empty());
        assert_eq!(
            alert.fix,
            AutoFix::UpdateMod {
                mod_name: "OldMod".into(),
                nexus_id: Some(5098)
            }
        );
    }

    #[test]
    fn parses_mod_update_list_with_nexus_id() {
        let mut status = RuntimeModStatus::default();
        status.ingest(&parse_log_line("[22:10:14 ALERT SMAPI] You can update 1 mod:"));
        let alert = status
            .ingest(&parse_log_line(
                "[22:10:14 ALERT SMAPI]    Content Patcher 2.3.0 -> 2.4.0: https://www.nexusmods.com/stardewvalley/mods/1915",
            ))
            .expect("should emit per-mod update alert");
        assert_eq!(
            alert.fix,
            AutoFix::UpdateMod {
                mod_name: "Content Patcher".into(),
                nexus_id: Some(1915)
            }
        );
    }

    #[test]
    fn normalizes_and_parses_smapi_web_log_url() {
        let url = normalize_smapi_log_raw_url("https://smapi.io/log/abc123def456").unwrap();
        assert_eq!(url, "https://smapi.io/log/abc123def456?format=RawDownload");
        let id_url = normalize_smapi_log_raw_url("abc123def456").unwrap();
        assert_eq!(id_url, "https://smapi.io/log/abc123def456?format=RawDownload");

        let sample = "[10:00:01 INFO SMAPI] Loaded 1 mods:
[10:00:01 INFO SMAPI]    Content Patcher 2.4.0 by Pathoschild | ok
[10:00:02 ERROR SMAPI] Skipped mods
[10:00:02 ERROR SMAPI]    - BrokenMod 1.0 because it's no longer compatible.";
        let parsed = parse_full_smapi_log_text(url, sample);
        assert_eq!(parsed.status.active_mods.len(), 1);
        assert_eq!(parsed.status.skipped_mods.len(), 1);
        assert!(parsed.summary.health_score < 100);
    }

    #[test]
    fn generates_plain_diagnosis_for_autofix_alerts() {
        let alert = SmartAlert {
            severity: AlertSeverity::Error,
            mod_name: "SVE".into(),
            title: "缺少前置 Content Patcher".into(),
            suggestion: String::new(),
            fix: AutoFix::InstallDependency {
                dep_name: "Content Patcher".into(),
                nexus_id: Some(1915),
            },
            resolved: false,
            raw: "[SMAPI] Skipped SVE".into(),
        };
        let (badge, expl, steps) = alert.plain_diagnosis();
        assert!(!badge.is_empty());
        assert!(expl.contains("Content Patcher"));
        assert!(!steps.is_empty());
    }

    #[test]
    fn utf8_nexus_url_does_not_panic() {
        assert_eq!(
            extract_nexus_id_from_url("中文前缀 https://www.nexusmods.com/stardewvalley/mods/1915 中文后缀"),
            Some(1915)
        );
        assert_eq!(extract_nexus_id_from_url("https://evil.example/stardewvalley/mods/1915"), None);
    }
}
