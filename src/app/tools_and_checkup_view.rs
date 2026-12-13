//! Extracted view/controller submodule `tools_and_checkup_view` from `src/app.rs`.

use super::*;

impl JunimoApp {
    pub(super) fn render_smapi_terminal_view(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width().max(520.0);
        let q = self.terminal_search.trim().to_lowercase();

        // Pre-filter indices using precomputed `raw_lower` (zero per-frame `.to_lowercase()`!)
        let matched_indices: Vec<usize> = self
            .console_logs
            .iter()
            .enumerate()
            .filter(|(_, line)| {
                if self.terminal_level_filter == 1 && line.level != LogLevel::Error {
                    return false;
                }
                if self.terminal_level_filter == 2 && !matches!(line.level, LogLevel::Warn | LogLevel::Error) {
                    return false;
                }
                q.is_empty() || line.raw_lower.contains(&q)
            })
            .map(|(i, _)| i)
            .collect();

        // Header toolbar
        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
            ui.set_min_width((w - 20.0).max(480.0));
            ui.horizontal(|ui| {
                if pixel_chip_button(ui, "← 返回首页", PixelBtnStyle::Parchment).clicked() {
                    self.view = ActiveView::Home;
                    self.view_switched_at = Instant::now();
                }
                ui.add_space(4.0);
                draw_pixel_icon(ui, PixelIcon::Keyboard, 2.0);
                pixel_bold_label(ui, "SMAPI 终端", 16.5, INK_PRIMARY);
                pixel_badge(
                    ui,
                    &format!("{}/{} 行", matched_indices.len(), self.console_logs.len()),
                    HONEY_SOFT,
                    WOOD_DARK,
                );

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_chip_button(ui, "排障工具 →", PixelBtnStyle::Parchment).clicked() {
                        self.view = ActiveView::Tools;
                        self.view_switched_at = Instant::now();
                    }
                    if pixel_chip_button(ui, "清空", PixelBtnStyle::Parchment).clicked() {
                        self.console_logs.clear();
                    }
                    if pixel_chip_button(ui, "复制日志", PixelBtnStyle::Parchment).clicked() {
                        let copied: String = matched_indices
                            .iter()
                            .filter_map(|&i| self.console_logs.get(i))
                            .map(|l| l.raw.as_str())
                            .collect::<Vec<_>>()
                            .join("\n");
                        ui.ctx().copy_text(copied);
                        self.set_status("已复制当前筛选日志到剪贴板", false);
                    }
                    let uploading = self.shortlink_rx.is_some();
                    if pixel_chip_button(
                        ui,
                        if uploading { "上传中…" } else { "生成日志短链" },
                        PixelBtnStyle::Gold,
                    )
                    .clicked()
                        && !uploading
                    {
                        let fallback_txt = self.console_logs.iter().map(|l| l.raw.as_str()).collect::<Vec<_>>().join("\n");
                        self.shortlink_rx = Some(spawn_generate_smapi_shortlink(fallback_txt));
                    }
                });
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                crate::theme::pixel_search_box(ui, &mut self.terminal_search, "搜索日志…", 260.0);
                ui.add_space(6.0);
                for (code, lbl) in [(0u8, "全部日志"), (1u8, "仅报错"), (2u8, "仅警告")] {
                    if pixel_chip_button(
                        ui,
                        lbl,
                        if self.terminal_level_filter == code { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.terminal_level_filter = code;
                    }
                }
                ui.add_space(6.0);
                if pixel_chip_button(
                    ui,
                    if self.terminal_auto_scroll { "自动滚底: 开" } else { "自动滚底: 关" },
                    if self.terminal_auto_scroll { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                {
                    self.terminal_auto_scroll = !self.terminal_auto_scroll;
                }
            });
        });

