//! First-run onboarding as a full-screen animated farm scene (one idea per page, typewriter
//! dialog box, Junimo narrator, crops that grow as you progress), plus a spotlight feature tour
//! that dims the window and points at one sidebar control at a time with a pixel arrow and a
//! small explanation bubble.

use super::*;
use crate::pixel_icons::{draw_pixel_icon, paint_pixel_icon_at, PixelIcon};
use crate::seasons::{current_season, Season};
use crate::theme::{
    hash32, mix, notched_fill, pixel_box, slot_frame, wood_frame, PixelShapes, AUTUMN_ORANGE,
    AUTUMN_RED, BERRY_HI, BERRY_LO, BLOSSOM_PINK, DROP_SHADOW, GOLD_COIN, GOLD_HI, GOLD_LO, ICE_BLUE,
    JUNIMO_HI, JUNIMO_LO, PARCHMENT_CARD, SNOW_SHADE, SNOW_WHITE, SOIL_DARK, SOIL_MID, WOOD_LIGHT,
    WOOD_MID, WOOD_OUTLINE,
};
use egui::{Align2, FontFamily, FontId, Id, Order, Pos2, Rect, Sense, Shape, UiBuilder};
use std::f32::consts::{PI, TAU};

#[cfg(target_os = "linux")]
mod linux_desktop;
mod welcome;

const WEB: usize = 3;
const NEXUS_KEY: usize = 4;
const FRAMEWORKS: usize = 5;
pub(super) const CHECKUP: usize = 6;
pub(super) const OB_LAST: usize = 7;
/// Backdrop time of day per page: dawn → noon → sunset → starry night with fireworks.
const OB_PHASE: [f32; OB_LAST + 1] = [0.0, 0.17, 0.32, 0.44, 0.56, 0.68, 0.80, 1.0];
const OB_HERO: [PixelIcon; OB_LAST + 1] = [
    PixelIcon::Junimo,
    PixelIcon::Home,
    PixelIcon::Sparkle,
    PixelIcon::Update,
    PixelIcon::Scroll,
    PixelIcon::Chest,
    PixelIcon::Search,
    PixelIcon::Stardrop,
];
/// Typewriter speed (characters per second).
const TYPE_CPS: f32 = 38.0;
const JUNIMO_COLORS: [Color32; 5] = [
    JUNIMO_GREEN,
    GOLD_COIN,
    BLOSSOM_PINK,
    Color32::from_rgb(98, 166, 226),
    Color32::from_rgb(168, 84, 198),
];

/// Simplified Chinese / English pair; Traditional is derived automatically.
pub(super) fn t(zh: &'static str, en: &'static str) -> std::borrow::Cow<'static, str> {
    i18n::tr_pair(zh, en)
}

// ============================================================================
// Spotlight feature tour types
// ============================================================================

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum TourAnchor {
    Calendar,
    Nav(ActiveView),
    DualLaunch,
    Launch,
}

pub(super) struct TourState {
    step: usize,
    step_at: Instant,
    /// Spotlight rect when the step changed (the hole glides from here to the new target).
    from: Option<Rect>,
    /// Spotlight rect drawn on the last frame.
    drawn: Option<Rect>,
    /// Step whose page has already been switched to behind the spotlight.
    entered: Option<usize>,
    return_view: ActiveView,
}

struct TourStop {
    anchor: TourAnchor,
    icon: PixelIcon,
    title: (&'static str, &'static str),
    body: (&'static str, &'static str),
}

const TOUR_STOPS: [TourStop; 11] = [
    TourStop {
        anchor: TourAnchor::Nav(ActiveView::Home),
        icon: PixelIcon::Home,
        title: ("首页", "Home"),
        body: (
            "一屏看全：启动按钮、今日运势、Mod 数量和报错修复。每块磁贴都能点。",
            "Everything at a glance: launch, today's luck, mod counts and fixes. Every tile is clickable.",
        ),
    },
    TourStop {
        anchor: TourAnchor::Nav(ActiveView::Wiki),
        icon: PixelIcon::Book,
        title: ("百科", "Wiki"),
        body: (
            "不用开浏览器，直接查星露谷 Wiki。",
            "Look things up on the Stardew Valley Wiki without opening a browser.",
        ),
    },
    TourStop {
        anchor: TourAnchor::Nav(ActiveView::Dashboard),
        icon: PixelIcon::Calendar,
        title: ("农场看板", "Farm board"),
        body: (
            "游戏开着时看运势、天气和收益；不开游戏也能给存档体检，看完美度和爷爷的评价。",
            "Perfection Tracker & Live Companion: live luck, weather and earnings while you play, plus Grandpa's evaluation.",
        ),
    },
    TourStop {
        anchor: TourAnchor::Nav(ActiveView::Mods),
        icon: PixelIcon::Chest,
        title: ("MOD 库", "Mod library"),
        body: (
            "所有 Mod 都在这里：启用、停用、更新、查依赖。把压缩包直接拖进窗口就能安装。",
            "All your mods live here: enable, disable, update, check dependencies. Drop a zip onto the window to install.",
        ),
    },
    TourStop {
        anchor: TourAnchor::Nav(ActiveView::P2p),
        icon: PixelIcon::Coop,
        title: ("联机", "Co-op"),
        body: (
            "和朋友联机前，先比对双方的 Mod，缺的可以直接互传。",
            "Before playing together, compare mods with friends and send each other what's missing.",
        ),
    },
    TourStop {
        anchor: TourAnchor::Nav(ActiveView::Backup),
        icon: PixelIcon::SaveBox,
        title: ("存档备份", "Save backups"),
        body: (
            "自动备份存档，还能一键回到游戏里的「昨天」。",
            "Backs up saves automatically, and can roll back to in-game \"yesterday\" in one click.",
        ),
    },
    TourStop {
        anchor: TourAnchor::Nav(ActiveView::Editor),
        icon: PixelIcon::Coin,
        title: ("上帝编辑", "Save Editor"),
        body: (
            "开启后可修改金币、技能和时间，并发放物品。",
            "Enable to edit gold, skills, and time, and add items.",
        ),
    },
    TourStop {
        anchor: TourAnchor::Nav(ActiveView::Studio),
        icon: PixelIcon::Gear,
        title: ("工具棚", "Tool shed"),
        body: (
            "小工具都放在这里：农场延迟摄影、快捷键冲突图，还有日志和故障排查。",
            "Handy extras: farm timelapse, a keybind clash map, and log and troubleshooting tools.",
        ),
    },
    TourStop {
        anchor: TourAnchor::Nav(ActiveView::Guide),
        icon: PixelIcon::Gear,
        title: ("系统设置", "Settings"),
        body: (
            "语言、游戏路径、备份和 Nexus 都在这里改。想再看一遍导览，也在这里。",
            "Language, game paths, backups and Nexus. You can replay this tour from here too.",
        ),
    },
    TourStop {
        anchor: TourAnchor::DualLaunch,
        icon: PixelIcon::Coop,
        title: ("一键双开", "Dual launch"),
        body: (
            "同时打开两个游戏窗口，方便自己测试联机。",
            "Opens two game windows at once, handy for testing co-op on your own.",
        ),
    },
    TourStop {
        anchor: TourAnchor::Launch,
        icon: PixelIcon::Junimo,
        title: ("启动游戏", "Play"),
        body: (
            "准备好了就点这里，通过 SMAPI 启动星露谷。祝你玩得开心！",
            "When you're ready, click here to start Stardew Valley through SMAPI. Have fun!",
        ),
    },
];

#[derive(Clone, Copy)]
enum TourNav {
    Next,
    Prev,
    Skip,
}

// ============================================================================
// Onboarding
// ============================================================================

impl JunimoApp {
    pub(super) fn open_onboarding(&mut self) {
        self.onboarding_language = None;
        self.tour = None;
        self.show_onboarding = true;
        self.onboarding_step = 0;
        self.onboarding_god_mode = None;
        self.onboarding_update_channel = None;
        self.update_channel_confirmation = None;
        self.onboarding_furthest = 0;
        self.onboarding_dir = 1.0;
        self.onboarding_more = false;
        self.onboarding_step_at = Instant::now();
    }

    pub(super) fn ob_go(&mut self, step: usize) {
        let step = step.min(OB_LAST);
        if step == self.onboarding_step {
            return;
        }
        if self.onboarding_step == OB_LAST && step < OB_LAST {
            self.onboarding_god_mode = None;
            self.onboarding_update_channel = None;
            self.update_channel_confirmation = None;
        }
        self.onboarding_dir = if step > self.onboarding_step { 1.0 } else { -1.0 };
        self.onboarding_step = step;
        self.onboarding_furthest = self.onboarding_furthest.max(step);
        self.onboarding_more = false;
        self.onboarding_step_at = Instant::now();
    }

    fn ob_commit_editor_choice(&mut self) {
        if let Some(enabled) = self.onboarding_god_mode.take() {
            if !self.config.onboarding_dismissed && self.onboarding_step == OB_LAST {
                self.config.god_mode_enabled = enabled;
            }
        }
    }

    fn ob_finish(&mut self, start_tour: bool) {
        let first_run = !self.config.onboarding_dismissed;
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        let previous_editor = self.config.god_mode_enabled;
        self.ob_commit_editor_choice();
        self.config.onboarding_dismissed = true;
        self.update_channel_confirmation = None;
        let check = self.config.auto_check_updates;
        let changed = self.onboarding_update_channel.take()
            .is_some_and(|channel| self.switch_update_channel(channel, check));
        if !changed {
            self.config.save();
            if first_run && check {
                self.begin_selected_channel_check();
            }
        }
        #[cfg(any(target_os = "macos", target_os = "linux"))]
        if first_run {
            if let Err(error) = self.config.finish_portable_setup() {
                self.config.onboarding_dismissed = false;
                self.config.god_mode_enabled = previous_editor;
                self.config.save();
                self.set_status(error.to_string(), true);
                return;
            }
        }
        self.apply_companion_install_toggle();
        self.show_onboarding = false;
        if start_tour {
            self.start_feature_tour();
        }
    }

    fn ob_import_backup(&mut self) {
        let Some(file) = rfd::FileDialog::new()
            .set_title(crate::i18n::localize_str("选择 JunimoBOX 备份配置 (config.json)").as_ref())
            .add_filter(crate::i18n::localize_str("配置文件").as_ref(), &["json"])
            .pick_file()
        else {
            return;
        };
        match AppConfig::import_from_backup_file(&file) {
            Ok(cfg) => {
                self.config = cfg;
                if let Some(g) = self.config.active_game_dir() {
                    self.paths = GamePaths::from_game_dir(g);
                }
                self.reload_mods();
                self.refresh_backups();
                self.onboarding_god_mode = None;
                self.onboarding_update_channel = None;
                self.update_channel_confirmation = None;
                self.show_onboarding = false;
                if self.config.auto_check_updates {
                    self.begin_selected_channel_check();
                }
                self.set_status("已成功恢复 JunimoBOX 备份配置", false);
            }
            Err(e) => self.set_status(e, true),
        }
    }

    fn ob_texts(&self, step: usize) -> (std::borrow::Cow<'static, str>, std::borrow::Cow<'static, str>) {
        match step {
            0 => (
                t("嗨，欢迎来到祝尼魔盒子！", "Hi, welcome to JunimoBOX!"),
                t("先确认游戏位置，再按需选择功能。", "Locate your game, then choose the features you need."),
            ),
            1 if self.paths.game_dir.is_some() => (
                t("确认游戏目录与 SMAPI", "Confirm Game & SMAPI"),
                t(
                    "已检测到你的星露谷目录。核对路径与 SMAPI 状态，没问题就下一步。",
                    "Stardew Valley was found below. Verify the path and SMAPI status, then continue.",
                ),
            ),
            1 => (
                t("定位星露谷与 SMAPI", "Locate Stardew Valley & SMAPI"),
                t(
                    "请帮我指一下游戏装在哪里，并确认 SMAPI 已就绪。",
                    "Point me to your Stardew Valley folder and make sure SMAPI is ready.",
                ),
            ),
            2 => (
                t("小帮手与存档保护", "Companion & Save Backups"),
                t("选择游戏内功能和备份频率。", "Choose in-game tools and backup frequency."),
            ),
            WEB => (
                t("网页一键安装", "One-click web installs"),
                t("可选。让 JunimoBOX 接收 Nexus 的下载链接。", "Optional. Open Nexus download links with JunimoBOX."),
            ),
            NEXUS_KEY => (
                "Nexus API Key".into(),
                t("可选。仅导入本地文件可跳过。", "Optional. Skip if you only import local files."),
            ),
            FRAMEWORKS => (
                t("安装前置模组", "Install prerequisites"),
                t("可选。只需安装你的模组要求的框架。", "Optional. Install only the frameworks your mods require."),
            ),
            CHECKUP => (
                t("性能检测", "Performance check"),
                t("可选。在本机检查处理器、内存和磁盘。", "Optional. Check CPU, memory and storage locally."),
            ),
            _ => (
                t("一切就绪！", "All set!"),
                t(
                    "农场准备好了。要不要我花一分钟，带你认识一下各个功能？",
                    "Your farm is ready. Want a one-minute tour of what everything does?",
                ),
            ),
        }
    }

    /// Full-screen animated onboarding (mandatory; can be bypassed only by importing a backup).
    pub(super) fn render_onboarding_overlay(&mut self, ctx: &egui::Context) {
        let screen = ctx.screen_rect();
        let time = ctx.input(|i| i.time) as f32;
        let focused = ctx.input(|i| i.focused);
        ctx.request_repaint_after(Duration::from_millis(if focused { 33 } else { 400 }));

        // Keyboard: → / Enter = next, ← = back (ignored while a text field has focus)
        if self.update_channel_confirmation.is_none() && ctx.memory(|m| m.focused().is_none()) {
            let (fwd, back) = ctx.input(|i| {
                (
                    i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::Enter),
                    i.key_pressed(Key::ArrowLeft),
                )
            });
            if fwd && self.onboarding_step < OB_LAST {
                self.ob_go(self.onboarding_step + 1);
            } else if back && self.onboarding_step > 0 {
                self.ob_go(self.onboarding_step - 1);
            }
        }

        let step = self.onboarding_step.min(OB_LAST);
        let since = self.onboarding_step_at.elapsed().as_secs_f32();
        let season = current_season();
        let phase = ctx.animate_value_with_time(Id::new("ob_sky_phase"), OB_PHASE[step], 1.1);

