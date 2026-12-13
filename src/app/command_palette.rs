//! Global Command Palette (Cmd+K / Ctrl+K): unified instant search across
//! app features/actions, installed Mods, Stardew villagers, items, and Wiki entries.

use super::*;
use crate::pixel_icons::PixelIcon;
use crate::theme::{mix, PARCHMENT_CARD};
use crate::wiki::WikiLang;
use egui::{Align, Color32, CursorIcon, Key, Layout, Margin, RichText, Sense, Stroke, Vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum PaletteKind {
    All,
    Feature,
    Mod,
    Villager,
    Item,
    Wiki,
}

impl PaletteKind {
    fn label(self) -> &'static str {
        match self {
            PaletteKind::All => "全部",
            PaletteKind::Feature => "功能",
            PaletteKind::Mod => "MOD",
            PaletteKind::Villager => "村民",
            PaletteKind::Item => "物品",
            PaletteKind::Wiki => "百科",
        }
    }

    fn badge_colors(self) -> (Color32, Color32) {
        match self {
            PaletteKind::Feature => (JUNIMO_SOFT, JUNIMO_GREEN),
            PaletteKind::Mod => (HONEY_SOFT, WOOD_DARK),
            PaletteKind::Villager => (Color32::from_rgb(245, 224, 240), Color32::from_rgb(138, 62, 128)),
            PaletteKind::Item => (Color32::from_rgb(220, 238, 252), Color32::from_rgb(44, 108, 166)),
            PaletteKind::Wiki => (BERRY_SOFT, BERRY_WARN),
            PaletteKind::All => (CREAM_CARD, INK_PRIMARY),
        }
    }
}

#[derive(Clone)]
pub(super) enum PaletteAction {
    GoView(ActiveView),
    GoModSubTab(usize),
    FocusMod(String),
    OpenVillager { en_key: String, zh_name: String },
    OpenWikiPage(String),
    SearchWiki(String),
    LaunchGame,
    BackupNow,
    OpenAddMod,
    CheckUpdates,
    OpenBugSolutions,
    OpenWebLogParser,
    ToggleHomeEdit,
    OpenLangModal,
    OpenChangelog,
}

#[derive(Clone)]
struct PaletteEntry {
    kind: PaletteKind,
    icon: PixelIcon,
    title: String,
    subtitle: String,
    shortcut: String,
    score: i32,
    action: PaletteAction,
}

#[derive(Default)]
pub(super) struct CommandPaletteState {
    pub(super) open: bool,
    pub(super) query: String,
    pub(super) filter: Option<PaletteKind>,
    pub(super) selected: usize,
    pub(super) focus_input: bool,
}

impl CommandPaletteState {
    pub(super) fn toggle(&mut self) {
        self.open = !self.open;
        if self.open {
            self.selected = 0;
            self.focus_input = true;
        }
    }

    pub(super) fn open_now(&mut self) {
        self.open = true;
        self.selected = 0;
        self.focus_input = true;
    }

    pub(super) fn close(&mut self) {
        self.open = false;
        self.focus_input = false;
    }
}

fn match_score(q: &str, primary: &str, secondary: &str) -> Option<i32> {
    if q.is_empty() {
        return Some(10);
    }
    let p = primary.to_lowercase();
    if p == q {
        return Some(120);
    }
    if p.starts_with(q) {
        return Some(95);
    }
    if p.contains(q) {
        return Some(75);
    }
    let s = secondary.to_lowercase();
    if s.contains(q) {
        return Some(50);
    }
    // Support space-separated multi-token matching across primary + secondary
    if q.contains(' ') {
        let combined = format!("{p} {s}");
        if q.split_whitespace().all(|tok| combined.contains(tok)) {
            return Some(60);
        }
    }
    None
}

struct PaletteFeature {
    title_zh: &'static str,
    title_en: &'static str,
    keywords_zh: &'static str,
    keywords_en: &'static str,
    icon: PixelIcon,
    shortcut: &'static str,
    action: PaletteAction,
}

