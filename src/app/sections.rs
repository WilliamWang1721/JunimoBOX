//! Merged sections: 「农场看板」 (live dashboard + save checkup) and 「工具棚」 (timelapse,
//! keybinds and troubleshooting tools), switched with pixel folder tabs above the page.

use super::*;
use crate::pixel_icons::{paint_pixel_icon_at, PixelIcon};
use crate::theme::{
    mix, notched_fill, pixel_box, slot_frame, PixelShapes, GOLD_COIN, GOLD_HI, PARCHMENT_CARD,
    WOOD_LIGHT, WOOD_MID, WOOD_OUTLINE,
};
use egui::{Align2, FontFamily, FontId, Pos2, Rect, Sense};

impl JunimoApp {
    /// 「农场看板」: live companion dashboard + offline save checkup in one place.
    pub(super) fn render_farm_board(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // Normalize legacy ShoppingList view into unified 「今日助手」 tab (sub-tab 2).
        if self.view == ActiveView::ShoppingList {
            self.advisor.right_now_sub_tab = 2;
            self.view = ActiveView::RightNow;
        }
        const ALL_TABS: [(&str, PixelIcon, &str, &str, ActiveView); 4] = [
            ("dashboard", PixelIcon::Calendar, "实时看板", "今日运势、农活、晶球与实时状态", ActiveView::Dashboard),
            ("right_now", PixelIcon::Parsnip, "今日助手", "此刻可钓、作物倒计时与献祭购物清单", ActiveView::RightNow),
            ("checkup", PixelIcon::Heart, "存档体检", "完美度、1.6 精通、爷爷评价与产值精算", ActiveView::Checkup),
            ("predictor", PixelIcon::Sparkle, "运势与预测", "每日运势与矿层预报、晶球、货车与事件", ActiveView::Predictor),
        ];
        let mut visible: Vec<(&str, PixelIcon, &str, &str, ActiveView)> = ALL_TABS
            .iter()
            .copied()
            .filter(|(id, _, _, _, view)| {
                *id == "dashboard"
                    || *view == self.view
                    || !self.config.hidden_farm_board_tabs.iter().any(|h| h == id)
            })
            .collect();
        if visible.is_empty() {
            visible.push(ALL_TABS[0]);
        }
        let active = visible
            .iter()
            .position(|(.., v)| *v == self.view)
            .unwrap_or(0);
        let tab_specs: Vec<(PixelIcon, &str, &str)> = visible
            .iter()
            .map(|(_, icon, label, hint, _)| (*icon, *label, *hint))
            .collect();
        ui.horizontal(|ui| {
            let available = ui.available_width();
            let spacing = ui.spacing().item_spacing.x;
            let customize_label = i18n::localize_str("定制标签");
            let customize_width = customize_chip_width(ui.painter(), customize_label.as_ref());
            // Use the compact gear on especially narrow layouts, before the
            // customization chip can consume the space needed for the tabs.
            let icon_only = available < customize_width + spacing + 46.0 * tab_specs.len() as f32;
            let gear_w = if icon_only { 26.0 } else { customize_width };
            let tabs_w = (available - gear_w - spacing).max(0.0);
            ui.allocate_ui_with_layout(
                Vec2::new(tabs_w, 46.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    if let Some(i) = folder_tabs(ui, &tab_specs, active) {
                        let v = visible[i].4;
                        if v != self.view {
                            self.view = v;
                            self.view_switched_at = Instant::now();
                        }
                    }
                },
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let popup_id = ui.make_persistent_id("farm_board_tab_customize_popup");
                let btn = if icon_only {
                    pixel_icon_chip_button(ui, PixelIcon::Gear, PixelBtnStyle::Parchment)
                } else {
                    pixel_button_sized(ui, "定制标签", PixelBtnStyle::Parchment, Vec2::new(gear_w, 28.0))
                }
                .on_hover_ui(|ui| {
                    ui.strong(customize_label.as_ref());
                    ui.label(i18n::localize_str("隐藏不需要的子标签页以减少视觉干扰").as_ref());
                });
                if btn.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(popup_id));
                }
                egui::popup_below_widget(
                    ui,
                    popup_id,
                    &btn,
                    egui::PopupCloseBehavior::CloseOnClickOutside,
                    |ui| {
                        ui.set_min_width(185.0);
                        pixel_bold_label(ui, "显示农场看板子标签", 13.0, INK_PRIMARY);
                        ui.add_space(4.0);
                        let mut changed = false;
                        for (id, _, label, _, view) in ALL_TABS.iter().skip(1) {
                            let mut shown = !self.config.hidden_farm_board_tabs.iter().any(|h| h == id);
                            if pixel_checkbox(ui, &mut shown, label).changed() {
                                if shown {
                                    self.config.hidden_farm_board_tabs.retain(|h| h != id);
                                } else {
                                    if !self.config.hidden_farm_board_tabs.iter().any(|h| h == id) {
                                        self.config.hidden_farm_board_tabs.push((*id).to_string());
                                    }
                                    if self.view == *view {
                                        self.view = ActiveView::Dashboard;
                                        self.view_switched_at = Instant::now();
                                    }
                                }
                                changed = true;
                            }
                        }
                        if !self.config.hidden_farm_board_tabs.is_empty() {
                            ui.add_space(4.0);
                            if pixel_chip_button(ui, "恢复全部标签", PixelBtnStyle::Gold).clicked() {
                                self.config.hidden_farm_board_tabs.clear();
                                changed = true;
                            }
                        }
                        if changed {
                            self.config.save();
                        }
                    },
                );
            });
        });
        match self.view {
            ActiveView::RightNow | ActiveView::ShoppingList => self.render_today_assistant_view(ui),
            ActiveView::Checkup => self.render_checkup_view(ui),
            ActiveView::Predictor => self.render_predictor_view(ui),
            _ => self.render_dashboard_view(ui, ctx),
        }
    }

    fn current_companion_raw(&self) -> (bool, Option<&crate::companion::RawGameState>) {
        let is_live = self.companion.is_live_save_loaded();
        if is_live {
            (true, self.companion.live_state.as_ref())
        } else {
            let pick = self
                .selected_dashboard_save
                .as_ref()
                .and_then(|sel| self.cached_dashboards.iter().find(|(r, _)| &r.save_folder == sel))
                .or_else(|| self.cached_dashboards.first())
                .map(|(rec, _)| &rec.state);
            (false, pick)
        }
    }

    fn render_today_assistant_view(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (idx, lbl) in [
                (0usize, "此刻可钓"),
                (1usize, "作物倒计时"),
                (2usize, "献祭与购物清单"),
            ] {
                let st = if self.advisor.right_now_sub_tab == idx {
                    PixelBtnStyle::Green
                } else {
                    PixelBtnStyle::Parchment
                };
                if pixel_button(ui, lbl, st).clicked() {
                    self.advisor.right_now_sub_tab = idx;
                }
            }
        });
        ui.add_space(6.0);
        if self.advisor.right_now_sub_tab == 2 {
            self.render_shopping_list_view(ui);
        } else {
            self.render_right_now_view(ui);
        }
    }

    fn render_right_now_view(&mut self, ui: &mut egui::Ui) {
        let (is_live, raw_opt) = self.current_companion_raw();
        let live_season = raw_opt.filter(|_| is_live).map(|r| r.season.clone());
        let live_day = raw_opt.filter(|_| is_live).map(|r| r.day_of_month.max(1) as u32);
        let live_time = raw_opt.filter(|_| is_live).map(|r| r.time_of_day.max(600) as u32);
        let live_weather = raw_opt.filter(|_| is_live).map(|r| r.weather_today.clone());
        let caught_fish_ids: Vec<String> = raw_opt
            .map(|r| r.fish_caught_ids.clone())
            .unwrap_or_default();
        let missing_bundles: Vec<String> = raw_opt
            .map(|r| {
                r.bundles
                    .iter()
                    .filter(|b| !b.is_complete)
                    .flat_map(|b| b.items.iter())
                    .filter(|it| !it.submitted)
                    .map(|it| it.display_name.clone())
                    .collect()
            })
            .unwrap_or_default();
        advisor_panel::render_right_now_panel(
            ui,
            &mut self.advisor,
            live_season.as_deref(),
            live_day,
            live_time,
            live_weather.as_deref(),
            &caught_fish_ids,
            &missing_bundles,
        );
    }

    fn render_shopping_list_view(&mut self, ui: &mut egui::Ui) {
        let (_, raw_opt) = self.current_companion_raw();
        let current_season = raw_opt
            .and_then(|r| crate::right_now::GameSeason::from_str_loose(&r.season))
            .unwrap_or(self.advisor.season);
        let caught_fish_ids: Vec<String> = raw_opt
            .map(|r| r.fish_caught_ids.clone())
            .unwrap_or_default();
        let cfg_dir = AppConfig::data_root_dir();
        let prev_checked = self.advisor.shopping.checked_keys.clone();
        advisor_panel::render_shopping_list_panel(
            ui,
            &mut self.advisor,
            self.checkup_report.as_ref(),
            current_season,
            &caught_fish_ids,
            &cfg_dir,
        );
        if self.advisor.shopping.checked_keys != prev_checked {
            if let Some(handle) = &self.p2p_handle {
                let now = crate::coop_hub::now_ms();
                for added in self.advisor.shopping.checked_keys.difference(&prev_checked) {
                    let msg = crate::coop_hub::CoopHubMessage::ShoppingCheckSync {
                        item_key: added.clone(),
                        checked: true,
                        by: self.coop_display_name.clone(),
                        updated_at_ms: now,
                    };
                    if let Ok(bytes) = msg.encode() {
                        handle.broadcast_hub_payload(bytes);
                    }
                }
                for removed in prev_checked.difference(&self.advisor.shopping.checked_keys) {
                    let msg = crate::coop_hub::CoopHubMessage::ShoppingCheckSync {
                        item_key: removed.clone(),
                        checked: false,
                        by: self.coop_display_name.clone(),
                        updated_at_ms: now,
                    };
                    if let Ok(bytes) = msg.encode() {
                        handle.broadcast_hub_payload(bytes);
                    }
                }
            }
        }
    }

    fn render_predictor_view(&mut self, ui: &mut egui::Ui) {
        let (_, raw_opt) = self.current_companion_raw();
        let live_seed = raw_opt
            .and_then(|r| (r.game_seed > 0).then_some(r.game_seed as i64))
            .or_else(|| self.predictor_report.as_ref().map(|p| p.game_seed as i64));
        let live_days_played = raw_opt
            .and_then(|r| (r.days_played > 0).then_some(r.days_played))
            .or_else(|| {
                self.predictor_report
                    .as_ref()
                    .map(|p| p.current_days_played.max(0) as u32)
            });
        let live_geodes = raw_opt.map(|r| r.geodes.total_cracked.max(0) as u32);
        predictor_panel::render_predictor_panel(
            ui,
            &mut self.predictor_panel,
            live_seed,
            live_days_played,
            live_geodes,
        );
    }

    /// 「工具棚」: the small standalone tools gathered under one roof.
    pub(super) fn render_tool_shed(&mut self, ui: &mut egui::Ui) {
        let tabs = [
            (PixelIcon::Camera, "延迟摄影", "农场布局与延迟摄影"),
            (PixelIcon::Sparkle, "Live Photo", "游戏实况照片截取与多端导出"),
            (PixelIcon::Keyboard, "快捷键", "按键占用与冲突"),
            (PixelIcon::Alert, "排障工具", "日志、故障方案库"),
        ];
        let active = match self.view {
            ActiveView::LivePhoto => 1,
            ActiveView::Keybinds => 2,
            ActiveView::Tools => 3,
            _ => 0,
        };
        if let Some(i) = folder_tabs(ui, &tabs, active) {
            let v = [
                ActiveView::Studio,
                ActiveView::LivePhoto,
                ActiveView::Keybinds,
                ActiveView::Tools,
            ][i];
            if v != self.view {
                self.view = v;
                self.view_switched_at = Instant::now();
            }
        }
        match self.view {
            ActiveView::LivePhoto => self.render_live_photo_view(ui),
            ActiveView::Keybinds => self.render_keybinds_heatmap_view(ui),
            ActiveView::Tools => self.render_troubleshoot_tools(ui),
            _ => self.render_timelapse_studio_view(ui),
        }
    }

    fn render_troubleshoot_tools(&mut self, ui: &mut egui::Ui) {
        page_header_banner(
            ui,
            PixelIcon::Alert,
            "排障工具",
            "SMAPI 日志短链 · 网页日志解析 · 常见故障方案库 · 开发者日志包",
            |_| {},
        );
        let uploading = self.shortlink_rx.is_some();
        let tools: [(PixelIcon, &str, &str, Color32); 4] = [
            (
                PixelIcon::Scroll,
                if uploading { "正在上传日志" } else { "生成日志短链" },
                "把本次 SMAPI 日志上传到 smapi.io，得到一个可以发给别人的链接",
                JUNIMO_GREEN,
            ),
            (
                PixelIcon::Search,
                "解析网页日志",
                "粘贴别人发来的 smapi.io/log 链接，在这里看健康评分和修复建议",
                Color32::from_rgb(64, 142, 204),
            ),
            (
                PixelIcon::Book,
                "常见故障方案库",
                "闪退、白屏、加载失败等常见问题，一步步对照排查",
                HONEY_GOLD,
            ),
            (
                PixelIcon::SaveBox,
                "导出开发者日志包",
                "把 JunimoBox 与 SMAPI 日志打包成一个文件，方便反馈问题",
                WOOD_DARK,
            ),
        ];
        let gap = 8.0;
        let w = ui.available_width();
        let cw = ((w - gap) / 2.0).floor();
        let ch = 112.0;
        let mut clicked: Option<usize> = None;
        for row in 0..2 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for col in 0..2 {
                    let i = row * 2 + col;
                    let (icon, title, desc, accent) = tools[i];
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(if col == 0 { cw } else { w - cw - gap }, ch), Sense::click());
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    let hovered = resp.hovered();
                    let body = if hovered { r.translate(Vec2::new(0.0, -2.0)) } else { r };
                    let mut sh = PixelShapes::new();
                    notched_fill(&mut sh, r.translate(Vec2::new(0.0, 3.0)), DROP_SHADOW_C, 3.0);
                    slot_frame(&mut sh, body, PARCHMENT_CARD, if hovered { GOLD_COIN } else { WOOD_OUTLINE }, 2.0);
                    sh.xywh(body.left() + 3.0, body.top() + 3.0, 5.0, body.height() - 6.0, accent);
                    sh.paint(ui.painter());
                    let p = ui.painter();
                    if i == 0 && uploading {
                        crate::loading_anim::paint_hopping_junimo(ui, p, Pos2::new(body.left() + 36.0, body.top() + 50.0), 3.2);
                    } else {
                        paint_pixel_icon_at(p, icon, Pos2::new(body.left() + 20.0, body.top() + 18.0), 3.2);
                    }
                    let tx = body.left() + 66.0;
                    let title_loc = i18n::localize_str(title);
                    let desc_loc = i18n::localize_str(desc);
                    let f = FontId::new(17.0, FontFamily::Proportional);
                    p.text(Pos2::new(tx, body.top() + 30.0), Align2::LEFT_CENTER, title_loc.as_ref(), f.clone(), INK_PRIMARY);
                    p.text(Pos2::new(tx + 0.9, body.top() + 30.0), Align2::LEFT_CENTER, title_loc.as_ref(), f, INK_PRIMARY);
                    let g = p.layout(
                        desc_loc.into_owned(),
                        FontId::new(12.5, FontFamily::Proportional),
                        INK_MUTED,
                        body.right() - tx - 34.0,
                    );
                    p.galley(Pos2::new(tx, body.top() + 48.0), g, INK_MUTED);
                    if hovered {
                        p.text(
                            Pos2::new(body.right() - 16.0, body.center().y),
                            Align2::CENTER_CENTER,
                            "→",
                            FontId::new(18.0, FontFamily::Proportional),
                            accent,
                        );
                    }
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                }
            });
            ui.add_space(gap);
        }
        // 5th full-width card: Reset Terrain Features & SMAPI bushreset misplaced resource cleaner
        {
            let (r, resp) = ui.allocate_exact_size(Vec2::new(w, 96.0), Sense::click());
            let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
            let hovered = resp.hovered();
            let body = if hovered { r.translate(Vec2::new(0.0, -2.0)) } else { r };
            let accent = JUNIMO_GREEN;
            let mut sh = PixelShapes::new();
            notched_fill(&mut sh, r.translate(Vec2::new(0.0, 3.0)), DROP_SHADOW_C, 3.0);
            slot_frame(&mut sh, body, PARCHMENT_CARD, if hovered { GOLD_COIN } else { WOOD_OUTLINE }, 2.0);
            sh.xywh(body.left() + 3.0, body.top() + 3.0, 5.0, body.height() - 6.0, accent);
            sh.paint(ui.painter());
            let p = ui.painter();
            paint_pixel_icon_at(p, PixelIcon::Parsnip, Pos2::new(body.left() + 20.0, body.top() + 18.0), 3.2);
            let tx = body.left() + 66.0;
            let title_loc = i18n::localize_str("错位地形与残留资源清理（Reset Terrain / bushreset）");
            let desc_loc = i18n::localize_str("移除地图或大型扩展模组后，一键扫描并清理飘在地图外/错位的灌木、树木、树桩与残留物体，支持预览与 SMAPI debug bushreset");
            let f = FontId::new(16.5, FontFamily::Proportional);
            p.text(Pos2::new(tx, body.top() + 28.0), Align2::LEFT_CENTER, title_loc.as_ref(), f.clone(), INK_PRIMARY);
            p.text(Pos2::new(tx + 0.9, body.top() + 28.0), Align2::LEFT_CENTER, title_loc.as_ref(), f, INK_PRIMARY);
            let g = p.layout(desc_loc.into_owned(), FontId::new(12.5, FontFamily::Proportional), INK_MUTED, body.right() - tx - 38.0);
            p.galley(Pos2::new(tx, body.top() + 46.0), g, INK_MUTED);
            if hovered {
                p.text(Pos2::new(body.right() - 16.0, body.center().y), Align2::CENTER_CENTER, "→", FontId::new(18.0, FontFamily::Proportional), accent);
            }
            if resp.clicked() {
                clicked = Some(4);
            }
        }
        match clicked {
            Some(0) if self.shortlink_rx.is_none() => {
                let fallback_txt: String = self
                    .console_logs
                    .iter()
                    .map(|l| l.raw.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                self.shortlink_rx = Some(spawn_generate_smapi_shortlink(fallback_txt));
            }
            Some(1) => self.show_web_log_modal = true,
            Some(2) => self.show_bug_solutions_modal = true,
            Some(3) => self.export_dev_logs_now(),
            Some(4) => self.show_terrain_reset_modal = true,
            _ => {}
        }
    }
}