        egui::Area::new(Id::new("ob_fullscreen"))
            .sense(modal_pointer_sense())
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .movable(false)
            .constrain(false)
            .show(ctx, |ui| {
                // Swallow every click meant for the app underneath.
                ui.allocate_rect(screen, modal_pointer_sense());
                paint_farm_scene(ui.painter(), screen, phase, time, season, step == OB_LAST);

                // Only viewport size affects the anchor. Expanding a list scrolls inside the card.
                let hero_px = if screen.height() < 680.0 { 7.0 } else { 9.0 };
                let hero_cy = screen.top() + (screen.height() * 0.2).clamp(84.0, 170.0);
                let drop = ease_out_bounce((since / 0.75).clamp(0.0, 1.0));
                let bob = (time * 2.3).sin() * 4.0;
                let hy = hero_cy - (1.0 - drop) * 100.0 + bob * drop;
                paint_hero(ui.painter(), Pos2::new(screen.center().x, hy), hero_px, OB_HERO[step], time);

                // Dialog card strictly centered horizontally & responsive to narrow windows.
                let card_w = (screen.width() - 32.0).clamp(300.0, 660.0);
                let pad_x = if card_w < 440.0 { 14 } else { 26 };
                let inner_w = (card_w - (pad_x * 2) as f32).max(260.0);
                let card_top = (hero_cy + hero_px * 5.0 + hero_px * 4.0 + 14.0).min(screen.top() + (screen.height() - 450.0).clamp(38.0, 185.0));
                let max_card_h = (screen.bottom() - card_top - 14.0).max(220.0);
                let enter = ease_out_cubic((since / 0.35).clamp(0.0, 1.0));
                let slide = (1.0 - enter) * 40.0 * self.onboarding_dir;
                let max_card = Rect::from_min_size(
                    Pos2::new((screen.center().x - card_w * 0.5 + slide).round(), card_top),
                    Vec2::new(card_w, max_card_h),
                );
                let mut cui = ui.new_child(
                    UiBuilder::new()
                        .max_rect(max_card)
                        .layout(Layout::top_down(Align::Min)),
                );
                cui.multiply_opacity(enter.max(0.05));
                let bg_idx = cui.painter().add(Shape::Noop);
                let frame = Frame::new()
                    .inner_margin(Margin { left: pad_x, right: pad_x, top: 20, bottom: 16 })
                    .show(&mut cui, |ui| {
                        ui.set_width(inner_w);
                        ui.set_max_width(inner_w);
                        egui::ScrollArea::vertical()
                            .id_salt(("ob_card_scroll", step))
                            .max_height((max_card_h - 36.0).max(180.0))
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_width(inner_w);
                                ui.add_enabled_ui(self.update_channel_confirmation.is_none(), |ui| {
                                    self.ob_card_contents(ui, step, since, time);
                                });
                            });
                    });
                let fr = frame.response.rect;
                let mut sh = PixelShapes::new();
                notched_fill(
                    &mut sh,
                    fr.translate(Vec2::new(0.0, 5.0)),
                    Color32::from_rgba_unmultiplied(20, 8, 2, 120),
                    6.0,
                );
                wood_frame(&mut sh, fr, PARCHMENT_BG);
                cui.painter().set(bg_idx, sh.into_shape());

