//! One decision per phase. Only a finished round can accept feedback.
use super::bisect_run::Monitor;
use crate::bisect::{BisectSession, BisectStatus};
use crate::{i18n, mods::ModEntry, theme::*};
use egui::{RichText, ScrollArea, Ui, Vec2};
use std::collections::{HashMap, HashSet};

pub enum BisectPanelAction {
    None,
    StartSession,
    LaunchCurrentRound,
    StopRunningGame,
    ReportVerdict { crashed: bool },
    UndoLastRound,
    SwapTestHalf,
    IncludePinnedInBisect,
    VerifyCulpritSolo { culprit: String },
    FinishAndRestore,
    OpenModFolder { dir_name: String },
}

fn decision(ui: &mut Ui, label: &str, style: PixelBtnStyle, width: f32) -> bool {
    let button = pixel_button_sized(ui, label, style, Vec2::new(width, 44.0));
    button.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            ui.is_enabled(),
            i18n::localize_str(label),
        )
    });
    if button.has_focus() {
        ui.painter().rect_stroke(
            button.rect.shrink(3.0),
            2.0,
            (2.0, PARCHMENT_HI),
            egui::StrokeKind::Inside,
        );
    }
    button
        .on_hover_text(i18n::localize_str(label).as_ref())
        .clicked()
}

pub fn render_bisect_wizard_panel(
    ui: &mut Ui,
    session: Option<&BisectSession>,
    profile_name: &str,
    enabled_mods: &[String],
    installed: &[ModEntry],
    auto_pin: &mut bool,
    busy: bool,
    ready: bool,
    monitor: &Monitor,
) -> BisectPanelAction {
    use BisectPanelAction as Action;
    let mut action = Action::None;
    stardew_panel(ui, |ui| {
        let width = ui.available_width();
        let Some(s) = session else {
            pixel_bold_label(ui, "二分法崩溃定位器", 17.0, INK_PRIMARY);
            ui.label(format!("{profile_name} · {} Mod", enabled_mods.len()));
            ui.label(i18n::localize_str("分组测试 Mod，不会更改原方案。").as_ref());
            pixel_checkbox(ui, auto_pin, "保留必要前置");
            if busy {
                ui.label(i18n::localize_str("请先退出游戏").as_ref());
            } else if !ready {
                ui.label(i18n::localize_str("请先配置游戏目录并安装 SMAPI").as_ref());
            } else if enabled_mods.len() < 2 {
                ui.label(i18n::localize_str("当前已启用 Mod 少于 2 个，无需二分排查").as_ref());
            } else if decision(ui, "开始二分排查", PixelBtnStyle::Green, width.min(320.0)) {
                action = Action::StartSession;
            }
            return;
        };
        ui.label(
            RichText::new(format!(
                "{}  ·  {} {}",
                s.profile_name,
                i18n::localize_str("轮次"),
                s.round
            ))
            .strong()
            .color(INK_PRIMARY),
        );
        if busy {
            if monitor.is_test() {
                ui.label(i18n::localize_str("请复现问题，然后退出游戏。").as_ref());
                if pixel_chip_button(ui, "停止当前测试游戏", PixelBtnStyle::Red).clicked() {
                    action = Action::StopRunningGame;
                }
            } else {
                ui.label(i18n::localize_str("请先退出游戏").as_ref());
            }
        }
        match &s.status {
            BisectStatus::Testing => {
                let round = monitor.active_round().filter(|r| r.matches(s));
                if !busy {
                    if round.is_some() {
                        ui.label(i18n::localize_str("本轮表现如何？").as_ref());
                        let split = width >= 310.0;
                        let w = if split {
                            ((width - ui.spacing().item_spacing.x) * 0.5).floor()
                        } else {
                            width
                        };
                        ui.horizontal_wrapped(|ui| {
                            if decision(ui, "正常", PixelBtnStyle::Green, w) {
                                action = Action::ReportVerdict { crashed: false };
                            }
                            if decision(ui, "出现问题", PixelBtnStyle::Red, w) {
                                action = Action::ReportVerdict { crashed: true };
                            }
                        });
                    } else if !ready {
                        ui.label(i18n::localize_str("请先配置游戏目录并安装 SMAPI").as_ref());
                    } else if decision(ui, "启动本轮测试", PixelBtnStyle::Gold, width.min(320.0))
                    {
                        action = Action::LaunchCurrentRound;
                    }
                }
                ui.add_space(6.0);
                let projection;
                let active = if let Some(r) = round {
                    &r.active
                } else {
                    projection = s.active_mods_for_current_round(installed);
                    &projection
                };
                flow(ui, s, active, installed);
                if !busy
                    && round.is_some()
                    && ready
                    && pixel_chip_button(ui, "重新测试", PixelBtnStyle::Parchment).clicked()
                {
                    action = Action::LaunchCurrentRound;
                }
            }
            BisectStatus::CulpritFound { culprit } => {
                pixel_bold_label(ui, "建议复验", 16.0, INK_PRIMARY);
                ui.label(egui::RichText::new(culprit).strong().color(BERRY_LO));
                if !busy {
                    if ready
                        && decision(
                            ui,
                            "单独启动复验该 Mod",
                            PixelBtnStyle::Gold,
                            width.min(320.0),
                        )
                    {
                        action = Action::VerifyCulpritSolo {
                            culprit: culprit.clone(),
                        };
                    }
                    if pixel_chip_button(ui, "打开 Mod 目录", PixelBtnStyle::Parchment).clicked()
                    {
                        action = Action::OpenModFolder {
                            dir_name: culprit.clone(),
                        };
                    }
                }
            }
            BisectStatus::ConflictOrIntermittent => {
                ui.label(i18n::localize_str("无法确定单一 Mod").as_ref());
            }
        }
        if !busy {
            ui.horizontal_wrapped(|ui| {
                if s.can_undo()
                    && pixel_chip_button(ui, "撤销上一轮", PixelBtnStyle::Parchment).clicked()
                {
                    action = Action::UndoLastRound;
                }
                if s.status == BisectStatus::Testing
                    && monitor.feedback.is_none()
                    && pixel_chip_button(ui, "换测另一半", PixelBtnStyle::Parchment).clicked()
                {
                    action = Action::SwapTestHalf;
                }
                if !s.pinned_mods.is_empty()
                    && monitor.feedback.is_none()
                    && pixel_chip_button(ui, "将前置框架也纳入排查", PixelBtnStyle::Parchment)
                        .clicked()
                {
                    action = Action::IncludePinnedInBisect;
                }
                if pixel_chip_button(ui, "结束排查", PixelBtnStyle::Parchment).clicked() {
                    action = Action::FinishAndRestore;
                }
            });
        }
        if !s.history.is_empty() {
            ui.collapsing(i18n::localize_str("排查历史记录").as_ref(), |ui| {
                for r in s.history.iter().rev() {
                    let outcome = if r.verdict_crashed {
                        "出现问题"
                    } else {
                        "正常"
                    };
                    ui.label(format!(
                        "#{}  ·  {} Mod  ·  {}",
                        r.round,
                        r.tested_count,
                        i18n::localize_str(outcome)
                    ));
                }
            });
        }
    });
    action
}

