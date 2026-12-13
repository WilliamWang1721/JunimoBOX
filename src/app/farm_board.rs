//! 「农场看板 · 实时看板」: live (or cached) save data laid out as KPI tiles, two grouped
//! cards (today's chores, the farmer) and tabbed detail lists. The sync status lives in the
//! page header instead of a separate bar.

use super::home::{cell_bg, group_card, mini_bar, split_cols, text, tile_bg, weather_icon, GAP};
use super::*;
use crate::companion::{orphan_mod_item, BundleRoomSummary, DerivedDashboard, OrphanModItem, RawNpcInfo};
use crate::gift_guide::{can_gift_today, GiftDataSource, OwnedItemIndex, ResolvedGift, ResolvedNpcGifts};
use crate::pixel_icons::{paint_pixel_icon_at, PixelIcon};
use crate::theme::{mix, PixelShapes, GOLD_COIN, GOLD_LO, PARCHMENT_CARD, WOOD_MID};
use egui::{Align2, Id, Pos2, Rect, Sense};

fn farm_alert_menu(
    ui: &mut egui::Ui,
    enabled: bool,
    contents: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let label = i18n::localize_str(if enabled { "提醒: 开" } else { "提醒: 关" });
    let style = if enabled { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment };
    let button = pixel_chip_button(ui, &format!("{label} ▾"), style);
    button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label.as_ref()));
    if button.has_focus() {
        ui.painter().rect_stroke(
            button.rect.expand(1.0), 0.0, egui::Stroke::new(1.5_f32, INK_PRIMARY), egui::StrokeKind::Outside,
        );
    }
    let width = (ui.ctx().screen_rect().width() - 48.0).clamp(100.0, 300.0);
    let panel = |ui: &mut egui::Ui| {
        ui.set_width(width);
        egui::ScrollArea::vertical()
            .max_height((ui.ctx().screen_rect().height() - 200.0).max(80.0))
            .show(ui, contents);
    };
    if ui.layout().is_vertical() {
        // The narrow header already hosts this action inside its overflow menu.
        // Expand in place so clicking a switch won't dismiss the parent menu.
        let id = button.id.with("alert_panel");
        let mut open = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
        if button.clicked() {
            open = !open;
            ui.data_mut(|d| d.insert_temp(id, open));
        }
        if open {
            panel(ui);
        }
    } else {
        let mut menu = egui::menu::BarState::load(ui.ctx(), ui.id());
        menu.bar_menu(&button, panel);
        menu.store(ui.ctx(), ui.id());
    }
    button
}

const KPI_H: f32 = 104.0;
const GROUP_H: f32 = 172.0;

/// Where an unresolved bundle item's mod stands in the library right now.
fn orphan_source_label(mods: &[ModEntry], o: &OrphanModItem) -> (String, &'static str) {
    let found = mods
        .iter()
        .find(|m| m.unique_ids.iter().any(|id| id.eq_ignore_ascii_case(&o.mod_id)));
    match found {
        Some(m) if m.enabled => (m.name.clone(), "来自 Mod"),
        Some(m) => (m.name.clone(), "来自已停用的 Mod"),
        None => (o.mod_label.clone(), "来自已卸载的 Mod"),
    }
}

