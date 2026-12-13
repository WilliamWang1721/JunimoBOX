//! Extracted view/controller submodule `modals` from `src/app.rs`.

use super::*;
use crate::theme::{classic_modal, ClassicModalSpec};

fn category_chip(ui: &mut egui::Ui, label: &str, style: PixelBtnStyle) -> egui::Response {
    let text = i18n::localize_str(label);
    let width = ui.painter().layout_no_wrap(
        text.clone().into_owned(), egui::FontId::proportional(14.0), INK_PRIMARY,
    ).size().x + 18.0;
    let size = Vec2::new(width.min(ui.available_width()), 28.0);
    pixel_button_sized(ui, label, style, size).on_hover_text(text)
}

fn preset_icon_tile(ui: &mut egui::Ui, icon: ModBadgeIcon, active: bool) -> egui::Response {
    // Reserve one whole square before painting. Nested horizontal frames size
    // themselves to the rest of the row and can defeat the parent's wrapping.
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(36.0), egui::Sense::click());
    let highlighted = active || response.hovered() || response.has_focus();
    let bg = if highlighted { JUNIMO_SOFT } else { PARCHMENT_BG };
    let stroke = if active { Stroke::new(2.5_f32, JUNIMO_GREEN) } else { Stroke::new(1.5_f32, WOOD_BORDER) };
    ui.painter().rect(rect, 3.0, bg, stroke, egui::StrokeKind::Inside);
    let mut tile = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(8.0)));
    draw_mod_badge_icon(&mut tile, icon, 2.0);
    let label = i18n::localize_str(icon.label());
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, active, label.as_ref()));
    response.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(label)
}

fn render_skin_preview_tiles(ui: &mut egui::Ui, textures: &[(String, String, egui::TextureHandle)]) {
    if textures.is_empty() {
        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
            ui.label(
                RichText::new(i18n::localize_str("该 Mod 中未找到可解码的 PNG/XNB 贴图。").as_ref())
                    .color(INK_MUTED),
            );
        });
        return;
    }

    const GAP: f32 = 8.0;
    let grid_width = (ui.available_width() - 4.0).max(1.0); // room for the tile shadow
    let columns = (((grid_width + GAP) / (154.0 + GAP)).floor() as usize).clamp(1, 4);
    let tile_width = ((grid_width - GAP * (columns - 1) as f32) / columns as f32).floor();
    for row in textures.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(GAP, 4.0);
            for (label, target, texture) in row {
                metro_tile(ui, tile_width, 188.0, CREAM_CARD, None, |ui| {
                    let (stage, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 126.0), egui::Sense::hover());
                    if ui.is_rect_visible(stage) {
                        let mut sh = PixelShapes::new();
                        crate::theme::pixel_box(
                            &mut sh, stage, crate::theme::PARCHMENT_OUTER, WOOD_BORDER, 1.0, 2.0,
                        );
                        sh.paint(ui.painter());

                        // Center each image on the stage and preserve the native
                        // pixel aspect ratio, rather than stretching to a square.
                        let texture_size = texture.size_vec2();
                        let inner_size = stage.shrink(6.0).size();
                        let scale = (inner_size.x / texture_size.x.max(1.0))
                            .min(inner_size.y / texture_size.y.max(1.0))
                            .min(2.0)
                            .max(0.0);
                        if scale > 0.0 {
                            let image = egui::Rect::from_center_size(stage.center(), texture_size * scale);
                            ui.painter().image(
                                texture.id(),
                                image,
                                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        }
                    }
                    ui.add(
                        egui::Label::new(RichText::new(label).size(12.0).strong().color(INK_PRIMARY))
                            .truncate(),
                    );
                    if !target.is_empty() {
                        ui.add(
                            egui::Label::new(RichText::new(target).size(10.5).color(INK_MUTED))
                                .truncate(),
                        );
                    }
                });
            }
        });
        ui.add_space(GAP);
    }
}

