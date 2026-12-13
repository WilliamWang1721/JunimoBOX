//! Extracted view/controller submodule `editor_view` from `src/app.rs`.

use super::*;

const GOD_EDITOR_PICKER_STATUS_WIDTH: f32 = 14.0;

fn god_editor_picker_width(ui: &egui::Ui, mode: Option<bool>) -> f32 {
    let label = i18n::localize_str("选择存档");
    let text = ui.painter().layout_no_wrap(
        label.into_owned(),
        egui::FontId::proportional(13.5),
        Color32::WHITE,
    );
    text.size().x + 18.0 + mode.map_or(0.0, |_| GOD_EDITOR_PICKER_STATUS_WIDTH + ui.spacing().item_spacing.x)
}

fn god_editor_save_picker(ui: &mut egui::Ui, mode: Option<bool>) -> egui::Response {
    // The page header lays out actions right-to-left. Keep the indicator on the left
    // of its own button and reserve space for the pair as one action.
    let mode_label = i18n::localize_str(if mode == Some(true) {
        "实时模式"
    } else {
        "离线存档模式"
    });
    let size = Vec2::new(god_editor_picker_width(ui, mode), 28.0);
    ui.allocate_ui_with_layout(size, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        if let Some(is_live) = mode {
            let (rect, response) = ui.allocate_exact_size(
                Vec2::splat(GOD_EDITOR_PICKER_STATUS_WIDTH),
                egui::Sense::hover(),
            );
            let painter = ui.painter();
            if is_live {
                painter.circle_filled(rect.center(), 5.0, JUNIMO_LO);
            } else {
                painter.circle_stroke(rect.center(), 4.25, egui::Stroke::new(1.5_f32, INK_MUTED));
            }
            response.on_hover_text(mode_label.as_ref());
        }
        let picker = pixel_chip_button(ui, "选择存档", PixelBtnStyle::Gold);
        if mode.is_some() {
            picker.widget_info(|| egui::WidgetInfo::labeled(
                egui::WidgetType::Button, ui.is_enabled(),
                format!("{} · {mode_label}", i18n::localize_str("选择存档")),
            ));
            picker.on_hover_text(mode_label.as_ref())
        } else {
            picker
        }
    }).inner
}

impl JunimoApp {
    /// Skeuomorphic In-Game God Editor + Official-Style Save Picker Modal + Hidden Advanced Editor!
    pub(super) fn render_editor_view(&mut self, ui: &mut egui::Ui) {
        let mode = (!self.show_advanced_editor && self.config.god_mode_enabled)
            .then(|| self.companion.is_live_save_loaded());
        let mut open_save_picker = false;
        let picker_width = god_editor_picker_width(ui, mode);
        crate::theme::page_header_banner_with_primary(
            ui,
            PixelIcon::Coin,
            "上帝编辑器",
            "编辑金币、技能和农场存档",
            (picker_width, |ui: &mut egui::Ui| {
                open_save_picker = god_editor_save_picker(ui, mode).clicked();
            }),
            |ui| {
                if pixel_button(
                    ui,
                    if self.show_advanced_editor { "返回存档编辑" } else { "高级编辑 ▸" },
                    PixelBtnStyle::Parchment,
                )
                .clicked()
                {
                    self.show_advanced_editor = !self.show_advanced_editor;
                    if self.show_advanced_editor {
                        self.save_config_editor.load_if_needed();
                    }
                }
                if self.config.god_mode_enabled
                    && pixel_button(ui, "关闭上帝模式", PixelBtnStyle::Red).clicked() {
                        self.config.god_mode_enabled = false;
                        self.config.save();
                        self.set_status("已关闭上帝模式", false);
                    }
            },
        );
        if open_save_picker {
            self.refresh_backups();
            self.show_save_picker_modal = true;
        }

        if self.show_advanced_editor {
            self.render_save_config_editor(ui);
        } else {
            self.render_save_god_bento(ui);
        }
    }