                // Narrator Junimo perched on the dialog's top edge.
                let hop = ((time * 2.6).sin().max(0.0) * 5.0).floor();
                let blink = (time * 10.0) as i32 % 37 == 0;
                let mut j = PixelShapes::new();
                junimo(&mut j, fr.right() - 64.0, fr.top() - 18.0 - hop, 3.0, JUNIMO_GREEN, blink);
                j.paint(cui.painter());
            });
    }

    fn ob_card_contents(&mut self, ui: &mut egui::Ui, step: usize, since: f32, time: f32) {
        let (title, line) = self.ob_texts(step);

        ui.horizontal(|ui| {
            pixel_bold_label(ui, &title, 22.0, INK_PRIMARY);
        });
        ui.add_space(6.0);

        // Typewriter dialog line (click to reveal everything at once).
        let n_total = line.chars().count();
        let shown = (((since - 0.2).max(0.0)) * TYPE_CPS) as usize;
        let done = shown >= n_total;
        let font = FontId::new(16.0, FontFamily::Proportional);
        let wrap = ui.available_width() - 16.0;
        let full = ui.painter().layout(line.to_string(), font.clone(), INK_PRIMARY, wrap);
        let (text_rect, tresp) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), full.size().y + 2.0), Sense::click());
        let visible: String = line.chars().take(shown.min(n_total)).collect();
        let g = ui.painter().layout(visible, font, INK_PRIMARY, wrap);
        ui.painter().galley(text_rect.min, g, INK_PRIMARY);
        if !done {
            if tresp.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                let now = Instant::now();
                self.onboarding_step_at = now.checked_sub(Duration::from_secs(30)).unwrap_or(now);
            }
        } else {
            // Bobbing "continue" marker, like an in-game dialog box.
            let b = ((time * 4.0).sin() * 1.5).round();
            let x = text_rect.right() - 9.0;
            let y = text_rect.bottom() - 9.0 + b;
            let mut sh = PixelShapes::new();
            for (k, w) in [(0.0, 9.0), (2.0, 5.0), (4.0, 1.0)] {
                sh.xywh(x - w * 0.5 - 1.0, y + k - 1.0, w + 2.0, 3.0, WOOD_OUTLINE);
            }
            for (k, w) in [(0.0, 7.0), (2.0, 3.0)] {
                sh.xywh(x - w * 0.5, y + k, w, 2.0, GOLD_COIN);
            }
            sh.paint(ui.painter());
        }

        ui.add_space(14.0);

        // Controls are immediately interactive without waiting for the typewriter animation.
        let a = (since / 0.18).clamp(0.35, 1.0);
        ui.scope(|ui| {
            ui.multiply_opacity(a);
            match step {
                0 => self.ob_step_welcome(ui, time),
                1 => {
                    egui::ScrollArea::vertical()
                        .id_salt("ob_step1_scroll")
                        .max_height((ui.ctx().screen_rect().height() * 0.42).clamp(160.0, 340.0))
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            self.ob_step_game(ui);
                            ui.add_space(10.0);
                            self.ob_step_smapi(ui, time);
                        });
                }
                2 => {
                    egui::ScrollArea::vertical()
                        .id_salt("ob_step2_scroll")
                        .max_height((ui.ctx().screen_rect().height() * 0.42).clamp(160.0, 340.0))
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            self.ob_step_companion(ui, time);
                            ui.add_space(10.0);
                            self.ob_backup_cards(ui, time);
                        });
                }
                WEB => self.ob_step_web(ui),
                NEXUS_KEY => self.ob_step_nexus(ui),
                FRAMEWORKS => {
                    egui::ScrollArea::vertical()
                        .id_salt("ob_frameworks_scroll")
                        .max_height((ui.ctx().screen_rect().height() - 405.0).clamp(160.0, 335.0))
                        .auto_shrink([false, true])
                        .show(ui, |ui| self.ob_step_essentials(ui));
                }
                CHECKUP => self.ob_step_env(ui, time),
                _ => self.ob_step_done(ui),
            }
        });

        ui.add_space(16.0);
        // Dashed wood divider
        let (div, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
        let mut sh = PixelShapes::new();
        let mut x = div.left();
        while x < div.right() {
            sh.xywh(x, div.top(), 6.0, 2.0, mix(PARCHMENT_BG, WOOD_MID, 0.35));
            x += 10.0;
        }
        sh.paint(ui.painter());
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            if ui.available_width() >= if step == OB_LAST { 610.0 } else { 570.0 } {
                self.ob_progress_crops(ui, step, time);
            }
            ui.with_layout(Layout::right_to_left(Align::Center).with_main_wrap(true), |ui| {
                if step == OB_LAST {
                    if pixel_button_sized(ui, &t("带我逛逛 ★", "Show me around ★"), PixelBtnStyle::Green, Vec2::new(156.0, 36.0))
                        .clicked()
                    {
                        self.ob_finish(true);
                    }
                    ui.add_space(4.0);
                    if pixel_button_sized(ui, &t("直接开始", "Skip the tour"), PixelBtnStyle::Parchment, Vec2::new(116.0, 36.0))
                        .clicked()
                    {
                        self.ob_finish(false);
                    }
                    ui.add_space(4.0);
                    if pixel_button_sized(ui, &t("← 上一步", "← Back"), PixelBtnStyle::Parchment, Vec2::new(100.0, 36.0))
                        .clicked()
                    {
                        self.ob_go(step - 1);
                    }
                } else {
                    let next = if step == 0 { t("开始吧 →", "Let's go →") } else { t("下一步 →", "Next →") };
                    if pixel_button_sized(ui, &next, PixelBtnStyle::Green, Vec2::new(128.0, 36.0)).clicked() {
                        self.ob_go(step + 1);
                    }
                    if step > 0 {
                        ui.add_space(4.0);
                        if pixel_button_sized(ui, &t("← 上一步", "← Back"), PixelBtnStyle::Parchment, Vec2::new(100.0, 36.0))
                            .clicked()
                        {
                            self.ob_go(step - 1);
                        }
                    }
                    ui.add_space(4.0);
                    if pixel_chip_button(ui, &t("跳过引导", "Skip setup"), PixelBtnStyle::Parchment).clicked() {
                        self.ob_finish(false);
                    }
                }
            });
        });
    }

    /// Page progress as a row of crops: visited pages are grown, the current one is sprouting.
    fn ob_progress_crops(&mut self, ui: &mut egui::Ui, step: usize, time: f32) {
        let n = OB_LAST + 1;
        let cell = 22.0;
        let (rect, _) = ui.allocate_exact_size(Vec2::new(n as f32 * cell, 30.0), Sense::hover());
        let mut sh = PixelShapes::new();
        let soil = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 8.0), rect.max);
        pixel_box(&mut sh, soil, SOIL_MID, WOOD_OUTLINE, 1.5, 2.0);
        let mut grown = Vec::new();
        for i in 0..n {
            let cx = (rect.left() + i as f32 * cell + cell * 0.5).floor();
            let gy = soil.top();
            if i == step {
                let sway = ((time * 3.0).sin() * 1.2).round();
                sh.xywh(cx - 1.0, gy - 9.0, 2.0, 9.0, JUNIMO_LO);
                sh.xywh(cx - 6.0 + sway, gy - 11.0, 5.0, 3.0, JUNIMO_GREEN);
                sh.xywh(cx + 1.0 + sway, gy - 13.0, 5.0, 3.0, JUNIMO_HI);
                sh.xywh(cx - 3.0, gy + 2.0, 6.0, 2.0, GOLD_HI);
            } else if i <= self.onboarding_furthest {
                grown.push(cx);
            } else {
                sh.xywh(cx - 1.0, gy + 2.0, 3.0, 2.0, SOIL_DARK);
            }
        }
        sh.paint(ui.painter());
        let icon = if current_season() == Season::Fall { PixelIcon::Pumpkin } else { PixelIcon::Parsnip };
        for cx in grown {
            paint_pixel_icon_at(ui.painter(), icon, Pos2::new(cx - 7.0, soil.top() - 13.0), 1.4);
        }
        for i in 0..=self.onboarding_furthest.min(OB_LAST) {
            if i == step {
                continue;
            }
            let r = Rect::from_min_size(Pos2::new(rect.left() + i as f32 * cell, rect.top()), Vec2::new(cell, rect.height()));
            let resp = ui
                .interact(r, ui.id().with(("ob_crop", i)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if resp.clicked() {
                self.ob_go(i);
            }
        }
    }

    fn ob_step_welcome(&mut self, ui: &mut egui::Ui, time: f32) {
        if welcome::banner(ui, time, self.onboarding_language) {
            self.show_lang_modal = true;
        }
        ui.add_space(10.0);

        // Styled pixel-art secondary action card for importing a backup config
        stardew_card(ui, PARCHMENT_CARD, WOOD_BORDER, |ui| {
            ui.horizontal_wrapped(|ui| {
                draw_pixel_icon(ui, PixelIcon::SaveBox, 1.9);
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    pixel_bold_label(
                        ui,
                        &t("用过 JunimoBOX？", "Used JunimoBOX before?"),
                        13.0,
                        INK_PRIMARY,
                    );
                    ui.label(
                        RichText::new(t(
                            "导入备份的 config.json，快速恢复全部设置",
                            "Restore a saved config.json and skip setup",
                        ))
                        .size(11.5)
                        .color(INK_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_button_sized(
                        ui,
                        &t("导入备份", "Import Backup"),
                        PixelBtnStyle::Parchment,
                        Vec2::new(124.0, 32.0),
                    )
                    .clicked()
                    {
                        self.ob_import_backup();
                    }
                });
            });
        });
    }

    fn ob_step_game(&mut self, ui: &mut egui::Ui) {
        if let Some(dir) = self.paths.game_dir.clone() {
            ui.horizontal(|ui| {
                check_chip(ui, &t("已找到", "Found"), true);
                ui.label(
                    RichText::new(middle_ellipsis(&dir.display().to_string(), 58))
                        .size(12.5)
                        .color(INK_MUTED),
                );
            });
            if !self.onboarding_more {
                ui.add_space(8.0);
                if pixel_chip_button(ui, &t("不对？手动选择", "Not right? Choose manually"), PixelBtnStyle::Parchment)
                    .clicked()
                {
                    self.onboarding_more = true;
                }
            }
        }
        if self.paths.game_dir.is_none() || self.onboarding_more {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if pixel_button_sized(ui, &t("我用的是 Steam 版", "Steam version"), PixelBtnStyle::Green, Vec2::new(170.0, 36.0))
                    .clicked()
                {
                    self.add_game_folder_dialog(GameKind::Steam);
                    self.env_check_rx = Some(spawn_silent_env_check(self.paths.game_dir.clone(), self.library_dir.clone()));
                }
                if pixel_button_sized(ui, &t("其他版本（GOG 等）", "Other (GOG etc.)"), PixelBtnStyle::Parchment, Vec2::new(170.0, 36.0))
                    .clicked()
                {
                    self.add_game_folder_dialog(GameKind::Standalone);
                    self.env_check_rx = Some(spawn_silent_env_check(self.paths.game_dir.clone(), self.library_dir.clone()));
                }
                if pixel_chip_button(ui, &t("+ 其他存档位置", "+ Extra save folder"), PixelBtnStyle::Gold).clicked() {
                    self.add_extra_save_dir_dialog();
                }
            });
            if !self.config.extra_save_dirs.is_empty() {
                ui.label(
                    RichText::new(
                        t("已添加 {n} 个额外存档位置", "{n} extra save folder(s) added")
                            .replace("{n}", &self.config.extra_save_dirs.len().to_string()),
                    )
                    .size(12.5)
                    .color(JUNIMO_GREEN),
                );
            }
        }
        ui.add_space(10.0);
        // Portable Mode choice upfront before data/mods accumulate
        let portable = AppConfig::is_portable_selected();
        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
            ui.horizontal_wrapped(|ui| {
                draw_pixel_icon(ui, PixelIcon::Chest, 1.8);
                pixel_bold_label(ui, &t("应用数据存储方式", "Data Storage Mode"), 13.5, INK_PRIMARY);
                pixel_badge(
                    ui,
                    &if portable { t("便携模式", "Portable") } else { t("标准本机", "Local") },
                    if portable { JUNIMO_SOFT } else { HONEY_SOFT },
                    if portable { JUNIMO_GREEN } else { WOOD_DARK },
                );
            });
            ui.add_space(4.0);
            #[cfg(target_os = "macos")]
            let storage_description = crate::i18n::localize_str(
                "便携模式将数据存入应用包的 Contents/MacOS/JunimoBoxData。请先把应用复制到可写位置；修改应用包可能影响 macOS 的签名验证。",
            );
            #[cfg(not(target_os = "macos"))]
            let storage_description = t(
                "便携模式会把配置、MOD 库与备份存放在程序同级文件夹（适合 U 盘/移动硬盘）；一开始选好可避免日后迁移数据。",
                "Portable Mode keeps configs, Mod Library, and backups next to the app (great for USB/external drives). Pick early to avoid moving data later.",
            );
            ui.label(
                RichText::new(storage_description)
                .size(11.5)
                .color(INK_MUTED),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if pixel_chip_button(
                    ui,
                    &t("标准本机模式", "Standard Local Mode"),
                    if !portable { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                    && portable
                {
                    match AppConfig::disable_portable_mode() {
                        Ok(()) => {
                            self.set_status("Storage mode changes after restart. Previous data is kept in place.", false);
                        }
                        Err(e) => self.set_status(e, true),
                    }
                }
                if pixel_chip_button(
                    ui,
                    &t("便携模式 (Portable Mode)", "Portable Mode"),
                    if portable { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                    && !portable
                {
                    match AppConfig::enable_portable_mode() {
                        Ok(_) => {
                            self.set_status("Storage mode changes after restart. Previous data is kept in place.", false);
                        }
                        Err(e) => self.set_status(e, true),
                    }
                }
            });
        });
        #[cfg(target_os = "linux")]
        self.ob_linux_appimage_install(ui);
    }

    #[cfg(target_os = "linux")]
    fn ob_linux_appimage_install(&mut self, ui: &mut egui::Ui) {
        type ResultSlot = std::sync::Arc<std::sync::Mutex<Option<Result<(), String>>>>;
        let Some(image) = linux_desktop::source() else { return };
        if AppConfig::is_portable_active() || AppConfig::is_portable_selected() {
            return;
        }
        let key = egui::Id::new("onboarding_linux_appimage_install");
        let task = ui.data(|d| d.get_temp::<ResultSlot>(key));
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if let Some(task) = task {
                let result = task.lock().ok().and_then(|mut slot| slot.take());
                if let Some(result) = result {
                    ui.data_mut(|d| d.remove::<ResultSlot>(key));
                    match result {
                        Ok(()) => self.set_status(
                            t("下次从应用菜单打开 JunimoBOX 即可。", "Open JunimoBOX from your app menu next time."),
                            false,
                        ),
                        Err(err) => self.set_status(
                            format!("{}: {err}", t("安装未完成，可继续直接运行", "Install didn’t finish. You can keep using this copy")),
                            true,
                        ),
                    }
                } else {
                    ui.label(t("正在添加到应用菜单…", "Adding to the app menu…"));
                    return;
                }
            }
            if linux_desktop::installed() {
                ui.label(t("已添加到应用菜单", "Added to the app menu"));
                return;
            }
            if pixel_chip_button(
                ui,
                &t("安装到应用菜单", "Install to the app menu"),
                PixelBtnStyle::Gold,
            )
            .clicked()
            {
                let task: ResultSlot = Default::default();
                ui.data_mut(|d| d.insert_temp(key, task.clone()));
                let ctx = ui.ctx().clone();
                std::thread::spawn(move || {
                    let result = linux_desktop::install(image).map_err(|err| err.to_string());
                    if let Ok(mut slot) = task.lock() {
                        *slot = Some(result);
                    }
                    ctx.request_repaint();
                });
            }
            ui.label(t("不移动配置或存档", "Keeps your settings and saves in place"));
        });
    }

    fn ob_step_smapi(&mut self, ui: &mut egui::Ui, time: f32) {
        let installed = self.paths.smapi_bin.is_some();
        let cur = self.paths.smapi_version.clone().unwrap_or_default();
        let latest = self.latest_smapi.as_ref().map(|r| r.version.clone());
        if installed && self.paths.game_dir.is_some() && !self.smapi_has_update() {
            // Cute centered pixel firework + celebratory message instead of stiff green box
            stardew_card(ui, CREAM_CARD, JUNIMO_GREEN, |ui| {
                ui.vertical_centered(|ui| {
                    let (fw_rect, _) = ui.allocate_exact_size(Vec2::new(64.0, 36.0), Sense::hover());
                    let mut sh = PixelShapes::new();
                    let cx = fw_rect.center().x.floor();
                    let cy = fw_rect.center().y.floor();
                    let phase = (time * 1.8).fract();
                    let rad = 5.0 + phase * 11.0;
                    let cols = [GOLD_HI, JUNIMO_HI, AUTUMN_ORANGE, BERRY_HI, GOLD_COIN, JUNIMO_GREEN];
                    for (k, &col) in cols.iter().enumerate() {
                        let ang = k as f32 * TAU / 6.0 + time * 0.4;
                        let px = (cx + ang.cos() * rad).floor();
                        let py = (cy + ang.sin() * rad * 0.72).floor();
                        sh.xywh(px - 1.5, py - 1.5, 3.0, 3.0, col);
                    }
                    star(&mut sh, Pos2::new(cx, cy), time);
                    sh.paint(ui.painter());

                    let ver_part = if cur.is_empty() { String::new() } else { format!(" v{cur}") };
                    let msg = format!(
                        "{}{ver_part}{}",
                        t("太棒啦！SMAPI", "Congratulations! SMAPI"),
                        t(" 已准备就绪 ✨", " is ready ✨")
                    );
                    ui.label(
                        RichText::new(msg)
                            .size(16.0)
                            .strong()
                            .italics()
                            .color(JUNIMO_LO),
                    );
                });
            });
            if self.install_rx.is_some() || !self.install_stage.is_empty() {
                ui.add_space(8.0);
                pixel_progress_bar(ui, self.install_progress, &self.install_stage, JUNIMO_GREEN);
            }
            return;
        }
        ui.horizontal_wrapped(|ui| {
            if self.paths.game_dir.is_none() {
                pixel_badge(ui, &t("请先在上一步找到游戏", "Find the game in the previous step first"), PARCHMENT_DIM, INK_MUTED);
            } else if installed && self.smapi_has_update() {
                pixel_badge(
                    ui,
                    &format!("{} {cur} → {}", t("可以更新：", "Update available:"), latest.clone().unwrap_or_default()),
                    HONEY_SOFT,
                    WOOD_DARK,
                );
                ui.add_space(6.0);
                if pixel_button_sized(ui, &t("更新 SMAPI", "Update SMAPI"), PixelBtnStyle::Green, Vec2::new(140.0, 36.0)).clicked() {
                    self.start_smapi_install();
                }
            } else {
                if pixel_button_sized(ui, &t("一键安装 SMAPI", "Install SMAPI"), PixelBtnStyle::Green, Vec2::new(170.0, 36.0))
                    .clicked()
                {
                    self.start_smapi_install();
                }
                ui.add_space(6.0);
                match &latest {
                    Some(v) => {
                        ui.label(RichText::new(format!("{} {v}", t("最新版", "Latest"))).size(12.5).color(INK_MUTED));
                    }
                    None => {
                        ui.horizontal(|ui| {
                            crate::loading_anim::junimo_spinner(ui, 18.0);
                            ui.label(RichText::new(t("正在查询最新版", "Checking latest version")).size(12.5).color(INK_MUTED));
                        });
                    }
                }
            }
        });
        if self.install_rx.is_some() || !self.install_stage.is_empty() {
            ui.add_space(8.0);
            pixel_progress_bar(ui, self.install_progress, &self.install_stage, JUNIMO_GREEN);
        }
    }

    fn ob_step_companion(&mut self, ui: &mut egui::Ui, _time: f32) {
        ui.horizontal_wrapped(|ui| {
            if toggle_switch(ui, self.config.enable_companion_mod).clicked() {
                self.config.enable_companion_mod = !self.config.enable_companion_mod;
                self.config.save();
                self.apply_companion_install_toggle();
            }
            pixel_bold_label(ui, &t("小帮手", "Helper"), 15.0, INK_PRIMARY);
            match &self.companion_install_status {
                CompanionInstallStatus::Installed { .. } => {
                    check_chip(ui, &t("已安装", "Installed"), true);
                }
                CompanionInstallStatus::NotInstalled { .. } => {
                    if self.config.enable_companion_mod
                        && self.paths.game_dir.is_some()
                        && pixel_chip_button(ui, &t("现在安装", "Install now"), PixelBtnStyle::Green).clicked()
                    {
                        self.apply_companion_install_toggle();
                    }
                }
                CompanionInstallStatus::NoGameDir => {
                    let hint = t("需要先找到游戏", "Needs the game folder");
                    ui.add(egui::Label::new(RichText::new(hint).size(12.0).color(INK_MUTED)).wrap());
                }
            }
        });
        helper_summary(ui);
    }

    fn ob_step_essentials(&mut self, ui: &mut egui::Ui) {
        // At phone widths there isn't room for both the tiles and the name banner.
        if ui.available_width() < 490.0 {
            self.render_essentials_checklist_ui(ui, 150.0);
            return;
        }
        let flags: Vec<bool> = ESSENTIAL_BASE_MODS
            .iter()
            .map(|e| self.is_essential_installed(e.unique_id, e.nexus_id, e.name))
            .collect();
        let total = flags.len();
        let done_cnt = flags.iter().filter(|f| **f).count();

        // Seed-packet slots on the left, plus a rotating name banner on the right so every
        // framework's title is readable without hovering. Hovering a slot jumps the banner to it.
        let n = total.max(1);
        let gap = 5.0;
        let avail = ui.available_width();
        let banner_w = (avail * 0.42).clamp(190.0, 300.0).floor();
        let tile = ((avail - banner_w - 12.0 - gap * (n - 1) as f32) / n as f32).clamp(26.0, 48.0).floor();
        let _row_h = tile.max(50.0);
        let time = ui.input(|i| i.time) as f32;
        let mut cells = Vec::with_capacity(n);
        let mut hovered_tile: Option<usize> = None;
        let mut banner = Rect::NOTHING;
        let mut banner_hovered = false;
        let row_h = tile.max(66.0);
        let mut clicked_tile: Option<usize> = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for i in 0..total {
                let (cell, resp) = ui.allocate_exact_size(Vec2::new(tile, row_h), Sense::click());
                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                if resp.hovered() {
                    hovered_tile = Some(i);
                }
                if resp.clicked() {
                    clicked_tile = Some(i);
                }
                cells.push(Rect::from_center_size(cell.center(), Vec2::splat(tile)));
            }
            ui.add_space(10.0 - gap.min(10.0));
            let (b, bresp) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(150.0), row_h), Sense::hover());
            banner = b;
            banner_hovered = bresp.hovered();
        });
        if let Some(ci) = clicked_tile {
            if let Some(def) = ESSENTIAL_BASE_MODS.get(ci) {
                if !flags.get(ci).copied().unwrap_or(false)
                    && !self.essential_selected.remove(&def.nexus_id) {
                        self.essential_selected.insert(def.nexus_id);
                    }
            }
        }

        // Rotation state: (current index, time it was shown)
        const PERIOD: f32 = 2.6;
        let mem_id = ui.id().with("ob_essentials_banner");
        let (mut idx, mut shown_at) = ui.data(|d| d.get_temp::<(usize, f32)>(mem_id)).unwrap_or((0, time));
        idx = idx.min(n - 1);
        if let Some(h) = hovered_tile {
            if h != idx {
                idx = h;
                shown_at = time;
            }
        }
        let paused = hovered_tile.is_some() || banner_hovered;
        if paused {
            shown_at = shown_at.max(time - 0.5);
        } else if time - shown_at >= PERIOD {
            idx = (idx + 1) % n;
            shown_at = time;
        }
        ui.data_mut(|d| d.insert_temp(mem_id, (idx, shown_at)));

        // Slots (clicking a missing slot selects it in green)
        for (i, (r, &inst)) in cells.iter().zip(flags.iter()).enumerate() {
            let r = *r;
            let cur = i == idx;
            let picked = !inst
                && ESSENTIAL_BASE_MODS
                    .get(i)
                    .map(|d| self.essential_selected.contains(&d.nexus_id))
                    .unwrap_or(false);
            let mut sh = PixelShapes::new();
            match (inst, picked, cur) {
                (_, _, true) => slot_frame(
                    &mut sh,
                    r,
                    if inst || picked { JUNIMO_SOFT } else { HONEY_SOFT },
                    if picked { JUNIMO_GREEN } else { GOLD_LO },
                    3.0,
                ),
                (true, _, false) | (false, true, false) => slot_frame(&mut sh, r, JUNIMO_SOFT, JUNIMO_GREEN, 2.0),
                (false, false, false) => slot_frame(&mut sh, r, PARCHMENT_DIM, WOOD_BORDER, 2.0),
            }
            if cur {
                // Little gold notch pointing at the active slot
                let cx = r.center().x.floor();
                sh.xywh(cx - 4.0, r.bottom() + 2.0, 8.0, 2.0, GOLD_COIN);
                sh.xywh(cx - 2.0, r.bottom() + 4.0, 4.0, 2.0, GOLD_COIN);
            }
            sh.paint(ui.painter());
            let px = (tile / 18.0).max(1.4);
            let o = r.center() - Vec2::splat(px * 5.0);
            let mut p = ui.painter().clone();
            if !inst && !cur {
                p.multiply_opacity(0.45);
            }
            paint_pixel_icon_at(&p, PixelIcon::Chest, o, px);
            if inst || picked {
                let mut c = PixelShapes::new();
                let (x, y) = (r.right() - 12.0, r.top() + 3.0);
                c.xywh(x - 1.0, y - 1.0, 11.0, 10.0, WOOD_OUTLINE);
                c.xywh(x, y, 9.0, 8.0, JUNIMO_GREEN);
                c.xywh(x + 1.0, y + 4.0, 2.0, 2.0, Color32::WHITE);
                c.xywh(x + 3.0, y + 5.0, 2.0, 2.0, Color32::WHITE);
                c.xywh(x + 5.0, y + 2.0, 2.0, 3.0, Color32::WHITE);
                c.paint(ui.painter());
            }
        }

        // Banner
        if let Some(def) = ESSENTIAL_BASE_MODS.get(idx) {
            let inst = flags.get(idx).copied().unwrap_or(false);
            let mut sh = PixelShapes::new();
            slot_frame(&mut sh, banner, PARCHMENT_CARD, WOOD_OUTLINE, 2.0);
            // Countdown bar to the next slide
            let k = if paused { 1.0 } else { ((time - shown_at) / PERIOD).clamp(0.0, 1.0) };
            let track = Rect::from_min_max(
                Pos2::new(banner.left() + 6.0, banner.bottom() - 6.0),
                Pos2::new(banner.right() - 6.0, banner.bottom() - 4.0),
            );
            sh.rect(track, mix(PARCHMENT_CARD, WOOD_MID, 0.15));
            sh.rect(Rect::from_min_size(track.min, Vec2::new((track.width() * k).floor(), 2.0)), GOLD_COIN);
            sh.paint(ui.painter());

            let e = ease_out_cubic(((time - shown_at) / 0.3).clamp(0.0, 1.0));
            let dy = ((1.0 - e) * 10.0).round();
            let clip = ui.painter().with_clip_rect(banner.shrink(3.0));
            let left = banner.left() + 12.0;

            // Status chip on the right
            let (chip_txt, chip_fill, chip_fg) = if inst {
                (t("已安装", "Installed"), JUNIMO_SOFT, JUNIMO_LO)
            } else {
                (t("未安装", "Missing"), PARCHMENT_DIM, INK_MUTED)
            };
            let chip_font = FontId::new(11.5, FontFamily::Proportional);
            let chip_g = clip.layout_no_wrap(chip_txt.into_owned(), chip_font, chip_fg.gamma_multiply(e));
            let chip = Rect::from_min_size(
                Pos2::new(banner.right() - 12.0 - chip_g.size().x - 12.0, banner.top() + 8.0 + dy),
                Vec2::new(chip_g.size().x + 12.0, 18.0),
            );
            let mut c = PixelShapes::new();
            pixel_box(
                &mut c,
                chip,
                chip_fill.gamma_multiply(e),
                if inst { JUNIMO_GREEN } else { WOOD_MID }.gamma_multiply(e),
                1.5,
                2.0,
            );
            c.paint(&clip);
            clip.galley(Pos2::new(chip.left() + 6.0, chip.center().y - chip_g.size().y * 0.5), chip_g, chip_fg);

            // Name (bold) and role (single line, ellipsized)
            let name_w = chip.left() - left - 6.0;
            let name = fit_text(&clip, def.name, FontId::new(15.0, FontFamily::Proportional), name_w);
            let name_pos = Pos2::new(left, banner.top() + 17.0 + dy);
            let ink = INK_PRIMARY.gamma_multiply(e);
            clip.text(name_pos, Align2::LEFT_CENTER, &name, FontId::new(15.0, FontFamily::Proportional), ink);
            clip.text(name_pos + Vec2::new(0.9, 0.0), Align2::LEFT_CENTER, &name, FontId::new(15.0, FontFamily::Proportional), ink);
            let desc_rect = Rect::from_min_max(
                Pos2::new(left, banner.top() + 28.0),
                Pos2::new(banner.right() - 8.0, banner.bottom() - 8.0),
            );
            let mut desc_ui = ui.new_child(UiBuilder::new().max_rect(desc_rect).layout(Layout::top_down(Align::LEFT)));
            egui::ScrollArea::vertical()
                .id_salt(("ob_ess_desc_scroll", idx))
                .auto_shrink([false, false])
                .show(&mut desc_ui, |ui| {
                    ui.label(
                        RichText::new(def.role_localized())
                            .size(11.5)
                            .color(INK_MUTED.gamma_multiply(e)),
                    );
                });
        }
        ui.add_space(10.0);

        let missing: Vec<(&'static str, u64)> = ESSENTIAL_BASE_MODS
            .iter()
            .zip(flags.iter())
            .filter(|(_, &inst)| !inst)
            .map(|(d, _)| (d.name, d.nexus_id))
            .collect();
        let selected_missing: Vec<(&'static str, u64)> = ESSENTIAL_BASE_MODS
            .iter()
            .zip(flags.iter())
            .filter(|(d, &inst)| !inst && self.essential_selected.contains(&d.nexus_id))
            .map(|(d, _)| (d.name, d.nexus_id))
            .collect();
        ui.horizontal_wrapped(|ui| {
            if missing.is_empty() {
                check_chip(ui, &t("全部装好了", "All installed"), true);
            } else {
                let (target_list, lbl) = if !selected_missing.is_empty() {
                    let n = selected_missing.len();
                    (selected_missing, t("安装所选 ({n})", "Install Selected ({n})").replace("{n}", &n.to_string()))
                } else {
                    let m = missing.len();
                    (missing, t("安装全部缺失前置 ({n})", "Install All Missing Mods ({n})").replace("{n}", &m.to_string()))
                };
                if pixel_button_sized(ui, &lbl, PixelBtnStyle::Green, Vec2::new(224.0, 36.0)).clicked() {
                    let cnt = target_list.len();
                    for (name, nid) in &target_list {
                        self.batch_update_queue.push_back((name.to_string(), *nid));
                    }
                    self.pump_batch_update_queue();
                    self.set_status(format!("已加入 {cnt} 个基础前置到下载安装队列"), false);
                }
            }
            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("{} {done_cnt} / {total}", t("已装好", "Installed")))
                    .size(12.5)
                    .color(INK_MUTED),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let lbl = if self.onboarding_more { t("收起", "Hide list") } else { t("自己挑选", "Pick myself") };
                if pixel_chip_button(ui, &lbl, PixelBtnStyle::Parchment).clicked() {
                    self.onboarding_more = !self.onboarding_more;
                }
            });
        });
        if self.onboarding_more {
            ui.add_space(8.0);
            let max_h = (ui.ctx().screen_rect().height() - 470.0).clamp(80.0, 220.0);
            self.render_essentials_checklist_ui(ui, max_h);
        }
    }

    fn ob_backup_cards(&mut self, ui: &mut egui::Ui, time: f32) {
        if let Some(tier) = Self::backup_choices(ui, self.config.backup.tier, time) {
            self.config.backup.apply_tier(tier);
            self.config.save();
        }
    }

    fn backup_choices(ui: &mut egui::Ui, selected: BackupTier, time: f32) -> Option<BackupTier> {
        ui.separator();
        pixel_bold_label(ui, &t("自动备份", "Auto-Backup"), 15.0, INK_PRIMARY);
        let mut picked = None;
        let tiers = [
            (BackupTier::Breeze, t("轻量", "Light"), t("改 Mod 前备份", "Before mod changes"), 1),
            (BackupTier::Harvest, t("标准", "Standard"), t("再加上启动游戏时", "+ on game launch"), 2),
            (BackupTier::Iridium, t("高频", "Frequent"), t("再加上每 15 分钟", "+ every 15 minutes"), 3),
        ];
        // If captions would run outside their cards, make full-width
        // radio rows instead. Both views return the same explicit choice.
        let minimum = tiers.iter().map(|(_,name,desc,_)| {
            let measure = |text: &str, size| ui.painter()
                .layout_no_wrap(text.to_owned(), FontId::proportional(size), INK_PRIMARY).size().x;
            measure(name,16.0).max(measure(desc,12.0)) + 22.0
        }).fold(136.0_f32, f32::max);
        if ui.available_width() < minimum * 3.0 + 20.0 {
            for (tier, name, desc, _) in tiers {
                let label = format!("{name} · {desc}");
                let galley = ui.painter().layout(label.clone(), FontId::proportional(13.0), INK_PRIMARY,
                    (ui.available_width() - 38.0).max(1.0));
                let (r, row) = ui.allocate_exact_size(
                    Vec2::new(ui.available_width(), (galley.size().y + 12.0).max(32.0)), Sense::click());
                let checked = tier == selected;
                row.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, checked, &label));
                let mut ink = PixelShapes::new();
                let fill = if checked { HONEY_SOFT } else { PARCHMENT_CARD };
                let edge = if row.hovered() || row.has_focus() { WOOD_OUTLINE } else { GOLD_LO };
                slot_frame(&mut ink, r, fill, edge, if row.has_focus() { 3.0 } else { 1.0 });
                let center = Pos2::new(r.left()+15.0, r.center().y);
                let marker = Rect::from_center_size(center, Vec2::splat(14.0));
                pixel_box(&mut ink, marker, PARCHMENT_HI, WOOD_OUTLINE, 1.0, 2.0);
                ink.paint(ui.painter());
                if checked { paint_pixel_check(ui.painter(), center, 11.0, JUNIMO_LO); }
                ui.painter().galley(Pos2::new(r.left()+28.0, r.center().y-galley.size().y/2.0), galley, INK_PRIMARY);
                if row.on_hover_cursor(CursorIcon::PointingHand).clicked() { picked = Some(tier); }
            }
            return picked;
        }
        ui.add_space(4.0);
        let gap = 10.0;
        let cw = ((ui.available_width() - gap * 2.0) / 3.0).floor();
        let ch = 104.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (tier, name, desc, stacks) in tiers {
                let sel = selected == tier;
                let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, ch), Sense::click());
                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                resp.widget_info(|| egui::WidgetInfo::selected(
                    egui::WidgetType::RadioButton, true, sel, format!("{name} · {desc}"),
                ));
                if resp.clicked() {
                    picked = Some(tier);
                }
                let lift = if sel { -3.0 } else if resp.hovered() { -1.0 } else { 0.0 };
                let body = r.translate(Vec2::new(0.0, lift));
                let mut sh = PixelShapes::new();
                notched_fill(&mut sh, r.translate(Vec2::new(0.0, 3.0)), DROP_SHADOW, 3.0);
                if sel {
                    slot_frame(&mut sh, body, HONEY_SOFT, GOLD_LO, 3.0);
                } else {
                    slot_frame(&mut sh, body, PARCHMENT_CARD, WOOD_OUTLINE, 2.0);
                }
                if tier == BackupTier::Harvest {
                    sh.xywh(body.left() + 6.0, body.top() + 6.0, 34.0, 14.0, JUNIMO_GREEN);
                    sh.xywh(body.left() + 6.0, body.top() + 6.0, 34.0, 2.0, JUNIMO_HI);
                }
                if sel {
                    star(&mut sh, Pos2::new(body.right() - 14.0, body.top() + 13.0), time);
                }
                let p = ui.painter();
                sh.paint(p);
                if tier == BackupTier::Harvest {
                    p.text(
                        Pos2::new(body.left() + 23.0, body.top() + 13.5),
                        Align2::CENTER_CENTER,
                        t("推荐", "Best"),
                        FontId::new(11.0, FontFamily::Proportional),
                        Color32::WHITE,
                    );
                }
                let icon_px = 2.2;
                let total_w = 22.0 + (stacks - 1) as f32 * 10.0;
                let ox = body.center().x - total_w * 0.5;
                for k in 0..stacks {
                    let b = if sel { ((time * 3.0 + k as f32).sin() * 1.5).round() } else { 0.0 };
                    paint_pixel_icon_at(
                        p,
                        PixelIcon::SaveBox,
                        Pos2::new(ox + k as f32 * 10.0, body.top() + 14.0 - k as f32 * 3.0 + b),
                        icon_px,
                    );
                }
                let f = FontId::new(16.0, FontFamily::Proportional);
                let np = Pos2::new(body.center().x, body.top() + 60.0);
                p.text(np, Align2::CENTER_CENTER, &name, f.clone(), INK_PRIMARY);
                p.text(np + Vec2::new(0.9, 0.0), Align2::CENTER_CENTER, &name, f, INK_PRIMARY);
                p.text(
                    Pos2::new(body.center().x, body.top() + 82.0),
                    Align2::CENTER_CENTER,
                    &desc,
                    FontId::new(12.0, FontFamily::Proportional),
                    INK_MUTED,
                );
            }
        });
        picked
    }

    fn ob_step_web(&mut self, ui: &mut egui::Ui) {
        let mut do_register = false;
        if self.nxm_registered {
            ui.horizontal_wrapped(|ui| {
                check_chip(ui, &t("网页一键下载已开启", "One-click downloads are on"), true);
                ui.add_space(6.0);
                if pixel_chip_button(ui, &t("重新注册", "Register again"), PixelBtnStyle::Parchment)
                    .on_hover_text(t(
                        "如果网页点击后没有跳回 JunimoBOX，可以再注册一次",
                        "If clicking on the website doesn't open JunimoBOX, register again",
                    ))
                    .clicked()
                {
                    do_register = true;
                }
            });
        } else if pixel_button_sized(ui, &t("开启网页一键下载", "Enable one-click downloads"), PixelBtnStyle::Green, Vec2::new(210.0, 36.0))
            .on_hover_text(t(
                "注册 nxm:// 链接，让浏览器把 Nexus 的下载交给 JunimoBOX",
                "Registers nxm:// links so your browser hands Nexus downloads to JunimoBOX",
            ))
            .clicked()
        {
            do_register = true;
        }
        if do_register {
            match register_nxm_protocol() {
                Ok(msg) => {
                    self.nxm_registered = true;
                    self.set_status(msg, false);
                }
                Err(err) => self.set_status(err, true),
            }
        }
    }

    fn ob_step_nexus(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(t(
                    "Nexus API Key（nxm:// 一键下载必填）",
                    "Nexus API Key (required for nxm://)",
                ))
                .size(12.5)
                .color(INK_PRIMARY),
            );
            let key_resp = ui.add_sized(
                Vec2::new(220.0, 28.0),
                egui::TextEdit::singleline(&mut self.config.nexus_api_key)
                    .password(true)
                    .hint_text(t("粘贴 Personal API Key…", "Paste Personal API Key…")),
            );
            if key_resp.lost_focus() {
                let trimmed = self.config.nexus_api_key.trim().to_string();
                if trimmed != self.config.nexus_api_key {
                    self.config.nexus_api_key = trimmed;
                }
                self.config.save();
            }
            if pixel_chip_button(ui, &t("验证并保存", "Verify & Save"), PixelBtnStyle::Green).clicked() {
                self.config.nexus_api_key = self.config.nexus_api_key.trim().to_string();
                self.config.save();
                if self.config.nexus_api_key.is_empty() {
                    self.set_status(
                        t("请先粘贴 Nexus Personal API Key", "Please paste your Nexus Personal API Key first"),
                        true,
                    );
                } else {
                    match validate_api_key(&self.config.nexus_api_key) {
                        Ok(u) => {
                            self.config.nexus_is_premium = Some(u.is_premium);
                            self.config.nexus_username = u.name.clone();
                            self.config.save();
                            let msg = format!(
                                "{}{}",
                                t("已验证并保存 Nexus 账号：", "Verified & saved Nexus account: "),
                                u.name
                            );
                            self.nexus_user = Some(u);
                            self.set_status(msg, false);
                        }
                        Err(e) => self.set_status(e, true),
                    }
                }
            }
            if pixel_chip_button(ui, &t("获取 Key ↗", "Get a key ↗"), PixelBtnStyle::Gold).clicked() {
                open_url_in_browser("https://www.nexusmods.com/users/myaccount?tab=api");
            }
            if let Some(u) = &self.nexus_user {
                pixel_badge(
                    ui,
                    &format!("✓ {}", u.name),
                    JUNIMO_SOFT,
                    JUNIMO_LO,
                );
            }
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(t(
                "仅手动拖入/导入本地 .zip 时可跳过；使用浏览器「Mod Manager Download」(nxm://) 与查更新需要填写此 Key（失焦自动保存）。",
                "Optional only for local .zip imports; required for browser 'Mod Manager Download' (nxm://) and update checks (auto-saved on blur).",
            ))
            .size(11.5)
            .color(INK_MUTED),
        );
    }

    fn ob_step_env(&mut self, ui: &mut egui::Ui, time: f32) {
        let Some(rep) = self.env_report.clone() else {
            if self.env_check_rx.is_none() {
                if pixel_button(ui, &t("检查电脑性能", "Check performance"), PixelBtnStyle::Green).clicked() {
                    self.env_check_rx = Some(spawn_silent_env_check(self.paths.game_dir.clone(), self.library_dir.clone()));
                }
                return;
            }
            let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 64.0), Sense::hover());
            paint_scan_anim(ui.painter(), r, time);
            return;
        };
        ui.horizontal_wrapped(|ui| {
            if rep.is_healthy() {
                check_chip(ui, &t("检测通过", "Passed"), true);
            } else {
                pixel_badge(
                    ui,
                    &t("发现 {n} 项可以优化", "{n} thing(s) to improve").replace("{n}", &rep.bottlenecks.len().to_string()),
                    BERRY_WARN,
                    Color32::WHITE,
                );
                ui.add_space(4.0);
                let lbl = if self.onboarding_more { t("收起", "Hide") } else { t("看看是什么", "Show details") };
                if pixel_chip_button(ui, &lbl, PixelBtnStyle::Parchment).clicked() {
                    self.onboarding_more = !self.onboarding_more;
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let busy = self.env_check_rx.is_some();
                let clicked = pixel_chip_button(ui, &if busy { t("检测中", "Checking") } else { t("重新检测", "Check again") }, PixelBtnStyle::Parchment)
                    .clicked();
                if busy {
                    crate::loading_anim::junimo_spinner(ui, 20.0);
                }
                if clicked && !busy {
                    self.env_report = None;
                    self.env_check_rx = Some(spawn_silent_env_check(self.paths.game_dir.clone(), self.library_dir.clone()));
                }
            });
        });
        ui.add_space(8.0);
        ui.label(RichText::new(env_hw_summary(&rep)).size(12.0).color(INK_MUTED));
        if self.onboarding_more && !rep.is_healthy() {
            ui.add_space(6.0);
            egui::ScrollArea::vertical()
                .id_salt("ob_env_issues")
                .max_height(130.0)
                .show(ui, |ui| {
                    for issue in &rep.bottlenecks {
                        let (bg, border) = match issue.severity {
                            IssueSeverity::Critical => (BERRY_SOFT, BERRY_WARN),
                            IssueSeverity::Warning => (HONEY_SOFT, WOOD_DARK),
                        };
                        stardew_card(ui, bg, border, |ui| {
                            pixel_bold_label(ui, &issue.title, 13.5, INK_PRIMARY);
                            ui.label(RichText::new(&issue.detail).size(12.0).color(INK_MUTED));
                            ui.label(
                                RichText::new(format!("{}{}", t("建议：", "Tip: "), issue.suggestion))
                                    .size(12.0)
                                    .color(INK_PRIMARY),
                            );
                        });
                        ui.add_space(4.0);
                    }
                });
        }
    }

    fn ob_editor_choice(&mut self, ui: &mut egui::Ui) {
        let enabled = self.onboarding_god_mode.unwrap_or(self.config.god_mode_enabled);
        ui.horizontal(|ui| {
            let toggle = toggle_switch(ui, enabled);
            let label = ui.add(egui::Label::new(
                RichText::new(i18n::localize_str("开启上帝模式（可修改存档和发放物品）").as_ref())
                    .size(14.0).color(INK_PRIMARY)
            ).wrap().sense(Sense::click()));
            if toggle.clicked() || label.clicked() {
                self.onboarding_god_mode = Some(!enabled);
            }
        });
    }

    fn ob_step_done(&mut self, ui: &mut egui::Ui) {
        let smapi_ok = self.paths.smapi_bin.is_some();
        let companion_installed = self.config.enable_companion_mod
            && self.paths.mods_dir.as_ref().is_some_and(|d| {
                d.join(crate::companion::COMPANION_MOD_FOLDER)
                    .join("manifest.json")
                    .is_file()
            });
        let backup_enabled = self.config.backup.on_launch
            || self.config.backup.on_mod_action
            || self.config.backup.periodic_enabled;
        let items = [
            (self.paths.game_dir.is_some(), t("游戏", "Game")),
            (smapi_ok, std::borrow::Cow::Borrowed("SMAPI")),
            (companion_installed, t("小帮手", "Helper")),
            (backup_enabled, t("自动备份", "Backups")),
        ];
        ui.horizontal_wrapped(|ui| {
            for (ok, lbl) in items {
                check_chip(ui, &lbl, ok);
            }
        });
        ui.add_space(12.0);
        if !self.config.onboarding_dismissed {
            self.ob_editor_choice(ui);
            ui.add_space(6.0);
        }
        self.render_update_channel_picker(ui, update_channel_view::UpdateChannelSurface::Onboarding);
        ui.add_space(6.0);
        ui.label(
            RichText::new(t(
                "以后也可以在「系统设置」里重新打开引导或导览。",
                "You can reopen setup or the tour from Settings any time.",
            ))
            .size(12.5)
            .color(INK_MUTED),
        );
    }

    // ========================================================================
    // Spotlight feature tour
    // ========================================================================

    pub(super) fn start_feature_tour(&mut self) {
        if self.show_onboarding {
            return;
        }
        self.tour = Some(TourState {
            step: 0,
            step_at: Instant::now(),
            from: None,
            drawn: None,
            entered: None,
            return_view: self.view,
        });
    }

    fn end_feature_tour(&mut self, completed: bool) {
        self.tour_focus = None;
        if let Some(st) = self.tour.take() {
            if self.view != st.return_view {
                self.view = st.return_view;
                self.view_switched_at = Instant::now();
            }
        }
        self.config.feature_tour_done = true;
        self.config.save();
        let msg = if completed {
            t("导览结束！想再看一遍，可以在「系统设置」里打开。", "Tour finished! Replay it any time from Settings.")
        } else {
            t("已跳过导览，随时可以在「系统设置」里再打开。", "Tour skipped. You can start it from Settings any time.")
        };
        self.set_status(msg, false);
    }

    pub(super) fn render_feature_tour(&mut self, ctx: &egui::Context) {
        let stops: Vec<&TourStop> = TOUR_STOPS
            .iter()
            .filter(|s| self.tour_anchors.contains_key(&s.anchor))
            .collect();
        let Some(mut st) = self.tour.take() else {
            return;
        };
        if stops.is_empty() {
            self.tour_focus = None;
            return;
        }
        st.step = st.step.min(stops.len() - 1);

        // Show the matching page behind the spotlight.
        if st.entered != Some(st.step) {
            if let TourAnchor::Nav(v) = stops[st.step].anchor {
                if (v == ActiveView::Backup || v == ActiveView::Editor) && self.view != v {
                    self.refresh_backups();
                }
                if self.view != v {
                    self.view = v;
                    self.view_switched_at = Instant::now();
                }
            }
            st.entered = Some(st.step);
        }

        let screen = ctx.screen_rect();
        let time = ctx.input(|i| i.time) as f32;
        let focused = ctx.input(|i| i.focused);
        ctx.request_repaint_after(Duration::from_millis(if focused { 33 } else { 400 }));

        let stop = stops[st.step];
        self.tour_focus = Some(stop.anchor);
        let target = self.tour_anchors[&stop.anchor].expand(5.0);
        let since = st.step_at.elapsed().as_secs_f32();
        let k = ease_out_cubic((since / 0.38).clamp(0.0, 1.0));
        let hole = match st.from {
            Some(f) => lerp_rect(f, target, k),
            None => target,
        };
        st.drawn = Some(hole);

        let mut nav: Option<TourNav> = None;
        ctx.input(|i| {
            if i.key_pressed(Key::Escape) {
                nav = Some(TourNav::Skip);
            } else if i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::Enter) {
                nav = Some(TourNav::Next);
            } else if i.key_pressed(Key::ArrowLeft) {
                nav = Some(TourNav::Prev);
            }
        });

        let right_side = hole.right() + 60.0 + 300.0 < screen.right() - 8.0;

        egui::Area::new(Id::new("tour_dim"))
            .sense(modal_pointer_sense())
            .order(Order::Foreground)
            .fixed_pos(screen.min)
            .movable(false)
            .constrain(false)
            .show(ctx, |ui| {
                let resp = ui.allocate_rect(screen, modal_pointer_sense());
                let over_hole = resp.hover_pos().is_some_and(|p| hole.contains(p));
                if over_hole {
                    ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                }
                if resp.clicked() && over_hole {
                    nav = Some(TourNav::Next);
                }
                paint_spotlight(ui.painter(), screen, hole, time);
                paint_pointer(ui.painter(), hole, right_side, time);
            });

        let enter = ease_out_cubic((since / 0.3).clamp(0.0, 1.0));
        let dir = if right_side { 1.0 } else { -1.0 };
        let (pos, pivot) = if right_side {
            (Pos2::new(hole.right() + 56.0, hole.center().y), Align2::LEFT_CENTER)
        } else {
            (Pos2::new(hole.left() - 56.0, hole.center().y), Align2::RIGHT_CENTER)
        };
        let pos = pos + Vec2::new((1.0 - enter) * 14.0 * dir, 0.0);
        let last = st.step + 1 == stops.len();
        let bubble_w = 300.0;

        egui::Area::new(Id::new("tour_bubble"))
            .sense(modal_pointer_sense())
            .order(Order::Tooltip)
            .fixed_pos(pos)
            .pivot(pivot)
            .movable(false)
            .constrain(true)
            .show(ctx, |ui| {
                ui.multiply_opacity(enter.max(0.1));
                let idx = ui.painter().add(Shape::Noop);
                let fr = Frame::new()
                    .inner_margin(Margin::symmetric(18, 16))
                    .show(ui, |ui| {
                        ui.set_width(bubble_w - 36.0);
                        ui.horizontal(|ui| {
                            draw_pixel_icon(ui, stop.icon, 2.4);
                            ui.add_space(6.0);
                            pixel_bold_label(ui, &t(stop.title.0, stop.title.1), 18.0, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{} / {}", st.step + 1, stops.len()))
                                        .size(12.5)
                                        .color(INK_MUTED),
                                );
                            });
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new(t(stop.body.0, stop.body.1)).size(14.0).color(INK_PRIMARY));
                        ui.add_space(10.0);

                        // Progress pips
                        let n = stops.len();
                        let (pr, _) = ui.allocate_exact_size(Vec2::new(n as f32 * 9.0, 6.0), Sense::hover());
                        let mut sh = PixelShapes::new();
                        for i in 0..n {
                            let c = if i == st.step {
                                GOLD_COIN
                            } else if i < st.step {
                                JUNIMO_GREEN
                            } else {
                                PARCHMENT_DIM
                            };
                            let r = Rect::from_min_size(Pos2::new(pr.left() + i as f32 * 9.0, pr.top()), Vec2::new(6.0, 6.0));
                            pixel_box(&mut sh, r, c, WOOD_OUTLINE, 1.0, 0.0);
                        }
                        sh.paint(ui.painter());
                        ui.add_space(10.0);

                        ui.horizontal(|ui| {
                            if pixel_chip_button(ui, &t("跳过", "Skip"), PixelBtnStyle::Parchment).clicked() {
                                nav = Some(TourNav::Skip);
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let next = if last { t("完成 ★", "Done ★") } else { t("下一步 →", "Next →") };
                                if pixel_button(ui, &next, PixelBtnStyle::Green).clicked() {
                                    nav = Some(TourNav::Next);
                                }
                                if st.step > 0 && pixel_button(ui, "←", PixelBtnStyle::Parchment).clicked() {
                                    nav = Some(TourNav::Prev);
                                }
                            });
                        });
                    })
                    .response
                    .rect;
                let mut sh = PixelShapes::new();
                notched_fill(&mut sh, fr.translate(Vec2::new(0.0, 5.0)), Color32::from_rgba_unmultiplied(10, 4, 0, 140), 6.0);
                wood_frame(&mut sh, fr, PARCHMENT_BG);
                ui.painter().set(idx, sh.into_shape());
            });

        match nav {
            Some(TourNav::Next) if last => {
                self.tour = Some(st);
                self.end_feature_tour(true);
                return;
            }
            Some(TourNav::Next) => {
                st.from = st.drawn;
                st.step += 1;
                st.step_at = Instant::now();
            }
            Some(TourNav::Prev) if st.step > 0 => {
                st.from = st.drawn;
                st.step -= 1;
                st.step_at = Instant::now();
            }
            Some(TourNav::Skip) => {
                self.tour = Some(st);
                self.end_feature_tour(false);
                return;
            }
            _ => {}
        }
        self.tour = Some(st);
    }
}

