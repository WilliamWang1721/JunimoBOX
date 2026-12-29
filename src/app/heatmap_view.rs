//! The keyboard selects a cap, never a command. Mutations require an explicit
//! action on one exact binding; merely opening or escaping this view is inert.
use super::*;
use crate::keybinds::{Commit, KeybindOwnerKind, Overlap, Slot};

const SUPER: &str = if cfg!(target_os = "macos") {
    "CMD"
} else {
    "WIN"
};
const ROWS: &[&[&str]] = &[
    &[
        "ESC", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12",
    ],
    &["`", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
    &["TAB", "Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"],
    &["A", "S", "D", "F", "G", "H", "J", "K", "L", "ENTER"],
    &[
        "SHIFT", "Z", "X", "C", "V", "B", "N", "M", "CTRL", SUPER, "ALT", "SPACE",
    ],
];

fn leave_details(ui: &mut egui::Ui, selected: &mut Option<String>, search: &mut String) {
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
        *selected = None;
        search.clear();
    }
}

fn keyboard(ui: &mut egui::Ui, map: &Heatmap, selected: &mut Option<String>) {
    let mut buttons = Vec::new();
    let mut target = None;
    let width = ((ui.available_width() - 48.) / 13.).clamp(24., 46.);
    for (r, row) in ROWS.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            for (c, &cap) in row.iter().enumerate() {
                let slots = map.caps.get(cap).map(Vec::as_slice).unwrap_or_default();
                let count = slots.len();
                let (bg, fg) = match map.overlap(cap) {
                    Overlap::Exact => (BERRY_WARN, Color32::WHITE),
                    Overlap::Component => (GOLD_COIN, WOOD_DARK),
                    Overlap::None if count == 0 => (CREAM_CARD, INK_MUTED),
                    Overlap::None if map.rows[slots[0].row].kind == KeybindOwnerKind::Mod => {
                        (JUNIMO_GREEN, Color32::WHITE)
                    }
                    Overlap::None => (HONEY_SOFT, WOOD_DARK),
                };
                let label = if count == 0 {
                    cap.to_owned()
                } else {
                    format!("{cap}\n({count})")
                };
                let w = match cap {
                    "SPACE" => width * 1.7,
                    "SHIFT" | "ENTER" | "CTRL" => width * 1.3,
                    _ => width,
                };
                let resp = ui
                    .add_sized(
                        Vec2::new(w, 42.),
                        egui::Button::new(RichText::new(label).size(11.).strong().color(fg))
                            .fill(bg)
                            .stroke(Stroke::new(
                                if selected.as_deref() == Some(cap) {
                                    3.
                                } else {
                                    1_f32
                                },
                                WOOD_BORDER,
                            )),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand);
                if resp.clicked() {
                    resp.request_focus();
                    *selected = Some(cap.into());
                }
                if resp.has_focus() {
                    ui.memory_mut(|m| {
                        m.set_focus_lock_filter(
                            resp.id,
                            egui::EventFilter {
                                horizontal_arrows: true,
                                vertical_arrows: true,
                                escape: true,
                                tab: false,
                            },
                        )
                    });
                    ui.painter().rect_stroke(
                        resp.rect.expand(1.),
                        3.,
                        Stroke::new(3_f32, INK_PRIMARY),
                        egui::StrokeKind::Inside,
                    );
                    target = ui.input_mut(|input| {
                        for (key, row, col) in [
                            (Key::ArrowLeft, r, c.saturating_sub(1)),
                            (Key::ArrowRight, r, c + 1),
                            (Key::ArrowUp, r.saturating_sub(1), c),
                            (Key::ArrowDown, (r + 1).min(ROWS.len() - 1), c),
                        ] {
                            if input.consume_key(egui::Modifiers::NONE, key) {
                                return Some(ROWS[row][col.min(ROWS[row].len() - 1)]);
                            }
                        }
                        None
                    });
                }
                buttons.push((cap, resp));
            }
        });
        ui.add_space(4.);
    }
    if let Some((_, response)) = buttons.iter().find(|(cap, _)| Some(*cap) == target) {
        response.request_focus();
        response.scroll_to_me(None);
    }
}

enum Intent {
    Open(String),
    Change(Slot, bool),
}