const fn feature(
    title_zh: &'static str,
    title_en: &'static str,
    keywords_zh: &'static str,
    keywords_en: &'static str,
    icon: PixelIcon,
    shortcut: &'static str,
    action: PaletteAction,
) -> PaletteFeature {
    PaletteFeature { title_zh, title_en, keywords_zh, keywords_en, icon, shortcut, action }
}

// Titles, search keywords and actions share one list. Every action has an
// explicit English title, even where the general UI strings do not translate it.
const PALETTE_FEATURES: [PaletteFeature; 30] = [
    feature("首页", "Home", "Home 仪表盘 磁贴 启动游戏", "Dashboard · Bento tiles · Launch game", PixelIcon::Home, "1", PaletteAction::GoView(ActiveView::Home)),
    feature("星露谷百科", "Stardew Valley Wiki", "Wiki 词条 搜索 攻略", "Wiki articles · Search · Guides", PixelIcon::Book, "2", PaletteAction::GoView(ActiveView::Wiki)),
    feature("实时看板", "Live Dashboard", "农场看板 Dashboard 运势 天气 村民送礼", "Farm Board · Luck, weather & villager gifts", PixelIcon::Calendar, "3", PaletteAction::GoView(ActiveView::Dashboard)),
    feature("今日助手", "Today’s Assistant", "农场看板 RightNow 此刻可做 钓鱼 作物 倒计时", "Farm Board · Fish, crops & deadlines right now", PixelIcon::Parsnip, "", PaletteAction::GoView(ActiveView::RightNow)),
    feature("购物清单", "Shopping List", "农场看板 ShoppingList 献祭 完美度 清单", "Farm Board · Bundles, Perfection & shopping list", PixelIcon::Scroll, "", PaletteAction::GoView(ActiveView::ShoppingList)),
    feature("存档体检", "Save Checkup", "农场看板 Checkup 完美度 爷爷评价 收益精算", "Farm Board · Perfection, Grandpa & profit audit", PixelIcon::Heart, "", PaletteAction::GoView(ActiveView::Checkup)),
    feature("运势与预测", "Luck & Predictor", "农场看板 Predictor 种子预测 运势 矿层 晶球 猪车 垃圾桶", "Farm Board · Luck, mines, geodes & cart predictor", PixelIcon::Sparkle, "", PaletteAction::GoView(ActiveView::Predictor)),
    feature("MOD 库", "Mod Library", "Mods 模组管理 启用 禁用 冲突", "Mod Library · Enable, disable & resolve conflicts", PixelIcon::Chest, "4", PaletteAction::GoView(ActiveView::Mods)),
    feature("MOD 预设方案", "Mod Presets", "Presets 方案切换 模组包", "Mod Presets · Switch & share mod packs", PixelIcon::Chest, "", PaletteAction::GoModSubTab(1)),
    feature("多语言校验 (I18N)", "Translation Audit", "翻译检查 汉化 校验", "I18N Audit · Check missing keys & placeholders", PixelIcon::Book, "", PaletteAction::GoModSubTab(2)),
    feature("二分排错向导", "Mod Bisect Wizard", "Bisect 崩溃定位 二分法 VFS 排错", "Mod Bisect Wizard · Isolate crashing mods fast", PixelIcon::Alert, "", PaletteAction::GoModSubTab(3)),
    feature("N 网合集", "Nexus Collections", "Nexus Collections 整合包 FOMOD 队列", "Nexus Collections · FOMOD & download queue", PixelIcon::Sparkle, "", PaletteAction::GoModSubTab(4)),
    feature("联机", "Co-op", "Co-op P2P Tailscale 好友同玩 联机码", "Co-op P2P · LAN, STUN & Tailscale multiplayer", PixelIcon::Coop, "5", PaletteAction::GoView(ActiveView::P2p)),
    feature("存档备份", "Save Backups", "Backup 快照 恢复 自动备份", "Save Backups · Snapshots, rollback & slimming", PixelIcon::SaveBox, "6", PaletteAction::GoView(ActiveView::Backup)),
    feature("上帝编辑", "Save Editor", "Editor 金币 技能 背包 刷物品 实时修改", "Save Editor · Gold, skills, time & spawn items", PixelIcon::Coin, "7", PaletteAction::GoView(ActiveView::Editor)),
    feature("延迟摄影与布局", "Time-lapse & Layout", "工具棚 Studio Timelapse 农场全景 摄影", "Tool Shed · Farm planner & timelapse studio", PixelIcon::Camera, "8", PaletteAction::GoView(ActiveView::Studio)),
    feature("Live Photo 实况照片", "Live Photo", "工具棚 实况 照片 相框 小红书 导出 截屏", "Tool Shed · Live Photo capture & framed export", PixelIcon::Sparkle, "", PaletteAction::GoView(ActiveView::LivePhoto)),
    feature("快捷键热力图", "Keyboard Heatmap", "工具棚 Keybinds 按键占用 冲突 热力图", "Tool Shed · Keybind heatmap & conflict finder", PixelIcon::Keyboard, "", PaletteAction::GoView(ActiveView::Keybinds)),
    feature("排障工具 · 错位地形清理", "Diagnostics & Terrain Reset", "工具棚 Tools 日志短链 故障方案 诊断 错位地形 bushreset reset terrain", "Tool Shed · Diagnostics, logs & Reset Terrain", PixelIcon::Alert, "", PaletteAction::GoView(ActiveView::Tools)),
    feature("SMAPI 终端", "SMAPI Console", "Console 日志 控制台 报错 实时输出", "SMAPI Console · Live log & error output", PixelIcon::Keyboard, "", PaletteAction::GoView(ActiveView::SmapiTerminal)),
    feature("系统设置", "Settings", "Settings 主题 伴生Mod VFS 语言 关于", "Settings · Themes, Companion Mod, VFS & language", PixelIcon::Gear, "9", PaletteAction::GoView(ActiveView::Guide)),
    feature("启动星露谷游戏", "Launch Stardew Valley", "Launch Start SMAPI 运行游戏", "Launch Stardew Valley via SMAPI", PixelIcon::Junimo, "Enter", PaletteAction::LaunchGame),
    feature("立即备份存档", "Back Up Save Now", "Backup Now 快照", "Create an immediate save snapshot", PixelIcon::SaveBox, "B", PaletteAction::BackupNow),
    feature("添加 / 导入 Mod", "Add / Import Mod", "Install Add Mod 压缩包 Nexus 链接", "Import archives, folders or Nexus links", PixelIcon::Chest, "I", PaletteAction::OpenAddMod),
    feature("后台检查 Mod 更新", "Check Mod Updates", "Check Updates 刷新 兼容性", "Check mod updates & SMAPI compatibility", PixelIcon::Sparkle, "R", PaletteAction::CheckUpdates),
    feature("常见故障方案库", "Troubleshooting Guides", "Bug Solutions 闪退 白屏 排查", "Troubleshooting guides for crashes & errors", PixelIcon::Alert, "", PaletteAction::OpenBugSolutions),
    feature("解析 smapi.io 网页日志", "Parse SMAPI Web Log", "Web Log Parser 诊断评分", "Parse smapi.io/log links & score mod health", PixelIcon::Search, "", PaletteAction::OpenWebLogParser),
    feature("自定义首页布局", "Edit Home Layout", "Edit Home Layout 拖拽 隐藏 磁贴", "Drag, resize & toggle Home Bento tiles", PixelIcon::Gear, "", PaletteAction::ToggleHomeEdit),
    feature("切换界面语言", "Switch UI Language", "Language 简体 繁体 English 日本語", "Switch UI language", PixelIcon::Book, "", PaletteAction::OpenLangModal),
    feature("查看更新日志", "View Changelog", "Changelog 版本记录", "View release notes & changelog", PixelIcon::Scroll, "", PaletteAction::OpenChangelog),
];

