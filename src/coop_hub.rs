//! Co-op Hub 2.0: shared farm task/bundle board (LWW CRDT), multi-player save progress &
//! JunimoBOX panel sharing, god-mode/cheat mod integrity auditing, saved co-op presets,
//! favorite online peers, and direct invite signaling state.

use crate::config::{atomic_write_private, AppConfig};
use crate::p2p::{CoopInviteEvent, CoopInvitePacket, CoopInvitePacketKind, P2pRole, PeerHandshakeSnapshot};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

static ID_SEQ: AtomicU64 = AtomicU64::new(1);

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub fn make_unique_id(prefix: &str) -> String {
    let seq = ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{prefix}-{}-{seq}", now_ms())
}

// ============================================================================
// Wire Protocol (multiplexed over encrypted CoopSessionCipher AEAD tunnel)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CoopHubMessage {
    TaskUpsert(FarmTaskItem),
    TaskDelete {
        id: String,
        updated_at_ms: u64,
        by: String,
    },
    TaskBoardSync(Vec<FarmTaskItem>),
    PeerPanelUpdate(PeerSharedPanel),
    IntegrityReport(PeerIntegrityReport),
    ShoppingCheckSync {
        item_key: String,
        checked: bool,
        by: String,
        updated_at_ms: u64,
    },
    RequestFullSync,
    /// Only a room host may relay another authenticated member's updates.
    RoomRelay { member_id: String, message: Box<CoopHubMessage> },
    RoomMemberLeft { member_id: String },
    IntegrityHidden,
    IntegrityWithdrawn { updated_at_ms: u64 },
    /// Feature availability only. This never carries participant consent.
    RoomSharedInfo { enabled: bool },
    RoomSharedPanel(PeerSharedPanel),
    RoomIntegrityReport(PeerIntegrityReport),
    /// An admitted host confirms opening the co-op save. No executable, path or
    /// arguments are accepted; only the recipient controls its own game.
    RoomStartRequested { sequence: u64 },
    /// Receipt of a direct start notice only, never consent or a game state.
    RoomStartReceived { sequence: u64 },
}

impl CoopHubMessage {
    pub fn encode(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(self).map_err(|e| format!("序列化联机协作消息失败: {e}"))
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        serde_json::from_slice(bytes).map_err(|e| format!("解析联机协作消息失败: {e}"))
    }
}

// ============================================================================
// 1) Shared "Today's Chores & Bundle Assignments" (LWW CRDT)
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TaskCategory {
    DailyChore,
    BundleTurnIn,
    SpecialOrder,
    ResourceRun,
}

