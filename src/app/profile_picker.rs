//! Classic sidebar shortcut to the same profiles and creation draft as the Mod library.
use super::*;
use crate::theme::{classic_modal, ClassicModalSpec};

#[derive(Default)]
pub(super) struct Picker {
    creating: bool,
    error: Option<&'static str>,
}

fn button(ui: &mut egui::Ui, label: &str, style: PixelBtnStyle) -> egui::Response {
    let response = pixel_button_sized(ui, label, style, Vec2::new(ui.available_width(), 34.0));
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    if response.has_focus() {
        ui.painter().rect_stroke(
            response.rect,
            0.0,
            Stroke::new(2.0_f32, INK_PRIMARY),
            egui::StrokeKind::Inside,
        );
    }
    response.on_hover_text(label)
}

fn display_name(profile: &crate::profiles::ModProfile) -> std::borrow::Cow<'_, str> {
    if profile.id == "default" {
        i18n::localize_str(&profile.name)
    } else {
        std::borrow::Cow::Borrowed(&profile.name)
    }
}

impl JunimoApp {
    pub(super) fn sidebar_profile_button(&mut self, ui: &mut egui::Ui) -> egui::Response {
        let label = format!(
            "{}: {} ▾",
            i18n::localize_str("方案"),
            display_name(self.profiles.active())
        );
        let response = button(ui, &label, PixelBtnStyle::Wood);
        if response.clicked() {
            self.profile_picker = Some(Picker::default());
        }
        response
    }

