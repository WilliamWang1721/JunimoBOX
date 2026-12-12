//! Mod Bisect Wizard UI panel (二分法崩溃定位器).
//! Pairs with Production incremental VFS to isolate crash/freeze/white-screen culprits
//! across 500-2,000+ modpacks in 7-11 rounds with automatic original config restore.

use crate::bisect::{detect_framework_dependencies, BisectSession, BisectStatus};
use crate::i18n;
use crate::mods::ModEntry;
use crate::theme::{
    pixel_badge, pixel_bold_label, pixel_button, pixel_checkbox, pixel_chip_button, stardew_card,
    stardew_panel, PixelBtnStyle, BERRY_LO, BERRY_SOFT, BERRY_WARN, HONEY_SOFT, INK_MUTED,
    INK_PRIMARY, JUNIMO_GREEN, JUNIMO_LO, JUNIMO_SOFT, PARCHMENT_CARD, WOOD_MID, WOOD_OUTLINE,
};
use egui::{Align, Layout, ProgressBar, RichText, ScrollArea, Ui};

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
    FinishAndRestore { disable_culprit: Option<String> },
    OpenModFolder { dir_name: String },
}

pub fn render_bisect_wizard_panel(
    ui: &mut Ui,
    session: Option<&BisectSession>,
    profile_name: &str,
    enabled_mods: &[String],
    installed_mods: &[ModEntry],
    auto_pin_deps: &mut bool,
    game_running: bool,
    smapi_ready: bool,
) -> BisectPanelAction {
    let mut action = BisectPanelAction::None;

    let Some(sess) = session else {
        return render_setup_view(
            ui,
            profile_name,
            enabled_mods,
            installed_mods,
            auto_pin_deps,
            smapi_ready,
        );
    };

    // Active or Completed Bisect Session
    stardew_panel(ui, |ui| {
        ui.horizontal(|ui| {
            pixel_bold_label(ui, "二分法崩溃定位器（Mod Bisect Wizard）", 16.0, INK_PRIMARY);
            match &sess.status {
                BisectStatus::Testing => {
                    pixel_badge(
                        ui,
                        &format!("第 {} / ~{} 轮", sess.round, sess.estimated_total_rounds()),
                        HONEY_SOFT,
                        WOOD_OUTLINE,
                    );
                }
                BisectStatus::CulpritFound { .. } => {
                    pixel_badge(ui, "已精准锁定肇事 Mod", JUNIMO_SOFT, JUNIMO_LO);
                }
                BisectStatus::ConflictOrIntermittent => {
                    pixel_badge(ui, "疑似多 Mod 冲突或偶发崩溃", BERRY_SOFT, BERRY_LO);
                }
            }
            if let Some(ms) = sess.last_vfs_elapsed_ms {
                pixel_badge(
                    ui,
                    &format!("VFS 秒切 {ms}ms"),
                    JUNIMO_SOFT,
                    JUNIMO_LO,
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pixel_chip_button(ui, "中止并恢复原配置", PixelBtnStyle::Parchment).clicked() {
                    action = BisectPanelAction::FinishAndRestore {
                        disable_culprit: None,
                    };
                }
                if sess.can_undo()
                    && pixel_chip_button(ui, "撤销上一轮", PixelBtnStyle::Parchment).clicked()
                {
                    action = BisectPanelAction::UndoLastRound;
                }
            });
        });

        ui.add_space(6.0);
        let pct = sess.progress_ratio();
        ui.add(
            ProgressBar::new(pct)
                .fill(JUNIMO_GREEN)
                .text(format!(
                    "排查进度 {:.0}% · 剩余嫌疑 {} / {}（约还需 {} 轮）· 已排除 {} · 保持前置 {}",
                    pct * 100.0,
                    sess.suspects.len(),
                    sess.initial_suspect_count,
                    sess.remaining_estimated_rounds(),
                    sess.cleared_mods.len(),
                    sess.pinned_mods.len(),
                )),
        );

        if let Some(ms) = sess.last_vfs_elapsed_ms {
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "最近一次 VFS 增量切换耗时 {}ms（复用 {} / 新增更新 {} / 临时移除 {} 个虚拟文件）",
                    ms, sess.last_vfs_reused, sess.last_vfs_changed, sess.last_vfs_removed
                ))
                .size(11.5)
                .color(INK_MUTED),
            );
        }

        ui.add_space(8.0);

        match &sess.status {
            BisectStatus::Testing => {
                // Step 1 & 2 Action Card
                stardew_card(ui, PARCHMENT_CARD, WOOD_MID, |ui| {
                    let active_cnt = sess.active_mods_for_current_round(installed_mods).len();
                    ui.label(
                        RichText::new(format!(
                            "本轮测试配置：启用前半区嫌疑 {} 个 + 前置框架 {} 个（共挂载 {} 个 Mod），临时禁用后半区 {} 个。",
                            sess.current_test_half.len(),
                            sess.pinned_mods.len(),
                            active_cnt,
                            sess.current_disabled_half.len(),
                        ))
                        .size(13.0)
                        .strong()
                        .color(INK_PRIMARY),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if game_running {
                            if pixel_button(ui, "停止当前测试游戏", PixelBtnStyle::Red).clicked() {
                                action = BisectPanelAction::StopRunningGame;
                            }
                        } else if pixel_button(ui, "一键启动本轮测试 (VFS)", PixelBtnStyle::Gold)
                            .clicked()
                        {
                            action = BisectPanelAction::LaunchCurrentRound;
                        }

                        if pixel_button(ui, "正常（未崩溃）", PixelBtnStyle::Green).clicked() {
                            action = BisectPanelAction::ReportVerdict { crashed: false };
                        }
                        if pixel_button(ui, "仍崩溃 / 白屏 / 卡死", PixelBtnStyle::Red).clicked() {
                            action = BisectPanelAction::ReportVerdict { crashed: true };
                        }
                        if pixel_chip_button(ui, "换测另一半", PixelBtnStyle::Parchment).clicked() {
                            action = BisectPanelAction::SwapTestHalf;
                        }
                        if !sess.pinned_mods.is_empty()
                            && pixel_chip_button(ui, "将前置框架也纳入排查", PixelBtnStyle::Parchment)
                                .clicked()
                        {
                            action = BisectPanelAction::IncludePinnedInBisect;
                        }
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            i18n::localize_str(
                                "提示：每次点击「一键启动本轮测试」仅增量投影到独立 BisectMods 目录，不会污染你的正式 Mods、config.json 或 Overwrite 目录；排查结束将自动完整恢复原配置。",
                            )
                            .as_ref(),
                        )
                        .size(11.5)
                        .color(INK_MUTED),
                    );
                });

                ui.add_space(8.0);
                render_half_preview_columns(ui, sess, installed_mods);
            }

            BisectStatus::CulpritFound { culprit } => {
                let meta = installed_mods
                    .iter()
                    .find(|m| m.dir_name.eq_ignore_ascii_case(culprit));
                stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                    pixel_bold_label(ui, "已锁定肇事 Mod！", 15.5, BERRY_LO);
                    ui.add_space(4.0);
                    let display_title = meta
                        .map(|m| format!("{}（目录：{} · v{} · 作者：{}）", m.name, m.dir_name, m.version, m.author))
                        .unwrap_or_else(|| culprit.clone());
                    ui.label(
                        RichText::new(display_title)
                            .size(13.5)
                            .strong()
                            .color(INK_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!(
                            "共经过 {} 轮二分定位，从 {} 个嫌疑 Mod 中精准锁定。",
                            sess.history.len(),
                            sess.initial_suspect_count
                        ))
                        .size(12.0)
                        .color(INK_MUTED),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if pixel_button(ui, "恢复原配置并禁用该 Mod", PixelBtnStyle::Green)
                            .clicked()
                        {
                            action = BisectPanelAction::FinishAndRestore {
                                disable_culprit: Some(culprit.clone()),
                            };
                        }
                        if pixel_button(ui, "完整恢复原配置（不禁用）", PixelBtnStyle::Gold)
                            .clicked()
                        {
                            action = BisectPanelAction::FinishAndRestore {
                                disable_culprit: None,
                            };
                        }
                        if !game_running
                            && pixel_chip_button(ui, "单独启动复验该 Mod", PixelBtnStyle::Parchment)
                                .clicked()
                        {
                            action = BisectPanelAction::VerifyCulpritSolo {
                                culprit: culprit.clone(),
                            };
                        }
                        if pixel_chip_button(ui, "打开 Mod 目录", PixelBtnStyle::Parchment)
                            .clicked()
                        {
                            action = BisectPanelAction::OpenModFolder {
                                dir_name: culprit.clone(),
                            };
                        }
                    });
                });
            }

            BisectStatus::ConflictOrIntermittent => {
                stardew_card(ui, HONEY_SOFT, WOOD_MID, |ui| {
                    pixel_bold_label(ui, "未锁定单一肇事 Mod", 15.0, INK_PRIMARY);
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            i18n::localize_str(
                                "这通常意味着崩溃由两个 Mod 组合冲突引起，或属于偶发崩溃，或源头位于保持启用的前置框架中。你可以撤销上一轮换测另一半，或将前置框架也纳入排查。",
                            )
                            .as_ref(),
                        )
                        .size(12.0)
                        .color(INK_MUTED),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if sess.can_undo()
                            && pixel_button(ui, "撤销上一轮", PixelBtnStyle::Gold).clicked()
                        {
                            action = BisectPanelAction::UndoLastRound;
                        }
                        if !sess.pinned_mods.is_empty()
                            && pixel_button(ui, "将前置框架也纳入排查", PixelBtnStyle::Green)
                                .clicked()
                        {
                            action = BisectPanelAction::IncludePinnedInBisect;
                        }
                        if pixel_button(ui, "结束并恢复原配置", PixelBtnStyle::Parchment)
                            .clicked()
                        {
                            action = BisectPanelAction::FinishAndRestore {
                                disable_culprit: None,
                            };
                        }
                    });
                });
            }
        }

        if !sess.history.is_empty() {
            ui.add_space(8.0);
            stardew_card(ui, PARCHMENT_CARD, WOOD_MID, |ui| {
                pixel_bold_label(ui, "排查历史记录", 13.0, INK_PRIMARY);
                ui.add_space(4.0);
                for rec in sess.history.iter().rev().take(8) {
                    let (tag, col) = if rec.verdict_crashed {
                        ("仍崩溃", BERRY_LO)
                    } else {
                        ("正常", JUNIMO_LO)
                    };
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "第 {} 轮：测试 {} 个 / 禁用 {} 个 → ",
                                rec.round, rec.tested_count, rec.disabled_count
                            ))
                            .size(11.5)
                            .color(INK_MUTED),
                        );
                        ui.label(RichText::new(tag).size(11.5).strong().color(col));
                    });
                }
            });
        }
    });

    action
}

