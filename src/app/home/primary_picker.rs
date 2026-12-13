//! The draft game is local to the dialog: only an explicit save click commits a pair.
use super::*;
use crate::i18n::localize_str;
use crate::primary_save::{PrimaryGame, PrimarySaveEntry};
use crate::theme::{classic_modal, pixel_icon_text_chip_button, ClassicModalSpec};
use std::path::{Path, PathBuf};

#[derive(Clone, Default)]
struct Draft {
    game: Option<PathBuf>,
    failed: bool,
}

#[derive(Default)]
struct Choice {
    refresh: bool,
    save: Option<(PathBuf, PrimarySaveEntry)>,
}

fn save_name(save: &PrimarySaveEntry) -> String {
    let player = save.player_name.trim();
    let farm = save.farm_name.trim();
    match (player.is_empty(), farm.is_empty()) {
        (true, true) => save.save_folder.clone(),
        (true, false) => farm.to_owned(),
        (false, true) => player.to_owned(),
        _ => format!("{player} · {farm}"),
    }
}

fn primary_chip(
    ui: &mut egui::Ui,
    selected: Option<&PrimarySaveEntry>,
    width: f32,
) -> egui::Response {
    let title = localize_str("主存档");
    let label = match selected {
        Some(save) => format!("{title} · {}", save_name(save)),
        None => title.into_owned(),
    };
    let style = if selected.is_some() {
        PixelBtnStyle::Green
    } else {
        PixelBtnStyle::Gold
    };
    let button = pixel_icon_text_chip_button(ui, PixelIcon::SaveBox, &label, style, width);
    button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &label));
    button.on_hover_text(label)
}

fn choice_row(ui: &mut egui::Ui, name: &str, path: &Path, selected: bool) -> bool {
    let bg = if selected { JUNIMO_SOFT } else { CREAM_CARD };
    let border = if selected { JUNIMO_GREEN } else { WOOD_BORDER };
    let raw_path = path.to_string_lossy();
    let display = raw_path
        .strip_prefix(r"\\?\UNC\")
        .map(|tail| format!(r"\\{tail}"))
        .unwrap_or_else(|| {
            raw_path
                .strip_prefix(r"\\?\")
                .unwrap_or(&raw_path)
                .to_owned()
        });
    let row = egui::Frame::new()
        .inner_margin(egui::Margin::symmetric(10, 6))
        .fill(bg)
        .stroke(egui::Stroke::new(1.5_f32, border))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.add(egui::Label::new(RichText::new(name).color(INK_PRIMARY).strong()).wrap());
            ui.add(egui::Label::new(RichText::new(display).color(INK_MUTED).size(12.0)).wrap());
        })
        .response
        .interact(egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    row.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, selected, name));
    if row.hovered() || row.has_focus() {
        ui.painter().rect_stroke(
            row.rect,
            0.0,
            egui::Stroke::new(2.0_f32, JUNIMO_GREEN),
            egui::StrokeKind::Inside,
        );
    }
    row.clicked()
}

