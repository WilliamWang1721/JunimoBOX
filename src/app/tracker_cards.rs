//! Cohesive Stardew pixel-art tracker cards for:
//! 1. Tool Upgrade Tracker (克林特工具升级追踪)
//! 2. Clint Geode & Breakable Container Inventory (克林特晶球库存)
//! 3. Special Orders Tracker — Town & Qi's Special Orders (特殊订单追踪)

use crate::companion::{DerivedDashboard, RawSpecialOrder};
use crate::i18n::{active_lang, localize_str, tr};
use crate::pixel_icons::{draw_pixel_icon, PixelIcon};
use crate::theme::{
    pixel_badge, pixel_bold_label, pixel_chip_button, pixel_progress_bar, stardew_card,
    PixelBtnStyle, BERRY_SOFT, BERRY_WARN, GOLD_COIN, GOLD_LO, HONEY_SOFT, INK_MUTED,
    INK_PRIMARY, JUNIMO_GREEN, JUNIMO_SOFT, PARCHMENT_CARD, PARCHMENT_DIM, PARCHMENT_INPUT,
    WOOD_MID, WOOD_OUTLINE,
};
use egui::{Color32, RichText, Ui};

const QI_PURPLE: Color32 = Color32::from_rgb(128, 84, 176);
const QI_PURPLE_SOFT: Color32 = Color32::from_rgb(236, 224, 248);

/// Actions emitted by interactive controls inside the tracker cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackerCardAction {
    /// Jump straight to the Geode Predictor view.
    OpenGeodePredictor,
}

/// Renders all three Stardew tracker cards (Tool Upgrade, Clint Geodes, Special Orders)
/// in a responsive layout. Returns an action if the user clicked an interactive shortcut.
pub fn render_tool_geode_order_cards(
    ui: &mut Ui,
    dash: &DerivedDashboard,
) -> Option<TrackerCardAction> {
    let mut action = None;

    if ui.available_width() >= 760.0 {
        ui.columns(2, |cols| {
            render_tool_upgrade_card(&mut cols[0], dash);
            if let Some(a) = render_geode_inventory_card(&mut cols[1], dash) {
                action = Some(a);
            }
        });
    } else {
        render_tool_upgrade_card(ui, dash);
        ui.add_space(8.0);
        if let Some(a) = render_geode_inventory_card(ui, dash) {
            action = Some(a);
        }
    }

    ui.add_space(8.0);
    render_special_orders_card(ui, dash);

    action
}

/// Card 1: Tool Upgrade Tracker (工具升级追踪).
pub fn render_tool_upgrade_card(ui: &mut Ui, dash: &DerivedDashboard) {
    let is_ready = dash.tool_upgrade_urgent;
    let (card_fill, card_border) = if is_ready {
        (HONEY_SOFT, GOLD_LO)
    } else {
        (PARCHMENT_CARD, WOOD_OUTLINE)
    };

    stardew_card(ui, card_fill, card_border, |ui| {
        ui.horizontal(|ui| {
            draw_pixel_icon(ui, if is_ready { PixelIcon::Sparkle } else { PixelIcon::Gear }, 1.8);
            pixel_bold_label(ui, "工具升级追踪", 14.5, INK_PRIMARY);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(ref tu) = dash.tool_upgrade {
                    if is_ready {
                        pixel_badge(ui, "可领取!", GOLD_COIN, INK_PRIMARY);
                    } else {
                        let rem = tu.days_left.max(1);
                        let badge = if active_lang().is_chinese() {
                            format!("剩 {rem} 天")
                        } else {
                            format!("{rem}d left")
                        };
                        pixel_badge(ui, &badge, PARCHMENT_DIM, INK_PRIMARY);
                    }
                } else {
                    pixel_badge(ui, "空闲", PARCHMENT_DIM, INK_MUTED);
                }
            });
        });

        ui.add_space(6.0);

        if let Some(ref tu) = dash.tool_upgrade {
            let name = if tu.display_name.is_empty() {
                &tu.tool_name
            } else {
                &tu.display_name
            };

            if is_ready {
                stardew_card(ui, GOLD_COIN, WOOD_OUTLINE, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_bold_label(
                            ui,
                            &format!("★ {name}"),
                            14.5,
                            INK_PRIMARY,
                        );
                        if !dash.tool_upgrade_tier_label.is_empty() {
                            pixel_badge(ui, &dash.tool_upgrade_tier_label, PARCHMENT_INPUT, GOLD_LO);
                        }
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(tr(
                            "升级已完工！前往克林特铁匠铺领取",
                            "升級已完工！前往克林特鐵匠鋪領取",
                            "Upgrade complete! Ready to pick up at Clint's Blacksmith",
                        ))
                        .size(13.0)
                        .color(INK_PRIMARY),
                    );
                });
                if !dash.tool_upgrade_pickup_hint.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&dash.tool_upgrade_pickup_hint)
                            .size(11.5)
                            .color(INK_MUTED),
                    );
                }
            } else {
                ui.horizontal_wrapped(|ui| {
                    pixel_bold_label(ui, name, 14.5, INK_PRIMARY);
                    if !dash.tool_upgrade_tier_label.is_empty() {
                        pixel_badge(ui, &dash.tool_upgrade_tier_label, HONEY_SOFT, GOLD_LO);
                    }
                });
                ui.add_space(4.0);
                let total_days = 2.0_f32;
                let rem = tu.days_left.clamp(0, 2) as f32;
                let ratio = ((total_days - rem) / total_days).clamp(0.15, 0.95);
                let bar_txt = if active_lang().is_chinese() {
                    format!("剩余 {} 天", tu.days_left.max(1))
                } else {
                    format!("{} day(s) remaining", tu.days_left.max(1))
                };
                pixel_progress_bar(ui, ratio, &bar_txt, GOLD_COIN);
                if !dash.tool_upgrade_pickup_hint.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&dash.tool_upgrade_pickup_hint)
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                }
            }
        } else {
            ui.label(
                RichText::new(tr("当前无升级中工具", "目前無升級中工具", "No tool currently upgrading"))
                    .size(13.5)
                    .color(INK_MUTED),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(tr(
                    "在克林特铁匠铺提交工具升级后，这里会自动追踪剩余天数与领取日。",
                    "在克林特鐵匠鋪提交工具升級後，這裡會自動追蹤剩餘天數與領取日。",
                    "Submit a tool at Clint's Blacksmith to track remaining days and pickup date.",
                ))
                .size(11.5)
                .color(INK_MUTED),
            );
        }
    });
}