fn feature_title(feature: &PaletteFeature, lang: AppLang) -> std::borrow::Cow<'static, str> {
    if lang == AppLang::En {
        std::borrow::Cow::Borrowed(feature.title_en)
    } else {
        i18n::tr_pair(feature.title_zh, feature.title_en)
    }
}

fn feature_score(feature: &PaletteFeature, query: &str, title: &str) -> Option<i32> {
    let keywords = format!("{} {} {} {}", feature.title_zh, feature.title_en, feature.keywords_zh, feature.keywords_en);
    match_score(query, title, &keywords)
}

impl JunimoApp {
    fn build_palette_entries(&self, q_raw: &str, filter: PaletteKind) -> Vec<PaletteEntry> {
        let q = q_raw.trim().to_lowercase();
        let prefer_zh = i18n::active_lang().is_chinese();
        let mut out: Vec<PaletteEntry> = Vec::with_capacity(40);

        // 1. Features & Quick Actions (shortcuts unified with NAV_SHORTCUTS & platform modifier)
        if matches!(filter, PaletteKind::All | PaletteKind::Feature) {
            let sc_or_empty = |k: &str| if k.is_empty() { String::new() } else { super::shortcut_hint(k) };
            let is_en = !i18n::active_lang().is_chinese();
            for feature in &PALETTE_FEATURES {
                if matches!(feature.action, PaletteAction::GoView(ActiveView::Editor)) && !self.config.god_mode_enabled {
                    continue;
                }
                let title = feature_title(feature, i18n::active_lang());
                if let Some(score) = feature_score(feature, &q, &title) {
                    out.push(PaletteEntry {
                        kind: PaletteKind::Feature,
                        icon: feature.icon,
                        title: title.into_owned(),
                        subtitle: if is_en { feature.keywords_en } else { feature.keywords_zh }.to_string(),
                        shortcut: sc_or_empty(feature.shortcut),
                        score: score + if q.is_empty() { 20 } else { 15 },
                        action: feature.action.clone(),
                    });
                }
            }
        }

        // 2. Installed Mods (only when query non-empty or specifically filtering Mods)
        if matches!(filter, PaletteKind::All | PaletteKind::Mod)
            && (!q.is_empty() || filter == PaletteKind::Mod)
        {
            let mut mod_hits: Vec<PaletteEntry> = Vec::new();
            for m in &self.mods {
                if is_smapi_builtin_mod(m) {
                    continue;
                }
                let secondary = format!(
                    "{} {} {} {}",
                    m.author,
                    m.dir_name,
                    m.unique_ids.first().map(|s| s.as_str()).unwrap_or(""),
                    m.category.label()
                );
                if let Some(score) = match_score(&q, &m.name, &secondary) {
                    let state_lbl = if m.enabled { "已启用" } else { "已禁用" };
                    mod_hits.push(PaletteEntry {
                        kind: PaletteKind::Mod,
                        icon: PixelIcon::Chest,
                        title: m.name.clone(),
                        subtitle: format!(
                            "{} · v{} · {}",
                            i18n::localize_str(state_lbl),
                            m.version,
                            m.author
                        ),
                        shortcut: String::new(),
                        score: score + if m.enabled { 5 } else { 0 },
                        action: PaletteAction::FocusMod(m.name.clone()),
                    });
                }
            }
            mod_hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
            mod_hits.truncate(if filter == PaletteKind::Mod { 24 } else { 8 });
            out.extend(mod_hits);
        }

        // 3. Stardew Villagers (from GiftCatalog)
        if matches!(filter, PaletteKind::All | PaletteKind::Villager)
            && (!q.is_empty() || filter == PaletteKind::Villager)
        {
            let mut npc_hits: Vec<PaletteEntry> = Vec::new();
            for npc in self.gift_guide.catalog.all_npcs() {
                let primary = if prefer_zh && !npc.zh_name.is_empty() {
                    npc.zh_name.as_str()
                } else {
                    npc.npc_key.as_str()
                };
                let loved_preview: String = npc
                    .loved
                    .iter()
                    .take(3)
                    .map(|g| g.label(prefer_zh))
                    .collect::<Vec<_>>()
                    .join("、");
                let secondary = format!("{} {} {}", npc.npc_key, npc.zh_name, loved_preview);
                if let Some(score) = match_score(&q, primary, &secondary) {
                    npc_hits.push(PaletteEntry {
                        kind: PaletteKind::Villager,
                        icon: PixelIcon::Heart,
                        title: if !npc.zh_name.is_empty() && npc.zh_name != npc.npc_key {
                            format!("{} ({})", npc.zh_name, npc.npc_key)
                        } else {
                            npc.npc_key.clone()
                        },
                        subtitle: format!("最爱：{loved_preview}"),
                        shortcut: String::new(),
                        score,
                        action: PaletteAction::OpenVillager {
                            en_key: npc.npc_key.clone(),
                            zh_name: npc.zh_name.clone(),
                        },
                    });
                }
            }
            npc_hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
            npc_hits.truncate(if filter == PaletteKind::Villager { 24 } else { 6 });
            out.extend(npc_hits);
        }

        // 4. Items (from GiftCatalog item index)
        if matches!(filter, PaletteKind::All | PaletteKind::Item)
            && (!q.is_empty() || filter == PaletteKind::Item)
        {
            let mut item_hits: Vec<PaletteEntry> = Vec::new();
            for (en, zh) in self.gift_guide.catalog.all_items() {
                let primary = if prefer_zh && !zh.is_empty() { zh } else { en };
                let secondary = format!("{en} {zh}");
                if let Some(score) = match_score(&q, primary, &secondary) {
                    let wiki_target = if prefer_zh && !zh.is_empty() {
                        zh.to_string()
                    } else {
                        en.to_string()
                    };
                    item_hits.push(PaletteEntry {
                        kind: PaletteKind::Item,
                        icon: PixelIcon::Parsnip,
                        title: if !zh.is_empty() && zh != en {
                            format!("{zh} ({en})")
                        } else {
                            en.to_string()
                        },
                        subtitle: i18n::localize_str("在星露谷百科中查看物品详情").into_owned(),
                        shortcut: String::new(),
                        score: score - 2,
                        action: PaletteAction::OpenWikiPage(wiki_target),
                    });
                }
            }
            item_hits.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.title.cmp(&b.title)));
            item_hits.truncate(if filter == PaletteKind::Item { 24 } else { 6 });
            out.extend(item_hits);
        }

        // 5. Wiki quick topics + local disk cache hits + direct Wiki search fallback
        if matches!(filter, PaletteKind::All | PaletteKind::Wiki) {
            let wiki_lang = if prefer_zh { WikiLang::Zh } else { WikiLang::En };
            let mut seen_titles: std::collections::HashSet<String> = std::collections::HashSet::new();
            for (label, page_title) in wiki_lang.quick_topics() {
                if let Some(score) = match_score(&q, label, page_title) {
                    seen_titles.insert(page_title.to_lowercase());
                    out.push(PaletteEntry {
                        kind: PaletteKind::Wiki,
                        icon: PixelIcon::Book,
                        title: (*label).to_string(),
                        subtitle: format!("百科词条 · {page_title}"),
                        shortcut: String::new(),
                        score: score - 4,
                        action: PaletteAction::OpenWikiPage((*page_title).to_string()),
                    });
                }
            }
            if !q.is_empty() {
                for hit in self.wiki.local_matches(&q).into_iter().take(6) {
                    if seen_titles.insert(hit.title.to_lowercase()) {
                        out.push(PaletteEntry {
                            kind: PaletteKind::Wiki,
                            icon: PixelIcon::Book,
                            title: hit.title.clone(),
                            subtitle: if hit.snippet.is_empty() {
                                "本地缓存百科词条".to_string()
                            } else {
                                hit.snippet
                            },
                            shortcut: String::new(),
                            score: 65,
                            action: PaletteAction::OpenWikiPage(hit.title),
                        });
                    }
                }
                out.push(PaletteEntry {
                    kind: PaletteKind::Wiki,
                    icon: PixelIcon::Search,
                    title: format!("在星露谷百科中搜索「{}」", q_raw.trim()),
                    subtitle: "按回车立即联网检索全部百科源".to_string(),
                    shortcut: "↵".to_string(),
                    score: 1,
                    action: PaletteAction::SearchWiki(q_raw.trim().to_string()),
                });
            }
        }

        out.sort_by(|a, b| b.score.cmp(&a.score));
        out.truncate(26);
        out
    }

    fn execute_palette_action(&mut self, action: PaletteAction) {
        match action {
            PaletteAction::GoView(ActiveView::Editor) if !self.config.god_mode_enabled => return,
            PaletteAction::GoView(v) => {
                if matches!(v, ActiveView::Backup | ActiveView::Editor) {
                    self.refresh_backups();
                }
                self.view = v;
                self.view_switched_at = Instant::now();
            }
            PaletteAction::GoModSubTab(sub) => {
                self.view = ActiveView::Mods;
                self.mods_sub_tab = sub;
                if sub == 2 && !self.i18n_audit_scanned {
                    self.start_i18n_audit_scan();
                }
                self.view_switched_at = Instant::now();
            }
            PaletteAction::FocusMod(name) => {
                self.view = ActiveView::Mods;
                self.mods_sub_tab = 0;
                self.filter = FilterTab::All;
                self.category_filter = None;
                self.custom_cat_filter = None;
                self.tag_filter = None;
                self.search = name;
                self.view_switched_at = Instant::now();
            }
            PaletteAction::OpenVillager { en_key, zh_name } => {
                let has_dashboard = self.companion.is_live_save_loaded() || !self.cached_dashboards.is_empty();
                let prefer_zh = i18n::active_lang().is_chinese();
                if has_dashboard {
                    self.view = ActiveView::Dashboard;
                    self.dashboard_sub_tab = 1;
                    self.dashboard_npc_search = if prefer_zh && !zh_name.is_empty() {
                        zh_name
                    } else {
                        en_key
                    };
                    self.dashboard_only_untalked_npcs = false;
                    self.dashboard_only_giftable_loved_npcs = false;
                } else {
                    self.view = ActiveView::Wiki;
                    let lang = if prefer_zh { WikiLang::Zh } else { WikiLang::En };
                    let page = if prefer_zh && !zh_name.is_empty() { zh_name } else { en_key };
                    self.wiki.open_page(lang, page, false, true);
                }
                self.view_switched_at = Instant::now();
            }
            PaletteAction::OpenWikiPage(title) => {
                self.view = ActiveView::Wiki;
                let lang = if i18n::active_lang().is_chinese() { WikiLang::Zh } else { WikiLang::En };
                self.wiki.open_page(lang, title, false, true);
                self.view_switched_at = Instant::now();
            }
            PaletteAction::SearchWiki(q) => {
                self.view = ActiveView::Wiki;
                self.wiki.query = q;
                self.wiki.trigger_search();
                self.view_switched_at = Instant::now();
            }
            PaletteAction::LaunchGame => self.start_embedded_smapi(),
            PaletteAction::BackupNow => self.run_save_backup("命令面板备份"),
            PaletteAction::OpenAddMod => {
                self.view = ActiveView::Mods;
                self.open_add_mod_entry();
            }
            PaletteAction::CheckUpdates => {
                self.reload_mods();
                self.start_silent_batch_update_check();
                self.set_status("正在后台检查 Mod 更新…", false);
            }
            PaletteAction::OpenBugSolutions => self.show_bug_solutions_modal = true,
            PaletteAction::OpenWebLogParser => self.show_web_log_modal = true,
            PaletteAction::ToggleHomeEdit => {
                self.view = ActiveView::Home;
                self.home_edit_mode = !self.home_edit_mode;
                self.view_switched_at = Instant::now();
            }
            PaletteAction::OpenLangModal => self.show_lang_modal = true,
            PaletteAction::OpenChangelog => self.show_changelog_modal = true,
        }
    }

    pub(super) fn render_command_palette_modal(&mut self, ctx: &egui::Context) {
        if !self.command_palette.open {
            return;
        }

        let screen = ctx.screen_rect();
        let mut close_req = stardew_modal_backdrop(ctx, "cmd_palette_backdrop", 175);

        let filter = self.command_palette.filter.unwrap_or(PaletteKind::All);
        let entries = self.build_palette_entries(&self.command_palette.query, filter);
        if self.command_palette.selected >= entries.len() {
            self.command_palette.selected = entries.len().saturating_sub(1);
        }

        // Keyboard navigation (Up / Down / Enter)
        let (move_up, move_down, confirm, pointer_moved) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                i.key_pressed(Key::Enter),
                i.pointer.delta() != Vec2::ZERO,
            )
        });
        if move_up && !entries.is_empty() {
            self.command_palette.selected = if self.command_palette.selected == 0 {
                entries.len() - 1
            } else {
                self.command_palette.selected - 1
            };
        }
        if move_down && !entries.is_empty() {
            self.command_palette.selected = (self.command_palette.selected + 1) % entries.len();
        }

        let mut chosen: Option<PaletteAction> = None;
        let search_id = egui::Id::new("cmd_palette_search");
        if confirm && ctx.memory(|m| m.focused().is_none_or(|id| id == search_id)) {
            if let Some(e) = entries.get(self.command_palette.selected) {
                chosen = Some(e.action.clone());
            }
        }

        let modal_w = (screen.width() - 48.0).clamp(440.0, 660.0);
        let top_y = (screen.top() + screen.height() * 0.11).max(36.0);

        egui::Area::new(egui::Id::new("cmd_palette_modal"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .fixed_pos(egui::Pos2::new(screen.center().x - modal_w * 0.5, top_y))
            .movable(false)
            .show(ctx, |ui| {
                ui.set_width(modal_w);
                stardew_panel(ui, |ui| {
                    // Header + search input
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Search, 2.2);
                        let input_w = (ui.available_width() - 56.0).max(200.0);
                        let edit = ui.add_sized(
                            Vec2::new(input_w, 32.0),
                            egui::TextEdit::singleline(&mut self.command_palette.query)
                                .id(search_id)
                                .hint_text(i18n::localize_str("搜索 Mod、村民、物品、Wiki 词条或功能入口…").as_ref()),
                        );
                        if self.command_palette.focus_input {
                            edit.request_focus();
                            self.command_palette.focus_input = false;
                        }
                        if edit.changed() {
                            self.command_palette.selected = 0;
                        }
                        if pixel_chip_button(ui, "Esc", PixelBtnStyle::Parchment).clicked() {
                            close_req = true;
                        }
                    });

                    ui.add_space(6.0);

                    // Category filter pills
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        for kind in [
                            PaletteKind::All,
                            PaletteKind::Feature,
                            PaletteKind::Mod,
                            PaletteKind::Villager,
                            PaletteKind::Item,
                            PaletteKind::Wiki,
                        ] {
                            let active = filter == kind;
                            if pixel_chip_button(
                                ui,
                                kind.label(),
                                if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                            )
                            .clicked()
                            {
                                self.command_palette.filter = Some(kind);
                                self.command_palette.selected = 0;
                            }
                        }
                    });

                    ui.add_space(8.0);

                    // Results list
                    let list_h = (screen.height() * 0.52).clamp(220.0, 410.0);
                    egui::ScrollArea::vertical()
                        .id_salt("cmd_palette_results")
                        .max_height(list_h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if entries.is_empty() {
                                ui.add_space(24.0);
                                ui.vertical_centered(|ui| {
                                    ui.label(
                                        RichText::new(i18n::localize_str("没有找到匹配项，试试切换关键词或分类。").as_ref())
                                            .size(13.0)
                                            .color(INK_MUTED),
                                    );
                                });
                            }
                            for (idx, entry) in entries.iter().enumerate() {
                                let is_sel = idx == self.command_palette.selected;
                                let bg = if is_sel {
                                    mix(JUNIMO_SOFT, PARCHMENT_HI, 0.35)
                                } else {
                                    PARCHMENT_CARD
                                };
                                let border = if is_sel { JUNIMO_GREEN } else { WOOD_BORDER };
                                let resp = egui::Frame::new()
                                    .fill(bg)
                                    .stroke(Stroke::new(if is_sel { 2.0_f32 } else { 1.0_f32 }, border))
                                    .inner_margin(Margin::symmetric(10, 7))
                                    .show(ui, |ui| {
                                        ui.set_width((modal_w - 48.0).max(320.0));
                                        ui.horizontal(|ui| {
                                            draw_pixel_icon(ui, entry.icon, 2.0);
                                            ui.add_space(4.0);
                                            let (badge_bg, badge_fg) = entry.kind.badge_colors();
                                            pixel_badge(ui, entry.kind.label(), badge_bg, badge_fg);
                                            ui.add_space(4.0);
                                            ui.vertical(|ui| {
                                                ui.spacing_mut().item_spacing.y = 1.0;
                                                pixel_bold_label(ui, &entry.title, 13.5, INK_PRIMARY);
                                                if !entry.subtitle.is_empty() {
                                                    let sub = crate::theme::truncate_ellipsis(&entry.subtitle, 52);
                                                    ui.label(RichText::new(sub).size(11.5).color(INK_MUTED));
                                                }
                                            });
                                            if !entry.shortcut.is_empty() {
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    pixel_badge(ui, &entry.shortcut, CREAM_CARD, WOOD_DARK);
                                                });
                                            }
                                        });
                                    })
                                    .response
                                    .interact(Sense::click())
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                // A stationary pointer must not undo a keyboard selection
                                // during repaint or when the selected row scrolls into view.
                                if pointer_moved && !move_up && !move_down && resp.hovered() {
                                    self.command_palette.selected = idx;
                                    ctx.request_repaint();
                                }
                                if resp.clicked() {
                                    chosen = Some(entry.action.clone());
                                }
                                if is_sel && (move_up || move_down) {
                                    resp.scroll_to_me(Some(Align::Center));
                                }
                                ui.add_space(4.0);
                            }
                        });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let key_hint = if cfg!(target_os = "macos") { "⌘K" } else { "Ctrl+K" };
                        ui.label(
                            RichText::new(format!("{key_hint} {}", crate::i18n::localize_str("开关 · ↑↓ 选择 · Enter 打开 · Esc 关闭")))
                                .size(11.5)
                                .color(INK_MUTED),
                        );
                    });
                });
            });

        if close_req {
            self.command_palette.close();
        } else if let Some(act) = chosen {
            self.command_palette.close();
            self.execute_palette_action(act);
        }
    }
}