    pub(super) fn render_save_god_bento(&mut self, ui: &mut egui::Ui) {
        if !self.config.god_mode_enabled {
            stardew_panel(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(32.0);
                    draw_pixel_icon(ui, PixelIcon::Coin, 4.2);
                    ui.add_space(10.0);
                    pixel_bold_label(ui, "上帝模式（作弊模式）当前未开启", 18.0, INK_PRIMARY);
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(i18n::localize_str("开启后可修改金币、技能和时间，并发放物品。").as_ref())
                            .size(13.0)
                            .color(INK_MUTED),
                    );
                    ui.add_space(14.0);
                    if pixel_button(ui, "开启上帝模式（作弊模式）", PixelBtnStyle::Gold).clicked() {
                        self.show_god_mode_confirm_modal = true;
                    }
                    ui.add_space(28.0);
                });
            });
            return;
        }

        let is_live = self.companion.is_live_save_loaded();
        if is_live && self.god_fields.is_none() {
            if let Some(st) = self.companion.live_state.clone() {
                self.sync_god_fields_from_live(&st);
            }
        }

        let Some(mut fields) = self.god_fields.clone() else {
            stardew_panel(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(30.0);
                    draw_pixel_farmer(ui, 4.5, [124, 68, 34], [68, 128, 188]);
                    ui.add_space(10.0);
                    pixel_bold_label(ui, "尚未选择农场存档", 16.0, INK_PRIMARY);
                    ui.add_space(10.0);
                    if pixel_button(ui, "打开星露谷读档面板", PixelBtnStyle::Gold).clicked() {
                        self.refresh_backups();
                        self.show_save_picker_modal = true;
                    }
                    ui.add_space(24.0);
                });
            });
            return;
        };

        let mut do_save_offline = false;
        let mut do_apply_live = false;
        let mut refresh_live = false;
        let mut quick_live_payload: Option<GodEditPayload> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            let total_w = ui.available_width();
            let left_w = (total_w * 0.56 - 8.0).max(320.0);
            let right_w = (total_w - left_w - 14.0).max(240.0);

            ui.horizontal_top(|ui| {
                // LEFT: Skeuomorphic Gold Coin Panel + Stepper Presets + Skills
                ui.vertical(|ui| {
                    ui.set_width(left_w);
                    stardew_panel(ui, |ui| {
                        pixel_bold_label(ui, "农场金币", 16.0, INK_PRIMARY);
                        ui.add_space(8.0);
                        stardew_gold_coin_bar(ui, fields.money);
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            for (lbl, delta, st) in [
                                ("-1万", -10_000, PixelBtnStyle::Red),
                                ("-1000", -1_000, PixelBtnStyle::Parchment),
                                ("+1000", 1_000, PixelBtnStyle::Parchment),
                                ("+1万", 10_000, PixelBtnStyle::Gold),
                                ("+10万", 100_000, PixelBtnStyle::Green),
                            ] {
                                if pixel_chip_button(ui, lbl, st).clicked() {
                                    fields.money = (fields.money + delta).clamp(0, 999_999_999);
                                    if is_live {
                                        quick_live_payload = Some(GodEditPayload {
                                            money_delta: Some(delta),
                                            ..Default::default()
                                        });
                                    }
                                }
                            }
                        });
                    });

                    ui.add_space(10.0);

                    // Skills Panel
                    stardew_panel(ui, |ui| {
                        ui.horizontal(|ui| {
                            pixel_bold_label(ui, "五大技能等级", 16.0, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "一键全满", PixelBtnStyle::Gold).clicked() {
                                    fields.farming_level = 10;
                                    fields.mining_level = 10;
                                    fields.foraging_level = 10;
                                    fields.fishing_level = 10;
                                    fields.combat_level = 10;
                                    if is_live {
                                        quick_live_payload = Some(GodEditPayload {
                                            farming_level: Some(10),
                                            mining_level: Some(10),
                                            foraging_level: Some(10),
                                            fishing_level: Some(10),
                                            combat_level: Some(10),
                                            ..Default::default()
                                        });
                                    }
                                }
                            });
                        });
                        ui.add_space(8.0);
                        for (skill_idx, (lbl, val)) in [
                            ("耕种", &mut fields.farming_level),
                            ("采矿", &mut fields.mining_level),
                            ("采集", &mut fields.foraging_level),
                            ("钓鱼", &mut fields.fishing_level),
                            ("战斗", &mut fields.combat_level),
                        ]
                        .into_iter()
                        .enumerate()
                        {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(lbl).size(14.0));
                                let prev = *val;
                                if pixel_chip_button(ui, "-", PixelBtnStyle::Parchment).clicked() {
                                    *val = (*val - 1).clamp(0, 10);
                                }
                                pixel_badge(ui, &format!("Lv.{val}"), HONEY_SOFT, INK_PRIMARY);
                                if pixel_chip_button(ui, "+", PixelBtnStyle::Green).clicked() {
                                    *val = (*val + 1).clamp(0, 10);
                                }
                                if is_live && *val != prev {
                                    let mut payload = GodEditPayload::default();
                                    match skill_idx {
                                        0 => payload.farming_level = Some(*val),
                                        1 => payload.mining_level = Some(*val),
                                        2 => payload.foraging_level = Some(*val),
                                        3 => payload.fishing_level = Some(*val),
                                        _ => payload.combat_level = Some(*val),
                                    }
                                    quick_live_payload = Some(payload);
                                }
                            });
                        }
                    });
                });

                ui.add_space(12.0);

                // RIGHT: Character Identity + Vitals + Backpack + Live Controls
                ui.vertical(|ui| {
                    ui.set_width(right_w);
                    stardew_panel(ui, |ui| {
                        pixel_bold_label(ui, "农夫档案", 16.0, INK_PRIMARY);
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(i18n::localize_str("主角:").as_ref());
                            ui.text_edit_singleline(&mut fields.player_name);
                        });
                        ui.horizontal(|ui| {
                            ui.label(i18n::localize_str("农场:").as_ref());
                            ui.text_edit_singleline(&mut fields.farm_name);
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(i18n::localize_str("体力上限:").as_ref());
                            let st_r = ui.add(egui::DragValue::new(&mut fields.max_stamina).range(100..=2000));
                            if is_live && (st_r.drag_stopped() || (st_r.lost_focus() && st_r.changed())) {
                                quick_live_payload = Some(GodEditPayload {
                                    max_stamina: Some(fields.max_stamina),
                                    ..Default::default()
                                });
                            }
                            ui.label(i18n::localize_str("生命上限:").as_ref());
                            let hp_r = ui.add(egui::DragValue::new(&mut fields.max_health).range(100..=2000));
                            if is_live && (hp_r.drag_stopped() || (hp_r.lost_focus() && hp_r.changed())) {
                                quick_live_payload = Some(GodEditPayload {
                                    max_health: Some(fields.max_health),
                                    ..Default::default()
                                });
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(i18n::localize_str("背包:").as_ref());
                            for n in [12, 24, 36] {
                                let st = if fields.max_items == n { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment };
                                if pixel_chip_button(ui, &format!("{n}格"), st).clicked() && fields.max_items != n {
                                    if n < fields.max_items {
                                        self.pending_backpack_shrink = Some(n);
                                    } else {
                                        self.pending_backpack_shrink = None;
                                        fields.max_items = n;
                                        if is_live {
                                            quick_live_payload = Some(GodEditPayload {
                                                max_items: Some(n),
                                                ..Default::default()
                                            });
                                        }
                                    }
                                }
                            }
                        });
                        if let Some(target_n) = self.pending_backpack_shrink {
                            ui.add_space(6.0);
                            stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "⚠ 缩小背包（{}格 → {target_n}格）可能导致超出格子的物品永久丢失！",
                                            fields.max_items
                                        ))
                                        .size(12.0)
                                        .strong()
                                        .color(BERRY_WARN),
                                    );
                                    if pixel_chip_button(ui, "确认缩小", PixelBtnStyle::Red).clicked() {
                                        fields.max_items = target_n;
                                        self.pending_backpack_shrink = None;
                                        if is_live {
                                            quick_live_payload = Some(GodEditPayload {
                                                max_items: Some(target_n),
                                                ..Default::default()
                                            });
                                        }
                                    }
                                    if pixel_chip_button(ui, "取消", PixelBtnStyle::Parchment).clicked() {
                                        self.pending_backpack_shrink = None;
                                    }
                                });
                            });
                        }
                        ui.add_space(12.0);
                        ui.horizontal_wrapped(|ui| {
                            if is_live {
                                if pixel_button(ui, "应用到游戏", PixelBtnStyle::Green).clicked() {
                                    do_apply_live = true;
                                }
                                if pixel_chip_button(ui, "从游戏同步最新值", PixelBtnStyle::Parchment).clicked() {
                                    refresh_live = true;
                                }
                                if pixel_chip_button(ui, "回满体力与生命", PixelBtnStyle::Gold).clicked() {
                                    quick_live_payload = Some(GodEditPayload {
                                        refill_vitals: Some(true),
                                        ..Default::default()
                                    });
                                }
                            } else {
                                if pixel_button(ui, "保存修改到存档", PixelBtnStyle::Green).clicked() {
                                    do_save_offline = true;
                                }
                                pixel_badge(ui, "自动备份", JUNIMO_SOFT, JUNIMO_LO);
                            }
                        });
                    });

                    if is_live {
                        ui.add_space(10.0);
                        stardew_panel(ui, |ui| {
                            pixel_bold_label(ui, "世界控制", 15.0, INK_PRIMARY);
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.label(i18n::localize_str("冻结时间:").as_ref());
                                if toggle_switch(ui, self.live_god_freeze_time).clicked() {
                                    self.live_god_freeze_time = !self.live_god_freeze_time;
                                    self.companion
                                        .send_command("set_freeze_time", Some(self.live_god_freeze_time));
                                }
                                ui.add_space(8.0);
                                ui.label(i18n::localize_str("齐钻:").as_ref());
                                ui.add(egui::DragValue::new(&mut self.live_god_qi_gems).range(0..=99999));
                                if pixel_chip_button(ui, "应用", PixelBtnStyle::Parchment).clicked() {
                                    quick_live_payload = Some(GodEditPayload {
                                        qi_gems: Some(self.live_god_qi_gems),
                                        ..Default::default()
                                    });
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(i18n::localize_str("跳转时间:").as_ref());
                                for (lbl, tod) in [("06:00", 600), ("09:00", 900), ("12:00", 1200), ("18:00", 1800), ("22:00", 2200)] {
                                    if pixel_chip_button(ui, lbl, PixelBtnStyle::Parchment).clicked() {
                                        self.live_god_time_of_day = tod;
                                        quick_live_payload = Some(GodEditPayload {
                                            time_of_day: Some(tod),
                                            ..Default::default()
                                        });
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(i18n::localize_str("明日天气:").as_ref());
                                for (lbl, code) in [("晴天", "Sun"), ("下雨", "Rain"), ("雷雨", "Storm"), ("下雪", "Snow"), ("绿雨", "GreenRain")] {
                                    let st = if self.live_god_weather_tomorrow.eq_ignore_ascii_case(code) {
                                        PixelBtnStyle::Green
                                    } else {
                                        PixelBtnStyle::Parchment
                                    };
                                    if pixel_chip_button(ui, lbl, st).clicked() {
                                        self.live_god_weather_tomorrow = code.to_string();
                                        quick_live_payload = Some(GodEditPayload {
                                            weather_tomorrow: Some(code.to_string()),
                                            ..Default::default()
                                        });
                                    }
                                }
                            });
                        });
                    }
                });
            });

            ui.add_space(10.0);
            self.render_live_item_spawner_panel(ui, is_live);
        });

        if refresh_live {
            if let Some(state) = self.companion.live_state.clone() {
                self.sync_god_fields_from_live(&state);
                self.set_status("已同步游戏内当前实时数值", false);
                return;
            }
        }
        self.god_fields = Some(fields.clone());
        if let Some(payload) = quick_live_payload {
            self.companion.send_god_edit(payload);
        }
        if do_apply_live {
            self.companion.send_god_edit(GodEditPayload {
                money: Some(fields.money),
                total_money_earned: Some(fields.total_money_earned.max(fields.money)),
                max_stamina: Some(fields.max_stamina),
                max_health: Some(fields.max_health),
                max_items: Some(fields.max_items),
                farming_level: Some(fields.farming_level),
                mining_level: Some(fields.mining_level),
                foraging_level: Some(fields.foraging_level),
                fishing_level: Some(fields.fishing_level),
                combat_level: Some(fields.combat_level),
                player_name: Some(fields.player_name.clone()),
                farm_name: Some(fields.farm_name.clone()),
                qi_gems: Some(self.live_god_qi_gems),
                ..Default::default()
            });
        }
        if do_save_offline {
            if self.is_game_running_any() {
                self.set_status("Close the game before editing the save on disk.", true);
                return;
            }
            let Some(save_root) = fields.xml_path.parent().and_then(|farm| farm.parent()) else {
                self.set_status("Cannot identify the save root.", true);
                return;
            };
            if let Err(error) = create_save_backup(
                save_root, &self.config.backup_root_dir(), "编辑前保护", &self.config.backup,
            ) {
                self.set_status(error, true);
                return;
            }
            match save_god_fields(&fields) {
                Ok(_) => self.set_status("存档修改已保存", false),
                Err(e) => self.set_status(e, true),
            }
        }
    }

    fn render_save_config_editor(&mut self, ui: &mut egui::Ui) {
        // Avoid invoking process discovery every frame (it spawns a process on macOS).
        let running = self.smapi_proc.is_some()
            || self.smapi_proc_second.is_some()
            || self.companion.is_live_save_loaded();
        stardew_panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(ui, "存档配置", 16.0, INK_PRIMARY);
                if let Some(folder) = self.save_config_editor.selected_folder() {
                    ui.label(RichText::new(folder).color(INK_MUTED));
                }
            });
            ui.add_space(6.0);
            if let Some(reason) = self.save_config_editor.unavailable_reason() {
                ui.label(i18n::localize_str(reason).as_ref());
            }
            if let Some(draft) = self.save_config_editor.draft_mut() {
                let height = (ui.available_height() - 100.0).clamp(120.0, 480.0);
                egui::ScrollArea::both()
                    .id_salt("game_save_config_text")
                    .max_height(height)
                    .show(ui, |ui| {
                        ui.add(egui::TextEdit::multiline(draft).code_editor()
                            .desired_width(ui.available_width()).desired_rows(12));
                    });
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if self.save_config_editor.selected_folder().is_none() {
                    if pixel_chip_button(ui, "选择存档", PixelBtnStyle::Gold).clicked() {
                        self.refresh_backups();
                        self.show_save_picker_modal = true;
                    }
                    return;
                }
                let has_draft = self.save_config_editor.draft_mut().is_some();
                if has_draft && ui.add_enabled_ui(!running, |ui| {
                    pixel_button(ui, "保存配置", PixelBtnStyle::Green)
                }).inner.clicked() {
                    if self.is_game_running_any() {
                        self.set_status("关闭游戏后才能保存配置", true);
                    } else {
                        match self.save_config_editor.save() {
                            Ok(()) => self.set_status("存档配置已保存", false),
                            Err(reason) => self.set_status(reason, true),
                        }
                    }
                }
                let reload = if self.save_config_editor.is_dirty() {
                    "放弃修改并重新读取"
                } else {
                    "重新读取配置"
                };
                if pixel_chip_button(ui, reload, PixelBtnStyle::Parchment).clicked() {
                    self.save_config_editor.load();
                }
                if has_draft && running {
                    ui.label(i18n::localize_str("关闭游戏后才能保存配置").as_ref());
                }
            });
        });
    }

    pub(super) fn render_god_mode_confirm_modal(&mut self, ctx: &egui::Context) {
        if stardew_modal_backdrop(ctx, "god_confirm_dim", 185) {
            self.show_god_mode_confirm_modal = false;
        }

        egui::Area::new(egui::Id::new("god_mode_cheat_warning_modal"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(500.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        pixel_badge(ui, "作弊提示", BERRY_WARN, Color32::WHITE);
                        pixel_bold_label(ui, "确认开启上帝模式（作弊模式）？", 17.5, INK_PRIMARY);
                    });
                    ui.add_space(10.0);
                    stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                        ui.label(
                            RichText::new(i18n::localize_str("开启后可修改金币、技能和时间，并发放物品。这会改变原版游戏体验。确认开启？").as_ref())
                                .size(13.5)
                                .color(INK_PRIMARY),
                        );
                    });
                    ui.add_space(14.0);
                    ui.horizontal(|ui| {
                        if pixel_button(ui, "确认开启上帝模式", PixelBtnStyle::Green).clicked() {
                            self.config.god_mode_enabled = true;
                            self.config.save();
                            self.show_god_mode_confirm_modal = false;
                            if self.companion.is_live_save_loaded() {
                                self.companion.request_game_items();
                            }
                            self.set_status("已开启上帝模式（可随时在右上角或系统设置关闭）", false);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_button(ui, "取消，保持关闭", PixelBtnStyle::Parchment).clicked() {
                                self.show_god_mode_confirm_modal = false;
                            }
                        });
                    });
                });
            });
    }

    pub(super) fn render_live_item_spawner_panel(&mut self, ui: &mut egui::Ui, is_live: bool) {
        stardew_panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(ui, "物品发放器", 15.5, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if is_live && pixel_chip_button(ui, "同步游戏全物品(含Mod)", PixelBtnStyle::Gold).clicked() {
                        self.companion.request_game_items();
                    }
                });
            });
            ui.add_space(6.0);

            // Search + Count + Quality + Custom ID row
            ui.horizontal_wrapped(|ui| {
                pixel_search_box(ui, &mut self.god_item_search, "搜索物品名或 ID（如 五彩碎片、74、小桶…）", 230.0);
                ui.label(i18n::localize_str("数量:").as_ref());
                ui.add(egui::DragValue::new(&mut self.god_item_count).range(1..=999));
                for n in [1, 5, 20, 99] {
                    if pixel_chip_button(
                        ui,
                        &format!("×{n}"),
                        if self.god_item_count == n { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.god_item_count = n;
                    }
                }
                ui.label(i18n::localize_str("品质:").as_ref());
                for (q, lbl) in [(0, "普通"), (1, "银星"), (2, "金星"), (4, "铱星")] {
                    if pixel_chip_button(
                        ui,
                        lbl,
                        if self.god_item_quality == q { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.god_item_quality = q;
                    }
                }
            });

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for cat in ["全部", "稀有神器", "矿物材料", "作物与酒", "农具机器", "武器装备", "鱼类图鉴"] {
                    let sel = self.god_item_category == cat;
                    if pixel_chip_button(
                        ui,
                        cat,
                        if sel { PixelBtnStyle::Wood } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.god_item_category = cat.to_string();
                    }
                }
                ui.add_space(8.0);
                ui.add_sized(
                    Vec2::new(150.0, 26.0),
                    egui::TextEdit::singleline(&mut self.god_item_custom_id)
                        .hint_text(i18n::localize_str("自定义 ID 如 (O)74").as_ref()),
                );
                if pixel_chip_button(ui, "按 ID 发放", PixelBtnStyle::Green).clicked() {
                    let raw_id = self.god_item_custom_id.trim();
                    if !raw_id.is_empty() {
                        let qid = if raw_id.starts_with('(') {
                            raw_id.to_string()
                        } else {
                            format!("(O){raw_id}")
                        };
                        if is_live {
                            self.companion.give_item(GiveItemPayload {
                                item_id: qid,
                                count: self.god_item_count,
                                quality: self.god_item_quality,
                            });
                        } else {
                            self.set_status("请先进入游戏存档，再发放物品", true);
                        }
                    }
                }
            });

            ui.add_space(8.0);
            let q = self.god_item_search.trim().to_lowercase();
            let cat_filter = self.god_item_category.clone();
            let mut give_id: Option<String> = None;

            egui::ScrollArea::vertical()
                .id_salt("god_item_spawner_grid")
                .max_height(210.0)
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let mut shown = 0usize;
                        for item in &self.god_item_catalog {
                            if cat_filter != "全部" && item.category != cat_filter {
                                continue;
                            }
                            if !q.is_empty()
                                && !item.display_name.to_lowercase().contains(&q)
                                && !item.qualified_id.to_lowercase().contains(&q)
                            {
                                continue;
                            }
                            if shown >= 120 {
                                break;
                            }
                            shown += 1;
                            let btn_lbl = format!("+ {}", truncate_ellipsis(&item.display_name, 16));
                            if pixel_chip_button(ui, &btn_lbl, PixelBtnStyle::Parchment)
                                .on_hover_text(format!(
                                    "点击立刻发放 {} ×{}\n物品 ID: {}",
                                    item.display_name, self.god_item_count, item.qualified_id
                                ))
                                .clicked()
                            {
                                give_id = Some(item.qualified_id.clone());
                            }
                        }
                        if shown == 0 {
                            ui.label(RichText::new(i18n::localize_str("未找到匹配物品，可直接输入物品 ID 点击「按 ID 发放」。").as_ref()).size(12.5).color(INK_MUTED));
                        }
                    });
                });

            if let Some(qid) = give_id {
                if is_live {
                    self.companion.give_item(GiveItemPayload {
                        item_id: qid,
                        count: self.god_item_count,
                        quality: self.god_item_quality,
                    });
                } else {
                    self.set_status("请先进入游戏存档，再发放物品", true);
                }
            }
        });
    }
}

