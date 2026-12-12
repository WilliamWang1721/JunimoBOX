//! 「此刻可做 & 购物清单」顾问面板 UI：
//! - `render_right_now_panel`: 此刻可钓（支持伴生 Mod 实时同步 + 离线手动模拟）与作物种植倒计时。
//! - `render_shopping_list_panel`: 社区中心献祭 + 完美度合并去重购物清单（支持分组、限时预警与勾选持久化）。

use crate::checkup::CheckupReport;
use crate::pixel_icons::{draw_pixel_icon, PixelIcon};
use crate::right_now::{
    compute_crop_countdowns, format_game_time, format_game_time_en, query_fish_right_now, CropCountdownQuery,
    FishFilterQuery, GameSeason, PlantUrgency, WeatherReq,
};
use crate::shopping_list::{
    build_shopping_list, group_shopping_items, load_checked_keys, save_checked_keys,
    AcquireMethod, ShoppingGroupBy, ShoppingItem, ShoppingListState,
};
use crate::theme::{
    pixel_badge, pixel_bold_label, pixel_checkbox, pixel_chip_button,
    pixel_progress_bar, pixel_search_box, stardew_card, stardew_panel, toggle_switch,
    PixelBtnStyle, BERRY_SOFT, BERRY_WARN, GOLD_COIN, GOLD_LO, HONEY_SOFT, INK_MUTED, INK_PRIMARY,
    JUNIMO_GREEN, JUNIMO_SOFT, PARCHMENT_BG, PARCHMENT_CARD, PARCHMENT_DIM, WOOD_MID, WOOD_OUTLINE,
};
use egui::{Color32, RichText, ScrollArea, Slider, Ui};
use std::path::Path;

/// 顾问面板状态（挂在 `JunimoApp` 上即可跨帧保留筛选与离线模拟参数）。
#[derive(Debug, Clone)]
pub struct AdvisorPanelState {
    /// 0 = 此刻可钓, 1 = 作物倒计时
    pub right_now_sub_tab: usize,
    /// 有伴生 Mod 实时快照时是否自动同步季节/日期/时间/天气
    pub follow_live: bool,
    pub season: GameSeason,
    pub day_of_month: u32,
    pub time_of_day: u32,
    pub weather: WeatherReq,
    pub location_keyword: String,
    pub only_uncaught_fish: bool,
    pub only_bundle_fish: bool,
    /// 生长激素加速百分比：0 / 10 / 25 / 33
    pub speed_gro_pct: u32,
    /// 耕种 10 级「农业学家」职业 (+10% 生长速度)
    pub agriculturist: bool,
    pub hide_too_late_crops: bool,
    /// 献祭 / 完美度购物清单状态
    pub shopping: ShoppingListState,
    /// 内部缓存指纹：(季节, 存档修改时间, 社区中心完成标志, 已钓鱼数)
    last_shopping_sig: Option<(GameSeason, u64, bool, usize)>,
}

impl Default for AdvisorPanelState {
    fn default() -> Self {
        Self {
            right_now_sub_tab: 0,
            follow_live: true,
            season: GameSeason::Spring,
            day_of_month: 1,
            time_of_day: 900,
            weather: WeatherReq::Sunny,
            location_keyword: String::new(),
            only_uncaught_fish: false,
            only_bundle_fish: false,
            speed_gro_pct: 0,
            agriculturist: false,
            hide_too_late_crops: false,
            shopping: ShoppingListState::default(),
            last_shopping_sig: None,
        }
    }
}