impl JunimoApp {
    pub(super) fn render_destructive_confirm_modals(&mut self, ctx: &egui::Context) {
        // 1. Batch Delete Confirmation Modal
        if let Some((targets, focus_init)) = self.pending_batch_delete.clone() {
            let mut do_cancel = stardew_modal_backdrop(ctx, "batch_del_dim", 185);
            let mut do_confirm = false;
            let total = targets.len();
            egui::Area::new(egui::Id::new("batch_del_confirm_modal"))
                .sense(modal_pointer_sense())
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(480.0);
                    stardew_panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            pixel_badge(ui, "危险操作", BERRY_WARN, Color32::WHITE);
                            pixel_bold_label(
                                ui,
                                &format!("{} ({total})", i18n::localize_str("确认批量删除 Mod")),
                                17.5,
                                INK_PRIMARY,
                            );
                        });
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(
                                i18n::localize_str("以下选中的 Mod 文件夹将被移入系统回收站（若不支持回收站则直接删除）：").as_ref(),
                            )
                            .size(13.0)
                            .color(INK_PRIMARY),
                        );
                        ui.add_space(6.0);
                        stardew_card(ui, PARCHMENT_INPUT, WOOD_BORDER, |ui| {
                            for (_, name) in targets.iter().take(5) {
                                ui.label(RichText::new(format!("• {name}")).size(12.5).color(INK_PRIMARY));
                            }
                            if total > 5 {
                                ui.label(
                                    RichText::new(format!(
                                        "… {} {}",
                                        i18n::localize_str("以及其余"),
                                        total - 5
                                    ))
                                    .size(12.0)
                                    .color(INK_MUTED),
                                );
                            }
                        });
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let cancel_resp = pixel_button(ui, "取消", PixelBtnStyle::Parchment);
                            if !focus_init {
                                cancel_resp.request_focus();
                            }
                            if cancel_resp.clicked() {
                                do_cancel = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_button(ui, "确认移入回收站", PixelBtnStyle::Red).clicked() {
                                    do_confirm = true;
                                }
                            });
                        });
                    });
                });

            if let Some((_, ref mut inited)) = self.pending_batch_delete {
                *inited = true;
            }
            if do_cancel {
                self.pending_batch_delete = None;
            } else if do_confirm {
                self.pending_batch_delete = None;
                self.maybe_backup_on_action("批量删除Mod前");
                let mut removed = 0usize;
                let mut failed: Vec<String> = Vec::new();
                for (dir, name) in targets {
                    if let Some(m) = self.mods.iter().find(|x| x.dir_name == dir).cloned() {
                        match delete_mod(&m) {
                            Ok(()) => {
                                self.profiles.remove_mod_from_all_profiles(&m.dir_name);
                                removed += 1;
                            }
                            Err(e) => failed.push(format!("{name}: {e}")),
                        }
                    }
                }
                self.selected_mod_dirs.clear();
                self.reload_mods();
                if failed.is_empty() {
                    self.set_status(format!("已将 {removed} 个 Mod 移入回收站"), false);
                } else {
                    self.show_important_notice(
                        "部分 Mod 删除失败",
                        format!("成功移除 {removed} 个，失败 {} 个：\n{}", failed.len(), failed.join("\n")),
                        true,
                    );
                }
            }
        }

        // 2. Backup Rollback Confirmation Modal
        if let Some((path, fname, is_mod, focus_init)) = self.pending_rollback.clone() {
            let mut do_cancel = stardew_modal_backdrop(ctx, "rollback_dim", 185);
            let mut do_confirm = false;
            egui::Area::new(egui::Id::new("rollback_confirm_modal"))
                .sense(modal_pointer_sense())
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(480.0);
                    stardew_panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            pixel_badge(ui, "回滚确认", BERRY_WARN, Color32::WHITE);
                            pixel_bold_label(
                                ui,
                                i18n::localize_str("确认覆盖并回滚到此备份？").as_ref(),
                                17.5,
                                INK_PRIMARY,
                            );
                        });
                        ui.add_space(8.0);
                        stardew_card(ui, PARCHMENT_INPUT, WOOD_BORDER, |ui| {
                            ui.label(RichText::new(&fname).size(13.0).strong().color(INK_PRIMARY));
                            ui.add_space(4.0);
                            let desc_key = if is_mod {
                                "回滚前将备份整个 Mod 库，再用此快照还原对应文件。"
                            } else {
                                "回滚前将自动为当前存档创建保护快照，随后用此快照覆盖当前存档目录。"
                            };
                            ui.label(
                                RichText::new(i18n::localize_str(desc_key).as_ref())
                                    .size(12.5)
                                    .color(INK_MUTED),
                            );
                        });
                        ui.add_space(12.0);
                        ui.horizontal(|ui| {
                            let cancel_resp = pixel_button(ui, "取消", PixelBtnStyle::Parchment);
                            if !focus_init {
                                cancel_resp.request_focus();
                            }
                            if cancel_resp.clicked() {
                                do_cancel = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_button(ui, "确认回滚", PixelBtnStyle::Red).clicked() {
                                    do_confirm = true;
                                }
                            });
                        });
                    });
                });

            if let Some((_, _, _, ref mut inited)) = self.pending_rollback {
                *inited = true;
            }
            if do_cancel {
                self.pending_rollback = None;
            } else if do_confirm {
                self.pending_rollback = None;
                if self.is_game_running_any() {
                    self.show_important_notice(
                        "回滚已中止",
                        "检测到星露谷物语或 SMAPI 正在运行，请先关闭游戏后再执行回滚。",
                        true,
                    );
                } else if is_mod {
                    let r = self.config.backup_root_dir();
                    if let Err(e) = create_mod_data_backup(&self.library_dir, &r, true) {
                        self.show_important_notice(
                            "回滚已中止",
                            format!("回滚前自动保护当前 Mod 数据失败：{e}"),
                            true,
                        );
                    } else {
                        match restore_mod_data_backup(&path, &self.library_dir) {
                            Ok(cnt) => {
                                self.reload_mods();
                                self.refresh_backups();
                                self.set_status(format!("已还原 {cnt} 个 Mod 文件"), false);
                            }
                            Err(e) => self.show_important_notice("Mod 数据回滚失败", e, true),
                        }
                    }
                } else if let Some(saves_dir) = crate::backup::locate_snapshot_root(
                    &path, &self.config.save_restore_roots(),
                ) {
                    let r = self.config.backup_root_dir();
                    match restore_save_backup(&path, &saves_dir, &r, &self.config.backup) {
                        Ok(()) => {
                            self.refresh_backups();
                            self.set_status("存档已回滚（已自动保护原存档）", false);
                        }
                        Err(e) => self.show_important_notice("存档回滚失败", e, true),
                    }
                } else {
                    self.show_important_notice("存档回滚失败", "Cannot identify the save root for this snapshot.", true);
                }
            }
        }
    }

    pub(super) fn render_alert_detail_modal(&mut self, ctx: &egui::Context) {
        let Some(idx) = self.selected_alert_modal else {
            return;
        };
        if idx >= self.smart_alerts.len() {
            self.selected_alert_modal = None;
            return;
        }
        let alert = self.smart_alerts[idx].clone();
        let (cat_badge, explanation, steps) = alert.plain_diagnosis();

        let mut close_now = stardew_modal_backdrop(ctx, "alert_diag_dim", 175);
        let mut run_fix = false;
        let mut dismiss_now = false;

        egui::Area::new(egui::Id::new("alert_diag_modal"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(580.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Alert, 2.2);
                        pixel_bold_label(ui, "错误详情与智能诊断", 17.0, INK_PRIMARY);
                        pixel_badge(
                            ui,
                            cat_badge,
                            if alert.severity == AlertSeverity::Error { BERRY_SOFT } else { HONEY_SOFT },
                            if alert.severity == AlertSeverity::Error { BERRY_WARN } else { WOOD_DARK },
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                close_now = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    pixel_bold_label(ui, &alert.title, 14.5, INK_PRIMARY);
                    if !alert.mod_name.is_empty() {
                        ui.label(RichText::new(format!("Mod: {}", alert.mod_name)).size(12.0).color(INK_MUTED));
                    }
                    ui.add_space(8.0);
                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        ui.label(RichText::new(&explanation).size(13.0).color(INK_PRIMARY));
                    });
                    ui.add_space(8.0);
                    pixel_bold_label(ui, "解决步骤", 13.5, INK_PRIMARY);
                    ui.add_space(4.0);
                    for (si, step) in steps.iter().enumerate() {
                        ui.horizontal_wrapped(|ui| {
                            pixel_badge(ui, &format!("{}", si + 1), JUNIMO_SOFT, JUNIMO_LO);
                            ui.label(RichText::new(step).size(12.5).color(INK_PRIMARY));
                        });
                        ui.add_space(2.0);
                    }
                    if !alert.raw.trim().is_empty() {
                        ui.add_space(6.0);
                        Frame::new()
                            .fill(TERM_BG)
                            .stroke(Stroke::new(1.5_f32, crate::theme::WOOD_OUTLINE))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                egui::ScrollArea::vertical().id_salt("alert_raw_scroll").max_height(72.0).show(ui, |ui| {
                                    ui.label(RichText::new(&alert.raw).monospace().size(11.0).color(TERM_TEXT));
                                });
                            });
                    }
                    ui.add_space(10.0);
                    ui.horizontal_wrapped(|ui| {
                        if alert.fix != AutoFix::None
                            && pixel_button(ui, "一键自动修复", PixelBtnStyle::Green).clicked()
                        {
                            run_fix = true;
                            close_now = true;
                        }
                        if alert.severity == AlertSeverity::Error {
                            let bisect_style = if alert.fix == AutoFix::None {
                                PixelBtnStyle::Red
                            } else {
                                PixelBtnStyle::Wood
                            };
                            if pixel_button(ui, "启动二分法定位器", bisect_style)
                                .on_hover_text(i18n::localize_str("未知崩溃或频繁闪退时，通过二分法快速锁定冲突 Mod").as_ref())
                                .clicked()
                            {
                                self.view = ActiveView::Mods;
                                self.mods_sub_tab = 3;
                                self.view_switched_at = Instant::now();
                                close_now = true;
                            }
                        }
                        if pixel_button(ui, "忽略", PixelBtnStyle::Parchment).clicked() {
                            dismiss_now = true;
                            close_now = true;
                        }
                        if pixel_button(ui, "SMAPI 终端", PixelBtnStyle::Gold).clicked() {
                            self.view = ActiveView::SmapiTerminal;
                            self.view_switched_at = Instant::now();
                            close_now = true;
                        }
                    });
                });
            });

        if run_fix {
            self.apply_autofix(idx);
        } else if dismiss_now {
            if let Some(a) = self.smart_alerts.get_mut(idx) {
                a.resolved = true;
            }
        }
        if close_now {
            self.selected_alert_modal = None;
        }
    }

    pub(super) fn render_dep_board_modal(&mut self, ctx: &egui::Context) {
        let Some(target_dir) = self.dep_board_mod_dir.clone() else {
            return;
        };
        let Some(target_mod) = self.mods.iter().find(|m| m.dir_name == target_dir).cloned() else {
            self.dep_board_mod_dir = None;
            return;
        };
        let chain = build_dependency_chain(&self.mods, &target_dir);

        let mut close_now = stardew_modal_backdrop(ctx, "dep_board_dim", 175);
        let mut jump_to_name: Option<String> = None;
        let mut install_dep_id: Option<String> = None;
        let mut enable_dir: Option<String> = None;

        egui::Area::new(egui::Id::new("dep_board_modal"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(640.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Chest, 2.2);
                        pixel_bold_label(ui, "依赖关系看板", 17.0, INK_PRIMARY);
                        pixel_badge(ui, &target_mod.name, HONEY_SOFT, WOOD_DARK);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                close_now = true;
                            }
                        });
                    });
                    ui.add_space(8.0);

                    egui::ScrollArea::vertical().id_salt("dep_board_scroll").max_height(420.0).show(ui, |ui| {
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            pixel_bold_label(ui, &format!("前置依赖 ({})", chain.upstream.len()), 14.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            if chain.upstream.is_empty() {
                                ui.label(RichText::new(i18n::localize_str("该模组不依赖其他前置模组。").as_ref()).size(12.5).color(INK_MUTED));
                            } else {
                                for node in &chain.upstream {
                                    ui.horizontal(|ui| {
                                        match node.state {
                                            DepNodeState::Enabled | DepNodeState::DisabledInLibrary => {
                                                let is_en = node.state == DepNodeState::Enabled;
                                                pixel_badge(
                                                    ui,
                                                    if is_en { "已启用" } else { "已停用" },
                                                    if is_en { JUNIMO_SOFT } else { HONEY_SOFT },
                                                    if is_en { JUNIMO_GREEN } else { WOOD_DARK },
                                                );
                                                let r = ui
                                                    .add(egui::Label::new(RichText::new(&node.id_or_name).size(13.0).strong().color(INK_PRIMARY)).sense(egui::Sense::click()))
                                                    .on_hover_cursor(CursorIcon::PointingHand);
                                                if r.clicked() {
                                                    jump_to_name = Some(node.id_or_name.clone());
                                                    close_now = true;
                                                }
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    if pixel_chip_button(ui, "立即定位", PixelBtnStyle::Parchment).clicked() {
                                                        jump_to_name = Some(node.id_or_name.clone());
                                                        close_now = true;
                                                    }
                                                    if !is_en {
                                                        if let Some(dn) = &node.dir_name {
                                                            if pixel_chip_button(ui, "启用", PixelBtnStyle::Green).clicked() {
                                                                enable_dir = Some(dn.clone());
                                                            }
                                                        }
                                                    }
                                                });
                                            }
                                            DepNodeState::Missing => {
                                                pixel_badge(ui, "未安装", BERRY_SOFT, BERRY_LO);
                                                ui.label(RichText::new(&node.id_or_name).size(13.0).strong().color(BERRY_WARN));
                                                if let Some(ce) = self.compat_db.lookup_any(std::slice::from_ref(&node.id_or_name)) {
                                                    pixel_badge(ui, ce.status.label_cn(), HONEY_SOFT, WOOD_DARK);
                                                }
                                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                    if pixel_chip_button(ui, "一键安装", PixelBtnStyle::Green).clicked() {
                                                        install_dep_id = Some(node.id_or_name.clone());
                                                        close_now = true;
                                                    }
                                                });
                                            }
                                        }
                                    });
                                    ui.add_space(3.0);
                                }
                            }
                        });

                        ui.add_space(8.0);

                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            pixel_bold_label(ui, &format!("被以下模组依赖 ({})", chain.downstream.len()), 14.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            if chain.downstream.is_empty() {
                                ui.label(RichText::new(i18n::localize_str("当前没有其他已安装模组依赖它。").as_ref()).size(12.5).color(INK_MUTED));
                            } else {
                                for dname in &chain.downstream {
                                    let found = self.mods.iter().find(|m| &m.name == dname);
                                    let is_en = found.map(|m| m.enabled).unwrap_or(false);
                                    ui.horizontal(|ui| {
                                        pixel_badge(
                                            ui,
                                            if is_en { "已启用" } else { "已停用" },
                                            if is_en { JUNIMO_SOFT } else { HONEY_SOFT },
                                            if is_en { JUNIMO_GREEN } else { WOOD_DARK },
                                        );
                                        let r = ui
                                            .add(egui::Label::new(RichText::new(dname).size(13.0).strong().color(INK_PRIMARY)).sense(egui::Sense::click()))
                                            .on_hover_cursor(CursorIcon::PointingHand);
                                        if r.clicked() {
                                            jump_to_name = Some(dname.clone());
                                            close_now = true;
                                        }
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if pixel_chip_button(ui, "立即定位", PixelBtnStyle::Parchment).clicked() {
                                                jump_to_name = Some(dname.clone());
                                                close_now = true;
                                            }
                                        });
                                    });
                                    ui.add_space(3.0);
                                }
                            }
                        });
                    });
                });
            });

        if let Some(dn) = enable_dir {
            if let Some(m) = self.mods.iter().find(|x| x.dir_name == dn).cloned() {
                if !m.enabled {
                    let _ = crate::mods::toggle_mod(&m);
                    self.reload_mods();
                }
            }
        }
        if let Some(name) = jump_to_name {
            self.filter = FilterTab::All;
            self.search = name;
        }
        if let Some(dep_id) = install_dep_id {
            self.install_or_open_missing_dep(&dep_id);
        }
        if close_now {
            self.dep_board_mod_dir = None;
        }
    }

    pub(super) fn render_bg_tasks_modal(&mut self, ctx: &egui::Context) {
        if !self.show_bg_tasks_modal {
            return;
        }
        let mut close_now = stardew_modal_backdrop(ctx, "bg_tasks_dim", 175);
        let mut clear_done = false;

        egui::Area::new(egui::Id::new("bg_tasks_modal"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(600.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Gear, 2.2);
                        pixel_bold_label(ui, "后台任务", 17.0, INK_PRIMARY);
                        pixel_badge(ui, &format!("{} 项", self.bg_tasks.len()), HONEY_SOFT, WOOD_DARK);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                close_now = true;
                            }
                            if pixel_chip_button(ui, "清理已结束", PixelBtnStyle::Parchment).clicked() {
                                clear_done = true;
                            }
                        });
                    });
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical().id_salt("bg_tasks_scroll").max_height(380.0).show(ui, |ui| {
                        if self.bg_tasks.is_empty() {
                            ui.label(RichText::new(i18n::localize_str("当前没有后台任务记录。下载 Mod、检查更新或同步兼容性库时会自动出现在这里。").as_ref()).size(12.5).color(INK_MUTED));
                        } else {
                            for task in &self.bg_tasks {
                                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                    ui.horizontal(|ui| {
                                        let (bg, fg) = match task.status {
                                            BgTaskStatus::Running => (Color32::from_rgb(218, 236, 250), Color32::from_rgb(28, 72, 148)),
                                            BgTaskStatus::Completed => (JUNIMO_SOFT, JUNIMO_LO),
                                            BgTaskStatus::Error => (BERRY_SOFT, BERRY_LO),
                                            BgTaskStatus::Paused => (HONEY_SOFT, WOOD_DARK),
                                            BgTaskStatus::Terminated => (PARCHMENT_DIM, INK_MUTED),
                                        };
                                        pixel_badge(ui, task.status.label(), bg, fg);
                                        pixel_bold_label(ui, &task.title, 13.5, INK_PRIMARY);
                                    });
                                    if !task.detail.is_empty() {
                                        ui.label(RichText::new(&task.detail).size(11.5).color(INK_MUTED));
                                    }
                                    if task.status == BgTaskStatus::Running {
                                        ui.add_space(3.0);
                                        pixel_progress_bar(ui, task.progress.clamp(0.0, 1.0), &format!("{:.0}%", task.progress * 100.0), JUNIMO_GREEN);
                                    }
                                });
                                ui.add_space(5.0);
                            }
                        }
                    });
                });
            });

        if clear_done {
            self.bg_tasks.retain(|t| matches!(t.status, BgTaskStatus::Running | BgTaskStatus::Paused));
        }
        if close_now {
            self.show_bg_tasks_modal = false;
        }
    }

    /// Per-view first-time onboarding banner modeled after the left-tab spotlight tour.
    /// Automatically injects non-interactive demo data when the view has no real data yet,
    /// and clears the demo data permanently once the user completes or skips that view's guide.
    pub(super) fn render_view_first_time_guide(&mut self, ui: &mut egui::Ui, view_key: &str, has_real_data: bool) {
        if self.show_onboarding
            || self.tour.is_some()
            || self.config.seen_view_guides.iter().any(|k| k == view_key)
        {
            return;
        }
        let ctx = ui.ctx().clone();
        type ViewGuideSpec<'a> = (
            ActiveView,
            PixelIcon,
            (&'static str, &'static str),
            &'a [(&'static str, &'static str, &'static str, &'static str)],
            (&'static str, &'static str),
        );
        let (target_view, icon, title_pair, steps, demo_pair): ViewGuideSpec<'_> = match view_key {
            "wiki" => (
                ActiveView::Wiki,
                PixelIcon::Book,
                ("星露谷百科 · 引导", "Stardew Wiki · Guide"),
                &[
                    (
                        "快速检索与离线缓存",
                        "Fast Search & Offline Cache",
                        "输入物品、村民或任务名直接按回车，自动直达词条并缓存到本地，断网也能随时查阅。",
                        "Type an item, villager, or quest and press Enter. Pages are cached locally for instant offline reading.",
                    ),
                    (
                        "排版与快捷导航",
                        "Typography & Shortcuts",
                        "可调节字体、字号与字距，支持 Cmd+[ / Cmd+] 与 Alt+←/→ 快速前进后退。",
                        "Customize font, size, and spacing, and navigate history with Cmd+[ / Cmd+] or Alt+Left/Right.",
                    ),
                ],
                (
                    "示例词条：铱锭 (Iridium Bar) — 售价 1,000g · 熔炼 5 个铱矿石 + 1 个煤炭",
                    "Sample Entry: Iridium Bar — Sell Price 1,000g · Smelt 5 Iridium Ore + 1 Coal",
                ),
            ),
            "farm" => (
                ActiveView::Dashboard,
                PixelIcon::Parsnip,
                ("农场看板 · 引导", "Farm Dashboard · Guide"),
                &[
                    (
                        "实时与离线同步",
                        "Live & Offline Sync",
                        "运行游戏时通过伴生 MOD 实时更新今日运势、天气、出货箱预估与每日待办。",
                        "When the game is running, the Companion Mod streams live luck, weather, shipping bin value, and daily chores.",
                    ),
                    (
                        "关闭游戏也能回看",
                        "Offline Snapshot",
                        "退出游戏后自动保留上次快照，随时查看作物成熟时间与季节日历。",
                        "After closing the game, your latest farm snapshot stays readable anytime without launching Stardew.",
                    ),
                ],
                (
                    "示例农场：星露农场 · 春季第 14 天 · 运势：精灵们非常开心 · 出货箱 18,450g",
                    "Sample Farm: Starfall Farm · Spring 14 · Luck: Very Happy · Shipping Bin 18,450g",
                ),
            ),
            "checkup" => (
                ActiveView::Checkup,
                PixelIcon::Stardrop,
                ("进度中心 · 引导", "Perfection Tracker · Guide"),
                &[
                    (
                        "100% 完美度追踪",
                        "100% Perfection Tracking",
                        "自动扫描本地存档，拆解社区中心、博物馆、金核桃、星之果实与爷爷的蜡烛。",
                        "Automatically scans local saves to track Community Center, Museum, Golden Walnuts, Stardrops, and Grandpa's Candles.",
                    ),
                    (
                        "收益精算器",
                        "Profit Calculator",
                        "内置酿酒与加工收益计算器，帮你一键规划最高利润的作物与工匠路线。",
                        "Includes a built-in artisan & keg profit calculator to plan your highest-yield crops.",
                    ),
                ],
                (
                    "示例完美度：78% · 爷爷的蜡烛 4/4 · 黄金时钟：未建造 · 博物馆：88/95",
                    "Sample Perfection: 78% · Grandpa's Candles 4/4 · Golden Clock: Not Built · Museum: 88/95",
                ),
            ),
            "mods" => (
                ActiveView::Mods,
                PixelIcon::Chest,
                ("MOD 库 · 引导", "Mod Library · Guide"),
                &[
                    (
                        "拖拽安装与一键详情",
                        "Drag-to-Install & Unified Details",
                        "将压缩包或文件夹拖入窗口即可入库；点击任意模组卡片直接打开整合式详情，集中管理版本、依赖与配置。",
                        "Drop archives or folders anywhere to install. Click any mod card to open unified details for versions, dependencies, and config.",
                    ),
                    (
                        "多选批量操作与自定义标签",
                        "Multi-Select & Custom Tags",
                        "点击顶部「多选」可批量启用、禁用或删除模组；还能自由新建专属标签与分类，右上角可随时查看后台任务。",
                        "Use Multi-Select in the toolbar to batch enable, disable, or delete mods, create your own tags, and track background tasks in the top-right.",
                    ),
                ],
                (
                    "示例模组：Content Patcher v2.5.0 [核心框架 · 已启用] | Stardew Valley Expanded v1.15 [大型扩展]",
                    "Sample Mods: Content Patcher v2.5.0 [Framework · Enabled] | Stardew Valley Expanded v1.15 [Expansion]",
                ),
            ),
            _ => (
                ActiveView::P2p,
                PixelIcon::Coop,
                ("多人联机 · 引导", "Multiplayer · Guide"),
                &[
                    (
                        "零服务器加密直连",
                        "Direct Encrypted P2P",
                        "支持局域网自动发现、STUN P2P 打洞与 Tailscale 异地组网，无需公网 IP。",
                        "Supports LAN discovery, STUN P2P hole-punching, and Tailscale mesh networking with zero dedicated servers.",
                    ),
                    (
                        "Mod 一致性校验",
                        "Mod Parity Check",
                        "联机前自动比对双方 Mod 清单，缺失模组支持点对点加密直传。",
                        "Automatically compares mod lists before joining and transfers missing mods securely peer-to-peer.",
                    ),
                ],
                (
                    "示例房间：鹈鹕镇好友联机 · 通道：Tailscale Mesh (28ms) · 双方 Mod 完全一致 (42 个)",
                    "Sample Room: Pelican Town Co-op · Tailscale Mesh (28ms) · 42/42 Mods Match",
                ),
            ),
        };

        let step_idx = self.view_guide_step.min(steps.len().saturating_sub(1));
        let (st_zh, st_en, body_zh, body_en) = steps[step_idx];
        let screen = ctx.screen_rect();
        let time = ctx.input(|i| i.time) as f32;
        let focused = ctx.input(|i| i.focused);
        ctx.request_repaint_after(std::time::Duration::from_millis(if focused { 33 } else { 400 }));

        // Determine spotlight target rect: step 0 spotlights the view's sidebar tab;
        // step 1+ spotlights the top action region of the current content area.
        let nav_rect = self
            .tour_anchors
            .get(&TourAnchor::Nav(target_view))
            .copied()
            .unwrap_or_else(|| {
                egui::Rect::from_min_size(egui::Pos2::new(screen.left() + 12.0, screen.top() + 120.0), egui::Vec2::new(136.0, 38.0))
            });
        let content_rect = ui.available_rect_before_wrap();
        let header_rect = egui::Rect::from_min_size(
            egui::Pos2::new(content_rect.left().max(screen.left() + 160.0), content_rect.top().max(screen.top() + 48.0)),
            egui::Vec2::new((content_rect.width() - 16.0).clamp(240.0, 560.0), 72.0),
        );
        let since = self.view_switched_at.elapsed().as_secs_f32();
        let anim_k = onboarding::ease_out_cubic((since / 0.35).clamp(0.0, 1.0));
        let target_hole = if step_idx == 0 {
            nav_rect.expand(5.0)
        } else {
            header_rect.expand(4.0)
        };
        let prev_hole = if step_idx == 0 { nav_rect.expand(12.0) } else { nav_rect.expand(5.0) };
        let hole = onboarding::lerp_rect(prev_hole, target_hole, anim_k);

        let mut finish_guide = false;
        let mut next_step = false;
        let mut prev_step = false;
        ctx.input(|i| {
            if i.key_pressed(egui::Key::Escape) {
                finish_guide = true;
            } else if i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::Enter) {
                if step_idx + 1 < steps.len() {
                    next_step = true;
                } else {
                    finish_guide = true;
                }
            } else if i.key_pressed(egui::Key::ArrowLeft) && step_idx > 0 {
                prev_step = true;
            }
        });

        let right_side = hole.right() + 56.0 + 320.0 < screen.right() - 8.0;

        // Dimmed backdrop + glowing animated cutout + bouncing pointer
        egui::Area::new(egui::Id::new(("view_guide_dim", view_key)))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .movable(false)
            .constrain(false)
            .show(&ctx, |ui| {
                let resp = ui.allocate_rect(screen, modal_pointer_sense());
                let over_hole = resp.hover_pos().is_some_and(|p| hole.contains(p));
                if over_hole {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() && over_hole {
                    if step_idx + 1 < steps.len() {
                        next_step = true;
                    } else {
                        finish_guide = true;
                    }
                }
                onboarding::paint_spotlight(ui.painter(), screen, hole, time);
                if step_idx == 0 {
                    onboarding::paint_pointer(ui.painter(), hole, right_side, time);
                }
            });

        // Floating wood-framed coachmark bubble
        let bubble_w = 340.0_f32.min(screen.width() - 32.0);
        let (pos, pivot) = if step_idx == 0 {
            if right_side {
                (egui::Pos2::new(hole.right() + 52.0, hole.center().y), egui::Align2::LEFT_CENTER)
            } else {
                (egui::Pos2::new(hole.left() - 52.0, hole.center().y), egui::Align2::RIGHT_CENTER)
            }
        } else {
            (
                egui::Pos2::new(hole.center().x, (hole.bottom() + 20.0).min(screen.bottom() - 240.0)),
                egui::Align2::CENTER_TOP,
            )
        };
        let last = step_idx + 1 >= steps.len();

        egui::Area::new(egui::Id::new(("view_guide_bubble", view_key)))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .pivot(pivot)
            .movable(false)
            .constrain(true)
            .show(&ctx, |ui| {
                ui.multiply_opacity(anim_k.max(0.15));
                let idx = ui.painter().add(egui::Shape::Noop);
                let fr = egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(18, 16))
                    .show(ui, |ui| {
                        ui.set_width(bubble_w - 36.0);
                        ui.horizontal(|ui| {
                            draw_pixel_icon(ui, icon, 2.2);
                            ui.add_space(6.0);
                            pixel_bold_label(ui, &onboarding::t(title_pair.0, title_pair.1), 16.0, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{} / {}", step_idx + 1, steps.len()))
                                        .size(12.0)
                                        .color(INK_MUTED),
                                );
                            });
                        });
                        ui.add_space(6.0);
                        pixel_badge(ui, &onboarding::t(st_zh, st_en), JUNIMO_SOFT, JUNIMO_LO);
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(onboarding::t(body_zh, body_en))
                                .size(13.5)
                                .color(INK_PRIMARY),
                        );

                        if !has_real_data {
                            ui.add_space(8.0);
                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                pixel_badge(
                                    ui,
                                    &onboarding::t("示例预览 · 完成后自动隐藏", "Demo Preview · Hides on finish"),
                                    HONEY_SOFT,
                                    WOOD_DARK,
                                );
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(onboarding::t(demo_pair.0, demo_pair.1))
                                        .size(11.5)
                                        .color(INK_MUTED),
                                );
                            });
                        }

                        ui.add_space(10.0);
                        // Progress pips
                        let n = steps.len();
                        let (pr, _) = ui.allocate_exact_size(egui::Vec2::new(n as f32 * 11.0, 6.0), egui::Sense::hover());
                        let mut sh = PixelShapes::new();
                        for i in 0..n {
                            let c = if i == step_idx {
                                GOLD_COIN
                            } else if i < step_idx {
                                JUNIMO_GREEN
                            } else {
                                PARCHMENT_DIM
                            };
                            let r = egui::Rect::from_min_size(egui::Pos2::new(pr.left() + i as f32 * 11.0, pr.top()), egui::Vec2::new(7.0, 6.0));
                            pixel_box(&mut sh, r, c, WOOD_OUTLINE, 1.0, 0.0);
                        }
                        sh.paint(ui.painter());
                        ui.add_space(10.0);

                        ui.horizontal(|ui| {
                            if pixel_chip_button(ui, &onboarding::t("跳过", "Skip"), PixelBtnStyle::Parchment).clicked() {
                                finish_guide = true;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let next_lbl = if last {
                                    onboarding::t("完成 ★", "Done ★")
                                } else {
                                    onboarding::t("下一步 →", "Next →")
                                };
                                if pixel_button(ui, &next_lbl, PixelBtnStyle::Green).clicked() {
                                    if last {
                                        finish_guide = true;
                                    } else {
                                        next_step = true;
                                    }
                                }
                                if step_idx > 0 && pixel_button(ui, "←", PixelBtnStyle::Parchment).clicked() {
                                    prev_step = true;
                                }
                            });
                        });
                    })
                    .response
                    .rect;
                let mut sh = PixelShapes::new();
                notched_fill(&mut sh, fr.translate(egui::Vec2::new(0.0, 5.0)), Color32::from_rgba_unmultiplied(10, 4, 0, 145), 6.0);
                wood_frame(&mut sh, fr, PARCHMENT_BG);
                ui.painter().set(idx, sh.into_shape());
            });

        if next_step {
            self.view_guide_step = (step_idx + 1).min(steps.len().saturating_sub(1));
            self.view_switched_at = Instant::now();
        } else if prev_step {
            self.view_guide_step = step_idx.saturating_sub(1);
            self.view_switched_at = Instant::now();
        } else if finish_guide {
            self.view_guide_step = 0;
            if !self.config.seen_view_guides.iter().any(|k| k == view_key) {
                self.config.seen_view_guides.push(view_key.to_string());
                self.config.save();
            }
        }
    }

    pub(super) fn render_lang_modal(&mut self, ctx: &egui::Context) {
        if !self.show_lang_modal {
            return;
        }
        if stardew_modal_backdrop(ctx, "lang_modal_dim", 175) {
            self.show_lang_modal = false;
        }

        egui::Area::new(egui::Id::new("lang_modal_card"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(500.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Book, 2.2);
                        pixel_bold_label(ui, "选择界面语言", 17.0, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                self.show_lang_modal = false;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(crate::i18n::tr(
                            "选择语言后将自动重启应用，确保所有界面与翻译缓存完整切换。",
                            "選擇語言後將自動重啟應用，確保所有介面與翻譯快取完整切換。",
                            "JunimoBOX will restart automatically to cleanly reload all translations.",
                        ))
                        .size(12.0)
                        .color(INK_MUTED),
                    );
                    ui.add_space(10.0);
                    let cur_lang = i18n::active_lang();
                    let langs = AppLang::all();
                    let card_w = 224.0;
                    for pair in langs.chunks(2) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 10.0;
                            for &lang in pair {
                                let active = cur_lang == lang;
                                let bg = if active { JUNIMO_SOFT } else { CREAM_CARD };
                                let border = if active { JUNIMO_GREEN } else { WOOD_BORDER };
                                let tile_min = ui.cursor().min;
                                metro_tile(ui, card_w, 46.0, bg, Some(border), |ui| {
                                    ui.horizontal_centered(|ui| {
                                        let (fr, _) = ui.allocate_exact_size(Vec2::new(26.0, 18.0), egui::Sense::hover());
                                        paint_pixel_flag(ui.painter(), fr, lang);
                                        ui.add_space(6.0);
                                        ui.label(RichText::new(lang.label()).size(13.5).color(INK_PRIMARY));
                                        if active {
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                let (cr, _) = ui.allocate_exact_size(Vec2::new(14.0, 14.0), egui::Sense::hover());
                                                paint_pixel_check(ui.painter(), cr.center(), 10.5, JUNIMO_GREEN);
                                            });
                                        }
                                    });
                                });
                                let resp = ui
                                    .interact(
                                        egui::Rect::from_min_size(tile_min, Vec2::new(card_w, 46.0)),
                                        egui::Id::new(("lang_pick_tile", lang.code())),
                                        egui::Sense::click(),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                if resp.clicked() {
                                    if self.show_onboarding {
                                        // Reselecting the detected default is also a choice.
                                        self.onboarding_language = Some(lang);
                                        ctx.request_repaint();
                                    }
                                    if i18n::active_lang() != lang && !self.show_onboarding {
                                        self.request_guarded_exit(ctx, ExitIntent::ChangeLanguage(lang));
                                    } else {
                                        self.apply_ui_language(lang);
                                    }
                                }
                            }
                        });
                        ui.add_space(8.0);
                    }
                });
            });
    }

    pub(super) fn render_auto_update_modal(&mut self, ctx: &egui::Context) {
        if !self.show_auto_update_modal {
            return;
        }
        let Some(rel) = self.self_update_available.clone().filter(|offer| {
            offer.is_eligible_for(self.config.update_channel)
        }) else {
            self.show_auto_update_modal = false;
            return;
        };
        if stardew_modal_backdrop(ctx, "auto_upd_dim", 175) {
            self.show_auto_update_modal = false;
        }

        egui::Area::new(egui::Id::new("auto_upd_modal_card"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(560.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Sparkle, 2.4);
                        pixel_bold_label(ui, &format!("发现 JunimoBox 新版本 v{}", rel.version), 18.0, INK_PRIMARY);
                        let (fill, text) = match rel.channel {
                            UpdateChannel::Stable => (JUNIMO_SOFT, JUNIMO_LO),
                            UpdateChannel::Preview => (HONEY_SOFT, WOOD_DARK),
                            UpdateChannel::Nightly => (BERRY_SOFT, BERRY_LO),
                        };
                        pixel_badge(ui, rel.channel.label(), fill, text);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !self.self_update_downloading
                                && pixel_chip_button(ui, "稍后", PixelBtnStyle::Parchment).clicked()
                            {
                                self.show_auto_update_modal = false;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(i18n::localize_str("将从 GitHub Release 拉取适配当前系统的安装包，自动保留全部配置、Mod 与便携模式数据并完成替换重启。").as_ref())
                            .size(12.5)
                            .color(INK_MUTED),
                    );
                    if !rel.body.trim().is_empty() {
                        ui.add_space(8.0);
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("auto_upd_notes_scroll")
                                .max_height(260.0)
                                .show(ui, |ui| {
                                    render_markdown_rich_text(ui, &rel.body, &mut self.translator, true);
                                });
                        });
                    }
                    if let Some((dl, tot)) = self.self_update_progress {
                        ui.add_space(8.0);
                        let ratio = if tot > 0 { (dl as f32 / tot as f32).clamp(0.0, 1.0) } else { 0.0 };
                        pixel_progress_bar(
                            ui,
                            ratio,
                            &format!("正在下载 {} ({:.0}%)", rel.asset_name, ratio * 100.0),
                            JUNIMO_GREEN,
                        );
                    }
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if self.self_update_downloading {
                            ui.label(RichText::new(i18n::localize_str("正在后台下载，完成后将自动替换并重启…").as_ref()).size(12.5).color(JUNIMO_GREEN));
                        } else {
                            let ready = self.ready_update_for_install.as_ref().is_some_and(|(_, staged)| staged == &rel);
                            if ready {
                                if pixel_button(ui, "安装已下载的更新", PixelBtnStyle::Green).clicked() {
                                    self.request_guarded_exit(ctx, ExitIntent::InstallUpdate);
                                }
                            } else if !rel.asset_url.is_empty() {
                                let mb = rel.asset_size as f64 / 1_048_576.0;
                                if pixel_button(
                                    ui,
                                    &format!("立即下载并自动更新 ({:.1} MB)", mb),
                                    PixelBtnStyle::Green,
                                )
                                .clicked()
                                {
                                    self.self_update_downloading = true;
                                    self.self_update_progress = Some((0, rel.asset_size));
                                    self.self_update_status = format!("正在下载 {}…", rel.asset_name);
                                    self.self_update_rx = Some(spawn_download_release_asset(rel.clone(), self.config.update_channel));
                                }
                            }
                            if !rel.html_url.is_empty()
                                && pixel_chip_button(ui, "在 GitHub 查看 ↗", PixelBtnStyle::Gold).clicked()
                            {
                                open_url_in_browser(&rel.html_url);
                            }
                        }
                    });
                });
            });
    }

    pub(super) fn render_changelog_modal(&mut self, ctx: &egui::Context) {
        if !self.show_changelog_modal {
            return;
        }
        if stardew_modal_backdrop(ctx, "changelog_dim", 175) {
            self.show_changelog_modal = false;
        }

        egui::Area::new(egui::Id::new("changelog_modal_card"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(580.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Sparkle, 2.4);
                        pixel_bold_label(ui, &format!("JunimoBOX {}", crate::i18n::localize_str(concat!("更新日志 · v", env!("CARGO_PKG_VERSION")))), 18.0, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "知道了", PixelBtnStyle::Green).clicked() {
                                self.show_changelog_modal = false;
                                self.config.last_seen_changelog_version = env!("CARGO_PKG_VERSION").to_string();
                                self.config.save();
                            }
                        });
                    });
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical()
                        .id_salt("changelog_scroll")
                        .max_height(380.0)
                        .show(ui, |ui| {
                            if self.changelog_entries.is_empty() {
                                ui.label(RichText::new(i18n::localize_str("暂无内置更新日志记录").as_ref()).color(INK_MUTED));
                            } else {
                                let entries = self.changelog_entries.clone();
                                if self.translator.has_inflight() {
                                    ui.horizontal(|ui| {
                                        crate::loading_anim::junimo_spinner(ui, 16.0);
                                        ui.label(RichText::new(crate::i18n::localize_str("正在自动翻译更新日志…").as_ref()).size(11.5).color(INK_MUTED));
                                    });
                                    ui.add_space(4.0);
                                }
                                for entry in &entries {
                                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                        ui.horizontal(|ui| {
                                            pixel_bold_label(ui, &format!("v{}", entry.version), 15.5, INK_PRIMARY);
                                            pixel_badge(ui, &entry.date, HONEY_SOFT, WOOD_DARK);
                                        });
                                        if !entry.summary.is_empty() {
                                            let sum_tr = self.translator.get_or_request(&entry.summary, true).to_string();
                                            ui.label(RichText::new(sum_tr).size(12.0).color(INK_MUTED));
                                        }
                                        ui.add_space(4.0);
                                        for sec in &entry.sections {
                                            let sec_tr = self.translator.get_or_request(&sec.title, true).to_string();
                                            pixel_bold_label(ui, &sec_tr, 13.0, JUNIMO_GREEN);
                                            for item in &sec.items {
                                                let item_tr = self.translator.get_or_request(item, true).to_string();
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 4.0;
                                                    ui.label(RichText::new("▸").size(12.0).color(JUNIMO_GREEN));
                                                    ui.label(build_inline_rich_job(&item_tr, 12.5, INK_PRIMARY));
                                                });
                                            }
                                            ui.add_space(4.0);
                                        }
                                    });
                                    ui.add_space(8.0);
                                }
                            }
                        });
                });
            });
    }

    pub(super) fn render_save_dir_modal(&mut self, ctx: &egui::Context) {
        if !self.show_save_dir_modal {
            return;
        }
        if stardew_modal_backdrop(ctx, "save_dir_dim", 175) {
            self.show_save_dir_modal = false;
        }

        egui::Area::new(egui::Id::new("save_dir_modal_card"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(500.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::SaveBox, 2.4);
                        pixel_bold_label(ui, "首次保存 · 请设置默认保存目录", 17.5, INK_PRIMARY);
                    });
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(i18n::localize_str("您正在首次保存截图或导出文件。请先选择一个默认保存目录，后续所有截图与导出文件将自动存入此处（随时可在「系统设置 → 文件与路径」更改）。").as_ref())
                            .size(13.0)
                            .color(INK_MUTED),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if pixel_button(ui, "选择默认保存目录…", PixelBtnStyle::Green).clicked() {
                            if let Some(dir) = rfd::FileDialog::new()
                                .set_title(crate::i18n::localize_str("选择 JunimoBox 默认保存目录").as_ref())
                                .pick_folder()
                            {
                                self.config.default_save_dir = Some(dir);
                                self.config.save();
                                self.show_save_dir_modal = false;
                                if let Some(act) = self.pending_save_action.take() {
                                    self.execute_save_action(act);
                                }
                            }
                        }
                        if pixel_chip_button(ui, "取消", PixelBtnStyle::Parchment).clicked() {
                            self.show_save_dir_modal = false;
                            self.pending_save_action = None;
                        }
                    });
                });
            });
    }

    pub(super) fn render_mod_org_modals(&mut self, ctx: &egui::Context) {
        // 1. Global Tag & Custom Category Manager Modal
        if self.show_tag_manager_modal {
            if stardew_modal_backdrop(ctx, "tag_mgr_dim", 175) {
                self.show_tag_manager_modal = false;
            }

            egui::Area::new(egui::Id::new("tag_mgr_modal"))
                .sense(modal_pointer_sense())
                .order(egui::Order::Foreground)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(540.0);
                    stardew_panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            pixel_bold_label(ui, "管理 Mod 彩色标签与自定义分类", 17.5, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                    self.show_tag_manager_modal = false;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        stardew_card(ui, HONEY_SOFT, WOOD_BORDER, |ui| {
                            if pixel_checkbox(
                                ui,
                                &mut self.config.keep_old_mod_version,
                                "安装新版保留旧版（更新同名 Mod 前自动归档旧版本）",
                            )
                            .changed()
                            {
                                self.config.save();
                            }
                        });
                        ui.add_space(8.0);
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            pixel_bold_label(ui, "新建彩色标签", 14.0, INK_PRIMARY);
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    Vec2::new(180.0, 26.0),
                                    egui::TextEdit::singleline(&mut self.new_tag_name).hint_text(i18n::localize_str("标签名（如 联机必装）").as_ref()),
                                );
                                if pixel_chip_button(ui, "添加标签", PixelBtnStyle::Green).clicked() {
                                    let nm = self.new_tag_name.clone();
                                    self.mod_org.add_tag(&nm, self.new_tag_color);
                                    self.new_tag_name.clear();
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(i18n::localize_str("选择颜色：").as_ref()).size(12.0).color(INK_MUTED));
                                for &(cname, rgb) in PRESET_TAG_COLORS {
                                    let sel = self.new_tag_color == rgb;
                                    let lbl = if sel { format!("✓ {cname}") } else { cname.to_string() };
                                    let resp = pixel_badge(
                                        ui,
                                        &lbl,
                                        Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                                        Color32::WHITE,
                                    )
                                    .interact(egui::Sense::click())
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                    if resp.clicked() {
                                        self.new_tag_color = rgb;
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            let mut rm_tag = None;
                            ui.horizontal_wrapped(|ui| {
                                for t in &self.mod_org.tags {
                                    let bg = Color32::from_rgb(t.color[0], t.color[1], t.color[2]);
                                    if pixel_badge(ui, &format!("{} ×", t.name), bg, Color32::WHITE)
                                        .interact(egui::Sense::click())
                                        .on_hover_text(i18n::localize_str("点击删除此标签").as_ref())
                                        .clicked()
                                    {
                                        rm_tag = Some(t.id.clone());
                                    }
                                }
                            });
                            if let Some(id) = rm_tag {
                                self.mod_org.remove_tag(&id);
                            }
                        });
                        ui.add_space(8.0);
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            pixel_bold_label(ui, "自定义分类", 14.0, INK_PRIMARY);
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    Vec2::new(180.0, 26.0),
                                    egui::TextEdit::singleline(&mut self.new_cat_name).hint_text(i18n::localize_str("分类名（如 养老种田）").as_ref()),
                                );
                                if pixel_chip_button(ui, "添加分类", PixelBtnStyle::Green).clicked() {
                                    let nm = self.new_cat_name.clone();
                                    self.mod_org.add_category(&nm);
                                    self.new_cat_name.clear();
                                }
                            });
                            ui.add_space(6.0);
                            let mut rm_cat = None;
                            ui.horizontal_wrapped(|ui| {
                                for c in &self.mod_org.custom_categories {
                                    if pixel_chip_button(ui, &format!("{c} ×"), PixelBtnStyle::Parchment).clicked() {
                                        rm_cat = Some(c.clone());
                                    }
                                }
                            });
                            if let Some(c) = rm_cat {
                                self.mod_org.remove_category(&c);
                            }
                        });
                    });
                });
        }

        // 2. Per-Mod Tag / Category / Preset Pixel Icon Editor Modal
        if let Some((mkey, mname)) = self.editing_mod_org.clone() {
            let title = i18n::localize_str("标签/图标");
            if crate::theme::classic_modal_with_action(
                ctx,
                egui::Id::new("mod_org_modal"),
                ClassicModalSpec {
                    title: title.as_ref(),
                    subtitle: Some(&mname),
                    icon: PixelIcon::Tag,
                    width: 540.0,
                    body_height: 456.0,
                },
                Some("完成"),
                |ui| {
                    let cur_meta = self.mod_org.get_meta(&mkey).cloned().unwrap_or_default();

                    // Preset Pixel Icons
                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            pixel_bold_label(ui, "预设像素风图标", 13.5, INK_PRIMARY);
                            if cur_meta.icon.is_some()
                                && pixel_chip_button(ui, "清除图标", PixelBtnStyle::Parchment).clicked()
                            {
                                self.mod_org.set_mod_icon(&mkey, None);
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                            for &icon in ModBadgeIcon::ALL {
                                if preset_icon_tile(ui, icon, cur_meta.icon == Some(icon)).clicked() {
                                    self.mod_org.set_mod_icon(&mkey, Some(icon));
                                }
                            }
                        });
                    });
                    ui.add_space(8.0);

                    // Colored Tags
                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        ui.add(egui::Label::new(RichText::new(i18n::localize_str("打上彩色标签（可多选）")).strong().size(13.5).color(INK_PRIMARY)).wrap());
                        ui.add_space(6.0);
                        let tags = self.mod_org.tags.clone();
                        ui.horizontal_wrapped(|ui| {
                            for t in tags {
                                let has = cur_meta.tags.iter().any(|id| id == &t.id);
                                let bg = Color32::from_rgb(t.color[0], t.color[1], t.color[2]);
                                let lbl = if has { format!("✓ {}", t.name) } else { t.name.clone() };
                                if pixel_badge(
                                    ui,
                                    &lbl,
                                    if has { bg } else { bg.gamma_multiply(0.55) },
                                    Color32::WHITE,
                                )
                                .interact(egui::Sense::click())
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .clicked()
                                {
                                    self.mod_org.toggle_mod_tag(&mkey, &t.id);
                                }
                            }
                        });
                    });
                    ui.add_space(8.0);

                    // Manual Custom Category
                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        ui.add(egui::Label::new(RichText::new(i18n::localize_str("手动归属分类")).strong().size(13.5).color(INK_PRIMARY)).wrap());
                        ui.add_space(6.0);
                        let cats = self.mod_org.custom_categories.clone();
                        ui.horizontal_wrapped(|ui| {
                            if category_chip(
                                ui,
                                "未分类",
                                if cur_meta.custom_category.is_none() { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                            )
                            .clicked()
                            {
                                self.mod_org.set_mod_category(&mkey, None);
                            }
                            for c in cats {
                                let active = cur_meta.custom_category.as_deref() == Some(c.as_str());
                                if category_chip(
                                    ui,
                                    &c,
                                    if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                )
                                .clicked()
                                {
                                    self.mod_org.set_mod_category(&mkey, Some(c));
                                }
                            }
                        });
                    });
                },
            ) {
                self.editing_mod_org = None;
            }
        }
    }

    pub(super) fn render_mod_version_manager_modal(&mut self, ctx: &egui::Context) {
        let Some((mkey, mname, cur_ver, cur_path)) = self.version_mgr_mod.clone() else {
            return;
        };
        if stardew_modal_backdrop(ctx, "mod_ver_dim", 175) {
            self.version_mgr_mod = None;
        }

        egui::Area::new(egui::Id::new("mod_ver_modal"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(560.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Chest, 2.4);
                        pixel_bold_label(ui, &format!("MOD 版本管理器 · {mname}"), 16.5, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                self.version_mgr_mod = None;
                            }
                        });
                    });
                    ui.add_space(8.0);

                    stardew_card(ui, JUNIMO_SOFT, JUNIMO_GREEN, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            pixel_badge(ui, "当前运行版本", JUNIMO_GREEN, Color32::WHITE);
                            pixel_bold_label(ui, &format!("v{cur_ver}"), 15.0, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "安装新版(保留当前版)", PixelBtnStyle::Green).clicked() {
                                    if let Some(files) = rfd::FileDialog::new()
                                        .set_title(format!("选择 {mname} 的新版压缩包"))
                                        .add_filter(crate::i18n::localize_str("Mod 压缩包").as_ref(), &["zip", "7z", "rar", "gz", "tgz", "xz", "tar"])
                                        .pick_files()
                                    {
                                        if !self.config.keep_old_mod_version {
                                            if let Err(err) = archive_mod_version(&mkey, &cur_ver, &cur_path) {
                                                self.set_status(err, true);
                                                return;
                                            }
                                        }
                                        self.install_paths(&files);
                                        self.version_mgr_list = list_stored_versions(&mkey);
                                    }
                                }
                                if pixel_chip_button(ui, "归档当前版本快照", PixelBtnStyle::Gold).clicked() {
                                    match archive_mod_version(&mkey, &cur_ver, &cur_path) {
                                        Ok(_) => {
                                            self.version_mgr_list = list_stored_versions(&mkey);
                                            self.set_status(format!("已归档 {mname} v{cur_ver} 到本地版本库"), false);
                                        }
                                        Err(e) => self.set_status(e, true),
                                    }
                                }
                            });
                        });
                    });

                    ui.add_space(10.0);
                    pixel_bold_label(
                        ui,
                        &format!("本地已存储版本（{} 个）", self.version_mgr_list.len()),
                        14.0,
                        INK_PRIMARY,
                    );
                    ui.add_space(6.0);

                    let versions = self.version_mgr_list.clone();
                    egui::ScrollArea::vertical()
                        .id_salt("mod_ver_scroll")
                        .max_height(280.0)
                        .show(ui, |ui| {
                            if versions.is_empty() {
                                ui.label(
                                    RichText::new(i18n::localize_str("暂无本地存档版本。开启「安装新版保留旧版」或点击上方「归档当前版本快照」后，即可在此随时切换启动不同版本。").as_ref())
                                        .size(12.5)
                                        .color(INK_MUTED),
                                );
                            } else {
                                for ver in versions {
                                    let is_cur = ver.version == cur_ver;
                                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                        ui.horizontal(|ui| {
                                            pixel_bold_label(ui, &format!("v{}", ver.version), 14.5, INK_PRIMARY);
                                            let kb = (ver.size_bytes / 1024).max(1);
                                            pixel_badge(ui, &format!("{kb} KB"), HONEY_SOFT, WOOD_DARK);
                                            if is_cur {
                                                pixel_badge(ui, "与当前一致", JUNIMO_SOFT, JUNIMO_LO);
                                            }
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if pixel_chip_button(ui, "删除", PixelBtnStyle::Red).clicked()
                                                    && delete_stored_version(&ver).is_ok() {
                                                        self.version_mgr_list = list_stored_versions(&mkey);
                                                    }
                                                if pixel_chip_button(ui, "切换并启用此版本", PixelBtnStyle::Green).clicked() {
                                                    match switch_to_stored_version(
                                                        &mkey,
                                                        &cur_ver,
                                                        &cur_path,
                                                        &ver,
                                                        &self.library_dir,
                                                    ) {
                                                        Ok(dir_name) => {
                                                            self.profiles.set_enabled_in_active(&dir_name, true);
                                                            self.reload_mods();
                                                            self.version_mgr_list = list_stored_versions(&mkey);
                                                            self.version_mgr_mod = Some((
                                                                mkey.clone(),
                                                                mname.clone(),
                                                                ver.version.clone(),
                                                                self.library_dir.join(&dir_name),
                                                            ));
                                                            self.set_status(format!("✓ 已切换并启用 {mname} v{}", ver.version), false);
                                                        }
                                                        Err(e) => self.set_status(e, true),
                                                    }
                                                }
                                            });
                                        });
                                    });
                                    ui.add_space(6.0);
                                }
                            }
                        });
                });
            });
    }

    pub(super) fn render_licenses_modal(&mut self, ctx: &egui::Context) {
        let title = i18n::localize_str("开源协议与第三方组件");
        if classic_modal(
            ctx, egui::Id::new("licenses_dialog"),
            ClassicModalSpec {
                title: &title,
                subtitle: None,
                icon: PixelIcon::Scroll,
                width: 580.0,
                body_height: 360.0,
            },
            |ui| {
                let items = [
                    ("Generic Mod Config Menu (GMCM API)", "MIT License", "spacechase0 · 游戏内模组参数控制桥接接口"),
                    ("Profiler (SinZ.Profiler)", "MIT License", "SinZ163 · 游戏运行期 Mod 性能耗时采样与分析"),
                    ("Debug Mode (Pathoschild.DebugMode)", "MIT License", "Pathoschild · 游戏内调试信息与 SMAPI 终端技术报告联动"),
                    ("Fusion Pixel Font (缝合像素字体 12px)", "SIL OFL 1.1", "TakWolf · 内置中英文像素字体"),
                    ("SMAPI (Stardew Modding API)", "LGPL-3.0", "Pathoschild · 星露谷物语 Mod 加载器"),
                    ("eframe / egui", "MIT / Apache-2.0", "emilk · 跨平台即时模式 GUI 引擎"),
                    ("serde / serde_json / json5", "MIT / Apache-2.0", "配置文件与 JSON5 manifest 解析"),
                    ("ureq / flate2 / tar / zip / sevenz-rust / unrar", "MIT / Apache-2.0 / BSD", "网络请求与多格式压缩包解压"),
                    ("image / rfd / dirs / chrono / base64", "MIT / Apache-2.0", "图像解码、原生文件框与本地路径管理"),
                ];
                for (name, lic, desc) in items {
                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            pixel_bold_label(ui, name, 13.5, INK_PRIMARY);
                            pixel_badge(ui, lic, JUNIMO_SOFT, JUNIMO_LO);
                        });
                        ui.label(RichText::new(desc).size(12.0).color(INK_MUTED));
                    });
                    ui.add_space(6.0);
                }
            },
        ) {
            self.show_licenses_modal = false;
        }
    }

    pub(super) fn render_essentials_checklist_ui(&mut self, ui: &mut egui::Ui, max_h: f32) {
        pixel_bold_label(
            ui,
            &onboarding::t("常用基础前置 Mod（可选一键安装）", "Essential Base Mods (Optional One-Click Install)"),
            15.5,
            INK_PRIMARY,
        );
        ui.label(
            RichText::new(onboarding::t(
                "以下为星露谷大多数美化与大型扩展的底层前置框架，勾选你需要的即可批量下载安装。",
                "Core frameworks required by most visual overhauls and large expansions. Pick the ones you want to queue.",
            ))
            .size(12.0)
            .color(INK_MUTED),
        );
        ui.add_space(6.0);

        let installed_flags: Vec<bool> = ESSENTIAL_BASE_MODS
            .iter()
            .map(|e| self.is_essential_installed(e.unique_id, e.nexus_id, e.name))
            .collect();

        egui::ScrollArea::vertical()
            .id_salt("essentials_checklist_sc")
            .max_height(max_h)
            .show(ui, |ui| {
                for (def, &installed) in ESSENTIAL_BASE_MODS.iter().zip(installed_flags.iter()) {
                    stardew_card(ui, PARCHMENT_BG, WOOD_BORDER, |ui| {
                        ui.horizontal(|ui| {
                            if installed {
                                pixel_badge(ui, &onboarding::t("已安装 ✓", "Installed ✓"), JUNIMO_SOFT, JUNIMO_LO);
                            } else {
                                let mut checked = self.essential_selected.contains(&def.nexus_id);
                                if pixel_checkbox(ui, &mut checked, "").changed() {
                                    if checked {
                                        self.essential_selected.insert(def.nexus_id);
                                    } else {
                                        self.essential_selected.remove(&def.nexus_id);
                                    }
                                }
                            }
                            ui.vertical(|ui| {
                                ui.horizontal(|ui| {
                                    pixel_bold_label(ui, def.name, 13.5, INK_PRIMARY);
                                    ui.label(
                                        RichText::new(format!("#{}", def.nexus_id))
                                            .size(11.0)
                                            .color(INK_MUTED),
                                    );
                                });
                                ui.label(RichText::new(def.role_localized()).size(12.0).color(INK_MUTED));
                            });
                        });
                    });
                    ui.add_space(5.0);
                }
            });

        ui.add_space(8.0);
        let pending: Vec<(&'static str, u64)> = ESSENTIAL_BASE_MODS
            .iter()
            .zip(installed_flags.iter())
            .filter(|(def, &inst)| !inst && self.essential_selected.contains(&def.nexus_id))
            .map(|(def, _)| (def.name, def.nexus_id))
            .collect();

        ui.horizontal_wrapped(|ui| {
            if pixel_chip_button(ui, &onboarding::t("全选未装", "Select Missing"), PixelBtnStyle::Parchment).clicked() {
                for (def, &inst) in ESSENTIAL_BASE_MODS.iter().zip(installed_flags.iter()) {
                    if !inst {
                        self.essential_selected.insert(def.nexus_id);
                    }
                }
            }
            if pixel_chip_button(ui, &onboarding::t("清空", "Clear"), PixelBtnStyle::Parchment).clicked() {
                self.essential_selected.clear();
            }
            let btn_lbl = if pending.is_empty() {
                onboarding::t("请选择要安装的前置", "Select mods to install").into_owned()
            } else {
                format!("{} ({})", onboarding::t("一键安装所选", "Install Selected"), pending.len())
            };
            if pixel_button(
                ui,
                &btn_lbl,
                if pending.is_empty() { PixelBtnStyle::Parchment } else { PixelBtnStyle::Green },
            )
            .clicked()
                && !pending.is_empty()
            {
                let cnt = pending.len();
                for (name, nid) in pending {
                    self.batch_update_queue.push_back((name.to_string(), nid));
                }
                self.pump_batch_update_queue();
                self.set_status(
                    if crate::i18n::active_lang().is_chinese() {
                        format!("已加入 {cnt} 个基础前置到下载安装队列")
                    } else {
                        format!("Queued {cnt} essential mod(s) for download & install")
                    },
                    false,
                );
            }
        });
    }

    pub(super) fn render_essentials_modal(&mut self, ctx: &egui::Context) {
        if stardew_modal_backdrop(ctx, "essentials_dim", 175) {
            self.show_essentials_modal = false;
        }

        egui::Area::new(egui::Id::new("essentials_modal_card"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(620.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Chest, 2.4);
                        pixel_bold_label(ui, "基础前置 Mod 安装向导", 18.0, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                self.show_essentials_modal = false;
                            }
                        });
                    });
                    ui.add_space(8.0);
                    self.render_essentials_checklist_ui(ui, 340.0);
                });
            });
    }

    /// Renders a structured visual step-flow card for a matched BugSolution, returning an optional clicked action.
    pub(super) fn render_visual_bug_solution_card(
        &self,
        ui: &mut egui::Ui,
        sol: &BugSolution,
    ) -> Option<BugFixAction> {
        let mut clicked_action = None;
        stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_badge(ui, sol.category, BERRY_WARN, Color32::WHITE);
                pixel_bold_label(ui, sol.title, 15.0, INK_PRIMARY);
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!("原因定位：{}", sol.root_cause))
                    .size(12.5)
                    .color(INK_PRIMARY),
            );
            ui.add_space(8.0);

            // Visual Horizontal Step-Flow Cards connected by arrows!
            let steps_cnt = sol.steps.len().max(1);
            let arrow_w = 18.0;
            let avail = ui.available_width();
            let step_w = ((avail - arrow_w * (steps_cnt.saturating_sub(1) as f32)) / (steps_cnt as f32)).max(130.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for (idx, step) in sol.steps.iter().enumerate() {
                    metro_tile(ui, step_w, 86.0, CREAM_CARD, Some(WOOD_BORDER), |ui| {
                        pixel_badge(ui, step.badge, HONEY_SOFT, WOOD_DARK);
                        ui.add_space(2.0);
                        pixel_bold_label(ui, step.title, 13.0, INK_PRIMARY);
                        ui.label(RichText::new(step.detail).size(11.5).color(INK_MUTED));
                    });
                    if idx + 1 < steps_cnt {
                        ui.allocate_ui_with_layout(
                            Vec2::new(arrow_w, 86.0),
                            Layout::centered_and_justified(egui::Direction::TopDown),
                            |ui| {
                                ui.label(RichText::new("▶").size(14.0).strong().color(WOOD_BORDER));
                            },
                        );
                    }
                }
            });

            if !sol.actions.is_empty() {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    for (i, act) in sol.actions.iter().enumerate() {
                        let st = if i == 0 {
                            PixelBtnStyle::Green
                        } else if i == 1 {
                            PixelBtnStyle::Gold
                        } else {
                            PixelBtnStyle::Parchment
                        };
                        if pixel_chip_button(ui, act.label(), st).clicked() {
                            clicked_action = Some(*act);
                        }
                    }
                });
            }
        });
        clicked_action
    }

    pub(super) fn execute_bug_fix_action(&mut self, action: BugFixAction) {
        match action {
            BugFixAction::RetryWiki => {
                self.wiki.last_error = None;
                let lang = self.wiki.lang;
                let target = self
                    .wiki
                    .current_page
                    .as_ref()
                    .map(|p| p.title.clone())
                    .or_else(|| {
                        let q = self.wiki.query.trim();
                        if q.is_empty() { None } else { Some(q.to_string()) }
                    })
                    .unwrap_or_else(|| lang.default_home_page().to_string());
                self.wiki.open_page(lang, target, true, false);
                self.set_status("正在通过原生系统通道重新拉取 Wiki…", false);
            }
            BugFixAction::SwitchWikiEn => {
                self.wiki.last_error = None;
                self.wiki.lang = WikiLang::En;
                self.config.wiki_lang = "en".to_string();
                self.config.save();
                self.wiki.open_page(WikiLang::En, "Stardew_Valley_Wiki".to_string(), true, true);
                self.set_status("已切换至英文 Wiki", false);
            }
            BugFixAction::OpenWikiInBrowser => {
                let target = self
                    .wiki
                    .current_page
                    .as_ref()
                    .map(|p| p.title.clone())
                    .unwrap_or_else(|| self.wiki.query.trim().to_string());
                let url = if target.is_empty() {
                    self.wiki.lang.base_url().to_string()
                } else {
                    format!("{}/{}", self.wiki.lang.base_url(), target.replace(' ', "_"))
                };
                open_url_in_browser(&url);
            }
            BugFixAction::RepairCompanionMod => {
                self.config.enable_companion_mod = true;
                self.config.save();
                self.apply_companion_install_toggle();
            }
            BugFixAction::TestCompanionGateway => {
                self.companion.force_poll();
                self.set_status("正在重新握手伴生网关…", false);
            }
            BugFixAction::InstallOrUpdateSmapi => {
                self.start_smapi_install();
            }
            BugFixAction::OpenNexusKeyPage => {
                open_url_in_browser("https://www.nexusmods.com/users/myaccount?tab=api");
            }
            BugFixAction::OpenEssentialsInstaller => {
                self.show_essentials_modal = true;
            }
            BugFixAction::FilterModConflicts => {
                self.view = ActiveView::Mods;
                self.filter = FilterTab::Issues;
                self.view_switched_at = Instant::now();
            }
            BugFixAction::ClearMacosQuarantine => {
                if let Some(gd) = &self.paths.game_dir {
                    let _ = clear_macos_quarantine(gd);
                    self.set_status("已清理游戏目录系统隔离属性", false);
                } else {
                    self.set_status("请先设置星露谷游戏目录", true);
                }
            }
            BugFixAction::OpenSystemSettings => {
                self.view = ActiveView::Guide;
                self.view_switched_at = Instant::now();
            }
            BugFixAction::RunEnvCheck => {
                self.env_report = None;
                self.env_check_rx = Some(spawn_silent_env_check(
                    self.paths.game_dir.clone(),
                    self.library_dir.clone(),
                ));
                self.open_onboarding();
                self.ob_go(onboarding::CHECKUP);
                self.onboarding_more = true;
            }
        }
    }

    pub(super) fn render_terrain_reset_modal(&mut self, ctx: &egui::Context) {
        let mut close_modal = stardew_modal_backdrop(ctx, "terrain_reset_dim", 180);
        let mut run_dry: Option<bool> = None;
        let mut send_bushreset_cmd = false;

        egui::Area::new(egui::Id::new("terrain_reset_modal"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(600.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Parsnip, 2.2);
                        pixel_bold_label(ui, "错位地形与残留资源清理", 16.5, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                close_modal = true;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    stardew_card(ui, HONEY_SOFT, HONEY_GOLD, |ui| {
                        ui.label(
                            RichText::new(i18n::localize_str("卸载 SVE / 地图扩展等模组后，常出现飘在海面或地图外的灌木、树木、树桩与残留物体。建议清理前先做一次「存档备份」，清理后睡觉保存即可固化。").as_ref())
                                .size(12.0)
                                .color(WOOD_DARK),
                        );
                    });
                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        pixel_bold_label(ui, "清理范围：", 13.0, INK_PRIMARY);
                        let is_cur = self.terrain_reset_req.scope != "all";
                        if pixel_chip_button(ui, "仅当前所在地图（推荐）", if is_cur { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment }).clicked() {
                            self.terrain_reset_req.scope = "current".to_string();
                        }
                        if pixel_chip_button(ui, "全部已加载地图", if !is_cur { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment }).clicked() {
                            self.terrain_reset_req.scope = "all".to_string();
                        }
                    });
                    ui.add_space(8.0);

                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        pixel_checkbox(ui, &mut self.terrain_reset_req.reset_bushes, "重置地图灌木（等效 SMAPI bushreset，自动保护玩家种植的茶树苗）");
                        ui.add_space(4.0);
                        pixel_checkbox(ui, &mut self.terrain_reset_req.clean_out_of_bounds_terrain, "清理地图边界外错位地形（越界树木、草丛、地板、耕地）");
                        ui.add_space(4.0);
                        pixel_checkbox(ui, &mut self.terrain_reset_req.clean_out_of_bounds_clumps, "清理地图边界外大型资源块（越界树桩、圆木、巨石）");
                        ui.add_space(4.0);
                        pixel_checkbox(ui, &mut self.terrain_reset_req.clean_out_of_bounds_objects, "清理地图边界外残留杂物（越界杂草、石块、模组装饰）");
                        ui.add_space(4.0);
                        pixel_checkbox(ui, &mut self.terrain_reset_req.clean_water_blocked, "同时清理落在水面上的错位资源（谨慎开启）");
                    });

                    ui.add_space(10.0);
                    let in_game = self.companion.is_live_save_loaded();
                    let smapi_alive = self.smapi_proc.is_some();
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.add_enabled_ui(in_game && !self.terrain_reset_busy, |ui| {
                            if pixel_button(ui, if self.terrain_reset_busy { "执行中…" } else { "扫描预览（不改存档）" }, PixelBtnStyle::Gold).clicked() {
                                run_dry = Some(true);
                            }
                            if pixel_button(ui, "一键清理错位资源", PixelBtnStyle::Red).clicked() {
                                run_dry = Some(false);
                            }
                        });
                        ui.add_enabled_ui(smapi_alive, |ui| {
                            if pixel_chip_button(ui, "发送 SMAPI debug bushreset", PixelBtnStyle::Parchment)
                                .on_hover_text(i18n::localize_str("直接向 SMAPI 控制台发送内置 debug bushreset 命令（无需伴生 MOD）"))
                                .clicked()
                            {
                                send_bushreset_cmd = true;
                            }
                        });
                    });

                    if !in_game {
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new(i18n::localize_str("提示：请先启动游戏并进入目标存档，伴生 MOD 连接就绪后即可扫描与一键清理。").as_ref())
                                .size(12.0)
                                .color(INK_MUTED),
                        );
                    }

                    if let Some(res) = &self.terrain_reset_last {
                        ui.add_space(8.0);
                        match res {
                            Ok(r) => {
                                stardew_card(ui, JUNIMO_SOFT, JUNIMO_GREEN, |ui| {
                                    pixel_bold_label(ui, if r.dry_run { "扫描预览结果（未修改游戏）" } else { "清理执行完成" }, 13.5, JUNIMO_LO);
                                    ui.add_space(3.0);
                                    ui.label(RichText::new(&r.summary).size(12.5).color(INK_PRIMARY));
                                });
                            }
                            Err(err) => {
                                stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                                    pixel_bold_label(ui, "执行失败", 13.5, BERRY_LO);
                                    ui.label(RichText::new(err).size(12.0).color(INK_PRIMARY));
                                });
                            }
                        }
                    }
                });
            });

        if let Some(dry) = run_dry {
            self.terrain_reset_req.dry_run = dry;
            self.terrain_reset_busy = true;
            self.companion.request_terrain_reset(self.terrain_reset_req.clone());
        }
        if send_bushreset_cmd {
            if let Some(proc) = self.smapi_proc.as_mut() {
                match proc.send_command("debug bushreset") {
                    Ok(_) => self.set_status("已向 SMAPI 发送 debug bushreset 命令", false),
                    Err(e) => self.set_status(format!("发送 SMAPI 命令失败: {e}"), true),
                }
            }
        }
        if close_modal {
            self.show_terrain_reset_modal = false;
        }
    }

    pub(super) fn render_bug_solutions_modal(&mut self, ctx: &egui::Context) {
        if stardew_modal_backdrop(ctx, "bug_sol_dim", 180) {
            self.show_bug_solutions_modal = false;
        }

        let mut pending_act: Option<BugFixAction> = None;
        egui::Area::new(egui::Id::new("bug_solutions_catalog_modal"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(720.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Gear, 2.6);
                        pixel_bold_label(ui, "常见故障可视化预设方案库", 18.0, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                self.show_bug_solutions_modal = false;
                            }
                        });
                    });
                    ui.add_space(8.0);
                    let search_w = ui.available_width();
                    pixel_search_box(ui, &mut self.bug_solution_search, "粘贴报错关键词（如 403、24649、SMAPI、NAT、冲突…）", search_w);
                    ui.add_space(8.0);

                    let q = self.bug_solution_search.trim().to_lowercase();
                    let all = all_preset_bug_solutions();
                    egui::ScrollArea::vertical()
                        .id_salt("bug_solutions_scroll")
                        .max_height(460.0)
                        .show(ui, |ui| {
                            for sol in &all {
                                if !q.is_empty()
                                    && !sol.title.to_lowercase().contains(&q)
                                    && !sol.symptom_summary.to_lowercase().contains(&q)
                                    && !sol.root_cause.to_lowercase().contains(&q)
                                    && !sol.category.to_lowercase().contains(&q)
                                {
                                    continue;
                                }
                                if let Some(act) = self.render_visual_bug_solution_card(ui, sol) {
                                    pending_act = Some(act);
                                }
                                ui.add_space(8.0);
                            }
                        });
                });
            });

        if let Some(act) = pending_act {
            self.show_bug_solutions_modal = false;
            self.execute_bug_fix_action(act);
        }
    }

    /// CC-Switch-style Foreground Confirmation & Progress Modal for Vortex (nxm://) and Symlink/Folder Imports!
    pub(super) fn render_external_import_modal(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.external_import_modal.clone() else {
            return;
        };
        let mut close_modal = stardew_modal_backdrop(ctx, "ext_import_dim", 180);
        let mut trigger_nxm: Option<String> = None;
        let mut trigger_paths: Option<Vec<PathBuf>> = None;

        egui::Area::new(egui::Id::new("cc_switch_external_import_modal"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(540.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Chest, 2.8);
                        ui.vertical(|ui| {
                            pixel_bold_label(ui, &dlg.title, 17.5, INK_PRIMARY);
                            pixel_badge(ui, &dlg.source_label, HONEY_SOFT, WOOD_DARK);
                        });
                    });

                    ui.add_space(10.0);
                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        ui.label(RichText::new(&dlg.detail).size(13.0).color(INK_PRIMARY));
                    });

                    if dlg.started {
                        ui.add_space(10.0);
                        if !self.nexus_stage.is_empty() {
                            pixel_progress_bar(ui, self.nexus_progress, &self.nexus_stage, JUNIMO_GREEN);
                        } else if self.nexus_rx.is_none() {
                            match &self.last_nexus_result {
                                Some(Err(err)) => {
                                    stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                                        pixel_bold_label(ui, &format!("× 导入失败：{err}"), 13.5, BERRY_WARN);
                                    });
                                }
                                Some(Ok(name)) => {
                                    stardew_card(ui, JUNIMO_SOFT, JUNIMO_GREEN, |ui| {
                                        pixel_bold_label(ui, &format!("✓ 已成功导入并启用：{name}"), 14.0, JUNIMO_GREEN);
                                    });
                                }
                                None => {
                                    stardew_card(ui, JUNIMO_SOFT, JUNIMO_GREEN, |ui| {
                                        pixel_bold_label(ui, "✓ 导入任务已处理完毕", 14.0, JUNIMO_GREEN);
                                    });
                                }
                            }
                        }
                    }

                    if dlg.nxm_url.is_some() && self.config.nexus_api_key.trim().is_empty() {
                        ui.add_space(10.0);
                        stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                            ui.label(
                                RichText::new(i18n::localize_str("检测到尚未填写 Nexus Personal API Key，填入后点击「立即下载并安装」即可自动完成：").as_ref())
                                    .size(12.5)
                                    .color(BERRY_WARN),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    Vec2::new(340.0, 28.0),
                                    egui::TextEdit::singleline(&mut self.config.nexus_api_key)
                                        .password(true)
                                        .hint_text(i18n::localize_str("粘贴 Nexus Personal API Key…").as_ref()),
                                );
                                if pixel_chip_button(ui, "获取 Key", PixelBtnStyle::Gold).clicked() {
                                    open_url_in_browser("https://www.nexusmods.com/users/myaccount?tab=api");
                                }
                            });
                        });
                    }

                    let import_succeeded = dlg.started
                        && self.nexus_stage.is_empty()
                        && self.nexus_rx.is_none()
                        && !matches!(self.last_nexus_result, Some(Err(_)));

                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if let Some(ref u) = dlg.nxm_url {
                            let has_auth = !self.config.nexus_api_key.trim().is_empty()
                                || !self.config.nexus_session_cookie.trim().is_empty();
                            if !dlg.started {
                                if pixel_button(ui, "立即下载并安装", PixelBtnStyle::Green).clicked() && has_auth {
                                    self.config.save();
                                    dlg.started = true;
                                    trigger_nxm = Some(u.clone());
                                }
                            } else if !import_succeeded
                                && pixel_button(ui, "转入后台运行", PixelBtnStyle::Gold).clicked()
                            {
                                close_modal = true;
                                self.set_status("已转入后台任务队列继续下载安装，可在 MOD 库「后台任务」查看实时进度", false);
                            }
                        } else if !dlg.paths.is_empty() && !dlg.started
                            && pixel_button(ui, "确认导入至 MOD 库", PixelBtnStyle::Green).clicked() {
                                dlg.started = true;
                                trigger_paths = Some(dlg.paths.clone());
                            }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_button(ui, "关闭窗口", PixelBtnStyle::Parchment).clicked() {
                                close_modal = true;
                            }
                        });
                    });
                });
            });

        if close_modal {
            self.external_import_modal = None;
        } else {
            self.external_import_modal = Some(dlg);
        }
        if let Some(u) = trigger_nxm {
            self.handle_nxm_url(&u);
        }
        if let Some(paths) = trigger_paths {
            self.install_paths(&paths);
            self.external_import_modal = None;
        }
    }

    /// Visual Conflict Resolution Gallery Modal: side-by-side portrait/building preview to choose winner!
    pub(super) fn render_conflict_gallery_modal(&mut self, ctx: &egui::Context) {
        let Some(idx) = self.conflict_gallery_idx else { return };
        let Some(c) = self.conflicts.get(idx).cloned() else {
            self.conflict_gallery_idx = None;
            return;
        };

        let mut close = stardew_modal_backdrop(ctx, "cg_dim", 185);
        let mut disable_name: Option<String> = None;
        let mut next_idx: Option<usize> = None;

        egui::Area::new(egui::Id::new("visual_conflict_gallery_modal"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(720.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        pixel_badge(ui, &format!("冲突 {}/{}", idx + 1, self.conflicts.len()), BERRY_WARN, Color32::WHITE);
                        pixel_bold_label(ui, &format!("冲突目标：{}", c.target), 16.5, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                close = true;
                            }
                            if idx + 1 < self.conflicts.len() && pixel_chip_button(ui, "下一组 ▸", PixelBtnStyle::Gold).clicked() {
                                next_idx = Some(idx + 1);
                            }
                        });
                    });
                    ui.add_space(10.0);

                    let half_w = (ui.available_width() - 8.0) * 0.5;
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        // Side A
                        metro_tile(ui, half_w, 290.0, CREAM_CARD, Some(JUNIMO_GREEN), |ui| {
                            pixel_bold_label(ui, &format!("方案 A：{}", truncate_ellipsis(&c.mod_a, 18)), 14.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            if self.conflict_gallery_a_textures.is_empty() {
                                ui.label(RichText::new(i18n::localize_str("（该 Mod 无可预览立绘/贴图，请按名称选择）").as_ref()).size(12.0).color(INK_MUTED));
                            } else {
                                ui.horizontal_wrapped(|ui| {
                                    for (lbl, tex) in &self.conflict_gallery_a_textures {
                                        ui.vertical(|ui| {
                                            ui.image((tex.id(), Vec2::new(88.0, 88.0)));
                                            ui.label(RichText::new(truncate_ellipsis(lbl, 10)).size(10.5).color(INK_MUTED));
                                        });
                                    }
                                });
                            }
                            ui.add_space(8.0);
                            if pixel_button(ui, "保留 A（停用 B）", PixelBtnStyle::Green).clicked() {
                                disable_name = Some(c.mod_b.clone());
                            }
                        });

                        // Side B
                        metro_tile(ui, half_w, 290.0, CREAM_CARD, Some(HONEY_GOLD), |ui| {
                            pixel_bold_label(ui, &format!("方案 B：{}", truncate_ellipsis(&c.mod_b, 18)), 14.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            if self.conflict_gallery_b_textures.is_empty() {
                                ui.label(RichText::new(i18n::localize_str("（该 Mod 无可预览立绘/贴图，请按名称选择）").as_ref()).size(12.0).color(INK_MUTED));
                            } else {
                                ui.horizontal_wrapped(|ui| {
                                    for (lbl, tex) in &self.conflict_gallery_b_textures {
                                        ui.vertical(|ui| {
                                            ui.image((tex.id(), Vec2::new(88.0, 88.0)));
                                            ui.label(RichText::new(truncate_ellipsis(lbl, 10)).size(10.5).color(INK_MUTED));
                                        });
                                    }
                                });
                            }
                            ui.add_space(8.0);
                            if pixel_button(ui, "保留 B（停用 A）", PixelBtnStyle::Gold).clicked() {
                                disable_name = Some(c.mod_a.clone());
                            }
                        });
                    });
                });
            });

        if close {
            self.conflict_gallery_idx = None;
            self.conflict_gallery_a_textures.clear();
            self.conflict_gallery_b_textures.clear();
        } else if let Some(ni) = next_idx {
            self.open_conflict_gallery(ni, ctx);
        }
        if let Some(dn) = disable_name {
            if let Ok(msg) = self.disable_in_active_profile_by_name(&dn) {
                self.set_status(msg, false);
            }
            self.conflict_gallery_idx = None;
            self.conflict_gallery_a_textures.clear();
            self.conflict_gallery_b_textures.clear();
        }
    }

    pub(super) fn render_skin_preview_modal(&mut self, ctx: &egui::Context) {
        let Some(mod_name) = self.skin_preview_title.as_deref() else {
            return;
        };
        let title = format!(
            "{} ({})",
            i18n::localize_str("预览皮肤"),
            self.skin_preview_textures.len(),
        );
        let close = classic_modal(
            ctx,
            egui::Id::new("skin_preview_dialog"),
            ClassicModalSpec {
                title: &title,
                subtitle: Some(mod_name),
                icon: PixelIcon::Palette,
                width: 688.0,
                body_height: 464.0,
            },
            |ui| render_skin_preview_tiles(ui, &self.skin_preview_textures),
        );
        if close {
            self.skin_preview_title = None;
            self.skin_preview_textures.clear();
        }
    }

    pub(super) fn render_config_bridge_conflict_modal(&mut self, ctx: &egui::Context) {
        let mut choice: Option<ConfigBridgeMode> = None;
        let mut snooze = false;
        let menu_present = !self.config_bridge_conflict.is_empty();
        let game_running = self.smapi_proc.is_some();

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            snooze = true;
        }
        egui::Window::new(i18n::localize_str("选择祝尼魔设置中心的工作方式").as_ref())
            .collapsible(false)
            .resizable(false)
            .default_width(580.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(i18n::localize_str("祝尼魔设置中心让你在 JunimoBox 里读写其他 Mod 的设置。请选择它和游戏内设置菜单的配合方式，之后可在「系统设置 › 伴生 MOD」里随时更改：").as_ref())
                        .size(13.0)
                        .color(INK_PRIMARY),
                );
                if menu_present {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(i18n::localize_str("当前方案已启用独立设置菜单。").as_ref())
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                }
                ui.add_space(10.0);

                if pixel_button(ui, "1. 同步模式（推荐）", PixelBtnStyle::Green).clicked() {
                    choice = Some(ConfigBridgeMode::Sync);
                }
                ui.label(
                    RichText::new(if menu_present {
                        "游戏内照常用已装的设置菜单；伴生 MOD 用自己的身份复制一份，JunimoBox 里也能读写同样的设置。"
                    } else {
                        "自动下载安装独立设置菜单，游戏内照常用它；伴生 MOD 用自己的身份复制一份，JunimoBox 里也能读写同样的设置。"
                    })
                    .size(12.0)
                    .color(INK_MUTED),
                );
                ui.add_space(8.0);

                if pixel_button(ui, "2. 独立模式", PixelBtnStyle::Wood).clicked() {
                    choice = Some(ConfigBridgeMode::Standalone);
                }
                ui.label(
                    RichText::new(i18n::localize_str("不装独立设置菜单，由伴生 MOD 直接接收其他 Mod 的设置，只在 JunimoBox 里调整。把设置菜单设为「必需前置」的 Mod 仍需要同步模式。").as_ref())
                        .size(12.0)
                        .color(INK_MUTED),
                );
                ui.add_space(8.0);

                if pixel_button(ui, "3. 关闭祝尼魔设置中心", PixelBtnStyle::Parchment).clicked() {
                    choice = Some(ConfigBridgeMode::Off);
                }
                ui.label(
                    RichText::new(i18n::localize_str("JunimoBox 不再读写其他 Mod 的设置。").as_ref())
                        .size(12.0)
                        .color(INK_MUTED),
                );

                if game_running {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(i18n::localize_str("游戏正在运行：所选方式会在下次启动游戏时生效。").as_ref())
                            .size(12.0)
                            .color(BERRY_WARN),
                    );
                }
                ui.add_space(10.0);
                ui.separator();
                if pixel_chip_button(ui, "稍后再说", PixelBtnStyle::Parchment).clicked() {
                    snooze = true;
                }
            });

        if let Some(mode) = choice {
            self.apply_config_bridge_choice(mode);
        } else if snooze {
            self.config_bridge_dialog_snoozed = true;
        }
    }

    pub(super) fn render_web_log_parser_modal(&mut self, ctx: &egui::Context) {
        let mut open = self.show_web_log_modal;
        let mut trigger_fetch = false;
        let mut pending_fix: Option<AutoFix> = None;

        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.show_web_log_modal = false;
            return;
        }
        egui::Window::new(i18n::localize_str("SMAPI 网页日志解析器 · smapi.io/log").as_ref())
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(680.0)
            .default_height(480.0)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(i18n::localize_str("粘贴任意 smapi.io/log/<id> 分享链接或日志 ID，即可在本地可视化评分、解析所有已加载/跳过 Mod 与报错并一键修复。").as_ref())
                        .size(12.5)
                        .color(INK_MUTED),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.web_log_url_input)
                            .desired_width(470.0)
                            .hint_text("https://smapi.io/log/xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"),
                    );
                    if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        trigger_fetch = true;
                    }
                    let busy = self.web_log_rx.is_some();
                    let clicked = pixel_button(
                        ui,
                        if busy { "解析中" } else { "开始解析" },
                        PixelBtnStyle::Green,
                    )
                    .clicked();
                    if busy {
                        junimo_spinner(ui, 22.0);
                    }
                    if clicked && !busy {
                        trigger_fetch = true;
                    }
                });

                if let Some(err) = &self.web_log_error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("解析失败：{err}")).size(12.5).color(BERRY_WARN));
                }

                if let Some(res) = self.web_log_result.clone() {
                    ui.add_space(8.0);
                    let score_col = if res.summary.health_score >= 85 {
                        JUNIMO_GREEN
                    } else if res.summary.health_score >= 60 {
                        HONEY_GOLD
                    } else {
                        BERRY_WARN
                    };
                    stardew_card(ui, CREAM_CARD, score_col, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            pixel_bold_label(ui, &format!("健康评分：{} 分", res.summary.health_score), 16.0, score_col);
                            pixel_badge(ui, &format!("已加载 {} Mod", res.summary.active_count), JUNIMO_SOFT, JUNIMO_LO);
                            pixel_badge(ui, &format!("异常/跳过 {} 项", res.summary.error_or_skipped_count), BERRY_SOFT, BERRY_LO);
                            pixel_badge(ui, &format!("共 {} 行", res.total_lines), PARCHMENT_BG, INK_MUTED);
                        });
                        ui.label(RichText::new(&res.summary.headline).size(12.5).color(INK_PRIMARY));
                    });

                    ui.add_space(6.0);
                    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                        if res.alerts.is_empty() {
                            ui.label(RichText::new(i18n::localize_str("未发现需要处理的报错或警告！").as_ref()).size(13.0).color(JUNIMO_GREEN));
                        } else {
                            for alert in &res.alerts {
                                let border = match alert.severity {
                                    AlertSeverity::Error => BERRY_WARN,
                                    AlertSeverity::Warning => HONEY_GOLD,
                                    AlertSeverity::Info => WOOD_BORDER,
                                };
                                stardew_card(ui, CREAM_CARD, border, |ui| {
                                    ui.horizontal(|ui| {
                                        pixel_bold_label(ui, &alert.title, 13.0, INK_PRIMARY);
                                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                            if alert.fix != AutoFix::None
                                                && pixel_chip_button(ui, "一键修复", PixelBtnStyle::Gold).clicked() {
                                                    pending_fix = Some(alert.fix.clone());
                                                }
                                        });
                                    });
                                    ui.label(RichText::new(&alert.suggestion).size(11.5).color(INK_MUTED));
                                });
                                ui.add_space(4.0);
                            }
                        }
                    });
                }
            });

        self.show_web_log_modal = open;
        if trigger_fetch && !self.web_log_url_input.trim().is_empty() {
            self.web_log_error = None;
            self.web_log_rx = Some(spawn_fetch_smapi_web_log(self.web_log_url_input.clone()));
        }
        if let Some(fix) = pending_fix {
            let idx = self.smart_alerts.len();
            self.smart_alerts.push(SmartAlert {
                severity: AlertSeverity::Warning,
                mod_name: String::new(),
                title: "来自 SMAPI 网页日志的一键修复".into(),
                suggestion: String::new(),
                fix,
                resolved: false,
                raw: String::new(),
            });
            self.apply_autofix(idx);
        }
    }
}