fn picker(
    ctx: &egui::Context,
    draft: &mut Draft,
    games: &[PrimaryGame],
    saves: &[PrimarySaveEntry],
    current: Option<(&Path, &PrimarySaveEntry)>,
    scanning: bool,
) -> (bool, Choice) {
    let mut choice = Choice::default();
    let closed = classic_modal(
        ctx,
        Id::new("home_primary_picker"),
        ClassicModalSpec {
            title: &localize_str("主存档"),
            subtitle: None,
            icon: PixelIcon::SaveBox,
            width: 540.0,
            body_height: 480.0,
        },
        |ui| {
            ui.horizontal_wrapped(|ui| {
                pixel_bold_label(ui, &localize_str("游戏目录"), 14.0, INK_PRIMARY);
                if scanning {
                    ui.label(i18n::localize_str("扫描中…"));
                } else {
                    choice.refresh =
                        pixel_chip_button(ui, "重新扫描存档", PixelBtnStyle::Parchment).clicked();
                }
            });
            if draft.failed {
                ui.colored_label(BERRY_WARN, localize_str("主存档不可用"));
            }
            if games.is_empty() {
                if !scanning {
                    ui.label(i18n::localize_str("请先添加星露谷游戏目录"));
                }
                return;
            }
            // A save directory may be shared by multiple game installations.
            if games.len() == 1 {
                draft.game = Some(games[0].game_dir.clone());
            }
            for game in games {
                if choice_row(
                    ui,
                    &game.name,
                    &game.game_dir,
                    draft.game.as_ref() == Some(&game.game_dir),
                ) {
                    draft.game = Some(game.game_dir.clone());
                }
            }
            ui.add_space(6.0);
            pixel_bold_label(ui, "选择存档", 14.0, INK_PRIMARY);
            if saves.is_empty() && !scanning {
                ui.label(localize_str("未找到存档，请检查设置中的存档目录。"));
            }
            let game = draft
                .game
                .as_ref()
                .filter(|g| games.iter().any(|candidate| candidate.game_dir == **g));
            if game.is_none() && !saves.is_empty() {
                ui.label(localize_str("请先选择游戏目录"));
            }
            ui.add_enabled_ui(game.is_some() && !scanning && !choice.refresh, |ui| {
                for save in saves {
                    let selected = current.is_some_and(|(dir, entry)| {
                        game.map(PathBuf::as_path) == Some(dir) && entry == save
                    });
                    if choice_row(
                        ui,
                        &save_name(save),
                        &save.saves_root.join(&save.save_folder),
                        selected,
                    ) {
                        choice.save = game.map(|dir| (dir.clone(), save.clone()));
                    }
                }
            });
        },
    );
    (closed, choice)
}