        // Surface smart_alerts one-click fix bar directly inside SMAPI Terminal
        let unresolved_alerts: Vec<usize> = self
            .smart_alerts
            .iter()
            .enumerate()
            .filter(|(_, a)| !a.resolved && a.severity != AlertSeverity::Info)
            .map(|(i, _)| i)
            .collect();
        if !unresolved_alerts.is_empty() {
            ui.add_space(6.0);
            let mut fix_idx: Option<usize> = None;
            let mut open_alert_idx: Option<usize> = None;
            let mut fix_all = false;
            let fixable_cnt = unresolved_alerts
                .iter()
                .filter(|&&i| self.smart_alerts[i].fix != AutoFix::None)
                .count();
            stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_badge(ui, &format!("智能诊断 {} 项", unresolved_alerts.len()), BERRY_WARN, Color32::WHITE);
                    let top_i = unresolved_alerts[0];
                    ui.label(
                        RichText::new(&self.smart_alerts[top_i].title)
                            .size(12.0)
                            .strong()
                            .color(INK_PRIMARY),
                    );
                    if self.smart_alerts[top_i].fix != AutoFix::None
                        && pixel_chip_button(ui, "一键修复", PixelBtnStyle::Green).clicked()
                    {
                        fix_idx = Some(top_i);
                    }
                    if pixel_chip_button(ui, "查看详情", PixelBtnStyle::Parchment).clicked() {
                        open_alert_idx = Some(top_i);
                    }
                    if fixable_cnt > 1 && pixel_chip_button(ui, "全部自动修复", PixelBtnStyle::Gold).clicked() {
                        fix_all = true;
                    }
                });
            });
            if fix_all {
                self.auto_fix_all_local();
            } else if let Some(i) = fix_idx {
                self.apply_autofix(i);
            }
            if let Some(i) = open_alert_idx {
                self.selected_alert_modal = Some(i);
            }
        }

        ui.add_space(8.0);

        // Full-height dark terminal body with virtual scrolling + selectable text + smart auto-scroll
        let avail_h = (ui.available_height() - 48.0).max(200.0);
        let row_h = 18.0;
        let frame_resp = Frame::new()
            .fill(TERM_BG)
            .stroke(Stroke::new(2.0_f32, crate::theme::WOOD_OUTLINE))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_min_width((w - 24.0).max(480.0));
                ui.set_min_height(avail_h);
                if matched_indices.is_empty() {
                    ui.label(
                        RichText::new(crate::i18n::tr(
                            "暂无匹配日志，启动游戏后 SMAPI 实时输出会显示在这里。",
                            "暫無匹配日誌，啟動遊戲後 SMAPI 即時輸出會顯示在這裡。",
                            "No matching logs yet. Live SMAPI output will stream here once the game starts.",
                        ))
                        .monospace()
                        .size(12.0)
                        .color(TERM_DIM),
                    );
                } else {
                    egui::ScrollArea::vertical()
                        .id_salt("dedicated_smapi_terminal_scroll")
                        .max_height(avail_h)
                        .stick_to_bottom(self.terminal_auto_scroll)
                        .auto_shrink([false, false])
                        .show_rows(ui, row_h, matched_indices.len(), |ui, row_range| {
                            for idx in row_range {
                                let line = &self.console_logs[matched_indices[idx]];
                                let col = match line.level {
                                    LogLevel::Error => TERM_RED,
                                    LogLevel::Warn => TERM_GOLD,
                                    LogLevel::Alert => TERM_GREEN,
                                    LogLevel::Trace | LogLevel::Debug => TERM_DIM,
                                    LogLevel::Info => TERM_TEXT,
                                };
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(&line.raw).monospace().size(12.0).color(col),
                                    )
                                    .selectable(true),
                                );
                            }
                        });
                }
            })
            .response;

        // Pause auto-scroll automatically when the user scrolls upward inside the log viewport
        if frame_resp.hovered() {
            let scroll_y = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll_y > 1.0 && self.terminal_auto_scroll {
                self.terminal_auto_scroll = false;
            }
        }

        ui.add_space(6.0);

        // Command input bar with Up/Down command history
        ui.horizontal(|ui| {
            ui.label(RichText::new(">").monospace().size(14.0).strong().color(JUNIMO_GREEN));
            let resp = ui.add_sized(
                Vec2::new((w - 110.0).max(200.0), 28.0),
                egui::TextEdit::singleline(&mut self.cmd_input)
                    .hint_text(crate::i18n::tr(
                        "输入 SMAPI 控制台指令（↑/↓ 翻阅历史，如 help / list_items / debug）按回车发送…",
                        "輸入 SMAPI 控制台指令（↑/↓ 翻閱歷史，如 help / list_items / debug）按 Enter 發送…",
                        "Enter SMAPI command (Up/Down for history, e.g. help, list_items) and press Enter…",
                    )),
            );
            if resp.has_focus() && !self.cmd_history.is_empty() {
                let (up, down) = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
                if up {
                    let next_idx = match self.cmd_history_idx {
                        None => self.cmd_history.len().saturating_sub(1),
                        Some(i) => i.saturating_sub(1),
                    };
                    self.cmd_history_idx = Some(next_idx);
                    self.cmd_input = self.cmd_history[next_idx].clone();
                } else if down {
                    if let Some(i) = self.cmd_history_idx {
                        if i + 1 < self.cmd_history.len() {
                            self.cmd_history_idx = Some(i + 1);
                            self.cmd_input = self.cmd_history[i + 1].clone();
                        } else {
                            self.cmd_history_idx = None;
                            self.cmd_input.clear();
                        }
                    }
                }
            }
            let submit = (resp.enabled() && resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                || pixel_chip_button(ui, "发送", PixelBtnStyle::Green).clicked();
            if submit {
                let cmd = self.cmd_input.trim().to_string();
                if !cmd.is_empty() {
                    if self.cmd_history.last().map(|s| s.as_str()) != Some(cmd.as_str()) {
                        self.cmd_history.push(cmd.clone());
                        if self.cmd_history.len() > 64 {
                            self.cmd_history.remove(0);
                        }
                    }
                    self.cmd_history_idx = None;
                    self.terminal_auto_scroll = true;
                    self.push_console_line(&format!("> {cmd}"));
                    if let Some(p) = &mut self.smapi_proc {
                        let _ = p.send_command(&cmd);
                    }
                    self.cmd_input.clear();
                }
            }
        });
    }

    /// Stardew Checkup View: Auto-watches local save XMLs + 100% Perfection Tracker + Grandpa Evaluation + Charging/Profit Calculators!
    pub(super) fn render_checkup_view(&mut self, ui: &mut egui::Ui) {
        // Auto-watch local save directory every 2s
        if self.checkup_last_watch.elapsed() >= Duration::from_secs(2) {
            self.checkup_last_watch = Instant::now();
            if self.save_previews.is_empty() {
                self.save_previews = crate::editor::scan_save_previews(&self.config.all_save_roots());
            }
            if self.checkup_selected_save.is_none() {
                if let Some(first) = self.save_previews.first() {
                    self.checkup_selected_save = Some((first.saves_root.clone(), first.save_folder.clone()));
                }
            }
            if let Some((root, folder)) = self.checkup_selected_save.clone() {
                let xml_path = root.join(&folder).join(&folder);
                let live_mtime = save_file_mtime(&xml_path);
                let need_reload = match &self.checkup_report {
                    None => true,
                    Some(rep) => rep.save_folder != folder || rep.file_mtime_secs != live_mtime,
                };
                if need_reload {
                    if let Ok(rep) = parse_save_checkup(&root, &folder) {
                        self.checkup_report = Some(rep);
                    }
                    if let Ok(pred) = predict_from_save_xml(&root, &folder, 14) {
                        self.predictor_report = Some(pred);
                    }
                }
            }
        }

        let mut do_refresh = false;
        page_header_banner(
            ui,
            PixelIcon::Stardrop,
            "祝尼魔进度中心",
            "自动监听本地存档 · 1.6 完美度与精通 · 爷爷评价 · 农场产值精算师",
            |ui| {
                if pixel_button(ui, "重新扫描存档", PixelBtnStyle::Gold).clicked() {
                    do_refresh = true;
                }
            },
        );
        if do_refresh {
            self.save_previews = crate::editor::scan_save_previews(&self.config.all_save_roots());
            self.checkup_report = None;
            self.checkup_last_watch = Instant::now() - Duration::from_secs(10);
        }

        // Save selector + Auto-watch indicator
        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_badge(ui, "● 自动监听本地存档", JUNIMO_SOFT, JUNIMO_LO);
                for card in self.save_previews.clone() {
                    let sel = self
                        .checkup_selected_save
                        .as_ref()
                        .map(|(_, f)| f == &card.save_folder)
                        .unwrap_or(false);
                    let lbl = format!("{} ({})", truncate_ellipsis(&card.farm_name, 10), truncate_ellipsis(&card.player_name, 8));
                    if pixel_chip_button(
                        ui,
                        &lbl,
                        if sel { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.checkup_selected_save = Some((card.saves_root, card.save_folder));
                        self.checkup_report = None;
                        self.checkup_last_watch = Instant::now() - Duration::from_secs(10);
                    }
                }
            });
        });
        ui.add_space(8.0);

        let Some(rep) = self.checkup_report.clone() else {
            stardew_panel(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    draw_pixel_icon(ui, PixelIcon::Stardrop, 3.8);
                    ui.add_space(8.0);
                    pixel_bold_label(ui, "未检测到本地星露谷存档", 16.0, INK_PRIMARY);
                    ui.label(RichText::new(i18n::localize_str("可在「系统设置」中添加额外存档目录，点击右上角重新扫描即可。").as_ref()).size(12.5).color(INK_MUTED));
                    ui.add_space(20.0);
                });
            });
            return;
        };

        egui::ScrollArea::vertical()
            .id_salt("stardew_checkup_scroll")
            .show(ui, |ui| {
                let avail_w = ui.available_width().max(500.0);
                let gap = 8.0;
                let kpi_w = (avail_w - gap * 3.0) / 4.0;
                let kpi_h = 88.0;

                // Row 1: 4 Equal KPI Metro Tiles
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(JUNIMO_GREEN), |ui| {
                        ui.label(RichText::new(i18n::localize_str("100% 完美度总进度").as_ref()).size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format!("{:.1}%", rep.perfection_pct), 21.0, JUNIMO_GREEN);
                        ui.label(RichText::new(format!("{}农场 · 第{}年 {}季{}日", truncate_ellipsis(&rep.farm_name, 8), rep.year, rep.season_cn, rep.day)).size(11.0).color(INK_MUTED));
                    });
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(HONEY_GOLD), |ui| {
                        ui.label(RichText::new(i18n::localize_str("爷爷的评价 (满分21)").as_ref()).size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format!("{} / 21 分", rep.grandpa_score), 20.0, WOOD_DARK);
                        ui.label(RichText::new(format!("点亮 {} 根蜡烛{}", rep.grandpa_candles, if rep.grandpa_candles >= 4 { " ✓ 完美雕像" } else { "" })).size(11.5).color(JUNIMO_GREEN));
                    });
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(WOOD_BORDER), |ui| {
                        ui.label(RichText::new(i18n::localize_str("建筑与博物馆").as_ref()).size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format!("图腾 {}/4 · 馆 {}/95", rep.obelisks_built, rep.museum_donations), 15.0, INK_PRIMARY);
                        ui.label(RichText::new(if rep.has_gold_clock { "黄金时钟：已建造 ✓" } else { "黄金时钟：未建造" }).size(11.5).color(if rep.has_gold_clock { JUNIMO_GREEN } else { INK_MUTED }));
                    });
                    metro_tile(ui, kpi_w, kpi_h, CREAM_CARD, Some(Color32::from_rgb(64, 142, 204)), |ui| {
                        ui.label(RichText::new(i18n::localize_str("累计收益与时长").as_ref()).size(11.5).color(INK_MUTED));
                        pixel_bold_label(ui, &format_gold_compact(rep.total_money_earned), 17.5, WOOD_DARK);
                        ui.label(RichText::new(format!("游玩时长：{}", rep.play_hours_label())).size(11.5).color(INK_MUTED));
                    });
                });

                ui.add_space(10.0);

                // Sub-tabs
                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if self.checkup_sub_tab > 2 {
                            self.checkup_sub_tab = 0;
                        }
                        for (idx, lbl) in [
                            (0, "100% 完美度与 1.6 精通"),
                            (1, "爷爷评价拆解"),
                            (2, "农场产值与加工精算师"),
                        ] {
                            let st = if self.checkup_sub_tab == idx { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment };
                            if pixel_button(ui, lbl, st).clicked() {
                                self.checkup_sub_tab = idx;
                            }
                        }
                    });
                    ui.add_space(8.0);

                    match self.checkup_sub_tab {
                        0 => {
                            for item in &rep.perfection_items {
                                let ratio = item.ratio();
                                let col = if ratio >= 1.0 { JUNIMO_GREEN } else if ratio >= 0.5 { HONEY_GOLD } else { BERRY_WARN };
                                ui.horizontal(|ui| {
                                    ui.set_min_width(130.0);
                                    pixel_bold_label(ui, item.label, 13.0, INK_PRIMARY);
                                    ui.label(RichText::new(format!("(权重 {:.0}%)", item.weight_pct)).size(11.5).color(INK_MUTED));
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(RichText::new(&item.detail).size(12.0).color(INK_MUTED));
                                    });
                                });
                                pixel_progress_bar(ui, ratio, &format!("{:.0}%", ratio * 100.0), col);
                                ui.add_space(5.0);
                            }
                            ui.add_space(8.0);
                            stardew_card(ui, CREAM_CARD, JUNIMO_GREEN, |ui| {
                                pixel_bold_label(ui, "1.6 精通系统 (Mastery) 与探索收集", 14.0, INK_PRIMARY);
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    for (label, done) in &rep.masteries {
                                        pixel_badge(
                                            ui,
                                            &format!("{} {}", if *done { "✓" } else { "○" }, label),
                                            if *done { JUNIMO_SOFT } else { PARCHMENT_BG },
                                            if *done { JUNIMO_GREEN } else { INK_MUTED },
                                        );
                                    }
                                    pixel_badge(ui, &format!("秘密纸条 {}/25", rep.secret_notes_found), HONEY_SOFT, WOOD_DARK);
                                    pixel_badge(ui, &format!("姜岛日记残页 {}/11", rep.journal_scraps_found), HONEY_SOFT, WOOD_DARK);
                                });
                            });
                            ui.add_space(6.0);
                            stardew_card(ui, CREAM_CARD, HONEY_GOLD, |ui| {
                                let got_cnt = rep.stardrops.iter().filter(|(_, ok)| *ok).count();
                                pixel_bold_label(ui, &format!("星之果实逐颗追踪 ({got_cnt}/7)"), 14.0, INK_PRIMARY);
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    for (label, got) in &rep.stardrops {
                                        pixel_badge(
                                            ui,
                                            &format!("{} {}", if *got { "★" } else { "☆" }, label),
                                            if *got { JUNIMO_SOFT } else { PARCHMENT_BG },
                                            if *got { JUNIMO_GREEN } else { INK_MUTED },
                                        );
                                    }
                                });
                            });
                        }
                        1 => {
                            for c in &rep.grandpa_criteria {
                                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                    ui.horizontal(|ui| {
                                        pixel_badge(
                                            ui,
                                            &format!("{}/{} 分", c.earned, c.max_points),
                                            if c.earned >= c.max_points { JUNIMO_SOFT } else { HONEY_SOFT },
                                            if c.earned >= c.max_points { JUNIMO_GREEN } else { WOOD_DARK },
                                        );
                                        pixel_bold_label(ui, c.label, 13.5, INK_PRIMARY);
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            ui.label(RichText::new(&c.note).size(12.0).color(INK_MUTED));
                                        });
                                    });
                                });
                                ui.add_space(4.0);
                            }
                        }
                        _ => {
                            // JunimoBox Farm Profit & Artisan Actuary Engine
                            stardew_card(ui, CREAM_CARD, HONEY_GOLD, |ui| {
                                pixel_bold_label(ui, "农场产值与加工精算师（按单格日均净利排序）", 15.0, INK_PRIMARY);
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(i18n::localize_str("季节:").as_ref());
                                    for sea in [ProfitSeason::Spring, ProfitSeason::Summer, ProfitSeason::Fall, ProfitSeason::Greenhouse] {
                                        if pixel_chip_button(
                                            ui,
                                            sea.label_cn(),
                                            if self.profit_season == sea { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                        )
                                        .clicked()
                                        {
                                            self.profit_season = sea;
                                            self.profit_days = sea.default_days();
                                        }
                                    }
                                    ui.label(i18n::localize_str("可用天数:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.profit_days).range(1..=112));
                                });
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(i18n::localize_str("肥料:").as_ref());
                                    for f in [FertilizerKind::None, FertilizerKind::SpeedGro, FertilizerKind::DeluxeSpeedGro, FertilizerKind::HyperSpeedGro] {
                                        if pixel_chip_button(
                                            ui,
                                            f.label_cn(),
                                            if self.profit_fert == f { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                                        )
                                        .clicked()
                                        {
                                            self.profit_fert = f;
                                        }
                                    }
                                });
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(i18n::localize_str("加工方式:").as_ref());
                                    for pm in [ProcessMethod::Raw, ProcessMethod::PreservesJar, ProcessMethod::Keg, ProcessMethod::Dehydrator, ProcessMethod::IridiumCask] {
                                        if pixel_chip_button(
                                            ui,
                                            pm.label_cn(),
                                            if self.profit_method == pm { PixelBtnStyle::Wood } else { PixelBtnStyle::Parchment },
                                        )
                                        .clicked()
                                        {
                                            self.profit_method = pm;
                                        }
                                    }
                                    pixel_checkbox(ui, &mut self.profit_tiller, "耕种者(+10%)");
                                    pixel_checkbox(ui, &mut self.calc_artisan, "工匠(+40%)");
                                });
                                ui.add_space(6.0);

                                let rows = calculate_crop_profits(
                                    self.profit_season,
                                    self.profit_days,
                                    self.profit_fert,
                                    self.profit_method,
                                    self.profit_tiller,
                                    self.calc_artisan,
                                );
                                egui::Grid::new("junimo_profit_table")
                                    .striped(true)
                                    .min_col_width(82.0)
                                    .show(ui, |ui| {
                                        for h in ["作物", "收获次数", "加工单价", "单格总净利", "日均收益", "投资回报率"] {
                                            pixel_bold_label(ui, h, 12.0, WOOD_DARK);
                                        }
                                        ui.end_row();
                                        for r in rows.iter().take(10) {
                                            pixel_bold_label(ui, r.name, 12.5, INK_PRIMARY);
                                            ui.label(RichText::new(format!("{} 次", r.harvests)).size(12.0).color(INK_MUTED));
                                            ui.label(RichText::new(format!("{}G", r.unit_sell_price)).size(12.0).color(INK_PRIMARY));
                                            ui.label(
                                                RichText::new(format!("{}G", r.net_profit_per_tile))
                                                    .size(12.0)
                                                    .color(if r.net_profit_per_tile >= 0 { JUNIMO_GREEN } else { BERRY_WARN }),
                                            );
                                            pixel_bold_label(ui, &format!("{:.1} G/天", r.gold_per_day), 12.5, JUNIMO_GREEN);
                                            ui.label(
                                                RichText::new(if r.seed_cost == 0 { "∞".into() } else { format!("{:.0}%", r.roi_pct) })
                                                    .size(12.0)
                                                    .color(INK_MUTED),
                                            );
                                            ui.end_row();
                                        }
                                    });
                            });
                            ui.add_space(8.0);
                            // Battery Charging Calculator + Keg Wine & Gold Clock Countdown Calculator
                            let bat = calculate_battery_charging(
                                self.calc_lightning_rods,
                                self.calc_solar_panels,
                                self.calc_storm_days,
                                self.calc_target_batteries,
                            );
                            stardew_card(ui, CREAM_CARD, JUNIMO_GREEN, |ui| {
                                pixel_bold_label(ui, "电池组 / 避雷针与太阳能板充电计算器", 14.5, INK_PRIMARY);
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(i18n::localize_str("避雷针数量:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.calc_lightning_rods).range(0..=500));
                                    ui.label(i18n::localize_str("太阳能板数量:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.calc_solar_panels).range(0..=500));
                                    ui.label(i18n::localize_str("单季雷雨天数:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.calc_storm_days).range(0..=28));
                                    ui.label(i18n::localize_str("目标电池组:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.calc_target_batteries).range(1..=9999));
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    pixel_badge(ui, &format!("每周预计产出：{:.1} 块电池", bat.batteries_per_week), JUNIMO_SOFT, JUNIMO_LO);
                                    pixel_badge(ui, &format!("达成目标约需：{} 天", bat.days_to_target), HONEY_SOFT, WOOD_DARK);
                                    pixel_badge(ui, &format!("目标总产值：{}", format_gold_compact(bat.total_value_gold)), CREAM_CARD, INK_PRIMARY);
                                });
                            });

                            ui.add_space(8.0);

                            let keg = calculate_keg_profit(
                                self.calc_kegs,
                                self.calc_fruit_price,
                                self.calc_artisan,
                                rep.money,
                            );
                            stardew_card(ui, CREAM_CARD, HONEY_GOLD, |ui| {
                                pixel_bold_label(ui, "小桶酿酒收益与黄金时钟倒计时计算器", 14.5, INK_PRIMARY);
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(i18n::localize_str("小桶数量:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.calc_kegs).range(1..=5000));
                                    ui.label(i18n::localize_str("基础果价:").as_ref());
                                    ui.add(egui::DragValue::new(&mut self.calc_fruit_price).range(10..=2000));
                                    if pixel_chip_button(ui, "上古水果(550G)", PixelBtnStyle::Parchment).clicked() {
                                        self.calc_fruit_price = 550;
                                    }
                                    if pixel_chip_button(ui, "杨桃(750G)", PixelBtnStyle::Parchment).clicked() {
                                        self.calc_fruit_price = 750;
                                    }
                                    ui.label(i18n::localize_str("工匠(+40%):").as_ref());
                                    if toggle_switch(ui, self.calc_artisan).clicked() {
                                        self.calc_artisan = !self.calc_artisan;
                                    }
                                });
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    pixel_badge(ui, &format!("单瓶果酒：{} G", keg.wine_unit_price), HONEY_SOFT, WOOD_DARK);
                                    pixel_badge(ui, &format!("每周总收益：{}", format_gold_compact(keg.weekly_revenue)), JUNIMO_SOFT, JUNIMO_LO);
                                    let clock_lbl = if rep.has_gold_clock || keg.weeks_to_gold_clock == 0 {
                                        "黄金时钟资金已达标 ✓".to_string()
                                    } else {
                                        format!("距黄金时钟(1000万)还需 {} 周", keg.weeks_to_gold_clock)
                                    };
                                    pixel_badge(ui, &clock_lbl, BERRY_SOFT, BERRY_LO);
                                });
                            });
                        }
                    }
                });
            });
    }

    /// Farm Growth Timelapse Generator & Branded UI-Free Game Screenshot Studio
    fn start_timelapse_job(
        &mut self,
        ctx: &egui::Context,
        job: impl FnOnce() -> Result<String, String> + Send + 'static,
    ) {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        match std::thread::Builder::new().name("farm-timelapse".into()).spawn(move || {
            let result = job();
            let _ = tx.send(result);
            ctx.request_repaint();
        }) {
            Ok(_) => self.timelapse_job_rx = Some(rx),
            Err(error) => self.set_status(error.to_string(), true),
        }
    }

    pub(super) fn poll_timelapse_job(&mut self) {
        let Some(rx) = self.timelapse_job_rx.as_ref() else { return };
        let result = match rx.try_recv() {
            Ok(result) => result,
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => Err("延时摄影任务未完成".into()),
        };
        self.timelapse_job_rx = None;
        self.timelapse_frame_count = None;
        match result {
            Ok(msg) => self.set_status(msg, false),
            Err(err) => self.set_status(err, true),
        }
    }

    pub(super) fn render_timelapse_studio_view(&mut self, ui: &mut egui::Ui) {
        if self.save_previews.is_empty() {
            self.save_previews = scan_save_previews(&self.config.all_save_roots());
        }
        if self.timelapse_selected_save.is_none() {
            if let Some(first) = self.save_previews.first() {
                self.timelapse_selected_save = Some((first.saves_root.clone(), first.save_folder.clone()));
            }
        }

        page_header_banner(
            ui,
            PixelIcon::Sparkle,
            "农场全景工坊 · 布局规划与延迟摄影",
            "交互式农场布局规划与洒水/稻草人覆盖预览 · 农场延迟摄影 GIF/MP4/MOV · 品牌相框截图",
            |ui| {
                if pixel_button(
                    ui,
                    "延迟摄影与截图",
                    if self.studio_sub_tab == 0 { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                {
                    self.studio_sub_tab = 0;
                }
                if pixel_button(
                    ui,
                    "全景布局工坊",
                    if self.studio_sub_tab == 1 { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                )
                .clicked()
                {
                    self.studio_sub_tab = 1;
                }
            },
        );
        if self.studio_sub_tab == 1 {
            self.render_farm_planner_subview(ui);
            return;
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            // Save picker + Auto Weekly/Seasonal Capture
            stardew_panel(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_bold_label(ui, "1. 选择农场存档", 15.0, INK_PRIMARY);
                    for card in self.save_previews.clone() {
                        let sel = self.timelapse_selected_save.as_ref().is_some_and(|(root, folder)| {
                            root == &card.saves_root && folder == &card.save_folder
                        });
                        if pixel_chip_button(
                            ui,
                            &truncate_ellipsis(&card.farm_name, 12),
                            if sel { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                        )
                        .clicked()
                        {
                            self.timelapse_selected_save = Some((card.saves_root, card.save_folder));
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, self.config.timelapse_auto_capture).clicked() {
                            self.config.timelapse_auto_capture = !self.config.timelapse_auto_capture;
                            self.config.save();
                        }
                        ui.label(RichText::new(i18n::localize_str("每周/换季自动拍快照:").as_ref()).size(12.0).color(INK_MUTED));
                    });
                });

                if let Some((root, folder)) = self.timelapse_selected_save.clone() {
                    let configured_dir = self.config.default_save_dir.as_deref();
                    if self.timelapse_frame_count.as_ref().is_none_or(|cached| {
                        cached.root != root || cached.folder != folder
                            || cached.configured_dir.as_deref() != configured_dir
                            || cached.updated.elapsed() > Duration::from_secs(3)
                    }) {
                        let legacy_key = crate::companion::sanitize_cache_filename(&folder);
                        // Old filenames have no save-root identity. If two saves collide,
                        // don't silently combine older frames with either of them.
                        let include_legacy = self.save_previews.iter()
                            .filter(|save| crate::companion::sanitize_cache_filename(&save.save_folder)
                                .eq_ignore_ascii_case(&legacy_key))
                            .count() == 1;
                        let library = TimelapseLibrary::new(
                            &root,
                            &folder,
                            crate::live_photo::resolve_output_dir(configured_dir),
                            include_legacy,
                        );
                        self.timelapse_frame_count = Some(TimelapseViewCache {
                            root: root.clone(),
                            folder: folder.clone(),
                            configured_dir: configured_dir.map(Path::to_path_buf),
                            count: library.frame_count(),
                            library,
                            updated: Instant::now(),
                        });
                    }
                    let Some(cached) = &self.timelapse_frame_count else { return };
                    let (library, frame_count) = (cached.library.clone(), cached.count);
                    let busy = self.timelapse_job_rx.is_some();
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        pixel_badge(ui, &format!("{}: {frame_count}", i18n::localize_str("历史快照")), JUNIMO_SOFT, JUNIMO_LO);
                        ui.add_enabled_ui(!busy, |ui| {
                            if pixel_button(ui, "📷 立即解析并拍摄当前农场", PixelBtnStyle::Green).clicked() {
                                let library = library.clone();
                                self.start_timelapse_job(ui.ctx(), move || {
                                    library.capture(&root, &folder)?;
                                    Ok("已拍摄当前农场俯视全景图".to_string())
                                });
                            }
                        });
                        ui.add_enabled_ui(!busy && frame_count > 0, |ui| {
                            for ext in ["gif", "mp4", "mov"] {
                                let label = format!("{} {}", i18n::localize_str("导出"), ext.to_ascii_uppercase());
                                if pixel_chip_button(ui, &label, PixelBtnStyle::Gold).clicked() {
                                    let library = library.clone();
                                    self.start_timelapse_job(ui.ctx(), move || {
                                        let out = export_timelapse_media_to(&library, ext)?;
                                        Ok(format!("✓ 延时摄影已导出至 {}", out.display()))
                                    });
                                }
                            }
                        });
                        if pixel_chip_button(ui, "打开导出目录", PixelBtnStyle::Parchment).clicked() {
                            if let Err(err) = fs::create_dir_all(&library.output_dir) {
                                self.set_status(err.to_string(), true);
                            } else {
                                Self::open_in_finder(&library.output_dir);
                            }
                        }
                        if let Some(old_dir) = library.legacy_dir().filter(|dir| *dir != library.output_dir) {
                            if pixel_chip_button(ui, "打开旧快照目录", PixelBtnStyle::Parchment).clicked() {
                                Self::open_in_finder(old_dir);
                            }
                        }
                        if busy {
                            pixel_badge(ui, "正在处理延时摄影…", HONEY_SOFT, WOOD_DARK);
                        }
                    });
                }
            });

            ui.add_space(10.0);

            // Branded UI-Free In-Game Screenshot Panel
            stardew_panel(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_bold_label(ui, "2. 纯净游戏截图（无 UI 组件 · 自动加 JunimoBox 边框）", 15.0, INK_PRIMARY);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, self.timelapse_auto_frame_border).clicked() {
                            self.timelapse_auto_frame_border = !self.timelapse_auto_frame_border;
                        }
                        ui.label(RichText::new(i18n::localize_str("自动添加 JunimoBox 品牌边框:").as_ref()).size(12.0).color(INK_MUTED));
                    });
                });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if pixel_button(ui, "📸 立即通过伴生 MOD 截取纯净地图画面", PixelBtnStyle::Gold).clicked() {
                        if self.companion.is_live_save_loaded() {
                            self.trigger_save_action(PendingSaveAction::CompanionScreenshot);
                        } else {
                            self.set_status("请先启动游戏并进入存档，伴生 MOD 将自动屏蔽 UI 截取纯净画面", true);
                        }
                    }
                    if pixel_chip_button(ui, "给本地图片加 JunimoBox 边框", PixelBtnStyle::Parchment).clicked() {
                        if let Some(file) = rfd::FileDialog::new()
                            .set_title(crate::i18n::localize_str("选择要添加 JunimoBox 边框的图片").as_ref())
                            .add_filter(crate::i18n::localize_str("图片").as_ref(), &["png", "jpg", "jpeg"])
                            .pick_file()
                        {
                            match frame_existing_screenshot_to(&file, "STARDEW SNAP", self.config.default_save_dir.as_deref()) {
                                Ok(out) => {
                                    Self::open_in_finder(&out);
                                    self.set_status("已生成带 JunimoBox Logo 边框的图片", false);
                                }
                                Err(e) => self.set_status(e, true),
                            }
                        }
                    }
                });
            });
        });
    }

    /// Visual Interactive QWERTY Keyboard Keybind Heatmap (System + Vanilla + All Enabled Mods!)
    pub(super) fn render_keybinds_heatmap_view(&mut self, ui: &mut egui::Ui) {
        if self.keybind_map.is_empty() {
            self.keybind_map = scan_all_keybinds(&self.mods);
        }

        let mut do_rescan = false;
        page_header_banner(
            ui,
            PixelIcon::Gear,
            "全站与 Mod 快捷键热力图",
            "一眼看清系统快捷键、星露谷原版键位与所有已启用 Mod 的按键占用和冲突",
            |ui| {
                if pixel_button(ui, "重新扫描快捷键", PixelBtnStyle::Gold).clicked() {
                    do_rescan = true;
                }
            },
        );
        if do_rescan {
            self.keybind_map = scan_all_keybinds(&self.mods);
            self.set_status("已重新扫描所有已启用 Mod 的 config.json 快捷键", false);
        }

        egui::ScrollArea::vertical().show(ui, |ui| {
            stardew_panel(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_badge(ui, "空闲", PARCHMENT_BG, INK_MUTED);
                    pixel_badge(ui, "系统/原版占用", HONEY_SOFT, WOOD_DARK);
                    pixel_badge(ui, "单 Mod 占用", JUNIMO_SOFT, JUNIMO_LO);
                    pixel_badge(ui, "🔥 多重冲突热区 (2+)", BERRY_WARN, Color32::WHITE);
                });
                ui.add_space(10.0);

                let rows: &[&[&str]] = &[
                    &["ESC", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12"],
                    &["`", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
                    &["TAB", "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
                    &["A", "S", "D", "F", "G", "H", "J", "K", "L", "ENTER"],
                    &["SHIFT", "Z", "X", "C", "V", "B", "N", "M", "CTRL", "ALT", "SPACE"],
                ];

                for row in rows {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        for cap in *row {
                            let entries = self.keybind_map.get(*cap);
                            let cnt = entries.map(|v| v.len()).unwrap_or(0);
                            let has_mod = entries
                                .map(|v| v.iter().any(|e| e.kind == KeybindOwnerKind::Mod))
                                .unwrap_or(false);
                            let (bg, fg) = if cnt >= 2 {
                                (BERRY_WARN, Color32::WHITE)
                            } else if cnt == 1 && has_mod {
                                (JUNIMO_GREEN, Color32::WHITE)
                            } else if cnt == 1 {
                                (HONEY_SOFT, WOOD_DARK)
                            } else {
                                (CREAM_CARD, INK_MUTED)
                            };
                            let w = match *cap {
                                "SPACE" => 92.0,
                                "SHIFT" | "ENTER" => 64.0,
                                "TAB" | "CTRL" | "ESC" => 52.0,
                                _ => 42.0,
                            };
                            let lbl = if cnt > 0 {
                                format!("{cap}\n({cnt})")
                            } else {
                                (*cap).to_string()
                            };
                            let btn = ui
                                .add_sized(
                                    Vec2::new(w, 42.0),
                                    egui::Button::new(RichText::new(lbl).size(11.5).strong().color(fg))
                                        .fill(bg)
                                        .stroke(Stroke::new(
                                            if self.selected_keybind_cap.as_deref() == Some(*cap) { 2.5_f32 } else { 1.5_f32 },
                                            WOOD_BORDER,
                                        )),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if btn.clicked() {
                                self.selected_keybind_cap = Some((*cap).to_string());
                            }
                        }
                    });
                    ui.add_space(4.0);
                }
            });

            ui.add_space(10.0);

            if let Some(cap) = self.selected_keybind_cap.clone() {
                stardew_panel(ui, |ui| {
                    pixel_bold_label(ui, &format!("按键 [{cap}] 占用详情"), 15.0, INK_PRIMARY);
                    ui.add_space(6.0);
                    if let Some(entries) = self.keybind_map.get(&cap) {
                        for e in entries {
                            let (tag, bg, fg) = match e.kind {
                                KeybindOwnerKind::System => ("系统", HONEY_SOFT, WOOD_DARK),
                                KeybindOwnerKind::Vanilla => ("原版", PARCHMENT_DIM, INK_PRIMARY),
                                KeybindOwnerKind::Mod => ("Mod", JUNIMO_SOFT, JUNIMO_LO),
                            };
                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    pixel_badge(ui, tag, bg, fg);
                                    pixel_bold_label(ui, &e.owner, 13.5, INK_PRIMARY);
                                    ui.label(RichText::new(format!("{}  (配置值: {})", e.action, e.key)).size(12.5).color(INK_MUTED));
                                });
                            });
                            ui.add_space(4.0);
                        }
                    } else {
                        ui.label(RichText::new(i18n::localize_str("该按键当前未被任何系统或 Mod 占用，可放心分配。").as_ref()).size(12.5).color(JUNIMO_GREEN));
                    }
                });
            }
        });
    }

    pub(super) fn render_i18n_audit_subview(&mut self, ui: &mut egui::Ui) {
        let scanning = self.i18n_audit_rx.is_some();
        stardew_panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(ui, "Mod 多语言完整度与占位符校验器", 15.0, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let btn_lbl = if scanning { "扫描中…" } else { "重新扫描所有 Mod 多语言" };
                    if pixel_button(ui, btn_lbl, PixelBtnStyle::Gold).clicked() && !scanning {
                        self.start_i18n_audit_scan();
                    }
                });
            });
            ui.label(
                RichText::new(i18n::localize_str("自动对比每个 Mod 的 i18n/default.json 与 zh.json / zh-CN.json，精准定位漏译词条、过期词条、损坏的 {{变量}} 占位符与 JSON 语法错误。").as_ref())
                    .size(12.0)
                    .color(INK_MUTED),
            );
        });
        ui.add_space(8.0);

        if scanning {
            stardew_panel(ui, |ui| {
                ui.label(RichText::new(i18n::localize_str("正在后台扫描所有 Mod 的多语言文件…").as_ref()).size(13.0).color(INK_MUTED));
            });
            return;
        }

        if self.i18n_audit_reports.is_empty() {
            stardew_panel(ui, |ui| {
                ui.label(RichText::new(i18n::localize_str("当前 Mod 库中未发现包含 i18n/default.json 的 Mod。").as_ref()).size(13.0).color(INK_MUTED));
            });
            return;
        }

        egui::ScrollArea::vertical().id_salt("i18n_audit_scroll").show(ui, |ui| {
            for rep in &self.i18n_audit_reports {
                let pct = rep.coverage_pct();
                let col = if rep.syntax_error.is_some() || !rep.broken_token_keys.is_empty() {
                    BERRY_WARN
                } else if pct >= 99.9 {
                    JUNIMO_GREEN
                } else if pct >= 60.0 {
                    HONEY_GOLD
                } else {
                    BERRY_WARN
                };
                stardew_card(ui, CREAM_CARD, col, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_bold_label(ui, &rep.mod_name, 13.5, INK_PRIMARY);
                        pixel_badge(ui, &rep.target_file, PARCHMENT_BG, INK_MUTED);
                        pixel_badge(
                            ui,
                            &format!("{}/{} ({:.0}%)", rep.translated_keys, rep.total_default_keys, pct),
                            if pct >= 99.9 { JUNIMO_SOFT } else { HONEY_SOFT },
                            if pct >= 99.9 { JUNIMO_GREEN } else { WOOD_DARK },
                        );
                        if !rep.missing_keys.is_empty() {
                            pixel_badge(ui, &format!("缺 {} 词条", rep.missing_keys.len()), BERRY_SOFT, BERRY_LO);
                        }
                        if !rep.broken_token_keys.is_empty() {
                            pixel_badge(ui, &format!("占位符异常 {} 处", rep.broken_token_keys.len()), BERRY_WARN, Color32::WHITE);
                        }
                        if !rep.extra_keys.is_empty() {
                            pixel_badge(ui, &format!("冗余 {} 词条", rep.extra_keys.len()), PARCHMENT_DIM, INK_MUTED);
                        }
                    });
                    if let Some(err) = &rep.syntax_error {
                        ui.label(RichText::new(format!("语法异常：{err}")).size(11.5).color(BERRY_WARN));
                    }
                    if !rep.broken_token_keys.is_empty() {
                        let sample: Vec<&str> = rep.broken_token_keys.iter().take(6).map(|s| s.as_str()).collect();
                        ui.label(
                            RichText::new(format!("{{token}} 不一致词条：{}", sample.join(", ")))
                                .size(11.5)
                                .color(BERRY_WARN),
                        );
                    }
                    if !rep.missing_keys.is_empty() {
                        let sample: Vec<&str> = rep.missing_keys.iter().take(6).map(|s| s.as_str()).collect();
                        ui.label(
                            RichText::new(format!("缺失示例：{}", sample.join(", ")))
                                .size(11.5)
                                .color(INK_MUTED),
                        );
                    }
                });
                ui.add_space(5.0);
            }
        });
    }

    pub(super) fn render_farm_planner_subview(&mut self, ui: &mut egui::Ui) {
        let (crops, watered, sprinklers, buildings) = self.farm_planner.stats();
        stardew_panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(ui, "画笔工具：", 13.5, INK_PRIMARY);
                for tool in PlannerTool::all() {
                    let st = if self.planner_tool == *tool { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment };
                    if pixel_chip_button(ui, tool.label_cn(), st).clicked() {
                        self.planner_tool = *tool;
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                pixel_checkbox(ui, &mut self.farm_planner.show_sprinkler_overlay, "显示洒水器灌溉区");
                pixel_checkbox(ui, &mut self.farm_planner.show_scarecrow_overlay, "显示稻草人防护区");
                pixel_checkbox(ui, &mut self.farm_planner.show_junimo_overlay, "显示祝尼魔收获区");
                ui.separator();
                pixel_badge(ui, &format!("农田 {crops}（已灌溉 {watered}）"), JUNIMO_SOFT, JUNIMO_LO);
                pixel_badge(ui, &format!("洒水器 {sprinklers} · 建筑 {buildings}"), HONEY_SOFT, WOOD_DARK);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_chip_button(ui, "导出蓝图 PNG", PixelBtnStyle::Gold).clicked() {
                        if let Some(save_to) = rfd::FileDialog::new()
                            .set_file_name("JunimoBox-Farm-Blueprint.png")
                            .add_filter(crate::i18n::localize_str("PNG 图片").as_ref(), &["png"])
                            .save_file()
                        {
                            match self.farm_planner.export_blueprint_png(&save_to) {
                                Ok(()) => self.set_status(format!("已导出农场布局蓝图：{}", save_to.display()), false),
                                Err(e) => self.set_status(e, true),
                            }
                        }
                    }
                    if pixel_chip_button(ui, "从当前存档导入", PixelBtnStyle::Parchment).clicked() {
                        if let Some((root, folder)) = self.timelapse_selected_save.clone() {
                            match parse_farm_layout_from_xml(&root, &folder) {
                                Ok(snap) => {
                                    self.farm_planner.import_from_snapshot(&snap);
                                    self.set_status("已从当前存档导入建筑与农田坐标到布局工坊", false);
                                }
                                Err(e) => self.set_status(e, true),
                            }
                        }
                    }
                    if pixel_chip_button(ui, "清空画布", PixelBtnStyle::Red).clicked() {
                        self.farm_planner.clear();
                    }
                });
            });
        });
        ui.add_space(6.0);

        // Interactive 42x26 Farm Grid Canvas
        egui::ScrollArea::both().id_salt("farm_planner_canvas_scroll").show(ui, |ui| {
            let cell_sz = 18.0_f32;
            let total_size = Vec2::new(PLANNER_W as f32 * cell_sz, PLANNER_H as f32 * cell_sz);
            let (rect, resp) = ui.allocate_exact_size(total_size, egui::Sense::click_and_drag());
            let painter = ui.painter_at(rect);

            if (resp.clicked() || resp.dragged()) && resp.interact_pointer_pos().is_some() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let gx = ((pos.x - rect.min.x) / cell_sz).floor() as isize;
                    let gy = ((pos.y - rect.min.y) / cell_sz).floor() as isize;
                    if gx >= 0 && gy >= 0 && (gx as usize) < PLANNER_W && (gy as usize) < PLANNER_H {
                        let tool = if ui.input(|i| i.pointer.secondary_down()) {
                            PlannerTool::Eraser
                        } else {
                            self.planner_tool
                        };
                        self.farm_planner.set(gx as usize, gy as usize, tool);
                    }
                }
            }

            for y in 0..PLANNER_H {
                for x in 0..PLANNER_W {
                    let cell_rect = egui::Rect::from_min_size(
                        rect.min + Vec2::new(x as f32 * cell_sz, y as f32 * cell_sz),
                        Vec2::splat(cell_sz),
                    );
                    let cell = self.farm_planner.get(x, y);
                    let mut c = cell.rgba();
                    if cell == PlannerTool::Eraser {
                        if self.farm_planner.show_sprinkler_overlay && self.farm_planner.is_watered(x, y) {
                            c = [104, 178, 188, 255];
                        } else if self.farm_planner.show_junimo_overlay && self.farm_planner.is_in_junimo_range(x, y) {
                            c = [110, 192, 118, 255];
                        } else if self.farm_planner.show_scarecrow_overlay && self.farm_planner.is_protected_by_scarecrow(x, y) {
                            c = [152, 188, 102, 255];
                        }
                    }
                    let fill = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3]);
                    painter.rect_filled(cell_rect, 0.0, fill);
                    painter.rect_stroke(
                        cell_rect,
                        0.0,
                        Stroke::new(0.5_f32, Color32::from_rgba_unmultiplied(40, 28, 16, 55)),
                        egui::StrokeKind::Inside,
                    );
                    let tag = cell.short_tag();
                    if !tag.is_empty() {
                        painter.text(
                            cell_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            tag,
                            egui::FontId::proportional(10.0),
                            Color32::WHITE,
                        );
                    }
                }
            }
        });
    }
}