const DROP_SHADOW_C: Color32 = Color32::from_rgba_premultiplied(40, 18, 6, 70);

const TAB_SPACING: f32 = 6.0;
const TAB_TEXT_LEFT: f32 = 40.0;
const TAB_TEXT_RIGHT: f32 = 6.0;

fn customize_chip_width(painter: &egui::Painter, localized_label: &str) -> f32 {
    let font = FontId::new(13.5, FontFamily::Proportional);
    (painter.layout_no_wrap(localized_label.to_owned(), font, Color32::WHITE).size().x + 18.0).ceil()
}

fn folder_tab_width(available: f32, n_tabs: usize) -> f32 {
    if n_tabs == 0 {
        return 0.0;
    }
    let all_gaps = (n_tabs - 1) as f32 * TAB_SPACING;
    ((available - all_gaps) / n_tabs as f32).clamp(0.0, 230.0).floor()
}

fn folder_title_galley(
    painter: &egui::Painter,
    title: &str,
    max_width: f32,
    color: Color32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(
        title.to_owned(),
        FontId::new(15.0, FontFamily::Proportional),
        color,
    );
    job.wrap.max_width = max_width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    painter.layout_job(job)
}

/// Pixel folder tabs sitting on top of the page; returns the clicked index.
pub(super) fn folder_tabs(ui: &mut egui::Ui, tabs: &[(PixelIcon, &str, &str)], active: usize) -> Option<usize> {
    let mut clicked = None;
    let h = 44.0;
    let w = ui.available_width();
    let tab_w = folder_tab_width(w, tabs.len());
    if tab_w <= 0.0 {
        return None;
    }
    let (strip, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    // Shelf line the tabs stand on
    let mut sh = PixelShapes::new();
    sh.xywh(strip.left(), strip.bottom() - 3.0, w, 3.0, WOOD_OUTLINE);
    sh.paint(ui.painter());
    for (i, (icon, label, hint)) in tabs.iter().enumerate() {
        let x = strip.left() + i as f32 * (tab_w + TAB_SPACING);
        let is_active = i == active;
        let r = Rect::from_min_size(Pos2::new(x, strip.top() + if is_active { 0.0 } else { 5.0 }), Vec2::new(tab_w, h - if is_active { 0.0 } else { 5.0 }));
        let label = i18n::localize_str(label);
        let resp = ui.interact(r, ui.id().with(("folder_tab", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_ui(|ui| {
                ui.strong(label.as_ref());
                ui.label(i18n::localize_str(hint).as_ref());
            });
        let hovered = resp.hovered();
        let fill = if is_active {
            PARCHMENT_BG
        } else if hovered {
            WOOD_LIGHT
        } else {
            WOOD_MID
        };
        let mut sh = PixelShapes::new();
        // Tab body with only the top corners notched; the active tab merges into the shelf.
        pixel_box(&mut sh, r, fill, WOOD_OUTLINE, 2.0, 3.0);
        let inner = r.shrink(2.0);
        sh.rect(
            Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.top() + 2.0)),
            mix(fill, Color32::WHITE, 0.35),
        );
        if is_active {
            sh.xywh(r.left() + 2.0, r.bottom() - 4.0, r.width() - 4.0, 4.0, fill);
            sh.xywh(r.left() + 6.0, r.top() + 2.0, r.width() - 12.0, 3.0, GOLD_HI);
        } else {
            sh.rect(
                Rect::from_min_max(Pos2::new(inner.left(), inner.bottom() - 2.0), inner.max),
                mix(fill, WOOD_OUTLINE, 0.25),
            );
        }
        sh.paint(ui.painter());
        let clipped = ui.painter().with_clip_rect(r.shrink(2.0));
        paint_pixel_icon_at(&clipped, *icon, Pos2::new(r.left() + 12.0, r.center().y - 10.0), 2.0);
        let text_width = r.width() - TAB_TEXT_LEFT - TAB_TEXT_RIGHT;
        if text_width >= 8.0 {
            let fg = if is_active || hovered { INK_PRIMARY } else { PARCHMENT_HI };
            // Keep a pixel for the optional shadow/bold pass.
            let galley = folder_title_galley(&clipped, label.as_ref(), text_width - 1.0, fg);
            let pos = Pos2::new(r.left() + TAB_TEXT_LEFT, r.center().y - galley.size().y * 0.5);
            if !is_active && !hovered {
                clipped.galley_with_override_text_color(pos + Vec2::splat(1.0), galley.clone(), WOOD_OUTLINE);
            }
            clipped.galley(pos, galley.clone(), fg);
            if is_active {
                clipped.galley(pos + Vec2::new(0.9, 0.0), galley, fg);
            }
        }
        if resp.clicked() && !is_active {
            clicked = Some(i);
        }
    }
    ui.add_space(6.0);
    clicked
}

pub(super) fn folder_tabs_pub(ui: &mut egui::Ui, tabs: &[(PixelIcon, &str, &str)], active: usize) -> Option<usize> {
    folder_tabs(ui, tabs, active)
}

#[cfg(test)]
mod folder_tab_tests {
    use super::*;

    #[test]
    fn farm_board_tabs_elide_at_minimum_width_and_fit_at_normal_width() {
        let ctx = egui::Context::default();
        crate::theme::apply_stardew_theme(&ctx);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            let painter = ctx.layer_painter(egui::LayerId::background());
            let customize = customize_chip_width(&painter, "Customize Tabs");
            assert!(customize > 104.0, "reserve enough room for the English chip");
            let available = |window: f32| window - 184.0 - 2.0 * 16.0 - customize - 8.0;
            let title_width = |window| folder_tab_width(available(window), 4) - TAB_TEXT_LEFT - TAB_TEXT_RIGHT - 1.0;
            for label in ["Today's Assistant", "Luck & Predictor"] {
                let narrow = folder_title_galley(&painter, label, title_width(860.0), INK_PRIMARY);
                assert!(narrow.elided, "should elide {label} at the minimum width");
                assert!(narrow.size().x <= title_width(860.0) + 1.0);
                let regular = folder_title_galley(&painter, label, title_width(1120.0), INK_PRIMARY);
                assert!(!regular.elided, "should fit {label} at the normal width");
            }
        });
    }
}