#[cfg(test)]
mod feature_tests {
    use super::*;

    #[test]
    fn editor_search_and_cached_actions_require_opt_in() {
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(egui::Context::default()));
        for enabled in [true, false] {
            app.config.god_mode_enabled = enabled;
            let items = app.build_palette_entries("Save Editor", PaletteKind::Feature);
            assert_eq!(items.iter().any(|item| matches!(item.action, PaletteAction::GoView(ActiveView::Editor))), enabled);
        }
        app.view = ActiveView::Home;
        app.execute_palette_action(PaletteAction::GoView(ActiveView::Editor));
        assert_eq!(app.view, ActiveView::Home);
        assert!(!app.show_god_mode_confirm_modal);
    }

    #[test]
    fn every_feature_has_a_specific_searchable_english_title() {
        let mut titles = std::collections::HashSet::new();
        for feature in &PALETTE_FEATURES {
            let title = feature_title(feature, AppLang::En);
            assert!(!title.trim().is_empty());
            assert!(!title.chars().any(|ch| matches!(ch, '\u{3400}'..='\u{9fff}')));
            assert!(titles.insert(title.to_string()), "duplicate English title: {title}");
            assert_eq!(feature_score(feature, &title.to_lowercase(), &title), Some(120));
            assert!(feature_score(feature, &feature.title_zh.to_lowercase(), &title).is_some());
        }
    }
}