/// Inline Left-to-Right Horizontal Flowchart for Mod Upstream & Downstream Dependencies!
pub(super) fn render_inline_flowchart(
    ui: &mut egui::Ui,
    mods: &[ModEntry],
    target: &ModEntry,
    enable_dir: &mut Option<String>,
    install_dep: &mut Option<(String, Option<u64>)>,
) {
    let chain = build_dependency_chain(mods, &target.dir_name);
    stardew_card(ui, PARCHMENT_BG, WOOD_BORDER, |ui| {
        ui.horizontal_wrapped(|ui| {
            // Upstream prerequisites -> Current Mod -> Downstream dependents
            if chain.upstream.is_empty() {
                pixel_badge(ui, "无前置", WARM_SURFACE, INK_MUTED);
            } else {
                for node in &chain.upstream {
                    let (bg, fg) = match node.state {
                        DepNodeState::Enabled => (JUNIMO_SOFT, JUNIMO_LO),
                        DepNodeState::DisabledInLibrary => (HONEY_SOFT, WOOD_DARK),
                        DepNodeState::Missing => (BERRY_SOFT, BERRY_LO),
                    };
                    pixel_badge(ui, &node.id_or_name, bg, fg);
                    if node.state == DepNodeState::DisabledInLibrary {
                        if let Some(d) = &node.dir_name {
                            if pixel_chip_button(ui, "开启", PixelBtnStyle::Green).clicked() {
                                *enable_dir = Some(d.clone());
                            }
                        }
                    } else if node.state == DepNodeState::Missing
                        && pixel_chip_button(ui, "安装", PixelBtnStyle::Gold).clicked()
                    {
                        let nid = lookup_known_prereq_nexus_id(&node.id_or_name);
                        *install_dep = Some((node.id_or_name.clone(), nid));
                    }
                    ui.label(RichText::new("──▶").color(WOOD_DARK));
                }
            }

            pixel_badge(ui, &format!("★ {}", target.name), WOOD_DARK, PARCHMENT_HI);

            if !chain.downstream.is_empty() {
                ui.label(RichText::new("──▶").color(WOOD_DARK));
                for child in &chain.downstream {
                    pixel_badge(ui, child, CREAM_CARD, INK_PRIMARY);
                }
            }
        });
    });
}