// ============================================================================
// Pure painting helpers
// ============================================================================

pub(super) fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn ease_out_bounce(t: f32) -> f32 {
    let (n1, d1) = (7.5625, 2.75);
    if t < 1.0 / d1 {
        n1 * t * t
    } else if t < 2.0 / d1 {
        let t = t - 1.5 / d1;
        n1 * t * t + 0.75
    } else if t < 2.5 / d1 {
        let t = t - 2.25 / d1;
        n1 * t * t + 0.9375
    } else {
        let t = t - 2.625 / d1;
        n1 * t * t + 0.984375
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(super) fn lerp_rect(a: Rect, b: Rect, t: f32) -> Rect {
    let l = |x: f32, y: f32| x + (y - x) * t;
    Rect::from_min_max(
        Pos2::new(l(a.min.x, b.min.x), l(a.min.y, b.min.y)),
        Pos2::new(l(a.max.x, b.max.x), l(a.max.y, b.max.y)),
    )
}

fn unit(h: u32) -> f32 {
    (h % 10_000) as f32 / 10_000.0
}

fn middle_ellipsis(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_string();
    }
    let keep = max.saturating_sub(1) / 2;
    let head: String = s.chars().take(keep).collect();
    let tail: String = s.chars().skip(n - keep).collect();
    format!("{head}…{tail}")
}

fn env_hw_summary(rep: &EnvCheckReport) -> String {
    let ram = rep.total_ram_gb.map(|g| format!("{g:.1} GB")).unwrap_or_else(|| t("未知", "unknown").into_owned());
    let disk = match &rep.storage {
        Some(st) => {
            let io = match (st.read_mb_s, st.write_mb_s) {
                (Some(r), Some(w)) => format!("{} {r:.0} MB/s · {} {w:.0} MB/s", t("读", "read"), t("写", "write")),
                (Some(r), None) => format!("{} {r:.0} MB/s", t("读", "read")),
                _ => t("只读卷", "read-only volume").into_owned(),
            };
            format!("{} · {io}", st.link_speed_label)
        }
        None => t("未检测到磁盘信息", "no disk info").into_owned(),
    };
    format!("{} {} · {} {ram} · {disk}", rep.cpu_cores, t("核 CPU", "CPU cores"), t("内存", "RAM"))
}

fn sky_colors(phase: f32) -> (Color32, Color32) {
    const KEYS: [(f32, [u8; 3], [u8; 3]); 5] = [
        (0.0, [122, 160, 220], [250, 206, 170]),
        (0.35, [84, 154, 226], [186, 224, 248]),
        (0.62, [92, 150, 220], [206, 228, 240]),
        (0.84, [98, 84, 156], [246, 152, 98]),
        (1.0, [22, 26, 60], [58, 50, 108]),
    ];
    let c = |a: [u8; 3]| Color32::from_rgb(a[0], a[1], a[2]);
    for w in KEYS.windows(2) {
        let (p0, t0, b0) = w[0];
        let (p1, t1, b1) = w[1];
        if phase <= p1 {
            let k = ((phase - p0) / (p1 - p0)).clamp(0.0, 1.0);
            return (mix(c(t0), c(t1), k), mix(c(b0), c(b1), k));
        }
    }
    (c(KEYS[4].1), c(KEYS[4].2))
}

/// Pixel-stepped filled disc (3px rows).
fn pixel_disc(sh: &mut PixelShapes, cx: f32, cy: f32, r: f32, c: Color32) {
    let step = 3.0;
    let mut y = -r;
    while y < r {
        let yy = y + step * 0.5;
        let half = ((r * r - yy * yy).max(0.0).sqrt() / step).round() * step;
        if half > 0.0 {
            sh.xywh((cx - half).floor(), (cy + y).floor(), half * 2.0, step, c);
        }
        y += step;
    }
}

/// A Junimo body with its leaf sprout; `y` is the top of the body, `k` the pixel scale.
pub(super) fn junimo(sh: &mut PixelShapes, x: f32, y: f32, k: f32, body: Color32, blink: bool) {
    let (x, y) = (x.floor(), y.floor());
    sh.xywh(x + 3.0 * k, y - 4.0 * k, k, 3.0 * k, WOOD_OUTLINE);
    sh.xywh(x + 4.0 * k, y - 4.0 * k, 2.0 * k, k, JUNIMO_HI);
    notched_fill(sh, Rect::from_min_size(Pos2::new(x - k, y - k), Vec2::new(10.0 * k, 9.0 * k)), WOOD_OUTLINE, 2.0 * k);
    notched_fill(sh, Rect::from_min_size(Pos2::new(x, y), Vec2::new(8.0 * k, 7.0 * k)), body, k);
    sh.xywh(x + k, y + k, 2.0 * k, k, mix(body, Color32::WHITE, 0.45));
    sh.xywh(x + k, y + 6.0 * k, 6.0 * k, k, mix(body, WOOD_OUTLINE, 0.3));
    if !blink {
        sh.xywh(x + 2.0 * k, y + 3.0 * k, k, 2.0 * k, WOOD_OUTLINE);
        sh.xywh(x + 5.0 * k, y + 3.0 * k, k, 2.0 * k, WOOD_OUTLINE);
    } else {
        sh.xywh(x + 2.0 * k, y + 4.0 * k, k, k, WOOD_OUTLINE);
        sh.xywh(x + 5.0 * k, y + 4.0 * k, k, k, WOOD_OUTLINE);
    }
}

fn star(sh: &mut PixelShapes, c: Pos2, time: f32) {
    let s = if (time * 3.0).sin() > 0.0 { 1.0 } else { 0.0 };
    let (x, y) = (c.x.floor(), c.y.floor());
    sh.xywh(x - 2.0, y - 7.0 - s, 4.0, 14.0 + 2.0 * s, WOOD_OUTLINE);
    sh.xywh(x - 7.0 - s, y - 2.0, 14.0 + 2.0 * s, 4.0, WOOD_OUTLINE);
    sh.xywh(x - 1.0, y - 6.0 - s, 2.0, 12.0 + 2.0 * s, GOLD_HI);
    sh.xywh(x - 6.0 - s, y - 1.0, 12.0 + 2.0 * s, 2.0, GOLD_HI);
    sh.xywh(x - 1.0, y - 1.0, 2.0, 2.0, Color32::WHITE);
}

fn twinkle(sh: &mut PixelShapes, c: Pos2, size: f32, col: Color32) {
    let (x, y) = (c.x.floor(), c.y.floor());
    sh.xywh(x - 1.0, y - size, 2.0, size * 2.0, col);
    sh.xywh(x - size, y - 1.0, size * 2.0, 2.0, col);
}

fn paint_hero(p: &egui::Painter, center: Pos2, px: f32, icon: PixelIcon, time: f32) {
    let side = px * 10.0;
    let pulse = (time * 2.0).sin() * 0.5 + 0.5;
    let mut sh = PixelShapes::new();
    let base_r = side * 0.62;
    for (grow, a) in [(22.0, 22u8), (12.0, 34), (4.0, 48)] {
        pixel_disc(
            &mut sh,
            center.x,
            center.y,
            base_r + grow + pulse * 4.0,
            Color32::from_rgba_unmultiplied(255, 240, 170, a),
        );
    }
    for k in 0..4 {
        let ang = time * 1.1 + k as f32 * TAU / 4.0;
        let r = side * 0.85;
        let pos = center + Vec2::new(ang.cos() * r, ang.sin() * r * 0.55);
        let size = 2.0 + ((time * 4.0 + k as f32 * 1.7).sin() * 0.5 + 0.5) * 3.0;
        twinkle(&mut sh, pos, size.round(), if k % 2 == 0 { PARCHMENT_HI } else { GOLD_HI });
    }
    sh.paint(p);
    let o = Pos2::new((center.x - side * 0.5).floor(), (center.y - side * 0.5).floor());
    paint_pixel_icon_at(p, icon, o, px);
}

/// Cuts `text` with an ellipsis so it fits in `max_w` at `font`.
fn fit_text(p: &egui::Painter, text: &str, font: FontId, max_w: f32) -> String {
    let width = |s: &str| p.layout_no_wrap(s.to_string(), font.clone(), INK_PRIMARY).size().x;
    if width(text) <= max_w {
        return text.to_string();
    }
    let mut chars: Vec<char> = text.chars().collect();
    while !chars.is_empty() {
        chars.pop();
        let s: String = chars.iter().collect::<String>() + "…";
        if width(&s) <= max_w {
            return s;
        }
    }
    String::new()
}

/// Status chip with a painted pixel check mark (the pixel font has no ✓ glyph).
pub(super) fn check_chip(ui: &mut egui::Ui, label: &str, ok: bool) {
    let font = FontId::new(13.0, FontFamily::Proportional);
    let fg = if ok { JUNIMO_LO } else { INK_MUTED };
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, fg);
    let size = Vec2::new(galley.size().x + 34.0, 24.0);
    let (r, _) = ui.allocate_exact_size(size, Sense::hover());
    let mut sh = PixelShapes::new();
    if ok {
        pixel_box(&mut sh, r, JUNIMO_SOFT, JUNIMO_GREEN, 2.0, 2.0);
        let (x, y) = (r.left() + 7.0, r.center().y - 4.0);
        sh.xywh(x, y + 3.0, 3.0, 3.0, JUNIMO_GREEN);
        sh.xywh(x + 3.0, y + 5.0, 3.0, 3.0, JUNIMO_GREEN);
        sh.xywh(x + 6.0, y + 2.0, 3.0, 3.0, JUNIMO_GREEN);
        sh.xywh(x + 9.0, y - 1.0, 3.0, 3.0, JUNIMO_GREEN);
    } else {
        pixel_box(&mut sh, r, PARCHMENT_DIM, WOOD_MID, 2.0, 2.0);
        sh.xywh(r.left() + 8.0, r.center().y - 1.0, 10.0, 3.0, WOOD_MID);
    }
    sh.paint(ui.painter());
    ui.painter().galley(Pos2::new(r.left() + 25.0, r.center().y - galley.size().y * 0.5), galley, fg);
}

