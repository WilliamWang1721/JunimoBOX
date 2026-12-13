//! Local, one-shot shortcut picker. Keep the text field: egui 0.31 collapses
//! numpad into top-row digits and doesn't expose modifier handedness.
use super::*;
use egui::{Event, Id, Key, Modifiers};

use crate::hotkey_mapping::record;

// Second result signals an immediate commit for GMCM (text still commits on blur).
pub(in crate::app) fn editor(
    ui: &mut egui::Ui,
    id: Id,
    text: &mut String,
    list: Option<bool>,
) -> (Response, bool) {
    let state = id.with("capture");
    let armed = ui.data_mut(|d| d.remove_temp::<Option<Id>>(state).flatten());
    let width = ui.available_width().clamp(1.0, 200.0);
    ui.allocate_ui_with_layout(
        Vec2::new(width, 24.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            let chip = pixel_icon_chip_button(
                ui,
                PixelIcon::Keyboard,
                if armed.is_some() {
                    PixelBtnStyle::Green
                } else {
                    PixelBtnStyle::Gold
                },
            );
            let hint = i18n::localize_str(
                "点击录制首个快捷键。Win/Super 请手填 LeftWindows，右侧修饰键和小键盘也需手填。",
            );
            chip.widget_info(|| {
                WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), hint.as_ref())
            });
            let chip = chip.on_hover_text(hint);
            #[cfg(test)]
            ui.data_mut(|d| d.insert_temp(Id::new("hotkey_test_button"), chip.rect.center()));
            let mut recorded = false;
            let mut active = false;
            if armed == Some(chip.id) {
                let cancel = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
                if !cancel
                    && chip.has_focus()
                    && chip.enabled()
                    && ui.is_rect_visible(chip.rect)
                    && !chip.clicked_by(egui::PointerButton::Primary)
                    && !chip.clicked_elsewhere()
                {
                    let event = ui.input(|i| {
                        i.events.iter().find_map(|e| match e {
                            Event::Key {
                                key,
                                physical_key,
                                pressed: true,
                                repeat: false,
                                modifiers,
                            } => Some((physical_key.unwrap_or(*key), *modifiers)),
                            _ => None,
                        })
                    });
                    if let Some((key, mods)) = event {
                        if let Some(new) = record(text, key, mods, list) {
                            *text = new;
                            recorded = true;
                        } else {
                            active = true;
                        }
                    } else {
                        active = true;
                    }
                }
                if !active {
                    chip.surrender_focus();
                }
            } else if chip.clicked() {
                chip.request_focus();
                active = true;
            }
            if active {
                ui.data_mut(|d| d.insert_temp(state, Some(chip.id)));
                ui.memory_mut(|m| {
                    m.set_focus_lock_filter(
                        chip.id,
                        egui::EventFilter {
                            horizontal_arrows: true,
                            vertical_arrows: true,
                            escape: true,
                            tab: true,
                        },
                    )
                });
                if armed.is_none() {
                    ui.ctx().request_repaint();
                }
                let msg = if list.unwrap_or_else(|| text.contains(['+', ','])) {
                    i18n::localize_str("请按键，Esc 取消")
                } else {
                    i18n::localize_str("请按单键，Esc 取消")
                };
                ui.label(msg.as_ref());
                (chip, false)
            } else {
                let width = (ui.available_width() - 10.0).max(1.0);
                (
                    ui.add(TextEdit::singleline(text).id(id).desired_width(width)),
                    recorded,
                )
            }
        },
    )
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{CentralPanel, Context, PointerButton, RawInput};

    #[test]
    fn only_armed_editor_records_one_physical_key_and_escape_cancels() {
        let ctx = Context::default();
        let mut value = serde_json::json!({"CurrentLocationHotkey":"F5","OtherCount":1});
        let key = |key, physical_key| Event::Key {
            key,
            physical_key,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let mut frame = |events: Vec<Event>| {
            let mut t = TranslateManager::new_for_lang(i18n::AppLang::Fr);
            let _ = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    CentralPanel::default().show(ctx, |ui| {
                        ui.set_width(190.0);
                        render_config_fields(ui, &mut value, &mut t, false);
                    });
                },
            );
            value.clone()
        };
        let click = |pressed| {
            let pos = ctx
                .data(|d| d.get_temp::<egui::Pos2>(Id::new("hotkey_test_button")))
                .unwrap();
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ]
        };
        frame(vec![]);
        let orig = frame(vec![key(Key::F8, None)]);
        assert_eq!(orig["CurrentLocationHotkey"], "F5");
        frame(click(true));
        frame(click(false));
        assert!(ctx.wants_keyboard_input(), "no focus after click");
        frame(vec![]);
        assert!(ctx.wants_keyboard_input(), "no focus after redraw");
        assert_eq!(frame(vec![key(Key::Escape, None)]), orig);
        assert!(!ctx.input(|i| i.key_pressed(Key::Escape)));
        frame(click(true));
        frame(click(false));
        frame(vec![]);
        let edited = frame(vec![key(Key::A, Some(Key::Q))]);
        assert_eq!(
            edited,
            serde_json::json!({"CurrentLocationHotkey":"Q","OtherCount":1})
        );
        assert_eq!(frame(vec![key(Key::F7, None)]), edited);
    }
}