    /// Both entry points switch by store ID, never by a translated or shortened label.
    /// None creates an independent profile from the shared creation draft.
    pub(super) fn apply_profile_choice(
        &mut self,
        target: Option<String>,
    ) -> Result<bool, &'static str> {
        if self.coop_auto.writing() {
            return Err("正在对齐模组，请稍候。");
        }
        if let Some(id) = target.as_ref() {
            if self.profiles.active_profile_id == *id
                || !self.profiles.profiles.iter().any(|p| p.id == *id)
            {
                return Ok(false);
            }
        } else if self.new_profile_name.trim().is_empty() {
            return Ok(false);
        }
        if self.editor_has_draft() {
            return Err("请先保存或放弃未保存的配置修改");
        }
        if self.pending_second_launch_at.is_some() || self.is_game_running_any() {
            return Err("请先退出游戏");
        }
        self.maybe_backup_on_action("切换方案前");
        if let Some(id) = target {
            self.profiles.active_profile_id = id;
            self.profiles.save();
        } else {
            self.profiles.create_profile(
                self.new_profile_name.trim().to_owned(),
                self.new_profile_save.take(),
                self.new_profile_copy_current,
            );
            self.new_profile_name.clear();
            self.show_new_profile_bar = false;
        }
        self.selected_mod_dirs.clear();
        self.multi_select_mode = false;
        Ok(true)
    }

    pub(super) fn render_profile_picker(&mut self, ctx: &egui::Context) {
        let Some(mut picker) = self.profile_picker.take() else {
            return;
        };
        let mut action = None;
        let close = classic_modal(
            ctx,
            egui::Id::new("sidebar_profile_picker"),
            ClassicModalSpec {
                title: &i18n::localize_str("方案"),
                subtitle: None,
                icon: PixelIcon::Chest,
                width: 420.0,
                body_height: 390.0,
            },
            |ui| {
                if let Some(reason) = picker.error {
                    ui.colored_label(BERRY_WARN, i18n::localize_str(reason));
                }
                if picker.creating {
                    let name = ui.add_sized(
                        Vec2::new(ui.available_width(), 32.0),
                        egui::TextEdit::singleline(&mut self.new_profile_name)
                            .hint_text(i18n::localize_str("新方案名称")),
                    );
                    if name.changed() {
                        picker.error = None;
                    }
                    ui.horizontal(|ui| {
                        if toggle_switch(ui, self.new_profile_copy_current).clicked() {
                            self.new_profile_copy_current = !self.new_profile_copy_current;
                        }
                        ui.add(egui::Label::new(i18n::localize_str("复制当前启用项")).wrap());
                    });
                    ui.add_enabled_ui(!self.new_profile_name.trim().is_empty(), |ui| {
                        if button(ui, &i18n::localize_str("创建"), PixelBtnStyle::Green).clicked()
                            || (name.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)))
                        {
                            action = Some(None);
                        }
                    });
                    if button(ui, &i18n::localize_str("取消"), PixelBtnStyle::Parchment).clicked()
                    {
                        picker = Picker::default();
                    }
                } else {
                    if button(ui, &i18n::localize_str("+ 新方案"), PixelBtnStyle::Gold).clicked()
                    {
                        picker.creating = true;
                        picker.error = None;
                    }
                    for profile in &self.profiles.profiles {
                        let active = self.profiles.active_profile_id == profile.id;
                        let label = if active {
                            format!("{} · {}", i18n::localize_str("当前"), display_name(profile))
                        } else {
                            display_name(profile).into_owned()
                        };
                        if profile.protected {
                            ui.label(i18n::localize_str("受保护只读配置"));
                        }
                        let style = if active {
                            PixelBtnStyle::Green
                        } else {
                            PixelBtnStyle::Parchment
                        };
                        if button(ui, &label, style).clicked() {
                            action = Some(Some(profile.id.clone()));
                        }
                    }
                }
            },
        );
        if close {
            return;
        }
        if let Some(target) = action {
            match self.apply_profile_choice(target) {
                Ok(changed) => {
                    if changed {
                        self.reload_mods();
                    }
                    return;
                }
                Err(reason) => picker.error = Some(reason),
            }
        }
        self.profile_picker = Some(picker);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(pos: egui::Pos2) -> Vec<egui::Event> {
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        vec![egui::Event::PointerMoved(pos), press(true), press(false)]
    }

    fn key(key: Key) -> Vec<egui::Event> {
        [true, false]
            .into_iter()
            .map(|pressed| egui::Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Default::default(),
            })
            .collect()
    }

    #[test]
    fn sidebar_keyboard_create_and_pointer_switch_keep_protected_profile_intact() {
        // ProfileStore persists to a process-wide app directory. Never modify the
        // real installation or the environment shared by parallel test threads.
        const CHILD: &str = "JUNIMOBOX_SIDEBAR_PROFILE_TEST_HOME";
        let Some(home) = std::env::var_os(CHILD) else {
            let home = crate::util::unique_temp_path("junimobox_sidebar_profiles", "");
            std::fs::create_dir(&home).unwrap();
            let _guard = crate::util::TempPathGuard::new(home.clone());
            let result = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "app::profile_picker::tests::sidebar_keyboard_create_and_pointer_switch_keep_protected_profile_intact", "--nocapture"])
                .env(CHILD, &home).env("HOME", &home).env("APPDATA", &home).env("USERPROFILE", &home)
                .output().unwrap();
            assert!(
                result.status.success(),
                "{}",
                String::from_utf8_lossy(&result.stderr)
            );
            assert!(home.join("passed").exists());
            return;
        };
        let home = PathBuf::from(home);
        assert!(ProfileStore::root_dir().starts_with(&home));
        for (lang, width) in [(i18n::AppLang::ZhHans, 320.0), (i18n::AppLang::En, 1024.0)] {
            let ctx = egui::Context::default();
            let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
            i18n::set_active_lang(lang);
            app.profiles = ProfileStore::default();
            app.profiles.active_mut().name = "Protected".into();
            app.profiles.active_mut().protected = true;
            app.profiles
                .active_mut()
                .enabled_mods
                .push("TestMod".into());
            app.config.backup.on_mod_action = false;
            let frame = |app: &mut JunimoApp, events: Vec<egui::Event>, focus: bool| {
                let mut footer = egui::Rect::NOTHING;
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 390.0));
                let out = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            ui.set_width(177.0);
                            let response = app.sidebar_profile_button(ui);
                            if focus {
                                response.request_focus();
                            }
                            footer = response.rect;
                        });
                        app.render_profile_picker(ctx);
                    },
                );
                let labels = out
                    .shapes
                    .into_iter()
                    .filter_map(|shape| match shape.shape {
                        egui::Shape::Text(t) => {
                            Some((t.galley.text().to_owned(), t.pos + 0.5 * t.galley.size()))
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>();
                (footer.center(), labels)
            };
            let find = |rows: &[(String, egui::Pos2)], label: &str| {
                rows.iter()
                    .find(|(text, _)| text == label)
                    .unwrap_or_else(|| panic!("{label} missing from {rows:?}"))
                    .1
            };
            frame(&mut app, vec![], true);
            frame(&mut app, key(Key::Enter), false);
            assert!(app.profile_picker.is_some());
            let (_, labels) = frame(&mut app, vec![], false);
            let bounds = ctx.memory(|m| {
                m.area_rect(egui::Id::new("sidebar_profile_picker"))
                    .unwrap()
            });
            assert!(bounds.width() <= width - 22.0);
            let pos = find(&labels, &i18n::localize_str("+ 新方案"));
            frame(&mut app, click(pos), false);
            assert!(app.profile_picker.as_ref().unwrap().creating);
            app.new_profile_name = "    ".into();
            assert_eq!(app.apply_profile_choice(None), Ok(false));
            app.new_profile_name = "  Farm  ".into();
            app.new_profile_copy_current = true;
            app.pending_second_launch_at = Some((Instant::now(), PathBuf::new(), PathBuf::new()));
            assert!(app.apply_profile_choice(None).is_err());
            app.pending_second_launch_at = None;
            frame(&mut app, vec![], false);
            let (_, labels) = frame(&mut app, vec![], false);
            frame(
                &mut app,
                click(find(&labels, &i18n::localize_str("创建"))),
                false,
            );
            assert!(
                app.profile_picker.is_none(),
                "creation did not close the picker at {width}pt; refusal: {:?}",
                app.profile_picker.as_ref().and_then(|picker| picker.error)
            );
            assert_eq!(app.profiles.active().name, "Farm");
            assert_eq!(ProfileStore::load().active().name, "Farm");
            assert_eq!(app.profiles.active().enabled_mods, ["TestMod"]);
            assert!(!app.profiles.is_active_protected());
            let (footer, _) = frame(&mut app, vec![], false);
            frame(&mut app, click(footer), false);
            frame(&mut app, vec![], false);
            let (_, labels) = frame(&mut app, vec![], false);
            // The same pointer action must refuse a pending launch without
            // changing either the in-memory or persisted active profile.
            app.pending_second_launch_at = Some((Instant::now(), PathBuf::new(), PathBuf::new()));
            frame(&mut app, click(find(&labels, "Protected")), false);
            assert_eq!(
                app.profile_picker.as_ref().and_then(|picker| picker.error),
                Some("请先退出游戏"),
            );
            assert_eq!(app.profiles.active().name, "Farm");
            assert_eq!(ProfileStore::load().active().name, "Farm");

            // After clearing this explicit blocker, the warning changes the
            // modal height. Read the resulting button position, not a stale one.
            app.pending_second_launch_at = None;
            frame(&mut app, vec![], false);
            let (_, labels) = frame(&mut app, vec![], false);
            let target = find(&labels, "Protected");
            frame(&mut app, click(target), false);
            assert!(
                app.profile_picker.is_none(),
                "profile switch at {target:?} ({width}pt) did not close the picker; refusal: {:?}",
                app.profile_picker.as_ref().and_then(|picker| picker.error)
            );
            assert_eq!(app.profiles.active_profile_id, "default");
            let persisted = ProfileStore::load();
            assert_eq!(persisted.active_profile_id, app.profiles.active_profile_id);
            assert!(persisted.is_active_protected());
            assert_eq!(persisted.active().enabled_mods, ["TestMod"]);
            assert_eq!(app.profiles.active().enabled_mods, ["TestMod"]);
            frame(&mut app, vec![], false);
            frame(&mut app, click(footer), false);
            assert!(app.profile_picker.is_some());
            frame(&mut app, key(Key::Escape), false);
            assert!(app.profile_picker.is_none());
        }
        std::fs::write(home.join("passed"), b"ok").unwrap();
    }
}