/// Informational only: no card outlines, raised states or independent hit targets.
fn helper_summary(ui: &mut egui::Ui) -> egui::Response {
    let caption = [t("实时看板", "Live data"), t("游戏截图", "Screenshots"), t("模组设置", "Mod settings")].join("  ·  ");
    ui.add(egui::Label::new(RichText::new(caption).size(13.0).color(INK_MUTED))
        .wrap().selectable(false).sense(Sense::hover()))
}

#[cfg(test)]
mod helper_scope_tests {
    use super::*;

    #[test]
    fn read_only_helper_and_only_explicit_backup_choice_in_both_layouts() {
        let previous = i18n::active_lang();
        for lang in [AppLang::ZhHans, AppLang::En] {
            i18n::set_active_lang(lang);
            for width in [260.0, 700.0] {
                let ctx = egui::Context::default();
                let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 360.0));
                let frame = |click: Option<Pos2>| {
                    let mut events = Vec::new();
                    if let Some(pos) = click {
                        events.push(egui::Event::PointerMoved(pos));
                        for pressed in [true, false] {
                            events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
                        }
                    }
                    let mut picked = None;
                    let mut info = Rect::NOTHING;
                    let out = ctx.run(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            let summary = helper_summary(ui);
                            assert!(!summary.sense.senses_click());
                            info = summary.rect;
                            picked = JunimoApp::backup_choices(ui, BackupTier::Custom, 0.0);
                            assert!(screen.contains_rect(ui.min_rect()));
                        });
                    });
                    (info, picked, out)
                };
                let (info, picked, out) = frame(None);
                assert_eq!(picked,None);
                let frequent = t("高频", "Frequent");
                let position = out.shapes.iter().find_map(|shape| {
                    if let Shape::Text(text) = &shape.shape {
                        if text.galley.text().starts_with(frequent.as_ref()) {
                            return Some(text.visual_bounding_rect().center());
                        }
                    }
                    None
                }).unwrap();
                assert_eq!(frame(Some(info.center())).1,None);
                assert_eq!(frame(Some(position)).1,Some(BackupTier::Iridium));
            }
        }
        i18n::set_active_lang(previous);
    }
}