#[cfg(test)]
mod editor_header_tests {
    use super::*;

    #[test]
    fn picker_stays_visible_with_a_single_status_dot_on_its_left() {
        for width in [330.0, 560.0, 860.0] {
            let ctx = egui::Context::default();
            let mut picker_rect = egui::Rect::NOTHING;
            let mut title_band = egui::Rect::NOTHING;
            let output = ctx.run(egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 200.0))),
                ..Default::default()
            }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    title_band = ui.clip_rect();
                    crate::theme::page_header_banner_with_primary(
                        ui, PixelIcon::Coin, "God Editor", "Edit gold, skills, and farm saves",
                        (god_editor_picker_width(ui, Some(true)), |ui: &mut egui::Ui| {
                            picker_rect = god_editor_save_picker(ui, Some(true)).rect;
                        }),
                        |ui| { pixel_chip_button(ui, "Advanced", PixelBtnStyle::Parchment); },
                    );
                });
            });
            assert!(title_band.contains_rect(picker_rect), "save picker clipped at {width}: {picker_rect:?}");
            let dots: Vec<_> = output.shapes.iter().filter_map(|shape| match &shape.shape {
                egui::Shape::Circle(circle) if circle.radius == 5.0 && circle.fill == JUNIMO_LO => {
                    Some(circle.center)
                }
                _ => None,
            }).collect();
            assert_eq!(dots.len(), 1, "expected a single live indication at {width}");
            let dot = dots[0];
            assert!(dot.x < picker_rect.left() && picker_rect.left() - dot.x <= 20.0);
            assert!((dot.y - picker_rect.center().y).abs() < 1.0);
        }
    }
}