fn flow(ui: &mut Ui, s: &BisectSession, active: &[String], installed: &[ModEntry]) {
    let enabled: HashSet<_> = active.iter().collect();
    let paused: Vec<_> = s
        .original_enabled_mods
        .iter()
        .filter(|m| !enabled.contains(*m))
        .cloned()
        .collect();
    let names: HashMap<_, _> = installed
        .iter()
        .map(|m| (m.dir_name.as_str(), m.name.as_str()))
        .collect();
    let groups = [
        ("本轮启用", active, JUNIMO_SOFT, JUNIMO_LO),
        ("本轮暂停", paused.as_slice(), HONEY_SOFT, WOOD_SHADOW),
    ];
    let draw = |ui: &mut Ui, i: usize| {
        let (label, list, bg, ink) = groups[i];
        stardew_card(ui, bg, ink, |ui| {
            ui.label(
                RichText::new(format!("{}  ·  {}", i18n::localize_str(label), list.len()))
                    .strong()
                    .color(ink),
            );
            ScrollArea::vertical()
                .id_salt(("bisect_group", s.round, i))
                .max_height(86.0)
                .show_rows(ui, 17.0, list.len(), |ui, rows| {
                    for dir in &list[rows] {
                        let name = names.get(dir.as_str()).copied().unwrap_or(dir);
                        ui.add(egui::Label::new(RichText::new(name).color(INK_PRIMARY)).truncate())
                            .on_hover_text(dir);
                    }
                });
        });
    };
    // Branch from the source profile to the two lists, using text as well as colour.
    if ui.available_width() >= 380.0 {
        let (_, r) = ui.allocate_space(Vec2::new(ui.available_width(), 12.0));
        for (i, x) in [r.left() + r.width() * 0.25, r.right() - r.width() * 0.25]
            .into_iter()
            .enumerate()
        {
            let elbow = egui::pos2(x, r.center().y);
            let stroke = (2.0, groups[i].3);
            ui.painter().line_segment([r.center(), elbow], stroke);
            ui.painter()
                .line_segment([elbow, egui::pos2(x, r.bottom())], stroke);
        }
        ui.columns(2, |cols| {
            draw(&mut cols[0], 0);
            draw(&mut cols[1], 1);
        });
    } else {
        draw(ui, 0);
        draw(ui, 1);
    }
}
