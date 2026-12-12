//! Stardew Valley 1.6 Seed Predictor UI panel (每日运势 / 晶球开箱 / 旅行货车 / 夜间事件 / 垃圾桶掉落).

use crate::pixel_icons::PixelIcon;
use crate::predictor::{
    format_stardew_date, predict_daily_schedule, predict_garbage_cans, predict_geode_matrix,
    predict_geodes, predict_night_events, predict_traveling_cart, DayPrediction, GarbageCanDay,
    GeodeKind, GeodeMatrixRow, GeodePrediction, NightEventKind, NightEventPrediction,
    TravelingCartDay,
};
use crate::theme::{
    page_header_banner, pixel_badge, pixel_bold_label, pixel_button, pixel_checkbox,
    pixel_chip_button, stardew_card, stardew_panel, PixelBtnStyle, BERRY_SOFT, BERRY_WARN,
    GOLD_COIN, GOLD_HI, GOLD_LO, HONEY_SOFT, INK_MUTED, INK_PRIMARY, JUNIMO_GREEN, JUNIMO_SOFT,
    PARCHMENT_CARD, WOOD_MID, WOOD_OUTLINE,
};
use egui::{Color32, RichText, Ui};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PredictorSubTab {
    Daily,
    Geodes,
    Cart,
    NightEvents,
    GarbageCans,
}