impl JunimoApp {
    pub(super) fn render_dashboard_view(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let is_live = self.companion.is_live_save_loaded();
        let (state, freshness): (Option<RawGameState>, CacheFreshness) = if is_live {
            (self.companion.live_state.clone(), CacheFreshness::Live)
        } else {
            let pick = self
                .selected_dashboard_save
                .as_ref()
                .and_then(|sel| self.cached_dashboards.iter().find(|(r, _)| &r.save_folder == sel))
                .or_else(|| self.cached_dashboards.first());
            match pick {
                Some((rec, fresh)) => (Some(rec.state.clone()), *fresh),
                None => (None, CacheFreshness::SaveMissing),
            }
        };

        self.farm_board_header(ui, ctx, is_live, freshness, state.as_ref());

        let Some(raw) = state else {
            stardew_panel(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(28.0);
                    draw_pixel_icon(ui, PixelIcon::Junimo, 4.0);
                    ui.add_space(10.0);
                    pixel_bold_label(ui, "暂无实时数据或离线缓存记录", 17.0, INK_PRIMARY);
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(i18n::localize_str("开启伴生 Mod 并进入一次存档后，这里会显示运势、天气、收益、村民和献祭进度。之后只要存档没变，不开游戏也能查看。").as_ref())
                            .size(13.0)
                            .color(INK_MUTED),
                    );
                    ui.add_space(12.0);
                    if pixel_button(ui, "前往系统设置检查伴生 Mod", PixelBtnStyle::Gold).clicked() {
                        self.view = ActiveView::Guide;
                    }
                    ui.add_space(24.0);
                });
            });
            return;
        };

        if self.gift_guide.poll() {
            self.cached_derived_dashboard = None;
        }
        if self.gift_guide.syncing {
            ctx.request_repaint_after(std::time::Duration::from_millis(120));
        }
        self.gift_guide.maybe_auto_sync(&self.config);
        let d = self.derived_dashboard_for(&raw);
        let time = ui.input(|i| i.time) as f32;
        egui::ScrollArea::vertical().id_salt("companion_dashboard_scroll").show(ui, |ui| {
            let w = ui.available_width();
            self.farm_kpi_row(ui, w, &raw, &d, time);
            ui.add_space(GAP);
            self.farm_group_row(ui, w, &raw, &d);
            ui.add_space(GAP);
            if let Some(tracker_cards::TrackerCardAction::OpenGeodePredictor) =
                tracker_cards::render_tool_geode_order_cards(ui, &d)
            {
                self.predictor_panel.sync_from_live(
                    (raw.game_seed > 0).then_some(raw.game_seed as i64),
                    (raw.days_played > 0).then_some(raw.days_played),
                    Some(raw.geodes.total_cracked.max(0) as u32),
                );
                self.predictor_panel.active_tab = predictor_panel::PredictorSubTab::Geodes;
                self.predictor_panel.follow_live = true;
                self.view = ActiveView::Predictor;
                self.view_switched_at = Instant::now();
            }
            ui.add_space(GAP + 2.0);
            self.farm_detail_tabs(ui, &raw, &d);
        });
    }

    /// Page header; the sync status chip replaces the old refresh button and status bar.
    fn farm_board_header(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        is_live: bool,
        freshness: CacheFreshness,
        state: Option<&RawGameState>,
    ) {
        page_header_banner(ui, PixelIcon::Sparkle, "游戏实时看板", |ui| {
            let alerts_on = self.config.notify_desktop_enabled || self.config.notify_ingame_enabled;
            farm_alert_menu(ui, alerts_on, |ui| {
                ui.visuals_mut().override_text_color = Some(INK_PRIMARY);
                let mut dirty = false;
                ui.add(egui::Label::new(
                    RichText::new(i18n::localize_str("桌面系统通知与游戏内提醒")).strong().size(13.0).color(INK_PRIMARY),
                ).wrap());
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if toggle_switch(ui, self.config.notify_desktop_enabled).clicked() {
                        self.config.notify_desktop_enabled = !self.config.notify_desktop_enabled;
                        dirty = true;
                    }
                    ui.label(RichText::new(i18n::localize_str("桌面系统通知")).size(12.0).color(INK_PRIMARY));
                });
                ui.horizontal(|ui| {
                    if toggle_switch(ui, self.config.notify_ingame_enabled).clicked() {
                        self.config.notify_ingame_enabled = !self.config.notify_ingame_enabled;
                        dirty = true;
                    }
                    ui.label(RichText::new(i18n::localize_str("游戏内提醒")).size(12.0).color(INK_PRIMARY));
                });
                ui.add_space(6.0);
                for (flag, lbl) in [
                    (0u8, "作物待浇水 / 换季枯萎 / 机器完工"),
                    (1u8, "01:50 快晕倒 / 低血量与体力"),
                    (2u8, "明日预告（雨天/猪车/生日）"),
                ] {
                    let cur = match flag {
                        0 => self.config.notify_crops_and_machines,
                        1 => self.config.notify_late_night_and_vitals,
                        _ => self.config.notify_tomorrow_preview,
                    };
                    ui.horizontal(|ui| {
                        if toggle_switch(ui, cur).clicked() {
                            match flag {
                                0 => self.config.notify_crops_and_machines = !cur,
                                1 => self.config.notify_late_night_and_vitals = !cur,
                                _ => self.config.notify_tomorrow_preview = !cur,
                            }
                            dirty = true;
                        }
                        ui.add(egui::Label::new(RichText::new(i18n::localize_str(lbl)).size(12.0).color(INK_PRIMARY)).wrap());
                    });
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(i18n::localize_str("出货箱满多少提醒：")).size(11.5).color(INK_MUTED));
                    for (val, lbl) in [(0i64, "关闭"), (5_000, "5千g"), (10_000, "1万g"), (50_000, "5万g"), (100_000, "10万g")] {
                        let sel = self.config.notify_shipping_threshold == val;
                        if pixel_chip_button(ui, lbl, if sel { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment }).clicked() {
                            self.config.notify_shipping_threshold = val;
                            dirty = true;
                        }
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(i18n::localize_str("低血/体力警戒线：")).size(11.5).color(INK_MUTED));
                    for pct in [15i32, 20, 30] {
                        let sel = self.config.notify_low_vital_pct == pct;
                        if pixel_chip_button(ui, &format!("{pct}%"), if sel { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment }).clicked() {
                            self.config.notify_low_vital_pct = pct;
                            dirty = true;
                        }
                    }
                });
                ui.add_space(6.0);
                if pixel_chip_button(ui, "发一条测试通知", PixelBtnStyle::Green).clicked() {
                    let is_zh = i18n::active_lang().is_chinese();
                    let (t, b) = if is_zh {
                        ("通知测试", "桌面系统通知已就绪，挂机或冻结游戏时也会及时提醒。")
                    } else {
                        ("Notification Test", "Desktop alerts are active for AFK and frozen-game sessions.")
                    };
                    self.notifications.record_alert(if is_zh { "测试" } else { "Test" }, t, b, false);
                    crate::notifications::send_desktop_notification(t, b, false);
                    if self.companion.is_live_save_loaded() && self.config.notify_ingame_enabled {
                        self.companion.send_hud_notify(format!("JunimoBox: {t} — {b}"), false);
                    }
                    self.set_status("已发送测试通知", false);
                }
                if !self.notifications.recent_alerts.is_empty() {
                    ui.add_space(8.0);
                    pixel_bold_label(ui, "最近提醒", 12.0, INK_MUTED);
                    for item in &self.notifications.recent_alerts {
                        let col = if item.urgent { BERRY_WARN } else { INK_PRIMARY };
                        ui.label(
                            RichText::new(format!("{} {} · {}", item.time_label, item.title, item.body))
                                .size(11.5)
                                .color(col),
                        );
                    }
                }
                if dirty {
                    self.config.save();
                }
            });
            let top_lbl = if self.dashboard_always_on_top { "取消置顶" } else { "浮屏置顶" };
            if pixel_chip_button(ui, top_lbl, if self.dashboard_always_on_top { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment })
                .clicked()
            {
                self.dashboard_always_on_top = !self.dashboard_always_on_top;
                ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.dashboard_always_on_top {
                    egui::WindowLevel::AlwaysOnTop
                } else {
                    egui::WindowLevel::Normal
                }));
            }
            if is_live {
                let hud_on = self.config.companion_ingame_hud;
                if pixel_chip_button(ui, if hud_on { "游戏浮屏: 开" } else { "游戏浮屏: 关" }, if hud_on { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment })
                    .clicked()
                {
                    self.config.companion_ingame_hud = !hud_on;
                    self.config.save();
                    self.companion.send_command("set_hud", Some(self.config.companion_ingame_hud));
                }
                if pixel_chip_button(ui, "游戏截图", PixelBtnStyle::Parchment).clicked() {
                    self.companion.request_screenshot();
                }
            } else if self.cached_dashboards.len() > 1 {
                let cur = state.map(|s| s.farm_name.clone()).unwrap_or_default();
                ui.menu_button(format!("{} {cur} ▾", i18n::localize_str("存档")), |ui| {
                    ui.visuals_mut().override_text_color = Some(INK_PRIMARY);
                    for (rec, _) in self.cached_dashboards.clone() {
                        let lbl = format!("{} ({})", rec.state.farm_name, rec.state.player_name);
                        if ui.selectable_label(self.selected_dashboard_save.as_deref() == Some(&rec.save_folder), lbl).clicked() {
                            self.selected_dashboard_save = Some(rec.save_folder);
                            ui.close_menu();
                        }
                    }
                });
            }
            // Sync status doubles as the refresh button.
            let (lbl, style) = if is_live {
                (format!("{} · {}ms", freshness.badge_label(), self.companion.latency_ms), PixelBtnStyle::Green)
            } else {
                (freshness.badge_label().to_string(), PixelBtnStyle::Parchment)
            };
            let tip = if is_live {
                format!("已推送 {} 次 · 点击立即刷新", self.companion.push_events_count)
            } else {
                "点击重新读取缓存".to_string()
            };
            if pixel_chip_button(ui, &lbl, style).on_hover_text(tip).clicked() {
                self.refresh_companion_status_and_cache();
                self.companion.force_poll();
            }
        });
    }

    // ------------------------------------------------------------------------
    // Row 1: four KPI tiles
    // ------------------------------------------------------------------------
    fn farm_kpi_row(&mut self, ui: &mut egui::Ui, w: f32, raw: &RawGameState, d: &DerivedDashboard, time: f32) {
        let cols = if w < 700.0 {
            let (area, _) = ui.allocate_exact_size(Vec2::new(w, KPI_H * 2.0 + GAP), Sense::hover());
            let top = Rect::from_min_size(area.min, Vec2::new(w, KPI_H));
            let bot = Rect::from_min_size(Pos2::new(area.left(), top.bottom() + GAP), Vec2::new(w, KPI_H));
            let mut c = split_cols(top, 2, GAP);
            c.extend(split_cols(bot, 2, GAP));
            c
        } else {
            let (area, _) = ui.allocate_exact_size(Vec2::new(w, KPI_H), Sense::hover());
            split_cols(area, 4, GAP)
        };
        let luck_color = match d.luck_tier {
            4 => JUNIMO_GREEN,
            3 => Color32::from_rgb(66, 138, 66),
            2 => WOOD_DARK,
            1 => Color32::from_rgb(184, 96, 36),
            _ => BERRY_WARN,
        };

        // Today
        let time_big = if raw.time_frozen {
            format!("{} · {}", d.time_label, i18n::localize_str("时间暂停"))
        } else {
            d.time_label.clone()
        };
        let place = if raw.current_location.is_empty() {
            format!("{}{}", raw.farm_name, i18n::localize_str("农场"))
        } else {
            format!("{}{} · {}", raw.farm_name, i18n::localize_str("农场"), raw.current_location)
        };
        kpi_tile(ui, cols[0], WOOD_MID, "今天", &time_big, INK_PRIMARY, &d.calendar_label, &place, false);

        // Luck (click → 14-day forecast)
        let tomorrow = match self.predictor_report.as_ref().and_then(|p| p.upcoming_days.get(1)) {
            Some(t) => format!("{} {} ({:+.1}%)", i18n::localize_str("明日"), t.luck_label, t.daily_luck * 100.0),
            None => format!("{} +{}", i18n::localize_str("运气加成"), raw.luck_level),
        };
        let r = kpi_tile(ui, cols[1], luck_color, "今日运势", &d.luck_percent_label, luck_color, d.luck_label, &tomorrow, true)
            .on_hover_text(i18n::localize_str("前往「运势与预测」查看未来每日运势与矿层预报"));
        if r.clicked() {
            self.predictor_panel.active_tab = predictor_panel::PredictorSubTab::Daily;
            self.predictor_panel.follow_live = true;
            self.view = ActiveView::Predictor;
            self.view_switched_at = Instant::now();
        }

        // Weather
        let big = format!("{} {}", i18n::localize_str("明日"), d.weather_tomorrow_label);
        let l1 = format!("{} {}", i18n::localize_str("今日"), d.weather_today_label);
        let l2 = format!("{} {}", i18n::localize_str("姜岛明日"), d.weather_island_label);
        kpi_tile(ui, cols[2], HONEY_GOLD, "天气", &big, INK_PRIMARY, &l1, &l2, false);
        weather_icon(ui.painter(), Pos2::new(cols[2].right() - 30.0, cols[2].top() + 30.0), d.weather_tomorrow_label, time);

        // Money
        let l1 = format!("{} +{} g（{} {}）", i18n::localize_str("出货箱"), format_gold_compact(raw.shipping_bin_value), raw.shipping_bin_count, i18n::localize_str("件"));
        let l2 = format!("{} {} g", i18n::localize_str("累计收益"), format_gold_compact(raw.total_money_earned));
        kpi_tile(ui, cols[3], JUNIMO_GREEN, "资金", &format!("{} g", format_gold_compact(raw.money)), GOLD_LO, &l1, &l2, false);
    }

    // ------------------------------------------------------------------------
    // Row 2: today's chores | the farmer
    // ------------------------------------------------------------------------
    fn farm_group_row(&mut self, ui: &mut egui::Ui, w: f32, raw: &RawGameState, d: &DerivedDashboard) {
        let stacked = w < 820.0;
        let left_w_est = if stacked { w } else { ((w - GAP) * 0.58).floor() };
        let wrap_chores = (left_w_est - 24.0) < 460.0;
        let chores_h = if wrap_chores { GROUP_H + 66.0 } else { GROUP_H };
        let (left, right) = if stacked {
            let (area, _) = ui.allocate_exact_size(Vec2::new(w, chores_h + GAP + GROUP_H), Sense::hover());
            let top = Rect::from_min_size(area.min, Vec2::new(w, chores_h));
            let bot = Rect::from_min_size(Pos2::new(area.left(), top.bottom() + GAP), Vec2::new(w, GROUP_H));
            (top, bot)
        } else {
            let row_h = chores_h.max(GROUP_H);
            let (area, _) = ui.allocate_exact_size(Vec2::new(w, row_h), Sense::hover());
            let left_w = ((w - GAP) * 0.58).floor();
            let l = Rect::from_min_size(area.min, Vec2::new(left_w, row_h));
            let r = Rect::from_min_max(Pos2::new(l.right() + GAP, area.top()), area.max);
            (l, r)
        };

        // Chores
        let right_txt = if d.farm_todo_count > 0 {
            format!("{} {} {}", i18n::localize_str("共"), d.farm_todo_count, i18n::localize_str("件"))
        } else {
            i18n::localize_str("都做完了").into_owned()
        };
        let inner = group_card(ui.painter(), left, PixelIcon::Parsnip, "今日待办", &right_txt);
        let stats: [(&str, i32, String); 5] = [
            ("可收作物", raw.farm_crops_ready + raw.greenhouse_crops_ready, format!("{} {}", i18n::localize_str("温室"), raw.greenhouse_crops_ready)),
            ("待浇水", raw.farm_crops_need_water, format!("{} {}", i18n::localize_str("共种"), raw.farm_crops_total)),
            ("机器可收", raw.machines_ready, format!("{} {}", i18n::localize_str("运转中"), raw.machines_working)),
            ("未抚摸", raw.animals_unpetted, format!("{} {}", i18n::localize_str("动物"), raw.animals_total)),
            ("动物产品", raw.animals_produce_ready, i18n::localize_str("可收集").into_owned()),
        ];
        let (cell_rects, cells_r) = if wrap_chores {
            let row1 = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 60.0));
            let row2 = Rect::from_min_size(Pos2::new(inner.left(), row1.bottom() + 5.0), Vec2::new(inner.width(), 60.0));
            let mut cr = split_cols(row1, 3, 5.0);
            cr.extend(split_cols(row2, 2, 5.0));
            (cr, Rect::from_min_max(row1.min, row2.max))
        } else {
            let r = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 62.0));
            (split_cols(r, stats.len(), 5.0), r)
        };
        for (k, cr) in cell_rects.into_iter().enumerate() {
            let (label, n, sub) = &stats[k];
            let busy = *n > 0;
            let body = cell_bg(ui.painter(), cr, if busy { Color32::from_rgb(252, 240, 206) } else { PARCHMENT_CARD }, false);
            let p = ui.painter();
            let col = if busy { WOOD_DARK } else { JUNIMO_GREEN };
            text(p, Pos2::new(body.left() + 8.0, body.top() + 12.0), Align2::LEFT_CENTER, &i18n::localize_str(label), 11.5, INK_MUTED, false, None);
            text(p, Pos2::new(body.left() + 8.0, body.top() + 32.0), Align2::LEFT_CENTER, &n.to_string(), 20.0, col, true, None);
            let sub = crate::theme::truncate_ellipsis(sub, ((body.width() - 12.0) / 6.2) as usize);
            text(p, Pos2::new(body.left() + 8.0, body.bottom() - 10.0), Align2::LEFT_CENTER, &sub, 10.5, INK_MUTED, false, None);
        }
        let rem_r = Rect::from_min_max(Pos2::new(inner.left() + 2.0, cells_r.bottom() + 8.0), inner.max);
        let p = ui.painter().with_clip_rect(rem_r);
        let reminders = if d.today_reminders.is_empty() {
            i18n::localize_str("今天没有节日、生日或特殊商人。").into_owned()
        } else {
            d.today_reminders.join("  ·  ")
        };
        text(&p, rem_r.left_top() + Vec2::new(0.0, 8.0), Align2::LEFT_CENTER, &i18n::localize_str("今日提醒"), 12.0, INK_MUTED, true, None);
        if !raw.birthday_npcs.is_empty() {
            text(&p, Pos2::new(rem_r.right() - 2.0, rem_r.top() + 8.0), Align2::RIGHT_CENTER, &i18n::localize_str("查看寿星 →"), 11.5, GOLD_LO, true, None);
        }
        let g = p.layout(reminders.clone(), egui::FontId::proportional(12.5), INK_PRIMARY, rem_r.width());
        p.galley(rem_r.left_top() + Vec2::new(0.0, 18.0), g, INK_PRIMARY);
        let has_bday = !raw.birthday_npcs.is_empty();
        let rem_resp = ui
            .interact(
                rem_r,
                Id::new("farm_today_reminders"),
                if has_bday { Sense::click() } else { Sense::hover() },
            )
            .on_hover_cursor(if has_bday { CursorIcon::PointingHand } else { CursorIcon::Default });
        let rem_tip = if has_bday {
            format!("{reminders}\n\n{}", i18n::localize_str("点击查看今日寿星礼物"))
        } else {
            reminders
        };
        if rem_resp.on_hover_text(rem_tip).clicked() && has_bday {
            self.dashboard_sub_tab = 1;
            self.dashboard_npc_search.clear();
            self.dashboard_only_untalked_npcs = false;
            self.dashboard_only_giftable_loved_npcs = false;
        }

        // Farmer
        let right_txt = format!("{} {}", i18n::localize_str("矿井最深"), raw.deepest_mine_level);
        let inner = group_card(ui.painter(), right, PixelIcon::Heart, "农夫", &right_txt);
        let p = ui.painter();
        // A fixed 30pt gutter works for two Chinese characters, but the bars
        // would cover the ends of e.g. “Energy” and “Foraging”. Align every
        // meter to the widest translated label, using the actual pixel font.
        let label = |s: &str, size| {
            p.layout_no_wrap(i18n::localize_str(s).into_owned(), egui::FontId::proportional(size), INK_MUTED)
        };
        let vitals = [
            (label("体力", 11.5), raw.stamina, raw.max_stamina, JUNIMO_GREEN),
            (label("生命", 11.5), raw.health, raw.max_health, BERRY_WARN),
        ];
        let skills = [
            (label("耕种", 11.0), raw.farming_level),
            (label("采矿", 11.0), raw.mining_level),
            (label("采集", 11.0), raw.foraging_level),
            (label("钓鱼", 11.0), raw.fishing_level),
            (label("战斗", 11.0), raw.combat_level),
        ];
        let gutter = vitals.iter().map(|(g, ..)| g.size().x)
            .chain(skills.iter().map(|(g, _)| g.size().x))
            .fold(23.0_f32, f32::max).ceil() + 7.0;
        let meter_x = inner.left() + gutter;
        let bar_w = (inner.width() - gutter - 62.0).max(2.0);
        for (k, (g, v, max, col)) in vitals.into_iter().enumerate() {
            let y = inner.top() + 2.0 + k as f32 * 17.0;
            let pos = Align2::LEFT_CENTER.anchor_size(Pos2::new(inner.left(), y + 6.0), g.size());
            p.galley(pos.min, g, INK_MUTED);
            let ratio = if max > 0 { v as f32 / max as f32 } else { 0.0 };
            mini_bar(p, Rect::from_min_size(Pos2::new(meter_x, y + 1.0), Vec2::new(bar_w, 10.0)), ratio, col, PARCHMENT_DIM);
            text(p, Pos2::new(inner.right(), y + 6.0), Align2::RIGHT_CENTER, &format!("{v}/{max}"), 11.5, INK_PRIMARY, false, None);
        }
        // Skills: 10 pips each
        let sk_top = inner.top() + 40.0;
        let row_h = 13.0;
        let pip_w = ((inner.width() - gutter - 26.0) / 10.0).clamp(5.0, 14.0).floor();
        let mut sh = PixelShapes::new();
        for (k, (g, lv)) in skills.into_iter().enumerate() {
            let y = sk_top + k as f32 * row_h;
            let pos = Align2::LEFT_CENTER.anchor_size(Pos2::new(inner.left(), y + 5.0), g.size());
            p.galley(pos.min, g, INK_MUTED);
            for i in 0..10 {
                let x = meter_x + i as f32 * pip_w;
                let on = (i as i64) < lv;
                sh.xywh(x, y + 1.0, pip_w - 2.0, 8.0, if on { mix(GOLD_COIN, JUNIMO_GREEN, i as f32 / 12.0) } else { PARCHMENT_DIM });
            }
            text(p, Pos2::new(inner.right(), y + 5.0), Align2::RIGHT_CENTER, &format!("Lv{lv}"), 11.0, INK_PRIMARY, false, None);
        }
        sh.paint(p);
        let line = format!(
            "{} {} · {} {} · {} {} · {} {}",
            i18n::localize_str("博物馆"),
            raw.museum_donations,
            i18n::localize_str("金核桃"),
            raw.golden_walnuts,
            i18n::localize_str("星之果实"),
            raw.stardrops_found,
            i18n::localize_str("齐钻"),
            raw.qi_gems
        );
        let line = crate::theme::truncate_ellipsis(&line, ((inner.width()) / 6.4) as usize);
        text(p, Pos2::new(inner.left(), inner.bottom() - 6.0), Align2::LEFT_CENTER, &line, 11.5, INK_PRIMARY, false, None);
    }

    // ------------------------------------------------------------------------
    // Row 3: bundles / villagers / quests
    // ------------------------------------------------------------------------
    fn farm_detail_tabs(&mut self, ui: &mut egui::Ui, raw: &RawGameState, d: &DerivedDashboard) {
        let is_zh = i18n::active_lang().is_chinese();
        let owned_idx = OwnedItemIndex::from_raw(&raw.owned_items);
        let resolved_npcs: Vec<(&RawNpcInfo, ResolvedNpcGifts)> = d
            .npcs_sorted
            .iter()
            .map(|n| (n, self.gift_guide.catalog.resolve_npc_gifts(n, &owned_idx, is_zh)))
            .collect();
        let giftable_loved_count = resolved_npcs
            .iter()
            .filter(|(n, g)| can_gift_today(n) && g.has_any_loved_owned())
            .count();

        let npc_tab_lbl = if giftable_loved_count > 0 {
            format!(
                "{} {} · {} {}",
                i18n::localize_str("村民好感"),
                d.npcs_sorted.len(),
                i18n::localize_str("可送"),
                giftable_loved_count
            )
        } else {
            format!("{} {}", i18n::localize_str("村民好感"), d.npcs_sorted.len())
        };

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (idx, lbl) in [
                (0, format!("{} {}/{}", i18n::localize_str("献祭收集包"), d.completed_bundles, d.total_bundles)),
                (1, npc_tab_lbl),
                (2, format!("{} {}", i18n::localize_str("进行中的任务"), raw.quests.len())),
            ] {
                let st = if self.dashboard_sub_tab == idx { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment };
                if pixel_button(ui, &lbl, st).clicked() {
                    self.dashboard_sub_tab = idx;
                }
            }
        });
        ui.add_space(8.0);
        match self.dashboard_sub_tab {
            0 => self.farm_bundles(ui, raw, d),
            1 => self.farm_npcs(ui, raw, d, &resolved_npcs, giftable_loved_count, is_zh),
            _ => farm_quests(ui, raw),
        }
    }

    fn farm_bundles(&mut self, ui: &mut egui::Ui, raw: &RawGameState, d: &DerivedDashboard) {
        ui.horizontal_wrapped(|ui| {
            if toggle_switch(ui, self.dashboard_only_incomplete_bundles).clicked() {
                self.dashboard_only_incomplete_bundles = !self.dashboard_only_incomplete_bundles;
            }
            ui.label(RichText::new(i18n::localize_str("只看未完成")).size(12.5).color(INK_PRIMARY));
            ui.add_space(10.0);
            ui.label(RichText::new(format!("{} {} {}", i18n::localize_str("还缺"), d.missing_bundle_count, i18n::localize_str("件物品"))).size(12.5).color(INK_MUTED));
            if raw.is_joja_member {
                pixel_badge(ui, "Joja 会员路线", HONEY_SOFT, WOOD_DARK);
            }
        });
        ui.add_space(6.0);
        let rooms: Vec<&BundleRoomSummary> = d
            .room_summaries
            .iter()
            .filter(|r| !(self.dashboard_only_incomplete_bundles && r.completed == r.total))
            .collect();
        if rooms.is_empty() {
            let msg = if d.room_summaries.is_empty() { "这个存档还没有解锁社区中心收集包。" } else { "所有收集包都完成了！" };
            ui.label(RichText::new(i18n::localize_str(msg)).size(13.0).color(INK_MUTED));
            return;
        }
        let only_incomplete = self.dashboard_only_incomplete_bundles;
        let mods = &self.mods;
        let ncols = if ui.available_width() > 760.0 { 2 } else { 1 };
        ui.columns(ncols, |cols| {
            for (i, room) in rooms.iter().enumerate() {
                let ui = &mut cols[i % ncols];
                bundle_room_card(ui, room, only_incomplete, mods);
                ui.add_space(6.0);
            }
        });
    }

    fn farm_npcs(
        &mut self,
        ui: &mut egui::Ui,
        raw: &RawGameState,
        d: &DerivedDashboard,
        resolved_all: &[(&RawNpcInfo, ResolvedNpcGifts)],
        giftable_loved_count: usize,
        is_zh: bool,
    ) {
        let untalked_count = d.npcs_sorted.len().saturating_sub(d.npc_talked_today);
        let no_filter = !self.dashboard_only_untalked_npcs && !self.dashboard_only_giftable_loved_npcs;

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            pixel_search_box(ui, &mut self.dashboard_npc_search, "搜索村民、位置或礼物…", 200.0);

            if pixel_chip_button(
                ui,
                &format!("{} {}", i18n::localize_str("全部"), d.npcs_sorted.len()),
                if no_filter { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
            )
            .clicked()
            {
                self.dashboard_only_untalked_npcs = false;
                self.dashboard_only_giftable_loved_npcs = false;
            }

            let loved_style = if self.dashboard_only_giftable_loved_npcs {
                PixelBtnStyle::Green
            } else if giftable_loved_count > 0 {
                PixelBtnStyle::Gold
            } else {
                PixelBtnStyle::Parchment
            };
            if pixel_chip_button(
                ui,
                &format!("{} {giftable_loved_count}", i18n::localize_str("可送爱礼")),
                loved_style,
            )
            .on_hover_text(i18n::localize_str("只看今天还没送、且背包或箱子里已有最爱礼物的村民"))
            .clicked()
            {
                self.dashboard_only_giftable_loved_npcs = !self.dashboard_only_giftable_loved_npcs;
            }

            if pixel_chip_button(
                ui,
                &format!("{} {untalked_count}", i18n::localize_str("未聊过")),
                if self.dashboard_only_untalked_npcs { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
            )
            .on_hover_text(i18n::localize_str("只看今天还没聊过的村民"))
            .clicked()
            {
                self.dashboard_only_untalked_npcs = !self.dashboard_only_untalked_npcs;
            }

            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "{} {} · {} {}",
                    i18n::localize_str("满心"),
                    d.npc_maxed_hearts,
                    i18n::localize_str("今日已送"),
                    d.npc_gifted_today
                ))
                .size(12.0)
                .color(INK_MUTED),
            );

            let sync_lbl = if self.gift_guide.syncing {
                "同步中…"
            } else {
                match self.gift_guide.catalog.source {
                    GiftDataSource::WikiLive | GiftDataSource::WikiDiskCache => "↻ 同步百科礼物",
                    GiftDataSource::Builtin => "↻ 同步百科礼物",
                }
            };
            let sync_tip = self
                .gift_guide
                .last_status
                .as_deref()
                .unwrap_or("从内置 Wiki 同步最新村民礼物偏好并缓存到本地");
            if pixel_chip_button(ui, sync_lbl, PixelBtnStyle::Parchment)
                .on_hover_text(i18n::localize_str(sync_tip))
                .clicked()
            {
                self.gift_guide.trigger_sync(&self.config);
            }
        });
        if raw.owned_items.is_empty() {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(i18n::localize_str("提示：当前存档快照尚无背包/箱子库存，更新伴生 MOD 后进一次游戏即可自动标出已有礼物。"))
                        .size(11.5)
                        .color(INK_MUTED),
                );
                if pixel_chip_button(ui, "一键更新伴生 MOD", PixelBtnStyle::Gold).clicked() {
                    self.config.enable_companion_mod = true;
                    self.config.save();
                    self.apply_companion_install_toggle();
                }
            });
        }
        ui.add_space(8.0);
        let q = self.dashboard_npc_search.trim().to_lowercase();
        let mut list: Vec<(&RawNpcInfo, &ResolvedNpcGifts)> = resolved_all
            .iter()
            .filter(|(n, _)| !(self.dashboard_only_untalked_npcs && n.talked_today))
            .filter(|(n, g)| {
                !(self.dashboard_only_giftable_loved_npcs && !(can_gift_today(n) && g.has_any_loved_owned()))
            })
            .filter(|(n, _)| {
                q.is_empty()
                    || n.display_name.to_lowercase().contains(&q)
                    || n.name.to_lowercase().contains(&q)
                    || n.location.to_lowercase().contains(&q)
                    || self.gift_guide.catalog.matches_npc_gift_query(n, &q)
            })
            .map(|(n, g)| (*n, g))
            .collect();
        if self.dashboard_only_giftable_loved_npcs {
            list.sort_by(|(an, ag), (bn, bg)| {
                bn.is_birthday_today
                    .cmp(&an.is_birthday_today)
                    .then_with(|| bg.has_loved_in_bag.cmp(&ag.has_loved_in_bag))
                    .then_with(|| bn.points.cmp(&an.points))
            });
        }
        if list.is_empty() {
            let empty_msg = if self.dashboard_only_giftable_loved_npcs && raw.owned_items.is_empty() {
                "尚未读取到背包/箱子物品。请更新并启用伴生 Mod (v3.8+) 后重新进入游戏。"
            } else {
                "没有符合条件的村民。"
            };
            ui.label(RichText::new(i18n::localize_str(empty_msg)).size(13.0).color(INK_MUTED));
            return;
        }
        let w = ui.available_width();
        let ncols = ((w / 285.0).floor() as usize).clamp(1, 3);
        let cw = ((w - GAP * (ncols as f32 - 1.0)) / ncols as f32).floor();
        let ch = 108.0;
        let mut open_wiki_npc: Option<String> = None;
        for row in list.chunks(ncols) {
            let (area, _) = ui.allocate_exact_size(Vec2::new(w, ch), Sense::hover());
            for (k, (npc, gifts)) in row.iter().enumerate() {
                let r = Rect::from_min_size(Pos2::new(area.left() + k as f32 * (cw + GAP), area.top()), Vec2::new(cw, ch));
                if npc_card(ui, r, npc, gifts, is_zh) {
                    open_wiki_npc = Some(self.gift_guide.catalog.wiki_page_title(npc, self.wiki.lang));
                }
            }
            ui.add_space(GAP);
        }
        if let Some(title) = open_wiki_npc {
            let lang = self.wiki.lang;
            self.wiki.open_page(lang, title, false, true);
            self.view = ActiveView::Wiki;
            self.view_switched_at = Instant::now();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn kpi_tile(
    ui: &mut egui::Ui,
    r: Rect,
    accent: Color32,
    label: &str,
    big: &str,
    big_col: Color32,
    line1: &str,
    line2: &str,
    clickable: bool,
) -> egui::Response {
    let resp = ui.interact(r, Id::new(("farm_kpi", label)), if clickable { Sense::click() } else { Sense::hover() });
    let hovered = clickable && resp.hovered();
    let body = tile_bg(ui.painter(), r, PARCHMENT_CARD, hovered, clickable && resp.is_pointer_button_down_on());
    let p = ui.painter();
    let mut sh = PixelShapes::new();
    sh.xywh(body.left() + 3.0, body.top() + 3.0, 4.0, body.height() - 6.0, accent);
    sh.paint(p);
    let x = body.left() + 14.0;
    let chars = ((body.width() - 24.0) / 7.0).max(6.0) as usize;
    text(p, Pos2::new(x, body.top() + 14.0), Align2::LEFT_CENTER, &i18n::localize_str(label), 12.0, INK_MUTED, false, None);
    let big_size = if big.chars().count() > 9 { 17.0 } else { 21.0 };
    text(p, Pos2::new(x, body.top() + 38.0), Align2::LEFT_CENTER, &crate::theme::truncate_ellipsis(big, chars * 2 / 3), big_size, big_col, true, None);
    text(p, Pos2::new(x, body.top() + 63.0), Align2::LEFT_CENTER, &crate::theme::truncate_ellipsis(line1, chars), 12.0, INK_PRIMARY, false, None);
    text(p, Pos2::new(x, body.top() + 82.0), Align2::LEFT_CENTER, &crate::theme::truncate_ellipsis(line2, chars), 11.5, INK_MUTED, false, None);
    if clickable {
        text(p, Pos2::new(body.right() - 10.0, body.top() + 14.0), Align2::RIGHT_CENTER, "→", 13.0, if hovered { accent } else { INK_MUTED }, false, None);
    }
    resp.on_hover_cursor(if clickable { CursorIcon::PointingHand } else { CursorIcon::Default })
}

fn bundle_room_card(ui: &mut egui::Ui, room: &BundleRoomSummary, only_incomplete: bool, mods: &[ModEntry]) {
    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
        ui.horizontal_wrapped(|ui| {
            pixel_bold_label(ui, &room.room_label, 14.0, INK_PRIMARY);
            let done = room.completed == room.total;
            pixel_badge(
                ui,
                &format!("{}/{}", room.completed, room.total),
                if done { JUNIMO_SOFT } else { HONEY_SOFT },
                if done { JUNIMO_GREEN } else { WOOD_DARK },
            );
        });
        let ratio = if room.total == 0 { 0.0 } else { room.completed as f32 / room.total as f32 };
        let (bar, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 7.0), Sense::hover());
        mini_bar(ui.painter(), bar, ratio, JUNIMO_GREEN, PARCHMENT_DIM);
        ui.add_space(4.0);
        for b in &room.bundles {
            if only_incomplete && b.is_complete {
                continue;
            }
            let mut missing: Vec<String> = Vec::new();
            let mut orphans: Vec<(String, &'static str, String)> = Vec::new();
            for it in b.items.iter().filter(|it| !it.submitted) {
                let q = if it.quality > 0 { format!("（{}）", crate::companion::quality_to_cn(it.quality)) } else { String::new() };
                let n = if it.count > 1 { format!("×{}", it.count) } else { String::new() };
                match orphan_mod_item(&it.item_id, &it.display_name) {
                    Some(o) => {
                        let (src, how) = orphan_source_label(mods, &o);
                        orphans.push((src, how, format!("{}{q}{n}", o.name)));
                    }
                    None => missing.push(format!("{}{q}{n}", it.display_name)),
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
                if b.is_complete {
                    pixel_badge(ui, "已完成", JUNIMO_SOFT, JUNIMO_GREEN);
                } else {
                    pixel_badge(ui, &format!("{}/{}", b.completed_slots, b.required_count), BERRY_SOFT, BERRY_WARN);
                }
                pixel_bold_label(ui, &b.name, 13.0, if b.is_complete { INK_MUTED } else { INK_PRIMARY });
                if !b.is_complete {
                    for m in &missing {
                        pixel_badge(ui, m, PARCHMENT_HI, INK_PRIMARY);
                    }
                    // Items from mods that are gone: one muted chip per mod, names on hover.
                    let mut by_mod: Vec<(String, &'static str, Vec<String>)> = Vec::new();
                    for (src, how, name) in orphans {
                        match by_mod.iter_mut().find(|(s, _, _)| *s == src) {
                            Some(e) => e.2.push(name),
                            None => by_mod.push((src, how, vec![name])),
                        }
                    }
                    for (src, how, names) in by_mod {
                        let chip = format!("{} {src} · {} {}", i18n::localize_str(how), names.len(), i18n::localize_str("件"));
                        let tip = format!(
                            "{}\n\n{}",
                            names.join("、"),
                            i18n::localize_str("这些物品是这个 Mod 加进收集包的。重新安装并启用它，才能在游戏里拿到并提交。")
                        );
                        pixel_badge(ui, &chip, PARCHMENT_DIM, INK_MUTED);
                        ui.label(RichText::new("?").size(12.0).color(INK_MUTED)).on_hover_text(tip);
                    }
                }
            });
        }
    });
}