/// 渲染「此刻可做」面板（此刻可钓 + 作物种植倒计时）。
#[allow(clippy::too_many_arguments)]
pub fn render_right_now_panel(
    ui: &mut Ui,
    state: &mut AdvisorPanelState,
    live_season: Option<&str>,
    live_day: Option<u32>,
    live_time: Option<u32>,
    live_weather: Option<&str>,
    caught_fish_ids: &[String],
    missing_bundles: &[String],
) {
    let has_live = live_season.is_some()
        || live_day.is_some()
        || live_time.is_some()
        || live_weather.is_some();

    if has_live && state.follow_live {
        if let Some(s) = live_season.and_then(GameSeason::from_str_loose) {
            state.season = s;
        }
        if let Some(d) = live_day {
            state.day_of_month = d.clamp(1, 28);
        }
        if let Some(t) = live_time {
            state.time_of_day = t.clamp(600, 2600);
        }
        if let Some(w) = live_weather {
            state.weather = WeatherReq::from_live_str(w);
        }
    }

    // 顶部情境控制栏：实时同步 / 离线模拟
    stardew_panel(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            draw_pixel_icon(ui, PixelIcon::Calendar, 2.0);
            pixel_bold_label(ui, "当前游戏情境", 15.0, INK_PRIMARY);
            ui.add_space(6.0);
            if has_live {
                let lbl = if state.follow_live {
                    "实时同步: 开"
                } else {
                    "手动模拟中"
                };
                let style = if state.follow_live {
                    PixelBtnStyle::Green
                } else {
                    PixelBtnStyle::Gold
                };
                if pixel_chip_button(ui, lbl, style)
                    .on_hover_text(crate::i18n::localize_str("切换伴生 Mod 实时同步或手动模拟推演").as_ref())
                    .clicked()
                {
                    state.follow_live = !state.follow_live;
                }
            } else {
                pixel_badge(ui, "离线模拟模式（可自由调整）", HONEY_SOFT, GOLD_LO);
            }
        });

        ui.add_space(6.0);
        let editable = !has_live || !state.follow_live;

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(RichText::new(crate::i18n::localize_str("季节:").as_ref()).size(12.5).color(INK_MUTED));
            for s in GameSeason::ALL {
                let selected = state.season == s;
                let style = if selected {
                    PixelBtnStyle::Gold
                } else {
                    PixelBtnStyle::Parchment
                };
                if pixel_chip_button(ui, s.label_zh(), style).clicked() && editable {
                    state.season = s;
                }
            }

            ui.add_space(8.0);
            ui.label(RichText::new(crate::i18n::localize_str("天气:").as_ref()).size(12.5).color(INK_MUTED));
            for w in WeatherReq::ALL {
                let selected = state.weather == w;
                let style = if selected {
                    PixelBtnStyle::Gold
                } else {
                    PixelBtnStyle::Parchment
                };
                if pixel_chip_button(ui, w.label_zh(), style).clicked() && editable {
                    state.weather = w;
                }
            }
        });

        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.label(
                RichText::new(if crate::i18n::active_lang().is_chinese() { format!("日期: 第 {} 日", state.day_of_month) } else { format!("Day: {}", state.day_of_month) })
                    .size(12.5)
                    .color(INK_PRIMARY),
            );
            ui.add_enabled(
                editable,
                Slider::new(&mut state.day_of_month, 1..=28).show_value(false),
            );

            ui.add_space(8.0);
            ui.label(
                RichText::new(if crate::i18n::active_lang().is_chinese() { format!("时间: {}", format_game_time(state.time_of_day)) } else { format!("Time: {}", format_game_time_en(state.time_of_day)) })
                    .size(12.5)
                    .color(INK_PRIMARY),
            );
            let mut hour_step = ((state.time_of_day.clamp(600, 2600) - 600) / 100) as u32;
            let resp = ui.add_enabled(
                editable,
                Slider::new(&mut hour_step, 0..=20).show_value(false),
            );
            if resp.changed() {
                state.time_of_day = 600 + hour_step * 100;
            }
        });
    });

    ui.add_space(8.0);

    // 预先计算两类数据以便在标签页上显示实时数量
    let fish_query = FishFilterQuery {
        season: state.season,
        weather: state.weather,
        time_of_day: state.time_of_day,
        location_keyword: state.location_keyword.clone(),
        only_uncaught: state.only_uncaught_fish,
        only_bundle_needed: state.only_bundle_fish,
    };
    let fish_rows = query_fish_right_now(&fish_query, caught_fish_ids, missing_bundles);

    let crop_query = CropCountdownQuery {
        season: state.season,
        day_of_month: state.day_of_month,
        speed_gro_pct: state.speed_gro_pct,
        agriculturist: state.agriculturist,
        hide_too_late: state.hide_too_late_crops,
    };
    let crop_rows = compute_crop_countdowns(&crop_query);
    let plantable_crops = crop_rows
        .iter()
        .filter(|r| r.status != PlantUrgency::TooLate)
        .count();

    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        if state.right_now_sub_tab == 0 {
            pixel_badge(ui, &if crate::i18n::active_lang().is_chinese() { format!("当前可钓 {} 种鱼类", fish_rows.len()) } else { format!("{} fish catchable now", fish_rows.len()) }, JUNIMO_SOFT, JUNIMO_GREEN);
        } else {
            pixel_badge(ui, &if crate::i18n::active_lang().is_chinese() { format!("本季可种 {} 种作物", plantable_crops) } else { format!("{} crops plantable", plantable_crops) }, JUNIMO_SOFT, JUNIMO_GREEN);
        }
    });

    ui.add_space(8.0);

    if state.right_now_sub_tab == 0 {
        render_fish_subtab(ui, state, &fish_rows);
    } else {
        render_crop_countdown_subtab(ui, state, &crop_rows);
    }
}