impl PredictorSubTab {
    pub const ALL: &'static [PredictorSubTab] = &[
        Self::Daily,
        Self::Geodes,
        Self::Cart,
        Self::NightEvents,
        Self::GarbageCans,
    ];

    pub fn label_zh(self) -> &'static str {
        match self {
            Self::Daily => "运势与矿层",
            Self::Geodes => "晶球开箱",
            Self::Cart => "旅行货车",
            Self::NightEvents => "夜间事件",
            Self::GarbageCans => "垃圾桶掉落",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PredictorCacheKey {
    game_seed: i64,
    days_played: u32,
    geodes_cracked: u32,
    selected_geode_kind: GeodeKind,
    geode_compare_all: bool,
    geode_count: u32,
    lookahead_days: u32,
    use_legacy_rng: bool,
    luck_milli: i32,
}

#[derive(Debug, Clone)]
pub struct PredictorPanelState {
    pub active_tab: PredictorSubTab,
    pub game_seed: i64,
    pub days_played: u32,
    pub geodes_cracked: u32,
    pub selected_geode_kind: GeodeKind,
    pub geode_compare_all: bool,
    pub use_legacy_rng: bool,
    pub only_rare_or_bundle: bool,
    pub lookahead_days: u32,
    pub geode_count: u32,
    pub daily_luck_override: f64,
    pub follow_live: bool,

    seed_input: String,
    cache_key: Option<PredictorCacheKey>,
    cached_daily: Vec<DayPrediction>,
    cached_geodes: Vec<GeodePrediction>,
    cached_geode_matrix: Vec<GeodeMatrixRow>,
    cached_cart: Vec<TravelingCartDay>,
    cached_night_events: Vec<NightEventPrediction>,
    cached_garbage_cans: Vec<GarbageCanDay>,
}

impl Default for PredictorPanelState {
    fn default() -> Self {
        let default_seed = 314_159_265i64;
        Self {
            active_tab: PredictorSubTab::Daily,
            game_seed: default_seed,
            days_played: 1,
            geodes_cracked: 0,
            selected_geode_kind: GeodeKind::OmniGeode,
            geode_compare_all: false,
            use_legacy_rng: false,
            only_rare_or_bundle: false,
            lookahead_days: 56,
            geode_count: 30,
            daily_luck_override: 0.0,
            follow_live: true,
            seed_input: default_seed.to_string(),
            cache_key: None,
            cached_daily: Vec::new(),
            cached_geodes: Vec::new(),
            cached_geode_matrix: Vec::new(),
            cached_cart: Vec::new(),
            cached_night_events: Vec::new(),
            cached_garbage_cans: Vec::new(),
        }
    }
}

impl PredictorPanelState {
    /// Synchronizes seed, days played, and geodes cracked from a live or loaded save.
    pub fn sync_from_live(
        &mut self,
        live_seed: Option<i64>,
        live_days_played: Option<u32>,
        live_geodes_cracked: Option<u32>,
    ) {
        if let Some(seed) = live_seed {
            self.game_seed = seed;
            self.seed_input = seed.to_string();
        }
        if let Some(days) = live_days_played {
            self.days_played = days.max(1);
        }
        if let Some(cracked) = live_geodes_cracked {
            self.geodes_cracked = cracked;
        }
        self.invalidate_cache();
    }

    pub fn invalidate_cache(&mut self) {
        self.cache_key = None;
    }

    fn current_cache_key(&self) -> PredictorCacheKey {
        PredictorCacheKey {
            game_seed: self.game_seed,
            days_played: self.days_played.max(1),
            geodes_cracked: self.geodes_cracked,
            selected_geode_kind: self.selected_geode_kind,
            geode_compare_all: self.geode_compare_all,
            geode_count: self.geode_count.clamp(1, 200),
            lookahead_days: self.lookahead_days.clamp(7, 448),
            use_legacy_rng: self.use_legacy_rng,
            luck_milli: (self.daily_luck_override * 1000.0).round() as i32,
        }
    }

    fn ensure_cache(&mut self) {
        let key = self.current_cache_key();
        if self.cache_key.as_ref() == Some(&key) {
            return;
        }
        self.cached_daily = predict_daily_schedule(
            key.game_seed,
            key.days_played,
            key.lookahead_days.min(112) as usize,
            key.use_legacy_rng,
        );
        if key.geode_compare_all {
            self.cached_geode_matrix = predict_geode_matrix(
                key.game_seed,
                key.geodes_cracked,
                key.geode_count,
                key.use_legacy_rng,
            );
        } else {
            self.cached_geodes = predict_geodes(
                key.game_seed,
                key.geodes_cracked,
                key.geode_count,
                key.selected_geode_kind,
                key.use_legacy_rng,
            );
        }
        self.cached_cart = predict_traveling_cart(
            key.game_seed,
            key.days_played,
            key.lookahead_days.max(56),
            key.use_legacy_rng,
        );
        self.cached_night_events = predict_night_events(
            key.game_seed,
            key.days_played,
            key.lookahead_days.max(112),
            key.use_legacy_rng,
        );
        self.cached_garbage_cans = predict_garbage_cans(
            key.game_seed,
            key.days_played,
            key.lookahead_days.min(56),
            self.daily_luck_override,
            key.use_legacy_rng,
        );
        self.cache_key = Some(key);
    }
}

/// Renders the Stardew-styled tabbed Seed Predictor UI panel.
pub fn render_predictor_panel(
    ui: &mut Ui,
    state: &mut PredictorPanelState,
    live_seed: Option<i64>,
    live_days_played: Option<u32>,
    live_geodes_cracked: Option<u32>,
) {
    let has_live = live_seed.is_some() || live_days_played.is_some() || live_geodes_cracked.is_some();

    if has_live && state.follow_live {
        let mut changed = false;
        if let Some(seed) = live_seed {
            if state.game_seed != seed {
                state.game_seed = seed;
                state.seed_input = seed.to_string();
                changed = true;
            }
        }
        if let Some(days) = live_days_played {
            let d = days.max(1);
            if state.days_played != d {
                state.days_played = d;
                changed = true;
            }
        }
        if let Some(cracked) = live_geodes_cracked {
            if state.geodes_cracked != cracked {
                state.geodes_cracked = cracked;
                changed = true;
            }
        }
        if changed {
            state.invalidate_cache();
        }
    }

    page_header_banner(
        ui,
        PixelIcon::Sparkle,
        "运势与种子预测",
        "自动同步当前存档 · 每日运势与矿层预报 · 晶球开箱 · 旅行货车 · 夜间事件 · 垃圾桶",
        |ui| {
            if has_live {
                let (lbl, btn_style) = if state.follow_live {
                    ("已同步当前存档", PixelBtnStyle::Green)
                } else {
                    ("恢复同步存档", PixelBtnStyle::Gold)
                };
                if pixel_button(ui, lbl, btn_style).clicked() {
                    state.follow_live = true;
                    state.sync_from_live(live_seed, live_days_played, live_geodes_cracked);
                }
            } else {
                pixel_badge(ui, "离线推演模式", HONEY_SOFT, GOLD_LO);
            }
        },
    );

    // Parameter control bar
    stardew_panel(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.label(RichText::new(crate::i18n::localize_str("游戏种子:").as_ref()).size(13.5).color(INK_MUTED));
            let seed_edit = ui.add(
                egui::TextEdit::singleline(&mut state.seed_input)
                    .desired_width(120.0)
                    .hint_text("uniqueIDForThisGame"),
            );
            if seed_edit.changed() {
                if let Ok(parsed) = state.seed_input.trim().parse::<i64>() {
                    state.game_seed = parsed;
                    state.follow_live = false;
                    state.invalidate_cache();
                }
            }

            ui.label(RichText::new(crate::i18n::localize_str("已游玩天数:").as_ref()).size(13.5).color(INK_MUTED));
            if ui
                .add(
                    egui::DragValue::new(&mut state.days_played)
                        .range(1..=11200)
                        .speed(1.0),
                )
                .changed()
            {
                state.follow_live = false;
                state.invalidate_cache();
            }

            let (_, _, _, date_label) = format_stardew_date(state.days_played);
            pixel_badge(ui, &date_label, HONEY_SOFT, INK_PRIMARY);

            ui.label(RichText::new(crate::i18n::localize_str("已敲晶球:").as_ref()).size(13.5).color(INK_MUTED));
            if ui
                .add(
                    egui::DragValue::new(&mut state.geodes_cracked)
                        .range(0..=99999)
                        .speed(1.0),
                )
                .changed()
            {
                state.follow_live = false;
                state.invalidate_cache();
            }

            if pixel_checkbox(ui, &mut state.use_legacy_rng, "旧版 RNG (1.5)").changed() {
                state.invalidate_cache();
            }
            pixel_checkbox(ui, &mut state.only_rare_or_bundle, "仅显示稀有/献祭");
        });

        ui.add_space(8.0);

        // Sub-tab navigation bar
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            for &tab in PredictorSubTab::ALL {
                let active = state.active_tab == tab;
                let style = if active {
                    PixelBtnStyle::Green
                } else {
                    PixelBtnStyle::Parchment
                };
                if pixel_chip_button(ui, tab.label_zh(), style).clicked() {
                    state.active_tab = tab;
                }
            }
        });
    });

    ui.add_space(6.0);
    state.ensure_cache();

    egui::ScrollArea::vertical()
        .id_salt(("predictor_panel_scroll", state.active_tab))
        .auto_shrink([false, false])
        .show(ui, |ui| match state.active_tab {
            PredictorSubTab::Daily => render_daily_tab(ui, state),
            PredictorSubTab::Geodes => render_geodes_tab(ui, state),
            PredictorSubTab::Cart => render_cart_tab(ui, state),
            PredictorSubTab::NightEvents => render_night_events_tab(ui, state),
            PredictorSubTab::GarbageCans => render_garbage_cans_tab(ui, state),
        });
}