fn npc_card(ui: &mut egui::Ui, r: Rect, npc: &RawNpcInfo, gifts: &ResolvedNpcGifts, is_zh: bool) -> bool {
    let resp = ui
        .interact(r, Id::new(("npc_gift_card", &npc.name)), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    let hovered = resp.hovered();
    let can_gift = can_gift_today(npc);
    let fill = if npc.is_birthday_today {
        Color32::from_rgb(252, 240, 206)
    } else if can_gift && gifts.has_loved_in_bag {
        mix(PARCHMENT_CARD, JUNIMO_SOFT, 0.35)
    } else {
        PARCHMENT_CARD
    };
    let body = cell_bg(ui.painter(), r, fill, hovered);
    let p = ui.painter();
    let x = body.left() + 10.0;
    paint_pixel_icon_at(p, PixelIcon::Heart, Pos2::new(x, body.top() + 7.0), 1.5);
    text(p, Pos2::new(x + 22.0, body.top() + 14.0), Align2::LEFT_CENTER, &npc.display_name, 14.0, INK_PRIMARY, true, None);
    let maxed = npc.max_hearts > 0 && npc.hearts >= npc.max_hearts;
    let tag = if npc.is_birthday_today && npc.gifts_today > 0 {
        Some((i18n::localize_str("生日已送"), JUNIMO_GREEN))
    } else if npc.is_birthday_today {
        Some((i18n::localize_str("今日生日"), GOLD_LO))
    } else if npc.gifts_today > 0 {
        Some((i18n::localize_str("今日已送"), JUNIMO_GREEN))
    } else if npc.gifts_this_week >= 2 && !npc.status.eq_ignore_ascii_case("Married") {
        Some((i18n::localize_str("本周已满"), INK_MUTED))
    } else if !npc.talked_today {
        Some((i18n::localize_str("还没聊"), BERRY_WARN))
    } else {
        None
    };
    if let Some((t, c)) = tag {
        text(p, Pos2::new(body.right() - 10.0, body.top() + 14.0), Align2::RIGHT_CENTER, &t, 11.5, c, true, None);
    }
    let ratio = if npc.max_hearts > 0 { npc.hearts as f32 / npc.max_hearts as f32 } else { 0.0 };
    let bar = Rect::from_min_size(Pos2::new(x, body.top() + 26.0), Vec2::new(body.width() - 70.0, 7.0));
    mini_bar(p, bar, ratio, if maxed { JUNIMO_GREEN } else { BERRY_WARN }, PARCHMENT_DIM);
    text(
        p,
        Pos2::new(body.right() - 10.0, bar.center().y),
        Align2::RIGHT_CENTER,
        &format!("{}/{} {}", npc.hearts, npc.max_hearts, i18n::localize_str("心")),
        11.5,
        INK_PRIMARY,
        false,
        None,
    );

    let loc = if npc.location.is_empty() { i18n::localize_str("位置未知").into_owned() } else { npc.location.clone() };
    let line = format!("{} {}/2 · {loc}", i18n::localize_str("本周礼物"), npc.gifts_this_week);
    let line = crate::theme::truncate_ellipsis(&line, ((body.width() - 20.0).max(40.0) / 6.4) as usize);
    text(p, Pos2::new(x, body.top() + 43.0), Align2::LEFT_CENTER, &line, 11.0, INK_MUTED, false, None);

    paint_gift_strip(p, x, body.right() - 10.0, body.top() + 62.0, &i18n::localize_str("最爱"), BERRY_WARN, &gifts.loved, is_zh);
    paint_gift_strip(p, x, body.right() - 10.0, body.top() + 86.0, &i18n::localize_str("喜欢"), INK_MUTED, &gifts.liked, is_zh);

    let clicked = resp.clicked();
    if hovered {
        resp.on_hover_text(format_npc_gift_tooltip(npc, gifts, is_zh));
    }
    clicked
}

fn paint_gift_strip(
    p: &egui::Painter,
    left: f32,
    right: f32,
    cy: f32,
    label: &str,
    label_col: Color32,
    items: &[ResolvedGift],
    is_zh: bool,
) {
    text(p, Pos2::new(left, cy), Align2::LEFT_CENTER, label, 10.5, label_col, true, None);
    let mut cx = left + if is_zh { 28.0 } else { 36.0 };
    if items.is_empty() {
        text(p, Pos2::new(cx, cy), Align2::LEFT_CENTER, "—", 10.5, INK_MUTED, false, None);
        return;
    }

    let font = egui::FontId::proportional(10.5);
    let pill_h = 17.0;
    let total = items.len();
    for (idx, g) in items.iter().enumerate() {
        let chip_txt = if g.bag_count > 0 {
            if is_zh {
                format!("{} 包×{}", g.label, g.bag_count)
            } else {
                format!("{} Bag×{}", g.label, g.bag_count)
            }
        } else if g.chest_count > 0 {
            if is_zh {
                format!("{} 箱×{}", g.label, g.chest_count)
            } else {
                format!("{} Box×{}", g.label, g.chest_count)
            }
        } else {
            g.label.clone()
        };

        let (bg, fg) = if g.bag_count > 0 {
            (JUNIMO_SOFT, JUNIMO_GREEN)
        } else if g.chest_count > 0 {
            (HONEY_SOFT, WOOD_DARK)
        } else {
            (PARCHMENT_HI, INK_PRIMARY)
        };

        let galley = p.layout_no_wrap(chip_txt, font.clone(), fg);
        let pill_w = galley.size().x + 8.0;
        let remain = total.saturating_sub(idx);
        let reserve_more = if remain > 1 { 26.0 } else { 0.0 };

        if cx + pill_w + reserve_more > right {
            if cx + 22.0 <= right {
                let more_g = p.layout_no_wrap(format!("+{remain}"), font, INK_MUTED);
                let mw = more_g.size().x + 6.0;
                let mr = Rect::from_min_size(Pos2::new(cx, cy - pill_h * 0.5), Vec2::new(mw, pill_h));
                p.rect_filled(mr, 2.0, PARCHMENT_DIM);
                p.galley(Pos2::new(mr.left() + 3.0, cy - more_g.size().y * 0.5), more_g, INK_MUTED);
            }
            break;
        }

        let pr = Rect::from_min_size(Pos2::new(cx, cy - pill_h * 0.5), Vec2::new(pill_w, pill_h));
        p.rect_filled(pr, 2.0, bg);
        p.galley(Pos2::new(pr.left() + 4.0, cy - galley.size().y * 0.5), galley, fg);
        cx += pill_w + 4.0;
    }
}

fn format_npc_gift_tooltip(npc: &RawNpcInfo, gifts: &ResolvedNpcGifts, is_zh: bool) -> String {
    let sep = if is_zh { "、" } else { ", " };
    let fmt_list = |items: &[ResolvedGift]| -> String {
        if items.is_empty() {
            return "—".to_string();
        }
        items
            .iter()
            .map(|g| {
                if g.bag_count > 0 && g.chest_count > 0 {
                    if is_zh {
                        format!("{}（背包×{} / 箱×{}）", g.label, g.bag_count, g.chest_count)
                    } else {
                        format!("{} (Bag×{} / Chest×{})", g.label, g.bag_count, g.chest_count)
                    }
                } else if g.bag_count > 0 {
                    if is_zh {
                        format!("{}（背包×{}）", g.label, g.bag_count)
                    } else {
                        format!("{} (Bag×{})", g.label, g.bag_count)
                    }
                } else if g.chest_count > 0 {
                    if is_zh {
                        format!("{}（箱×{}）", g.label, g.chest_count)
                    } else {
                        format!("{} (Chest×{})", g.label, g.chest_count)
                    }
                } else {
                    g.label.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(sep)
    };

    let loved_hdr = if is_zh { "最爱礼物" } else { "Loved Gifts" };
    let liked_hdr = if is_zh { "喜欢礼物" } else { "Liked Gifts" };
    let bday_line = if !npc.birthday_season.is_empty() && npc.birthday_day > 0 {
        let s_lbl = crate::companion::season_to_cn(&npc.birthday_season);
        if is_zh {
            format!("\n生日：{s_lbl} {}日", npc.birthday_day)
        } else {
            format!("\nBirthday: {s_lbl} {}", npc.birthday_day)
        }
    } else {
        String::new()
    };
    let hint = if is_zh {
        "点击打开内置百科查看行程与详情"
    } else {
        "Click to open in built-in Wiki"
    };
    format!(
        "{}{bday_line}\n\n{loved_hdr}：{}\n\n{liked_hdr}：{}\n\n{hint}",
        npc.display_name,
        fmt_list(&gifts.loved),
        fmt_list(&gifts.liked),
    )
}

fn farm_quests(ui: &mut egui::Ui, raw: &RawGameState) {
    if raw.quests.is_empty() {
        ui.label(RichText::new(i18n::localize_str("当前没有进行中的任务。")).size(13.0).color(INK_MUTED));
        return;
    }
    let ncols = if ui.available_width() > 760.0 { 2 } else { 1 };
    ui.columns(ncols, |cols| {
        for (i, q) in raw.quests.iter().enumerate() {
            let ui = &mut cols[i % ncols];
            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_bold_label(ui, &q.title, 14.0, INK_PRIMARY);
                    if q.days_left > 0 {
                        pixel_badge(ui, &format!("{} {} {}", i18n::localize_str("剩"), q.days_left, i18n::localize_str("天")), HONEY_SOFT, WOOD_DARK);
                    }
                });
                if !q.objective.is_empty() {
                    ui.label(RichText::new(&q.objective).size(12.5).color(JUNIMO_GREEN));
                }
                if !q.description.is_empty() {
                    ui.label(RichText::new(&q.description).size(12.0).color(INK_MUTED));
                }
            });
            ui.add_space(6.0);
        }
    });
}

