//! Window-local Classic chrome. Never remove native decorations (resize, menus, shortcuts).
use super::{AppConfig, ExitIntent, JunimoApp, PixelIcon};
use crate::{
    i18n::tr,
    pixel_icons::paint_pixel_icon_at,
    theme::{pixel_checkbox, stardew_panel, WOOD_BAR_BG},
};
use egui::{pos2, vec2, Color32, Context, Id, Rect, Sense, ViewportBuilder, ViewportCommand};

pub(crate) fn enabled(config: &AppConfig) -> bool {
    config.onboarding_dismissed
        && config.mac_classic_titlebar
        && config.active_theme_id == crate::theme_registry::DEFAULT_THEME_ID
}

pub(crate) fn configure(builder: ViewportBuilder, config: &AppConfig) -> ViewportBuilder {
    if !enabled(config) {
        return builder;
    }
    builder
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false)
        .with_titlebar_buttons_shown(false)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Action {
    Quit,
    Minimize,
    ToggleFullscreen,
    Drag,
}

impl JunimoApp {
    pub(super) fn apply_titlebar_action(&mut self, ctx: &Context, action: Action) {
        let command = match action {
            Action::Quit => return self.request_guarded_exit(ctx, ExitIntent::Quit),
            Action::Minimize => ViewportCommand::Minimized(true),
            Action::ToggleFullscreen => {
                let Some(full) = ctx.input(|i| i.viewport().fullscreen) else {
                    return;
                };
                ViewportCommand::Fullscreen(!full)
            }
            Action::Drag => ViewportCommand::StartDrag,
        };
        ctx.send_viewport_cmd(command);
    }

    pub(super) fn mac_titlebar_options(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            let mut changed = pixel_checkbox(
                ui,
                &mut self.config.mac_classic_titlebar,
                tr(
                    "经典主题使用自定义标题栏（下次启动生效）",
                    "經典主題使用自訂標題列（下次啟動生效）",
                    "Classic custom title bar (next launch)",
                ),
            )
            .changed();
            if self.config.mac_classic_titlebar {
                changed |= pixel_checkbox(
                    ui,
                    &mut self.config.mac_titlebar_reduce_motion,
                    tr(
                        "减少标题栏动画",
                        "減少標題列動畫",
                        "Reduce title bar motion",
                    ),
                )
                .changed();
            }
            if changed {
                self.config.save();
            }
        });
    }
}

const HEIGHT: f32 = 34.;
const STEP: f32 = 24.;
fn reveal(hover: bool, focused: bool, pressed: bool) -> bool {
    hover || focused || pressed
}