impl JunimoApp {
    pub(super) fn render_keybinds_heatmap_view(&mut self, ui: &mut egui::Ui) {
        let blocked = self.has_blocking_dialog() || self.command_palette.open;
        page_header_banner(
            ui,
            PixelIcon::Keyboard,
            "全站与 Mod 快捷键热力图",
            |ui| {
                if pixel_button(ui, "重新扫描快捷键", PixelBtnStyle::Gold).clicked() {
                    self.keybind_map.clear();
                }
            },
        );
        if self.keybind_map.timed_out() {
            self.set_status(i18n::localize_str("未确认更改，请刷新后重试。"), true);
        }
        self.keybind_map
            .set_live_photo_hotkey(&self.config.live_photo_hotkey);
        if self.keybind_map.ensure(&self.mods) && self.gmcm_connected {
            self.companion.request_gmcm_mods();
        }
        let mut set_lp_hotkey: Option<String> = None;
        let mut intent = None;
        let protected = self.profiles.is_active_protected();
        let live_ok = self.companion.connected
            && self.companion.handshake.is_healthy_for_current()
            && self.companion.handshake.supports("gmcm")
            && self.gmcm_connected
            && self.keybind_map.fresh_live();
        let running = self.smapi_proc.is_some()
            || self.companion.connected
            || self.smapi_proc_second.is_some();
        let map = &mut self.keybind_map;
        if !blocked {
            leave_details(ui, &mut self.selected_keybind_cap, &mut map.search);
        }
        ui.add_enabled_ui(!blocked, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_badge(ui, "系统/原版占用", HONEY_SOFT, WOOD_DARK);
                        pixel_badge(ui, "单 Mod 占用", JUNIMO_SOFT, JUNIMO_LO);
                        pixel_badge(ui, "共用按键", GOLD_COIN, WOOD_DARK);
                        pixel_badge(ui, "同一组合，可能冲突", BERRY_WARN, Color32::WHITE);
                    });
                    ui.add_space(6.);
                    egui::ScrollArea::horizontal()
                        .id_salt("heatmap-keys")
                        .show(ui, |ui| keyboard(ui, map, &mut self.selected_keybind_cap));
                    ui.weak(i18n::localize_str("Tab / 方向键选择，Enter 查看，Esc 返回").as_ref());
                });
                let Some(cap) = self.selected_keybind_cap.as_deref() else {
                    return;
                };
                let Some(button) = crate::hotkey_mapping::cap_button(cap) else {
                    return;
                };
                let waiting = map.pending();
                if waiting {
                    ui.weak(i18n::localize_str("等待游戏确认…").as_ref());
                }
                if protected {
                    ui.weak(i18n::localize_str("受保护只读配置").as_ref());
                }
                let slots = map.caps.get(cap).cloned().unwrap_or_default();
                ui.add_space(5.);
                let lp_current = self.config.live_photo_hotkey.clone();
                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_bold_label(
                            ui,
                            &format!("{cap} · {}", i18n::localize_str("按键占用与冲突")),
                            15.,
                            INK_PRIMARY,
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if lp_current.eq_ignore_ascii_case(button) {
                                pixel_badge(ui, "● 当前 Live Photo 快捷键", JUNIMO_SOFT, JUNIMO_LO);
                            } else if pixel_chip_button(
                                ui,
                                &format!("设为 Live Photo 快捷键 ({button})"),
                                PixelBtnStyle::Gold,
                            )
                            .clicked()
                            {
                                set_lp_hotkey = Some(button.to_string());
                            }
                        });
                    });
                    if slots.is_empty() {
                        ui.weak(i18n::localize_str("未发现已启用的绑定").as_ref());
                    }
                    for &slot in &slots {
                        let row = &map.rows[slot.row];
                        ui.push_id(
                            (cap, slot.row, slot.alt, &row.dir, &row.action, &row.key),
                            |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.strong(&row.owner);
                                    if row.kind == KeybindOwnerKind::Mod && row.owner != row.dir {
                                        ui.weak(&row.dir);
                                    }
                                    ui.label(i18n::localize_str(&row.action).as_ref());
                                    ui.monospace(row.chord(slot.alt));
                                    if row.kind == KeybindOwnerKind::Mod {
                                        if pixel_chip_button(ui, "设置", PixelBtnStyle::Parchment)
                                            .clicked()
                                        {
                                            intent = Some(Intent::Open(row.dir.clone()));
                                        }
                                        let writable = !protected
                                            && !waiting
                                            && if row.live() { live_ok } else { !running };
                                        if writable && map.change(slot, cap, true).is_some() {
                                            if pixel_chip_button(
                                                ui,
                                                "解除此绑定",
                                                PixelBtnStyle::Gold,
                                            )
                                            .clicked()
                                            {
                                                intent = Some(Intent::Change(slot, true));
                                            }
                                        } else if !waiting && !protected {
                                            ui.weak(i18n::localize_str("请在设置中编辑").as_ref());
                                        }
                                    }
                                })
                            },
                        );
                    }
                });
                if protected || waiting {
                    return;
                }
                stardew_panel(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        pixel_bold_label(
                            ui,
                            &format!("{} · {button}", i18n::localize_str("分配给模组操作")),
                            15.,
                            INK_PRIMARY,
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut map.search)
                                .desired_width(155.)
                                .hint_text(i18n::localize_str("搜索").as_ref()),
                        );
                    });
                    let filter = map.search.trim().to_lowercase();
                    let mut choices = Vec::new();
                    for (index, row) in map
                        .rows
                        .iter()
                        .enumerate()
                        .filter(|(_, e)| e.kind == KeybindOwnerKind::Mod)
                    {
                        if !filter.is_empty()
                            && !format!("{} {} {}", row.owner, row.dir, row.action)
                                .to_lowercase()
                                .contains(&filter)
                        {
                            continue;
                        }
                        for (alt, _) in row.key.split(',').enumerate() {
                            let slot = Slot { row: index, alt };
                            if slots.contains(&slot) {
                                continue;
                            }
                            choices.push(slot);
                        }
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("heatmap-actions")
                        .max_height(210.)
                        .show_rows(ui, 32., choices.len(), |ui, range| {
                            for &slot in &choices[range] {
                                let row = &map.rows[slot.row];
                                let writable = (if row.live() { live_ok } else { !running })
                                    && map.change(slot, cap, false).is_some();
                                ui.push_id(
                                    (cap, slot.row, slot.alt, &row.dir, &row.action, &row.key),
                                    |ui| {
                                        ui.horizontal(|ui| {
                                            let before = row.chord(slot.alt);
                                            let before =
                                                if before.is_empty() { "—" } else { before };
                                            if writable {
                                                if pixel_chip_button(
                                                    ui,
                                                    &format!("{before} → {button}"),
                                                    PixelBtnStyle::Green,
                                                )
                                                .clicked()
                                                {
                                                    intent = Some(Intent::Change(slot, false));
                                                }
                                            } else if pixel_chip_button(
                                                ui,
                                                "请在设置中编辑",
                                                PixelBtnStyle::Parchment,
                                            )
                                            .clicked()
                                            {
                                                intent = Some(Intent::Open(row.dir.clone()));
                                            }
                                            let text = format!(
                                                "{} · {} · {}",
                                                row.owner, row.action, row.dir
                                            );
                                            ui.add(egui::Label::new(&text).truncate())
                                                .on_hover_text(text);
                                        })
                                    },
                                );
                            }
                        });
                });
            });
        });
        if blocked {
            return;
        }
        if let Some(new_key) = set_lp_hotkey {
            self.config.live_photo_hotkey = new_key.clone();
            self.config.save();
            self.keybind_map.set_live_photo_hotkey(&new_key);
            self.sync_live_photo_config_to_companion();
            self.set_status(
                format!("已将 Live Photo 快捷键设为 {new_key}（单击倒计时 / 双击立即录制）"),
                false,
            );
        }
        match intent {
            Some(Intent::Open(dir)) => self.open_unified_mod_settings(&dir),
            Some(Intent::Change(slot, remove)) if !protected => {
                let Some(cap) = self.selected_keybind_cap.as_deref() else {
                    return;
                };
                let is_live = self.keybind_map.rows[slot.row].live();
                let result = if is_live && !live_ok {
                    None
                } else {
                    let busy = !is_live && (running || self.is_game_running_any());
                    self.keybind_map
                        .commit(slot, cap, remove, &self.mods, &self.library_dir, busy)
                };
                match result {
                    Some(Commit::Live(mid, field, value)) => {
                        self.companion
                            .set_gmcm_option(mid, field, Value::String(value));
                        self.companion.request_gmcm_mods();
                    }
                    Some(Commit::Saved) => {
                        ui.ctx().request_repaint();
                    }
                    None => {
                        self.keybind_map.clear();
                        self.set_status(i18n::localize_str("未确认更改，请刷新后重试。"), true);
                    }
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Modifiers, RawInput};

    #[test]
    fn heatmap_tab_arrows_enter_and_escape_only_select() {
        let ctx = Context::default();
        let mut map = Heatmap::default();
        map.ensure(&[]);
        let mut selected = None;
        let mut frame = |event: Option<Key>| {
            let events = event
                .into_iter()
                .map(|key| Event::Key {
                    key,
                    physical_key: Some(key),
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                })
                .collect();
            let _ = ctx.run(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        leave_details(ui, &mut selected, &mut map.search);
                        keyboard(ui, &map, &mut selected);
                    });
                },
            );
            selected.clone()
        };
        frame(None);
        assert!(frame(Some(Key::Tab)).is_none());
        frame(None);
        assert!(frame(Some(Key::ArrowRight)).is_none());
        frame(None);
        assert_eq!(frame(Some(Key::Enter)).as_deref(), Some("F1"));
        assert!(frame(Some(Key::Escape)).is_none());
        assert!(!map.pending());
    }
}