#[cfg(test)]
mod dashboard_layout_tests {
    use super::*;
    use crate::companion::{compute_derived_with_gifts, RawBundleInfo, RawBundleItem};

    fn viewport(width: f32) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 1024.0))),
            ..Default::default()
        }
    }

    #[test]
    fn badges_move_to_the_next_row_as_a_unit() {
        let ctx = egui::Context::default();
        crate::theme::apply_stardew_theme(&ctx);
        let _ = ctx.run(viewport(228.0), |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                assert_eq!(ui.available_width(), 228.0);
                for label in ["金色椰子 ×0", "Golden Coconut ×123", "✓ The Missing"] {
                    ui.horizontal_wrapped(|ui| {
                        let width = ui.available_width();
                        let (first, _) = ui.allocate_exact_size(Vec2::new(width - 32.0, 21.0), Sense::hover());
                        let next = pixel_badge(ui, label, PARCHMENT_HI, INK_PRIMARY).rect;
                        assert!(next.top() >= first.bottom(), "badge should move as a unit: {first:?} {next:?}");
                        assert!(next.height() <= 32.0 && next.width() > 50.0, "{next:?}");
                        let long = pixel_badge(ui, &"Long mod item ".repeat(15), PARCHMENT_HI, INK_PRIMARY).rect;
                        assert!(long.width() <= width + 0.5 && long.height() < 30.0, "{long:?}");
                    });
                }
            });
        });
    }

    #[test]
    fn trackers_and_bundle_rooms_never_widen_the_dashboard() {
        let ctx = egui::Context::default();
        crate::theme::apply_stardew_theme(&ctx);
        let dashboard = compute_derived_with_gifts(&RawGameState::default(), &crate::gift_guide::GiftCatalog::builtin());
        let room = BundleRoomSummary {
            room_label: "其他房间".into(),
            completed: 0,
            total: 1,
            bundles: vec![RawBundleInfo {
                name: "The Missing".into(),
                required_count: 6,
                items: ["果酒（银星）", "恐龙蛋黄酱", "五彩碎片", "上古水果（金星）×5", "虚空鲑鱼（金星）", "鱼子酱"]
                    .into_iter()
                    .map(|name| RawBundleItem { display_name: name.into(), ..Default::default() })
                    .collect(),
                ..Default::default()
            }],
        };
        let mut modded = room.clone();
        modded.bundles[0].name = "Long custom bundle ".repeat(10);
        modded.bundles[0].items[0].display_name = "长名称物品".repeat(30);
        for width in [644.0, 760.0, 761.0, 900.0, 904.0, 1140.0] {
            let _ = ctx.run(viewport(width), |ctx| {
                egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                    assert_eq!(ui.available_width(), width);
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let limit = ui.available_width() + 0.5;
                        tracker_cards::render_tool_geode_order_cards(ui, &dashboard);
                        assert!(ui.min_size().x <= limit, "trackers: {:?} vs {limit}", ui.min_size());
                        assert!(ui.min_size().y < 440.0, "geode badges must wrap, not stack vertically");
                        let count = if width > 760.0 { 2 } else { 1 };
                        ui.columns(count, |cols| {
                            for col in cols {
                                let col_width = col.available_width();
                                bundle_room_card(col, &room, true, &[]);
                                assert!(col.min_size().x <= col_width + 0.5, "room: {:?} vs {col_width}", col.min_size());
                                assert!(col.min_size().y < 160.0, "bundle badges must wrap, not stack vertically");
                                bundle_room_card(col, &modded, true, &[]);
                                assert!(col.min_size().x <= col_width + 0.5, "custom bundle escaped its column");
                            }
                        });
                        assert!(ui.min_size().x <= limit, "dashboard: {:?} vs {limit}", ui.min_size());
                    });
                });
            });
        }
    }
}