pub(super) fn strip(ctx: &Context, reduced: bool) -> Option<Action> {
    let size = vec2(174., HEIGHT);
    egui::Area::new(Id::new("mac-classic-title"))
        .fixed_pos(pos2(4., 5.))
        .order(egui::Order::Foreground)
        .default_size(size)
        .movable(false)
        .fade_in(false)
        .sense(Sense::hover())
        .show(ctx, |ui| {
            ctx.move_to_top(ui.layer_id());
            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(r, 4., WOOD_BAR_BG);
            let left = Rect::from_min_size(r.min, vec2(88., HEIGHT));
            let mut drag_rect = r.shrink(4.);
            drag_rect.min.x = left.right();
            let drag = ui.interact(drag_rect, Id::new("mac-drag"), Sense::drag());
            let mut action = (drag.drag_started_by(egui::PointerButton::Primary)
                && !ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)))
            .then_some(Action::Drag);
            let controls = [
                (
                    Action::Quit,
                    Color32::from_rgb(255, 102, 95),
                    "×",
                    tr("关闭窗口", "關閉視窗", "Close window"),
                ),
                (
                    Action::Minimize,
                    Color32::from_rgb(255, 196, 65),
                    "−",
                    tr("最小化", "最小化", "Minimize"),
                ),
                (
                    Action::ToggleFullscreen,
                    Color32::from_rgb(49, 210, 95),
                    if ctx.input(|i| i.viewport().fullscreen.unwrap_or(false)) {
                        "−"
                    } else {
                        "+"
                    },
                    tr("切换全屏", "切換全螢幕", "Toggle full screen"),
                ),
            ];
            let responses = [0, 1, 2].map(|idx| {
                let center = pos2(r.left() + 20. + idx as f32 * STEP, r.center().y);
                ui.interact(
                    Rect::from_center_size(center, vec2(22., 22.)),
                    Id::new(("mac-control", idx)),
                    Sense::click(),
                )
            });
            let show = reveal(
                ui.rect_contains_pointer(left),
                responses.iter().any(|x| x.has_focus()),
                responses.iter().any(|x| x.is_pointer_button_down_on()),
            );
            let duration = if reduced {
                0.
            } else {
                ui.style().animation_time.clamp(0., 0.14)
            };
            let progress = if duration == 0. {
                if show {
                    1.
                } else {
                    0.
                }
            } else {
                ctx.animate_bool_with_time(Id::new("mac-reveal"), show, duration)
            };
            let t = progress * progress * (3. - 2. * progress);
            let x = r.left() + 12. + 74. * t;
            paint_pixel_icon_at(
                ui.painter(),
                PixelIcon::Junimo,
                pos2(x, r.center().y - 10.),
                2.,
            );
            ui.painter().text(
                pos2(x + 26., r.center().y),
                egui::Align2::LEFT_CENTER,
                "JunimoBOX",
                egui::FontId::proportional(14.),
                Color32::from_rgb(255, 224, 164).gamma_multiply(1. - t),
            );
            for (response, (kind, color, symbol, label)) in responses.into_iter().zip(controls) {
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label)
                });
                let center = response.rect.center();
                // A press on the resting logo must never turn into a close on release.
                let visible = center.x + 9. < x;
                let armed = ctx.data_mut(|d| {
                    let id = response.id.with("mac-visible");
                    let previous = d.get_temp::<bool>(id).unwrap_or(false);
                    if !response.is_pointer_button_down_on() {
                        d.insert_temp(id, visible);
                    }
                    previous
                });
                if visible {
                    ui.painter().circle_filled(center, 7., color);
                    ui.painter().text(
                        center,
                        egui::Align2::CENTER_CENTER,
                        symbol,
                        egui::FontId::proportional(12.),
                        Color32::BLACK,
                    );
                    if response.has_focus() || response.hovered() {
                        ui.painter().circle_stroke(center, 9., (1., Color32::WHITE));
                    }
                    if response.clicked()
                        && (armed || !response.clicked_by(egui::PointerButton::Primary))
                    {
                        action = Some(kind);
                    }
                    response.on_hover_text(label);
                }
            }
            action
        })
        .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classic_opt_in_keeps_native_resize_and_no_forced_fullscreen() {
        let mut cfg: AppConfig = serde_json::from_str("{}").unwrap();
        let original = ViewportBuilder::default().with_title("JunimoBOX");
        assert_eq!(configure(original.clone(), &cfg), original);
        cfg.mac_classic_titlebar = true;
        assert_eq!(configure(original.clone(), &cfg), original);
        cfg.onboarding_dismissed = true;
        let custom = configure(original.clone(), &cfg);
        assert_eq!(custom.fullsize_content_view, Some(true));
        assert_eq!(custom.titlebar_buttons_shown, Some(false));
        assert_eq!(custom.decorations, None);
        assert_eq!(custom.fullscreen, None);
        cfg.active_theme_id = "other".into();
        assert_eq!(configure(original.clone(), &cfg), original);
    }

    #[test]
    fn egui_hover_keyboard_and_click_targets_keep_content_stationary() {
        assert!(!reveal(false, false, false));
        assert!(reveal(false, true, false));
        assert!(reveal(false, false, true));
        let ctx = Context::default();
        let frame = |events: Vec<egui::Event>| {
            let mut action = None;
            let _ = ctx.run(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(860., 580.))),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    action = strip(ctx, true);
                    assert_eq!(ctx.available_rect().top(), 0.);
                },
            );
            action
        };
        assert_eq!(frame(vec![]), None);
        let pos = pos2(24., 22.);
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        assert_eq!(
            frame(vec![egui::Event::PointerMoved(pos), press(true)]),
            None
        );
        assert_eq!(frame(vec![press(false)]), None);
        assert_eq!(frame(vec![egui::Event::PointerGone]), None);
        for (x, expected) in [
            (20., Action::Quit),
            (44., Action::Minimize),
            (68., Action::ToggleFullscreen),
        ] {
            let pos = pos2(x + 4., 22.);
            let press = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            assert_eq!(frame(vec![egui::Event::PointerMoved(pos)]), None);
            assert_eq!(frame(vec![press(true)]), None);
            assert_eq!(frame(vec![press(false)]), Some(expected));
            assert_eq!(frame(vec![egui::Event::PointerGone]), None);
        }
    }
}

