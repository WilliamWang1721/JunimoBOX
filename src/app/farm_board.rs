//! 「农场看板 · 实时看板」: live (or cached) save data laid out as KPI tiles, two grouped
//! cards (today's chores, the farmer) and tabbed detail lists. The sync status lives in the
//! page header instead of a separate bar.

use super::home::{cell_bg, group_card, mini_bar, split_cols, text, tile_bg, weather_icon, GAP};
use super::*;
use crate::companion::{orphan_mod_item, BundleRoomSummary, DerivedDashboard, OrphanModItem, RawNpcInfo};
use crate::pixel_icons::{paint_pixel_icon_at, PixelIcon};
use crate::theme::{mix, PixelShapes, GOLD_COIN, GOLD_LO, PARCHMENT_CARD, WOOD_MID};
use egui::{Align2, Id, Pos2, Rect, Sense};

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

        let d = self.derived_dashboard_for(&raw);
        let time = ui.input(|i| i.time) as f32;
        egui::ScrollArea::vertical().id_salt("companion_dashboard_scroll").show(ui, |ui| {
            let w = ui.available_width();
            self.farm_kpi_row(ui, w, &raw, &d, time);
            ui.add_space(GAP);
            self.farm_group_row(ui, w, &raw, &d);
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
        let subtitle = match state {
            Some(st) => format!("{} · {}", st.farm_name, st.player_name),
            None => "今日运势 · 明日天气 · 收益 · 村民 · 献祭进度".to_string(),
        };
        page_header_banner(ui, PixelIcon::Sparkle, "游戏实时看板", &subtitle, |ui| {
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
        let (area, _) = ui.allocate_exact_size(Vec2::new(w, KPI_H), Sense::hover());
        let cols = split_cols(area, 4, GAP);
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
            .on_hover_text(i18n::localize_str("查看未来 14 天运势预测"));
        if r.clicked() {
            self.view = ActiveView::Checkup;
            self.checkup_sub_tab = 3;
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
        let (area, _) = ui.allocate_exact_size(Vec2::new(w, GROUP_H), Sense::hover());
        let left_w = ((w - GAP) * 0.58).floor();
        let left = Rect::from_min_size(area.min, Vec2::new(left_w, GROUP_H));
        let right = Rect::from_min_max(Pos2::new(left.right() + GAP, area.top()), area.max);

        // Chores
        let right_txt = if d.farm_todo_count > 0 {
            format!("{} {} {}", i18n::localize_str("共"), d.farm_todo_count, i18n::localize_str("件"))
        } else {
            i18n::localize_str("都做完了").into_owned()
        };
        let inner = group_card(ui.painter(), left, PixelIcon::Parsnip, "今日待办", &right_txt);
        let cells_r = Rect::from_min_size(inner.min, Vec2::new(inner.width(), 62.0));
        let stats: [(&str, i32, String); 5] = [
            ("可收作物", raw.farm_crops_ready + raw.greenhouse_crops_ready, format!("{} {}", i18n::localize_str("温室"), raw.greenhouse_crops_ready)),
            ("待浇水", raw.farm_crops_need_water, format!("{} {}", i18n::localize_str("共种"), raw.farm_crops_total)),
            ("机器可收", raw.machines_ready, format!("{} {}", i18n::localize_str("运转中"), raw.machines_working)),
            ("未抚摸", raw.animals_unpetted, format!("{} {}", i18n::localize_str("动物"), raw.animals_total)),
            ("动物产品", raw.animals_produce_ready, i18n::localize_str("可收集").into_owned()),
        ];
        for (k, cr) in split_cols(cells_r, stats.len(), 5.0).into_iter().enumerate() {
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
        let g = p.layout(reminders, egui::FontId::proportional(12.5), INK_PRIMARY, rem_r.width());
        p.galley(rem_r.left_top() + Vec2::new(0.0, 18.0), g, INK_PRIMARY);

        // Farmer
        let right_txt = format!("{} {}", i18n::localize_str("矿井最深"), raw.deepest_mine_level);
        let inner = group_card(ui.painter(), right, PixelIcon::Heart, "农夫", &right_txt);
        let p = ui.painter();
        let bar_w = inner.width() - 92.0;
        for (k, (lbl, v, max, col)) in [
            ("体力", raw.stamina, raw.max_stamina, JUNIMO_GREEN),
            ("生命", raw.health, raw.max_health, BERRY_WARN),
        ]
        .into_iter()
        .enumerate()
        {
            let y = inner.top() + 2.0 + k as f32 * 17.0;
            text(p, Pos2::new(inner.left(), y + 6.0), Align2::LEFT_CENTER, &i18n::localize_str(lbl), 11.5, INK_MUTED, false, None);
            let ratio = if max > 0 { v as f32 / max as f32 } else { 0.0 };
            mini_bar(p, Rect::from_min_size(Pos2::new(inner.left() + 30.0, y + 1.0), Vec2::new(bar_w, 10.0)), ratio, col, PARCHMENT_DIM);
            text(p, Pos2::new(inner.right(), y + 6.0), Align2::RIGHT_CENTER, &format!("{v}/{max}"), 11.5, INK_PRIMARY, false, None);
        }
        // Skills: 10 pips each
        let skills = [
            ("耕种", raw.farming_level),
            ("采矿", raw.mining_level),
            ("采集", raw.foraging_level),
            ("钓鱼", raw.fishing_level),
            ("战斗", raw.combat_level),
        ];
        let sk_top = inner.top() + 40.0;
        let row_h = 13.0;
        let pip_w = ((inner.width() - 30.0 - 26.0) / 10.0).clamp(5.0, 14.0).floor();
        let mut sh = PixelShapes::new();
        for (k, (lbl, lv)) in skills.iter().enumerate() {
            let y = sk_top + k as f32 * row_h;
            text(p, Pos2::new(inner.left(), y + 5.0), Align2::LEFT_CENTER, &i18n::localize_str(lbl), 11.0, INK_MUTED, false, None);
            for i in 0..10 {
                let x = inner.left() + 30.0 + i as f32 * pip_w;
                let on = (i as i64) < *lv;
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
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for (idx, lbl) in [
                (0, format!("{} {}/{}", i18n::localize_str("献祭收集包"), d.completed_bundles, d.total_bundles)),
                (1, format!("{} {}", i18n::localize_str("村民好感"), d.npcs_sorted.len())),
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
            1 => self.farm_npcs(ui, d),
            _ => farm_quests(ui, raw),
        }
    }

    fn farm_bundles(&mut self, ui: &mut egui::Ui, raw: &RawGameState, d: &DerivedDashboard) {
        ui.horizontal(|ui| {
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

    fn farm_npcs(&mut self, ui: &mut egui::Ui, d: &DerivedDashboard) {
        ui.horizontal_wrapped(|ui| {
            pixel_search_box(ui, &mut self.dashboard_npc_search, "搜索村民名字或位置…", 220.0);
            ui.add_space(8.0);
            if toggle_switch(ui, self.dashboard_only_untalked_npcs).clicked() {
                self.dashboard_only_untalked_npcs = !self.dashboard_only_untalked_npcs;
            }
            ui.label(RichText::new(i18n::localize_str("只看今天没聊过的")).size(12.5).color(INK_PRIMARY));
            ui.add_space(8.0);
            pixel_badge(ui, &format!("{} {}", i18n::localize_str("满心"), d.npc_maxed_hearts), JUNIMO_SOFT, JUNIMO_GREEN);
            pixel_badge(ui, &format!("{} {}", i18n::localize_str("今日已聊"), d.npc_talked_today), HONEY_SOFT, WOOD_DARK);
            pixel_badge(ui, &format!("{} {}", i18n::localize_str("今日已送礼"), d.npc_gifted_today), HONEY_SOFT, WOOD_DARK);
        });
        ui.add_space(8.0);
        let q = self.dashboard_npc_search.trim().to_lowercase();
        let list: Vec<&RawNpcInfo> = d
            .npcs_sorted
            .iter()
            .filter(|n| !(self.dashboard_only_untalked_npcs && n.talked_today))
            .filter(|n| {
                q.is_empty()
                    || n.display_name.to_lowercase().contains(&q)
                    || n.name.to_lowercase().contains(&q)
                    || n.location.to_lowercase().contains(&q)
            })
            .collect();
        if list.is_empty() {
            ui.label(RichText::new(i18n::localize_str("没有符合条件的村民。")).size(13.0).color(INK_MUTED));
            return;
        }
        let w = ui.available_width();
        let ncols = ((w / 230.0).floor() as usize).clamp(1, 4);
        let cw = ((w - GAP * (ncols as f32 - 1.0)) / ncols as f32).floor();
        let ch = 66.0;
        for row in list.chunks(ncols) {
            let (area, _) = ui.allocate_exact_size(Vec2::new(w, ch), Sense::hover());
            for (k, npc) in row.iter().enumerate() {
                let r = Rect::from_min_size(Pos2::new(area.left() + k as f32 * (cw + GAP), area.top()), Vec2::new(cw, ch));
                npc_card(ui, r, npc);
            }
            ui.add_space(GAP);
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
        ui.horizontal(|ui| {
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

fn npc_card(ui: &mut egui::Ui, r: Rect, npc: &RawNpcInfo) {
    let fill = if npc.is_birthday_today { Color32::from_rgb(252, 240, 206) } else { PARCHMENT_CARD };
    let body = cell_bg(ui.painter(), r, fill, false);
    let p = ui.painter();
    let x = body.left() + 10.0;
    paint_pixel_icon_at(p, PixelIcon::Heart, Pos2::new(x, body.top() + 8.0), 1.5);
    text(p, Pos2::new(x + 22.0, body.top() + 15.0), Align2::LEFT_CENTER, &npc.display_name, 14.0, INK_PRIMARY, true, None);
    let maxed = npc.max_hearts > 0 && npc.hearts >= npc.max_hearts;
    let tag = if npc.is_birthday_today {
        Some((i18n::localize_str("今日生日"), GOLD_LO))
    } else if !npc.talked_today {
        Some((i18n::localize_str("还没聊"), BERRY_WARN))
    } else {
        None
    };
    if let Some((t, c)) = tag {
        text(p, Pos2::new(body.right() - 10.0, body.top() + 15.0), Align2::RIGHT_CENTER, &t, 11.5, c, true, None);
    }
    let ratio = if npc.max_hearts > 0 { npc.hearts as f32 / npc.max_hearts as f32 } else { 0.0 };
    let bar = Rect::from_min_size(Pos2::new(x, body.top() + 29.0), Vec2::new(body.width() - 70.0, 8.0));
    mini_bar(p, bar, ratio, if maxed { JUNIMO_GREEN } else { BERRY_WARN }, PARCHMENT_DIM);
    text(p, Pos2::new(body.right() - 10.0, bar.center().y), Align2::RIGHT_CENTER, &format!("{}/{} {}", npc.hearts, npc.max_hearts, i18n::localize_str("心")), 11.5, INK_PRIMARY, false, None);
    let loc = if npc.location.is_empty() { i18n::localize_str("位置未知").into_owned() } else { npc.location.clone() };
    let line = format!("{} {}/2 · {loc}", i18n::localize_str("本周礼物"), npc.gifts_this_week);
    let line = crate::theme::truncate_ellipsis(&line, ((body.width() - 20.0) / 6.4) as usize);
    text(p, Pos2::new(x, body.bottom() - 11.0), Align2::LEFT_CENTER, &line, 11.0, INK_MUTED, false, None);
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
                ui.horizontal(|ui| {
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