fn render_daily_tab(ui: &mut Ui, state: &mut PredictorPanelState) {
    stardew_panel(ui, |ui| {
        ui.horizontal(|ui| {
            pixel_bold_label(ui, "未来每日运势与矿洞特殊层预测", 15.5, INK_PRIMARY);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::DragValue::new(&mut state.lookahead_days)
                            .range(7..=112)
                            .suffix(crate::i18n::localize_str(" 天").as_ref()),
                    )
                    .changed()
                {
                    state.invalidate_cache();
                }
                ui.label(RichText::new(crate::i18n::localize_str("预测范围:").as_ref()).size(13.0).color(INK_MUTED));
            });
        });
        ui.add_space(6.0);

        egui::Grid::new("predictor_daily_grid")
            .striped(true)
            .spacing([12.0, 6.0])
            .min_col_width(60.0)
            .show(ui, |ui| {
                for header in ["日期", "星期", "运势", "评价", "蘑菇层", "怪物层", "备注"] {
                    pixel_bold_label(ui, header, 13.0, INK_MUTED);
                }
                ui.end_row();

                for day in &state.cached_daily {
                    if state.only_rare_or_bundle
                        && day.luck_tier < 4
                        && !day.traveling_cart
                        && day.mushroom_floors.is_empty()
                    {
                        continue;
                    }
                    ui.label(
                        RichText::new(if crate::i18n::active_lang().is_chinese() { format!("第{}年 {} 第{}日", day.year, day.season_cn, day.day) } else { format!("Y{} {} D{}", day.year, match day.season_cn { "春" => "Spring", "夏" => "Summer", "秋" => "Fall", _ => "Winter" }, day.day) })
                            .size(13.0)
                            .color(INK_PRIMARY),
                    );
                    ui.label(RichText::new(day.weekday_cn).size(13.0).color(INK_MUTED));

                    let pct = format!("{:+.1}%", day.daily_luck * 100.0);
                    let (badge_bg, badge_fg) = match day.luck_tier {
                        4 => (GOLD_HI, INK_PRIMARY),
                        3 => (JUNIMO_SOFT, INK_PRIMARY),
                        1 => (BERRY_SOFT, BERRY_WARN),
                        0 => (BERRY_WARN, Color32::WHITE),
                        _ => (PARCHMENT_CARD, INK_PRIMARY),
                    };
                    pixel_badge(ui, &pct, badge_bg, badge_fg);

                    ui.label(RichText::new(day.luck_label).size(12.5).color(INK_PRIMARY));

                    let mush = if day.mushroom_floors.is_empty() {
                        "—".to_string()
                    } else {
                        day.mushroom_floors
                            .iter()
                            .map(|f| format!("{f}F"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    ui.label(RichText::new(mush).size(12.5).color(JUNIMO_GREEN));

                    let inf = if day.infested_floors.is_empty() {
                        "—".to_string()
                    } else {
                        day.infested_floors
                            .iter()
                            .map(|f| format!("{f}F"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    };
                    ui.label(RichText::new(inf).size(12.5).color(BERRY_WARN));

                    ui.label(RichText::new(&day.special_note).size(12.5).color(INK_MUTED));
                    ui.end_row();
                }
            });
    });
}

fn render_geodes_tab(ui: &mut Ui, state: &mut PredictorPanelState) {
    stardew_panel(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            pixel_bold_label(ui, "晶球 / 神秘盒开箱序列", 15.5, INK_PRIMARY);
            ui.add_space(10.0);

            if pixel_checkbox(ui, &mut state.geode_compare_all, "全晶球对比矩阵").changed() {
                state.invalidate_cache();
            }

            if !state.geode_compare_all {
                egui::ComboBox::from_id_salt("predictor_geode_kind_combo")
                    .selected_text(format!(
                        "{} ({})",
                        state.selected_geode_kind.label_zh(),
                        state.selected_geode_kind.label_en()
                    ))
                    .show_ui(ui, |ui| {
                        for &kind in GeodeKind::ALL {
                            if ui
                                .selectable_value(
                                    &mut state.selected_geode_kind,
                                    kind,
                                    format!("{} ({})", kind.label_zh(), kind.label_en()),
                                )
                                .changed()
                            {
                                state.invalidate_cache();
                            }
                        }
                    });
            }

            ui.label(RichText::new(crate::i18n::localize_str("预测数量:").as_ref()).size(13.0).color(INK_MUTED));
            if ui
                .add(
                    egui::DragValue::new(&mut state.geode_count)
                        .range(5..=120)
                        .suffix(crate::i18n::localize_str(" 个").as_ref()),
                )
                .changed()
            {
                state.invalidate_cache();
            }
        });

        ui.add_space(8.0);

        if state.geode_compare_all {
            egui::ScrollArea::horizontal()
                .id_salt("predictor_geode_matrix_hscroll")
                .show(ui, |ui| {
                    egui::Grid::new("predictor_geode_matrix_grid")
                        .striped(true)
                        .spacing([10.0, 5.0])
                        .min_col_width(82.0)
                        .show(ui, |ui| {
                            for hdr in [
                                "序号",
                                "普通晶球",
                                "冰封晶球",
                                "岩浆晶球",
                                "万象晶球",
                                "古物宝藏",
                                "金色椰子",
                                "神秘盒",
                                "金神秘盒",
                            ] {
                                pixel_bold_label(ui, hdr, 12.5, INK_MUTED);
                            }
                            ui.end_row();

                            for row in &state.cached_geode_matrix {
                                let any_rare = row.geode.is_rare
                                    || row.frozen.is_rare
                                    || row.magma.is_rare
                                    || row.omni.is_rare
                                    || row.trove.is_rare
                                    || row.golden_coconut.is_rare
                                    || row.mystery_box.is_rare
                                    || row.golden_mystery_box.is_rare;
                                if state.only_rare_or_bundle && !any_rare {
                                    continue;
                                }
                                ui.label(
                                    RichText::new(format!("#{}", row.crack_number))
                                        .size(12.5)
                                        .color(INK_MUTED),
                                );
                                for cell in [
                                    &row.geode,
                                    &row.frozen,
                                    &row.magma,
                                    &row.omni,
                                    &row.trove,
                                    &row.golden_coconut,
                                    &row.mystery_box,
                                    &row.golden_mystery_box,
                                ] {
                                    render_geode_matrix_cell(ui, cell);
                                }
                                ui.end_row();
                            }
                        });
                });
        } else {
            egui::Grid::new("predictor_geode_single_grid")
                .striped(true)
                .spacing([14.0, 6.0])
                .min_col_width(64.0)
                .show(ui, |ui| {
                    for hdr in ["序号", "物品名称", "英文名", "数量", "分类", "稀有度"] {
                        pixel_bold_label(ui, hdr, 13.0, INK_MUTED);
                    }
                    ui.end_row();

                    for pred in &state.cached_geodes {
                        if state.only_rare_or_bundle && !pred.is_rare {
                            continue;
                        }
                        ui.label(
                            RichText::new(format!("#{}", pred.crack_number))
                                .size(13.0)
                                .color(INK_MUTED),
                        );
                        ui.label(
                            RichText::new(&pred.item_zh)
                                .size(13.5)
                                .color(if pred.is_rare { GOLD_LO } else { INK_PRIMARY }),
                        );
                        ui.label(RichText::new(&pred.item_en).size(12.5).color(INK_MUTED));
                        ui.label(
                            RichText::new(format!("×{}", pred.quantity))
                                .size(13.0)
                                .color(INK_PRIMARY),
                        );
                        ui.label(RichText::new(pred.category).size(12.5).color(INK_MUTED));
                        if pred.is_rare {
                            pixel_badge(ui, "★ 稀有", GOLD_COIN, INK_PRIMARY);
                        } else {
                            ui.label(RichText::new(crate::i18n::localize_str("普通").as_ref()).size(12.0).color(INK_MUTED));
                        }
                        ui.end_row();
                    }
                });
        }
    });
}

