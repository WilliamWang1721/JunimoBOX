//! Anchored Classic command list. Callers own visibility and action dispatch.
use super::*;
use egui::{Id, Key, Response, Ui};

pub(super) struct Entry<A> {
    pub action: A,
    pub label: String,
    pub selected: bool,
    pub enabled: bool,
    pub divider: bool,
    pub destructive: bool,
}

impl<A> Entry<A> {
    pub fn new(action: A, label: String) -> Self {
        Self {
            action,
            label,
            selected: false,
            enabled: true,
            divider: false,
            destructive: false,
        }
    }
}

pub(super) fn show<A: Copy + std::hash::Hash>(
    ui: &mut Ui,
    id: Id,
    trigger: &Response,
    entries: &[Entry<A>],
) -> Option<A> {
    let opening = trigger.clicked();
    if opening {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    if !ui.memory(|m| m.is_popup_open(id)) {
        return None;
    }

    let row_id = |item: &Entry<A>| id.with(item.action);
    // egui 0.31 also performs spatial arrow navigation *after* the UI pass.
    // Restore the intended row before handling the next event, even if that
    // event is Enter with no idle frame between rapid key presses.
    let pending = id.with("keyboard-row");
    let restore = ui.data_mut(|d| {
        let row = d.get_temp::<Id>(pending);
        d.remove::<Id>(pending);
        row
    });
    if let Some(row) = restore.filter(|_| !opening) {
        ui.memory_mut(|m| m.request_focus(row));
    }
    let focused = ui.memory(|m| m.focused());
    let enabled: Vec<_> = entries.iter().filter(|e| e.enabled).map(row_id).collect();
    let n = enabled.len();
    let current = enabled.iter().position(|id| Some(*id) == focused);
    let key = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
    if key(Key::Escape) {
        ui.memory_mut(|m| m.close_popup());
        trigger.request_focus();
        return None;
    }
    let mut arrow = false;
    let target = if n == 0 {
        None
    } else if opening || key(Key::Home) {
        Some(0)
    } else if key(Key::End) {
        Some(n - 1)
    } else if key(Key::ArrowDown) {
        arrow = true;
        Some(current.map_or(0, |i| (i + 1) % n))
    } else if key(Key::ArrowUp) {
        arrow = true;
        Some(current.map_or(n - 1, |i| (i + n - 1) % n))
    } else {
        None
    };
    let target = target.map(|i| enabled[i]);
    let screen = ui.ctx().screen_rect();
    let below = screen.bottom() - trigger.rect.bottom();
    let above = trigger.rect.top() - screen.top();
    let (side, room) = if below < 400.0 && above > below {
        (egui::AboveOrBelow::Above, above)
    } else {
        (egui::AboveOrBelow::Below, below)
    };

    // Keep egui's popup tracking, edge constraints and click-away behavior,
    // but draw the same timber bevel and paper as the Classic panels.
    let mut anchor = ui.new_child(egui::UiBuilder::new().max_rect(trigger.rect));
    let style = anchor.style_mut();
    style.spacing.menu_margin = egui::Margin::same(10);
    style.visuals.window_stroke = egui::Stroke::NONE;
    style.visuals.window_fill = egui::Color32::TRANSPARENT;
    let mut picked = None;
    egui::popup::popup_above_or_below_widget(
        &anchor,
        id,
        trigger,
        side,
        egui::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.set_width((screen.width() - 32.0).clamp(40.0, 264.0));
            ui.spacing_mut().item_spacing.y = 2.0;
            let background = ui.painter().add(egui::Shape::Noop);
            egui::ScrollArea::vertical()
                .id_salt(id)
                .auto_shrink([false, true])
                .max_height((room - 26.0).clamp(24.0, 396.0))
                .show(ui, |ui| {
                    for item in entries {
                        if item.divider {
                            let (_, r) = ui.allocate_space(Vec2::new(ui.available_width(), 7.0));
                            let line = r.shrink2(Vec2::new(6.0, 3.0));
                            ui.painter().rect_filled(line, 0.0, WOOD_DARK);
                            ui.painter()
                                .rect_filled(line.translate(Vec2::Y), 0.0, PARCHMENT_HI);
                        }
                        let width = ui.available_width();
                        let ink = if !item.enabled {
                            INK_MUTED
                        } else if item.destructive {
                            BERRY_LO
                        } else {
                            INK_PRIMARY
                        };
                        let galley = ui.painter().layout(
                            item.label.clone(),
                            egui::FontId::proportional(14.0),
                            ink,
                            (width - 36.0).max(1.0),
                        );
                        let (_, rect) =
                            ui.allocate_space(Vec2::new(width, (galley.size().y + 10.0).max(29.0)));
                        let rid = row_id(item);
                        let sense = if item.enabled {
                            egui::Sense::click()
                        } else {
                            egui::Sense::hover()
                        };
                        let row = ui.interact(rect, rid, sense);
                        row.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::SelectableLabel,
                                item.enabled,
                                item.selected,
                                &item.label,
                            )
                        });
                        if target == Some(rid) {
                            row.request_focus();
                            row.scroll_to_me(None);
                        }
                        if item.enabled && row.clicked() {
                            picked = Some(item.action);
                        }
                        let hot = item.enabled && (row.hovered() || row.has_focus());
                        let paint = ui.painter();
                        if hot || item.selected {
                            let fill = if hot { HONEY_SOFT } else { JUNIMO_SOFT };
                            let mut shapes = PixelShapes::new();
                            pixel_box(
                                &mut shapes,
                                rect,
                                fill,
                                if hot { WOOD_SHADOW } else { JUNIMO_LO },
                                if row.has_focus() { 2.0 } else { 1.0 },
                                3.0,
                            );
                            shapes.paint(paint);
                        }
                        let center = egui::pos2(rect.left() + 13.0, rect.center().y);
                        if item.selected {
                            paint_pixel_check(paint, center, 13.0, JUNIMO_LO);
                        } else if hot {
                            for i in 0..3 {
                                let x = (i as f32 - 1.0) * 2.0;
                                paint.rect_filled(
                                    egui::Rect::from_center_size(
                                        center + Vec2::new(x, 0.0),
                                        Vec2::new(2.0, 6.0 - 2.0 * x),
                                    ),
                                    0.0,
                                    WOOD_SHADOW,
                                );
                            }
                        }
                        paint.galley(
                            egui::pos2(rect.left() + 26.0, rect.center().y - galley.size().y / 2.0),
                            galley,
                            ink,
                        );
                        if item.enabled {
                            row.on_hover_cursor(egui::CursorIcon::PointingHand);
                        }
                    }
                });
            let mut shapes = PixelShapes::new();
            wood_frame(&mut shapes, ui.min_rect().expand(10.0), CREAM_CARD);
            ui.painter().set(background, shapes.into_shape());
        },
    );
    if arrow && picked.is_none() {
        if let Some(row) = target {
            ui.memory_mut(|m| m.surrender_focus(row));
            ui.data_mut(|d| d.insert_temp(pending, row));
            ui.ctx().request_repaint();
        }
    }
    if picked.is_some() {
        ui.memory_mut(|m| m.close_popup());
        trigger.request_focus();
    }
    picked
}