impl TaskCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::DailyChore => "今日日常",
            Self::BundleTurnIn => "献祭分配",
            Self::SpecialOrder => "特别任务",
            Self::ResourceRun => "资源采集",
        }
    }

    pub fn all() -> &'static [Self] {
        &[
            Self::DailyChore,
            Self::BundleTurnIn,
            Self::SpecialOrder,
            Self::ResourceRun,
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FarmTaskItem {
    pub id: String,
    pub title: String,
    pub category: TaskCategory,
    pub assignee: Option<String>,
    pub done: bool,
    pub note: String,
    pub updated_at_ms: u64,
    pub updated_by: String,
    #[serde(default)]
    pub deleted: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FarmTaskBoard {
    pub tasks: Vec<FarmTaskItem>,
}

impl FarmTaskBoard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns all non-deleted tasks sorted by undone-first, category, then title.
    pub fn active_tasks(&self) -> Vec<&FarmTaskItem> {
        let mut items: Vec<&FarmTaskItem> = self.tasks.iter().filter(|t| !t.deleted).collect();
        items.sort_by(|a, b| {
            a.done
                .cmp(&b.done)
                .then_with(|| (a.category as u8).cmp(&(b.category as u8)))
                .then_with(|| a.title.cmp(&b.title))
        });
        items
    }

    pub fn active_counts(&self) -> (usize, usize) {
        let mut done = 0usize;
        let mut total = 0usize;
        for t in &self.tasks {
            if !t.deleted {
                total += 1;
                if t.done {
                    done += 1;
                }
            }
        }
        (done, total)
    }

    /// Last-Write-Wins CRDT merge for a single task item.
    /// Deterministic tie-breaker when timestamps match: lexicographically greater `updated_by`.
    pub fn merge_task(&mut self, incoming: FarmTaskItem) -> bool {
        if let Some(existing) = self.tasks.iter_mut().find(|t| t.id == incoming.id) {
            let incoming_wins = incoming.updated_at_ms > existing.updated_at_ms
                || (incoming.updated_at_ms == existing.updated_at_ms
                    && incoming.updated_by > existing.updated_by);
            if incoming_wins {
                *existing = incoming;
                return true;
            }
            false
        } else {
            self.tasks.push(incoming);
            true
        }
    }

    /// Last-Write-Wins CRDT merge for an entire task board snapshot.
    pub fn merge_board(&mut self, incoming: Vec<FarmTaskItem>) -> usize {
        let mut applied = 0usize;
        for item in incoming {
            if self.merge_task(item) {
                applied += 1;
            }
        }
        applied
    }

    /// Applies a tombstone delete with LWW conflict resolution.
    pub fn apply_delete(&mut self, id: &str, updated_at_ms: u64, by: &str) -> bool {
        if let Some(existing) = self.tasks.iter_mut().find(|t| t.id == id) {
            let incoming_wins = updated_at_ms > existing.updated_at_ms
                || (updated_at_ms == existing.updated_at_ms && by > existing.updated_by.as_str());
            if incoming_wins {
                existing.deleted = true;
                existing.updated_at_ms = updated_at_ms;
                existing.updated_by = by.to_string();
                return true;
            }
            false
        } else {
            self.tasks.push(FarmTaskItem {
                id: id.to_string(),
                title: String::new(),
                category: TaskCategory::DailyChore,
                assignee: None,
                done: false,
                note: String::new(),
                updated_at_ms,
                updated_by: by.to_string(),
                deleted: true,
            });
            true
        }
    }

    pub fn create_task(
        &mut self,
        title: String,
        category: TaskCategory,
        assignee: Option<String>,
        note: String,
        by: &str,
    ) -> FarmTaskItem {
        let item = FarmTaskItem {
            id: make_unique_id("task"),
            title: title.trim().to_string(),
            category,
            assignee: assignee
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            done: false,
            note: note.trim().to_string(),
            updated_at_ms: now_ms(),
            updated_by: by.to_string(),
            deleted: false,
        };
        self.tasks.push(item.clone());
        item
    }

    pub fn toggle_done(&mut self, id: &str, by: &str) -> Option<FarmTaskItem> {
        let t = self.tasks.iter_mut().find(|t| t.id == id && !t.deleted)?;
        t.done = !t.done;
        t.updated_at_ms = now_ms().max(t.updated_at_ms.saturating_add(1));
        t.updated_by = by.to_string();
        Some(t.clone())
    }

    pub fn set_assignee(
        &mut self,
        id: &str,
        assignee: Option<String>,
        by: &str,
    ) -> Option<FarmTaskItem> {
        let t = self.tasks.iter_mut().find(|t| t.id == id && !t.deleted)?;
        t.assignee = assignee
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        t.updated_at_ms = now_ms().max(t.updated_at_ms.saturating_add(1));
        t.updated_by = by.to_string();
        Some(t.clone())
    }

    pub fn delete_task(&mut self, id: &str, by: &str) -> Option<(String, u64, String)> {
        let t = self.tasks.iter_mut().find(|t| t.id == id && !t.deleted)?;
        let ts = now_ms().max(t.updated_at_ms.saturating_add(1));
        t.deleted = true;
        t.updated_at_ms = ts;
        t.updated_by = by.to_string();
        Some((t.id.clone(), ts, by.to_string()))
    }

    /// Starter template: "今日日常模板"
    pub fn template_daily_chores() -> Vec<(String, TaskCategory, String)> {
        vec![
            (
                "浇水与收获成熟作物".into(),
                TaskCategory::DailyChore,
                "检查农田与温室，顺手补种".into(),
            ),
            (
                "畜棚与鸡舍摸动物、收蛋奶".into(),
                TaskCategory::DailyChore,
                "确认干草筒余量并关门".into(),
            ),
            (
                "收放酒桶 / 罐头瓶 / 烘干机".into(),
                TaskCategory::DailyChore,
                "优先处理高价值果酒与陈酿".into(),
            ),
            (
                "看电视运势 + 周五/日逛旅行货车".into(),
                TaskCategory::DailyChore,
                "记录稀有献祭品和食谱".into(),
            ),
            (
                "补充木材 / 石头 / 煤炭库存".into(),
                TaskCategory::ResourceRun,
                "避免建筑升级和机器制作断料".into(),
            ),
        ]
    }

    /// Starter template: "社区中心冲刺模板"
    pub fn template_community_center_rush() -> Vec<(String, TaskCategory, String)> {
        vec![
            (
                "提交当季品质作物与普通作物收集包".into(),
                TaskCategory::BundleTurnIn,
                "优先留出 5 个金星作物再出售".into(),
            ),
            (
                "鱼缸季节/天气限定鱼垂钓分工".into(),
                TaskCategory::BundleTurnIn,
                "雨天优先去河流/海洋蹲限定鱼".into(),
            ),
            (
                "茶水间动物产物与工匠物品补齐".into(),
                TaskCategory::BundleTurnIn,
                "大瓶奶、大鸡蛋、松露油、布料".into(),
            ),
            (
                "布告栏稀有献祭品跟进（红叶卷心菜/兔脚等）".into(),
                TaskCategory::BundleTurnIn,
                "每人留意旅行货车与猪车刷新".into(),
            ),
            (
                "接取并推进本周特别任务板".into(),
                TaskCategory::SpecialOrder,
                "避免多人重复采集同一种任务材料".into(),
            ),
        ]
    }

    /// Applies a list of `(title, category, note)` items, skipping any active task with the same title.
    pub fn apply_template(
        &mut self,
        items: &[(String, TaskCategory, String)],
        by: &str,
    ) -> Vec<FarmTaskItem> {
        let existing_titles: HashSet<String> = self
            .tasks
            .iter()
            .filter(|t| !t.deleted)
            .map(|t| t.title.to_lowercase())
            .collect();
        let mut created = Vec::new();
        for (title, cat, note) in items {
            if existing_titles.contains(&title.to_lowercase()) {
                continue;
            }
            created.push(self.create_task(title.clone(), *cat, None, note.clone(), by));
        }
        created
    }
}

// ============================================================================
// 2) Shared Multi-Player Save Progress & JunimoBOX Intelligence Panel
// ============================================================================

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PeerProgressSnapshot {
    pub farmer_name: String,
    pub location: String,
    pub season_day_label: String,
    pub money: i64,
    pub health: i32,
    pub max_health: i32,
    pub stamina: i32,
    pub max_stamina: i32,
    pub tool_upgrading: Option<String>,
    pub tool_days_left: u32,
    pub geodes_in_bag: u32,
    pub active_orders_count: usize,
    pub fish_caught_count: usize,
    pub shipped_count: usize,
    pub bundles_done: usize,
    pub bundles_total: usize,
    pub perfection_pct: f32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SharedJunimoPanelData {
    pub shopping_checked_keys: Vec<String>,
    pub upcoming_cart_highlights: Vec<String>,
    pub upcoming_night_events: Vec<String>,
    pub next_rare_geode_hint: Option<String>,
    pub fish_right_now_highlights: Vec<String>,
    pub crop_urgent_warnings: Vec<String>,
    pub active_special_orders: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerShareSettings {
    pub share_player_progress: bool,
    pub share_junimobox_panel: bool,
    pub share_shopping_checks: bool,
    pub share_mod_integrity: bool,
}

impl Default for PeerShareSettings {
    fn default() -> Self {
        Self {
            share_player_progress: false,
            share_junimobox_panel: false,
            share_shopping_checks: false,
            share_mod_integrity: false,
        }
    }
}

/// Every room begins with all personal sharing disabled. Not persisted and
/// intentionally not populated from the host or from legacy saved presets.
#[derive(Debug, Clone, Default)]
pub struct RoomShareSelection {
    pub player_progress: bool,
    pub special_orders: bool,
    pub integrity: bool,
}

impl RoomShareSelection {
    pub fn any_panel_content(&self) -> bool { self.player_progress || self.special_orders }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PeerSharedPanel {
    pub peer_id: String,
    pub peer_name: String,
    pub save_name: String,
    pub progress: Option<PeerProgressSnapshot>,
    pub panel: Option<SharedJunimoPanelData>,
    pub updated_at_ms: u64,
}

// ============================================================================
// 3) God Mode / Cheat & Mod Integrity Auditing
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ModRiskLevel {
    Clean,
    AssistUtility,
    CheatOrGodMode,
}

impl ModRiskLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Clean => "纯净",
            Self::AssistUtility => "辅助便利",
            Self::CheatOrGodMode => "上帝模式 / 作弊",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlaggedMod {
    pub unique_id: String,
    pub name: String,
    pub level: ModRiskLevel,
    pub reason_zh: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerIntegrityReport {
    pub peer_id: String,
    pub peer_name: String,
    pub junimobox_god_mode_used: bool,
    pub god_mode_action_count: u32,
    pub god_mode_last_action: Option<String>,
    pub mod_pack_hash: String,
    pub total_mods: usize,
    pub flagged_mods: Vec<FlaggedMod>,
    pub overall_level: ModRiskLevel,
    pub reported_at_ms: u64,
}

struct ModAuditRule {
    needle: &'static str,
    level: ModRiskLevel,
    reason_zh: &'static str,
}

const MOD_AUDIT_RULES: &[ModAuditRule] = &[
    // High-risk cheat / god-mode mods
    ModAuditRule {
        needle: "cjbcheatsmenu",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "CJB 作弊菜单（可修改金钱、瞬移、无敌、冻结时间等）",
    },
    ModAuditRule {
        needle: "cjb cheats menu",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "CJB 作弊菜单（可修改金钱、瞬移、无敌、冻结时间等）",
    },
    ModAuditRule {
        needle: "cjbitemspawner",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "CJB 物品生成器（可直接刷出任意物品与献祭品）",
    },
    ModAuditRule {
        needle: "cjb item spawner",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "CJB 物品生成器（可直接刷出任意物品与献祭品）",
    },
    ModAuditRule {
        needle: "debugmode",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "DebugMode 调试模式（允许调试快捷键与控制台作弊指令）",
    },
    ModAuditRule {
        needle: "timespeed",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "TimeSpeed 时间变速/暂停（可暂停或大幅延长游戏时间）",
    },
    ModAuditRule {
        needle: "freezeinside",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "FreezeInside 室内时间冻结",
    },
    ModAuditRule {
        needle: "skullcavernelevator",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "骷髅洞穴电梯（跳过深层下矿挑战）",
    },
    ModAuditRule {
        needle: "skull cavern elevator",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "骷髅洞穴电梯（跳过深层下矿挑战）",
    },
    ModAuditRule {
        needle: "instantgrow",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "作物/树木瞬间成熟作弊 Mod",
    },
    ModAuditRule {
        needle: "infinitestamina",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "无限体力 / 无敌类 Mod",
    },
    ModAuditRule {
        needle: "unlimitedstamina",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "无限体力 / 无敌类 Mod",
    },
    ModAuditRule {
        needle: "godmode",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "上帝模式 / 无敌类 Mod",
    },
    ModAuditRule {
        needle: "noclip",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "穿墙模式（NoClip）",
    },
    ModAuditRule {
        needle: "itemspawner",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "物品刷取类 Mod",
    },
    ModAuditRule {
        needle: "skipfishingminigame",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "跳过钓鱼小游戏 Mod",
    },
    ModAuditRule {
        needle: "easyfishing",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "钓鱼难度大幅降低/自动钓鱼 Mod",
    },
    ModAuditRule {
        needle: "infinitemoney",
        level: ModRiskLevel::CheatOrGodMode,
        reason_zh: "金钱修改作弊 Mod",
    },
    // Assist / gameplay-altering utility mods
    ModAuditRule {
        needle: "tractormod",
        level: ModRiskLevel::AssistUtility,
        reason_zh: "拖拉机 Mod（大范围一键农活辅助）",
    },
    ModAuditRule {
        needle: "tractor mod",
        level: ModRiskLevel::AssistUtility,
        reason_zh: "拖拉机 Mod（大范围一键农活辅助）",
    },
    ModAuditRule {
        needle: "pathoschild.automate",
        level: ModRiskLevel::AssistUtility,
        reason_zh: "Automate 自动化加工（箱子与机器自动流转）",
    },
    ModAuditRule {
        needle: "automate",
        level: ModRiskLevel::AssistUtility,
        reason_zh: "自动化加工类辅助 Mod",
    },
    ModAuditRule {
        needle: "chestsanywhere",
        level: ModRiskLevel::AssistUtility,
        reason_zh: "ChestsAnywhere 随身箱子（任意地点远程存取）",
    },
    ModAuditRule {
        needle: "chests anywhere",
        level: ModRiskLevel::AssistUtility,
        reason_zh: "ChestsAnywhere 随身箱子（任意地点远程存取）",
    },
    ModAuditRule {
        needle: "wearmorerings",
        level: ModRiskLevel::AssistUtility,
        reason_zh: "WearMoreRings 多戒指槽位扩展",
    },
    ModAuditRule {
        needle: "wear more rings",
        level: ModRiskLevel::AssistUtility,
        reason_zh: "WearMoreRings 多戒指槽位扩展",
    },
    ModAuditRule {
        needle: "biggerbackpack",
        level: ModRiskLevel::AssistUtility,
        reason_zh: "BiggerBackpack 超大背包扩展",
    },
    ModAuditRule {
        needle: "fastanimations",
        level: ModRiskLevel::AssistUtility,
        reason_zh: "FastAnimations 动作加速辅助",
    },
];

/// Pure audit function scanning `(unique_id, display_name)` pairs against known cheat/god-mode
/// and assist utility mods, combined with JunimoBOX built-in God Mode telemetry.
pub fn audit_installed_mods(
    mods: &[(String, String)],
    god_mode_used: bool,
    god_mode_count: u32,
    god_mode_last: Option<String>,
    mod_pack_hash: String,
    peer_id: String,
    peer_name: String,
) -> PeerIntegrityReport {
    let mut flagged_mods = Vec::new();
    let mut seen_ids = HashSet::new();

    for (uid, name) in mods {
        let uid_low = uid.to_lowercase();
        let name_low = name.to_lowercase();
        let compact_uid = uid_low.replace(['_', '-', ' '], "");
        let compact_name = name_low.replace(['_', '-', ' '], "");

        let mut matched: Option<&ModAuditRule> = None;
        for rule in MOD_AUDIT_RULES {
            let needle_compact = rule.needle.replace(' ', "");
            let hit = uid_low.contains(rule.needle)
                || name_low.contains(rule.needle)
                || compact_uid.contains(&needle_compact)
                || compact_name.contains(&needle_compact);
            if hit {
                match matched {
                    Some(prev) if prev.level >= rule.level => {}
                    _ => matched = Some(rule),
                }
            }
        }

        if let Some(rule) = matched {
            let dedup_key = if uid_low.is_empty() {
                name_low
            } else {
                uid_low
            };
            if seen_ids.insert(dedup_key) {
                flagged_mods.push(FlaggedMod {
                    unique_id: uid.clone(),
                    name: if name.trim().is_empty() {
                        uid.clone()
                    } else {
                        name.clone()
                    },
                    level: rule.level,
                    reason_zh: rule.reason_zh.to_string(),
                });
            }
        }
    }

    flagged_mods.sort_by(|a, b| b.level.cmp(&a.level).then_with(|| a.name.cmp(&b.name)));

    let mut overall_level = flagged_mods
        .iter()
        .map(|f| f.level)
        .max()
        .unwrap_or(ModRiskLevel::Clean);

    let effective_god_mode = god_mode_used || god_mode_count > 0;
    if effective_god_mode {
        overall_level = ModRiskLevel::CheatOrGodMode;
    }

    PeerIntegrityReport {
        peer_id,
        peer_name,
        junimobox_god_mode_used: effective_god_mode,
        god_mode_action_count: god_mode_count,
        god_mode_last_action: god_mode_last,
        mod_pack_hash,
        total_mods: mods.len(),
        flagged_mods,
        overall_level,
        reported_at_ms: now_ms(),
    }
}

// ============================================================================
// 4) Saved Co-op Presets, Favorite Online Peers, & Direct Invite Requests
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedCoopPreset {
    pub id: String,
    pub name: String,
    pub room_name: String,
    pub save_name: String,
    /// "lan" | "p2p" | "tailscale"
    pub transport_mode: String,
    /// "one_v_one" | "multiplayer"
    pub session_mode: String,
    #[serde(default)]
    pub max_players: Option<u8>,
    #[serde(default)]
    pub target_address: String,
    pub mod_profile_name: String,
    #[serde(default)]
    pub mod_profile_id: Option<String>,
    pub strict_anti_cheat: bool,
    pub auto_share_panel: bool,
    #[serde(default)]
    pub default_tasks: Vec<(String, TaskCategory)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedCoopPeer {
    pub id: String,
    pub nickname: String,
    pub endpoint: String,
    #[serde(default, skip_serializing)]
    pub last_seen_ms: u64,
    #[serde(default, skip_serializing)]
    pub online: bool,
    #[serde(default, skip_serializing)]
    pub last_room_name: Option<String>,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InviteStatus {
    Pending,
    Accepted,
    Declined,
}

impl InviteStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Pending => "等待回应",
            Self::Accepted => "已接受",
            Self::Declined => "已婉拒",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoopInviteRequest {
    pub request_id: String,
    pub from_peer_name: String,
    pub from_endpoint: String,
    pub room_name: String,
    pub save_name: String,
    pub transport_mode: String,
    pub join_token: String,
    pub mod_pack_hash: String,
    pub message: String,
    pub sent_at_ms: u64,
    pub status: InviteStatus,
}

impl CoopInviteRequest {
    pub fn to_packet(&self, from_peer_id: &str, kind: CoopInvitePacketKind) -> CoopInvitePacket {
        let an_invite = kind == CoopInvitePacketKind::Invite;
        CoopInvitePacket {
            kind,
            request_id: self.request_id.clone(),
            from_peer_id: from_peer_id.to_string(),
            from_peer_name: self.from_peer_name.clone(),
            from_endpoint: self.from_endpoint.clone(),
            room_name: if an_invite { self.room_name.clone() } else { String::new() },
            save_name: if an_invite { self.save_name.clone() } else { String::new() },
            transport_mode: self.transport_mode.clone(),
            join_token: if an_invite { self.join_token.clone() } else { String::new() },
            mod_pack_hash: if an_invite { self.mod_pack_hash.clone() } else { String::new() },
            message: if an_invite { self.message.clone() } else { String::new() },
            sent_at_ms: self.sent_at_ms,
        }
    }

    pub fn from_packet(pkt: CoopInvitePacket) -> Self {
        let status = match pkt.kind {
            CoopInvitePacketKind::Invite => InviteStatus::Pending,
            CoopInvitePacketKind::Accept => InviteStatus::Accepted,
            CoopInvitePacketKind::Decline => InviteStatus::Declined,
        };
        Self {
            request_id: pkt.request_id,
            from_peer_name: pkt.from_peer_name,
            from_endpoint: pkt.from_endpoint,
            room_name: pkt.room_name,
            save_name: pkt.save_name,
            transport_mode: pkt.transport_mode,
            join_token: pkt.join_token,
            mod_pack_hash: pkt.mod_pack_hash,
            message: pkt.message,
            sent_at_ms: pkt.sent_at_ms,
            status,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub(crate) struct SavedFriendPairing {
    key: crate::coop_crypto::FriendPairKey,
    paired_at_ms: u64,
}

impl SavedFriendPairing {
    const LIFETIME_MS: u64 = 180 * 24 * 60 * 60 * 1000;

    pub(crate) fn new(key: crate::coop_crypto::FriendPairKey) -> Self {
        Self { key, paired_at_ms: now_ms() }
    }

    pub(crate) fn active_key(self) -> Option<crate::coop_crypto::FriendPairKey> {
        let age = now_ms().checked_sub(self.paired_at_ms)?;
        (age <= Self::LIFETIME_MS).then_some(self.key)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CoopHubStore {
    #[serde(default)]
    pub presets: Vec<SavedCoopPreset>,
    #[serde(default)]
    pub saved_peers: Vec<SavedCoopPeer>,
    // Private credentials never participate in portable data or preset export.
    #[serde(skip)]
    pub(crate) friend_pair_keys: HashMap<String, SavedFriendPairing>,
    #[serde(default)]
    pub share_settings: PeerShareSettings,
}

pub fn coop_hub_store_path() -> PathBuf {
    AppConfig::data_root_dir().join("coop_hub.json")
}

pub fn load_coop_hub_store_from(path: &Path) -> CoopHubStore {
    let raw = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(_) => return CoopHubStore::default(),
    };
    let mut store: CoopHubStore = serde_json::from_str(&raw).unwrap_or_default();
    for preset in &mut store.presets {
        // An older one-time endpoint never applies to a new room.
        preset.target_address.clear();
    }
    // Do not carry earlier unpaired presence room/save data forward.
    for peer in &mut store.saved_peers {
        peer.online = false;
        peer.last_seen_ms = 0;
        peer.last_room_name = None;
    }
    store.saved_peers.retain(|peer| peer.note != "自动发现的在线 JunimoBOX");
    store
}

pub fn save_coop_hub_store_to(path: &Path, store: &CoopHubStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建联机档案目录失败: {e}"))?;
    }
    let mut local_store = store.clone();
    for preset in &mut local_store.presets {
        preset.target_address.clear();
    }
    let bytes = serde_json::to_vec_pretty(&local_store)
        .map_err(|e| format!("序列化联机档案失败: {e}"))?;
    atomic_write_private(path, bytes).map_err(|e| format!("保存联机档案失败: {e}"))
}

fn friend_pair_keys_path() -> Option<PathBuf> {
    // Account-scoped, regardless of the app's native or portable mode.
    #[cfg(target_os = "windows")]
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("JunimoBox");
    #[cfg(target_os = "macos")]
    let base = crate::config::user_home_dir()?.join("Library/Application Support/JunimoBox");
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let base = crate::config::user_home_dir()?.join(".local/share/junimobox");
    base.is_absolute().then(|| base.join("Private/coop_friend_keys.json"))
}

pub(crate) fn load_friend_pair_keys_from(path: &Path, store: &mut CoopHubStore) {
    let Ok(bytes) = fs::read(path) else { return };
    let Ok(mut keys) = serde_json::from_slice::<HashMap<String, SavedFriendPairing>>(&bytes) else { return };
    keys.retain(|id, pair| pair.active_key().is_some() && store.saved_peers.iter().any(|peer| &peer.id == id));
    store.friend_pair_keys = keys;
}

pub(crate) fn save_friend_pair_keys_to(path: &Path, store: &CoopHubStore) -> Result<(), String> {
    let mut keys = store.friend_pair_keys.clone();
    keys.retain(|id, pair| pair.active_key().is_some() && store.saved_peers.iter().any(|peer| &peer.id == id));
    if keys.is_empty() && !path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|_| "Could not create local co-op pairing storage".to_owned())?;
    }
    let bytes = serde_json::to_vec(&keys).map_err(|_| "Could not serialize local co-op pairings".to_owned())?;
    atomic_write_private(path, bytes).map_err(|_| "Could not save local co-op pairings".to_owned())
}

pub fn load_coop_hub_store() -> CoopHubStore {
    let mut store = load_coop_hub_store_from(&coop_hub_store_path());
    if let Some(path) = friend_pair_keys_path() {
        load_friend_pair_keys_from(&path, &mut store);
    }
    store
}

pub fn save_coop_hub_store(store: &CoopHubStore) -> Result<(), String> {
    let keys = if let Some(path) = friend_pair_keys_path() {
        save_friend_pair_keys_to(&path, store)
    } else if store.friend_pair_keys.is_empty() {
        Ok(())
    } else {
        Err("No account-scoped co-op pairing directory".to_owned())
    };
    let contacts = save_coop_hub_store_to(&coop_hub_store_path(), store);
    keys.and(contacts)
}

fn is_room_member_id(id: &str) -> bool {
    id.len() <= 64 && id.strip_prefix("room-member-")
        .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit() || b == b'-'))
}

fn is_room_update(message: &CoopHubMessage) -> bool {
    !matches!(message, CoopHubMessage::RequestFullSync
        | CoopHubMessage::RoomRelay { .. } | CoopHubMessage::RoomMemberLeft { .. }
        | CoopHubMessage::RoomSharedInfo { .. } | CoopHubMessage::RoomStartRequested { .. }
        | CoopHubMessage::RoomStartReceived { .. }
        | CoopHubMessage::PeerPanelUpdate(_)
        | CoopHubMessage::IntegrityReport(_) | CoopHubMessage::IntegrityHidden)
}

fn stamp_direct_member(member: &RoomMember, message: &mut CoopHubMessage) {
    match message {
        CoopHubMessage::RoomSharedPanel(panel) => {
            panel.peer_id = member.id.clone();
            panel.peer_name = member.name.clone();
            if let Some(data) = &mut panel.panel {
                data.shopping_checked_keys.clear();
            }
        }
        CoopHubMessage::RoomIntegrityReport(report) => {
            report.peer_id = member.id.clone();
            report.peer_name = member.name.clone();
        }
        CoopHubMessage::ShoppingCheckSync { by, .. } => by.clone_from(&member.name),
        _ => (),
    }
}

// ============================================================================
// Runtime Aggregator (consumed by JunimoApp & CoopHubPanel)
// ============================================================================

#[derive(Debug, Clone)]
pub struct CoopHubRuntime {
    pub task_board: FarmTaskBoard,
    pub peer_panels: HashMap<String, PeerSharedPanel>,
    panel_watermarks: HashMap<String, u64>,
    audit_watermarks: HashMap<String, u64>,
    pub local_sharing: RoomShareSelection,
    pub local_panel_granted_at: Option<std::time::Instant>,
    pub local_panel_last_revision: Option<u64>,
    pub local_audit_last_revision: Option<u64>,
    pub integrity_reports: HashMap<String, PeerIntegrityReport>,
    /// LWW map of `item_key -> (checked, updated_by, updated_at_ms)`
    pub shared_shopping_checks: HashMap<String, (bool, String, u64)>,
    pub incoming_invites: Vec<CoopInviteRequest>,
    pub outgoing_invites: Vec<CoopInviteRequest>,
    pub store: CoopHubStore,
    room_members: HashMap<SocketAddr, RoomMember>,
    room_host: Option<SocketAddr>,
    room_shared_info_enabled: bool,
    local_launch_sequence: u64,
    host_delivery: Option<HostDelivery>,
    pending_receipt: Option<u64>,
    last_host_launch_sequence: u64,
    pending_host_launch: Option<(SocketAddr, std::time::Instant)>,
    departed_room_members: HashSet<String>,
}

#[derive(Debug, Clone)]
struct RoomMember {
    id: String,
    name: String,
    cipher_epoch: u64,
    notice: NoticeState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NoticeState {
    NotInvited,
    Waiting,
    Received,
}

// One logical notice per running game. A retry sends the same sequence with
// fresh transport framing so even a lost receipt can be recovered.
#[derive(Debug, Clone)]
struct HostDelivery {
    pid: u32,
    next: Instant,
    until: Instant,
    attempts: u8,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct NoticeProgress {
    pub received: usize,
    pub total: usize,
    pub can_retry: bool,
}

/// Local queue metadata, never serialized or supplied by a remote client.
#[derive(Debug)]
pub(crate) struct LaunchFrame {
    pub peer: SocketAddr,
    pub cipher_epoch: u64,
    pub message: CoopHubMessage,
    pub until: Instant,
}

#[derive(Default)]
pub struct RoomActions {
    pub to_peer: Vec<CoopHubMessage>,
    pub to_other_peers: Vec<CoopHubMessage>,
}

impl Default for CoopHubRuntime {
    fn default() -> Self {
        Self {
            task_board: FarmTaskBoard::new(),
            peer_panels: HashMap::new(),
            panel_watermarks: HashMap::new(),
            audit_watermarks: HashMap::new(),
            local_sharing: RoomShareSelection::default(),
            local_panel_granted_at: None,
            local_panel_last_revision: None,
            local_audit_last_revision: None,
            integrity_reports: HashMap::new(),
            shared_shopping_checks: HashMap::new(),
            incoming_invites: Vec::new(),
            outgoing_invites: Vec::new(),
            store: CoopHubStore::default(),
            room_members: HashMap::new(),
            room_host: None,
            room_shared_info_enabled: false,
            local_launch_sequence: 0,
            host_delivery: None,
            pending_receipt: None,
            last_host_launch_sequence: 0,
            pending_host_launch: None,
            departed_room_members: HashSet::new(),
        }
    }
}

impl CoopHubRuntime {
    pub fn load() -> Self {
        Self {
            store: load_coop_hub_store(),
            ..Self::default()
        }
    }

    pub fn save_store(&self) -> Result<(), String> {
        save_coop_hub_store(&self.store)
    }

    /// The task board and peer data belong to exactly one connection lifecycle.
    /// Saved presets, trust settings and invitations are not room data.
    pub fn reset_room(&mut self) {
        self.task_board = FarmTaskBoard::new();
        self.peer_panels.clear();
        self.panel_watermarks.clear();
        self.audit_watermarks.clear();
        self.local_sharing = RoomShareSelection::default();
        self.local_panel_granted_at = None;
        self.local_panel_last_revision = None;
        self.local_audit_last_revision = None;
        self.room_shared_info_enabled = false;
        self.local_launch_sequence = 0;
        self.host_delivery = None;
        self.pending_receipt = None;
        self.last_host_launch_sequence = 0;
        self.pending_host_launch = None;
        self.integrity_reports.clear();
        self.shared_shopping_checks.clear();
        self.room_members.clear();
        self.room_host = None;
        self.departed_room_members.clear();
    }

    pub fn set_host_shared_info(&mut self, enabled: bool) {
        self.room_shared_info_enabled = enabled;
        if !enabled {
            self.local_sharing.player_progress = false;
            self.local_sharing.special_orders = false;
            self.local_panel_granted_at = None;
            self.peer_panels.clear();
        }
    }

    pub fn room_shared_info_enabled(&self) -> bool {
        self.room_shared_info_enabled
    }

    pub fn room_host(&self) -> Option<SocketAddr> { self.room_host }

    pub fn room_guest_consent_token(&self) -> Option<&str> {
        self.room_members.get(&self.room_host?).map(|member| member.id.as_str())
    }

    pub(crate) fn host_notice_progress(&self, now: Instant) -> Option<NoticeProgress> {
        let delivery = self.host_delivery.as_ref()?;
        let received = self.room_members.values().filter(|m| m.notice == NoticeState::Received).count();
        let total = self.room_members.len();
        Some(NoticeProgress { received, total, can_retry: received < total && now >= delivery.until })
    }

    pub(crate) fn begin_host_notice(&mut self, pid: u32, now: Instant) {
        if self.room_host.is_some() || self.room_members.is_empty() { return; }
        self.retain_host_game(Some(pid));
        if self.host_notice_progress(now).is_some_and(|status| !status.can_retry) { return; }
        if self.host_delivery.is_none() {
            self.local_launch_sequence = self.local_launch_sequence.saturating_add(1);
        }
        // Use the current membership only on an explicit click. A guest who
        // joins or reconnects later is NOT added to an automatic retry.
        for member in self.room_members.values_mut() {
            if member.notice != NoticeState::Received { member.notice = NoticeState::Waiting; }
        }
        self.host_delivery = Some(HostDelivery {
            pid, next: now, until: now + Duration::from_secs(5), attempts: 0,
        });
    }

    fn retain_host_game(&mut self, pid: Option<u32>) {
        if self.host_delivery.as_ref().is_some_and(|d| Some(d.pid) != pid) {
            self.host_delivery = None;
            for m in self.room_members.values_mut() { m.notice = NoticeState::NotInvited; }
        }
    }

    pub(crate) fn poll_launch_frames(&mut self, role: P2pRole, pid: Option<u32>, now: Instant) -> Vec<LaunchFrame> {
        self.retain_host_game(pid);
        if role == P2pRole::Guest {
            if let (Some(peer), Some(sequence)) = (self.room_host, self.pending_receipt.take()) {
                if let Some(host) = self.room_members.get(&peer) {
                    return vec![LaunchFrame {
                        peer, cipher_epoch: host.cipher_epoch,
                        message: CoopHubMessage::RoomStartReceived { sequence },
                        until: now + Duration::from_secs(2),
                    }];
                }
            }
            return Vec::new();
        }
        let Some(delivery) = &mut self.host_delivery else { return Vec::new(); };
        // At most three sends per explicit click, no burst on wake from sleep.
        if now >= delivery.until || now < delivery.next || delivery.attempts >= 3 {
            return Vec::new();
        }
        delivery.attempts += 1;
        delivery.next = now + Duration::from_millis(if delivery.attempts == 1 { 500 } else { 1500 });
        self.room_members.iter().filter(|(_, m)| m.notice == NoticeState::Waiting)
            .map(|(&peer, m)| LaunchFrame {
                peer, cipher_epoch: m.cipher_epoch,
                message: CoopHubMessage::RoomStartRequested { sequence: self.local_launch_sequence },
                until: delivery.until,
            }).collect()
    }

    pub fn take_recent_host_launch(&mut self) -> Option<SocketAddr> {
        self.pending_host_launch.take()
            .filter(|(host, received)| Some(*host) == self.room_host && received.elapsed() < std::time::Duration::from_secs(45))
            .map(|(host, _)| host)
    }

    pub fn room_ready(&self) -> bool {
        !self.room_members.is_empty()
    }

    pub fn room_member_names(&self) -> Vec<String> {
        let mut names: Vec<_> = self.room_members.values().map(|member| member.name.clone()).collect();
        names.sort();
        names
    }

    pub fn has_room_peer(&self, peer: SocketAddr) -> bool {
        self.room_members.contains_key(&peer)
    }

    pub fn room_peers(&self) -> impl Iterator<Item = SocketAddr> + '_ {
        self.room_members.keys().copied()
    }

    pub fn room_peers_except(&self, excluded: SocketAddr) -> Vec<SocketAddr> {
        self.room_members.keys().copied().filter(|peer| *peer != excluded).collect()
    }

    /// First authenticated admitted endpoint is the only host a guest trusts.
    /// Additional handshake attempts do not gain access to its active room.
    pub fn admit_room_peer(&mut self, role: P2pRole, peer: &PeerHandshakeSnapshot) -> bool {
        if !peer.can_share_room() || self.room_members.contains_key(&peer.peer_addr) {
            return false;
        }
        if role == P2pRole::Guest {
            if self.room_host.is_some_and(|host| host != peer.peer_addr) {
                return false;
            }
            self.room_host = Some(peer.peer_addr);
        }
        self.room_members.insert(peer.peer_addr, RoomMember {
            id: make_unique_id("room-member"),
            name: peer.display_name.clone(),
            cipher_epoch: peer.cipher_epoch,
            notice: NoticeState::NotInvited,
        });
        true
    }

    /// Guest room state ends when its host goes away. A host retains shared
    /// work for its still-open room but removes the departed peer's snapshots.
    pub fn leave_room_peer(&mut self, role: P2pRole, peer: SocketAddr) -> Option<CoopHubMessage> {
        let member = self.room_members.remove(&peer)?;
        if role == P2pRole::Guest {
            self.reset_room();
            None
        } else {
            self.peer_panels.remove(&member.id);
            self.integrity_reports.remove(&member.id);
            self.panel_watermarks.remove(&member.id);
            self.audit_watermarks.remove(&member.id);
            Some(CoopHubMessage::RoomMemberLeft { member_id: member.id })
        }
    }

    pub fn room_snapshot(&self, include_relayed_members: bool) -> Vec<CoopHubMessage> {
        let mut updates: Vec<_> = self.task_board.tasks.chunks(16)
            .map(|items| CoopHubMessage::TaskBoardSync(items.to_vec())).collect();
        updates.extend(self.shared_shopping_checks.iter().map(|(item_key, (checked, by, updated_at_ms))| {
            CoopHubMessage::ShoppingCheckSync {
                item_key: item_key.clone(),
                checked: *checked,
                by: by.clone(),
                updated_at_ms: *updated_at_ms,
            }
        }));
        if include_relayed_members {
            updates.insert(0, CoopHubMessage::RoomSharedInfo { enabled: self.room_shared_info_enabled });
            updates.extend(self.peer_panels.iter().map(|(member_id, panel)| CoopHubMessage::RoomRelay {
                member_id: member_id.clone(),
                message: Box::new(CoopHubMessage::RoomSharedPanel(panel.clone())),
            }));
            updates.extend(self.integrity_reports.iter().map(|(member_id, report)| CoopHubMessage::RoomRelay {
                member_id: member_id.clone(),
                message: Box::new(CoopHubMessage::RoomIntegrityReport(report.clone())),
            }));
        }
        updates
    }

    /// The host mediates relays. Direct packet identity comes from the admitted
    /// encrypted endpoint; user-visible peer IDs/names in payloads are not credentials.
    pub fn receive_room_message(
        &mut self, role: P2pRole, peer: SocketAddr, message: CoopHubMessage,
    ) -> RoomActions {
        let Some(member) = self.room_members.get(&peer).cloned() else {
            return RoomActions::default();
        };
        let mut actions = RoomActions::default();
        match message {
            CoopHubMessage::RequestFullSync => {
                actions.to_peer = self.room_snapshot(role == P2pRole::Host);
            }
            CoopHubMessage::RoomStartRequested { sequence } => {
                // The transport admits only authenticated encrypted payloads.
                // Never relay this marker or accept one from a guest endpoint.
                if role == P2pRole::Guest && self.room_host == Some(peer)
                    && sequence != 0 && sequence >= self.last_host_launch_sequence
                {
                    // Confirm duplicates too, without reopening the prompt or
                    // reusing the guest's one-shot local launch permission.
                    self.pending_receipt = Some(sequence);
                    if sequence > self.last_host_launch_sequence {
                        self.last_host_launch_sequence = sequence;
                        self.pending_host_launch = Some((peer, Instant::now()));
                    }
                }
            }
            CoopHubMessage::RoomStartReceived { sequence } => {
                if role == P2pRole::Host && self.host_delivery.is_some()
                    && sequence == self.local_launch_sequence && member.notice == NoticeState::Waiting
                {
                    if let Some(recipient) = self.room_members.get_mut(&peer) {
                        recipient.notice = NoticeState::Received;
                    }
                }
            }
            CoopHubMessage::RoomSharedInfo { enabled } => {
                if role == P2pRole::Guest && self.room_host == Some(peer) {
                    self.set_host_shared_info(enabled);
                }
            }
            CoopHubMessage::RoomRelay { member_id, message } => {
                if role == P2pRole::Guest && self.room_host == Some(peer)
                    && is_room_member_id(&member_id) && is_room_update(&message)
                    && !self.departed_room_members.contains(&member_id)
                {
                    self.apply_message(&member_id, *message);
                }
            }
            CoopHubMessage::RoomMemberLeft { member_id } => {
                if role == P2pRole::Guest && self.room_host == Some(peer)
                    && is_room_member_id(&member_id)
                {
                    self.departed_room_members.insert(member_id.clone());
                    self.peer_panels.remove(&member_id);
                    self.integrity_reports.remove(&member_id);
                    self.panel_watermarks.remove(&member_id);
                    self.audit_watermarks.remove(&member_id);
                }
            }
            mut update => {
                // A peer cannot passively populate the host's disabled feature
                // nor relay data to other players through it.
                if !is_room_update(&update)
                    || (matches!(update, CoopHubMessage::RoomSharedPanel(_)) && !self.room_shared_info_enabled)
                {
                    return actions;
                }
                stamp_direct_member(&member, &mut update);
                self.apply_message(&member.id, update.clone());
                if role == P2pRole::Host {
                    actions.to_other_peers.push(CoopHubMessage::RoomRelay {
                        member_id: member.id,
                        message: Box::new(update),
                    });
                }
            }
        }
        actions
    }

    /// Applies a room update after the authenticated member has been identified.
    fn apply_message(
        &mut self,
        from_peer_id: &str,
        msg: CoopHubMessage,
    ) {
        match msg {
            CoopHubMessage::TaskUpsert(item) => {
                self.task_board.merge_task(item);
            }
            CoopHubMessage::TaskDelete {
                id,
                updated_at_ms,
                by,
            } => {
                self.task_board.apply_delete(&id, updated_at_ms, &by);
            }
            CoopHubMessage::TaskBoardSync(items) => {
                self.task_board.merge_board(items);
            }
            CoopHubMessage::RoomSharedPanel(mut panel) => {
                if !self.room_shared_info_enabled {
                    return;
                }
                // Keep the last revision after revocation so delayed snapshots
                // cannot repopulate a card after the user has stopped sharing.
                if self.panel_watermarks.get(from_peer_id).is_some_and(|old| *old >= panel.updated_at_ms) {
                    return;
                }
                self.panel_watermarks.insert(from_peer_id.to_owned(), panel.updated_at_ms);
                panel.peer_id = from_peer_id.to_string();
                if let Some(data) = &mut panel.panel {
                    // The room checklist exclusively uses its own manual edits.
                    data.shopping_checked_keys.clear();
                }
                if panel.progress.is_some() || panel.panel.is_some() {
                    self.peer_panels.insert(from_peer_id.to_string(), panel);
                } else {
                    self.peer_panels.remove(from_peer_id);
                }
            }
            CoopHubMessage::RoomIntegrityReport(mut report) => {
                if self.audit_watermarks.get(from_peer_id).is_some_and(|old| *old >= report.reported_at_ms) {
                    return;
                }
                self.audit_watermarks.insert(from_peer_id.to_owned(), report.reported_at_ms);
                report.peer_id = from_peer_id.to_string();
                self.integrity_reports.insert(from_peer_id.to_string(), report);
            }
            CoopHubMessage::ShoppingCheckSync {
                item_key,
                checked,
                by,
                updated_at_ms,
            } => {
                self.merge_shopping_check(item_key, checked, by, updated_at_ms);
            }
            CoopHubMessage::IntegrityWithdrawn { updated_at_ms } => {
                if self.audit_watermarks.get(from_peer_id).is_none_or(|old| *old < updated_at_ms) {
                    self.audit_watermarks.insert(from_peer_id.to_owned(), updated_at_ms);
                    self.integrity_reports.remove(from_peer_id);
                }
            }
            CoopHubMessage::RequestFullSync
            | CoopHubMessage::RoomSharedInfo { .. }
            | CoopHubMessage::RoomStartRequested { .. }
            | CoopHubMessage::RoomStartReceived { .. }
            | CoopHubMessage::PeerPanelUpdate(_)
            | CoopHubMessage::IntegrityReport(_)
            | CoopHubMessage::IntegrityHidden
            | CoopHubMessage::RoomRelay { .. }
            | CoopHubMessage::RoomMemberLeft { .. } => (),
        }
    }

    pub fn merge_shopping_check(
        &mut self,
        item_key: String,
        checked: bool,
        by: String,
        updated_at_ms: u64,
    ) -> bool {
        match self.shared_shopping_checks.get(&item_key) {
            Some((_, prev_by, prev_ts))
                if updated_at_ms < *prev_ts
                    || (updated_at_ms == *prev_ts && by <= *prev_by) =>
            {
                false
            }
            _ => {
                self.shared_shopping_checks
                    .insert(item_key, (checked, by, updated_at_ms));
                true
            }
        }
    }

    /// Integrates a UDP `CoopInviteEvent` into online saved peers and incoming/outgoing invite lists.
    pub fn apply_invite_event(&mut self, ev: CoopInviteEvent) {
        match ev {
            // Broadcast discovery is not proof of a saved friend's identity.
            // It cannot create durable contacts or mark any friend reachable.
            CoopInviteEvent::PeerOnline { .. } | CoopInviteEvent::FriendSignal { .. } => {}
            CoopInviteEvent::InviteReceived { from, mut packet } => {
                // Always trust the real UDP source address rather than sender-claimed endpoint.
                packet.from_endpoint = from.to_string();
                let req = CoopInviteRequest::from_packet(packet);
                if let Some(existing) = self
                    .incoming_invites
                    .iter_mut()
                    .find(|r| r.request_id == req.request_id)
                {
                    if existing.status == InviteStatus::Pending && existing.from_endpoint == req.from_endpoint {
                        *existing = req;
                    }
                } else {
                    self.incoming_invites.insert(0, req);
                    if self.incoming_invites.len() > 32 {
                        self.incoming_invites.truncate(32);
                    }
                }
            }
            CoopInviteEvent::InviteReplied { packet, .. } => {
                let new_status = match packet.kind {
                    CoopInvitePacketKind::Accept => InviteStatus::Accepted,
                    CoopInvitePacketKind::Decline => InviteStatus::Declined,
                    CoopInvitePacketKind::Invite => InviteStatus::Pending,
                };
                if let Some(out) = self
                    .outgoing_invites
                    .iter_mut()
                    .find(|r| r.request_id == packet.request_id && r.status == InviteStatus::Pending)
                {
                    out.status = new_status;
                }
            }
        }
    }

    pub fn pending_incoming_count(&self) -> usize {
        self.incoming_invites
            .iter()
            .filter(|r| r.status == InviteStatus::Pending)
            .count()
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn test_member(port: u16, name: &str, admitted: bool, encrypted: bool) -> PeerHandshakeSnapshot {
        use crate::p2p::{CheckStatus, HandshakeCheckItem};
        let pass = HandshakeCheckItem { status: CheckStatus::Pass, summary: String::new() };
        PeerHandshakeSnapshot {
            peer_addr: SocketAddr::from(([127, 0, 0, 1], port)),
            display_name: name.to_owned(),
            platform: String::new(),
            app_version: String::new(),
            smapi_version: String::new(),
            rtt_ms: 0,
            version_check: pass.clone(),
            crypto_check: pass.clone(),
            mods_check: pass,
            safety_fingerprint: String::new(), mod_trust_code: String::new(), cipher_epoch: u64::from(port),
            encrypted,
            admitted,
            rejected_reason: None,
            remote_mods: None,
        }
    }

    #[test]
    fn room_requires_encrypted_admission_and_rejects_claimed_identity() {
        let guest_a = test_member(43001, "Mina", true, true);
        let guest_b = test_member(43002, "Sam", true, true);
        let pending = test_member(43003, "Pending", false, true);
        let plain = test_member(43004, "Plain", true, false);
        let mut room = CoopHubRuntime::default();
        assert!(!room.room_ready());
        assert!(!room.admit_room_peer(P2pRole::Host, &pending));
        assert!(!room.admit_room_peer(P2pRole::Host, &plain));
        assert!(room.admit_room_peer(P2pRole::Host, &guest_a));
        assert!(room.admit_room_peer(P2pRole::Host, &guest_b));
        assert!(room.room_ready());

        room.set_host_shared_info(true);
        let victim_id = room.room_members[&guest_b.peer_addr].id.clone();
        let attempt = CoopHubMessage::RoomSharedPanel(PeerSharedPanel {
            peer_id: victim_id.clone(),
            peer_name: "Sam".into(),
            panel: Some(SharedJunimoPanelData {
                shopping_checked_keys: vec!["personal list entry".into()],
                ..Default::default()
            }),
            ..Default::default()
        });
        assert!(room.receive_room_message(P2pRole::Host, plain.peer_addr, attempt.clone())
            .to_other_peers.is_empty());
        assert!(room.peer_panels.is_empty());

        let relay = room.receive_room_message(P2pRole::Host, guest_a.peer_addr, attempt);
        let canonical_id = room.room_members[&guest_a.peer_addr].id.clone();
        assert_eq!(room.peer_panels.get(&canonical_id).unwrap().peer_name, "Mina");
        assert!(!room.peer_panels.contains_key(&victim_id));
        assert!(room.shared_shopping_checks.is_empty());
        assert!(room.peer_panels[&canonical_id].panel.as_ref().unwrap().shopping_checked_keys.is_empty());

        let forged = CoopHubMessage::RoomMemberLeft { member_id: canonical_id.clone() };
        room.receive_room_message(P2pRole::Host, guest_b.peer_addr, forged);
        assert!(room.peer_panels.contains_key(&canonical_id), "a guest cannot evict another member");

        let host = test_member(43000, "Host", true, true);
        let mut other_guest = CoopHubRuntime::default();
        assert!(other_guest.admit_room_peer(P2pRole::Guest, &host));
        assert!(!other_guest.admit_room_peer(P2pRole::Guest, &guest_a));
        other_guest.receive_room_message(P2pRole::Guest, host.peer_addr, CoopHubMessage::RoomSharedInfo { enabled: true });
        let relayed = relay.to_other_peers[0].clone();
        other_guest.receive_room_message(P2pRole::Guest, guest_a.peer_addr, relayed.clone());
        assert!(other_guest.peer_panels.is_empty());
        other_guest.receive_room_message(P2pRole::Guest, host.peer_addr, relayed.clone());
        assert_eq!(other_guest.peer_panels.get(&canonical_id).unwrap().peer_name, "Mina");
        let gone = room.leave_room_peer(P2pRole::Host, guest_a.peer_addr).unwrap();
        other_guest.receive_room_message(P2pRole::Guest, host.peer_addr, gone);
        other_guest.receive_room_message(P2pRole::Guest, host.peer_addr, relayed);
        assert!(other_guest.peer_panels.is_empty(), "delayed relay must not resurrect departed member");
    }

    #[test]
    fn coop_start_notice_accepts_only_pinned_host_and_is_single_use() {
        let host = test_member(44341, "Host", true, true);
        let other = test_member(44342, "Guest", true, true);
        let unverified = test_member(44343, "Unauthenticated", false, false);
        let message = CoopHubMessage::RoomStartRequested { sequence: 1 };
        let mut room = CoopHubRuntime::default();
        assert!(room.admit_room_peer(P2pRole::Guest, &host));
        assert!(!room.admit_room_peer(P2pRole::Guest, &other));
        assert!(!room.admit_room_peer(P2pRole::Guest, &unverified));
        let first_token = room.room_guest_consent_token().unwrap().to_owned();
        room.receive_room_message(P2pRole::Guest, other.peer_addr, message.clone());
        assert!(room.take_recent_host_launch().is_none());

        room.receive_room_message(P2pRole::Guest, host.peer_addr, CoopHubMessage::RoomRelay {
            member_id: "room-member-100-203".into(), message: Box::new(message.clone()),
        });
        assert!(room.take_recent_host_launch().is_none());
        room.receive_room_message(P2pRole::Guest, host.peer_addr, message.clone());
        assert_eq!(room.take_recent_host_launch(), Some(host.peer_addr));
        room.receive_room_message(P2pRole::Guest, host.peer_addr, message.clone());
        assert!(room.take_recent_host_launch().is_none());
        assert!(!room.room_snapshot(false).contains(&message));

        room.receive_room_message(P2pRole::Guest, host.peer_addr, CoopHubMessage::RoomStartRequested { sequence: 2 });
        assert!(room.pending_host_launch.is_some());
        // A stale UI prompt is never resumed later or carried into another room.
        room.pending_host_launch = Some((host.peer_addr,
            std::time::Instant::now() - std::time::Duration::from_secs(46)));
        assert!(room.take_recent_host_launch().is_none());
        room.leave_room_peer(P2pRole::Guest, host.peer_addr);
        assert!(room.room_guest_consent_token().is_none());
        assert!(room.admit_room_peer(P2pRole::Guest, &other));
        assert_ne!(room.room_guest_consent_token().unwrap(), first_token.as_str());
        assert!(room.take_recent_host_launch().is_none());
        room.receive_room_message(P2pRole::Guest, host.peer_addr, CoopHubMessage::RoomStartRequested { sequence: 3 });
        assert!(room.take_recent_host_launch().is_none());

        let mut owner = CoopHubRuntime::default();
        assert!(owner.admit_room_peer(P2pRole::Host, &other));
        let reflected = owner.receive_room_message(P2pRole::Host, other.peer_addr, message.clone());
        assert!(reflected.to_peer.is_empty() && reflected.to_other_peers.is_empty());
        assert!(owner.take_recent_host_launch().is_none());
        let now = Instant::now();
        owner.begin_host_notice(1, now);
        assert_eq!(owner.poll_launch_frames(P2pRole::Host, Some(1), now)[0].message, message);
        owner.begin_host_notice(2, now);
        assert_eq!(owner.poll_launch_frames(P2pRole::Host, Some(2), now)[0].message,
            CoopHubMessage::RoomStartRequested { sequence: 2 });
    }

    #[test]
    fn launch_notice_counts_only_targeted_current_members_and_retries_once_per_due_tick() {
        let mut room = CoopHubRuntime::default();
        let a = test_member(43000, "A", true, true);
        let b = test_member(43001, "B", true, true);
        let c = test_member(43002, "C", true, true);
        let now = Instant::now();
        let poll = |room: &mut CoopHubRuntime, ms| {
            room.poll_launch_frames(P2pRole::Host, Some(42), now + Duration::from_millis(ms))
        };
        let receipt = CoopHubMessage::RoomStartReceived { sequence: 1 };
        assert!(room.admit_room_peer(P2pRole::Host, &a));
        assert!(room.admit_room_peer(P2pRole::Host, &b));
        room.begin_host_notice(42, now);
        assert_eq!(poll(&mut room, 0).len(), 2);
        assert!(room.admit_room_peer(P2pRole::Host, &c));
        for (peer, msg) in [
            (c.peer_addr, receipt.clone()),
            (a.peer_addr, CoopHubMessage::RoomStartReceived { sequence: 2 }),
            (b.peer_addr, CoopHubMessage::RoomRelay {
                member_id: "room-member-9".into(), message: Box::new(receipt.clone()),
            }),
        ] {
            let actions = room.receive_room_message(P2pRole::Host, peer, msg);
            assert!(actions.to_peer.is_empty() && actions.to_other_peers.is_empty());
        }
        assert_eq!(room.host_notice_progress(now).unwrap().received, 0);
        room.receive_room_message(P2pRole::Host, a.peer_addr, receipt.clone());
        room.receive_room_message(P2pRole::Host, a.peer_addr, receipt.clone());
        assert_eq!(room.host_notice_progress(now).unwrap(),
            NoticeProgress { received: 1, total: 3, can_retry: false });
        room.begin_host_notice(42, now); // rapid double-click must not arm C.
        assert!(poll(&mut room, 499).is_empty());
        let retries = poll(&mut room, 500);
        assert_eq!(retries.len(), 1);
        assert_eq!(retries[0].peer, b.peer_addr);
        assert_eq!(retries[0].cipher_epoch, b.cipher_epoch);
        assert_eq!(poll(&mut room, 2000).len(), 1);
        assert!(poll(&mut room, 4000).is_empty());
        let expired = now + Duration::from_secs(5);
        assert!(room.host_notice_progress(expired).unwrap().can_retry);
        assert!(poll(&mut room, 5000).is_empty());
        room.begin_host_notice(42, expired);
        let manual = poll(&mut room, 5000);
        assert_eq!(manual.len(), 2);
        assert!(manual.iter().all(|m| m.peer != a.peer_addr && m.message == retries[0].message));
        room.leave_room_peer(P2pRole::Host, b.peer_addr);
        assert!(room.admit_room_peer(P2pRole::Host, &b));
        room.receive_room_message(P2pRole::Host, b.peer_addr, receipt);
        assert_eq!(room.host_notice_progress(expired).unwrap().received, 1);
        let retries = poll(&mut room, 5500);
        assert_eq!(retries.len(), 1);
        assert_eq!(retries[0].peer, c.peer_addr);
        assert!(room.poll_launch_frames(P2pRole::Host, None, expired + Duration::from_secs(2)).is_empty());
        assert!(room.host_notice_progress(expired).is_none());
        room.begin_host_notice(43, expired);
        assert!(room.poll_launch_frames(P2pRole::Host, Some(43), expired + Duration::from_secs(10)).is_empty());
        room.reset_room();
        assert!(room.host_notice_progress(expired).is_none());
    }

    #[test]
    fn legacy_launch_notice_stays_unconfirmed_and_manual_retry_cannot_restart_the_guest() {
        // The previous app only understood this variant and de-duplicated
        // requests by sequence, with no response or negotiated capability.
        #[derive(serde::Deserialize)]
        enum LegacyMessage { RoomStartRequested { sequence: u64 } }
        let host = test_member(43000, "Host", true, true);
        let guest = test_member(43001, "Guest", true, true);
        let mut owner = CoopHubRuntime::default();
        assert!(owner.admit_room_peer(P2pRole::Host, &guest));
        let start = Instant::now();
        owner.begin_host_notice(7, start);
        let mut last = 0;
        let mut launches = 0;
        for ms in [0, 500, 2000, 6000] {
            let now = start + Duration::from_millis(ms);
            if ms == 6000 {
                assert_eq!(owner.host_notice_progress(now).unwrap(),
                    NoticeProgress { received: 0, total: 1, can_retry: true });
                owner.begin_host_notice(7, now);
            }
            let frame = owner.poll_launch_frames(P2pRole::Host, Some(7), now).pop().unwrap();
            let LegacyMessage::RoomStartRequested { sequence } =
                serde_json::from_slice(&frame.message.encode().unwrap()).unwrap();
            if sequence > last { last = sequence; launches += 1; }
        }
        assert_eq!(launches, 1);

        // New guest, old host: unknown receipts are ignored. A room change
        // between the request and the UI tick must drop any outstanding reply.
        let mut visitor = CoopHubRuntime::default();
        visitor.admit_room_peer(P2pRole::Guest, &host);
        let notice = CoopHubMessage::RoomStartRequested { sequence: 1 };
        visitor.receive_room_message(P2pRole::Guest, host.peer_addr, notice.clone());
        let ack = visitor.poll_launch_frames(P2pRole::Guest, None, start).pop().unwrap();
        assert!(serde_json::from_slice::<LegacyMessage>(&ack.message.encode().unwrap()).is_err());
        assert_eq!(visitor.take_recent_host_launch(), Some(host.peer_addr));
        visitor.receive_room_message(P2pRole::Guest, host.peer_addr, notice);
        visitor.leave_room_peer(P2pRole::Guest, host.peer_addr);
        visitor.admit_room_peer(P2pRole::Guest, &host);
        assert!(visitor.poll_launch_frames(P2pRole::Guest, None, start).is_empty());
        assert_eq!(visitor.take_recent_host_launch(), None);
    }

    #[test]
    fn only_admitted_host_can_enable_info_and_withdrawn_panels_do_not_return() {
        let host = test_member(44002, "Host", true, true);
        let guest = test_member(44003, "Guest", true, true);
        let mut owner_room = CoopHubRuntime::default();
        assert!(owner_room.admit_room_peer(P2pRole::Host, &guest));
        let enable = CoopHubMessage::RoomSharedInfo { enabled: true };
        assert!(owner_room.receive_room_message(P2pRole::Host, guest.peer_addr, enable.clone())
            .to_other_peers.is_empty());
        assert!(!owner_room.room_shared_info_enabled());
        assert!(!owner_room.local_sharing.any_panel_content());

        let member_id = owner_room.room_members[&guest.peer_addr].id.clone();
        let full_value = PeerSharedPanel {
            save_name: "PrivateFarm".into(),
            progress: Some(PeerProgressSnapshot { money: 9_000, ..Default::default() }),
            panel: Some(SharedJunimoPanelData { active_special_orders: vec!["Secret".into()], ..Default::default() }),
            updated_at_ms: 1,
            ..Default::default()
        };
        let update = CoopHubMessage::RoomSharedPanel(full_value.clone());
        assert!(owner_room.receive_room_message(P2pRole::Host, guest.peer_addr, update.clone())
            .to_other_peers.is_empty());
        assert!(owner_room.peer_panels.is_empty());

        owner_room.set_host_shared_info(true);
        assert!(owner_room.room_snapshot(true).contains(&enable));
        // Legacy clients may still have a stored auto-consent; don't apply or relay it.
        assert!(owner_room.receive_room_message(P2pRole::Host, guest.peer_addr,
            CoopHubMessage::PeerPanelUpdate(full_value)).to_other_peers.is_empty());
        assert!(owner_room.peer_panels.is_empty());
        let old_relay = owner_room.receive_room_message(P2pRole::Host, guest.peer_addr, update).to_other_peers.pop().unwrap();
        assert!(owner_room.peer_panels.contains_key(&member_id));

        let mut other = CoopHubRuntime::default();
        assert!(other.admit_room_peer(P2pRole::Guest, &host));
        other.receive_room_message(P2pRole::Guest, guest.peer_addr, enable.clone());
        other.receive_room_message(P2pRole::Guest, host.peer_addr, CoopHubMessage::RoomRelay {
            member_id: member_id.clone(), message: Box::new(enable.clone()),
        });
        assert!(!other.room_shared_info_enabled());
        other.receive_room_message(P2pRole::Guest, host.peer_addr, enable);
        assert!(other.room_shared_info_enabled());
        assert!(!other.local_sharing.any_panel_content());
        other.receive_room_message(P2pRole::Guest, host.peer_addr, old_relay.clone());
        assert_eq!(other.peer_panels[&member_id].save_name, "PrivateFarm");

        let revoke = CoopHubMessage::RoomSharedPanel(PeerSharedPanel {
            updated_at_ms: 2,
            ..Default::default()
        });
        let clear_relay = owner_room.receive_room_message(P2pRole::Host, guest.peer_addr, revoke).to_other_peers.pop().unwrap();
        assert!(owner_room.peer_panels.is_empty());
        assert_eq!(owner_room.room_snapshot(true).len(), 1);
        other.receive_room_message(P2pRole::Guest, host.peer_addr, clear_relay);
        other.receive_room_message(P2pRole::Guest, host.peer_addr, old_relay);
        assert!(other.peer_panels.is_empty());
        other.local_sharing.special_orders = true;
        other.leave_room_peer(P2pRole::Guest, host.peer_addr);
        assert!(!other.room_shared_info_enabled());
        assert!(!other.local_sharing.any_panel_content());
    }

    #[test]
    fn room_checklist_and_tasks_do_not_survive_switching_hosts() {
        let host = test_member(43003, "Host", true, true);
        let mut room = CoopHubRuntime::default();
        room.admit_room_peer(P2pRole::Guest, &host);
        room.receive_room_message(P2pRole::Guest, host.peer_addr, CoopHubMessage::ShoppingCheckSync {
            item_key: "Parsnips".into(), checked: true, by: "Host".into(), updated_at_ms: 100,
        });
        room.task_board.create_task("Water crops".into(), TaskCategory::DailyChore, None,
            String::new(), "Guest");
        assert_eq!(room.room_snapshot(false).len(), 2);
        room.leave_room_peer(P2pRole::Guest, host.peer_addr);
        assert!(!room.room_ready());
        assert!(room.room_snapshot(false).is_empty());
        assert!(room.peer_panels.is_empty());
        assert!(room.task_board.tasks.is_empty());
    }


    #[test]
    fn crdt_lww_merge_and_tombstone_prevent_resurrection() {
        let mut board_a = FarmTaskBoard::new();
        let mut board_b = FarmTaskBoard::new();

        let t1 = FarmTaskItem {
            id: "task-1".into(),
            title: "浇水".into(),
            category: TaskCategory::DailyChore,
            assignee: Some("Alice".into()),
            done: false,
            note: "温室优先".into(),
            updated_at_ms: 1000,
            updated_by: "Alice".into(),
            deleted: false,
        };
        assert!(board_a.merge_task(t1.clone()));
        assert!(board_b.merge_task(t1.clone()));

        // Concurrent edit at same timestamp: tie-breaker picks lexicographically higher updated_by ("Bob" > "Alice")
        let mut t1_bob = t1.clone();
        t1_bob.done = true;
        t1_bob.updated_by = "Bob".into();
        assert!(board_a.merge_task(t1_bob.clone()));
        assert!(board_a.tasks[0].done);

        // Older update must be rejected
        let mut t1_stale = t1.clone();
        t1_stale.updated_at_ms = 900;
        t1_stale.done = false;
        assert!(!board_a.merge_task(t1_stale));
        assert!(board_a.tasks[0].done);

        // Delete tombstone at t=2000 prevents stale upsert at t=1500 from resurrecting
        assert!(board_b.apply_delete("task-1", 2000, "Alice"));
        let mut t1_mid = t1.clone();
        t1_mid.updated_at_ms = 1500;
        assert!(!board_b.merge_task(t1_mid));
        assert!(board_b.active_tasks().is_empty());

        // Board sync converges both boards
        board_a.merge_board(board_b.tasks.clone());
        assert!(board_a.active_tasks().is_empty());
    }

    #[test]
    fn audit_installed_mods_classifies_clean_assist_cheat_and_god_mode() {
        let clean_mods = vec![
            ("Pathoschild.ContentPatcher".into(), "Content Patcher".into()),
            ("Pathoschild.LookupAnything".into(), "Lookup Anything".into()),
        ];
        let clean_rep = audit_installed_mods(
            &clean_mods,
            false,
            0,
            None,
            "hash123".into(),
            "p1".into(),
            "Alice".into(),
        );
        assert_eq!(clean_rep.overall_level, ModRiskLevel::Clean);
        assert!(clean_rep.flagged_mods.is_empty());

        let assist_mods = vec![
            ("Pathoschild.Automate".into(), "Automate".into()),
            ("Pathoschild.TractorMod".into(), "Tractor Mod".into()),
        ];
        let assist_rep = audit_installed_mods(
            &assist_mods,
            false,
            0,
            None,
            "hash123".into(),
            "p2".into(),
            "Bob".into(),
        );
        assert_eq!(assist_rep.overall_level, ModRiskLevel::AssistUtility);
        assert_eq!(assist_rep.flagged_mods.len(), 2);

        let cheat_mods = vec![
            ("CJBok.CheatsMenu".into(), "CJB Cheats Menu".into()),
            ("cantorsdust.TimeSpeed".into(), "TimeSpeed".into()),
            ("Pathoschild.ChestsAnywhere".into(), "Chests Anywhere".into()),
        ];
        let cheat_rep = audit_installed_mods(
            &cheat_mods,
            false,
            0,
            None,
            "hash999".into(),
            "p3".into(),
            "Charlie".into(),
        );
        assert_eq!(cheat_rep.overall_level, ModRiskLevel::CheatOrGodMode);
        assert_eq!(cheat_rep.flagged_mods.len(), 3);
        assert_eq!(cheat_rep.flagged_mods[0].level, ModRiskLevel::CheatOrGodMode);

        // Clean mods + JunimoBOX built-in God Mode used => CheatOrGodMode
        let god_rep = audit_installed_mods(
            &clean_mods,
            true,
            2,
            Some("一键补满体力".into()),
            "hash123".into(),
            "p4".into(),
            "Dana".into(),
        );
        assert_eq!(god_rep.overall_level, ModRiskLevel::CheatOrGodMode);
        assert!(god_rep.junimobox_god_mode_used);
        assert_eq!(god_rep.god_mode_action_count, 2);
    }

    #[test]
    fn preset_and_peer_store_persists_round_trip() {
        let dir = std::env::temp_dir().join(format!("junimobox_coop_hub_test_{}", now_ms()));
        let file = dir.join("coop_hub.json");

        let store = CoopHubStore {
            presets: vec![SavedCoopPreset {
                id: "preset-1".into(),
                name: "周五四人星露谷".into(),
                room_name: "星露夜话".into(),
                save_name: "FridayFarm_999".into(),
                transport_mode: "tailscale".into(),
                session_mode: "multiplayer".into(),
                max_players: Some(6),
                target_address: "100.64.0.12".into(),
                mod_profile_id: Some("known-profile".into()),
                mod_profile_name: "SVE联机包".into(),
                strict_anti_cheat: true,
                auto_share_panel: true,
                default_tasks: vec![("浇水".into(), TaskCategory::DailyChore)],
            }],
            saved_peers: vec![SavedCoopPeer {
                id: "peer-1".into(),
                nickname: "小王".into(),
                endpoint: "100.64.0.12:24650".into(),
                last_seen_ms: 42_000,
                online: true,
                last_room_name: Some("星露夜话".into()),
                note: "主力矿工".into(),
            }],
            friend_pair_keys: HashMap::new(),
            share_settings: PeerShareSettings {
                share_player_progress: true,
                share_junimobox_panel: true,
                share_shopping_checks: false,
                share_mod_integrity: true,
            },
        };

        save_coop_hub_store_to(&file, &store).expect("save should succeed");
        let loaded = load_coop_hub_store_from(&file);
        assert_eq!(loaded.presets.len(), 1);
        assert_eq!(loaded.presets[0].name, "周五四人星露谷");
        assert_eq!(loaded.presets[0].max_players, Some(6));
        assert_eq!(loaded.presets[0].mod_profile_id.as_deref(), Some("known-profile"));
        assert!(loaded.presets[0].target_address.is_empty());
        let mut legacy = serde_json::to_value(&store).unwrap();
        let preset = legacy["presets"][0].as_object_mut().unwrap();
        preset.remove("max_players");
        preset.remove("mod_profile_id");
        fs::write(&file, serde_json::to_vec(&legacy).unwrap()).unwrap();
        let legacy_on_disk = load_coop_hub_store_from(&file);
        assert!(legacy_on_disk.presets[0].target_address.is_empty());
        assert_eq!(legacy_on_disk.presets[0].max_players, None);
        assert_eq!(legacy_on_disk.presets[0].mod_profile_id, None);
        assert_eq!(loaded.saved_peers.len(), 1);
        assert_eq!(loaded.saved_peers[0].nickname, "小王");
        assert!(!loaded.saved_peers[0].online); // ephemeral flag reset on load
        assert!(!loaded.share_settings.share_shopping_checks);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn coop_hub_message_serde_round_trip_all_variants() {
        let task = FarmTaskItem {
            id: "t-1".into(),
            title: "交秋季节作物".into(),
            category: TaskCategory::BundleTurnIn,
            assignee: Some("Alice".into()),
            done: false,
            note: "还差南瓜".into(),
            updated_at_ms: 12345,
            updated_by: "Alice".into(),
            deleted: false,
        };
        let panel = PeerSharedPanel {
            peer_id: "100.64.0.2:55555".into(),
            peer_name: "Alice".into(),
            save_name: "StarFarm".into(),
            progress: Some(PeerProgressSnapshot {
                farmer_name: "Alice".into(),
                location: "Farm".into(),
                season_day_label: "第 1 年 秋 第 14 天".into(),
                money: 28_500,
                health: 115,
                max_health: 120,
                stamina: 210,
                max_stamina: 270,
                tool_upgrading: Some("金水壶".into()),
                tool_days_left: 1,
                geodes_in_bag: 9,
                active_orders_count: 2,
                fish_caught_count: 34,
                shipped_count: 58,
                bundles_done: 18,
                bundles_total: 30,
                perfection_pct: 42.5,
            }),
            panel: Some(SharedJunimoPanelData {
                shopping_checked_keys: vec!["seed:cranberry".into()],
                upcoming_cart_highlights: vec!["周五：红叶卷心菜种子 1000g".into()],
                upcoming_night_events: vec!["秋18 仙女事件".into()],
                next_rare_geode_hint: Some("第 4 颗万象晶球：五彩碎片".into()),
                fish_right_now_highlights: vec!["大眼鱼（雨夜·河流）".into()],
                crop_urgent_warnings: vec!["南瓜最晚今日种下".into()],
                active_special_orders: vec!["罗宾的硬木收集 45/80".into()],
            }),
            updated_at_ms: 55555,
        };
        let report = audit_installed_mods(
            &[("CJBok.CheatsMenu".into(), "CJB Cheats Menu".into())],
            false,
            0,
            None,
            "abcd1234".into(),
            "100.64.0.2:55555".into(),
            "Alice".into(),
        );

        let samples = vec![
            CoopHubMessage::TaskUpsert(task.clone()),
            CoopHubMessage::TaskDelete {
                id: "t-1".into(),
                updated_at_ms: 12346,
                by: "Alice".into(),
            },
            CoopHubMessage::TaskBoardSync(vec![task]),
            CoopHubMessage::PeerPanelUpdate(panel),
            CoopHubMessage::IntegrityReport(report),
            CoopHubMessage::ShoppingCheckSync {
                item_key: "seed:cranberry".into(),
                checked: true,
                by: "Alice".into(),
                updated_at_ms: 12347,
            },
            CoopHubMessage::RequestFullSync,
        ];

        for msg in samples {
            let encoded = msg.encode().expect("encode should succeed");
            let decoded = CoopHubMessage::decode(&encoded).expect("decode should succeed");
            assert_eq!(decoded, msg);
        }
    }
}