fn render_geode_matrix_cell(ui: &mut Ui, pred: &GeodePrediction) {
    let text = if pred.quantity > 1 {
        format!("{}×{}", pred.item_zh, pred.quantity)
    } else {
        pred.item_zh.clone()
    };
    if pred.is_rare {
        pixel_badge(ui, &text, GOLD_HI, INK_PRIMARY);
    } else {
        ui.label(RichText::new(text).size(12.0).color(INK_PRIMARY));
    }
}

fn render_cart_tab(ui: &mut Ui, state: &mut PredictorPanelState) {
    stardew_panel(ui, |ui| {
        ui.horizontal(|ui| {
            pixel_bold_label(ui, "旅行货车（猪车）具体商品预测", 15.5, INK_PRIMARY);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::DragValue::new(&mut state.lookahead_days)
                            .range(14..=224)
                            .suffix(crate::i18n::localize_str(" 天").as_ref()),
                    )
                    .changed()
                {
                    state.invalidate_cache();
                }
                ui.label(RichText::new(crate::i18n::localize_str("向后预测:").as_ref()).size(13.0).color(INK_MUTED));
            });
        });
        ui.add_space(6.0);

        for day in &state.cached_cart {
            let visible_items: Vec<_> = day
                .items
                .iter()
                .filter(|item| !state.only_rare_or_bundle || item.is_rare || item.is_bundle_relevant)
                .collect();
            if visible_items.is_empty() {
                continue;
            }

            stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
                ui.horizontal(|ui| {
                    pixel_bold_label(ui, &day.date_label, 14.5, INK_PRIMARY);
                    let badge_bg = if day.occasion == "夜市猪车" {
                        GOLD_HI
                    } else {
                        HONEY_SOFT
                    };
                    pixel_badge(ui, day.occasion, badge_bg, INK_PRIMARY);
                    ui.label(
                        RichText::new(if crate::i18n::active_lang().is_chinese() { format!("第 {} 天", day.days_played) } else { format!("Day {}", day.days_played) })
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                });
                ui.add_space(4.0);

                egui::Grid::new(("predictor_cart_day_grid", day.days_played))
                    .striped(true)
                    .spacing([12.0, 4.0])
                    .min_col_width(64.0)
                    .show(ui, |ui| {
                        for item in visible_items {
                            ui.label(
                                RichText::new(&item.item_zh)
                                    .size(13.0)
                                    .color(if item.is_rare { GOLD_LO } else { INK_PRIMARY }),
                            );
                            ui.label(RichText::new(&item.item_en).size(12.0).color(INK_MUTED));
                            ui.label(
                                RichText::new(format!("{}g", item.price))
                                    .size(12.5)
                                    .color(INK_PRIMARY),
                            );
                            ui.label(
                                RichText::new(format!("×{}", item.quantity))
                                    .size(12.5)
                                    .color(INK_MUTED),
                            );
                            ui.horizontal(|ui| {
                                if item.is_bundle_relevant {
                                    pixel_badge(ui, "献祭", JUNIMO_GREEN, Color32::WHITE);
                                }
                                if item.is_rare {
                                    pixel_badge(ui, "★ 稀有", GOLD_COIN, INK_PRIMARY);
                                }
                            });
                            ui.end_row();
                        }
                    });
            });
            ui.add_space(6.0);
        }
    });
}

