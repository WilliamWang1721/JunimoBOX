//! Extracted view/controller submodule `settings_view` from `src/app.rs`.

use super::*;
use crate::companion::CompanionVersionStatus;

fn render_companion_version_row(
    ui: &mut egui::Ui,
    installed: Option<&semver::Version>,
    status: CompanionVersionStatus,
) {
    use CompanionVersionStatus::*;
    let (label, bg, fg) = match status {
        Current => ("已是最新版本", JUNIMO_SOFT, JUNIMO_LO),
        Older => ("低于内置版本", HONEY_SOFT, WOOD_DARK),
        Newer => ("高于内置版本", PARCHMENT_DIM, INK_PRIMARY),
        DifferentBuild => ("与内置构建不同", HONEY_SOFT, WOOD_DARK),
        VersionOnly => ("版本号一致，DLL 未比对", PARCHMENT_DIM, INK_PRIMARY),
        Unknown => ("无法确认版本", PARCHMENT_DIM, INK_PRIMARY),
        MissingDll => ("缺少 DLL", BERRY_SOFT, BERRY_WARN),
        IncompatibleDll => ("DLL 不兼容", BERRY_SOFT, BERRY_WARN),
    };
    let version = installed.map_or_else(|| "—".into(), |v| format!("v{v}"));
    ui.horizontal_wrapped(|ui| {
        pixel_badge(ui, label, bg, fg);
        let short = crate::theme::truncate_ellipsis(&version, 24);
        let installed_label = format!("{} {short}", i18n::localize_str("已安装版本"));
        // Keep each version with its label when narrow layouts wrap onto a second line.
        let response = ui.add(egui::Label::new(RichText::new(installed_label).size(12.5).color(INK_PRIMARY)).truncate());
        if short != version {
            response.on_hover_text(version);
        }
        let bundled_label = format!("{} v{COMPANION_VERSION}", i18n::localize_str("内置版本"));
        ui.add(egui::Label::new(RichText::new(bundled_label).size(12.5).color(INK_MUTED)).truncate());
    });
}

impl JunimoApp {
    pub(super) fn render_guide_view(&mut self, ui: &mut egui::Ui) {
        let app_icon_id = self.ensure_app_icon_texture(ui.ctx());

        egui::ScrollArea::vertical()
            .id_salt("settings_about_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let full_w = ui.available_width().max(520.0);
                let gap = 10.0;

                // ================================================================

                // 2. SCROLLABLE CATEGORIZED SETTINGS (Uniform 100% Width Cards)
                // ================================================================
                let categories: [(usize, &str, &str); 7] = [
                    (0, "常规与语言", "界面语言、输入法、翻译与导入"),
                    (1, "文件与路径", "默认保存目录、便携模式、游戏与云同步"),
                    (2, "外观与主题", "主题引擎切换与性能图表"),
                    (3, "伴侣与工具", "Companion 网关、VFS、上帝与调试"),
                    (4, "网络、百科与更新", "维基直连/代理、多源聚合、自定义维基与 Nexus"),
                    (5, "日志与诊断", "运行日志记录与一键回滚"),
                    (6, "关于与致谢", "版本信息、更新日志、GitHub 与开源协议"),
                ];

                // Choose columns by the content width, not the window width
                // (which still includes the sidebar). Measure wrapped title and
                // description together before allocating a uniform row height.
                let tile_gap = 8.0;
                let cols = (((full_w + tile_gap) / (270.0 + tile_gap)) as usize).clamp(1, 3);
                let tile_w = (full_w - tile_gap * (cols - 1) as f32) / cols as f32;
                let inner_w = (tile_w - 24.0).max(1.0); // metro_tile accent + right padding
                let active_label = i18n::localize_str("当前");
                let badge_w = ui.painter().layout_no_wrap(
                    active_label.into_owned(),
                    egui::FontId::proportional(12.5),
                    Color32::WHITE,
                ).size().x + 16.0;
                let badge_h = 23.0;
                let selected_category = self.settings_category;
                for row in categories.chunks(cols) {
                    let text = row.iter().map(|&(idx, title, desc)| {
                        let title_w = if selected_category == idx {
                            (inner_w - badge_w - 7.0).max(1.0)
                        } else {
                            inner_w
                        };
                        let title = ui.painter().layout(
                            i18n::localize_str(title).into_owned(),
                            egui::FontId::proportional(14.5),
                            INK_PRIMARY,
                            title_w,
                        );
                        let desc = ui.painter().layout(
                            i18n::localize_str(desc).into_owned(),
                            egui::FontId::proportional(11.5),
                            INK_MUTED,
                            inner_w,
                        );
                        let header_h = if selected_category == idx {
                            title.size().y.max(badge_h)
                        } else {
                            title.size().y
                        };
                        (title, desc, header_h)
                    }).collect::<Vec<_>>();
                    let tile_h = text.iter()
                        .map(|(_, desc, header_h)| header_h + desc.size().y + 24.0)
                        .fold(68.0_f32, f32::max);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = tile_gap;
                        for (&(idx, _, _), (title, desc, header_h)) in row.iter().zip(text) {
                            let active = selected_category == idx;
                            let bg = if active { JUNIMO_SOFT } else { CREAM_CARD };
                            let border = if active { JUNIMO_GREEN } else { WOOD_BORDER };
                            let tile_min = ui.cursor().min;
                            metro_tile(ui, tile_w, tile_h, bg, Some(border), |ui| {
                                let start = ui.cursor().min;
                                ui.painter().galley(start, title, INK_PRIMARY);
                                ui.painter().galley(start + Vec2::new(0.0, header_h + 4.0), desc, INK_MUTED);
                                if active {
                                    let rect = egui::Rect::from_min_size(
                                        start + Vec2::new(inner_w - badge_w, 0.0),
                                        Vec2::new(badge_w, badge_h),
                                    );
                                    let mut badge = ui.new_child(egui::UiBuilder::new().max_rect(rect));
                                    badge.shrink_clip_rect(rect);
                                    pixel_badge(&mut badge, "当前", JUNIMO_GREEN, Color32::WHITE);
                                }
                            });
                            let resp = ui
                                .interact(
                                    egui::Rect::from_min_size(tile_min, Vec2::new(tile_w, tile_h)),
                                    egui::Id::new(("settings_cat_tile", idx)),
                                    egui::Sense::click(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if resp.clicked() {
                                self.settings_category = idx;
                                ui.ctx().request_repaint();
                                if idx == 3 {
                                    self.debug_mode_available = debug_mode_available();
                                    self.companion_install_status = inspect_companion_status(self.paths.game_dir.as_deref());
                                }
                            }
                        }
                    });
                    ui.add_space(8.0);
                }

                ui.add_space(4.0);

                // Helper closure enforcing identical uniform width `full_w` for every settings card
                let card_inner_w = (full_w - 28.0).max(460.0);
                let uniform_card = |ui: &mut egui::Ui, add_contents: &mut dyn FnMut(&mut egui::Ui)| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(full_w, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            ui.set_min_width(full_w);
                            stardew_panel(ui, |ui| {
                                ui.set_min_width(card_inner_w);
                                add_contents(ui);
                            });
                        },
                    );
                };