/// Little computer being swept by a magnifying glass while the hardware check runs.
fn paint_scan_anim(p: &egui::Painter, r: Rect, time: f32) {
    let mut sh = PixelShapes::new();
    let mon = Rect::from_min_size(Pos2::new(r.left() + 8.0, r.top() + 4.0), Vec2::new(76.0, 46.0));
    pixel_box(&mut sh, mon, TERM_BG, WOOD_OUTLINE, 3.0, 3.0);
    sh.xywh(mon.center().x - 6.0, mon.bottom(), 12.0, 6.0, WOOD_MID);
    sh.xywh(mon.center().x - 16.0, mon.bottom() + 6.0, 32.0, 4.0, WOOD_OUTLINE);
    for row in 0..4 {
        let w = 14.0 + ((time * 3.0 + row as f32 * 1.4).sin() * 0.5 + 0.5) * 40.0;
        sh.xywh(mon.left() + 8.0, mon.top() + 8.0 + row as f32 * 8.0, w.floor(), 4.0, if row % 2 == 0 { TERM_GREEN } else { TERM_GOLD });
    }
    let mx = mon.left() + 8.0 + ((time * 1.6).sin() * 0.5 + 0.5) * (mon.width() - 16.0);
    let my = mon.center().y - 4.0 + (time * 2.3).cos() * 6.0;
    let lens = Rect::from_center_size(Pos2::new(mx.floor(), my.floor()), Vec2::splat(24.0));
    pixel_box(&mut sh, lens, Color32::from_rgba_unmultiplied(172, 214, 244, 110), WOOD_OUTLINE, 3.0, 6.0);
    sh.xywh(lens.left() + 6.0, lens.top() + 5.0, 4.0, 2.0, Color32::WHITE);
    for k in 0..3 {
        let o = k as f32 * 4.0;
        sh.xywh(lens.right() - 2.0 + o, lens.bottom() - 2.0 + o, 5.0, 5.0, WOOD_MID);
    }
    sh.paint(p);
    let dots = ".".repeat(1 + ((time * 2.5) as usize % 3));
    p.text(
        Pos2::new(mon.right() + 24.0, mon.center().y),
        Align2::LEFT_CENTER,
        format!("{}{dots}", t("正在检测", "Checking")),
        FontId::new(15.0, FontFamily::Proportional),
        INK_MUTED,
    );
}

/// Dims everything except `hole`, with pixel-notched hole corners and a pulsing gold bracket frame.
pub(super) fn paint_spotlight(p: &egui::Painter, s: Rect, hole: Rect, time: f32) {
    let dim = Color32::from_rgba_unmultiplied(18, 8, 4, 182);
    let h = Rect::from_min_max(hole.min.floor(), hole.max.ceil());
    let mut sh = PixelShapes::new();
    sh.rect(Rect::from_min_max(s.min, Pos2::new(s.right(), h.top())), dim);
    sh.rect(Rect::from_min_max(Pos2::new(s.left(), h.bottom()), s.max), dim);
    sh.rect(Rect::from_min_max(Pos2::new(s.left(), h.top()), Pos2::new(h.left(), h.bottom())), dim);
    sh.rect(Rect::from_min_max(Pos2::new(h.right(), h.top()), Pos2::new(s.right(), h.bottom())), dim);
    // Stair-stepped corners of the hole
    for (x, y, sx, sy) in [
        (h.left(), h.top(), 1.0, 1.0),
        (h.right(), h.top(), -1.0, 1.0),
        (h.left(), h.bottom(), 1.0, -1.0),
        (h.right(), h.bottom(), -1.0, -1.0),
    ] {
        let rx = |w: f32| if sx > 0.0 { x } else { x - w };
        let ry = |hh: f32| if sy > 0.0 { y } else { y - hh };
        sh.xywh(rx(4.0), ry(2.0), 4.0, 2.0, dim);
        sh.xywh(rx(2.0), ry(4.0) + if sy > 0.0 { 2.0 } else { 0.0 }, 2.0, 2.0, dim);
    }
    // Pulsing gold corner brackets
    let pulse = ((time * 4.0).sin() * 0.5 + 0.5) * 3.0;
    let g = h.expand(3.0 + pulse);
    let len = 12.0;
    for (x, y, sx, sy) in [
        (g.left(), g.top(), 1.0, 1.0),
        (g.right(), g.top(), -1.0, 1.0),
        (g.left(), g.bottom(), 1.0, -1.0),
        (g.right(), g.bottom(), -1.0, -1.0),
    ] {
        for (c, grow) in [(WOOD_OUTLINE, 1.0), (GOLD_HI, 0.0)] {
            let hx = if sx > 0.0 { x - grow } else { x - len - grow };
            let hy = if sy > 0.0 { y - grow } else { y - 3.0 - grow };
            sh.xywh(hx, hy, len + grow * 2.0, 3.0 + grow * 2.0, c);
            let vx = if sx > 0.0 { x - grow } else { x - 3.0 - grow };
            let vy = if sy > 0.0 { y - grow } else { y - len - grow };
            sh.xywh(vx, vy, 3.0 + grow * 2.0, len + grow * 2.0, c);
        }
    }
    // Twinkles on two corners
    let tw = 2.0 + ((time * 5.0).sin() * 0.5 + 0.5) * 3.0;
    twinkle(&mut sh, Pos2::new(g.right() + 6.0, g.top() - 6.0), tw.round(), PARCHMENT_HI);
    let tw2 = 2.0 + ((time * 5.0 + 2.0).sin() * 0.5 + 0.5) * 2.0;
    twinkle(&mut sh, Pos2::new(g.left() - 6.0, g.bottom() + 6.0), tw2.round(), GOLD_HI);
    sh.paint(p);
}

/// Bobbing pixel arrow pointing at the spotlight from the bubble's side.
pub(super) fn paint_pointer(p: &egui::Painter, hole: Rect, right_side: bool, time: f32) {
    const GRID: [&str; 9] = [
        "....BB......",
        "...BhB......",
        "..BhYBBBBBBB",
        ".BhYYhhhhhhB",
        "BhYYYYYYYYYB",
        ".BoYYooooooB",
        "..BoYBBBBBBB",
        "...BoB......",
        "....BB......",
    ];
    let px = 3.0;
    let w = 12.0 * px;
    let bob = ((time * 6.0).sin() * 0.5 + 0.5) * 7.0;
    let y = (hole.center().y - 4.5 * px).floor();
    let x = if right_side {
        hole.right() + 8.0 + bob
    } else {
        hole.left() - 8.0 - w - bob
    }
    .floor();
    let mut sh = PixelShapes::new();
    for (row, line) in GRID.iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            let c = match ch {
                'B' => WOOD_OUTLINE,
                'Y' => GOLD_COIN,
                'h' => GOLD_HI,
                'o' => GOLD_LO,
                _ => continue,
            };
            let cx = if right_side { col } else { 11 - col } as f32;
            sh.xywh(x + cx * px, y + row as f32 * px, px, px, c);
        }
    }
    sh.paint(p);
}

