//! Extracted view/controller submodule `backup_view` from `src/app.rs`.

use super::*;

impl JunimoApp {
    /// Save Backup Page: Waterfall Layout + Expanding/Shrinking Clickable Tier Cards (no nested buttons!) + Pie Chart!
    pub(super) fn render_backup_view(&mut self, ui: &mut egui::Ui) {
        page_header_banner(
            ui,
            PixelIcon::SaveBox,
            "存档备份与回滚",
            |ui| {
                self.page_selector(ui);
                if pixel_button(ui, "立即备份", PixelBtnStyle::Green).clicked() {
                    if self.block_while_importing_save() { return; }
                    if let Some(entry) = self.page_entry(ActiveView::Backup) {
                        // Backup/restore operates on the complete root, never a partial snapshot.
                        let root = entry.saves_root.clone();
                        if super::page_saves::current_entry(entry) {
                            self.backup_save_root(&root, "手动备份", false);
                        } else {
                            self.set_status(i18n::localize_str("主存档不可用"), true);
                        }
                    } else if self.has_page_target(ActiveView::Backup) {
                        self.set_status(i18n::localize_str("主存档不可用"), true);
                    } else {
                        self.run_save_backup("手动备份");
                    }
                }
            },
        );

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                self.migration_panel(ui);
                if self.save_migration.writing() { return; }
                ui.add_space(8.0);
                let total_w = ui.available_width();

                // One-Click Rollback to Yesterday (`_old` native Stardew snapshot)
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        pixel_bold_label(ui, "一键回档 · 返回昨天", 16.0, INK_PRIMARY);
                        pixel_badge(ui, "自动保护今日存档", JUNIMO_SOFT, JUNIMO_LO);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "刷新检测", PixelBtnStyle::Parchment).clicked() {
                                self.refresh_backups();
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(i18n::localize_str("直接利用星露谷原生 _old 昨日存档，一键回到昨天（回档前会自动备份今日存档，随时可恢复）。").as_ref())
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                    ui.add_space(6.0);
                    if self.yesterday_saves.is_empty() {
                        ui.label(RichText::new(i18n::localize_str("当前未检测到含 _old 昨日记录的本地存档。").as_ref()).size(12.5).color(INK_MUTED));
                    } else {
                        let mut rollback_req: Option<(PathBuf, String)> = None;
                        for ys in &self.yesterday_saves {
                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    pixel_bold_label(ui, &format!("{} 农场", truncate_ellipsis(&ys.farm_name, 14)), 14.0, INK_PRIMARY);
                                    pixel_badge(ui, &format!("{} → 回到 {}", ys.current_date_label, ys.yesterday_date_label), HONEY_SOFT, WOOD_DARK);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if pixel_chip_button(ui, "⏪ 一键返回昨天", PixelBtnStyle::Gold).clicked() {
                                            rollback_req = Some((ys.saves_root.clone(), ys.save_folder.clone()));
                                        }
                                    });
                                });
                            });
                            ui.add_space(4.0);
                        }
                        if let Some((root, folder)) = rollback_req {
                            if self.is_game_running_any() {
                                self.set_status("Save recovery requires the game to be closed.", true);
                                return;
                            }
                            let broot = self.config.backup_root_dir();
                            match rollback_save_to_yesterday(&root, &folder, &broot, &self.config.backup) {
                                Ok(msg) => {
                                    app_log::log_recovery("BACKUP", &msg);
                                    self.refresh_backups();
                                    self.set_status(msg, false);
                                }
                                Err(err) => self.set_status(err, true),
                            }
                        }
                    }
                });
                ui.add_space(10.0);

                // Save Slimmer Panel (clean orphan modData & invalid item IDs)
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        pixel_bold_label(ui, "存档瘦身（清理残留数据与无效物品 ID）", 15.5, INK_PRIMARY);
                        pixel_badge(ui, "瘦身前自动备份", JUNIMO_SOFT, JUNIMO_LO);
                    });
                    ui.add_space(6.0);
                    let mut slim_req: Option<(PathBuf, String)> = None;
                    ui.horizontal_wrapped(|ui| {
                        for card in &self.save_previews {
                            let lbl = format!("瘦身「{}」", truncate_ellipsis(&card.farm_name, 10));
                            if pixel_chip_button(ui, &lbl, PixelBtnStyle::Parchment).clicked() {
                                slim_req = Some((card.saves_root.clone(), card.save_folder.clone()));
                            }
                        }
                    });
                    if let Some((root, folder)) = slim_req {
                        if self.is_game_running_any() {
                            self.set_status("Save recovery requires the game to be closed.", true);
                            return;
                        }
                        let broot = self.config.backup_root_dir();
                        match slim_stardew_save(&root, &folder, &broot, &self.config.backup) {
                            Ok(rep) => {
                                self.refresh_backups();
                                self.set_status(
                                    format!(
                                        "存档瘦身完成：清理 {} 处残留 modData、{} 项无效条目，节省 {}",
                                        rep.removed_empty_moddata,
                                        rep.removed_invalid_items,
                                        format_bytes(rep.saved_bytes)
                                    ),
                                    false,
                                );
                            }
                            Err(e) => self.set_status(e, true),
                        }
                    }
                });
                ui.add_space(10.0);
                let left_w = (total_w * 0.60 - 8.0).max(360.0);
                let right_w = (total_w - left_w - 14.0).max(240.0);

                ui.horizontal_top(|ui| {
                    // LEFT COLUMN: Expanding/Shrinking 3-Tier Cards + Custom Triggers + Mod Data Backup
                    ui.vertical(|ui| {
                        ui.set_width(left_w);

                        stardew_panel(ui, |ui| {
                            pixel_bold_label(ui, "自动备份策略", 16.0, INK_PRIMARY);
                            ui.add_space(8.0);

                            // Dynamic widths: Selected tier expands to 48%, unselected shrink to 24% each!
                            let inner_w = left_w - 48.0;
                            let tiers = [
                                (BackupTier::Breeze, "轻量", "仅变动时"),
                                (BackupTier::Harvest, "标准", "启动前 + 变动时"),
                                (BackupTier::Iridium, "高频", "含每15分定时"),
                            ];
                            ui.horizontal(|ui| {
                                for (tier, title, sub) in tiers {
                                    let sel = self.config.backup.tier == tier;
                                    let target_frac = if sel { 0.48 } else { 0.24 };
                                    let anim_frac = ui.ctx().animate_value_with_time(
                                        egui::Id::new(("backup_tier_w", title)),
                                        target_frac,
                                        0.24,
                                    );
                                    let card_w = inner_w * anim_frac;
                                    let fill = if sel { JUNIMO_SOFT } else { WARM_SURFACE };
                                    let border = if sel { JUNIMO_GREEN } else { WOOD_BORDER };
                                    let resp = Frame::new()
                                        .fill(fill)
                                        .corner_radius(CornerRadius::ZERO)
                                        .stroke(Stroke::new(if sel { 3.0_f32 } else { 2.0_f32 }, border))
                                        .inner_margin(Margin::symmetric(10, 10))
                                        .show(ui, |ui| {
                                            ui.set_width((card_w - 22.0).max(60.0));
                                            ui.set_min_height(64.0);
                                            ui.vertical(|ui| {
                                                let loc_title = crate::i18n::localize_str(title);
                                                let heading = if sel { format!("✓ {loc_title}") } else { loc_title.into_owned() };
                                                pixel_bold_label(
                                                    ui,
                                                    &heading,
                                                    if sel { 16.5 } else { 14.0 },
                                                    if sel { JUNIMO_GREEN } else { INK_PRIMARY },
                                                );
                                                if sel {
                                                    ui.add_space(4.0);
                                                    ui.label(RichText::new(crate::i18n::localize_str(sub).as_ref()).size(12.5).color(INK_MUTED));
                                                }
                                            });
                                        })
                                        .response
                                        .interact(egui::Sense::click())
                                        .on_hover_cursor(CursorIcon::PointingHand);
                                    if resp.clicked() {
                                        self.config.backup.apply_tier(tier);
                                        self.config.save();
                                    }
                                }
                            });

                            ui.add_space(10.0);
                            let mut changed = false;
                            ui.horizontal_wrapped(|ui| {
                                changed |= pixel_checkbox(ui, &mut self.config.backup.on_launch, "启动前").changed();
                                changed |= pixel_checkbox(ui, &mut self.config.backup.on_mod_action, "Mod变动前").changed();
                                changed |= pixel_checkbox(ui, &mut self.config.backup.periodic_enabled, "定时").changed();
                                if self.config.backup.periodic_enabled {
                                    changed |= ui
                                        .add(egui::DragValue::new(&mut self.config.backup.periodic_minutes).range(5..=60).suffix(crate::i18n::localize_str("分").as_ref()))
                                        .changed();
                                }
                            });
                            if changed {
                                self.config.backup.tier = BackupTier::Custom;
                                self.config.save();
                            }
                        });

                        ui.add_space(10.0);

                        stardew_panel(ui, |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "Mod 数据独立备份", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pixel_chip_button(ui, "全量打包", PixelBtnStyle::Parchment).clicked() {
                                        let r = self.config.backup_root_dir();
                                        if let Ok(s) = create_mod_data_backup(&self.library_dir, &r, true) {
                                            self.refresh_backups();
                                            self.set_status(format!("已全量打包 ({})", format_bytes(s.size_bytes)), false);
                                        }
                                    }
                                    if pixel_chip_button(ui, "轻量打包", PixelBtnStyle::Green).clicked() {
                                        let r = self.config.backup_root_dir();
                                        if let Ok(s) = create_mod_data_backup(&self.library_dir, &r, false) {
                                            self.refresh_backups();
                                            self.set_status(format!("已打包 Mod 数据 ({})", format_bytes(s.size_bytes)), false);
                                        }
                                    }
                                });
                            });
                        });
                    });

                    ui.add_space(12.0);

                    // RIGHT COLUMN: Retention Pie Chart Card!
                    ui.vertical(|ui| {
                        ui.set_width(right_w);
                        stardew_panel(ui, |ui| {
                            pixel_bold_label(ui, "保留份数与占用", 15.5, INK_PRIMARY);
                            ui.add_space(8.0);
                            let mut keep = self.config.backup.max_keep as u32;
                            let est_single = self.saves_size_bytes.max(1_048_576) / 3;
                            let est_total = est_single * keep as u64;
                            ui.vertical_centered(|ui| {
                                pixel_pie_chart(
                                    ui,
                                    keep as f32 / 30.0,
                                    if keep <= 12 { JUNIMO_GREEN } else { HONEY_GOLD },
                                    PARCHMENT_DIM,
                                    &format!("{keep}{}", crate::i18n::localize_str(" 份")),
                                    52.0,
                                );
                                ui.add_space(6.0);
                                ui.label(RichText::new(format!("{} ≈ {}", crate::i18n::localize_str("预计占用"), format_bytes(est_total))).size(12.5).color(INK_MUTED));
                            });
                            ui.add_space(6.0);
                            if ui.add(egui::Slider::new(&mut keep, 1..=30).suffix(crate::i18n::localize_str(" 份").as_ref())).changed() {
                                self.config.backup.max_keep = keep as usize;
                                self.config.save();
                            }
                            ui.add_space(6.0);
                            if pixel_chip_button(ui, "更换存放目录", PixelBtnStyle::Parchment).clicked() {
                                if let Some(dir) = rfd::FileDialog::new().pick_folder() {
                                    self.config.backup.custom_backup_dir = Some(dir);
                                    self.config.save();
                                    self.refresh_backups();
                                }
                            }
                        });
                    });
                });

                ui.add_space(12.0);

                // Snapshots list
                let mut rollback_path: Option<PathBuf> = None;
                stardew_panel(ui, |ui| {
                    pixel_bold_label(ui, &format!("{} ({})", crate::i18n::localize_str("历史快照"), self.backups.len()), 15.5, INK_PRIMARY);
                    ui.add_space(6.0);
                    for snap in &self.backups {
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(&snap.file_name);
                                pixel_badge(ui, &snap.reason, WARM_SURFACE, WOOD_DARK);
                                ui.label(RichText::new(format_bytes(snap.size_bytes)).size(12.0).color(INK_MUTED));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pixel_chip_button(ui, "一键回滚", PixelBtnStyle::Wood).clicked() {
                                        rollback_path = Some(snap.path.clone());
                                    }
                                });
                            });
                        });
                        ui.add_space(4.0);
                    }
                });

                if let Some(p) = rollback_path {
                    if self.is_game_running_any() {
                        self.show_important_notice(
                            "请先关闭星露谷游戏",
                            "检测到星露谷物语或 SMAPI 正在运行，此时回滚可能因文件被占用而失败或损坏存档。请先关闭游戏后再执行回滚。",
                            true,
                        );
                    } else {
                        let fname = p
                            .file_name()
                            .and_then(|s| s.to_str())
                            .unwrap_or("backup.zip")
                            .to_string();
                        let is_mod = fname.starts_with("ModData_");
                        self.pending_rollback = Some((p, fname, is_mod, false));
                    }
                }
            });
    }
}