#[cfg(test)]
mod skin_preview_dialog_tests {
    use super::*;

    #[test]
    fn classic_modal_skin_preview_preserves_texture_shape_and_releases_on_escape() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        let texture = ctx.load_texture(
            "preview_test",
            egui::ColorImage::new([48, 16], Color32::GREEN),
            egui::TextureOptions::NEAREST,
        );
        let texture_id = texture.id();
        app.skin_preview_title = Some("Long Mod Title ".repeat(14));
        app.skin_preview_textures = (0..12)
            .map(|_| ("Long texture filename ".repeat(12), "Characters/Portraits".repeat(8), texture.clone()))
            .collect();

        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(294.0, 290.0));
        let mut frame = |events| {
            ctx.run(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ctx| {
                app.render_skin_preview_modal(ctx);
            })
        };
        frame(vec![]);
        let rendered = frame(vec![]);
        let meshes: Vec<_> = rendered.shapes.iter()
            .filter_map(|shape| match &shape.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == texture_id => Some((mesh, shape.clip_rect)),
                _ => None,
            })
            .collect();
        assert!(!meshes.is_empty(), "no skin preview was drawn on the production path");
        for (mesh, clip) in meshes {
            let r = mesh.calc_bounds();
            assert!((r.width() / r.height() - 3.0).abs() < 0.01);
            assert!(clip.right() <= screen.right() - 10.0);
            assert!(clip.bottom() <= screen.bottom() - 10.0);
        }
        frame(vec![egui::Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]);
        assert!(app.skin_preview_title.is_none());
        assert!(app.skin_preview_textures.is_empty());
    }
}