fn render_setup_view(
    ui: &mut Ui,
    profile_name: &str,
    enabled_mods: &[String],
    installed_mods: &[ModEntry],
    auto_pin_deps: &mut bool,
    smapi_ready: bool,
) -> BisectPanelAction {
    let mut action = BisectPanelAction::None;

    let frameworks = detect_framework_dependencies(enabled_mods, installed_mods);
    let suspect_count = if *auto_pin_deps && enabled_mods.len() > frameworks.len() + 1 {
        enabled_mods.len() - frameworks.len()
    } else {
        enabled_mods.len()
    };
    let est_rounds = if suspect_count <= 1 {
        0
    } else {
        (suspect_count as f64).log2().ceil() as usize
    };

    stardew_panel(ui, |ui| {
        ui.horizontal(|ui| {
            pixel_bold_label(ui, "二分法崩溃定位器（Mod Bisect Wizard）", 16.0, INK_PRIMARY);
            pixel_badge(ui, "硬核排错杀器 · VFS 驱动", JUNIMO_SOFT, JUNIMO_LO);
        });
        ui.add_space(6.0);
        ui.label(
            RichText::new(
                i18n::localize_str(
                    "专治 500–2,000+ Mod 大型整合包白屏、卡死、闪退或无红字崩溃：依托生产级增量 VFS 秒切能力，自动将已启用 Mod 二分禁用 → 一键启动 SMAPI 测试 → 点击「正常」或「仍崩溃」→ 7–10 轮内精准锁定肇事 Mod，并自动完整恢复原配置。",
                )
                .as_ref(),
            )
            .size(12.5)
            .color(INK_MUTED),
        );

        ui.add_space(10.0);
        stardew_card(ui, PARCHMENT_CARD, WOOD_MID, |ui| {
            let summary_txt = if i18n::active_lang().is_chinese() {
                format!(
                    "当前方案：「{}」 · 已启用 {} 个 Mod · 检测到前置框架 {} 个 · 预计仅需约 {} 轮即可锁定肇事者",
                    i18n::localize_str(profile_name),
                    enabled_mods.len(),
                    frameworks.len(),
                    est_rounds,
                )
            } else {
                format!(
                    "Profile: {} · {} enabled mods · {} framework deps · ~{} rounds to isolate culprit",
                    i18n::localize_str(profile_name),
                    enabled_mods.len(),
                    frameworks.len(),
                    est_rounds,
                )
            };
            ui.label(
                RichText::new(summary_txt)
                .size(13.0)
                .strong()
                .color(INK_PRIMARY),
            );
            ui.add_space(6.0);
            pixel_checkbox(
                ui,
                auto_pin_deps,
                "自动保持前置依赖框架启用（推荐：避免 Content Patcher / SpaceCore 等缺失导致误判）",
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                let can_start = enabled_mods.len() >= 2 && smapi_ready;
                ui.add_enabled_ui(can_start, |ui| {
                    if pixel_button(ui, "开始二分排查（自动备份原配置）", PixelBtnStyle::Green)
                        .clicked()
                    {
                        action = BisectPanelAction::StartSession;
                    }
                });
                if !smapi_ready {
                    ui.label(
                        RichText::new(crate::i18n::localize_str("请先配置游戏目录并安装 SMAPI").as_ref())
                            .size(12.0)
                            .color(BERRY_LO),
                    );
                } else if enabled_mods.len() < 2 {
                    ui.label(
                        RichText::new(crate::i18n::localize_str("当前已启用 Mod 少于 2 个，无需二分排查").as_ref())
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                }
            });
        });
    });

    action
}

