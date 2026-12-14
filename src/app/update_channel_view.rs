//! One updater channel selector for Settings and the fullscreen first-run wizard.

use super::*;
use crate::theme::{classic_modal, ClassicModalSpec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UpdateChannelSurface {
    Settings,
    Onboarding,
}

impl JunimoApp {
    pub(super) fn render_automatic_update_controls(&mut self, ui: &mut egui::Ui) {
        let mut enabled = self.automatic_update.enabled(self.config.update_channel);
        let mut checks = self.config.auto_check_updates;
        ui.add_enabled_ui(!self.manual_update_busy(), |ui| {
            if pixel_checkbox(ui, &mut checks, "启动时自动检测更新").changed()
                && (checks || !enabled || self.toggle_automatic_update(false))
            {
                self.config.auto_check_updates = checks;
                if !cfg!(test) { self.config.save(); }
            }
            let supported = self.automatic_update.supported();
            ui.add_enabled_ui(supported, |ui| {
                if pixel_checkbox(ui, &mut enabled, "自动更新 JunimoBOX").changed() {
                    self.toggle_automatic_update(enabled);
                }
            });
            let detail = if supported {
                i18n::localize_str("后台下载，下次打开时安装。游戏运行中会暂缓。")
            } else {
                i18n::localize_str("此安装方式需要手动更新。")
            };
            ui.label(RichText::new(detail.as_ref()).size(11.5).color(INK_MUTED));
        });
    }

    fn manual_update_busy(&self) -> bool {
        self.self_update_downloading && !self.automatic_update.downloading()
    }

    fn toggle_automatic_update(&mut self, enabled: bool) -> bool {
        if self.manual_update_busy() { return false; }
        if !self.automatic_update.set(self.config.update_channel, enabled) {
            self.self_update_status = i18n::localize_str("无法保存更新设置，请重试。").into_owned();
            return false;
        }
        self.self_update_rx = None;
        self.clear_update_offer();
        self.self_update_status.clear();
        if enabled {
            self.config.auto_check_updates = true;
            if !cfg!(test) {
                self.config.save();
                self.begin_selected_channel_check();
            }
        }
        true
    }

    pub(super) fn render_update_channel_picker(
        &mut self,
        ui: &mut egui::Ui,
        surface: UpdateChannelSurface,
    ) {
        let current = match surface {
            UpdateChannelSurface::Settings => self.config.update_channel,
            UpdateChannelSurface::Onboarding => {
                self.onboarding_update_channel.unwrap_or(self.config.update_channel)
            }
        };
        let enabled = !self.manual_update_busy() && self.update_channel_confirmation.is_none();
        ui.add_enabled_ui(enabled, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(i18n::localize_str("更新渠道：").as_ref())
                        .size(12.5)
                        .color(INK_PRIMARY),
                );
                for channel in [UpdateChannel::Stable, UpdateChannel::Preview, UpdateChannel::Nightly] {
                    let active = current == channel;
                    let style = if active { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment };
                    let response = pixel_chip_button(ui, channel.label(), style);
                    let label = i18n::localize_str(channel.label());
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            enabled,
                            active,
                            label.as_ref(),
                        )
                    });
                    if response.has_focus() {
                        ui.painter().rect_stroke(
                            response.rect.shrink(1.0),
                            1.0,
                            egui::Stroke::new(1.5_f32, WOOD_BORDER),
                            egui::StrokeKind::Inside,
                        );
                    }
                    if response.clicked() && !active {
                        if channel == UpdateChannel::Nightly {
                            self.update_channel_confirmation = Some(surface);
                        } else {
                            self.choose_confirmed_update_channel(surface, channel);
                        }
                    }
                }
            });
            ui.label(
                RichText::new(i18n::localize_str("建议使用正式版；预览版可提前体验新功能。").as_ref())
                    .size(11.5)
                    .color(INK_MUTED),
            );
        });
    }

    fn choose_confirmed_update_channel(
        &mut self,
        surface: UpdateChannelSurface,
        channel: UpdateChannel,
    ) {
        match surface {
            UpdateChannelSurface::Settings => {
                self.switch_update_channel(channel, true);
            }
            UpdateChannelSurface::Onboarding => {
                self.onboarding_update_channel = Some(channel);
            }
        }
    }

    /// Discard every pending offer from the old channel before asking for a new one.
    /// An active install cannot be re-routed to a different channel.
    pub(super) fn switch_update_channel(&mut self, channel: UpdateChannel, check: bool) -> bool {
        if self.manual_update_busy() || self.config.update_channel == channel {
            return false;
        }
        // Enrollment is local and channel-specific. Never carry unattended
        // installation from Stable into a preview/nightly feed.
        if self.automatic_update.enabled(self.config.update_channel)
            && !self.toggle_automatic_update(false)
        {
            return false;
        }
        self.self_update_rx = None;
        self.clear_update_offer();
        self.self_update_status.clear();
        self.config.update_channel = channel;
        if !cfg!(test) { self.config.save(); }
        if check {
            self.begin_selected_channel_check();
        }
        true
    }

    pub(super) fn begin_selected_channel_check(&mut self) {
        if !self.self_update_downloading {
            let channel = self.config.update_channel;
            self.self_update_status = format!("正在检查 {} 更新…", i18n::localize_str(channel.label()));
            self.self_update_rx = Some(spawn_check_github_release(channel));
        }
    }

    pub(super) fn render_update_channel_confirmation(&mut self, ctx: &egui::Context) {
        let Some(surface) = self.update_channel_confirmation else {
            return;
        };
        if self.manual_update_busy()
            || (surface == UpdateChannelSurface::Onboarding && !self.show_onboarding)
        {
            self.update_channel_confirmation = None;
            return;
        }

        // Back dismisses this warning; it must not move the wizard or commit its draft.
        if surface == UpdateChannelSurface::Onboarding
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowLeft))
        {
            self.update_channel_confirmation = None;
            return;
        }
        let mut confirmed = false;
        let mut cancelled = false;
        let title = i18n::localize_str("启用每夜版？");
        let dismissed = classic_modal(
            ctx,
            egui::Id::new("update_channel_nightly_warning"),
            ClassicModalSpec {
                title: &title,
                subtitle: None,
                icon: PixelIcon::Alert,
                width: 460.0,
                body_height: 275.0,
            },
            |ui| {
                ui.label(
                    RichText::new(i18n::localize_str("每夜版未经正式发布验证，可能无法启动、存在兼容性问题或导致数据丢失。请先备份配置和游戏存档。").as_ref())
                        .size(13.0)
                        .color(INK_PRIMARY),
                );
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    cancelled = pixel_button(ui, "取消", PixelBtnStyle::Parchment).clicked();
                    confirmed = pixel_button(ui, "确认启用每夜版", PixelBtnStyle::Red).clicked();
                });
            },
        );
        if cancelled || dismissed || confirmed {
            self.update_channel_confirmation = None;
            if confirmed && !cancelled && !dismissed {
                self.choose_confirmed_update_channel(surface, UpdateChannel::Nightly);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(pos: egui::Pos2) -> Vec<egui::Event> {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        vec![egui::Event::PointerMoved(pos), button(true), button(false)]
    }

    fn key(key: egui::Key) -> Vec<egui::Event> {
        vec![egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }]
    }

    fn frame(
        ctx: &egui::Context,
        app: &mut JunimoApp,
        surface: UpdateChannelSurface,
        events: Vec<egui::Event>,
    ) -> egui::FullOutput {
        ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(860.0, 600.0))),
                events,
                ..Default::default()
            },
            |ctx| {
                match surface {
                    UpdateChannelSurface::Settings => {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            ui.add_enabled_ui(app.update_channel_confirmation.is_none(), |ui| {
                                app.render_update_channel_picker(ui, surface);
                            });
                        });
                    }
                    UpdateChannelSurface::Onboarding => app.render_onboarding_overlay(ctx),
                }
                app.render_update_channel_confirmation(ctx);
            },
        )
    }

    fn text_position(output: &egui::FullOutput, label: &str) -> egui::Pos2 {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(t) if t.galley.text() == label => {
                let bounds = t.visual_bounding_rect().intersect(shape.clip_rect);
                bounds.is_positive().then(|| bounds.center())
            }
            _ => None,
        }).unwrap_or_else(|| panic!("missing visible control {label:?}"))
    }

    fn paint(ctx: &egui::Context, app: &mut JunimoApp, surface: UpdateChannelSurface) -> egui::FullOutput {
        frame(ctx, app, surface, Vec::new())
    }

    fn click_label(ctx: &egui::Context, app: &mut JunimoApp, surface: UpdateChannelSurface, key: &str) {
        let scene = paint(ctx, app, surface);
        let label = i18n::localize_str(key);
        frame(ctx, app, surface, click(text_position(&scene, label.as_ref())));
    }

    #[test]
    fn settings_nightly_requires_explicit_opt_in_and_cancel_does_not_change_channel() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.config.update_channel = UpdateChannel::Preview;
        app.self_update_rx = None;
        let settings = UpdateChannelSurface::Settings;

        click_label(&ctx, &mut app, settings, UpdateChannel::Nightly.label());
        assert_eq!(app.update_channel_confirmation, Some(settings));
        assert_eq!(app.config.update_channel, UpdateChannel::Preview);
        paint(&ctx, &mut app, settings);
        frame(&ctx, &mut app, settings, key(Key::Escape));
        assert!(app.update_channel_confirmation.is_none());
        assert_eq!(app.config.update_channel, UpdateChannel::Preview);

        click_label(&ctx, &mut app, settings, UpdateChannel::Nightly.label());
        click_label(&ctx, &mut app, settings, "取消");
        assert!(app.update_channel_confirmation.is_none());
        assert_eq!(app.config.update_channel, UpdateChannel::Preview);
        assert!(app.self_update_rx.is_none());

        app.self_update_downloading = true;
        click_label(&ctx, &mut app, settings, UpdateChannel::Nightly.label());
        assert!(app.update_channel_confirmation.is_none());
        assert_eq!(app.config.update_channel, UpdateChannel::Preview);
    }

    #[test]
    fn fullscreen_setup_keeps_channel_draft_until_finish_and_drops_it_on_back() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.config.update_channel = UpdateChannel::Stable;
        app.config.auto_check_updates = false;
        app.show_onboarding = true;
        app.onboarding_step = onboarding::OB_LAST;
        app.onboarding_step_at = Instant::now() - Duration::from_secs(20);
        app.self_update_rx = None;
        let wizard = UpdateChannelSurface::Onboarding;
        paint(&ctx, &mut app, wizard);

        click_label(&ctx, &mut app, wizard, UpdateChannel::Preview.label());
        assert_eq!(app.onboarding_update_channel, Some(UpdateChannel::Preview));
        assert_eq!(app.config.update_channel, UpdateChannel::Stable);
        assert!(app.update_channel_confirmation.is_none());

        click_label(&ctx, &mut app, wizard, UpdateChannel::Nightly.label());
        assert_eq!(app.update_channel_confirmation, Some(wizard));
        frame(&ctx, &mut app, wizard, key(Key::ArrowLeft));
        assert!(app.update_channel_confirmation.is_none());
        assert_eq!(app.onboarding_step, onboarding::OB_LAST);
        assert_eq!(app.onboarding_update_channel, Some(UpdateChannel::Preview));
        assert_eq!(app.config.update_channel, UpdateChannel::Stable);

        click_label(&ctx, &mut app, wizard, UpdateChannel::Nightly.label());
        click_label(&ctx, &mut app, wizard, "确认启用每夜版");
        assert!(app.update_channel_confirmation.is_none());
        assert_eq!(app.onboarding_update_channel, Some(UpdateChannel::Nightly));
        assert_eq!(app.config.update_channel, UpdateChannel::Stable);

        let back = onboarding::t("← 上一步", "← Back");
        click_label(&ctx, &mut app, wizard, back.as_ref());
        assert_eq!(app.onboarding_step, onboarding::OB_LAST - 1);
        assert!(app.onboarding_update_channel.is_none());
        assert_eq!(app.config.update_channel, UpdateChannel::Stable);
        assert!(app.self_update_rx.is_none());
    }

    #[test]
    fn automatic_updates_are_local_opt_in_and_complete_without_current_session_exit() {
        let path = crate::util::unique_temp_path("junimo-settings-auto", "");
        let root = crate::util::TempPathGuard::new(path);
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.config.update_channel = UpdateChannel::Stable;
        app.config.auto_check_updates = false;
        app.automatic_update = Automatic::fixture(root.path(), UpdateChannel::Stable, false);
        let frame = |app: &mut JunimoApp, events| {
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(460.0, 220.0))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    app.poll_automatic_update(ctx);
                    egui::CentralPanel::default().show(ctx, |ui| app.render_automatic_update_controls(ui));
                },
            );
            assert!(!output.viewport_output[&egui::ViewportId::ROOT].commands.contains(&egui::ViewportCommand::Close));
            assert!(!app.exit_gate.closing && app.exit_gate.pending.is_none());
            output
        };
        for lang in AppLang::all() {
            i18n::set_active_lang(lang);
            let output = frame(&mut app, vec![]);
            let label = i18n::localize_str("自动更新 JunimoBOX");
            let pos = text_position(&output, label.as_ref());
            assert!(pos.x < 460.0);
        }
        i18n::set_active_lang(AppLang::En);
        let click_control = |app: &mut JunimoApp, key: &str| {
            let output = frame(app, vec![]);
            let label = i18n::localize_str(key);
            frame(app, click(text_position(&output, label.as_ref())));
        };
        assert!(!app.automatic_update.enabled(UpdateChannel::Stable));
        click_control(&mut app, "自动更新 JunimoBOX");
        assert!(app.config.auto_check_updates);
        assert!(app.automatic_update.enabled(UpdateChannel::Stable));
        assert!(Automatic::fixture(root.path(), UpdateChannel::Stable, true).enabled(UpdateChannel::Stable));
        assert!(!Automatic::fixture(root.path(), UpdateChannel::Stable, false).enabled(UpdateChannel::Stable));
        assert!(!Automatic::fixture(root.path(), UpdateChannel::Nightly, true).enabled(UpdateChannel::Nightly));
        let (tx, rx) = mpsc::channel();
        app.automatic_update.set_test_worker(rx);
        app.self_update_downloading = true;
        tx.send(AutoStage::Progress(1, 2)).unwrap();
        frame(&mut app, vec![]);
        assert_eq!(app.self_update_progress, Some((1, 2)));
        tx.send(AutoStage::Queued).unwrap();
        frame(&mut app, vec![]);
        assert!(!app.self_update_downloading && app.ready_update_for_install.is_none());
        assert!(!app.show_auto_update_modal);
        assert_eq!(app.self_update_status, "Update ready for the next launch.");
        click_control(&mut app, "启动时自动检测更新");
        assert!(!app.config.auto_check_updates && !app.automatic_update.enabled(UpdateChannel::Stable));
        click_control(&mut app, "自动更新 JunimoBOX");
        let (tx, rx) = mpsc::channel();
        app.automatic_update.set_test_worker(rx);
        app.self_update_downloading = true;
        assert!(app.switch_update_channel(UpdateChannel::Preview, false));
        assert!(tx.send(AutoStage::Queued).is_err());
        assert!(!app.self_update_downloading);
        assert!(!app.automatic_update.enabled(UpdateChannel::Preview));
        assert!(app.switch_update_channel(UpdateChannel::Stable, false));
        assert!(!app.automatic_update.enabled(UpdateChannel::Stable));
    }

    #[test]
    fn manual_only_installs_explain_the_disabled_toggle_but_allow_checks() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.automatic_update = Automatic::default();
        app.config.auto_check_updates = false;
        let frame = |app: &mut JunimoApp, events| {
            ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(460.0, 220.0))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| app.render_automatic_update_controls(ui));
                },
            )
        };
        for lang in AppLang::all() {
            i18n::set_active_lang(lang);
            let output = frame(&mut app, vec![]);
            text_position(&output, i18n::localize_str("此安装方式需要手动更新。").as_ref());
        }
        i18n::set_active_lang(AppLang::En);
        for (label, expected) in [("自动更新 JunimoBOX", false), ("启动时自动检测更新", true)] {
            let output = frame(&mut app, vec![]);
            frame(&mut app, click(text_position(&output, i18n::localize_str(label).as_ref())));
            assert_eq!(app.config.auto_check_updates, expected);
            assert!(!app.automatic_update.enabled(app.config.update_channel));
            assert!(app.self_update_status.is_empty());
        }
    }
}