impl JunimoApp {
    pub(super) fn home_primary_action(&mut self, ui: &mut egui::Ui, width: f32) {
        let id = Id::new("home_primary_draft");
        let ctx = ui.ctx().clone();
        let clicked = primary_chip(ui, self.selected_primary_save(), width).clicked();
        let draft = if clicked {
            Some(Draft {
                game: self
                    .config
                    .primary_save
                    .as_ref()
                    .map(|s| s.game_dir.clone())
                    .or_else(|| self.primary_active_game_dir().map(Path::to_owned)),
                failed: false,
            })
        } else {
            ctx.data(|d| d.get_temp::<Draft>(id))
        };
        let Some(mut draft) = draft else { return };
        let current = self.config.primary_save.as_ref().and_then(|s| {
            self.selected_primary_save()
                .map(|entry| (s.game_dir.as_path(), entry))
        });
        let (closed, choice) = picker(
            &ctx,
            &mut draft,
            self.primary_games(),
            self.primary_save_candidates(),
            current,
            self.primary_scanning(),
        );
        let mut dismiss = closed;
        if !closed {
            if let Some((game, save)) = choice.save {
                dismiss = self.set_primary_save(&game, &save);
                draft.failed = !dismiss;
            }
        }
        if dismiss {
            ctx.data_mut(|d| d.remove::<Draft>(id));
        } else {
            if choice.refresh {
                draft.failed = false;
                self.refresh_primary_saves();
            }
            ctx.data_mut(|d| d.insert_temp(id, draft));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(pos: Pos2) -> Vec<egui::Event> {
        let event = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        vec![egui::Event::PointerMoved(pos), event(true), event(false)]
    }

    #[test]
    fn primary_picker_requires_a_click_and_disambiguates_duplicate_farms() {
        for (width, lang) in [(320.0, i18n::AppLang::ZhHans), (1200.0, i18n::AppLang::En)] {
            let ctx = egui::Context::default();
            i18n::set_active_lang(lang);
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 640.0));
            let games = ["First", "Second"].map(|folder| PrimaryGame {
                game_dir: PathBuf::from(folder),
                name: "Stardew Valley".into(),
            });
            let saves = ["RootA", "RootB"].map(|folder| PrimarySaveEntry {
                saves_root: PathBuf::from(folder),
                save_folder: "File_123".into(),
                player_name: "Robin".into(),
                farm_name: "Oak".into(),
            });
            let mut draft = Draft::default();
            let mut frame = |events, scanning: bool, saves: &[PrimarySaveEntry]| {
                let mut action = Choice::default();
                let output = ctx.run(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ctx| {
                        action = picker(ctx, &mut draft, &games, saves, None, scanning).1;
                    },
                );
                let labels: Vec<_> = output
                    .shapes
                    .into_iter()
                    .filter_map(|s| match s.shape {
                        egui::Shape::Text(text) => Some((
                            text.galley.text().to_owned(),
                            text.pos + 0.5 * text.galley.size(),
                        )),
                        _ => None,
                    })
                    .collect();
                (action, labels)
            };
            let find = |labels: &[(String, Pos2)], label: &str| {
                labels
                    .iter()
                    .find(|(s, _)| s == label)
                    .unwrap_or_else(|| panic!("Missing {label} in {labels:?}"))
                    .1
            };
            frame(vec![], true, &[]);
            let (action, labels) = frame(vec![], true, &[]);
            assert!(action.save.is_none());
            find(&labels, &localize_str("扫描中…"));
            frame(vec![], false, &[]);
            frame(vec![], false, &[]);
            let (action, labels) = frame(vec![], false, &[]);
            assert!(action.save.is_none());
            find(
                &labels,
                &localize_str("未找到存档，请检查设置中的存档目录。"),
            );
            frame(vec![], false, &saves);
            frame(vec![], false, &saves);
            let (_, labels) = frame(vec![], false, &saves);
            let (action, _) = frame(click(find(&labels, "Second")), false, &saves);
            assert!(action.save.is_none());
            frame(vec![], false, &saves);
            frame(vec![], false, &saves);
            let (_, labels) = frame(vec![], false, &saves);
            find(&labels, "Robin · Oak");
            let bounds = ctx.memory(|m| m.area_rect(Id::new("home_primary_picker")).unwrap());
            let close = find(&labels, "×");
            // 16 px frame + 8 px header padding + half of the 32 px button.
            assert!((bounds.right() - close.x - 40.0).abs() <= 3.0, "{close:?} in {bounds:?}");
            assert!(close.y < bounds.top() + 56.0);
            assert!(bounds.height() > 300.0, "results stayed clipped: {bounds:?}");
            let second = saves[1].saves_root.join("File_123");
            let (action, _) = frame(
                click(find(&labels, &second.to_string_lossy())),
                false,
                &saves,
            );
            assert_eq!(
                action.save,
                Some((games[1].game_dir.clone(), saves[1].clone()))
            );
            let bounds = ctx.memory(|m| m.area_rect(Id::new("home_primary_picker")).unwrap());
            assert!(screen.shrink(10.0).contains_rect(bounds), "{bounds:?}");
        }
    }

    #[test]
    fn settings_edit_action_routes_to_home_and_header_only_shows_primary() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        i18n::set_active_lang(i18n::AppLang::En);
        app.home_edit_mode = false;
        let mut frame = |width, settings, events| {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 720.0));
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(screen),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        if settings {
                            app.render_home_layout_settings_panel(ui);
                        } else {
                            app.home_header(ui, ui.available_width().max(480.0), 0.0);
                        }
                    });
                },
            );
            output
                .shapes
                .into_iter()
                .filter_map(|s| match s.shape {
                    egui::Shape::Text(text) => Some((
                        text.galley.text().to_owned(),
                        text.pos + 0.5 * text.galley.size(),
                    )),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        for width in [320.0, 1280.0] {
            let labels = frame(width, false, vec![]);
            assert!(!labels
                .iter()
                .any(|(s, _)| s.contains("Nexus") || s == "Edit Layout"));
            assert!(labels
                .iter()
                .any(|(s, pos)| s == &localize_str("主存档") && pos.x < width));
        }
        let labels = frame(1200.0, true, vec![]);
        let (_, pos) = labels.iter().find(|(s, _)| s == "Edit Layout").unwrap();
        frame(1200.0, true, click(*pos));
        assert!(app.home_edit_mode);
        assert_eq!(app.view, ActiveView::Home);
    }
}