#[cfg(test)]
#[cfg(unix)]
#[test]
fn mac_close_respects_game_and_fullscreen_is_reversible() {
    let ctx = Context::default();
    let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.smapi_proc = Some(super::SmapiProcess::spawn_test_child().unwrap());
    let output = ctx.run(Default::default(), |ctx| {
        app.apply_titlebar_action(ctx, Action::Quit)
    });
    app.stop_embedded_smapi();
    assert_eq!(app.exit_gate.pending, Some(ExitIntent::Quit));
    assert!(!output.viewport_output[&egui::ViewportId::ROOT]
        .commands
        .contains(&ViewportCommand::Close));
    for full in [false, true] {
        let mut input = egui::RawInput::default();
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .fullscreen = Some(full);
        let output = ctx.run(input, |ctx| {
            app.apply_titlebar_action(ctx, Action::ToggleFullscreen);
            app.apply_titlebar_action(ctx, Action::Minimize);
            egui::CentralPanel::default().show(ctx, |ui| app.mac_titlebar_options(ui));
        });
        let cmds = &output.viewport_output[&egui::ViewportId::ROOT].commands;
        assert!(cmds.contains(&ViewportCommand::Fullscreen(!full)));
        assert!(cmds.contains(&ViewportCommand::Minimized(true)));
    }
}

#[cfg(test)]
#[test]
fn reopened_onboarding_does_not_swallow_chrome_after_theme_selection() {
    let ctx = Context::default();
    let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
    app.config.onboarding_dismissed = true;
    app.config.mac_classic_titlebar = true;
    app.config.active_theme_id = crate::theme_registry::DEFAULT_THEME_ID.into();
    let current_window = enabled(&app.config);
    app.config.active_theme_id = "other".into();
    assert!(!enabled(&app.config));
    app.show_onboarding = true;
    let mut frame = |events: Vec<egui::Event>| {
        let mut action = None;
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0., 0.), vec2(1120., 760.))),
            events,
            ..Default::default()
        };
        input
            .viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .fullscreen = Some(true);
        let _ = ctx.run(input, |ctx| {
            app.render_onboarding_overlay(ctx);
            if current_window {
                action = strip(ctx, true);
            }
        });
        action
    };
    let pos = pos2(48., 22.);
    for _ in 0..3 {
        assert_eq!(frame(vec![egui::Event::PointerMoved(pos)]), None);
    }
    assert_eq!(
        ctx.layer_id_at(pos).unwrap().id,
        Id::new("mac-classic-title")
    );
    let press = |pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    assert_eq!(frame(vec![press(true)]), None);
    assert_eq!(frame(vec![press(false)]), Some(Action::Minimize));
    ctx.memory_mut(|m| m.request_focus(Id::new(("mac-control", 2))));
    assert_eq!(frame(vec![egui::Event::PointerGone]), None);
    assert_eq!(
        frame(vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default()
        }]),
        Some(Action::ToggleFullscreen)
    );
}