#[cfg(test)]
mod alert_chip_tests {
    use super::*;

    #[test]
    fn alert_chip_matches_pin_and_opens_with_keyboard_in_both_layouts() {
        for narrow in [false, true] {
            let ctx = egui::Context::default();
            let frame = |key: Option<egui::Key>| {
                let events = key.into_iter().map(|key| egui::Event::Key {
                    key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default(),
                }).collect();
                let mut opened = false;
                let _ = ctx.run(egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(if narrow { 320.0 } else { 900.0 }, 480.0))),
                    events, ..Default::default()
                }, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let row = |ui: &mut egui::Ui| {
                            let alert = farm_alert_menu(ui, !narrow, |ui| {
                                assert!(ui.available_width() <= 300.0);
                                opened = true;
                            });
                            let pin = pixel_chip_button(ui, "浮屏置顶", PixelBtnStyle::Parchment);
                            assert_eq!(alert.rect.height(), pin.rect.height());
                            assert_eq!(alert.rect.height(), 28.0);
                            alert.request_focus();
                        };
                        if narrow { ui.vertical(row); } else { ui.horizontal(row); }
                    });
                });
                opened
            };
            assert!(!frame(None));
            assert!(frame(Some(egui::Key::Enter)));
            assert!(frame(None));
            assert!(!frame(Some(egui::Key::Enter)));
        }
    }
}
