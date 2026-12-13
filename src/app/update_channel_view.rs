//! One updater channel selector for Settings and the fullscreen first-run wizard.

use super::*;
use crate::theme::{classic_modal, ClassicModalSpec};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum UpdateChannelSurface {
    Settings,
    Onboarding,
}

impl JunimoApp {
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
        let enabled = !self.self_update_downloading && self.update_channel_confirmation.is_none();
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
        if self.self_update_downloading || self.config.update_channel == channel {
            return false;
        }
        self.self_update_rx = None;
        self.self_update_available = None;
        self.self_update_progress = None;
        self.pending_auto_update_modal = None;
        self.show_auto_update_modal = false;
        self.self_update_status.clear();
        self.config.update_channel = channel;
        self.config.save();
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
        if self.self_update_downloading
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
}