fn render_half_preview_columns(ui: &mut Ui, sess: &BisectSession, installed_mods: &[ModEntry]) {
    let display_name = |dir: &str| -> String {
        installed_mods
            .iter()
            .find(|m| m.dir_name.eq_ignore_ascii_case(dir))
            .map(|m| m.name.clone())
            .unwrap_or_else(|| dir.to_string())
    };

    ui.columns(2, |cols| {
        stardew_card(&mut cols[0], JUNIMO_SOFT, JUNIMO_GREEN, |ui| {
            pixel_bold_label(
                ui,
                &format!("本轮启用嫌疑 ({})", sess.current_test_half.len()),
                13.0,
                JUNIMO_LO,
            );
            ui.add_space(4.0);
            ScrollArea::vertical()
                .id_salt("bisect_active_half_scroll")
                .max_height(180.0)
                .show(ui, |ui| {
                    for dir in sess.current_test_half.iter().take(60) {
                        ui.label(
                            RichText::new(format!("• {}", display_name(dir)))
                                .size(11.5)
                                .color(INK_PRIMARY),
                        );
                    }
                    if sess.current_test_half.len() > 60 {
                        ui.label(
                            RichText::new(format!(
                                "… 另有 {} 个 Mod（已折叠以保持流畅）",
                                sess.current_test_half.len() - 60
                            ))
                            .size(11.0)
                            .color(INK_MUTED),
                        );
                    }
                });
        });

        stardew_card(&mut cols[1], PARCHMENT_CARD, WOOD_MID, |ui| {
            pixel_bold_label(
                ui,
                &format!("本轮临时禁用 ({})", sess.current_disabled_half.len()),
                13.0,
                INK_MUTED,
            );
            ui.add_space(4.0);
            ScrollArea::vertical()
                .id_salt("bisect_disabled_half_scroll")
                .max_height(180.0)
                .show(ui, |ui| {
                    for dir in sess.current_disabled_half.iter().take(60) {
                        ui.label(
                            RichText::new(format!("• {}", display_name(dir)))
                                .size(11.5)
                                .color(INK_MUTED),
                        );
                    }
                    if sess.current_disabled_half.len() > 60 {
                        ui.label(
                            RichText::new(format!(
                                "… 另有 {} 个 Mod（已折叠以保持流畅）",
                                sess.current_disabled_half.len() - 60
                            ))
                            .size(11.0)
                            .color(INK_MUTED),
                        );
                    }
                });
        });
    });
}