fn render_night_events_tab(ui: &mut Ui, state: &mut PredictorPanelState) {
    stardew_panel(ui, |ui| {
        ui.horizontal(|ui| {
            pixel_bold_label(ui, "夜间随机事件预测（默认覆盖整年 112 天）", 15.5, INK_PRIMARY);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::DragValue::new(&mut state.lookahead_days)
                            .range(28..=448)
                            .suffix(crate::i18n::localize_str(" 天").as_ref()),
                    )
                    .changed()
                {
                    state.invalidate_cache();
                }
                ui.label(RichText::new(crate::i18n::localize_str("预测跨度:").as_ref()).size(13.0).color(INK_MUTED));
            });
        });
        ui.add_space(8.0);

        if state.cached_night_events.is_empty() {
            stardew_card(ui, PARCHMENT_CARD, WOOD_MID, |ui| {
                ui.label(
                    RichText::new(crate::i18n::localize_str("当前预测区间内没有触发夜间随机事件，可调大预测天数查看更多年份。").as_ref())
                        .size(13.0)
                        .color(INK_MUTED),
                );
            });
            return;
        }

        for ev in &state.cached_night_events {
            let (badge_fill, badge_fg) = match ev.event {
                NightEventKind::CropFairy => (JUNIMO_GREEN, Color32::WHITE),
                NightEventKind::Witch => (Color32::from_rgb(138, 72, 178), Color32::WHITE),
                NightEventKind::Meteorite => (GOLD_COIN, INK_PRIMARY),
                NightEventKind::StoneOwl => (HONEY_SOFT, INK_PRIMARY),
                NightEventKind::StrangeCapsule => (BERRY_WARN, Color32::WHITE),
            };
            stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
                ui.horizontal(|ui| {
                    pixel_badge(ui, ev.event.label_zh(), badge_fill, badge_fg);
                    pixel_bold_label(ui, &ev.date_label, 14.0, INK_PRIMARY);
                    ui.label(
                        RichText::new(if crate::i18n::active_lang().is_chinese() { format!("({}) · 第 {} 天", ev.event.label_en(), ev.days_played) } else { format!("({}) · Day {}", ev.event.label_en(), ev.days_played) })
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                });
                ui.add_space(2.0);
                ui.label(
                    RichText::new(ev.event.description_zh())
                        .size(12.5)
                        .color(INK_MUTED),
                );
            });
            ui.add_space(5.0);
        }
    });
}