pub(super) fn render_json_visual_fields_translated(
    ui: &mut egui::Ui,
    val: &mut Value,
    prefix: &str,
    mut translator: Option<&mut TranslateManager>,
    auto_tr: bool,
) {
    if let Value::Object(map) = val {
        for (k, v) in map.iter_mut() {
            let full_key = if prefix.is_empty() {
                k.clone()
            } else {
                format!("{prefix}.{k}")
            };
            let display = match translator.as_deref_mut() {
                Some(tr) => tr.get_or_request(k, auto_tr).to_string(),
                None => full_key.clone(),
            };
            match v {
                Value::Bool(b) => {
                    ui.horizontal(|ui| {
                        if toggle_switch(ui, *b).clicked() {
                            *b = !*b;
                        }
                        ui.label(&display).on_hover_text(&full_key);
                    });
                }
                Value::Number(n) => {
                    ui.horizontal(|ui| {
                        ui.label(&display).on_hover_text(&full_key);
                        if let Some(i) = n.as_i64() {
                            let mut tmp = i;
                            if ui.add(egui::DragValue::new(&mut tmp)).changed() {
                                *n = serde_json::Number::from(tmp);
                            }
                        } else if let Some(f) = n.as_f64() {
                            let mut tmp = f;
                            if ui.add(egui::DragValue::new(&mut tmp).speed(0.1)).changed() {
                                if let Some(num) = serde_json::Number::from_f64(tmp) {
                                    *n = num;
                                }
                            }
                        }
                    });
                }
                Value::String(st) => {
                    ui.horizontal(|ui| {
                        ui.label(&display).on_hover_text(&full_key);
                        ui.text_edit_singleline(st);
                    });
                }
                Value::Object(_) => {
                    ui.collapsing(&display, |ui| {
                        render_json_visual_fields_translated(
                            ui,
                            v,
                            &full_key,
                            translator.as_deref_mut(),
                            auto_tr,
                        );
                    });
                }
                _ => {}
            }
        }
    }
}