#[cfg(test)]
mod preset_dialog_tests {
    use super::*;

    #[test]
    fn preset_editor_bounds_tiles_and_pins_done_above_scrolling_content() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.mod_org.custom_categories = vec!["长分类LongCategory".repeat(40); 25];
        app.mod_org.tags = vec![crate::mod_org::ModTagDef {
            id: "fixture".into(),
            name: "测试标签LongTag".repeat(40),
            color: [40, 100, 50],
        }];
        for (width, lang) in [
            (1280.0, i18n::AppLang::En),
            (320.0, i18n::AppLang::ZhHans),
            (400.0, i18n::AppLang::En),
        ] {
            i18n::set_active_lang(lang);
            app.editing_mod_org = Some(("fixture".into(), "超长名称LongModName".repeat(60)));
            let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 380.0));
            let mut frame = |events| {
                ctx.run(egui::RawInput { screen_rect: Some(screen), events, ..Default::default() }, |ctx| {
                    app.render_mod_org_modals(ctx);
                })
            };
            frame(vec![]);
            frame(vec![]);
            let output = frame(vec![]);
            let bounds = ctx.memory(|m| m.area_rect(egui::Id::new("mod_org_modal")).unwrap());
            assert!(screen.shrink(10.0).contains_rect(bounds), "{bounds:?} at {width}");
            assert!(bounds.width() <= 541.0);
            let mut tiles = vec![];
            let mut done = None;
            for shape in output.shapes {
                match shape.shape {
                    egui::Shape::Rect(r) if r.rect.size() == Vec2::splat(36.0) => {
                        assert!(bounds.contains_rect(r.rect));
                        tiles.push(r.rect);
                    }
                    egui::Shape::Text(t) if t.galley.text() == i18n::localize_str("完成") => {
                        done = Some(t.pos + 0.5 * t.galley.size());
                    }
                    _ => {}
                }
            }
            assert_eq!(tiles.len(), ModBadgeIcon::ALL.len());
            assert!(tiles.last().unwrap().top() > tiles[0].top());
            let pos = done.expect("visible completion action");
            assert!(pos.x > bounds.right() - 90.0 && pos.y < bounds.top() + 60.0);
            let click = |pressed| egui::Event::PointerButton {
                pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default(),
            };
            frame(vec![egui::Event::PointerMoved(pos), click(true), click(false)]);
            assert!(app.editing_mod_org.is_none());
        }
    }
}