fn render_garbage_cans_tab(ui: &mut Ui, state: &mut PredictorPanelState) {
    stardew_panel(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            pixel_bold_label(ui, "鹈鹕镇 8 处垃圾桶掉落预测", 15.5, INK_PRIMARY);
            ui.add_space(10.0);
            ui.label(RichText::new(crate::i18n::localize_str("假设当日运气:").as_ref()).size(13.0).color(INK_MUTED));
            if ui
                .add(
                    egui::DragValue::new(&mut state.daily_luck_override)
                        .range(-0.10..=0.10)
                        .speed(0.01)
                        .fixed_decimals(2),
                )
                .changed()
            {
                state.invalidate_cache();
            }
        });
        ui.add_space(8.0);

        let mut shown_days = 0usize;
        for day in &state.cached_garbage_cans {
            let visible: Vec<_> = day
                .drops
                .iter()
                .filter(|d| !state.only_rare_or_bundle || d.is_hat || d.is_catalogue || d.is_notable)
                .collect();
            if visible.is_empty() {
                continue;
            }
            shown_days += 1;

            stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
                ui.horizontal(|ui| {
                    pixel_bold_label(ui, &day.date_label, 14.0, INK_PRIMARY);
                    ui.label(
                        RichText::new(if crate::i18n::active_lang().is_chinese() { format!("第 {} 天 · {} 处有掉落", day.days_played, visible.len()) } else { format!("Day {} · {} drop(s)", day.days_played, visible.len()) })
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                });
                ui.add_space(4.0);
                egui::Grid::new(("predictor_garbage_grid", day.days_played))
                    .striped(true)
                    .spacing([12.0, 4.0])
                    .min_col_width(80.0)
                    .show(ui, |ui| {
                        for drop in visible {
                            ui.label(
                                RichText::new(drop.can.label_zh())
                                    .size(13.0)
                                    .color(INK_MUTED),
                            );
                            ui.label(
                                RichText::new(&drop.item_zh).size(13.0).color(
                                    if drop.is_hat || drop.is_catalogue {
                                        GOLD_LO
                                    } else {
                                        INK_PRIMARY
                                    },
                                ),
                            );
                            ui.label(RichText::new(&drop.item_en).size(12.0).color(INK_MUTED));
                            ui.horizontal(|ui| {
                                if drop.is_hat {
                                    pixel_badge(ui, "★ 垃圾帽", GOLD_COIN, INK_PRIMARY);
                                }
                                if drop.is_catalogue {
                                    pixel_badge(ui, "★ 垃圾目录", GOLD_HI, INK_PRIMARY);
                                }
                                if drop.is_notable && !drop.is_hat && !drop.is_catalogue {
                                    pixel_badge(ui, "精选", JUNIMO_SOFT, INK_PRIMARY);
                                }
                            });
                            ui.end_row();
                        }
                    });
            });
            ui.add_space(5.0);
        }

        if shown_days == 0 {
            stardew_card(ui, PARCHMENT_CARD, WOOD_MID, |ui| {
                ui.label(
                    RichText::new(crate::i18n::localize_str("当前筛选条件下暂无垃圾桶掉落，可取消「仅显示稀有/献祭」查看全部掉落。").as_ref())
                        .size(13.0)
                        .color(INK_MUTED),
                );
            });
        }
    });
}