                // Clear category banner for the active settings group
                let (cat_title, cat_desc) = categories
                    .get(self.settings_category)
                    .map(|&(_, t, d)| (t, d))
                    .unwrap_or(("常规与语言", "界面语言、输入法、翻译与导入"));
                let cat_icon = match self.settings_category {
                    0 => PixelIcon::Book,
                    1 => PixelIcon::SaveBox,
                    2 => PixelIcon::Sparkle,
                    3 => PixelIcon::Junimo,
                    4 => PixelIcon::Chest,
                    _ => PixelIcon::Scroll,
                };
                stardew_card(ui, HONEY_SOFT, WOOD_BORDER, |ui| {
                    ui.set_min_width((full_w - 28.0).max(460.0));
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, cat_icon, 2.2);
                        ui.add_space(4.0);
                        ui.vertical(|ui| {
                            pixel_bold_label(ui, cat_title, 16.0, INK_PRIMARY);
                            ui.label(RichText::new(crate::i18n::localize_str(cat_desc).as_ref()).size(12.0).color(INK_MUTED));
                        });
                    });
                });
                ui.add_space(gap);

                match self.settings_category {
                    // Category 0: General & Language
                    0 => {
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "界面语言 (Language)", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let cur_lang = i18n::active_lang();
                                    if pixel_chip_button(ui, "切换语言", PixelBtnStyle::Gold).clicked() {
                                        self.show_lang_modal = true;
                                    }
                                    ui.add_space(4.0);
                                    ui.label(RichText::new(cur_lang.label()).size(13.0).color(INK_PRIMARY));
                                    let (flag_rect, _) = ui.allocate_exact_size(Vec2::new(24.0, 16.0), egui::Sense::hover());
                                    paint_pixel_flag(ui.painter(), flag_rect, cur_lang);
                                });
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "界面音效（星露谷像素风提示音）", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.enable_ui_sfx).clicked() {
                                        self.config.enable_ui_sfx = !self.config.enable_ui_sfx;
                                        set_sfx_enabled(self.config.enable_ui_sfx);
                                        self.config.save();
                                        if self.config.enable_ui_sfx {
                                            play_sfx(Sfx::JunimoChirp);
                                        }
                                    }
                                    if pixel_chip_button(ui, "试听祝尼魔音效", PixelBtnStyle::Gold).clicked() {
                                        play_sfx(Sfx::JunimoChirp);
                                    }
                                });
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "鼠标悬浮按钮显示快捷键", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.show_hover_shortcuts).clicked() {
                                        self.config.show_hover_shortcuts = !self.config.show_hover_shortcuts;
                                        self.config.save();
                                    }
                                    ui.label(
                                        RichText::new(crate::i18n::localize_str(if self.config.show_hover_shortcuts {
                                            "已开启（显示在标签右侧）"
                                        } else {
                                            "已关闭"
                                        }).as_ref())
                                        .size(12.5)
                                        .color(INK_MUTED),
                                    );
                                });
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "启动游戏自动切换英文输入法", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.auto_switch_english_ime).clicked() {
                                        self.config.auto_switch_english_ime = !self.config.auto_switch_english_ime;
                                        self.config.save();
                                    }
                                    ui.label(
                                        RichText::new(crate::i18n::localize_str(if self.config.auto_switch_english_ime {
                                            "已开启（防拼音误触）"
                                        } else {
                                            "已关闭"
                                        }).as_ref())
                                        .size(12.5)
                                        .color(INK_MUTED),
                                    );
                                });
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "在线翻译 Mod 名称", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.auto_translate_zh).clicked() {
                                        self.config.auto_translate_zh = !self.config.auto_translate_zh;
                                        self.translator.cancel_mod_translation();
                                        self.config.save();
                                    }
                                    ui.label(RichText::new("Google / Microsoft").size(12.5).color(INK_MUTED));
                                });
                            });
                        });
                        ui.add_space(gap);
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "在线翻译 Mod 设置项", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.auto_translate_mod_labels).clicked() {
                                        self.config.auto_translate_mod_labels = !self.config.auto_translate_mod_labels;
                                        self.translator.cancel_mod_translation();
                                        self.config.save();
                                    }
                                    ui.label(RichText::new("Google / Microsoft").size(12.5).color(INK_MUTED));
                                });
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "导入 Mod 默认方式与版本保留", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pixel_chip_button(
                                        ui,
                                        "直接打开文件树",
                                        if self.config.import_prefer_file_tree { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                    {
                                        self.config.import_prefer_file_tree = true;
                                        self.config.save();
                                    }
                                    if pixel_chip_button(
                                        ui,
                                        "打开拖拽弹窗（推荐）",
                                        if !self.config.import_prefer_file_tree { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                    {
                                        self.config.import_prefer_file_tree = false;
                                        self.config.save();
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            if pixel_checkbox(ui, &mut self.config.keep_old_mod_version, "安装/更新 Mod 时自动归档保留旧版本（支持版本管理器随时切换）")
                                .changed()
                            {
                                self.config.save();
                            }
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "新手引导与功能导览", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pixel_chip_button(ui, "重新打开开机引导", PixelBtnStyle::Gold).clicked() {
                                        self.open_onboarding();
                                    }
                                    if pixel_chip_button(ui, "开始功能导览", PixelBtnStyle::Green).clicked() {
                                        self.start_feature_tour();
                                    }
                                });
                            });
                        });
                    }

                    // Category 1: Files, Default Save Dir & Paths
                    1 => {
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "默认保存目录（截图 / 延时摄影 / 导出文件）", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pixel_chip_button(ui, "更改目录", PixelBtnStyle::Green).clicked() {
                                        if let Some(dir) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择 JunimoBox 默认保存目录").as_ref())
                                            .pick_folder()
                                        {
                                            self.config.default_save_dir = Some(dir);
                                            self.config.save();
                                            self.set_status("已更新默认保存目录", false);
                                        }
                                    }
                                    if let Some(ref d) = self.config.default_save_dir {
                                        if pixel_chip_button(ui, "打开目录", PixelBtnStyle::Parchment).clicked() {
                                            Self::open_in_finder(d);
                                        }
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            let dir_txt = self
                                .config
                                .default_save_dir
                                .as_ref()
                                .map(|d| d.display().to_string())
                                .unwrap_or_else(|| "尚未设置（首次保存截图或导出文件时将引导您选择）".into());
                            ui.label(RichText::new(format!("当前路径：{dir_txt}")).size(12.5).color(INK_MUTED));
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            let portable = AppConfig::is_portable_selected();
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "便携模式", 15.5, INK_PRIMARY);
                                pixel_badge(ui, if portable { "已开启" } else { "本机模式" }, HONEY_SOFT, WOOD_DARK);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if portable {
                                        if pixel_chip_button(ui, "关闭便携", PixelBtnStyle::Red).clicked() {
                                            match AppConfig::disable_portable_mode() {
                                                Ok(_) => self.show_important_notice("已关闭便携模式", "重启 JunimoBox 后改用本机目录；现有便携数据保持原样，不会自动迁移。", false),
                                                Err(e) => self.show_important_notice("关闭便携模式失败", e, true),
                                            }
                                        }
                                    } else if pixel_chip_button(ui, "开启便携", PixelBtnStyle::Green).clicked() {
                                        match AppConfig::enable_portable_mode() {
                                            Ok(dir) => {
                                                self.show_important_notice(
                                                    "已开启便携模式",
                                                    format!("重启后将使用此目录，现有本机数据保持原样：
{}", dir.display()),
                                                    false,
                                                );
                                            }
                                            Err(e) => self.show_important_notice("开启便携模式失败", e, true),
                                        }
                                    }
                                });
                            });
                            #[cfg(target_os = "macos")]
                            ui.small(crate::i18n::localize_str(
                                "便携模式将数据存入应用包的 Contents/MacOS/JunimoBoxData。请先把应用复制到可写位置；修改应用包可能影响 macOS 的签名验证。",
                            ));
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            pixel_bold_label(ui, "游戏与存档管理", 15.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            let mut switch = None;
                            for g in &self.config.games {
                                let cur = self.config.active_game_id.as_deref() == Some(&g.id);
                                ui.horizontal(|ui| {
                                    pixel_badge(ui, g.kind.label(), if cur { JUNIMO_SOFT } else { WARM_SURFACE }, INK_PRIMARY);
                                    ui.label(&g.name);
                                    if !cur && pixel_chip_button(ui, "切换", PixelBtnStyle::Parchment).clicked() {
                                        switch = Some((g.id.clone(), g.game_dir.clone()));
                                    }
                                });
                            }
                            if let Some((id, d)) = switch {
                                self.config.active_game_id = Some(id);
                                self.config.game_dir = Some(d.clone());
                                self.config.save();
                                self.paths = GamePaths::from_game_dir(d);
                                if self.config.enable_companion_mod {
                                    self.apply_companion_install_toggle();
                                } else {
                                    self.refresh_companion_status_and_cache();
                                }
                                self.reload_mods();
                            }
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                if pixel_button(ui, "+ Steam 游戏", PixelBtnStyle::Parchment).clicked() {
                                    self.add_game_folder_dialog(GameKind::Steam);
                                }
                                if pixel_button(ui, "+ 非 Steam 游戏", PixelBtnStyle::Parchment).clicked() {
                                    self.add_game_folder_dialog(GameKind::Standalone);
                                }
                                if pixel_button(ui, "+ 额外存档位置", PixelBtnStyle::Gold).clicked() {
                                    self.add_extra_save_dir_dialog();
                                }
                            });
                            ui.add_space(6.0);
                            self.render_game_care(ui);
                        });
                        ui.add_space(gap);

                        ui.allocate_ui_with_layout(Vec2::new(full_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_min_width(full_w);
                            self.render_cloud_sync_panel(ui);
                        });
                    }

                    // Category 2: Appearance & Themes
                    2 => {
                        uniform_card(ui, &mut |ui| {
                            use crate::config::ClassicModActionDisplay;
                            pixel_bold_label(
                                ui,
                                i18n::tr(
                                    "经典主题 Mod 卡片按钮显示方式",
                                    "經典主題 Mod 卡片按鈕顯示方式",
                                    "Classic theme: Mod card buttons",
                                ),
                                15.5,
                                INK_PRIMARY,
                            );
                            ui.add_space(4.0);
                            let previous = self.config.classic_mod_action_display;
                            ui.horizontal_wrapped(|ui| {
                                for mode in ClassicModActionDisplay::OPTIONS {
                                    ui.radio_value(
                                        &mut self.config.classic_mod_action_display,
                                        mode,
                                        i18n::localize_str(mode.label()).as_ref(),
                                    );
                                }
                            });
                            if self.config.classic_mod_action_display != previous {
                                self.config.save();
                            }
                        });
                        ui.add_space(gap);
                        ui.allocate_ui_with_layout(Vec2::new(full_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_min_width(full_w);
                            self.render_home_layout_settings_panel(ui);
                        });
                        ui.add_space(gap);
                        ui.allocate_ui_with_layout(Vec2::new(full_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_min_width(full_w);
                            self.render_theme_settings_panel(ui);
                        });
                        ui.add_space(gap);
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "Mod 性能分析图表（Profiler）", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.show_mod_profiler).clicked() {
                                        self.config.show_mod_profiler = !self.config.show_mod_profiler;
                                        self.config.save();
                                    }
                                    ui.label(
                                        RichText::new(if self.config.show_mod_profiler { "已开启" } else { "已隐藏" })
                                            .size(12.5)
                                            .color(INK_MUTED),
                                    );
                                });
                            });
                        });
                    }

                    // Category 3: Companion & Tools
                    3 => {
                        ui.allocate_ui_with_layout(Vec2::new(full_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_min_width(full_w);
                            self.render_companion_settings_panel(ui);
                        });
                        ui.add_space(gap);
                        ui.allocate_ui_with_layout(Vec2::new(full_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_min_width(full_w);
                            self.render_vfs_and_shortlink_panel(ui);
                        });
                        ui.add_space(gap);
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "上帝模式（作弊模式 · 实时属性与物品发放）", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.god_mode_enabled).clicked() {
                                        if self.config.god_mode_enabled {
                                            self.config.god_mode_enabled = false;
                                            self.enforce_editor_access();
                                            self.config.save();
                                            self.set_status("已关闭上帝模式", false);
                                        } else {
                                            self.show_god_mode_confirm_modal = true;
                                        }
                                    }
                                });
                            });
                        });
                        ui.add_space(gap);
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "内置调试模式（Debug Mode）", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let on = self.config.enable_debug_mode && self.debug_mode_available;
                                    if toggle_switch(ui, on).clicked() {
                                        self.debug_mode_available = debug_mode_available();
                                        if !on && !self.debug_mode_available {
                                            self.set_status(debug_mode_unavailable_message(), true);
                                        } else {
                                            self.config.enable_debug_mode = !on;
                                            self.config.save();
                                        }
                                    }
                                });
                            });
                            if !self.debug_mode_available {
                                ui.label(RichText::new(debug_mode_unavailable_message()).size(12.5).color(INK_MUTED));
                            }
                        });
                    }

                    // Category 4: Network, Wiki Sources, Nexus & Updates
                    4 => {
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "星露谷百科 · 网络连接与防 403 策略", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let cf_cnt = active_cf_sessions();
                                    if cf_cnt > 0 {
                                        pixel_badge(ui, &format!("已缓存 {cf_cnt} 个 CF 会话"), JUNIMO_SOFT, JUNIMO_LO);
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(i18n::localize_str("选择访问 Stardew Valley Wiki 时是否经过代理：强制直连可绕过脏代理节点导致的 Cloudflare 403 撞盾。").as_ref())
                                    .size(12.0)
                                    .color(INK_MUTED),
                            );
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(i18n::localize_str("连接模式：").as_ref()).size(12.5).color(INK_PRIMARY));
                                for (mode, lbl) in [
                                    (WikiNetworkMode::Auto, "智能模式（优先直连，失败切代理）"),
                                    (WikiNetworkMode::Direct, "强制直连（不经过代理）"),
                                    (WikiNetworkMode::Proxy, "经过代理"),
                                ] {
                                    let active = self.config.wiki_network_mode == mode;
                                    if pixel_chip_button(
                                        ui,
                                        lbl,
                                        if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                    {
                                        self.config.wiki_network_mode = mode;
                                        self.config.save();
                                        self.wiki.sync_config(&self.config);
                                    }
                                }
                            });
                            if self.config.wiki_network_mode != WikiNetworkMode::Direct {
                                ui.add_space(6.0);
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(i18n::localize_str("自定义代理（可选）：").as_ref()).size(12.5).color(INK_PRIMARY));
                                    let resp = ui.add(
                                        egui::TextEdit::singleline(&mut self.config.wiki_proxy_url)
                                            .desired_width(280.0)
                                            .hint_text(crate::i18n::localize_str("留空则自动使用系统代理，如 http://127.0.0.1:7890").as_ref()),
                                    );
                                    if resp.lost_focus() || resp.changed() {
                                        self.config.save();
                                        self.wiki.sync_config(&self.config);
                                    }
                                });
                            }
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "原生 WebView 闭环验证兜底（触发 CF 403 时拉起系统 WebView）", 13.0, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.wiki_webview_fallback).clicked() {
                                        self.config.wiki_webview_fallback = !self.config.wiki_webview_fallback;
                                        self.config.save();
                                        self.wiki.sync_config(&self.config);
                                    }
                                });
                            });
                            ui.add_space(8.0);
                            let stats = wiki_cache_stats();
                            let mb = stats.total_bytes as f64 / 1_048_576.0;
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "本地离线缓存：{} 个词条 · {} 次搜索 · {} 张图片（{:.2} MB）",
                                        stats.pages, stats.searches, stats.images, mb
                                    ))
                                    .size(12.0)
                                    .color(INK_MUTED),
                                );
                                if pixel_chip_button(ui, "清空百科缓存", PixelBtnStyle::Red).clicked() {
                                    clear_wiki_cache();
                                    self.wiki.clear_memory_cache();
                                    self.set_status("已清空本地百科离线缓存", false);
                                }
                                if pixel_chip_button(ui, "清除 CF 会话", PixelBtnStyle::Parchment).clicked() {
                                    clear_cf_sessions();
                                    self.set_status("已清除所有域名的 Cloudflare 验证会话", false);
                                }
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            pixel_bold_label(ui, "阅读排版：", 15.5, INK_PRIMARY);
                            let mut changed = false;
                            ui.horizontal_wrapped(|ui| {
                                for (preset, label) in [("default", "像素默认"), ("sans", "清晰阅读"), ("mono", "等宽字体")] {
                                    let style = if self.config.wiki_font_preset == preset { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment };
                                    if pixel_chip_button(ui, label, style).clicked() {
                                        self.config.wiki_font_preset = preset.to_owned();
                                        changed = true;
                                    }
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label(i18n::localize_str("字号").as_ref());
                                changed |= ui.add(egui::Slider::new(&mut self.config.wiki_font_size, 11.0..=22.0).step_by(1.0)).changed();
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label(i18n::localize_str("字距").as_ref());
                                changed |= ui.add(egui::Slider::new(&mut self.config.wiki_letter_spacing, 0.0..=3.0).step_by(0.5)).changed();
                            });
                            if changed { self.config.save(); }
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            pixel_bold_label(ui, "百科来源", 15.5, INK_PRIMARY);
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(i18n::localize_str("展示模式：").as_ref()).size(12.5).color(INK_PRIMARY));
                                for (mode, lbl) in [
                                    (WikiDisplayMode::Aggregate, "全部来源"),
                                    (WikiDisplayMode::Selected, "指定来源"),
                                ] {
                                    let active = self.config.wiki_display_mode == mode;
                                    if pixel_chip_button(
                                        ui,
                                        lbl,
                                        if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                    {
                                        self.config.wiki_display_mode = mode;
                                        self.config.save();
                                        self.wiki.sync_config(&self.config);
                                    }
                                }
                            });
                            let active_sources = self.wiki.active_sources().to_vec();
                            if active_sources.len() > 1 && self.config.wiki_display_mode == WikiDisplayMode::Selected {
                                let current = self.config.wiki_selected_source_id.as_deref()
                                    .and_then(|id| active_sources.iter().find(|source| source.id == id))
                                    .or_else(|| active_sources.iter().find(|source| source.id == self.wiki.active_source_id))
                                    .unwrap_or(&active_sources[0]);
                                let mut selected = None;
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(i18n::localize_str("阅读来源").as_ref());
                                    egui::ComboBox::from_id_salt("wiki_reading_source")
                                        .selected_text(&current.name)
                                        .show_ui(ui, |ui| {
                                            for source in &active_sources {
                                                if ui.selectable_label(current.id == source.id, &source.name).clicked() {
                                                    selected = Some(source);
                                                }
                                            }
                                        });
                                });
                                if let Some(source) = selected.filter(|source| current.id != source.id) {
                                    self.config.wiki_selected_source_id = Some(source.id.clone());
                                    self.config.wiki_lang = source.lang.code().to_owned();
                                    self.config.save();
                                    self.wiki.sync_config(&self.config);
                                    self.wiki.open_page_in_source(
                                        &source.id, source.home_title().to_owned(), false, true, None,
                                    );
                                }
                            }
                            ui.add_space(8.0);
                            ui.label(RichText::new(i18n::localize_str("内置维基源（点击勾选/取消）：").as_ref()).size(12.5).color(INK_PRIMARY));
                            ui.add_space(4.0);
                            let builtins = crate::wiki::builtin_wiki_sources();
                            ui.horizontal_wrapped(|ui| {
                                for src in &builtins {
                                    let enabled = self.config.wiki_enabled_sources.iter().any(|id| id == &src.id);
                                    let lbl = format!("{} {} ({})", if enabled { "✓" } else { "+" }, src.short_tag, src.lang.code().to_uppercase());
                                    if pixel_chip_button(
                                        ui,
                                        &lbl,
                                        if enabled { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                    {
                                        if enabled {
                                            if self.config.wiki_enabled_sources.len() > 1 || self.config.wiki_custom_sources.iter().any(|c| c.enabled) {
                                                self.config.wiki_enabled_sources.retain(|id| id != &src.id);
                                            }
                                        } else {
                                            self.config.wiki_enabled_sources.push(src.id.clone());
                                        }
                                        self.config.save();
                                        self.wiki.sync_config(&self.config);
                                    }
                                }
                            });

                            ui.add_space(10.0);
                            pixel_bold_label(ui, "自定义维基接入（标准 MediaWiki api.php）", 13.5, INK_PRIMARY);
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(i18n::localize_str("填入任意支持 MediaWiki API 的维基站点（如 https://example.com/api.php 或站点根域名），支持一键测试自动识别。").as_ref())
                                    .size(11.5)
                                    .color(INK_MUTED),
                            );
                            if !self.config.wiki_custom_sources.is_empty() {
                                ui.add_space(6.0);
                                let mut remove_idx: Option<usize> = None;
                                let mut changed_custom = false;
                                for (idx, cw) in self.config.wiki_custom_sources.iter_mut().enumerate() {
                                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                        ui.horizontal(|ui| {
                                            if toggle_switch(ui, cw.enabled).clicked() {
                                                cw.enabled = !cw.enabled;
                                                changed_custom = true;
                                            }
                                            ui.vertical(|ui| {
                                                pixel_bold_label(ui, &cw.name, 13.0, INK_PRIMARY);
                                                ui.label(RichText::new(&cw.api_url).size(11.0).color(INK_MUTED));
                                            });
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if pixel_chip_button(ui, "删除", PixelBtnStyle::Red).clicked() {
                                                    remove_idx = Some(idx);
                                                }
                                            });
                                        });
                                    });
                                    ui.add_space(4.0);
                                }
                                if let Some(idx) = remove_idx {
                                    self.config.wiki_custom_sources.remove(idx);
                                    changed_custom = true;
                                }
                                if changed_custom {
                                    self.config.save();
                                    self.wiki.sync_config(&self.config);
                                }
                            }
                            ui.add_space(6.0);
                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(crate::i18n::localize_str("名称：").as_ref()).size(12.0).color(INK_PRIMARY));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.custom_wiki_name)
                                            .desired_width(130.0)
                                            .hint_text(crate::i18n::localize_str("如：星露谷灰机维基").as_ref()),
                                    );
                                    ui.label(RichText::new(crate::i18n::localize_str("API 地址：").as_ref()).size(12.0).color(INK_PRIMARY));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.custom_wiki_api)
                                            .desired_width(240.0)
                                            .hint_text("https://.../api.php"),
                                    );
                                });
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(RichText::new(crate::i18n::localize_str("词条前缀（可选）：").as_ref()).size(12.0).color(INK_PRIMARY));
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.custom_wiki_base)
                                            .desired_width(220.0)
                                            .hint_text(crate::i18n::localize_str("留空自动推断，如 https://.../wiki").as_ref()),
                                    );
                                    ui.label(RichText::new(crate::i18n::localize_str("语言：").as_ref()).size(12.0).color(INK_PRIMARY));
                                    for code in ["zh", "en"] {
                                        let active = self.custom_wiki_lang == code;
                                        if pixel_chip_button(
                                            ui,
                                            if code == "zh" { "中文" } else { "EN" },
                                            if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                        )
                                        .clicked()
                                        {
                                            self.custom_wiki_lang = code.to_string();
                                        }
                                    }
                                    let probing = self.custom_wiki_probe_rx.is_some();
                                    if pixel_chip_button(
                                        ui,
                                        if probing { "测试中…" } else { "测试连接" },
                                        PixelBtnStyle::Gold,
                                    )
                                    .clicked()
                                        && !probing
                                    {
                                        let raw_api = self.custom_wiki_api.clone();
                                        let fetch_cfg = WikiFetchConfig::from_app_config(&self.config);
                                        let (tx, rx) = std::sync::mpsc::channel();
                                        self.custom_wiki_probe_rx = Some(rx);
                                        self.custom_wiki_probe_msg = Some("正在探测 MediaWiki siteinfo…".to_string());
                                        std::thread::spawn(move || {
                                            let _ = tx.send(probe_custom_wiki_source(&raw_api, &fetch_cfg));
                                        });
                                    }
                                    if pixel_chip_button(ui, "添加维基源", PixelBtnStyle::Green).clicked() {
                                        let (api_url, base_url) = normalize_custom_wiki_urls(
                                            &self.custom_wiki_api,
                                            &self.custom_wiki_base,
                                        );
                                        let name = self.custom_wiki_name.trim().to_string();
                                        if api_url.is_empty() || name.is_empty() {
                                            self.custom_wiki_probe_msg = Some("请先填写维基名称与 MediaWiki api.php 地址".to_string());
                                        } else {
                                            let id = format!(
                                                "custom_{}",
                                                std::time::SystemTime::now()
                                                    .duration_since(std::time::UNIX_EPOCH)
                                                    .map(|d| d.as_secs())
                                                    .unwrap_or(1)
                                            );
                                            self.config.wiki_custom_sources.push(CustomWikiSource {
                                                id,
                                                name: name.clone(),
                                                api_url,
                                                article_base_url: base_url,
                                                lang: self.custom_wiki_lang.clone(),
                                                enabled: true,
                                            });
                                            self.config.save();
                                            self.wiki.sync_config(&self.config);
                                            self.custom_wiki_name.clear();
                                            self.custom_wiki_api.clear();
                                            self.custom_wiki_base.clear();
                                            self.custom_wiki_probe_msg = Some(format!("已添加自定义维基源「{name}」"));
                                        }
                                    }
                                });
                                if let Some(msg) = &self.custom_wiki_probe_msg {
                                    ui.add_space(4.0);
                                    ui.label(RichText::new(msg).size(11.5).color(WOOD_DARK));
                                }
                            });
                        });
                        ui.add_space(gap);
                        uniform_card(ui, &mut |ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, "SMAPI 兼容性数据库", 15.5, INK_PRIMARY);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let syncing = self.compat_sync_rx.is_some();
                                    if pixel_chip_button(
                                        ui,
                                        if syncing { "同步中…" } else { "手动重置同步" },
                                        PixelBtnStyle::Gold,
                                    )
                                    .clicked()
                                        && !syncing
                                    {
                                        self.config.last_compat_sync_epoch = 0;
                                        self.config.save();
                                        self.start_compat_db_sync();
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(i18n::localize_str("自动同步官方 SMAPI 兼容性状态，同时在「后台查更新」时隐式触发更新。").as_ref())
                                    .size(12.0)
                                    .color(INK_MUTED),
                            );
                            ui.add_space(6.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(i18n::localize_str("同步频率：").as_ref()).size(12.5).color(INK_PRIMARY));
                                for (hrs, lbl) in [(1u32, "每小时"), (12, "每 12 小时"), (24, "每 24 小时"), (168, "每 7 天"), (0, "仅手动")] {
                                    if pixel_chip_button(
                                        ui,
                                        lbl,
                                        if self.config.compat_sync_interval_hours == hrs { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                    )
                                    .clicked()
                                    {
                                        self.config.compat_sync_interval_hours = hrs;
                                        self.config.save();
                                    }
                                }
                            });
                        });
                        ui.add_space(gap);
                        uniform_card(ui, &mut |ui| {
                            pixel_bold_label(ui, "Nexus 与 NXM 协议", 15.5, INK_PRIMARY);
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(Vec2::new(300.0, 28.0), egui::TextEdit::singleline(&mut self.config.nexus_api_key).password(true).hint_text("Nexus API Key"));
                                if pixel_chip_button(ui, "验证保存", PixelBtnStyle::Green).clicked() {
                                    self.config.save();
                                    match validate_api_key(&self.config.nexus_api_key) {
                                        Ok(u) => {
                                            self.config.nexus_is_premium = Some(u.is_premium);
                                            self.config.nexus_username = u.name.clone();
                                            self.config.save();
                                            let tier = if u.is_premium { "Premium 会员" } else { "免费账号" };
                                            self.set_status(format!("已登录 Nexus: {} ({tier})", u.name), false);
                                            self.nexus_user = Some(u);
                                        }
                                        Err(e) => self.set_status(e, true),
                                    }
                                }
                                let (nxm_lbl, nxm_style) = if self.nxm_registered {
                                    ("NXM 已注册", PixelBtnStyle::Green)
                                } else {
                                    ("注册 NXM ?", PixelBtnStyle::Wood)
                                };
                                if pixel_chip_button(ui, nxm_lbl, nxm_style).clicked() {
                                    match register_nxm_protocol() {
                                        Ok(m) => {
                                            self.nxm_registered = true;
                                            self.set_status(m, false);
                                        }
                                        Err(e) => self.set_status(e, true),
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    Vec2::new(300.0, 28.0),
                                    egui::TextEdit::singleline(&mut self.config.nexus_session_cookie)
                                        .password(true)
                                        .hint_text(i18n::localize_str("可选：Nexus 浏览器 Cookie（免费账号免手动点击直链）").as_ref()),
                                );
                                if pixel_chip_button(ui, "保存 Cookie", PixelBtnStyle::Parchment).clicked() {
                                    self.config.save();
                                    self.set_status("已保存 Nexus 免点击会话 Cookie", false);
                                }
                            });
                            ui.add_space(8.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(crate::i18n::localize_str("批量下载队列打开方式").as_ref()).size(12.5).color(INK_MUTED));
                                if pixel_chip_button(
                                    ui,
                                    "逐个打开（推荐，完成一个再开下一个）",
                                    if !self.config.nexus_open_all_at_once { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                ).clicked() {
                                    self.config.nexus_open_all_at_once = false;
                                    self.config.save();
                                }
                                if pixel_chip_button(
                                    ui,
                                    "一次性全部打开",
                                    if self.config.nexus_open_all_at_once { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                ).clicked() {
                                    self.config.nexus_open_all_at_once = true;
                                    self.config.save();
                                }
                            });
                        });
                        ui.add_space(gap);

                        uniform_card(ui, &mut |ui| {
                            ui.horizontal_wrapped(|ui| {
                                pixel_bold_label(ui, "GitHub Release 自动更新与渠道", 15.5, INK_PRIMARY);
                                pixel_badge(ui, concat!("当前 v", env!("CARGO_PKG_VERSION")), HONEY_SOFT, WOOD_DARK);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pixel_chip_button(ui, "查看更新日志", PixelBtnStyle::Gold).clicked() {
                                        self.show_changelog_modal = true;
                                    }
                                    if pixel_chip_button(ui, "立即检查更新", PixelBtnStyle::Green).clicked()
                                        && !self.self_update_downloading
                                    {
                                        self.begin_selected_channel_check();
                                    }
                                });
                            });
                            ui.add_space(6.0);
                            self.render_update_channel_picker(ui, update_channel_view::UpdateChannelSurface::Settings);
                            ui.add_space(6.0);
                            self.render_automatic_update_controls(ui);
                            if !self.self_update_status.is_empty() {
                                ui.add_space(4.0);
                                ui.label(RichText::new(&self.self_update_status).size(12.5).color(INK_PRIMARY));
                            }
                            if let Some((dl, tot)) = self.self_update_progress {
                                ui.add_space(4.0);
                                let ratio = if tot > 0 { (dl as f32 / tot as f32).clamp(0.0, 1.0) } else { 0.0 };
                                pixel_progress_bar(
                                    ui,
                                    ratio,
                                    &format!("下载更新包：{:.1} MB / {:.1} MB ({:.0}%)", dl as f64 / 1_048_576.0, tot as f64 / 1_048_576.0, ratio * 100.0),
                                    JUNIMO_GREEN,
                                );
                            }
                            if let Some(rel) = self.self_update_available.clone()
                                .filter(|rel| rel.is_eligible_for(self.config.update_channel))
                            {
                                ui.add_space(6.0);
                                ui.horizontal_wrapped(|ui| {
                                    let ready = self.ready_update_for_install.as_ref().is_some_and(|(_, staged)| staged == &rel);
                                    if ready {
                                        if pixel_button(ui, "安装已下载的更新", PixelBtnStyle::Green).clicked() {
                                            self.request_guarded_exit(ui.ctx(), ExitIntent::InstallUpdate);
                                        }
                                    } else if pixel_button(
                                        ui,
                                        &format!("一键下载并更新至 v{}", rel.version),
                                        PixelBtnStyle::Green,
                                    )
                                    .clicked()
                                        && !self.self_update_downloading
                                    {
                                        self.self_update_downloading = true;
                                        self.self_update_progress = Some((0, rel.asset_size));
                                        self.self_update_status = format!("正在从 GitHub Release 下载 {}…", rel.asset_name);
                                        self.self_update_rx = Some(spawn_download_release_asset(rel, self.config.update_channel));
                                    }
                                });
                            }
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(i18n::localize_str("本地手动覆盖更新（自动保留配置、Mod 与便携模式数据）：").as_ref())
                                    .size(12.0)
                                    .color(INK_MUTED),
                            );
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                #[cfg(target_os = "windows")]
                                {
                                    if pixel_button(ui, "导入 .exe 覆盖更新", PixelBtnStyle::Green).clicked() {
                                        if let Some(exe) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择新版 JunimoBox.exe").as_ref())
                                            .add_filter(crate::i18n::localize_str("Windows 可执行文件").as_ref(), &["exe"])
                                            .pick_file()
                                        {
                                            self.request_guarded_exit(ui.ctx(), ExitIntent::InstallLocalUpdate(exe));
                                        }
                                    }
                                    if pixel_button(ui, "导入 .zip 便携包覆盖更新", PixelBtnStyle::Gold).clicked() {
                                        if let Some(zip_pkg) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择新版 JunimoBox Windows 便携压缩包 (.zip)").as_ref())
                                            .add_filter(crate::i18n::localize_str("ZIP 压缩包").as_ref(), &["zip"])
                                            .pick_file()
                                        {
                                            self.request_guarded_exit(ui.ctx(), ExitIntent::InstallLocalUpdate(zip_pkg));
                                        }
                                    }
                                }
                                #[cfg(target_os = "macos")]
                                {
                                    if pixel_button(ui, "导入 .dmg 覆盖更新", PixelBtnStyle::Green).clicked() {
                                        if let Some(dmg) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择新版 JunimoBOX (.dmg)").as_ref())
                                            .add_filter(crate::i18n::localize_str("macOS 磁盘镜像").as_ref(), &["dmg"])
                                            .pick_file()
                                        {
                                            self.request_guarded_exit(ui.ctx(), ExitIntent::InstallLocalUpdate(dmg));
                                        }
                                    }
                                    if pixel_button(ui, "导入 .app 应用包覆盖更新", PixelBtnStyle::Gold).clicked() {
                                        if let Some(app_pkg) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择新版 JunimoBOX.app").as_ref())
                                            .pick_folder()
                                        {
                                            self.request_guarded_exit(ui.ctx(), ExitIntent::InstallLocalUpdate(app_pkg));
                                        }
                                    }
                                }
                                #[cfg(target_os = "linux")]
                                {
                                    if pixel_button(ui, "导入 .AppImage 覆盖更新", PixelBtnStyle::Green).clicked() {
                                        if let Some(img) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择新版 JunimoBOX (.AppImage)").as_ref())
                                            .add_filter("Linux AppImage", &["AppImage", "appimage"])
                                            .pick_file()
                                        {
                                            self.request_guarded_exit(ui.ctx(), ExitIntent::InstallLocalUpdate(img));
                                        }
                                    }
                                    if pixel_button(ui, "导入 .tar.gz 压缩包覆盖更新", PixelBtnStyle::Gold).clicked() {
                                        if let Some(tgz) = rfd::FileDialog::new()
                                            .set_title(crate::i18n::localize_str("选择新版 JunimoBOX (.tar.gz)").as_ref())
                                            .add_filter(crate::i18n::localize_str("Linux 压缩包").as_ref(), &["gz", "tgz"])
                                            .pick_file()
                                        {
                                            self.request_guarded_exit(ui.ctx(), ExitIntent::InstallLocalUpdate(tgz));
                                        }
                                    }
                                }
                            });
                        });
                    }

                    // Category 5: Logs & Rollback
                    5 => {
                        ui.allocate_ui_with_layout(Vec2::new(full_w, 0.0), Layout::top_down(Align::LEFT), |ui| {
                            ui.set_min_width(full_w);
                            self.render_app_log_and_rollback_panel(ui);
                        });
                    }
                    // Category 6: About & Credits (moved out of top landing screen)
                    _ => {
                // ================================================================
                // 1. ABOUT HERO PAGE (Landing view when clicking「系统设置」tab)
                // ================================================================
                ui.allocate_ui_with_layout(
                    Vec2::new(full_w, 0.0),
                    Layout::top_down(Align::LEFT),
                    |ui| {
                        ui.set_min_width(full_w);
                        stardew_panel(ui, |ui| {
                            ui.set_min_width((full_w - 28.0).max(460.0));
                            ui.vertical_centered(|ui| {
                                ui.add_space(10.0);
                                if let Some(tid) = app_icon_id {
                                    ui.image((tid, Vec2::splat(88.0)));
                                } else {
                                    draw_pixel_icon(ui, PixelIcon::Junimo, 6.0);
                                }
                                ui.add_space(10.0);
                                pixel_bold_label(ui, crate::i18n::tr("祝尼魔盒子", "祝尼魔盒子", "JunimoBOX"), 22.0, INK_PRIMARY);
                                ui.add_space(6.0);
                                let ver_badge = format!("{} v{}", crate::i18n::tr("版本", "版本", "Version"), env!("CARGO_PKG_VERSION"));
                                let b2 = crate::i18n::tr("Rust 原生", "Rust 原生", "Rust Native");
                                let b3 = "GPLv3";
                                let spacing_x = ui.spacing().item_spacing.x;
                                let measure_badge = |ui: &egui::Ui, txt: &str| -> f32 {
                                    let g = ui.painter().layout_no_wrap(
                                        crate::i18n::localize_str(txt).into_owned(),
                                        egui::FontId::proportional(12.5),
                                        INK_PRIMARY,
                                    );
                                    g.size().x + 16.0
                                };
                                let badge_row_w = measure_badge(ui, &ver_badge)
                                    + measure_badge(ui, b2)
                                    + measure_badge(ui, b3)
                                    + spacing_x * 2.0;
                                ui.horizontal(|ui| {
                                    let pad = ((ui.available_width() - badge_row_w) * 0.5).max(0.0);
                                    ui.add_space(pad);
                                    pixel_badge(ui, &ver_badge, JUNIMO_SOFT, JUNIMO_LO);
                                    pixel_badge(ui, b2, HONEY_SOFT, WOOD_DARK);
                                    pixel_badge(ui, b3, CREAM_CARD, INK_PRIMARY);
                                });
                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new(crate::i18n::tr(
                                        "星露谷物语跨平台像素风模组管理器 · 实时农场看板与进度追踪 · 存档编辑器 · 联机助手",
                                        "星露谷物語跨平台像素風模組管理器 · 即時農場看板與進度追蹤 · 存檔編輯器 · 聯機助手",
                                        "Cross-platform Stardew Valley Mod Manager · Perfection Tracker & Live Companion · Save Editor · P2P Co-op",
                                    ))
                                        .size(13.0)
                                        .color(INK_MUTED),
                                );
                                ui.add_space(12.0);

                                // Author & Project Information directly underneath brand hero
                                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                    ui.set_min_width((full_w - 64.0).max(420.0));
                                    ui.vertical_centered(|ui| {
                                        pixel_bold_label(
                                            ui,
                                            crate::i18n::tr(
                                                "作者：William Wang (@WilliamWang1721)",
                                                "作者：William Wang (@WilliamWang1721)",
                                                "Author: William Wang (@WilliamWang1721)",
                                            ),
                                            14.0,
                                            INK_PRIMARY,
                                        );
                                        ui.add_space(8.0);
                                        let btn_labels = [
                                            "查看更新日志",
                                            "GitHub 仓库 ↗",
                                            "Nexus 主页 (#56529) ↗",
                                            "开源协议与致谢",
                                        ];
                                        let measure_chip = |ui: &egui::Ui, txt: &str| -> f32 {
                                            let g = ui.painter().layout_no_wrap(
                                                crate::i18n::localize_str(txt).into_owned(),
                                                egui::FontId::new(13.5, egui::FontFamily::Proportional),
                                                Color32::WHITE,
                                            );
                                            g.size().x + 18.0
                                        };
                                        let row_w: f32 = btn_labels.iter().map(|t| measure_chip(ui, t)).sum::<f32>()
                                            + spacing_x * (btn_labels.len() as f32 - 1.0);
                                        ui.horizontal_wrapped(|ui| {
                                            let pad = ((ui.available_width() - row_w) * 0.5).max(0.0);
                                            ui.add_space(pad);
                                            if pixel_chip_button(ui, btn_labels[0], PixelBtnStyle::Green).clicked() {
                                                self.show_changelog_modal = true;
                                            }
                                            if pixel_chip_button(ui, btn_labels[1], PixelBtnStyle::Parchment).clicked() {
                                                open_url_in_browser("https://github.com/WilliamWang1721/JunimoBox");
                                            }
                                            if pixel_chip_button(ui, btn_labels[2], PixelBtnStyle::Gold).clicked() {
                                                open_url_in_browser(JUNIMOBOX_NEXUS_MOD_URL);
                                            }
                                            if pixel_chip_button(ui, btn_labels[3], PixelBtnStyle::Parchment).clicked() {
                                                self.show_licenses_modal = true;
                                            }
                                        });
                                    });
                                });
                            });
                        });
                    },
                );

                ui.add_space(14.0);

                    }
                }
            });
    }

    pub(super) fn render_home_layout_settings_panel(&mut self, ui: &mut egui::Ui) {
        if self.config.home_layout.is_empty() {
            self.config.home_layout = crate::config::default_home_layout();
        }
        stardew_card(ui, HONEY_SOFT, JUNIMO_GREEN, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(
                    ui,
                    &onboarding::t("可视化首页排版", "Visual Home Layout Editor"),
                    14.0,
                    INK_PRIMARY,
                );
                ui.label(
                    RichText::new(onboarding::t(
                        "直接在首页用鼠标拖拽排序、拖动右下角调整板块大小，实时预览效果。",
                        "Drag tiles to reorder and drag corners to resize directly on the Home board with live preview.",
                    ))
                    .size(12.0)
                    .color(INK_MUTED),
                );
                if pixel_button(
                    ui,
                    &onboarding::t("自定义布局", "Edit Layout"),
                    PixelBtnStyle::Green,
                )
                .clicked()
                {
                    self.home_drag = None;
                    self.home_resize_tile = None;
                    self.home_edit_mode = true;
                    self.view = ActiveView::Home;
                    self.view_switched_at = Instant::now();
                }
            });
        });
        ui.add_space(6.0);
        stardew_panel(ui, |ui| {
            ui.horizontal(|ui| {
                draw_pixel_icon(ui, PixelIcon::Home, 2.0);
                pixel_bold_label(ui, "自定义首页布局", 15.5, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_chip_button(ui, "重置默认布局", PixelBtnStyle::Parchment).clicked() {
                        self.config.home_layout = crate::config::default_home_layout();
                        self.config.save();
                    }
                });
            });
            ui.add_space(4.0);
            let sc_toggle_lbl = if cfg!(target_os = "macos") {
                crate::i18n::tr(
                    "首页显示场景快捷入口（二分排查 / 此刻可钓 / 购物清单 / ⌘K）",
                    "首頁顯示場景快捷入口（二分排查 / 此刻可釣 / 購物清單 / ⌘K）",
                    "Show Home Quick Scenarios strip (Bisect / Fish Now / Shopping List / ⌘K)",
                )
            } else {
                crate::i18n::tr(
                    "首页显示场景快捷入口（二分排查 / 此刻可钓 / 购物清单 / Ctrl+K）",
                    "首頁顯示場景快捷入口（二分排查 / 此刻可釣 / 購物清單 / Ctrl+K）",
                    "Show Home Quick Scenarios strip (Bisect / Fish Now / Shopping List / Ctrl+K)",
                )
            };
            if pixel_checkbox(
                ui,
                &mut self.config.show_home_scenario_shortcuts,
                sc_toggle_lbl,
            )
            .changed()
            {
                self.config.save();
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(crate::i18n::tr(
                    "自由开关首页板块、拖拽或上下调整顺序，并在 2×1 / 2×2 / 4×1 / 4×2 固定尺寸档位间切换。",
                    "自由開關首頁板塊、拖曳或上下調整順序，並在 2×1 / 2×2 / 4×1 / 4×2 固定尺寸檔位間切換。",
                    "Toggle Home tiles, drag to reorder, and switch between 2x1 / 2x2 / 4x1 / 4x2 fixed grid sizes.",
                ))
                .size(12.0)
                .color(INK_MUTED),
            );
            ui.add_space(8.0);

            let tile_name = |id: &str| -> &'static str {
                match id {
                    "hero" => "启动星露谷主卡片",
                    "rest" => "挂机与快捷控制（定时/冻结/回床）",
                    "features" => "常用功能快捷入口",
                    "digest" => "今日谷内速报",
                    "wiki" => "星露谷百科速查",
                    "monitor" => "运行监控与双开",
                    "smapi" => "SMAPI 健康度",
                    "terminal" => "SMAPI 终端入口",
                    "loaded" => "本次加载的 Mod",
                    "profiler" => "Mod 性能分析图表",
                    "gmcm" => "快捷模组设置",
                    _ => "首页板块",
                }
            };

            let len = self.config.home_layout.len();
            let mut swap_pair: Option<(usize, usize)> = None;
            let mut changed = false;

            for i in 0..len {
                let id = self.config.home_layout[i].id.clone();
                let mut enabled = self.config.home_layout[i].enabled;
                let mut sw = self.config.home_layout[i].span_w;
                let mut sh = self.config.home_layout[i].span_h;

                let row_min = ui.cursor().min;
                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                    ui.horizontal(|ui| {
                        let drag_r = ui
                            .add(egui::Label::new(RichText::new("::").monospace().strong().size(14.0).color(INK_MUTED)).sense(egui::Sense::drag()))
                            .on_hover_cursor(CursorIcon::Grab);
                        if drag_r.drag_started() {
                            self.home_layout_drag_idx = Some(i);
                        }
                        if pixel_checkbox(ui, &mut enabled, tile_name(&id)).changed() {
                            changed = true;
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if i + 1 < len && pixel_chip_button(ui, "↓", PixelBtnStyle::Parchment).clicked() {
                                swap_pair = Some((i, i + 1));
                            }
                            if i > 0 && pixel_chip_button(ui, "↑", PixelBtnStyle::Parchment).clicked() {
                                swap_pair = Some((i, i - 1));
                            }
                            for (pw, ph, lbl) in [(4, 2, "4×2"), (4, 1, "4×1"), (3, 1, "3×1"), (2, 2, "2×2"), (2, 1, "2×1"), (1, 1, "1×1")] {
                                let active = sw == pw && sh == ph;
                                if pixel_chip_button(
                                    ui,
                                    lbl,
                                    if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                )
                                .clicked()
                                {
                                    sw = pw;
                                    sh = ph;
                                    changed = true;
                                }
                            }
                        });
                    });
                });
                let row_rect = egui::Rect::from_min_max(row_min, egui::Pos2::new(ui.max_rect().right(), ui.cursor().top()));
                if let Some(drag_i) = self.home_layout_drag_idx {
                    if drag_i != i && ui.rect_contains_pointer(row_rect) && ui.input(|inp| inp.pointer.any_released()) {
                        swap_pair = Some((drag_i, i));
                        self.home_layout_drag_idx = None;
                    }
                }
                self.config.home_layout[i].enabled = enabled;
                self.config.home_layout[i].span_w = sw;
                self.config.home_layout[i].span_h = sh;
                ui.add_space(4.0);
            }
            if ui.input(|inp| inp.pointer.any_released()) {
                self.home_layout_drag_idx = None;
            }
            if let Some((a, b)) = swap_pair {
                if a < self.config.home_layout.len() && b < self.config.home_layout.len() {
                    let item = self.config.home_layout.remove(a);
                    self.config.home_layout.insert(b, item);
                    changed = true;
                }
            }
            if changed {
                self.config.save();
            }
        });
    }

    pub(super) fn render_theme_settings_panel(&mut self, ui: &mut egui::Ui) {
        #[cfg(target_os = "macos")]
        self.mac_titlebar_options(ui);
        stardew_panel(ui, |ui| {
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "外观与主题系统", 16.0, INK_PRIMARY);
                pixel_badge(ui, "支持自定义主题包", JUNIMO_SOFT, JUNIMO_LO);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_chip_button(ui, "刷新列表", PixelBtnStyle::Parchment).clicked() {
                        self.installed_themes = list_all_themes();
                        self.set_status("已重新扫描主题目录", false);
                    }
                    if pixel_chip_button(ui, "打开主题目录", PixelBtnStyle::Wood).clicked() {
                        Self::open_in_finder(&user_themes_dir());
                    }
                    if pixel_chip_button(ui, "安装主题 (.zip)", PixelBtnStyle::Gold).clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter(crate::i18n::localize_str("JunimoBox 主题包").as_ref(), &["zip"])
                            .pick_file()
                        {
                            match install_theme_from_path(&path) {
                                Ok(m) => {
                                    self.installed_themes = list_all_themes();
                                    self.set_status(format!("已安装主题：{} (v{})", m.name, m.version), false);
                                }
                                Err(e) => self.set_status(e, true),
                            }
                        }
                    }
                    if pixel_chip_button(ui, "安装主题文件夹", PixelBtnStyle::Parchment).clicked() {
                        if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                            match install_theme_from_path(&folder) {
                                Ok(m) => {
                                    self.installed_themes = list_all_themes();
                                    self.set_status(format!("已安装主题：{} (v{})", m.name, m.version), false);
                                }
                                Err(e) => self.set_status(e, true),
                            }
                        }
                    }
                });
            });

            ui.add_space(6.0);
            ui.label(
                RichText::new(i18n::localize_str("默认启动始终使用「星露谷主题（Rust 原生）」。切换为「简约主题」将保留原生界面并通过零 Electron 本地桥接打开基于 React + shadcn/ui 构建的极简页面；也支持按 JunimoBox Theme Standard v1.0 导入第三方主题。").as_ref())
                .size(12.5)
                .color(INK_MUTED),
            );
            ui.add_space(8.0);

            let themes_snapshot = self.installed_themes.clone();
            let active_id = self.config.active_theme_id.clone();
            let mut pick_theme: Option<String> = None;
            let mut remove_theme: Option<String> = None;

            for t in &themes_snapshot {
                let is_active = t.manifest.id == active_id;
                let border = if is_active { JUNIMO_GREEN } else { WOOD_BORDER };
                let fill = if is_active { JUNIMO_SOFT } else { CREAM_CARD };
                stardew_card(ui, fill, border, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                pixel_bold_label(ui, &t.manifest.name, 14.5, INK_PRIMARY);
                                let engine_badge = match t.manifest.engine {
                                    ThemeEngine::NativeEgui => "Rust · egui 原生",
                                    ThemeEngine::WebBridge => "React · shadcn/ui / Web 桥接",
                                };
                                pixel_badge(ui, engine_badge, HONEY_SOFT, WOOD_DARK);
                                if t.builtin {
                                    pixel_badge(ui, "系统自带", PARCHMENT_BG, INK_MUTED);
                                }
                                if is_active {
                                    pixel_badge(ui, "当前使用", JUNIMO_GREEN, Color32::WHITE);
                                }
                            });
                            ui.label(
                                RichText::new(format!(
                                    "{} · 作者: {} · v{}",
                                    t.manifest.description, t.manifest.author, t.manifest.version
                                ))
                                .size(12.0)
                                .color(INK_MUTED),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if !t.builtin
                                && pixel_chip_button(ui, "卸载", PixelBtnStyle::Red).clicked()
                            {
                                remove_theme = Some(t.manifest.id.clone());
                            }
                            let btn_txt = if t.manifest.engine == ThemeEngine::WebBridge {
                                if is_active { "打开简约页面" } else { "切换并打开" }
                            } else if is_active {
                                "使用中"
                            } else {
                                "切换到此主题"
                            };
                            let btn_style = if is_active {
                                PixelBtnStyle::Green
                            } else {
                                PixelBtnStyle::Gold
                            };
                            if pixel_chip_button(ui, btn_txt, btn_style).clicked() {
                                pick_theme = Some(t.manifest.id.clone());
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }

            if let Some(id) = pick_theme {
                self.activate_theme(ui.ctx(), &id, true);
            }
            if let Some(id) = remove_theme {
                match uninstall_user_theme(&id) {
                    Ok(_) => {
                        if self.config.active_theme_id == id {
                            self.activate_theme(ui.ctx(), DEFAULT_THEME_ID, false);
                        }
                        self.installed_themes = list_all_themes();
                        self.set_status("已卸载第三方主题", false);
                    }
                    Err(e) => self.set_status(e, true),
                }
            }
            if let Some(b) = &self.theme_bridge {
                ui.label(
                    RichText::new(format!("本地轻量主题桥接已就绪：{}", b.url()))
                        .size(12.0)
                        .color(JUNIMO_GREEN),
                );
            }
        });
    }

    /// System Settings control card for JunimoBox.Companion (hidden from MOD Library).
    /// Clean, structured row layout with distinct action hierarchy and secondary modals for Live Photo & Notifications.
    pub(super) fn render_companion_settings_panel(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            // ── Header: Title + Gateway Status + Master Toggle ──
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "JunimoBox 伴生 MOD 与统一网关", 15.5, INK_PRIMARY);
                if self.companion.connected {
                    pixel_badge(
                        ui,
                        &format!("● 在线 · {}ms", self.companion.latency_ms),
                        JUNIMO_SOFT,
                        JUNIMO_GREEN,
                    );
                } else if self.smapi_proc.is_some() {
                    pixel_badge(ui, "运行中 · 未连通", BERRY_SOFT, BERRY_LO);
                } else {
                    pixel_badge(ui, "待机（游戏未运行）", PARCHMENT_DIM, INK_MUTED);
                }
                if self.companion.handshake.completed {
                    if self.companion.handshake.is_healthy_for_current() {
                        pixel_badge(
                            ui,
                            &format!("握手通过 v{}", self.companion.handshake.mod_version),
                            JUNIMO_SOFT,
                            JUNIMO_LO,
                        );
                    } else {
                        pixel_badge(
                            ui,
                            &format!("{} v{}", i18n::localize_str("网关不匹配"), self.companion.handshake.mod_version),
                            BERRY_SOFT,
                            BERRY_WARN,
                        );
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, self.config.enable_companion_mod).clicked() {
                        self.config.enable_companion_mod = !self.config.enable_companion_mod;
                        self.config.save();
                        self.apply_companion_install_toggle();
                    }
                    ui.label(
                        RichText::new(if self.config.enable_companion_mod { "已启用" } else { "已禁用" })
                            .size(12.5)
                            .color(INK_MUTED),
                    );
                });
            });

            ui.add_space(6.0);

            // ── Compact Install Info + High-Contrast Action Bar ──
            let mut open_companion_dir: Option<PathBuf> = None;
            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                if let CompanionInstallStatus::Installed { version, version_status, .. } = &self.companion_install_status {
                    render_companion_version_row(ui, version.as_ref(), *version_status);
                    ui.add_space(4.0);
                }
                ui.horizontal(|ui| {
                    match &self.companion_install_status {
                        CompanionInstallStatus::Installed { path, .. } => {
                            let short_path = crate::theme::truncate_ellipsis(&path.display().to_string(), 42);
                            ui.label(RichText::new(short_path).size(11.5).color(INK_MUTED))
                                .on_hover_text(path.display().to_string());
                            open_companion_dir = Some(path.clone());
                        }
                        CompanionInstallStatus::NotInstalled { .. } => {
                            pixel_badge(ui, "未安装", BERRY_SOFT, BERRY_WARN);
                            ui.label(RichText::new(i18n::localize_str("点击右侧按钮安装到游戏目录")).size(12.0).color(INK_MUTED));
                        }
                        CompanionInstallStatus::NoGameDir => {
                            pixel_badge(ui, "未设置游戏目录", BERRY_SOFT, BERRY_WARN);
                            ui.label(RichText::new(i18n::localize_str("请先在「文件与路径」中设置星露谷目录")).size(12.0).color(INK_MUTED));
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(ref p) = open_companion_dir {
                            if pixel_chip_button(ui, "打开目录", PixelBtnStyle::Parchment).clicked() {
                                Self::open_in_finder(p);
                            }
                        }
                    });
                });

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if pixel_button(ui, "安装 / 修复伴生 MOD", PixelBtnStyle::Gold).clicked() {
                        self.config.enable_companion_mod = true;
                        self.config.save();
                        self.apply_companion_install_toggle();
                    }
                    if pixel_button(ui, "检测网关连接", PixelBtnStyle::Wood).clicked() {
                        self.refresh_companion_status_and_cache();
                        self.companion.test_connection();
                        self.set_status("正在检测伴生网关连接并执行握手自检…", false);
                    }
                    if self.companion.connected
                        && pixel_button(ui, "游戏内截图", PixelBtnStyle::Parchment).clicked()
                    {
                        self.trigger_save_action(PendingSaveAction::CompanionScreenshot);
                    }
                });
            });

            ui.add_space(10.0);

            // ── Uniform Settings Rows (Left: Label + Subtitle, Right: Clean Control) ──
            let row_divider = |ui: &mut egui::Ui| {
                ui.add_space(6.0);
                let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), egui::Sense::hover());
                ui.painter().rect_filled(r, 0.0, WOOD_BORDER.gamma_multiply(0.35));
                ui.add_space(6.0);
            };

            // Row 1: Junimo Config Bridge Mode
            let mut bridge_choice: Option<ConfigBridgeMode> = None;
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    pixel_bold_label(ui, "祝尼魔设置中心模式", 13.5, INK_PRIMARY);
                    ui.label(
                        RichText::new(i18n::localize_str("同步模式与游戏内设置菜单共存；独立模式由伴生 MOD 直接接管"))
                            .size(11.5)
                            .color(INK_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let cur = self.config.config_bridge_mode;
                    let pick = |m: ConfigBridgeMode| if cur == Some(m) { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment };
                    if pixel_chip_button(ui, "关闭", pick(ConfigBridgeMode::Off)).clicked() {
                        bridge_choice = Some(ConfigBridgeMode::Off);
                    }
                    if pixel_chip_button(ui, "独立", pick(ConfigBridgeMode::Standalone)).clicked() {
                        bridge_choice = Some(ConfigBridgeMode::Standalone);
                    }
                    if pixel_chip_button(ui, "同步", pick(ConfigBridgeMode::Sync)).clicked() {
                        bridge_choice = Some(ConfigBridgeMode::Sync);
                    }
                });
            });
            if !self.config_bridge_conflict.is_empty()
                && self.config.config_bridge_mode == Some(ConfigBridgeMode::Standalone)
            {
                ui.label(
                    RichText::new(i18n::localize_str("已检测到独立设置菜单，将自动回退为同步模式。"))
                        .size(11.5)
                        .color(BERRY_WARN),
                );
            }
            if let Some(mode) = bridge_choice {
                self.apply_config_bridge_choice(mode);
            }

            row_divider(ui);

            // Row 2: In-game Floating HUD (F7)
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    pixel_bold_label(ui, "游戏内实时浮屏 HUD（F7）", 13.5, INK_PRIMARY);
                    ui.label(
                        RichText::new(i18n::localize_str("在游戏画面角落显示运势、天气与快捷信息"))
                            .size(11.5)
                            .color(INK_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, self.config.companion_ingame_hud).clicked() {
                        self.config.companion_ingame_hud = !self.config.companion_ingame_hud;
                        self.config.save();
                        self.companion
                            .send_command("set_hud", Some(self.config.companion_ingame_hud));
                    }
                });
            });

            row_divider(ui);

            // Row 3: Live Photo (Single Toggle + Compact Gear Icon Modal)
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    pixel_bold_label(ui, "伴生 MOD Live Photo 实况截图", 13.5, INK_PRIMARY);
                    ui.label(
                        RichText::new(format!(
                            "快捷键 {} · {} · {}",
                            self.config.live_photo_hotkey,
                            self.config.live_photo_default_format.label(),
                            if self.config.live_photo_add_frame { "默认边框" } else { "无边框" }
                        ))
                        .size(11.5)
                        .color(INK_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if pixel_button_sized(ui, "⚙", PixelBtnStyle::Parchment, Vec2::new(30.0, 26.0))
                        .on_hover_text(i18n::localize_str("配置 Live Photo 快捷键、导出格式与边框"))
                        .clicked()
                    {
                        self.show_live_photo_settings_modal = true;
                    }
                    if toggle_switch(ui, self.config.enable_companion_live_photo).clicked() {
                        self.config.enable_companion_live_photo = !self.config.enable_companion_live_photo;
                        self.config.save();
                        self.sync_live_photo_config_to_companion();
                    }
                });
            });

            row_divider(ui);

            // Row 4: Notifications (Consolidated into Secondary Modal)
            let enabled_notify_cnt = [
                self.config.notify_desktop_enabled,
                self.config.notify_ingame_enabled,
                self.config.notify_crops_and_machines,
                self.config.notify_late_night_and_vitals,
                self.config.notify_tomorrow_preview,
            ]
            .into_iter()
            .filter(|b| *b)
            .count();
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    pixel_bold_label(ui, "桌面系统通知与游戏内提醒", 13.5, INK_PRIMARY);
                    ui.label(
                        RichText::new(format!(
                            "已开启 {enabled_notify_cnt}/5 项提醒 · 低血警戒 {}%",
                            self.config.notify_low_vital_pct
                        ))
                        .size(11.5)
                        .color(INK_MUTED),
                    );
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if pixel_chip_button(ui, "配置通知 ›", PixelBtnStyle::Wood).clicked() {
                        self.show_notify_settings_modal = true;
                    }
                });
            });
        });
    }

    pub(super) fn render_live_photo_settings_modal(&mut self, ctx: &egui::Context) {
        if !self.show_live_photo_settings_modal {
            self.live_photo_capturing_hotkey = false;
            return;
        }
        let mut dirty = false;
        let mut desktop_dirty = false;

        // Capture any single keyboard key when listening for a new Live Photo hotkey
        if self.live_photo_capturing_hotkey {
            let captured: Option<String> = ctx.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::Escape) {
                    return Some(String::new());
                }
                for ev in &i.events {
                    if let egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        ..
                    } = ev
                    {
                        let cap = key.name();
                        if let Some(btn) = crate::hotkey_mapping::cap_button(cap) {
                            return Some(btn.to_string());
                        }
                    }
                }
                None
            });
            if let Some(key_str) = captured {
                self.live_photo_capturing_hotkey = false;
                if !key_str.is_empty() {
                    self.config.live_photo_hotkey = key_str.clone();
                    self.keybind_map.set_live_photo_hotkey(&key_str);
                    dirty = true;
                }
            }
        }

        if stardew_modal_backdrop(ctx, "lp_settings_dim", 170) {
            self.show_live_photo_settings_modal = false;
            self.live_photo_capturing_hotkey = false;
        }
        egui::Area::new(egui::Id::new("lp_settings_modal_card"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(472.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Camera, 2.2);
                        pixel_bold_label(ui, "Live Photo 设置", 16.0, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "完成", PixelBtnStyle::Gold).clicked() {
                                self.show_live_photo_settings_modal = false;
                                self.live_photo_capturing_hotkey = false;
                            }
                        });
                    });
                    ui.add_space(10.0);

                    // 1. Hotkey row (Keycap visual + icon actions)
                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        ui.horizontal(|ui| {
                            draw_pixel_icon(ui, PixelIcon::Keyboard, 1.8);
                            pixel_bold_label(ui, "快捷键", 13.0, INK_PRIMARY);
                            pixel_badge(ui, &self.config.live_photo_hotkey, GOLD_COIN, WOOD_DARK);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if pixel_chip_button(ui, "热力图", PixelBtnStyle::Parchment)
                                    .on_hover_text(i18n::localize_str("在键盘热力图中查看冲突并选键"))
                                    .clicked()
                                {
                                    self.show_live_photo_settings_modal = false;
                                    self.live_photo_capturing_hotkey = false;
                                    self.selected_keybind_cap = crate::keybinds::normalize_key_cap(
                                        &self.config.live_photo_hotkey,
                                    )
                                    .into_iter()
                                    .next();
                                    self.view = ActiveView::Keybinds;
                                }
                                let cap_lbl = if self.live_photo_capturing_hotkey {
                                    "按键中…"
                                } else {
                                    "改键"
                                };
                                if pixel_chip_button(
                                    ui,
                                    cap_lbl,
                                    if self.live_photo_capturing_hotkey {
                                        PixelBtnStyle::Red
                                    } else {
                                        PixelBtnStyle::Gold
                                    },
                                )
                                .on_hover_text(i18n::localize_str("点击后按下键盘任意键绑定（Esc 取消）"))
                                .clicked()
                                {
                                    self.live_photo_capturing_hotkey = !self.live_photo_capturing_hotkey;
                                }
                            });
                        });
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(i18n::localize_str("单击：倒计时开录  ·  双击：立即开录"))
                                .size(11.0)
                                .color(INK_MUTED),
                        );
                    });

                    ui.add_space(8.0);

                    // 2. Post-capture behavior (2 visual icon cards)
                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        pixel_bold_label(ui, "拍后动作", 13.0, INK_PRIMARY);
                        ui.add_space(6.0);
                        let cw = ((ui.available_width() - 8.0) / 2.0).max(120.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            for (is_auto, title, sub, hover_tip) in [
                                (
                                    false,
                                    "全屏预览",
                                    "查看后选目录保存",
                                    "拍摄完成后自动切回 JunimoBOX 全屏播放实况，再选择位置保存",
                                ),
                                (
                                    true,
                                    "自动保存",
                                    "后台静默落盘",
                                    "拍摄完成后按默认格式直接保存到导出目录，不切出游戏",
                                ),
                            ] {
                                let sel = self.config.live_photo_auto_save == is_auto;
                                let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, 64.0), egui::Sense::click());
                                let resp = resp
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(i18n::localize_str(hover_tip));
                                let mut sh = crate::theme::PixelShapes::new();
                                let fill = if sel { JUNIMO_SOFT } else { crate::theme::PARCHMENT_CARD };
                                let border = if sel {
                                    JUNIMO_GREEN
                                } else if resp.hovered() {
                                    GOLD_COIN
                                } else {
                                    WOOD_OUTLINE
                                };
                                crate::theme::slot_frame(&mut sh, r, fill, border, 2.0);
                                sh.paint(ui.painter());

                                let p = ui.painter();
                                let ic = egui::Pos2::new(r.left() + 26.0, r.center().y);
                                let icon_col = if sel { JUNIMO_LO } else { WOOD_DARK };
                                if !is_auto {
                                    // Mini fullscreen viewfinder monitor glyph
                                    let scr = egui::Rect::from_center_size(ic, Vec2::new(26.0, 20.0));
                                    p.rect_stroke(scr, 2.0, Stroke::new(2.0_f32, icon_col), egui::StrokeKind::Inside);
                                    p.circle_filled(ic, 4.0, Color32::from_rgb(220, 68, 62));
                                    p.line_segment(
                                        [egui::Pos2::new(ic.x - 6.0, scr.bottom() + 4.0), egui::Pos2::new(ic.x + 6.0, scr.bottom() + 4.0)],
                                        Stroke::new(2.0_f32, icon_col),
                                    );
                                } else {
                                    // Mini floppy / auto-save disk glyph
                                    let dsk = egui::Rect::from_center_size(ic, Vec2::new(22.0, 22.0));
                                    p.rect_stroke(dsk, 2.0, Stroke::new(2.0_f32, icon_col), egui::StrokeKind::Inside);
                                    p.rect_filled(
                                        egui::Rect::from_min_size(dsk.min + Vec2::new(5.0, 2.0), Vec2::new(12.0, 6.0)),
                                        1.0,
                                        icon_col,
                                    );
                                    p.rect_filled(
                                        egui::Rect::from_min_size(dsk.min + Vec2::new(5.0, 12.0), Vec2::new(12.0, 7.0)),
                                        1.0,
                                        GOLD_COIN,
                                    );
                                }

                                p.text(
                                    egui::Pos2::new(r.left() + 48.0, r.center().y - 8.0),
                                    egui::Align2::LEFT_CENTER,
                                    i18n::localize_str(title).as_ref(),
                                    egui::FontId::new(13.5, egui::FontFamily::Proportional),
                                    if sel { JUNIMO_LO } else { INK_PRIMARY },
                                );
                                p.text(
                                    egui::Pos2::new(r.left() + 48.0, r.center().y + 10.0),
                                    egui::Align2::LEFT_CENTER,
                                    i18n::localize_str(sub).as_ref(),
                                    egui::FontId::new(10.5, egui::FontFamily::Proportional),
                                    INK_MUTED,
                                );

                                if resp.clicked() && !sel {
                                    self.config.live_photo_auto_save = is_auto;
                                    desktop_dirty = true;
                                }
                            }
                        });

                        if self.config.live_photo_auto_save {
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(i18n::localize_str("保存后定位文件")).size(12.0).color(INK_MUTED));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, self.config.live_photo_reveal_after_export).clicked() {
                                        self.config.live_photo_reveal_after_export =
                                            !self.config.live_photo_reveal_after_export;
                                        desktop_dirty = true;
                                    }
                                });
                            });
                        }
                    });

                    ui.add_space(8.0);

                    // 3. Default Export Format (4 compact visual platform icon cards)
                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        pixel_bold_label(ui, "默认格式", 13.0, INK_PRIMARY);
                        ui.add_space(6.0);
                        let fw = ((ui.available_width() - 18.0) / 4.0).max(86.0);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for (fmt, name, ext, accent) in [
                                (
                                    crate::live_photo::LivePhotoDefaultFormat::DesktopMp4,
                                    "MP4",
                                    "视频",
                                    WOOD_DARK,
                                ),
                                (
                                    crate::live_photo::LivePhotoDefaultFormat::IosLivePhoto,
                                    "iOS",
                                    "JPG+MOV",
                                    Color32::from_rgb(56, 128, 214),
                                ),
                                (
                                    crate::live_photo::LivePhotoDefaultFormat::AndroidMotionPhoto,
                                    "Android",
                                    "单图JPG",
                                    Color32::from_rgb(58, 156, 84),
                                ),
                                (
                                    crate::live_photo::LivePhotoDefaultFormat::AllPlatforms,
                                    "全平台",
                                    "三端打包",
                                    Color32::from_rgb(196, 126, 36),
                                ),
                            ] {
                                let sel = self.config.live_photo_default_format == fmt;
                                let (r, resp) = ui.allocate_exact_size(Vec2::new(fw, 72.0), egui::Sense::click());
                                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                                let mut sh = crate::theme::PixelShapes::new();
                                let fill = if sel { HONEY_SOFT } else { crate::theme::PARCHMENT_CARD };
                                let border = if sel {
                                    GOLD_COIN
                                } else if resp.hovered() {
                                    WOOD_DARK
                                } else {
                                    WOOD_OUTLINE
                                };
                                crate::theme::slot_frame(&mut sh, r, fill, border, 2.0);
                                sh.paint(ui.painter());

                                let p = ui.painter();
                                let ic = egui::Pos2::new(r.center().x, r.top() + 22.0);
                                let ic_col = if sel { accent } else { INK_MUTED };
                                match fmt {
                                    crate::live_photo::LivePhotoDefaultFormat::DesktopMp4 => {
                                        let m = egui::Rect::from_center_size(ic, Vec2::new(22.0, 15.0));
                                        p.rect_stroke(m, 1.5, Stroke::new(2.0_f32, ic_col), egui::StrokeKind::Inside);
                                        p.line_segment(
                                            [egui::Pos2::new(ic.x - 5.0, m.bottom() + 3.0), egui::Pos2::new(ic.x + 5.0, m.bottom() + 3.0)],
                                            Stroke::new(2.0_f32, ic_col),
                                        );
                                    }
                                    crate::live_photo::LivePhotoDefaultFormat::IosLivePhoto => {
                                        // Concentric Apple Live Photo rings
                                        p.circle_stroke(ic, 9.5, Stroke::new(1.5_f32, ic_col));
                                        p.circle_stroke(ic, 5.5, Stroke::new(1.8_f32, ic_col));
                                        p.circle_filled(ic, 2.2, ic_col);
                                    }
                                    crate::live_photo::LivePhotoDefaultFormat::AndroidMotionPhoto => {
                                        // Compact mobile phone silhouette
                                        let ph = egui::Rect::from_center_size(ic, Vec2::new(14.0, 21.0));
                                        p.rect_stroke(ph, 2.0, Stroke::new(2.0_f32, ic_col), egui::StrokeKind::Inside);
                                        p.circle_filled(egui::Pos2::new(ic.x, ph.bottom() - 4.0), 1.5, ic_col);
                                    }
                                    crate::live_photo::LivePhotoDefaultFormat::AllPlatforms => {
                                        // Stacked 3-layer cards
                                        for (dx, dy) in [(-4.0_f32, -3.0_f32), (0.0, 0.0), (4.0, 3.0)] {
                                            let c = egui::Rect::from_center_size(ic + Vec2::new(dx, dy), Vec2::new(14.0, 11.0));
                                            p.rect_filled(c, 1.5, fill);
                                            p.rect_stroke(c, 1.5, Stroke::new(1.6_f32, ic_col), egui::StrokeKind::Inside);
                                        }
                                    }
                                }

                                p.text(
                                    egui::Pos2::new(r.center().x, r.top() + 45.0),
                                    egui::Align2::CENTER_CENTER,
                                    i18n::localize_str(name).as_ref(),
                                    egui::FontId::new(12.5, egui::FontFamily::Proportional),
                                    if sel { INK_PRIMARY } else { WOOD_DARK },
                                );
                                p.text(
                                    egui::Pos2::new(r.center().x, r.top() + 60.0),
                                    egui::Align2::CENTER_CENTER,
                                    i18n::localize_str(ext).as_ref(),
                                    egui::FontId::new(10.0, egui::FontFamily::Proportional),
                                    INK_MUTED,
                                );

                                if resp.clicked() && !sel {
                                    self.config.live_photo_default_format = fmt;
                                    desktop_dirty = true;
                                }
                            }
                        });

                        ui.add_space(10.0);
                        let resolved_dir = crate::live_photo::resolve_live_photo_output_dir(
                            self.config.live_photo_export_dir.as_deref(),
                            self.config.default_save_dir.as_deref(),
                        );
                        ui.horizontal(|ui| {
                            draw_pixel_icon(ui, PixelIcon::SaveBox, 1.7);
                            pixel_bold_label(ui, "导出目录", 12.5, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if pixel_chip_button(ui, "打开", PixelBtnStyle::Parchment).clicked() {
                                    let _ = std::fs::create_dir_all(&resolved_dir);
                                    Self::open_in_finder(&resolved_dir);
                                }
                                if pixel_chip_button(ui, "更改", PixelBtnStyle::Gold).clicked() {
                                    if let Some(dir) = rfd::FileDialog::new()
                                        .set_title(i18n::localize_str("选择 Live Photo 默认导出目录").as_ref())
                                        .pick_folder()
                                    {
                                        self.config.live_photo_export_dir = Some(dir);
                                        desktop_dirty = true;
                                    }
                                }
                            });
                        });
                        ui.add(
                            egui::Label::new(
                                RichText::new(resolved_dir.display().to_string())
                                    .size(10.5)
                                    .color(INK_MUTED),
                            )
                            .truncate(),
                        );

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            draw_pixel_icon(ui, PixelIcon::Sparkle, 1.6);
                            pixel_bold_label(ui, "默认相框", 12.5, INK_PRIMARY);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if toggle_switch(ui, self.config.live_photo_add_frame).clicked() {
                                    self.config.live_photo_add_frame = !self.config.live_photo_add_frame;
                                    desktop_dirty = true;
                                }
                            });
                        });
                    });

                    if dirty || desktop_dirty {
                        self.config.save();
                    }
                    if dirty {
                        self.sync_live_photo_config_to_companion();
                    }
                });
            });
    }

    pub(super) fn render_notify_settings_modal(&mut self, ctx: &egui::Context) {
        if !self.show_notify_settings_modal {
            return;
        }
        if stardew_modal_backdrop(ctx, "notify_settings_dim", 170) {
            self.show_notify_settings_modal = false;
        }
        egui::Area::new(egui::Id::new("notify_settings_modal_card"))
            .sense(modal_pointer_sense())
            .order(egui::Order::Foreground)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_width(500.0);
                stardew_panel(ui, |ui| {
                    ui.horizontal(|ui| {
                        draw_pixel_icon(ui, PixelIcon::Sparkle, 2.2);
                        pixel_bold_label(ui, "桌面系统通知与游戏内提醒", 16.5, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "完成", PixelBtnStyle::Gold).clicked() {
                                self.show_notify_settings_modal = false;
                            }
                            if pixel_chip_button(ui, "测试通知", PixelBtnStyle::Wood).clicked() {
                                let is_zh = i18n::active_lang().is_chinese();
                                let (t, b) = if is_zh {
                                    ("通知测试", "桌面系统通知已就绪，挂机或冻结游戏时也会及时提醒。")
                                } else {
                                    ("Notification Test", "Desktop alerts are active for AFK and frozen-game sessions.")
                                };
                                self.notifications.record_alert(if is_zh { "测试" } else { "Test" }, t, b, false);
                                crate::notifications::send_desktop_notification(t, b, false);
                                if self.companion.is_live_save_loaded() && self.config.notify_ingame_enabled {
                                    self.companion.send_hud_notify(format!("JunimoBox: {t} — {b}"), false);
                                }
                                self.set_status("已发送测试通知", false);
                            }
                        });
                    });
                    ui.add_space(10.0);
                    let mut dirty = false;

                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                        let mut toggle_row = |ui: &mut egui::Ui, label: &str, val: &mut bool| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(i18n::localize_str(label)).size(13.0).color(INK_PRIMARY));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if toggle_switch(ui, *val).clicked() {
                                        *val = !*val;
                                        dirty = true;
                                    }
                                });
                            });
                            ui.add_space(6.0);
                        };

                        toggle_row(ui, "桌面系统通知", &mut self.config.notify_desktop_enabled);
                        toggle_row(ui, "游戏内浮屏提醒", &mut self.config.notify_ingame_enabled);
                        toggle_row(ui, "作物待浇水 / 换季枯萎 / 机器完工", &mut self.config.notify_crops_and_machines);
                        toggle_row(ui, "01:50 快晕倒 / 低血量与体力提醒", &mut self.config.notify_late_night_and_vitals);
                        toggle_row(ui, "明日预告（雨天 / 猪车 / 村民生日）", &mut self.config.notify_tomorrow_preview);

                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(i18n::localize_str("出货箱提醒阈值：")).size(12.5).color(INK_MUTED));
                            for (val, lbl) in [
                                (0i64, "关闭"),
                                (5_000, "5千g"),
                                (10_000, "1万g"),
                                (50_000, "5万g"),
                                (100_000, "10万g"),
                            ] {
                                let sel = self.config.notify_shipping_threshold == val;
                                if pixel_chip_button(
                                    ui,
                                    lbl,
                                    if sel { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                                )
                                .clicked()
                                {
                                    self.config.notify_shipping_threshold = val;
                                    dirty = true;
                                }
                            }
                        });
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(i18n::localize_str("低血/体力警戒线：")).size(12.5).color(INK_MUTED));
                            for pct in [15i32, 20, 30] {
                                let sel = self.config.notify_low_vital_pct == pct;
                                if pixel_chip_button(
                                    ui,
                                    &format!("{pct}%"),
                                    if sel { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                                )
                                .clicked()
                                {
                                    self.config.notify_low_vital_pct = pct;
                                    dirty = true;
                                }
                            }
                        });
                    });

                    if dirty {
                        self.config.save();
                    }
                });
            });
    }

    /// Built-in App Error Logger & Rollback-Style Recovery Panel inside System Settings.
    pub(super) fn render_app_log_and_rollback_panel(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            let err_cnt = app_log::error_count();
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(ui, "内置应用日志与故障回退修复", 15.5, INK_PRIMARY);
                pixel_badge(
                    ui,
                    &format!("本次记录异常 {} 条", err_cnt),
                    if err_cnt > 0 { BERRY_SOFT } else { JUNIMO_SOFT },
                    if err_cnt > 0 { BERRY_WARN } else { JUNIMO_GREEN },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_chip_button(ui, "导出日志发给开发者", PixelBtnStyle::Green).clicked() {
                        self.export_dev_logs_now();
                    }
                    if pixel_chip_button(ui, "故障方案库", PixelBtnStyle::Gold).clicked() {
                        self.show_bug_solutions_modal = true;
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(i18n::localize_str("JunimoBox 会自动将所有报错与回退动作记录到本地持久化日志（logs/junimobox.log），遇到异常可一键导出发给开发者，或直接使用下方故障回退修复。").as_ref())
                    .size(12.0)
                    .color(INK_MUTED),
            );
            ui.add_space(8.0);

            // Rollback-Style Quick Recovery Actions
            ui.horizontal_wrapped(|ui| {
                if pixel_chip_button(ui, "回退最近存档备份", PixelBtnStyle::Gold).clicked() {
                    self.refresh_backups();
                    if self.is_game_running_any() {
                        self.set_status("Save recovery requires the game to be closed.", true);
                    } else if let Some(latest) = self.backups.iter().find(|backup| backup.is_save_backup()).cloned() {
                        if let Some(saves_dir) = crate::backup::locate_snapshot_root(
                            &latest.path, &self.config.save_restore_roots(),
                        ) {
                            let broot = self.config.backup_root_dir();
                            match restore_save_backup(&latest.path, &saves_dir, &broot, &self.config.backup) {
                                Ok(_) => {
                                    app_log::log_recovery("BACKUP", format!("已回退至存档备份 {}", latest.file_name));
                                    self.set_status(format!("已故障回退至备份「{}」", latest.file_name), false);
                                }
                                Err(e) => self.set_status(e, true),
                            }
                        } else {
                            self.set_status("Cannot identify the save root for this snapshot.", true);
                        }
                    } else {
                        self.set_status("暂无可回退的本地存档备份", true);
                    }
                }
                if pixel_chip_button(ui, "回退标准映射 (关闭 VFS)", PixelBtnStyle::Parchment).clicked() {
                    self.config.enable_vfs = false;
                    self.config.save();
                    app_log::log_recovery("VFS", "已关闭文件级 VFS 并回退至经典目录隔离模式");
                    self.set_status("已关闭文件级 VFS，回退至经典目录隔离模式", false);
                }
                if pixel_chip_button(ui, "回退默认星露谷主题", PixelBtnStyle::Parchment).clicked() {
                    self.config.active_theme_id = DEFAULT_THEME_ID.to_string();
                    self.config.save();
                    app_log::log_recovery("THEME", "已重置回默认原生星露谷主题");
                    self.set_status("已回退至默认原生星露谷主题", false);
                }
                if pixel_chip_button(ui, "清理损坏缓存", PixelBtnStyle::Parchment).clicked() {
                    let _ = fs::remove_dir_all(AppConfig::data_root_dir().join("wiki_cache"));
                    let _ = fs::remove_dir_all(companion_cache_dir());
                    self.refresh_companion_status_and_cache();
                    app_log::log_recovery("CACHE", "已清理 wiki_cache 与 companion_cache");
                    self.set_status("已清理百科与看板本地缓存", false);
                }
            });

            let recent = app_log::recent_entries(4);
            if !recent.is_empty() {
                ui.add_space(8.0);
                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                    for e in recent {
                        let col = match e.level {
                            app_log::AppLogLevel::Error => BERRY_WARN,
                            app_log::AppLogLevel::Recovery => JUNIMO_GREEN,
                            app_log::AppLogLevel::Info => INK_MUTED,
                        };
                        ui.add(
                            egui::Label::new(
                                RichText::new(format!("[{}][{}] {}", e.level.tag(), e.category, e.message))
                                    .size(11.5)
                                    .color(col),
                            )
                            .truncate(),
                        );
                    }
                });
            }
        });
    }

    /// Multi-Protocol Cloud Sync Panel (iCloud, OneDrive, Google Drive, SMB, WebDAV, FTP)
    pub(super) fn render_cloud_sync_panel(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(ui, "多协议云同步（存档 · MOD · 配置）", 15.5, INK_PRIMARY);
                pixel_badge(ui, self.config.cloud_sync.protocol.label(), HONEY_SOFT, WOOD_DARK);
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(i18n::localize_str("支持将存档、MOD 库与 JunimoBox config.json 一并同步至网盘、NAS 或 WebDAV/FTP，异地换机即开即玩。").as_ref())
                    .size(12.0)
                    .color(INK_MUTED),
            );
            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                for proto in SyncProtocol::all() {
                    let sel = self.config.cloud_sync.protocol == proto;
                    if pixel_chip_button(
                        ui,
                        proto.label(),
                        if sel { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.config.cloud_sync.protocol = proto;
                        if let Some(def) = detect_default_cloud_dir(proto) {
                            self.config.cloud_sync.target_path_or_url = def.display().to_string();
                        }
                        self.config.save();
                    }
                }
            });

            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(i18n::localize_str("目标路径/URL:").as_ref());
                let w = (ui.available_width() - 180.0).max(200.0);
                ui.add_sized(
                    Vec2::new(w, 26.0),
                    egui::TextEdit::singleline(&mut self.config.cloud_sync.target_path_or_url),
                );
                if matches!(
                    self.config.cloud_sync.protocol,
                    SyncProtocol::ICloud | SyncProtocol::OneDrive | SyncProtocol::GoogleDrive | SyncProtocol::SmbFolder
                )
                    && pixel_chip_button(ui, "选择目录", PixelBtnStyle::Parchment).clicked() {
                        if let Some(dir) = rfd::FileDialog::new().set_title(crate::i18n::localize_str("选择云同步目录").as_ref()).pick_folder() {
                            self.config.cloud_sync.target_path_or_url = dir.display().to_string();
                            self.config.save();
                        }
                    }
            });

            if matches!(self.config.cloud_sync.protocol, SyncProtocol::WebDav | SyncProtocol::Ftp) {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(i18n::localize_str("账号:").as_ref());
                    ui.add_sized(Vec2::new(150.0, 26.0), egui::TextEdit::singleline(&mut self.config.cloud_sync.username));
                    ui.label(i18n::localize_str("密码/应用令牌:").as_ref());
                    ui.add_sized(Vec2::new(170.0, 26.0), egui::TextEdit::singleline(&mut self.config.cloud_sync.password).password(true));
                });
            }

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                pixel_checkbox(ui, &mut self.config.cloud_sync.sync_saves, "同步存档");
                pixel_checkbox(ui, &mut self.config.cloud_sync.sync_mods, "同步 MOD 库");
                pixel_checkbox(ui, &mut self.config.cloud_sync.sync_config, "同步 JunimoBox 配置");
                ui.add_space(8.0);
                let busy = self.cloud_sync_rx.is_some();
                let clicked = pixel_chip_button(ui, if busy { "同步中" } else { "⬆ 上传至云端" }, PixelBtnStyle::Green).clicked();
                if busy {
                    junimo_spinner(ui, 20.0);
                }
                if clicked && self.cloud_sync_rx.is_none() {
                    if self.block_while_importing_save() { return; }
                    self.config.save();
                    self.cloud_sync_pulls_config = false;
                    self.cloud_sync_is_pulling = false;
                    self.cloud_sync_rx = Some(spawn_cloud_sync(
                        self.config.cloud_sync.clone(),
                        SyncDirection::Upload,
                        stardew_saves_dir(),
                        self.library_dir.clone(),
                        AppConfig::data_root_dir(),
                    ));
                }
                if pixel_chip_button(ui, "⬇ 从云端拉取", PixelBtnStyle::Gold).clicked()
                    && self.cloud_sync_rx.is_none()
                {
                    if self.block_while_importing_save() { return; }
                    if self.is_game_running_any() || self.pending_second_launch_at.is_some() {
                        self.set_status("Close the game before pulling cloud data.", true);
                        return;
                    }
                    self.config.save();
                    self.cloud_sync_pulls_config = self.config.cloud_sync.sync_config;
                    self.cloud_sync_is_pulling = true;
                    self.cloud_sync_rx = Some(spawn_cloud_sync(
                        self.config.cloud_sync.clone(),
                        SyncDirection::Download,
                        stardew_saves_dir(),
                        self.library_dir.clone(),
                        AppConfig::data_root_dir(),
                    ));
                }
            });
            if !self.cloud_sync_status.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(&self.cloud_sync_status).size(12.0).color(JUNIMO_GREEN));
            }
        });
    }
}