fn render_fish_subtab(
    ui: &mut Ui,
    state: &mut AdvisorPanelState,
    fish_rows: &[crate::right_now::FishRightNowRow],
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        pixel_search_box(
            ui,
            &mut state.location_keyword,
            "按地点或鱼名筛选（如 海洋 / 河流 / 矿井 / 姜岛）…",
            260.0,
        );
        if toggle_switch(ui, state.only_uncaught_fish).clicked() {
            state.only_uncaught_fish = !state.only_uncaught_fish;
        }
        ui.label(RichText::new(crate::i18n::localize_str("仅看未钓图鉴").as_ref()).size(12.5).color(INK_PRIMARY));

        if toggle_switch(ui, state.only_bundle_fish).clicked() {
            state.only_bundle_fish = !state.only_bundle_fish;
        }
        ui.label(RichText::new(crate::i18n::localize_str("仅看献祭急需").as_ref()).size(12.5).color(INK_PRIMARY));
    });

    ui.add_space(8.0);

    if fish_rows.is_empty() {
        stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
            ui.label(
                RichText::new(crate::i18n::localize_str("当前筛选条件下没有可钓鱼类，可以尝试放宽地点或天气条件。").as_ref())
                    .size(13.0)
                    .color(INK_MUTED),
            );
        });
        return;
    }

    ScrollArea::vertical()
        .id_salt("advisor_fish_right_now_scroll")
        .show(ui, |ui| {
            for row in fish_rows {
                let fill = if row.closing_soon {
                    BERRY_SOFT
                } else if row.needed_for_bundle {
                    HONEY_SOFT
                } else if row.is_caught {
                    PARCHMENT_BG
                } else {
                    PARCHMENT_CARD
                };
                let border = if row.closing_soon {
                    BERRY_WARN
                } else if row.fish.is_legendary {
                    GOLD_COIN
                } else {
                    WOOD_OUTLINE
                };

                stardew_card(ui, fill, border, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_bold_label(ui, row.fish.name_zh, 14.5, INK_PRIMARY);
                        ui.label(
                            RichText::new(row.fish.name_en)
                                .size(11.5)
                                .color(INK_MUTED),
                        );
                        if row.fish.is_legendary {
                            pixel_badge(ui, "鱼王", GOLD_COIN, INK_PRIMARY);
                        }
                        if row.needed_for_bundle {
                            let label = row
                                .fish
                                .bundle_zh
                                .map(|b| if crate::i18n::active_lang().is_chinese() { format!("献祭: {b}") } else { format!("Bundle: {b}") })
                                .unwrap_or_else(|| "献祭急需".to_string());
                            pixel_badge(ui, &label, HONEY_SOFT, GOLD_LO);
                        }
                        if row.closing_soon {
                            pixel_badge(ui, "即将收口！", BERRY_WARN, Color32::WHITE);
                        }
                        if row.is_caught {
                            pixel_badge(ui, "✓ 已图鉴", JUNIMO_SOFT, JUNIMO_GREEN);
                        } else {
                            pixel_badge(ui, "未钓获", PARCHMENT_DIM, INK_PRIMARY);
                        }
                    });
                    ui.add_space(3.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(if crate::i18n::active_lang().is_chinese() {
                                format!(
                                    "地点: {}  ·  时间: {}-{}  ·  天气: {}  ·  难度: {}",
                                    row.fish.locations_zh,
                                    format_game_time(row.fish.time_start),
                                    format_game_time(row.fish.time_end),
                                    row.fish.weather.label_zh(),
                                    row.fish.difficulty
                                )
                            } else {
                                format!(
                                    "Location: {}  ·  Time: {}-{}  ·  Weather: {}  ·  Diff: {}",
                                    row.fish.locations_en,
                                    format_game_time_en(row.fish.time_start),
                                    format_game_time_en(row.fish.time_end),
                                    row.fish.weather.label_en(),
                                    row.fish.difficulty
                                )
                            })
                            .size(12.0)
                            .color(INK_MUTED),
                        );
                    });
                });
                ui.add_space(5.0);
            }
        });
}