/// Card 2: Clint Geodes & Breakable Containers Inventory (克林特晶球库存).
pub fn render_geode_inventory_card(
    ui: &mut Ui,
    dash: &DerivedDashboard,
) -> Option<TrackerCardAction> {
    let mut action = None;

    stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
        ui.horizontal(|ui| {
            draw_pixel_icon(ui, PixelIcon::Chest, 1.8);
            pixel_bold_label(ui, "克林特晶球库存", 14.5, INK_PRIMARY);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if pixel_chip_button(ui, "晶球预测 →", PixelBtnStyle::Gold).clicked() {
                    action = Some(TrackerCardAction::OpenGeodePredictor);
                }
            });
        });

        ui.add_space(6.0);

        let inv_badge = if active_lang().is_chinese() {
            format!("背包共 {} 个", dash.geodes_total_inventory)
        } else {
            format!("In Bag: {}", dash.geodes_total_inventory)
        };
        let cracked_badge = if active_lang().is_chinese() {
            format!("累计已砸 {} 个", dash.geodes_total_cracked)
        } else {
            format!("Cracked: {}", dash.geodes_total_cracked)
        };
        ui.horizontal_wrapped(|ui| {
            pixel_badge(
                ui,
                &inv_badge,
                if dash.geodes_total_inventory > 0 { HONEY_SOFT } else { PARCHMENT_DIM },
                INK_PRIMARY,
            );
            pixel_badge(ui, &cracked_badge, PARCHMENT_INPUT, INK_MUTED);
        });

        ui.add_space(6.0);

        let g = &dash.geodes;
        let entries: [(&str, i32); 8] = [
            (tr("晶球", "晶球", "Geode"), g.geode),
            (tr("冰冻晶球", "冰凍晶球", "Frozen"), g.frozen_geode),
            (tr("岩浆晶球", "岩漿晶球", "Magma"), g.magma_geode),
            (tr("万象晶球", "萬象晶球", "Omni"), g.omni_geode),
            (tr("古物宝藏", "古物寶藏", "Trove"), g.artifact_trove),
            (tr("金色椰子", "金色椰子", "Coconut"), g.golden_coconut),
            (tr("神秘盒子", "神秘盒子", "Mystery"), g.mystery_box),
            (tr("金色神秘盒", "金色神秘盒", "Gold Box"), g.golden_mystery_box),
        ];

        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::new(6.0, 5.0);
            for (label, count) in entries {
                let (fill, fg) = if count > 0 {
                    (HONEY_SOFT, INK_PRIMARY)
                } else {
                    (PARCHMENT_INPUT, INK_MUTED)
                };
                pixel_badge(ui, &format!("{label} ×{count}"), fill, fg);
            }
        });
    });

    action
}