/// Full-screen farm backdrop: time-of-day sky, clouds, hills, trees, farmhouse, fence, path with
/// a Junimo parade, a crop plot, seasonal particles, and fireworks on the final page.
fn paint_farm_scene(p: &egui::Painter, s: Rect, phase: f32, time: f32, season: Season, celebrate: bool) {
    let night = smoothstep(0.86, 1.0, phase);
    let dusk = smoothstep(0.66, 0.84, phase) * (1.0 - night);
    let (sky_top, sky_bot) = sky_colors(phase);
    let night_c = Color32::from_rgb(30, 32, 72);
    let tint = |c: Color32| mix(c, night_c, night * 0.5 + dusk * 0.12);
    let ground_h = (s.height() * 0.24).clamp(110.0, 190.0).floor();
    let gy = (s.bottom() - ground_h).floor();
    let w = s.width();
    let mut sh = PixelShapes::new();

    // Authentic chunky Stardew pixel-art sky bands with lightweight sparse pixel dithering
    let px_step = 12.0_f32;
    let bands = 9usize;
    for i in 0..bands {
        let t0 = i as f32 / bands as f32;
        let t1 = (i + 1) as f32 / bands as f32;
        let y0 = ((s.top() + (gy - s.top()) * t0) / px_step).floor() * px_step;
        let y1 = ((s.top() + (gy - s.top()) * t1) / px_step).ceil() * px_step;
        let col = mix(sky_top, sky_bot, t0.powf(1.25));
        sh.rect(Rect::from_min_max(Pos2::new(s.left(), y0), Pos2::new(s.right(), y1)), col);
        if i + 1 < bands && i % 2 == 0 {
            let next_col = mix(sky_top, sky_bot, t1.powf(1.25));
            let mut dx = s.left() + ((i % 3) as f32) * px_step;
            while dx < s.right() {
                sh.xywh(dx, y1 - px_step, px_step, px_step, next_col);
                dx += px_step * 3.0;
            }
        }
    }

    // Stars
    if night > 0.02 {
        for i in 0..90u32 {
            let h = hash32(i.wrapping_mul(2_654_435_761).wrapping_add(17));
            let x = s.left() + unit(h) * w;
            let y = s.top() + unit(h >> 7) * (gy - s.top()) * 0.75;
            let tw = 0.55 + 0.45 * (time * (1.2 + (h % 3) as f32) + i as f32).sin();
            let a = (night * tw * 255.0) as u8;
            let c = Color32::from_rgba_unmultiplied(255, 250, 220, a);
            if h.is_multiple_of(9) {
                twinkle(&mut sh, Pos2::new(x, y), 3.0, c);
            } else {
                let sz = if h.is_multiple_of(3) { 3.0 } else { 2.0 };
                sh.xywh(x.floor(), y.floor(), sz, sz, c);
            }
        }
    }

    // Sun arcs across the pages, then the moon rises
    let pn = (phase / 0.86).clamp(0.0, 1.0);
    let sun_a = 1.0 - night;
    if sun_a > 0.01 {
        let ang = PI * (0.18 + 0.64 * pn);
        // Morning on the left, afternoon on the right, so the sun never sits behind the hero sprite.
        let cx = if pn < 0.5 {
            s.left() + w * (0.06 + 0.26 * (pn / 0.5))
        } else {
            s.left() + w * (0.68 + 0.26 * ((pn - 0.5) / 0.5))
        };
        let arc = (gy - s.top() - 90.0).max(60.0);
        let cy = gy - 30.0 - arc * ang.sin();
        let core = mix(GOLD_HI, AUTUMN_ORANGE, dusk);
        let rim = mix(GOLD_COIN, AUTUMN_RED, dusk);
        pixel_disc(&mut sh, cx, cy, 40.0, Color32::from_rgba_unmultiplied(255, 236, 160, (34.0 * sun_a) as u8));
        pixel_disc(&mut sh, cx, cy, 33.0, Color32::from_rgba_unmultiplied(255, 236, 160, (44.0 * sun_a) as u8));
        pixel_disc(&mut sh, cx, cy, 26.0, rim.gamma_multiply(sun_a));
        pixel_disc(&mut sh, cx, cy, 21.0, core.gamma_multiply(sun_a));
        sh.xywh((cx - 12.0).floor(), (cy - 14.0).floor(), 6.0, 3.0, Color32::WHITE.gamma_multiply(sun_a * 0.8));
    }
    if night > 0.01 {
        let (mx, my) = (s.left() + w * 0.8, s.top() + (gy - s.top()) * 0.22);
        pixel_disc(&mut sh, mx, my, 30.0, Color32::from_rgba_unmultiplied(240, 236, 200, (30.0 * night) as u8));
        pixel_disc(&mut sh, mx, my, 21.0, Color32::from_rgb(240, 236, 206).gamma_multiply(night));
        let crater = Color32::from_rgb(214, 208, 178).gamma_multiply(night);
        sh.xywh(mx - 9.0, my - 3.0, 6.0, 5.0, crater);
        sh.xywh(mx + 3.0, my + 6.0, 5.0, 4.0, crater);
        pixel_disc(&mut sh, mx + 11.0, my - 7.0, 18.0, mix(sky_top, sky_bot, 0.2).gamma_multiply(night));
    }

    // Clouds
    let cloud_c = mix(mix(Color32::WHITE, Color32::from_rgb(252, 196, 176), dusk * 0.6), sky_top, 0.12 + night * 0.62);
    let cloud_s = mix(cloud_c, sky_top, 0.3);
    for i in 0..6u32 {
        let h = hash32(i.wrapping_mul(7919).wrapping_add(3));
        let speed = 5.0 + (h % 9) as f32;
        let span = w + 260.0;
        let x = s.left() - 130.0 + (unit(h) * span + time * speed).rem_euclid(span);
        let y = s.top() + 26.0 + unit(h >> 9) * (gy - s.top()) * 0.42;
        let k = 0.8 + ((h >> 20) % 5) as f32 * 0.15;
        let (x, y) = (x.floor(), y.floor());
        notched_fill(&mut sh, Rect::from_min_size(Pos2::new(x, y + 12.0 * k), Vec2::new(64.0 * k, 12.0 * k)), cloud_c, 4.0);
        notched_fill(&mut sh, Rect::from_min_size(Pos2::new(x + 10.0 * k, y + 4.0 * k), Vec2::new(24.0 * k, 14.0 * k)), cloud_c, 4.0);
        notched_fill(&mut sh, Rect::from_min_size(Pos2::new(x + 28.0 * k, y), Vec2::new(26.0 * k, 18.0 * k)), cloud_c, 5.0);
        sh.xywh(x + 4.0, y + 21.0 * k, 56.0 * k, 3.0, cloud_s);
    }

    // Hills (far + near)
    let (far, near) = match season {
        Season::Spring => (Color32::from_rgb(132, 186, 128), Color32::from_rgb(92, 160, 76)),
        Season::Summer => (Color32::from_rgb(104, 156, 100), Color32::from_rgb(66, 134, 58)),
        Season::Fall => (Color32::from_rgb(190, 136, 92), Color32::from_rgb(174, 104, 58)),
        Season::Winter => (Color32::from_rgb(200, 214, 234), Color32::from_rgb(226, 236, 248)),
    };
    let far = tint(mix(far, sky_bot, 0.3));
    let near = tint(near);
    let col_w = 6.0;
    let mut x = s.left();
    while x < s.right() {
        let hf = 70.0 + 34.0 * (x * 0.0045 + 1.7).sin() + 18.0 * (x * 0.013 + 0.4).sin();
        let hf = (hf / 3.0).floor() * 3.0;
        sh.xywh(x, gy - hf, col_w, hf, far);
        if season == Season::Winter {
            sh.xywh(x, gy - hf, col_w, 3.0, tint(SNOW_WHITE));
        }
        x += col_w;
    }
    let mut x = s.left();
    while x < s.right() {
        let hn = 34.0 + 18.0 * (x * 0.007 + 4.0).sin() + 10.0 * (x * 0.019 + 2.2).sin();
        let hn = (hn / 3.0).floor() * 3.0;
        sh.xywh(x, gy - hn, col_w, hn, near);
        sh.xywh(x, gy - hn, col_w, 2.0, mix(near, Color32::WHITE, 0.18));
        x += col_w;
    }

    // Trees standing on the horizon
    for (i, fx) in [0.03f32, 0.085, 0.15, 0.22, 0.965].iter().enumerate() {
        let tx = (s.left() + w * fx).floor();
        let base = gy + 2.0;
        let trunk = tint(WOOD_MID);
        sh.xywh(tx - 3.0, base - 16.0, 6.0, 16.0, tint(WOOD_OUTLINE));
        sh.xywh(tx - 2.0, base - 16.0, 4.0, 16.0, trunk);
        if season == Season::Winter {
            let pine = tint(Color32::from_rgb(52, 104, 78));
            for (j, (wd, yy)) in [(34.0, 26.0), (26.0, 38.0), (16.0, 48.0)].iter().enumerate() {
                let r = Rect::from_min_size(Pos2::new(tx - wd * 0.5, base - yy), Vec2::new(*wd, 12.0));
                notched_fill(&mut sh, r, pine, 3.0);
                sh.xywh(r.left() + 3.0 + j as f32, r.top(), wd - 6.0 - 2.0 * j as f32, 3.0, tint(SNOW_WHITE));
            }
        } else {
            let leaf = match season {
                Season::Spring => Color32::from_rgb(96, 170, 68),
                Season::Summer => Color32::from_rgb(58, 136, 52),
                _ => [AUTUMN_ORANGE, AUTUMN_RED, GOLD_COIN][i % 3],
            };
            let leaf = tint(leaf);
            let hi = mix(leaf, Color32::WHITE, 0.22);
            let lo = mix(leaf, WOOD_OUTLINE, 0.25);
            let c1 = Rect::from_min_size(Pos2::new(tx - 17.0, base - 42.0), Vec2::new(34.0, 28.0));
            let c2 = Rect::from_min_size(Pos2::new(tx - 11.0, base - 52.0), Vec2::new(22.0, 14.0));
            notched_fill(&mut sh, c1.expand(1.0), tint(WOOD_OUTLINE), 6.0);
            notched_fill(&mut sh, c2.expand(1.0), tint(WOOD_OUTLINE), 5.0);
            notched_fill(&mut sh, c1, leaf, 6.0);
            notched_fill(&mut sh, c2, leaf, 5.0);
            sh.xywh(c2.left() + 4.0, c2.top() + 3.0, 8.0, 3.0, hi);
            sh.xywh(c1.left() + 4.0, c1.bottom() - 5.0, 26.0, 3.0, lo);
            if season == Season::Spring {
                for k in 0..5u32 {
                    let hh = hash32(i as u32 * 31 + k);
                    sh.xywh(c1.left() + 4.0 + unit(hh) * 24.0, c1.top() + 2.0 + unit(hh >> 8) * 18.0, 3.0, 3.0, tint(BLOSSOM_PINK));
                }
            }
        }
    }

    // Ground
    let (grass, grass_dk, grass_hi) = match season {
        Season::Spring => (Color32::from_rgb(112, 180, 70), Color32::from_rgb(78, 146, 50), Color32::from_rgb(150, 206, 96)),
        Season::Summer => (Color32::from_rgb(84, 160, 56), Color32::from_rgb(58, 128, 42), Color32::from_rgb(118, 188, 76)),
        Season::Fall => (Color32::from_rgb(170, 150, 74), Color32::from_rgb(138, 112, 52), Color32::from_rgb(200, 178, 96)),
        Season::Winter => (Color32::from_rgb(236, 242, 250), SNOW_SHADE, SNOW_WHITE),
    };
    let (grass, grass_dk, grass_hi) = (tint(grass), tint(grass_dk), tint(grass_hi));
    sh.rect(Rect::from_min_max(Pos2::new(s.left(), gy), s.max), grass);
    sh.xywh(s.left(), gy, w, 3.0, grass_hi);
    let tile = 16.0;
    let mut ty = gy + 6.0;
    let mut row = 0u32;
    while ty < s.bottom() {
        let mut tx = s.left() + if row.is_multiple_of(2) { 0.0 } else { 8.0 };
        let mut col = 0u32;
        while tx < s.right() {
            let h = hash32(col.wrapping_mul(31).wrapping_add(row.wrapping_mul(977)));
            if h.is_multiple_of(5) {
                sh.xywh(tx + 3.0, ty + 4.0, 1.0, 3.0, grass_dk);
                sh.xywh(tx + 5.0, ty + 3.0, 1.0, 4.0, grass_dk);
            }
            match season {
                Season::Spring if h.is_multiple_of(13) => {
                    let c = if h & 0x100 != 0 { BLOSSOM_PINK } else { GOLD_HI };
                    sh.xywh(tx + 8.0, ty + 6.0, 3.0, 3.0, tint(c));
                    sh.xywh(tx + 9.0, ty + 7.0, 1.0, 1.0, tint(Color32::WHITE));
                }
                Season::Summer if h.is_multiple_of(17) => {
                    sh.xywh(tx + 8.0, ty + 6.0, 3.0, 3.0, tint(GOLD_HI));
                }
                Season::Fall if h.is_multiple_of(9) => {
                    let c = if h & 0x100 != 0 { AUTUMN_ORANGE } else { AUTUMN_RED };
                    sh.xywh(tx + 7.0, ty + 7.0, 4.0, 2.0, tint(c));
                }
                Season::Winter if h.is_multiple_of(7) => {
                    sh.xywh(tx + 6.0, ty + 7.0, 4.0, 1.0, tint(ICE_BLUE));
                }
                _ => {}
            }
            tx += tile;
            col += 1;
        }
        ty += tile;
        row += 1;
    }

    // Farmhouse on the right
    let house = if w >= 760.0 {
        let hw = 150.0;
        let hx = (s.right() - hw - 64.0).floor();
        let base = gy + 16.0;
        let wall_h = 66.0;
        let walls = Rect::from_min_size(Pos2::new(hx, base - wall_h), Vec2::new(hw, wall_h));
        pixel_box(&mut sh, walls, tint(WOOD_LIGHT), WOOD_OUTLINE, 2.0, 0.0);
        let mut py = walls.top() + 8.0;
        while py < walls.bottom() - 4.0 {
            sh.xywh(walls.left() + 2.0, py, hw - 4.0, 1.0, tint(WOOD_MID));
            py += 8.0;
        }
        // Chimney + smoke
        let ch = Rect::from_min_size(Pos2::new(hx + hw - 44.0, walls.top() - 40.0), Vec2::new(14.0, 30.0));
        pixel_box(&mut sh, ch, tint(Color32::from_rgb(150, 140, 132)), WOOD_OUTLINE, 2.0, 0.0);
        for j in 0..4 {
            let tt = (time * 0.35 + j as f32 * 0.25).fract();
            let sx = ch.center().x + (tt * 6.0 + j as f32).sin() * 5.0 + tt * 16.0;
            let sy = ch.top() - 4.0 - tt * 62.0;
            let sz = (6.0 + tt * 9.0).floor();
            notched_fill(
                &mut sh,
                Rect::from_center_size(Pos2::new(sx.floor(), sy.floor()), Vec2::splat(sz)),
                Color32::from_rgba_unmultiplied(236, 236, 240, ((1.0 - tt) * 150.0) as u8),
                2.0,
            );
        }
        // Stepped roof
        let rows = 11;
        let roof_w = hw + 24.0;
        for i in 0..rows {
            let rw = (roof_w * (1.0 - i as f32 / (rows as f32 + 1.0)) / 2.0).floor() * 2.0;
            let ry = walls.top() - (i + 1) as f32 * 4.0;
            let rx = walls.center().x - rw * 0.5;
            sh.xywh(rx - 2.0, ry - 1.0, rw + 4.0, 6.0, WOOD_OUTLINE);
            let c = if season == Season::Winter && i >= rows - 3 {
                tint(SNOW_WHITE)
            } else if i % 2 == 0 {
                tint(BERRY_WARN)
            } else {
                tint(BERRY_LO)
            };
            sh.xywh(rx, ry, rw, 4.0, c);
        }
        if season == Season::Winter {
            sh.xywh(walls.left() - 12.0, walls.top() - 5.0, hw + 24.0, 3.0, tint(SNOW_WHITE));
        }
        // Door & windows
        let door = Rect::from_min_size(Pos2::new(walls.center().x - 12.0, base - 38.0), Vec2::new(24.0, 36.0));
        pixel_box(&mut sh, door, tint(WOOD_SHADOW), WOOD_OUTLINE, 2.0, 0.0);
        sh.xywh(door.right() - 7.0, door.center().y, 3.0, 3.0, GOLD_HI);
        for wx in [walls.left() + 16.0, walls.right() - 42.0] {
            let win = Rect::from_min_size(Pos2::new(wx, base - 50.0), Vec2::new(26.0, 20.0));
            let lit = night + dusk * 0.6;
            if lit > 0.05 {
                notched_fill(&mut sh, win.expand(6.0), Color32::from_rgba_unmultiplied(255, 214, 98, (60.0 * lit) as u8), 4.0);
            }
            let glass = mix(ICE_BLUE, GOLD_HI, lit.min(1.0));
            pixel_box(&mut sh, win, glass, WOOD_OUTLINE, 2.0, 0.0);
            sh.xywh(win.center().x - 1.0, win.top() + 2.0, 2.0, 16.0, WOOD_OUTLINE);
            sh.xywh(win.left() + 2.0, win.center().y - 1.0, 22.0, 2.0, WOOD_OUTLINE);
            if lit < 0.5 {
                sh.xywh(win.left() + 4.0, win.top() + 4.0, 4.0, 2.0, Color32::WHITE);
            }
        }
        Some(walls.expand2(Vec2::new(14.0, 0.0)))
    } else {
        None
    };

    // Fence along the horizon (gap where the farmhouse stands)
    let fence_c = tint(WOOD_MID);
    let mut fx = s.left() + 6.0;
    while fx < s.right() {
        let blocked = house.is_some_and(|h| fx + 6.0 > h.left() && fx < h.right());
        if !blocked {
            let post = Rect::from_min_size(Pos2::new(fx, gy - 18.0), Vec2::new(6.0, 24.0));
            pixel_box(&mut sh, post, fence_c, WOOD_OUTLINE, 1.0, 1.0);
            if season == Season::Winter {
                sh.xywh(fx - 1.0, gy - 20.0, 8.0, 3.0, tint(SNOW_WHITE));
            }
            let next = fx + 28.0;
            let next_blocked = house.is_some_and(|h| next + 6.0 > h.left() && next < h.right());
            if !next_blocked && next < s.right() {
                for ry in [gy - 12.0, gy - 4.0] {
                    sh.xywh(fx + 6.0, ry, 22.0, 4.0, WOOD_OUTLINE);
                    sh.xywh(fx + 6.0, ry + 1.0, 22.0, 2.0, fence_c);
                }
            }
        }
        fx += 28.0;
    }

    // Dirt path
    let path_top = (gy + ground_h * 0.4).floor();
    let path_c = if season == Season::Winter { Color32::from_rgb(208, 214, 228) } else { Color32::from_rgb(206, 168, 110) };
    let path_c = tint(path_c);
    sh.xywh(s.left(), path_top, w, 22.0, path_c);
    sh.xywh(s.left(), path_top, w, 2.0, mix(path_c, WOOD_OUTLINE, 0.25));
    sh.xywh(s.left(), path_top + 20.0, w, 2.0, mix(path_c, Color32::WHITE, 0.2));
    for i in 0..((w / 30.0) as u32) {
        let h = hash32(i.wrapping_mul(613).wrapping_add(9));
        sh.xywh(s.left() + i as f32 * 30.0 + unit(h) * 20.0, path_top + 5.0 + unit(h >> 8) * 12.0, 3.0, 2.0, mix(path_c, WOOD_OUTLINE, 0.2));
    }

    // Crop plot under the path
    let plot = Rect::from_min_size(Pos2::new(s.left() + 36.0, path_top + 34.0), Vec2::new(172.0, 30.0));
    let plot_visible = plot.bottom() < s.bottom() - 2.0;
    if plot_visible {
        pixel_box(&mut sh, plot, tint(SOIL_MID), WOOD_OUTLINE, 2.0, 2.0);
        for k in 0..2 {
            let mut x = plot.left() + 6.0 + k as f32 * 4.0;
            while x < plot.right() - 10.0 {
                sh.xywh(x, plot.top() + 9.0 + k as f32 * 8.0, 6.0, 1.0, tint(SOIL_DARK));
                x += 12.0;
            }
        }
        if season == Season::Winter {
            sh.xywh(plot.left() + 2.0, plot.top(), plot.width() - 4.0, 5.0, tint(SNOW_WHITE));
            // Snowman and holly bushes resting on the frozen plot
            let mut x = plot.left() + 12.0;
            let mut k = 0;
            while x < plot.right() - 26.0 {
                let base = plot.top() + 2.0;
                if k % 3 == 1 {
                    notched_fill(&mut sh, Rect::from_min_size(Pos2::new(x, base - 16.0), Vec2::new(18.0, 16.0)), tint(SNOW_WHITE), 4.0);
                    notched_fill(&mut sh, Rect::from_min_size(Pos2::new(x + 3.0, base - 27.0), Vec2::new(12.0, 12.0)), tint(SNOW_WHITE), 3.0);
                    sh.xywh(x + 6.0, base - 23.0, 2.0, 2.0, WOOD_OUTLINE);
                    sh.xywh(x + 11.0, base - 23.0, 2.0, 2.0, WOOD_OUTLINE);
                    sh.xywh(x + 13.0, base - 21.0, 4.0, 2.0, AUTUMN_ORANGE);
                    sh.xywh(x + 2.0, base - 17.0, 14.0, 3.0, tint(BERRY_WARN));
                } else {
                    notched_fill(&mut sh, Rect::from_min_size(Pos2::new(x, base - 14.0), Vec2::new(20.0, 14.0)), tint(JUNIMO_LO), 4.0);
                    sh.xywh(x + 4.0, base - 12.0, 6.0, 3.0, tint(JUNIMO_GREEN));
                    sh.xywh(x + 13.0, base - 9.0, 3.0, 3.0, BERRY_WARN);
                    sh.xywh(x + 8.0, base - 6.0, 3.0, 3.0, BERRY_WARN);
                    sh.xywh(x + 2.0, base - 16.0, 16.0, 4.0, tint(SNOW_WHITE));
                }
                x += 28.0;
                k += 1;
            }
        }
    }

    // Junimo parade along the path
    let n = if celebrate { 7 } else { 4 };
    let span = w + 60.0;
    for i in 0..n {
        let x = s.left() - 30.0 + (time * 30.0 + i as f32 * span / n as f32).rem_euclid(span);
        let amp = if celebrate { 16.0 } else { 5.0 };
        let hop = ((time * 7.0 + i as f32 * 1.3).sin().abs() * amp).floor();
        let blink = ((time * 9.0) as i32 + i * 13) % 41 == 0;
        junimo(&mut sh, x, path_top - 3.0 - hop, 3.0, JUNIMO_COLORS[i as usize % JUNIMO_COLORS.len()], blink);
    }

    // Seasonal particles
    let hgt = s.height() + 20.0;
    for i in 0..46u32 {
        let h = hash32(i.wrapping_mul(0x9e37).wrapping_add(101));
        let bx = s.left() + unit(h) * w;
        match season {
            Season::Winter => {
                let sp = 16.0 + (h % 22) as f32;
                let y = s.top() - 10.0 + (unit(h >> 8) * hgt + time * sp).rem_euclid(hgt);
                let x = bx + (time * 0.8 + i as f32).sin() * 12.0;
                let sz = if h & 1 == 0 { 3.0 } else { 2.0 };
                sh.xywh(x.floor(), y.floor(), sz, sz, Color32::from_rgba_unmultiplied(255, 255, 255, 220));
            }
            Season::Spring | Season::Fall => {
                let sp = 14.0 + (h % 16) as f32;
                let y = s.top() - 10.0 + (unit(h >> 8) * hgt + time * sp).rem_euclid(hgt);
                let x = (bx + time * 12.0 + (time * 1.3 + i as f32).sin() * 18.0 - s.left()).rem_euclid(w) + s.left();
                let c = if season == Season::Spring {
                    if h & 2 == 0 { BLOSSOM_PINK } else { Color32::from_rgb(255, 214, 228) }
                } else {
                    [AUTUMN_ORANGE, AUTUMN_RED, GOLD_COIN][(h % 3) as usize]
                };
                let flip = ((time * 3.0 + i as f32).sin() > 0.0) as i32 as f32;
                sh.xywh(x.floor(), y.floor(), 3.0 + flip, 3.0 - flip, c);
                sh.xywh(x.floor() + 1.0, y.floor() + 1.0, 1.0, 1.0, mix(c, WOOD_OUTLINE, 0.35));
            }
            Season::Summer => {
                if night > 0.4 {
                    let x = bx + (time * 0.5 + i as f32).sin() * 30.0;
                    let y = gy - 40.0 + unit(h >> 8) * (ground_h + 20.0) + (time * 0.7 + i as f32 * 2.0).cos() * 14.0;
                    let a = (((time * 2.0 + i as f32).sin() * 0.5 + 0.5) * 255.0 * night) as u8;
                    sh.xywh(x.floor() - 1.0, y.floor() - 1.0, 5.0, 5.0, Color32::from_rgba_unmultiplied(255, 236, 120, a / 4));
                    sh.xywh(x.floor(), y.floor(), 3.0, 3.0, Color32::from_rgba_unmultiplied(255, 246, 160, a));
                } else {
                    let sp = 8.0 + (h % 10) as f32;
                    let y = s.bottom() + 10.0 - (unit(h >> 8) * hgt + time * sp).rem_euclid(hgt);
                    let x = bx + (time * 0.9 + i as f32).sin() * 16.0;
                    sh.xywh(x.floor(), y.floor(), 2.0, 2.0, Color32::from_rgba_unmultiplied(255, 255, 240, 200));
                    sh.xywh(x.floor() + 0.5, y.floor() + 2.0, 1.0, 2.0, Color32::from_rgba_unmultiplied(220, 220, 200, 160));
                }
            }
        }
    }

    // Fireworks over the finished farm
    if celebrate {
        for b in 0..3u32 {
            let period = 2.4;
            let tt = time + b as f32 * 0.8;
            let cycle = (tt / period).floor() as u32;
            let lt = (tt / period).fract();
            let h = hash32(cycle.wrapping_mul(131).wrapping_add(b * 7 + 5));
            let cx = s.left() + w * (0.12 + unit(h) * 0.76);
            let cy = s.top() + (gy - s.top()) * (0.12 + unit(h >> 10) * 0.3);
            let col = JUNIMO_COLORS[(h >> 20) as usize % JUNIMO_COLORS.len()];
            if lt < 0.25 {
                let ry = gy - (gy - cy) * (lt / 0.25);
                sh.xywh(cx.floor() - 1.0, ry.floor(), 3.0, 5.0, GOLD_HI);
                sh.xywh(cx.floor(), ry.floor() + 6.0, 1.0, 6.0, Color32::from_rgba_unmultiplied(255, 220, 140, 120));
            } else {
                let e = (lt - 0.25) / 0.75;
                let r = ease_out_cubic(e) * 70.0;
                let a = 1.0 - e;
                for k in 0..16 {
                    let ang = k as f32 * TAU / 16.0;
                    let x = cx + ang.cos() * r;
                    let y = cy + ang.sin() * r + e * e * 22.0;
                    sh.xywh(x.floor() - 1.5, y.floor() - 1.5, 3.0, 3.0, mix(col, Color32::WHITE, 0.2).gamma_multiply(a));
                    let x2 = cx + ang.cos() * r * 0.6;
                    let y2 = cy + ang.sin() * r * 0.6 + e * e * 16.0;
                    sh.xywh(x2.floor(), y2.floor(), 2.0, 2.0, Color32::WHITE.gamma_multiply(a * 0.8));
                }
            }
        }
    }

    sh.paint(p);

    // Crops (sprites painted on top of the plot)
    if plot_visible && season != Season::Winter {
        let mut x = plot.left() + 8.0;
        let mut k = 0;
        while x < plot.right() - 22.0 {
            let icon = match season {
                Season::Spring => {
                    if k % 3 == 1 {
                        PixelIcon::Blossom
                    } else {
                        PixelIcon::Parsnip
                    }
                }
                Season::Summer => {
                    if k % 2 == 0 {
                        PixelIcon::Blossom
                    } else {
                        PixelIcon::Parsnip
                    }
                }
                _ => PixelIcon::Pumpkin,
            };
            let sway = ((time * 1.8 + k as f32).sin() * 1.0).round();
            paint_pixel_icon_at(p, icon, Pos2::new(x + sway, plot.top() - 10.0), 2.0);
            x += 26.0;
            k += 1;
        }
    }
}