fn render_crop_countdown_subtab(
    ui: &mut Ui,
    state: &mut AdvisorPanelState,
    crop_rows: &[crate::right_now::CropCountdownRow],
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new(crate::i18n::localize_str("肥料加速:").as_ref()).size(12.5).color(INK_MUTED));
        for (pct, lbl) in [
            (0u32, "无肥料"),
            (10, "生长激素 -10%"),
            (25, "高级激素 -25%"),
            (33, "顶级激素 -33%"),
        ] {
            let st = if state.speed_gro_pct == pct {
                PixelBtnStyle::Gold
            } else {
                PixelBtnStyle::Parchment
            };
            if pixel_chip_button(ui, lbl, st).clicked() {
                state.speed_gro_pct = pct;
            }
        }
        ui.add_space(6.0);
        if toggle_switch(ui, state.agriculturist).clicked() {
            state.agriculturist = !state.agriculturist;
        }
        ui.label(RichText::new(crate::i18n::localize_str("农业学家 (+10%)").as_ref()).size(12.5).color(INK_PRIMARY));

        if toggle_switch(ui, state.hide_too_late_crops).clicked() {
            state.hide_too_late_crops = !state.hide_too_late_crops;
        }
        ui.label(RichText::new(crate::i18n::localize_str("隐藏来不及的作物").as_ref()).size(12.5).color(INK_PRIMARY));
    });

    ui.add_space(8.0);

    if crop_rows.is_empty() {
        stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
            ui.label(
                RichText::new(crate::i18n::localize_str("当前日期下已没有可来得及收获的露天作物（可考虑温室或姜岛种植）。").as_ref())
                    .size(13.0)
                    .color(INK_MUTED),
            );
        });
        return;
    }

    ScrollArea::vertical()
        .id_salt("advisor_crop_countdown_scroll")
        .show(ui, |ui| {
            for row in crop_rows {
                let (fill, border, badge_fill, badge_fg) = match row.status {
                    PlantUrgency::LastDayToday => {
                        (BERRY_SOFT, BERRY_WARN, BERRY_WARN, Color32::WHITE)
                    }
                    PlantUrgency::UrgentSoon(_) => {
                        (HONEY_SOFT, GOLD_COIN, GOLD_COIN, INK_PRIMARY)
                    }
                    PlantUrgency::Safe => (PARCHMENT_CARD, WOOD_OUTLINE, JUNIMO_SOFT, JUNIMO_GREEN),
                    PlantUrgency::TooLate => (PARCHMENT_DIM, WOOD_MID, PARCHMENT_BG, INK_MUTED),
                };

                stardew_card(ui, fill, border, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_bold_label(ui, row.name_zh, 14.5, INK_PRIMARY);
                        ui.label(RichText::new(row.name_en).size(11.5).color(INK_MUTED));
                        pixel_badge(ui, &row.status.badge_zh(), badge_fill, badge_fg);

                        if row.harvests_possible > 0 {
                            pixel_badge(
                                ui,
                                &if crate::i18n::active_lang().is_chinese() { format!("今天种可收 {} 茬", row.harvests_possible) } else { format!("{} harvest(s) if planted today", row.harvests_possible) },
                                JUNIMO_SOFT,
                                JUNIMO_GREEN,
                            );
                            let profit_lbl = if row.est_total_profit >= 0 {
                                if crate::i18n::active_lang().is_chinese() { format!("单格净利 +{} G", row.est_total_profit) } else { format!("Net/tile +{}g", row.est_total_profit) }
                            } else {
                                if crate::i18n::active_lang().is_chinese() { format!("单格净利 {} G", row.est_total_profit) } else { format!("Net/tile {}g", row.est_total_profit) }
                            };
                            pixel_badge(ui, &profit_lbl, HONEY_SOFT, GOLD_LO);
                        }
                    });
                    ui.add_space(3.0);
                    let regrow_str = match row.regrow_days {
                        Some(r) => if crate::i18n::active_lang().is_chinese() { format!("每 {r} 天再收") } else { format!("Regrows every {r}d") },
                        None => crate::i18n::localize_str("单次收获").into_owned(),
                    };
                    let cross_note = if row.multi_season_days_left > 28u32.saturating_sub(state.day_of_month) {
                        if crate::i18n::active_lang().is_chinese() { format!("跨季剩余 {} 天", row.multi_season_days_left) } else { format!("{}d left across seasons", row.multi_season_days_left) }
                    } else {
                        if crate::i18n::active_lang().is_chinese() { format!("本季剩余 {} 天", row.multi_season_days_left) } else { format!("{}d left this season", row.multi_season_days_left) }
                    };
                    ui.label(
                        RichText::new(if crate::i18n::active_lang().is_chinese() {
                            format!(
                                "成熟: {}天 (原{}天) · {} · 最晚播种日: 第{}日 · 种子 {}G / 基础售价 {}G · {}",
                                row.effective_grow_days,
                                row.base_grow_days,
                                regrow_str,
                                row.last_plant_day,
                                row.seed_cost,
                                row.sell_price,
                                cross_note
                            )
                        } else {
                            format!(
                                "Grow: {}d (base {}d) · {} · Last plant: Day {} · Seed {}g / Base {}g · {}",
                                row.effective_grow_days,
                                row.base_grow_days,
                                regrow_str,
                                row.last_plant_day,
                                row.seed_cost,
                                row.sell_price,
                                cross_note
                            )
                        })
                        .size(12.0)
                        .color(INK_MUTED),
                    );
                });
                ui.add_space(5.0);
            }
        });
}