/// Card 3: Special Orders Tracker — Town & Qi's Special Orders (特殊订单追踪).
pub fn render_special_orders_card(ui: &mut Ui, dash: &DerivedDashboard) {
    stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
        ui.horizontal(|ui| {
            draw_pixel_icon(ui, PixelIcon::Scroll, 1.8);
            pixel_bold_label(ui, "特殊订单追踪", 14.5, INK_PRIMARY);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (badge_fill, badge_fg) = if dash.special_orders_urgent_count > 0 {
                    (BERRY_SOFT, BERRY_WARN)
                } else if dash.special_orders_active_count > 0 {
                    (JUNIMO_SOFT, INK_PRIMARY)
                } else {
                    (PARCHMENT_DIM, INK_MUTED)
                };
                pixel_badge(ui, &dash.special_orders_summary, badge_fill, badge_fg);
            });
        });

        ui.add_space(6.0);

        if dash.town_special_orders.is_empty() && dash.qi_special_orders.is_empty() {
            ui.label(
                RichText::new(tr(
                    "当前无进行中的特殊订单",
                    "目前無進行中的特殊訂單",
                    "No active special orders",
                ))
                .size(13.5)
                .color(INK_MUTED),
            );
            ui.add_space(2.0);
            ui.label(
                RichText::new(tr(
                    "每周一可在镇上特殊订单板或姜岛齐先生核桃房接取新的限时订单。",
                    "每週一可在鎮上特殊訂單板或薑島齊先生核桃房接取新的限時訂單。",
                    "Check the Town Special Orders board or Qi's Walnut Room every Monday.",
                ))
                .size(11.5)
                .color(INK_MUTED),
            );
            return;
        }

        if !dash.town_special_orders.is_empty() {
            ui.horizontal(|ui| {
                pixel_badge(ui, "城镇特殊订单", JUNIMO_SOFT, INK_PRIMARY);
            });
            ui.add_space(4.0);
            for order in &dash.town_special_orders {
                render_single_special_order(ui, order, JUNIMO_GREEN, PARCHMENT_INPUT);
                ui.add_space(6.0);
            }
        }

        if !dash.qi_special_orders.is_empty() {
            if !dash.town_special_orders.is_empty() {
                ui.add_space(2.0);
            }
            ui.horizontal(|ui| {
                pixel_badge(ui, "齐先生特别任务", QI_PURPLE_SOFT, QI_PURPLE);
            });
            ui.add_space(4.0);
            for order in &dash.qi_special_orders {
                render_single_special_order(ui, order, QI_PURPLE, QI_PURPLE_SOFT);
                ui.add_space(6.0);
            }
        }
    });
}

fn render_single_special_order(
    ui: &mut Ui,
    order: &RawSpecialOrder,
    accent: Color32,
    card_fill: Color32,
) {
    let urgent = !order.is_complete && order.days_left <= 2;
    let border = if order.is_complete {
        JUNIMO_GREEN
    } else if order.days_left <= 1 {
        BERRY_WARN
    } else if urgent {
        GOLD_LO
    } else {
        WOOD_MID
    };

    stardew_card(ui, card_fill, border, |ui| {
        ui.horizontal(|ui| {
            let title = if order.title.is_empty() {
                &order.quest_key
            } else {
                &order.title
            };
            pixel_bold_label(ui, title, 14.0, INK_PRIMARY);
            if !order.requester.is_empty() {
                ui.label(
                    RichText::new(format!("· {}: {}", localize_str("委托人"), order.requester))
                        .size(12.0)
                        .color(INK_MUTED),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if order.is_complete {
                    pixel_badge(ui, "✓ 已完成", JUNIMO_GREEN, Color32::WHITE);
                } else if order.days_left <= 1 {
                    let lbl = if active_lang().is_chinese() {
                        format!("剩 {} 天 · 紧急", order.days_left.max(0))
                    } else {
                        format!("{}d left · URGENT", order.days_left.max(0))
                    };
                    pixel_badge(ui, &lbl, BERRY_WARN, Color32::WHITE);
                } else if order.days_left <= 2 {
                    let lbl = if active_lang().is_chinese() {
                        format!("剩 {} 天 · 即将到期", order.days_left)
                    } else {
                        format!("{}d left · Soon", order.days_left)
                    };
                    pixel_badge(ui, &lbl, GOLD_COIN, INK_PRIMARY);
                } else {
                    let lbl = if active_lang().is_chinese() {
                        format!("剩 {} 天", order.days_left)
                    } else {
                        format!("{}d left", order.days_left)
                    };
                    pixel_badge(ui, &lbl, PARCHMENT_DIM, INK_PRIMARY);
                }
            });
        });

        if !order.objectives.is_empty() {
            ui.add_space(5.0);
            for obj in &order.objectives {
                if !obj.description.is_empty() {
                    ui.label(RichText::new(&obj.description).size(12.5).color(INK_PRIMARY));
                }
                let max = obj.max_count.max(1);
                let cur = obj.current_count.clamp(0, max);
                let ratio = cur as f32 / max as f32;
                let bar_color = if cur >= max {
                    JUNIMO_GREEN
                } else if urgent {
                    BERRY_WARN
                } else {
                    accent
                };
                pixel_progress_bar(ui, ratio, &format!("{cur} / {max}"), bar_color);
                ui.add_space(3.0);
            }
        }
    });
}