#[cfg(test)]
mod editor_consent_tests {
    use super::*;

    #[test]
    fn editor_is_opt_in_only_on_first_setup_and_back_discards_it() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.config = AppConfig::default();
        app.open_onboarding();
        app.ob_go(OB_LAST);
        assert!(!app.config.god_mode_enabled);
        assert!(app.onboarding_god_mode.is_none());
        app.config.enable_companion_mod = true;

        let paint = |app: &mut JunimoApp, click: bool| {
            let mut input = egui::RawInput::default();
            if click {
                let pos = Pos2::new(25.0, 20.0);
                input.events.push(egui::Event::PointerMoved(pos));
                for pressed in [true, false] {
                    input.events.push(egui::Event::PointerButton {
                        pos, button: egui::PointerButton::Primary, pressed,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
            }
            ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.ob_editor_choice(ui));
            })
        };
        let _ = paint(&mut app, false);
        let _ = paint(&mut app, true);
        assert_eq!(app.onboarding_god_mode, Some(true));
        assert!(!app.config.god_mode_enabled);
        app.ob_go(OB_LAST - 1);
        assert!(app.onboarding_god_mode.is_none());
        app.ob_commit_editor_choice();
        assert!(!app.config.god_mode_enabled);

        app.ob_go(OB_LAST);
        let _ = paint(&mut app, true);
        app.ob_commit_editor_choice();
        assert!(app.config.god_mode_enabled);
        assert!(app.config.enable_companion_mod);

        app.config.onboarding_dismissed = true;
        app.open_onboarding();
        app.ob_go(OB_LAST);
        app.onboarding_god_mode = Some(false); // stale choice must not override restored preferences
        app.ob_commit_editor_choice();
        assert!(app.config.god_mode_enabled);
    }

    #[test]
    fn editor_navigation_and_stale_picker_follow_the_setting() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        for enabled in [true, false] {
            app.view = ActiveView::Editor;
            app.show_save_picker_modal = true;
            app.config.god_mode_enabled = enabled;
            app.config.enable_companion_mod = false;
            app.enforce_editor_access();
            assert_eq!(app.view, if enabled { ActiveView::Editor } else { ActiveView::Home });
            assert_eq!(app.show_save_picker_modal, enabled);
            assert!(!app.config.enable_companion_mod);
            let menus = visible_navigation(enabled).collect::<Vec<_>>();
            assert_eq!(menus.iter().filter(|s| s.view == ActiveView::Editor).count(), usize::from(enabled));
            assert_eq!(menus.iter().filter(|s| s.key == Key::Num7).count(), usize::from(enabled));
            assert!(menus.iter().any(|s| s.view == ActiveView::Guide && s.key == Key::Num9));
            assert_eq!(app.build_bridge_snapshot().god_mode_enabled, enabled);
        }
        app.view = ActiveView::Guide;
        app.enforce_editor_access();
        assert_eq!(app.view, ActiveView::Guide);
    }
}

#[cfg(test)]
mod enhancement_pages {
    use super::*;

    fn visible(scene: &egui::FullOutput, label: &str) -> Option<Pos2> {
        scene.shapes.iter().find_map(|s| match &s.shape {
            Shape::Text(t) if t.galley.text() == label => {
                let r = t.visual_bounding_rect().intersect(s.clip_rect);
                r.is_positive().then(|| r.center())
            }
            _ => None,
        })
    }

    #[test]
    fn separate_optional_pages_preserve_anchor_consent_and_masked_key() {
        for size in [Vec2::new(460., 610.), Vec2::new(1050., 780.)] {
            let ctx = egui::Context::default();
            let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
            app.open_onboarding();
            app.nxm_registered = false;
            app.config.nexus_api_key = "MASK_ME_TEST_ONLY".into();
            let frame = |app: &mut JunimoApp, click: Option<Pos2>| {
                app.onboarding_step_at = Instant::now() - Duration::from_secs(12);
                let mut input = egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                    ..Default::default()
                };
                if let Some(pos) = click {
                    input.events.push(egui::Event::PointerMoved(pos));
                    for pressed in [true, false] {
                        input.events.push(egui::Event::PointerButton {
                            pos, button: egui::PointerButton::Primary, pressed,
                            modifiers: egui::Modifiers::NONE,
                        });
                    }
                }
                ctx.run(input, |ctx| app.render_onboarding_overlay(ctx))
            };
            app.ob_go(WEB);
            let _ = frame(&mut app, None);
            for page in WEB..=CHECKUP {
                assert_eq!(app.onboarding_step, page);
                let scene = frame(&mut app, None);
                for i in WEB..=CHECKUP {
                    let title = app.ob_texts(i).0;
                    assert_eq!(visible(&scene, &title).is_some(), i == page, "{title} on {page}");
                }
                assert!(!scene.shapes.iter().any(|s| matches!(&s.shape,
                    Shape::Text(t) if t.galley.text().contains("MASK_ME_TEST_ONLY"))));
                let next = visible(&scene, &t("下一步 →", "Next →"))
                    .unwrap_or_else(|| panic!("Next missing on {page} at {size:?}: {:?}", scene.shapes.iter().filter_map(|s| match &s.shape {
                        Shape::Text(t) => Some((t.galley.text(),t.pos)), _ => None
                    }).collect::<Vec<_>>()));
                let _ = frame(&mut app, Some(next));
            }
            assert_eq!(app.onboarding_step, OB_LAST);
            assert!(app.env_check_rx.is_none() && app.batch_update_queue.is_empty());
            assert!(!app.nxm_registered);
            app.ob_go(CHECKUP);
            app.env_report = Some(EnvCheckReport {
                cpu_cores: 4,
                total_ram_gb: Some(8.),
                storage: None,
                bottlenecks: vec![crate::env_check::EnvBottleneck {
                    severity: IssueSeverity::Warning,
                    title: "fixture".into(), detail: "details".into(), suggestion: "test".into(),
                }],
            });
            let before = frame(&mut app, None);
            let details = visible(&before, &t("看看是什么", "Show details")).unwrap();
            let _ = frame(&mut app, Some(details));
            let after = frame(&mut app, None);
            assert!(app.onboarding_more);
            let title = app.ob_texts(CHECKUP).0;
            assert_eq!(visible(&before, &title).unwrap().y, visible(&after, &title).unwrap().y);
            assert!(visible(&after, "fixture").is_some());
            app.open_onboarding();
            assert_eq!((app.onboarding_step, app.onboarding_furthest), (0, 0));
            assert!(!app.onboarding_more);
        }
    }
}