// ============================================================================
// 购物清单面板 (Bundle & Perfection Shopping List)
// ============================================================================

/// 渲染「献祭 / 完美度 购物清单」面板，自动合并去重并持久化勾选状态。
pub fn render_shopping_list_panel(
    ui: &mut Ui,
    state: &mut AdvisorPanelState,
    report: Option<&CheckupReport>,
    current_season: GameSeason,
    caught_fish_ids: &[String],
    config_dir: &Path,
) {
    if !state.shopping.loaded_from_disk {
        state.shopping.checked_keys = load_checked_keys(config_dir);
        state.shopping.loaded_from_disk = true;
    }

    let sig = (
        current_season,
        report.map(|r| r.file_mtime_secs).unwrap_or(0),
        report.map(|r| r.community_center_complete).unwrap_or(false),
        caught_fish_ids.len(),
    );
    if state.last_shopping_sig != Some(sig) || state.shopping.items.is_empty() {
        state.shopping.items = build_shopping_list(
            report,
            current_season,
            caught_fish_ids,
            &state.shopping.checked_keys,
        );
        state.last_shopping_sig = Some(sig);
    }

    let total_count = state.shopping.items.len();
    let checked_count = state.shopping.items.iter().filter(|i| i.checked).count();
    let urgent_count = state
        .shopping
        .items
        .iter()
        .filter(|i| !i.checked && i.miss_this_season_wait_year)
        .count();

    // 顶部总览面板
    stardew_panel(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            draw_pixel_icon(ui, PixelIcon::Scroll, 2.0);
            pixel_bold_label(ui, "献祭 & 完美度购物清单", 15.0, INK_PRIMARY);
            pixel_badge(
                ui,
                &if crate::i18n::active_lang().is_chinese() { format!("当前季节: {}", current_season.label_zh()) } else { format!("Season: {}", current_season.label_en()) },
                HONEY_SOFT,
                GOLD_LO,
            );
            if urgent_count > 0 {
                pixel_badge(
                    ui,
                    &if crate::i18n::active_lang().is_chinese() { format!("错过本季等一年: {urgent_count} 项") } else { format!("Miss-season urgent: {urgent_count}") },
                    BERRY_WARN,
                    Color32::WHITE,
                );
            }
            if pixel_chip_button(ui, "刷新清单", PixelBtnStyle::Parchment).clicked() {
                state.shopping.items = build_shopping_list(
                    report,
                    current_season,
                    caught_fish_ids,
                    &state.shopping.checked_keys,
                );
            }
        });
        ui.add_space(6.0);
        let ratio = if total_count == 0 {
            1.0
        } else {
            checked_count as f32 / total_count as f32
        };
        pixel_progress_bar(
            ui,
            ratio,
            &if crate::i18n::active_lang().is_chinese() { format!("已完成勾选 {checked_count} / {total_count} 项") } else { format!("Checked {checked_count} / {total_count}") },
            JUNIMO_GREEN,
        );
    });

    ui.add_space(8.0);

    // 筛选与分组控制栏
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        pixel_search_box(
            ui,
            &mut state.shopping.search,
            "搜索物品名、用途或获取提示…",
            220.0,
        );
        for grp in [ShoppingGroupBy::Season, ShoppingGroupBy::AcquireMethod] {
            let st = if state.shopping.group_by == grp {
                PixelBtnStyle::Green
            } else {
                PixelBtnStyle::Parchment
            };
            if pixel_chip_button(ui, grp.label_zh(), st).clicked() {
                state.shopping.group_by = grp;
            }
        }
    });

    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.label(RichText::new(crate::i18n::localize_str("季节筛选:").as_ref()).size(12.5).color(INK_MUTED));
        if pixel_chip_button(
            ui,
            "全部",
            if state.shopping.filter_season.is_none() {
                PixelBtnStyle::Gold
            } else {
                PixelBtnStyle::Parchment
            },
        )
        .clicked()
        {
            state.shopping.filter_season = None;
        }
        for s in GameSeason::ALL {
            let sel = state.shopping.filter_season == Some(s);
            if pixel_chip_button(
                ui,
                s.label_zh(),
                if sel {
                    PixelBtnStyle::Gold
                } else {
                    PixelBtnStyle::Parchment
                },
            )
            .clicked()
            {
                state.shopping.filter_season = Some(s);
            }
        }

        ui.add_space(6.0);
        if toggle_switch(ui, state.shopping.only_miss_wait_year).clicked() {
            state.shopping.only_miss_wait_year = !state.shopping.only_miss_wait_year;
        }
        ui.label(RichText::new(crate::i18n::localize_str("只看错过等一年").as_ref()).size(12.5).color(BERRY_WARN));

        if toggle_switch(ui, state.shopping.hide_checked).clicked() {
            state.shopping.hide_checked = !state.shopping.hide_checked;
        }
        ui.label(RichText::new(crate::i18n::localize_str("隐藏已勾选").as_ref()).size(12.5).color(INK_PRIMARY));
    });

    ui.add_space(8.0);

    // 过滤
    let kw = state.shopping.search.trim().to_ascii_lowercase();
    let filtered: Vec<ShoppingItem> = state
        .shopping
        .items
        .iter()
        .filter(|it| {
            if state.shopping.hide_checked && it.checked {
                return false;
            }
            if state.shopping.only_miss_wait_year && !it.miss_this_season_wait_year {
                return false;
            }
            if let Some(fs) = state.shopping.filter_season {
                if !it.seasons.contains(&fs) {
                    return false;
                }
            }
            if !kw.is_empty() {
                let hit = it.name_zh.to_ascii_lowercase().contains(&kw)
                    || it.name_en.to_ascii_lowercase().contains(&kw)
                    || it.hint_zh.to_ascii_lowercase().contains(&kw)
                    || it
                        .reasons
                        .iter()
                        .any(|r| r.to_ascii_lowercase().contains(&kw));
                if !hit {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect();

    if filtered.is_empty() {
        stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
            ui.label(
                RichText::new(crate::i18n::localize_str("当前筛选条件下没有待办物品。").as_ref())
                    .size(13.0)
                    .color(INK_MUTED),
            );
        });
        return;
    }

    let groups = group_shopping_items(&filtered, state.shopping.group_by);
    let mut toggled_keys: Vec<(String, bool)> = Vec::new();

    ScrollArea::vertical()
        .id_salt("advisor_shopping_list_scroll")
        .show(ui, |ui| {
            for (group_title, bucket) in &groups {
                let done_in_group = bucket.iter().filter(|i| i.checked).count();
                ui.horizontal(|ui| {
                    pixel_bold_label(
                        ui,
                        &format!("{}  ({done_in_group}/{})", crate::i18n::localize_str(&group_title), bucket.len()),
                        14.0,
                        WOOD_MID,
                    );
                });
                ui.add_space(4.0);

                for item in bucket {
                    let fill = if item.checked {
                        PARCHMENT_DIM
                    } else if item.miss_this_season_wait_year {
                        BERRY_SOFT
                    } else {
                        PARCHMENT_CARD
                    };
                    let border = if item.miss_this_season_wait_year && !item.checked {
                        BERRY_WARN
                    } else {
                        WOOD_OUTLINE
                    };

                    stardew_card(ui, fill, border, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let mut is_checked = item.checked;
                            if pixel_checkbox(ui, &mut is_checked, "").changed() {
                                toggled_keys.push((item.key.clone(), is_checked));
                            }
                            let title_col = if item.checked { INK_MUTED } else { INK_PRIMARY };
                            pixel_bold_label(ui, &item.name_zh, 14.0, title_col);
                            ui.label(RichText::new(&item.name_en).size(11.5).color(INK_MUTED));

                            pixel_badge(
                                ui,
                                item.method.label_zh(),
                                method_badge_bg(item.method),
                                INK_PRIMARY,
                            );
                            if item.miss_this_season_wait_year && !item.checked {
                                pixel_badge(ui, "错过本季等一年！", BERRY_WARN, Color32::WHITE);
                            }
                            let seasons_str = if item.seasons.len() >= 4 {
                                "四季通用".to_string()
                            } else {
                                item.seasons
                                    .iter()
                                    .map(|s| s.short_zh())
                                    .collect::<Vec<_>>()
                                    .join("/")
                            };
                            pixel_badge(ui, &seasons_str, PARCHMENT_BG, INK_MUTED);
                        });
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(if crate::i18n::active_lang().is_chinese() { format!("用途: {}", item.reasons.join("  |  ")) } else { format!("Used for: {}", item.reasons.join("  |  ")) })
                                .size(12.0)
                                .color(INK_PRIMARY),
                        );
                        ui.label(
                            RichText::new(if crate::i18n::active_lang().is_chinese() { format!("获取: {}", item.hint_zh) } else { format!("How to get: {}", item.hint_zh) })
                                .size(11.5)
                                .color(INK_MUTED),
                        );
                    });
                    ui.add_space(4.0);
                }
                ui.add_space(6.0);
            }
        });

    if !toggled_keys.is_empty() {
        for (key, new_val) in toggled_keys {
            if new_val {
                state.shopping.checked_keys.insert(key.clone());
            } else {
                state.shopping.checked_keys.remove(&key);
            }
            if let Some(it) = state.shopping.items.iter_mut().find(|i| i.key == key) {
                it.checked = new_val;
            }
        }
        save_checked_keys(config_dir, &state.shopping.checked_keys);
    }
}

fn method_badge_bg(method: AcquireMethod) -> Color32 {
    match method {
        AcquireMethod::Fishing => Color32::from_rgb(196, 228, 246),
        AcquireMethod::Farming => JUNIMO_SOFT,
        AcquireMethod::Foraging => Color32::from_rgb(228, 242, 200),
        AcquireMethod::Shop => HONEY_SOFT,
        AcquireMethod::Livestock => Color32::from_rgb(248, 226, 204),
        AcquireMethod::Mining => Color32::from_rgb(226, 218, 236),
        AcquireMethod::Crafting => Color32::from_rgb(242, 224, 188),
    }
}
