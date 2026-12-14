//! Extracted view/controller submodule `mods_view` from `src/app.rs`.

use super::*;
use super::mod_setting_controls::{
    edit_live_number, gmcm_control_row, render_config_fields, setting_switch,
};
use crate::config::ClassicModActionDisplay;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum LibraryLayout {
    Tiles,
    List,
    Gallery,
}

const GALLERY_HEIGHT: f32 = 124.0;

fn gallery_request(mode: LibraryLayout, id: Option<u64>, cached: bool, visible: bool) -> Option<u64> {
    id.filter(|id| *id != 0 && mode == LibraryLayout::Gallery && !cached && visible)
}

fn gallery_cover(ui: &mut egui::Ui, texture: Option<&egui::TextureHandle>) -> egui::Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), GALLERY_HEIGHT), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.rect_filled(rect, 3.0, CREAM_CARD);
        if let Some(texture) = texture {
            let image = texture.size_vec2();
            let ratio = (rect.width() / image.x).min(rect.height() / image.y);
            let dst = egui::Rect::from_center_size(rect.center(), image * ratio);
            p.image(texture.id(), dst, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
        } else {
            crate::pixel_icons::paint_pixel_icon_at(p, PixelIcon::Palette, rect.center() - Vec2::splat(15.0), 3.0);
        }
        p.rect_stroke(rect, 3.0, Stroke::new(1.0_f32, WOOD_BORDER), egui::StrokeKind::Inside);
    }
    ui.add_space(4.0);
    rect
}

const MOD_ACTION_GAP: f32 = 5.0;
const MOD_ACTION_HEIGHT: f32 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModCardAction {
    Preview,
    Update,
    Tag,
    Delete,
    ConfirmDelete,
    CancelDelete,
}

impl ModCardAction {
    const ALL: [Self; 6] = [
        Self::Preview, Self::Update, Self::Tag, Self::Delete, Self::ConfirmDelete, Self::CancelDelete,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Preview => "预览",
            Self::Update => "更新",
            Self::Tag => "标签",
            Self::Delete => "删除",
            Self::ConfirmDelete => "确认删",
            Self::CancelDelete => "取消",
        }
    }

    fn appearance(self) -> (PixelIcon, PixelBtnStyle, &'static str) {
        match self {
            Self::Preview => (PixelIcon::Palette, PixelBtnStyle::Gold, "预览皮肤"),
            Self::Update => (PixelIcon::Update, PixelBtnStyle::Green, "检查 / 更新 Mod"),
            Self::Tag => (PixelIcon::Tag, PixelBtnStyle::Gold, "打标签 / 分类 / 图标"),
            Self::Delete => (PixelIcon::Trash, PixelBtnStyle::Red, "删除 Mod"),
            Self::ConfirmDelete => (PixelIcon::Trash, PixelBtnStyle::Red, "确认删"),
            Self::CancelDelete => (PixelIcon::Trash, PixelBtnStyle::Parchment, "取消"),
        }
    }
}

struct ModCardControls {
    mode: ClassicModActionDisplay,
    widths: [f32; 6],
}

impl ModCardControls {
    fn new(ui: &egui::Ui, mode: ClassicModActionDisplay) -> Self {
        let widths = ModCardAction::ALL.map(|action| {
            if mode == ClassicModActionDisplay::IconOnly
                && !matches!(action, ModCardAction::ConfirmDelete | ModCardAction::CancelDelete)
            {
                return 26.0;
            }
            let text = i18n::localize_str(action.label());
            let w = ui.painter().layout_no_wrap(text.into_owned(), egui::FontId::proportional(14.0), Color32::WHITE).size().x;
            let icon = if mode == ClassicModActionDisplay::IconAndText
                && !matches!(action, ModCardAction::ConfirmDelete | ModCardAction::CancelDelete)
            { 21.0 } else { 0.0 };
            (w + icon + 16.0).clamp(38.0, 102.0)
        });
        Self { mode, widths }
    }

    fn actions(mod_entry: &ModEntry, confirm: bool, has_update: bool) -> impl Iterator<Item = ModCardAction> {
        let actions = if confirm {
            [Some(ModCardAction::ConfirmDelete), Some(ModCardAction::CancelDelete), None, None]
        } else {
            [
                mod_entry.has_previewable_skins.then_some(ModCardAction::Preview),
                (has_update && mod_entry.nexus_id.is_some()).then_some(ModCardAction::Update),
                Some(ModCardAction::Tag),
                Some(ModCardAction::Delete),
            ]
        };
        actions.into_iter().flatten()
    }

    fn strip_width(&self, actions: impl IntoIterator<Item = ModCardAction>) -> f32 {
        (actions.into_iter().map(|action| self.widths[action as usize] + MOD_ACTION_GAP).sum::<f32>() - MOD_ACTION_GAP).max(0.0)
    }

    fn rows(&self, width: f32, actions: impl IntoIterator<Item = ModCardAction>) -> usize {
        let mut lines = 1;
        let mut used = 0.0;
        for action in actions {
            let size = self.widths[action as usize].min(width);
            if used > 0.0 && used + MOD_ACTION_GAP + size > width {
                lines += 1;
                used = 0.0;
            }
            used += size + if used > 0.0 { MOD_ACTION_GAP } else { 0.0 };
        }
        lines
    }

    fn button(&self, ui: &mut egui::Ui, action: ModCardAction, width: f32) -> egui::Response {
        let (icon, style, hint) = action.appearance();
        let confirmation = matches!(action, ModCardAction::ConfirmDelete | ModCardAction::CancelDelete);
        let width = self.widths[action as usize].min(width).max(1.0);
        let response = match (self.mode, confirmation) {
            (ClassicModActionDisplay::IconOnly, false) if width >= 26.0 => pixel_icon_chip_button(ui, icon, style),
            (ClassicModActionDisplay::IconAndText, false) => {
                crate::theme::pixel_icon_text_chip_button(ui, icon, action.label(), style, width)
            }
            _ => pixel_button_sized(ui, action.label(), style, Vec2::new(width, MOD_ACTION_HEIGHT)),
        };
        let hint = i18n::localize_str(hint);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), hint.as_ref()));
        response.on_hover_text(hint)
    }

    fn render(&self, ui: &mut egui::Ui, mod_entry: &ModEntry, confirm: bool, has_update: bool) -> Option<ModCardAction> {
        let width = ui.available_width();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().interact_size.y = 0.0;
            ui.spacing_mut().item_spacing = Vec2::new(MOD_ACTION_GAP, 3.0);
            let mut clicked = None;
            for action in Self::actions(mod_entry, confirm, has_update) {
                if self.button(ui, action, width).clicked() {
                    clicked = Some(action);
                }
            }
            clicked
        }).inner
    }
}

fn installed_mod_version(version: &str) -> std::borrow::Cow<'_, str> {
    let version = version.trim();
    if version.is_empty() {
        return "—".into();
    }
    if version.as_bytes().first().is_some_and(|c| matches!(c, b'v' | b'V')) {
        return version.into();
    }
    format!("v{version}").into()
}

fn render_mod_card_meta(ui: &mut egui::Ui, version: &str, context: &str, context_color: Color32) {
    let version = installed_mod_version(version);
    ui.horizontal(|ui| {
        let (width, height) = (ui.available_width(), 15.0);
        let font = egui::FontId::proportional(11.5);
        let rendered_size = ui.painter().layout_no_wrap(version.to_string(), font, INK_PRIMARY).size().x;
        let version_width = rendered_size.min(if context.is_empty() { width } else { width * 0.55 });
        ui.add_sized([version_width, height], egui::Label::new(
            RichText::new(version.as_ref()).size(11.5).strong().color(INK_PRIMARY)
        ).truncate()).on_hover_text(version.as_ref());
        if !context.is_empty() {
            ui.add(egui::Label::new(RichText::new(context).size(11.5).color(context_color)).truncate())
                .on_hover_text(context);
        }
    });
}


#[cfg(test)]
mod compact_card_tests {
    use super::*;

    #[test]
    fn installed_version_stays_visible_for_translated_cards() {
        assert_eq!(installed_mod_version(" 2.6.1 "), "v2.6.1");
        assert_eq!(installed_mod_version("v2.6.1"), "v2.6.1");
        assert_eq!(installed_mod_version(""), "—");
    }

    #[test]
    fn all_action_modes_fit_within_their_compact_grid_height() {
        let entry = ModEntry {
            dir_name: "Fixture".into(),
            path: PathBuf::new(),
            enabled: true,
            name: "A rather long translated Mod name".into(),
            author: "Author".into(),
            version: "2.6.1".into(),
            description: String::new(),
            unique_ids: vec!["Fixture.Automate".into()],
            required_deps: Vec::new(),
            missing_deps: Vec::new(),
            nexus_id: Some(1),
            cover_nexus_id: None,
            category: ModCategory::Other,
            translations: Vec::new(),
            attached_translations: Vec::new(),
            is_unmatched_translation: false,
            search_haystack: String::new(),
            has_config_json: true,
            has_previewable_skins: true,
            modified_unix: 0,
        };
        for has_update in [false, true] {
            assert_eq!(ModCardControls::actions(&entry, false, has_update)
                .any(|a| a == ModCardAction::Update), has_update);
        }
        for mode in ClassicModActionDisplay::OPTIONS {
            for width in [180.0, 230.0, 280.0] {
                let ctx = egui::Context::default();
                let _ = ctx.run(egui::RawInput::default(), |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let controls = ModCardControls::new(ui, mode);
                        let rows = controls.rows(width - 25.0, ModCardControls::actions(&entry, false, true));
                        let height = compact_mod_grid_row_height(false, false)
                            + (rows.saturating_sub(1) as f32) * (MOD_ACTION_HEIGHT + 3.0);
                        metro_tile_interactive(
                            ui, egui::Id::new("compact-card-fixture"), width, height, PARCHMENT_BG, false, Some(JUNIMO_LO),
                            |ui| {
                                ui.spacing_mut().interact_size.y = 0.0;
                                ui.spacing_mut().item_spacing.y = 3.0;
                                let bounds = ui.clip_rect();
                                ui.horizontal(|ui| { toggle_switch(ui, true); pixel_badge(ui, "Other", CREAM_CARD, INK_PRIMARY); });
                                ui.add(egui::Label::new(RichText::new(&entry.name).size(14.5).strong()).truncate());
                                render_mod_card_meta(ui, &entry.version, &entry.author, INK_MUTED);
                                controls.render(ui, &entry, false, true);
                                let content = ui.min_rect();
                                assert!(content.right() <= bounds.right() + 1.0,
                                    "{mode:?}/{width}: content {content:?} exceeds {bounds:?}");
                                assert!(content.bottom() <= bounds.bottom() + 1.0,
                                    "{mode:?}/{width}: content {content:?} exceeds {bounds:?}");
                            },
                        );
                    });
                });
            }
        }
    }
}

// Baseline card: switch row, two identity lines, and a 24–28 pt action row.
fn compact_mod_grid_row_height(cover: bool, tags: bool) -> f32 {
    112.0 + if cover { 79.0 } else { 0.0 } + if tags { 23.0 } else { 0.0 }
}

fn resource_title(found: bool) -> &'static str {
    if found {
        i18n::tr("简中资源", "繁中資源", "English text")
    } else {
        i18n::tr("未找到简中资源", "未找到繁中資源", "No English text found")
    }
}

/// A local file is evidence of resources, not proof of completeness or activation.
fn render_locale_badge(ui: &mut egui::Ui, resources: Option<&[String]>) {
    if let Some(files) = resources.filter(|files| !files.is_empty()) {
        pixel_badge(ui, resource_title(true), JUNIMO_SOFT, JUNIMO_LO)
            .on_hover_ui(|ui| {
                for file in files { ui.label(file); }
            });
    }
}

fn mod_detail_section<T>(
    ui: &mut egui::Ui,
    id_salt: impl std::hash::Hash,
    heading: RichText,
    content: impl FnOnce(&mut egui::Ui) -> T,
) -> egui::collapsing_header::CollapsingResponse<T> {
    egui::CollapsingHeader::new(heading)
        .id_salt(id_salt)
        .default_open(false)
        .show(ui, content)
}


fn mod_settings_modal_width(viewport: f32, multiple_sections: bool) -> f32 {
    let desired: f32 = if multiple_sections { 760.0 } else { 640.0 };
    // Reserve frame padding, outline and edge breathing room.
    desired.min((viewport - 52.0).max(1.0))
}

#[cfg(test)]
mod detail_section_tests {
    use super::*;

    #[test]
    fn gmcm_control_rows_keep_long_labels_and_controls_in_view() {
        for width in [320.0, 460.0, 640.0, 860.0] {
            for label in ["Enabled", "Die extrem lange Einstellung für die geräteübergreifende automatische Konfiguration",
                          "用于测试长标签是否正确换行并避免按钮越界的非常非常长的模组设置文本"] {
                let ctx = egui::Context::default();
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width, 360.0));
                let body = mod_settings_modal_width(width, true);
                let _ = ctx.run(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        ui.allocate_ui_with_layout(egui::vec2(body, 0.0), Layout::top_down(Align::Min), |ui| {
                            ui.set_max_width(body);
                            let bounds = ui.max_rect();
                            let mut button = None;
                            gmcm_control_row(ui, label, label, |ui| button = Some(ui.button("Toggle").rect));
                            assert!(button.unwrap().right() <= bounds.right() + 1.0, "{width}: {label}");
                            assert!(ui.min_rect().right() <= bounds.right() + 1.0, "{width}: {label}");
                        });
                    });
                });
            }
        }
    }

    #[test]
    fn detail_sections_start_closed_and_can_be_opened_independently() {
        let ctx = egui::Context::default();
        let mut click_at = egui::Pos2::ZERO;
        let mut expanded = [false; 2];
        for frame in 0..5 {
            let mut input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(500.0, 300.0))),
                time: Some(frame as f64 * 0.1),
                ..Default::default()
            };
            if frame == 1 || frame == 2 {
                input.events.push(egui::Event::PointerMoved(click_at));
                input.events.push(egui::Event::PointerButton {
                    pos: click_at,
                    button: egui::PointerButton::Primary,
                    pressed: frame == 1,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    for (i, title) in ["Dependencies", "Translations"].into_iter().enumerate() {
                        let section = mod_detail_section(ui, ("fixture-mod", i), RichText::new(title), |ui| {
                            ui.label("Details");
                        });
                        if i == 0 && frame == 0 {
                            click_at = section.header_response.rect.center();
                        }
                        expanded[i] = section.body_returned.is_some();
                    }
                });
            });
            if frame == 0 {
                assert_eq!(expanded, [false, false]);
            }
        }
        assert_eq!(expanded, [true, false]);
    }
}

const MOD_TOOLBAR_GAP: f32 = 6.0;

#[derive(Clone, Copy, Default)]
struct ModLibraryCounts {
    total: usize,
    enabled: usize,
    issues: usize,
    updates: usize,
}

#[derive(Default)]
struct ModToolbarResponses {
    search: Option<egui::Response>,
    filters: Option<egui::Response>,
    select: Option<egui::Response>,
    more: Option<egui::Response>,
}

fn mod_toolbar_button_width(ui: &egui::Ui, label: &str) -> f32 {
    (ui.painter().layout_no_wrap(label.to_owned(), egui::FontId::proportional(14.0), INK_PRIMARY).size().x + 19.0)
        .ceil()
        .clamp(48.0, 162.0)
}

/// Keep all actions on one row even when the measured labels are unusually
/// long. Reserve space for the search box before fitting its neighbours.
struct ModToolbarLayout {
    action_widths: [f32; 3],
    search_width: f32,
    split_search: bool,
    compact_more: bool,
}

fn mod_toolbar_layout(width: f32, natural: [f32; 3]) -> ModToolbarLayout {
    // Search chrome uses 33pt before the text editing area.
    const SEARCH_MIN: f32 = 175.0;
    const ONE_ROW_WIDTH: f32 = 520.0;
    const MORE_COMPACT: f32 = 39.0;
    const ROUNDING_ROOM: f32 = 2.0;
    let total = natural.iter().sum::<f32>();
    let spare = width - total - MOD_TOOLBAR_GAP * 3.0 - ROUNDING_ROOM;
    let split_search = width < ONE_ROW_WIDTH && spare < SEARCH_MIN;
    let budget = width - ROUNDING_ROOM - if split_search {
        MOD_TOOLBAR_GAP * 2.0
    } else {
        SEARCH_MIN + MOD_TOOLBAR_GAP * 3.0
    };
    let compact_more = total > budget;
    let action_widths = if compact_more {
        let shared = (budget - MORE_COMPACT).max(0.0);
        let half = shared * 0.5;
        // If one label is already short, give its surplus to the longer one.
        let filter = natural[0].min(shared - natural[1].min(half));
        let select = natural[1].min(shared - filter);
        // Below the minimum usable width, allow wrapping instead of producing
        // tiny, unclickable controls. Normal narrow panes still use two rows.
        [filter.floor().max(28.0), select.floor().max(28.0), MORE_COMPACT]
    } else {
        natural
    };
    let search_width = if split_search {
        width
    } else {
        (width - action_widths.iter().sum::<f32>() - MOD_TOOLBAR_GAP * 3.0 - ROUNDING_ROOM)
            .clamp(SEARCH_MIN, 440.0)
    };
    ModToolbarLayout { action_widths, search_width, split_search, compact_more }
}

fn mod_toolbar_group(ui: &mut egui::Ui, title: &str, add_choices: impl FnOnce(&mut egui::Ui)) {
    ui.separator();
    pixel_bold_label(ui, title, 12.5, INK_PRIMARY);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
        add_choices(ui);
    });
}

#[derive(Clone, Copy, Hash)]
enum LibraryAction {
    Destination(usize), Tasks, Refresh, Layout(LibraryLayout), Profiles, Tags, Update, Conflicts,
}

fn mod_toolbar_focus_outline(ui: &egui::Ui, button: &egui::Response) {
    if button.has_focus() {
        ui.painter().rect_stroke(
            button.rect.shrink(1.0),
            1.0,
            egui::Stroke::new(1.5_f32, WOOD_BORDER),
            egui::StrokeKind::Inside,
        );
    }
}

fn mod_toolbar_popup(
    ui: &mut egui::Ui,
    id_salt: &'static str,
    label: &str,
    style: PixelBtnStyle,
    width: Option<f32>,
    contents: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let width = width.unwrap_or_else(|| mod_toolbar_button_width(ui, label));
    let button = pixel_button_sized(ui, label, style, Vec2::new(width, 28.0));
    button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    mod_toolbar_focus_outline(ui, &button);
    let popup_id = ui.make_persistent_id(id_salt);
    if button.clicked() {
        ui.memory_mut(|m| m.toggle_popup(popup_id));
    }
    let screen = ui.ctx().screen_rect();
    let below = screen.bottom() - button.rect.bottom();
    let above = button.rect.top() - screen.top();
    let placement = if below < 270.0 && above > below {
        egui::AboveOrBelow::Above
    } else {
        egui::AboveOrBelow::Below
    };
    egui::popup::popup_above_or_below_widget(
        ui,
        popup_id,
        &button,
        placement,
        egui::popup::PopupCloseBehavior::CloseOnClickOutside,
        |ui| {
            ui.set_width((screen.width() - 24.0).clamp(60.0, 290.0));
            let available = match placement {
                egui::AboveOrBelow::Above => above,
                egui::AboveOrBelow::Below => below,
            };
            let height = (available - 18.0).clamp(48.0, 330.0);
            egui::ScrollArea::vertical()
                .auto_shrink([false, true])
                .max_height(height)
                .show(ui, contents);
        },
    );
    button
}

#[cfg(test)]
mod library_toolbar_tests {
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

    fn draw_toolbar(
        ctx: &egui::Context,
        app: &mut JunimoApp,
        width: f32,
        events: Vec<egui::Event>,
    ) -> (ModToolbarResponses, f32, egui::FullOutput) {
        let mut responses = ModToolbarResponses::default();
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 520.0))),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    responses = app.render_mod_library_toolbar(
                        ui, ModLibraryCounts { total: 13, enabled: 8, issues: 1, updates: 2 },
                    );

                });
            },
        );
        let bounds = [&responses.search, &responses.filters, &responses.select, &responses.more]
            .into_iter()
            .flatten()
            .fold(egui::Rect::NOTHING, |bounds, response| bounds.union(response.rect));
        (responses, bounds.height(), output)
    }

    fn visible_text_position(output: &egui::FullOutput, value: &str) -> Option<egui::Pos2> {
        output.shapes.iter().find_map(|shape| match &shape.shape {
            egui::Shape::Text(label) if label.galley.text() == value => {
                let bounds = label.visual_bounding_rect().intersect(shape.clip_rect);
                bounds.is_positive().then(|| bounds.center())
            }
            _ => None,
        })
    }

    fn key(key: egui::Key) -> Vec<egui::Event> {
        [true, false].into_iter().map(|pressed| egui::Event::Key {
            key, physical_key: None, pressed, repeat: false, modifiers: egui::Modifiers::NONE,
        }).collect()
    }

    #[test]
    fn language_badges_are_localized_and_never_invent_missing_matches() {
        for (lang, label) in [
            (AppLang::ZhHans, "简中资源"), (AppLang::ZhHant, "繁中資源"),
            (AppLang::En, "English text"), (AppLang::Fr, "Français"),
            (AppLang::Ja, "日本語"), (AppLang::PtBr, "Português"),
        ] {
            i18n::set_active_lang(lang);
            let ctx = egui::Context::default();
            let frame = |resources: Option<&[String]>| ctx.run(egui::RawInput::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.horizontal(|ui| render_locale_badge(ui, resources));
                });
            });
            let files = [format!("Demo/i18n/{}.json", lang.code())];
            assert!(visible_text_position(&frame(Some(&files)), label).is_some(), "{lang:?}");
            assert!(visible_text_position(&frame(Some(&[])), label).is_none());
            assert!(visible_text_position(&frame(None), label).is_none());
            assert_ne!(resource_title(false), label);
        }
    }

    #[test]
    fn classic_more_keyboard_and_pointer_dismiss_in_both_languages() {
        use egui::Key::*;
        use i18n::AppLang;
        let previous = i18n::active_lang();
        for (lang, width) in [(AppLang::ZhHans, 250.0), (AppLang::En, 1080.0)] {
            let ctx = egui::Context::default();
            let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
            i18n::set_active_lang(lang);
            let mut frame = |events| draw_toolbar(&ctx, &mut app, width, events);
            let trigger = frame(vec![]).0.more.unwrap();
            trigger.request_focus();
            frame(key(Enter));
            frame(vec![]);
            assert!(ctx.memory(|m| m.any_popup_open()));
            frame(key(Escape));
            assert!(!ctx.memory(|m| m.any_popup_open()));
            assert!(trigger.has_focus());
            frame(click(trigger.rect.center()));
            frame(vec![]);
            frame(click(egui::pos2(12.0, 508.0)));
            assert!(!ctx.memory(|m| m.any_popup_open()));
            frame(click(trigger.rect.center()));
            frame(vec![]);
            frame(key(End));
            frame(key(Home));
            frame(key(ArrowDown));
            frame(key(ArrowDown));
            frame(key(ArrowUp));
            frame(key(Enter));
            assert!(!ctx.memory(|m| m.any_popup_open()));
            assert_eq!(app.mods_sub_tab, 1);
        }
        i18n::set_active_lang(previous);
    }

    #[test]
    fn classic_menu_above_bottom_right_wraps_and_skips_disabled() {
        use egui::Key::*;
        let ctx = egui::Context::default();
        let id = egui::Id::new("fixture");
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(225.0, 270.0));
        let long = "A long localized command that should wrap rather than clip".to_owned();
        let mut disabled = classic_menu::Entry::new(2, "Unavailable".to_owned());
        disabled.enabled = false;
        let mut danger = classic_menu::Entry::new(3, "Remove".to_owned());
        danger.destructive = true;
        let rows = [classic_menu::Entry::new(1, long.clone()), disabled, danger];
        let mut picked = None;
        let mut frame = |events| ctx.run(egui::RawInput {
            screen_rect: Some(screen), events, ..Default::default()
        }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let trigger = ui.put(egui::Rect::from_min_size(egui::pos2(174.0, 231.0), Vec2::new(40.0, 28.0)), egui::Button::new("..."));
                picked = classic_menu::show(ui, id, &trigger, &rows);
            });
        });
        frame(vec![]);
        frame(click(egui::pos2(189.0, 241.0)));
        let out = frame(vec![]);
        let text = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == long => Some(t),
            _ => None,
        }).expect("localized row visible");
        assert!(text.galley.rows.len() >= 2);
        assert!(screen.contains_rect(text.visual_bounding_rect()));
        assert!(text.visual_bounding_rect().bottom() <= 231.0);
        frame(key(End));
        assert_eq!(ctx.memory(|m| m.focused()), Some(id.with(3)));
        frame(key(Home));
        assert_eq!(ctx.memory(|m| m.focused()), Some(id.with(1)));
        frame(key(ArrowDown));
        frame(key(Enter));
        assert_eq!(picked, Some(3));
    }

    #[test]
    fn toolbar_stays_bounded_with_maximum_width_localized_labels() {
        // These are the maximum widths accepted by the text measurement,
        // independent of the active language or platform's font fallback.
        let natural = [162.0; 3];
        for (width, split) in [(234.0, true), (544.0, false)] {
            let layout = mod_toolbar_layout(width, natural);
            assert_eq!(layout.split_search, split);
            assert!(layout.compact_more);
            assert!(layout.action_widths.iter().all(|&width| width >= 28.0));
            let actions = layout.action_widths.iter().sum::<f32>();
            let row_width = if split {
                actions + 2.0 * MOD_TOOLBAR_GAP
            } else {
                assert!(layout.search_width - 33.0 >= 140.0);
                actions + 3.0 * MOD_TOOLBAR_GAP + layout.search_width
            };
            assert!(row_width <= width - 1.0, "{row_width} must fit {width}");
        }
    }

    #[test]
    fn gallery_is_opt_in_and_keeps_filter_state_in_all_locales() {
        use i18n::AppLang::*;
        for lang in [ZhHans, ZhHant, En, Fr, Ru, Es, Ja, Ko, De, PtBr] {
            let ctx = egui::Context::default();
            let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
            i18n::set_active_lang(lang);
            app.search = "tractor".into();
            app.category_filter = Some(ModCategory::Utility);
            assert_eq!(app.library_layout, LibraryLayout::Tiles);
            let (buttons, _, _) = draw_toolbar(&ctx, &mut app, 390.0, vec![]);
            draw_toolbar(&ctx, &mut app, 390.0, click(buttons.more.unwrap().rect.center()));
            let (_, _, open) = draw_toolbar(&ctx, &mut app, 390.0, vec![]);
            let at = visible_text_position(&open, &i18n::localize_str("图片预览")).expect("gallery action");
            draw_toolbar(&ctx, &mut app, 390.0, click(at));
            assert_eq!(app.library_layout, LibraryLayout::Gallery);
            assert_eq!(app.search, "tractor");
            assert_eq!(app.category_filter, Some(ModCategory::Utility));
        }
    }

    #[test]
    fn gallery_only_requests_visible_uncached_mapped_images_with_stable_bounds() {
        for mode in [LibraryLayout::List, LibraryLayout::Tiles, LibraryLayout::Gallery] {
            for id in [None, Some(0), Some(1915)] {
                for visible in [false, true] {
                    for cached in [false, true] {
                        let accepted = mode == LibraryLayout::Gallery && id == Some(1915) && visible && !cached;
                        assert_eq!(gallery_request(mode, id, cached, visible), accepted.then_some(1915));
                    }
                }
            }
        }
        let ctx = egui::Context::default();
        let texture = ctx.load_texture("test_gallery", egui::ColorImage::new([80, 40], Color32::WHITE), Default::default());
        for width in [190.0, 390.0, 960.0] {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 430.0))), ..Default::default() };
            let output = ctx.run(raw, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let placeholder = gallery_cover(ui, None);
                    let ready = gallery_cover(ui, Some(&texture));
                    assert_eq!(placeholder.size(), ready.size());
                    assert!(ui.clip_rect().contains_rect(ready));
                });
            });
            assert!(output.shapes.iter().any(|s| match &s.shape {
                egui::Shape::Mesh(mesh) if mesh.texture_id == texture.id() => {
                    let bounds = mesh.calc_bounds();
                    (bounds.width() - 2.0 * bounds.height()).abs() < 1.0
                }
                _ => false,
            }));
        }
    }

    #[test]
    fn library_toolbar_search_is_first_and_controls_fit_at_wide_and_narrow_widths() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        for (width, max_height) in [(1080.0, 34.0), (560.0, 34.0), (250.0, 68.0)] {
            let (buttons, height, _) = draw_toolbar(&ctx, &mut app, width, Vec::new());
            let search = buttons.search.unwrap().rect;
            eprintln!("MOD Library: {height}pt toolbar at {width}pt viewport");
            assert!(height <= max_height, "toolbar grew to {height}pt at width {width}pt");
            for button in [buttons.filters, buttons.select, buttons.more] {
                let button = button.unwrap().rect;
                assert!(button.left() >= 0.0 && button.right() <= width, "{button:?} vs {width}pt");
                assert!(button.top() >= search.top() - 8.0 && !button.intersects(search));
            }
            if width >= 560.0 {
                assert!(search.width() >= 140.0);
            }
        }
    }

    #[test]
    fn mod_settings_dialog_scrolls_only_when_settings_do_not_fit() {
        let root = std::env::temp_dir().join(format!("junimo-mod-dialog-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let cfg = root.join("config.json");
        for (size, scale, lang, rows, fits) in [
            (Vec2::new(1160.0, 900.0), 1.0, AppLang::En, 11, true),
            (Vec2::new(1160.0, 900.0), 1.0, AppLang::En, 24, false),
            (Vec2::new(340.0, 340.0), 1.75, AppLang::De, 24, false),
        ] {
            let value = Value::Object((0..rows).map(|i| {
                (format!("FixtureSetting{i:02}"), Value::Bool(i % 2 == 0))
            }).collect());
            let last_field = format!("Fixture Setting{:02}", rows - 1);
            std::fs::write(&cfg, value.to_string()).unwrap();
            let ctx = egui::Context::default();
            let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
            i18n::set_active_lang(lang);
            app.config.auto_translate_mod_labels = false;
            app.mods.push(ModEntry {
                dir_name: "fixture".into(), path: root.clone(), enabled: true,
                name: "Mod Settings Fixture".into(), author: "".into(), version: "4.0".into(),
                description: "".into(), unique_ids: vec![], required_deps: vec![], missing_deps: vec![],
                nexus_id: None, cover_nexus_id: None, category: ModCategory::Other,
                translations: vec![], attached_translations: vec![], is_unmatched_translation: false,
                search_haystack: "".into(), has_config_json: true, has_previewable_skins: false,
                modified_unix: 0,
            });
            app.open_unified_mod_settings("fixture");
            let title = "Mod Settings Fixture";
            let save = i18n::localize_str("保存设置").into_owned();
            let edit_json = i18n::localize_str("编辑 JSON").into_owned();
            let json_action_visible = |output: &egui::FullOutput| {
                output.shapes.iter().any(|shape| match &shape.shape {
                    egui::Shape::Text(label) if label.galley.text() == edit_json => {
                        shape.clip_rect.contains_rect(label.visual_bounding_rect())
                    }
                    _ => false,
                })
            };
            let mut frame_no = 0;
            let mut frame = |events| {
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    time: Some(f64::from(frame_no) * 0.1),
                    events,
                    ..Default::default()
                };
                frame_no += 1;
                input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap().native_pixels_per_point = Some(scale);
                ctx.run(input, |_| app.render_mod_settings_modal(&ctx, "fixture"))
            };
            for _ in 0..5 { frame(vec![]); }
            let before = frame(vec![]);
            let start = visible_text_position(&before, "Fixture Setting00");
            let header = visible_text_position(&before, title).unwrap();
            let footer = visible_text_position(&before, &save).unwrap();
            assert_eq!(
                json_action_visible(&before), fits,
                "viewport {size:?}, {rows} rows: first control at {start:?}, footer at {footer:?}",
            );
            if fits {
                assert!(start.is_some());
                assert!(visible_text_position(&before, &last_field).is_some());
            }
            assert!(header.y < footer.y && footer.y < size.y - 12.0);
            let body_pointer = egui::pos2(size.x / 2.0, (header.y + footer.y) / 2.0);
            frame(vec![
                egui::Event::PointerMoved(body_pointer),
                egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, -2000.0),
                    modifiers: egui::Modifiers::NONE,
                },
            ]);
            for _ in 0..12 { frame(vec![]); }
            let after = frame(vec![]);
            assert_eq!(visible_text_position(&after, title), Some(header));
            assert_eq!(visible_text_position(&after, &save), Some(footer));
            assert_eq!(visible_text_position(&after, "Fixture Setting00"), if fits { start } else { None });
            assert!(visible_text_position(&after, &last_field).is_some());
            assert!(json_action_visible(&after));
            frame(click(footer));
            let saved = std::fs::read_to_string(&cfg).unwrap();
            assert_eq!(saved, serde_json::to_string_pretty(&value).unwrap());
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn library_toolbar_filter_reset_and_more_menu_work_through_pointer_input() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        app.search = "tractor".to_owned();
        app.filter = FilterTab::Issues;
        app.category_filter = Some(ModCategory::Visual);
        app.custom_cat_filter = Some("custom".to_owned());
        app.tag_filter = Some("tag".to_owned());
        app.mod_sort = ModSortMode::RecentModified;

        let (buttons, _, _) = draw_toolbar(&ctx, &mut app, 390.0, Vec::new());
        draw_toolbar(&ctx, &mut app, 390.0, click(buttons.filters.unwrap().rect.center()));
        let (_, _, opened) = draw_toolbar(&ctx, &mut app, 390.0, Vec::new());
        let reset = i18n::localize_str("清除筛选");
        let reset_pos = visible_text_position(&opened, reset.as_ref()).expect("filter reset visible");
        draw_toolbar(&ctx, &mut app, 390.0, click(reset_pos));
        assert_eq!(app.mod_library_filter_count(), 0);
        assert_eq!(app.search, "tractor");
        assert!(app.mod_sort == ModSortMode::RecentModified);

        let (buttons, _, _) = draw_toolbar(&ctx, &mut app, 390.0, Vec::new());
        draw_toolbar(&ctx, &mut app, 390.0, click(buttons.more.unwrap().rect.center()));
        let (_, _, opened) = draw_toolbar(&ctx, &mut app, 390.0, Vec::new());
        for name in app.mod_library_destinations(13) {
            assert!(visible_text_position(&opened, &name).is_some(), "missing navigation to {name}");
        }
        let presets = app.mod_library_destinations(13)[1].clone();
        let pos = visible_text_position(&opened, &presets).unwrap();
        draw_toolbar(&ctx, &mut app, 390.0, click(pos));
        assert_eq!(app.mods_sub_tab, 1);
        assert!(draw_toolbar(&ctx, &mut app, 390.0, Vec::new()).0.more.is_some());
    }
}

impl JunimoApp {
    pub(super) fn render_mod_settings_modal(&mut self, ctx: &egui::Context, target_dir: &str) {
        // The version manager opens from this dialog and is painted first.
        // Suspend the modal layer while it owns input, retaining the draft.
        if self.version_mgr_mod.is_some() {
            return;
        }
        let direct_gmcm_id = target_dir.strip_prefix("gmcm::");
        let mod_entry_opt = if direct_gmcm_id.is_none() {
            self.mods.iter().find(|m| m.dir_name == target_dir).cloned()
        } else {
            None
        };

        // Match live GMCM schema by direct ID, UniqueID, or Name if game is running
        let live_gmcm_idx = if self.gmcm_connected {
            if let Some(gid) = direct_gmcm_id {
                self.gmcm_mods.iter().position(|g| g.mod_id.eq_ignore_ascii_case(gid))
            } else if let Some(me) = &mod_entry_opt {
                crate::gmcm::find_live_schema(&self.gmcm_mods, &me.unique_ids, &me.name)
            } else {
                None
            }
        } else {
            None
        };

        let mod_entry = if let Some(me) = mod_entry_opt {
            me
        } else if let Some(idx) = live_gmcm_idx {
            let g = &self.gmcm_mods[idx];
            ModEntry {
                dir_name: target_dir.to_string(),
                path: PathBuf::new(),
                enabled: true,
                name: g.name.clone(),
                author: String::new(),
                version: String::new(),
                description: String::new(),
                unique_ids: vec![g.mod_id.clone()],
                required_deps: Vec::new(),
                missing_deps: Vec::new(),
                nexus_id: None,
                cover_nexus_id: None,
                category: ModCategory::Other,
                translations: Vec::new(),
                attached_translations: Vec::new(),
                is_unmatched_translation: false,
                search_haystack: String::new(),
                has_config_json: true,
                has_previewable_skins: false,
                modified_unix: 0,
            }
        } else {
            self.mod_settings_dir = None;
            return;
        };


        let mut pending_gmcm_sets: Vec<(String, String, Value)> = Vec::new();
        let mut reset_gmcm_id: Option<String> = None;
        let mut save = false;
        let mut switch_to_visual = false;
        let raw_view = self.mod_settings_json_text.is_some();
        // The editor is a read-only consumer of already known labels.
        // The switch changes presentation, never network consent.
        self.translator.mod_package = live_gmcm_idx
            .and_then(|idx| self.mod_translations.package(&self.gmcm_mods[idx].mod_id))
            .or_else(|| mod_entry.unique_ids.first().and_then(|id| self.mod_translations.package(id)));
        let auto_tr = self.gmcm_show_translated;
        let title_screen_only = live_gmcm_idx.is_some_and(|i| self.gmcm_mods[i].title_screen_only);
        let has_interactive_gmcm = live_gmcm_idx.is_some_and(|i| self.gmcm_mods[i].has_controls());
        let live_gmcm_active = if has_interactive_gmcm && !self.mod_settings_force_json {
            live_gmcm_idx
        } else {
            None
        };
        let use_live_gmcm = live_gmcm_active.is_some();
        let gmcm_section_count = if let Some(idx) = live_gmcm_active {
            let mut cnt = 0usize;
            let mut cur_has_ctrl = false;
            for o in &self.gmcm_mods[idx].options {
                if o.kind == "section" {
                    if cur_has_ctrl { cnt += 1; }
                    cur_has_ctrl = false;
                } else if o.is_editable() {
                    cur_has_ctrl = true;
                }
            }
            if cur_has_ctrl { cnt += 1; }
            cnt
        } else {
            0
        };
        let viewport = ctx.screen_rect();
        let modal_w = mod_settings_modal_width(viewport.width(), use_live_gmcm && gmcm_section_count >= 2);
        let compact = modal_w < 620.0;

        let title = self.translator.cached_label(&mod_entry.name, auto_tr).to_string();
        let editable = !use_live_gmcm && !title_screen_only
            && self.mod_settings_cfg_val.is_some() && self.mod_settings_cfg_path.is_some();
        let invalid = self.mod_settings_json_error;
        let close_modal = crate::theme::classic_modal_with_footer(
            ctx,
            egui::Id::new(("unified_mod_settings_modal", target_dir)),
            crate::theme::ClassicModalSpec {
                title: &title,
                subtitle: None,
                icon: PixelIcon::Gear,
                width: modal_w + 32.0,
                body_height: viewport.height(),
            },
            None,
            editable.then_some(32.0),
            |ui| {
                    // Use the modal's single viewport-sized vertical scroll area for
                    // metadata, config and GMCM together; the header/footer stay outside.
                    ui.horizontal_wrapped(|ui| {
                        if use_live_gmcm {
                            pixel_badge(ui, "● 游戏运行中 · 实时生效", JUNIMO_SOFT, JUNIMO_LO);
                        } else if title_screen_only {
                            pixel_badge(ui, "只能在游戏标题界面编辑", HONEY_SOFT, WOOD_DARK);
                        } else if self.mod_settings_cfg_path.is_some() {
                            pixel_badge(ui, "config.json 本地配置", HONEY_SOFT, WOOD_DARK);
                        } else if live_gmcm_idx.is_some() {
                            pixel_badge(ui, "无标准可编辑控件", BERRY_SOFT, BERRY_LO);
                        }
                        if self.config.auto_translate_mod_labels || !self.translator.cache.is_empty() || self.translator.mod_package.as_ref().is_some_and(|p| !p.is_empty()) {
                            let text = if auto_tr { "恢复原文" } else { "翻译设置" };
                            if pixel_chip_button(ui, text, PixelBtnStyle::Parchment).clicked() {
                                self.gmcm_show_translated = !self.gmcm_show_translated;
                            }
                        }
                    });

                    ui.add_space(10.0);

                    // Keep version actions visible; dependency and translation lists are opt-in.
                    if !mod_entry.dir_name.is_empty() && !mod_entry.dir_name.starts_with("gmcm::") {
                        let mkey = mod_entry
                            .unique_ids
                            .first()
                            .cloned()
                            .unwrap_or_else(|| mod_entry.dir_name.clone());
                        let archived_cnt = match &self.mod_details_archived_cache {
                            Some((k, c)) if k == &mkey => *c,
                            _ => {
                                let c = list_stored_versions(&mkey).len();
                                self.mod_details_archived_cache = Some((mkey.clone(), c));
                                c
                            }
                        };
                        let dep_cnt = mod_entry.required_deps.len();
                        let miss_cnt = mod_entry.missing_deps.len();
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                if !mod_entry.version.is_empty() {
                                    pixel_badge(ui, &format!("v{}", mod_entry.version), HONEY_SOFT, WOOD_DARK);
                                }
                                if mod_entry.nexus_id.is_some()
                                    && pixel_chip_button(ui, "检查 / 更新 Mod", PixelBtnStyle::Parchment).clicked()
                                {
                                    self.trigger_mod_update(mod_entry.name.clone(), mod_entry.nexus_id);
                                }
                                if !mod_entry.author.is_empty() {
                                    ui.label(RichText::new(&mod_entry.author).size(12.0).color(INK_MUTED));
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    let ver_lbl = format!("{} ({archived_cnt})", crate::i18n::localize_str("版本管理"));
                                    if pixel_chip_button(ui, &ver_lbl, PixelBtnStyle::Parchment).clicked() {
                                        self.version_mgr_list = list_stored_versions(&mkey);
                                        self.mod_details_archived_cache = Some((mkey.clone(), self.version_mgr_list.len()));
                                        self.version_mgr_mod = Some((
                                            mkey.clone(),
                                            mod_entry.name.clone(),
                                            mod_entry.version.clone(),
                                            mod_entry.path.clone(),
                                        ));
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            let dep_lbl = if miss_cnt > 0 {
                                format!("{} ({dep_cnt} · {miss_cnt}!)", crate::i18n::localize_str("依赖关系"))
                            } else {
                                format!("{} ({dep_cnt})", crate::i18n::localize_str("依赖关系"))
                            };
                            mod_detail_section(
                                ui,
                                (&mkey, "dependencies"),
                                RichText::new(dep_lbl).size(12.0).color(if miss_cnt > 0 { BERRY_LO } else { INK_PRIMARY }),
                                |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        for dep in &mod_entry.required_deps {
                                            let is_missing = mod_entry.missing_deps.iter().any(|md| md.eq_ignore_ascii_case(dep));
                                            pixel_badge(
                                                ui,
                                                dep,
                                                if is_missing { BERRY_SOFT } else { JUNIMO_SOFT },
                                                if is_missing { BERRY_LO } else { JUNIMO_LO },
                                            );
                                        }
                                        if pixel_chip_button(ui, "依赖关系", PixelBtnStyle::Parchment).clicked() {
                                            self.dep_board_mod_dir = Some(mod_entry.dir_name.clone());
                                        }
                                    });
                                },
                            );
                            if let Some(files) = self.mod_translations.locale_resources(&mod_entry.path, i18n::active_lang()) {
                                if files.is_empty() && mod_entry.translations.is_empty() {
                                    ui.label(RichText::new(resource_title(false)).size(12.0).color(INK_MUTED));
                                } else {
                                    mod_detail_section(
                                        ui,
                                        (&mkey, "translations", i18n::active_lang().code()),
                                        RichText::new(resource_title(!files.is_empty())).size(12.0).color(INK_PRIMARY),
                                        |ui| {
                                            for file in files {
                                                ui.add(egui::Label::new(file.as_str()).truncate());
                                            }
                                            if !mod_entry.translations.is_empty() {
                                                ui.weak(i18n::tr("匹配的翻译包", "匹配的翻譯包", "Matched translation packs"));
                                                for name in &mod_entry.translations {
                                                    ui.add(egui::Label::new(name.as_str()).truncate());
                                                }
                                            }
                                        },
                                    );
                                }
                            }
                        });
                        ui.add_space(6.0);
                    }

                    if let Some(g_idx) = live_gmcm_active {
                        let m = &mut self.gmcm_mods[g_idx];
                        let mid = m.mod_id.clone();

                        // Group options into navigable sections, keeping only sections with interactive controls
                        struct GmcmSec {
                            title: String,
                            indices: Vec<usize>,
                            ctrl_count: usize,
                        }
                        let mut sections: Vec<GmcmSec> = Vec::new();
                        let mut cur_title = i18n::localize_str("常规设置").into_owned();
                        let mut cur_indices: Vec<usize> = Vec::new();
                        let mut cur_ctrls = 0usize;
                        for (idx, opt) in m.options.iter().enumerate() {
                            if opt.kind == "section" {
                                if cur_ctrls > 0 {
                                    sections.push(GmcmSec { title: cur_title, indices: std::mem::take(&mut cur_indices), ctrl_count: cur_ctrls });
                                    cur_ctrls = 0;
                                } else {
                                    cur_indices.clear();
                                }
                                let t = self.translator.cached_label(&opt.name, auto_tr).to_string();
                                cur_title = if t.trim().is_empty() { i18n::localize_str("常规设置").into_owned() } else { t };
                            } else {
                                if opt.is_editable() {
                                    cur_ctrls += 1;
                                }
                                cur_indices.push(idx);
                            }
                        }
                        if cur_ctrls > 0 {
                            sections.push(GmcmSec { title: cur_title, indices: cur_indices, ctrl_count: cur_ctrls });
                        }
                        let total_ctrls: usize = sections.iter().map(|sec| sec.ctrl_count).sum();
                        if self.mod_settings_section_idx > sections.len() {
                            self.mod_settings_section_idx = 0;
                        }

                        let render_option_row = |ui: &mut egui::Ui,
                                                 opt: &mut crate::gmcm::GmcmOption,
                                                 translator: &mut TranslateManager,
                                                 pending: &mut Vec<(String, String, Value)>| {
                            let opt_label = translator.cached_label(&opt.name, auto_tr).to_string();
                            let tip = translator.cached_label(&opt.tooltip, auto_tr).to_string();
                            if opt.kind != "paragraph" && !opt.is_editable() {
                                return;
                            }
                            match opt.kind.as_str() {
                                "paragraph" => {
                                    ui.label(RichText::new(&opt_label).size(12.0).color(INK_MUTED));
                                    ui.add_space(2.0);
                                }
                                "bool" => {
                                    let mut cur = opt.value.as_ref().and_then(Value::as_bool).unwrap();
                                    gmcm_control_row(ui, &opt_label, &tip, |ui| {
                                        if setting_switch(ui, &opt_label, &mut cur).changed() {
                                            opt.value = Some(Value::Bool(cur));
                                            pending.push((mid.clone(), opt.field_id.clone(), Value::Bool(cur)));
                                        }
                                    });
                                }
                                "int" | "float" => {
                                    gmcm_control_row(ui, &opt_label, &tip, |ui| {
                                        if let Some(value) = edit_live_number(ui, &mid, opt, &opt_label) {
                                            opt.value = Some(value.clone());
                                            pending.push((mid.clone(), opt.field_id.clone(), value));
                                        }
                                    });
                                }
                                "text" | "keybind" => {
                                    let cur = opt.value.as_ref().and_then(|v| v.as_str()).unwrap_or("").to_string();
                                    gmcm_control_row(ui, &opt_label, &tip, |ui| {
                                            if let Some(allowed) = opt.allowed_values.as_ref().filter(|choices| !choices.is_empty()) {
                                                let selected = if allowed.contains(&cur) {
                                                    translator.cached_label(opt.choice_label(&cur), auto_tr)
                                                } else {
                                                    cur.as_str()
                                                };
                                                let mut new_choice = None;
                                                egui::ComboBox::from_id_salt(("m_gmcm", &mid, &opt.field_id))
                                                    .selected_text(truncate_ellipsis(selected, 22))
                                                    .width(ui.available_width().clamp(1.0, 150.0))
                                                    .show_ui(ui, |ui| {
                                                        for choice in allowed {
                                                            let shown = translator.cached_label(opt.choice_label(choice), auto_tr);
                                                            if ui.selectable_label(&cur == choice, shown).clicked() && cur != *choice {
                                                                new_choice = Some(choice.clone());
                                                            }
                                                        }
                                                    });
                                                if let Some(choice) = new_choice {
                                                    opt.value = Some(Value::String(choice.clone()));
                                                    pending.push((mid.clone(), opt.field_id.clone(), Value::String(choice)));
                                                }
                                            } else {
                                                // Keep edits through repaints and the three-second schema refresh.
                                                let id = ui.make_persistent_id(("gmcm_edit", &mid, &opt.field_id));
                                                let mut draft = ui.data_mut(|d| d.remove_temp::<String>(id))
                                                    .unwrap_or_else(|| cur.clone());
                                                let (editor, recorded) = if opt.kind == "keybind" {
                                                    super::mod_setting_controls::hotkey::editor(ui, id, &mut draft, opt.keybind_list)
                                                } else {
                                                    (ui.add(egui::TextEdit::singleline(&mut draft).id(id).desired_width(ui.available_width().clamp(50.0, 140.0))), false)
                                                };
                                                if editor.has_focus() {
                                                    ui.data_mut(|d| d.insert_temp(id, draft));
                                                } else if (recorded || editor.lost_focus()) && draft != cur {
                                                    opt.value = Some(Value::String(draft.clone()));
                                                    pending.push((mid.clone(), opt.field_id.clone(), Value::String(draft)));
                                                }
                                            }
                                    });
                                    ui.add_space(3.0);
                                }
                                _ => {}
                            }
                        };

                        if sections.len() >= 2 && !compact {
                            ui.horizontal_top(|ui| {
                                // Left clickable category sidebar
                                ui.vertical(|ui| {
                                    ui.set_width(178.0);
                                    let all_lbl = format!("{} ({total_ctrls})", i18n::localize_str("全部选项"));
                                    if pixel_button_sized(
                                        ui,
                                        &all_lbl,
                                        if self.mod_settings_section_idx == 0 { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                        Vec2::new(168.0, 28.0),
                                    ).clicked() {
                                        self.mod_settings_section_idx = 0;
                                    }
                                    ui.add_space(4.0);
                                    for (s_idx, sec) in sections.iter().enumerate() {
                                        let nav_idx = s_idx + 1;
                                        let lbl = format!("{} ({})", truncate_ellipsis(&sec.title, 11), sec.ctrl_count);
                                        if pixel_button_sized(
                                            ui,
                                            &lbl,
                                            if self.mod_settings_section_idx == nav_idx { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                            Vec2::new(168.0, 28.0),
                                        ).on_hover_text(&sec.title).clicked() {
                                            self.mod_settings_section_idx = nav_idx;
                                        }
                                        ui.add_space(3.0);
                                    }
                                });
                                ui.add_space(8.0);
                                // Right interactive controls pane
                                ui.vertical(|ui| {
                                    ui.set_width(ui.available_width());
                                    if self.mod_settings_section_idx == 0 {
                                        for sec in &sections {
                                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                                pixel_bold_label(ui, &sec.title, 14.0, WOOD_DARK);
                                                ui.add_space(4.0);
                                                for &opt_i in &sec.indices {
                                                    render_option_row(ui, &mut m.options[opt_i], &mut self.translator, &mut pending_gmcm_sets);
                                                }
                                            });
                                            ui.add_space(6.0);
                                        }
                                    } else if let Some(sec) = sections.get(self.mod_settings_section_idx - 1) {
                                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                            pixel_bold_label(ui, &sec.title, 14.5, WOOD_DARK);
                                            ui.add_space(6.0);
                                            for &opt_i in &sec.indices {
                                                render_option_row(ui, &mut m.options[opt_i], &mut self.translator, &mut pending_gmcm_sets);
                                            }
                                        });
                                    }
                                });
                            });
                        } else {
                            if sections.len() >= 2 {
                                let selected = self.mod_settings_section_idx;
                                let selected_label = selected.checked_sub(1)
                                    .and_then(|i| sections.get(i))
                                    .map(|s| truncate_ellipsis(&s.title, 24))
                                    .unwrap_or_else(|| i18n::localize_str("全部选项").into_owned());
                                egui::ComboBox::from_id_salt(("gmcm_section_select", &mid))
                                    .selected_text(selected_label)
                                    .width(ui.available_width().min(230.0))
                                    .show_ui(ui, |ui| {
                                        ui.selectable_value(&mut self.mod_settings_section_idx, 0, i18n::localize_str("全部选项"));
                                        for (idx, sec) in sections.iter().enumerate() {
                                            ui.selectable_value(&mut self.mod_settings_section_idx, idx + 1, truncate_ellipsis(&sec.title, 32))
                                                .on_hover_text(&sec.title);
                                        }
                                    });
                            }
                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                let indices = self.mod_settings_section_idx.checked_sub(1)
                                    .and_then(|i| sections.get(i)).map(|s| s.indices.clone())
                                    .unwrap_or_else(|| (0..m.options.len()).collect());
                                for index in indices {
                                    let opt = &mut m.options[index];
                                    if opt.kind == "section" {
                                        let lbl = self.translator.cached_label(&opt.name, auto_tr).to_string();
                                        ui.add_space(4.0);
                                        pixel_bold_label(ui, &lbl, 14.5, WOOD_DARK);
                                    } else {
                                        render_option_row(ui, opt, &mut self.translator, &mut pending_gmcm_sets);
                                    }
                                }
                            });
                        }

                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            if pixel_button(ui, "恢复默认设置", PixelBtnStyle::Red).clicked() {
                                reset_gmcm_id = Some(mid);
                            }
                            if self.mod_settings_cfg_val.is_some() {
                                if pixel_chip_button(ui, "切换 config.json 编辑", PixelBtnStyle::Parchment).clicked() {
                                    self.mod_settings_force_json = true;
                                }
                            }
                        });
                    } else if title_screen_only {
                        stardew_card(ui, HONEY_SOFT, HONEY_GOLD, |ui| {
                            ui.label(i18n::localize_str("只能在游戏标题界面编辑").as_ref());
                        });
                    } else if self.mod_settings_cfg_val.is_some() {
                        if live_gmcm_idx.is_some() && !has_interactive_gmcm {
                            stardew_card(ui, HONEY_SOFT, HONEY_GOLD, |ui| {
                                ui.label(
                                    RichText::new(i18n::localize_str("伴生 MOD 未返回可编辑的 GMCM 选项。这里仅修改 config.json，不会实时应用。请在游戏内用 GMCM 调整。").as_ref())
                                        .size(12.0)
                                        .color(WOOD_DARK),
                                );
                                if pixel_chip_button(ui, "重新拉取 GMCM 选项", PixelBtnStyle::Gold).clicked() {
                                    self.companion.request_gmcm_mods();
                                }
                            });
                            ui.add_space(6.0);
                        }
                        if let Some(text) = &mut self.mod_settings_json_text {
                            // The dialog owns vertical scrolling. Keep only horizontal
                            // scrolling here for long lines in the JSON editor.
                            let changed = egui::ScrollArea::horizontal()
                                .id_salt("modal_cfg_json_text")
                                .show(ui, |ui| {
                                    ui.add(egui::TextEdit::multiline(text).code_editor()
                                        .desired_width(ui.available_width()).desired_rows(10)).changed()
                                }).inner;
                            if changed {
                                self.mod_settings_json_error = false;
                            }
                        } else {
                            if let Some(val) = &mut self.mod_settings_cfg_val {
                                ui.push_id(&target_dir, |ui| {
                                    render_config_fields(ui, val, &mut self.translator, auto_tr);
                                });
                            }
                        }
                        ui.add_space(10.0);
                        ui.horizontal_wrapped(|ui| {
                            switch_to_visual = raw_view
                                && pixel_chip_button(ui, "可视化编辑", PixelBtnStyle::Parchment).clicked();
                            if !raw_view && pixel_chip_button(ui, "编辑 JSON", PixelBtnStyle::Parchment).clicked() {
                                self.mod_settings_json_text = self.mod_settings_cfg_val.as_ref()
                                    .and_then(|value| serde_json::to_string_pretty(value).ok());
                            }
                            if live_gmcm_idx.is_some() && has_interactive_gmcm {
                                if pixel_chip_button(ui, "返回实时 GMCM", PixelBtnStyle::Gold).clicked() {
                                    self.mod_settings_force_json = false;
                                }
                            }
                        });
                    } else {
                        stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                            if live_gmcm_idx.is_some() && !has_interactive_gmcm {
                                ui.label(i18n::localize_str("伴生 MOD 未返回可编辑的 GMCM 选项。请在游戏内用 GMCM 调整。").as_ref());
                                ui.add_space(6.0);
                                if pixel_chip_button(ui, "重新拉取 GMCM 选项", PixelBtnStyle::Gold).clicked() {
                                    self.companion.request_gmcm_mods();
                                }
                            } else {
                                ui.label(i18n::localize_str("该 Mod 暂无 config.json，且尚未在运行中的游戏注册设置选项。").as_ref());
                                ui.label(RichText::new(i18n::localize_str("提示：首次启动游戏后，支持配置的 Mod 会自动生成 config.json 或接入祝尼魔设置中心。").as_ref()).size(12.5).color(INK_MUTED));
                            }
                        });
                    }
            },
            |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    save = pixel_button(ui, "保存设置", PixelBtnStyle::Green).clicked();
                    if invalid {
                        ui.add(egui::Label::new(RichText::new(i18n::localize_str("JSON 格式无效"))
                            .color(BERRY_LO)).truncate());
                    }
                });
            },
        );

        // Validate the same draft on either action. A malformed draft must never
        // write the previously parsed value, even when Save is always visible.
        let mut save_cfg_now = save;
        if (save || switch_to_visual) && raw_view {
            let parsed = self.mod_settings_json_text.as_deref().and_then(|text| {
                json5::from_str::<Value>(text.trim_start_matches('\u{feff}')).ok()
            });
            if let Some(parsed) = parsed {
                self.mod_settings_cfg_val = Some(parsed);
                self.mod_settings_json_error = false;
                if switch_to_visual {
                    self.mod_settings_json_text = None;
                }
            } else {
                self.mod_settings_json_error = true;
                save_cfg_now = false;
            }
        }

        self.translator.mod_package = None;
        for (mid, fid, val) in pending_gmcm_sets {
            self.companion.set_gmcm_option(mid, fid, val);
        }
        if let Some(mid) = reset_gmcm_id {
            self.companion.reset_gmcm_mod(mid);
        }
        if save_cfg_now {
            if let (Some(p), Some(v)) = (&self.mod_settings_cfg_path, &self.mod_settings_cfg_val) {
                match save_mod_config_json(p, v) {
                    Ok(_) => {
                        self.keybind_map.clear();
                        self.set_status("Mod 设置已保存写入 config.json", false);
                    }
                    Err(e) => self.set_status(e, true),
                }
            }
        }
        if close_modal {
            self.mod_settings_dir = None;
            self.mod_settings_json_text = None;
            self.mod_settings_json_error = false;
        }
    }

    fn mod_library_filter_count(&self) -> usize {
        usize::from(self.filter != FilterTab::All)
            + usize::from(self.category_filter.is_some())
            + usize::from(self.custom_cat_filter.is_some())
            + usize::from(self.tag_filter.is_some())
    }

    fn clear_mod_library_filters(&mut self) {
        self.filter = FilterTab::All;
        self.category_filter = None;
        self.custom_cat_filter = None;
        self.tag_filter = None;
    }

    fn render_mod_library_filter_menu(&mut self, ui: &mut egui::Ui, counts: ModLibraryCounts) {
        ui.horizontal_wrapped(|ui| {
            pixel_bold_label(ui, "筛选", 15.0, INK_PRIMARY);
            if self.mod_library_filter_count() > 0
                && ui.button(i18n::localize_str("清除筛选").as_ref()).clicked()
            {
                self.clear_mod_library_filters();
            }
        });

        mod_toolbar_group(ui, "状态筛选", |ui| {
            for (mode, label, count) in [
                (FilterTab::All, "全部", counts.total),
                (FilterTab::Enabled, "已开启", counts.enabled),
                (FilterTab::Issues, "异常/冲突", counts.issues),
                (FilterTab::Updatable, "可更新", counts.updates),
            ] {
                let text = format!("{} ({count})", i18n::localize_str(label));
                if ui.selectable_label(self.filter == mode, text).clicked() {
                    self.filter = mode;
                }
            }
        });

        mod_toolbar_group(ui, "按类型筛选", |ui| {
            if ui.selectable_label(self.category_filter.is_none(), i18n::localize_str("全部").as_ref()).clicked() {
                self.category_filter = None;
            }
            for cat in [ModCategory::Expansion, ModCategory::Visual, ModCategory::Utility, ModCategory::Other] {
                if ui.selectable_label(self.category_filter == Some(cat), i18n::localize_str(cat.label()).as_ref()).clicked() {
                    self.category_filter = Some(cat);
                }
            }
        });

        if !self.mod_org.custom_categories.is_empty() {
            mod_toolbar_group(ui, "自定义分类", |ui| {
                for cat in &self.mod_org.custom_categories {
                    let active = self.custom_cat_filter.as_ref() == Some(cat);
                    if ui.selectable_label(active, crate::mod_org::display_category(cat)).clicked() {
                        self.custom_cat_filter = (!active).then(|| cat.clone());
                    }
                }
            });
        }
        if !self.mod_org.tags.is_empty() {
            mod_toolbar_group(ui, "标签", |ui| {
                for tag in &self.mod_org.tags {
                    let active = self.tag_filter.as_deref() == Some(tag.id.as_str());
                    if ui.selectable_label(active, &tag.name).clicked() {
                        self.tag_filter = (!active).then(|| tag.id.clone());
                    }
                }
            });
        }

        mod_toolbar_group(ui, "排序:", |ui| {
            for mode in [ModSortMode::NameAsc, ModSortMode::RecentModified, ModSortMode::EnabledFirst] {
                if ui.selectable_label(self.mod_sort == mode, i18n::localize_str(mode.label()).as_ref()).clicked() {
                    self.mod_sort = mode;
                }
            }
        });
    }

    fn mod_library_destinations(&self, total: usize) -> [String; 5] {
        [
            i18n::localize_str(&format!("MOD 列表 ({total})")).into_owned(),
            i18n::localize_str(&format!("MOD 预设方案 ({})", self.preset_store.presets.len())).into_owned(),
            i18n::localize_str("多语言校验 (I18N)").into_owned(),
            if let Some(session) = &self.bisect_session {
                i18n::localize_str(&format!("二分排错 (第{}轮)", session.round)).into_owned()
            } else {
                i18n::localize_str("二分排错向导").into_owned()
            },
            format!("{} ({})", i18n::localize_str("N 网合集"), self.collections.sessions.len()),
        ]
    }

    fn mod_library_more(
        &mut self, ui: &mut egui::Ui, counts: ModLibraryCounts, running: usize,
        label: &str, width: Option<f32>,
    ) -> egui::Response {
        use classic_menu::Entry;
        use LibraryAction::*;
        let width = width.unwrap_or_else(|| mod_toolbar_button_width(ui, label));
        let button = pixel_button_sized(ui, label, PixelBtnStyle::Parchment, Vec2::new(width, 28.0));
        button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        mod_toolbar_focus_outline(ui, &button);
        let id = ui.make_persistent_id("mod_library_more");
        if !button.clicked() && !ui.memory(|m| m.is_popup_open(id)) { return button; }

        let mut rows = Vec::new();
        for (index, name) in self.mod_library_destinations(counts.total).into_iter().enumerate() {
            let mut row = Entry::new(Destination(index), name);
            row.selected = self.mods_sub_tab == index;
            rows.push(row);
        }
        let localized = |action, key: &str| Entry::new(action, i18n::localize_str(key).into_owned());
        let mut tasks = localized(Tasks, "后台任务");
        if running > 0 { tasks.label.push_str(&format!(" ({running})")); }
        tasks.divider = true;
        rows.push(tasks);
        rows.push(localized(Refresh, "刷新目录"));
        if self.mods_sub_tab == 0 {
            for (mode, name) in [
                (LibraryLayout::Tiles, "磁贴视图"),
                (LibraryLayout::List, "列表视图"),
                (LibraryLayout::Gallery, "图片预览"),
            ] {
                let mut row = localized(Layout(mode), name);
                row.divider = mode == LibraryLayout::Tiles;
                row.selected = self.library_layout == mode;
                rows.push(row);
            }
            let mut profiles = localized(Profiles, "库与方案");
            profiles.selected = self.show_lib_profile_drawer;
            rows.push(profiles);
            rows.push(localized(Tags, "管理标签与分类"));
            if counts.updates > 0 { rows.push(localized(Update, "批量更新")); }
            if !self.conflicts.is_empty() { rows.push(localized(Conflicts, "冲突画廊")); }
        }
        if let Some(action) = classic_menu::show(ui, id, &button, &rows) {
            match action {
                Destination(index) => {
                    self.mods_sub_tab = index;
                    if index == 2 && !self.i18n_audit_scanned { self.start_i18n_audit_scan(); }
                }
                Tasks => self.show_bg_tasks_modal = true,
                Refresh => {
                    self.reload_mods();
                    if self.library_dir.is_dir() {
                        self.mods_dir_fingerprint = crate::mods::compute_mods_dir_fingerprint(&self.library_dir);
                    }
                    self.set_status("已手动刷新 MOD 目录并重新校验前置依赖", false);
                }
                Layout(mode) => self.library_layout = mode,
                Profiles => self.show_lib_profile_drawer = !self.show_lib_profile_drawer,
                Tags => self.show_tag_manager_modal = true,
                Update => { self.start_batch_auto_update(); }
                Conflicts => { self.open_conflict_gallery(0, ui.ctx()); }
            }
        }
        button
    }

    fn render_mod_library_toolbar(&mut self, ui: &mut egui::Ui, counts: ModLibraryCounts) -> ModToolbarResponses {
        let running = self.bg_tasks.iter().filter(|t| t.status == BgTaskStatus::Running).count();
        let tools = i18n::localize_str("更多操作");
        let more_label = if running > 0 { format!("{tools} ({running}) ▾") } else { format!("{tools} ▾") };

        if self.mods_sub_tab != 0 {
            let mut result = ModToolbarResponses::default();
            let names = self.mod_library_destinations(counts.total);
            ui.horizontal_wrapped(|ui| {
                if pixel_chip_button(ui, &names[0], PixelBtnStyle::Parchment).clicked() {
                    self.mods_sub_tab = 0;
                }
                ui.add(
                    egui::Label::new(RichText::new(names.get(self.mods_sub_tab).unwrap_or(&names[0])).size(13.0).strong().color(INK_PRIMARY))
                        .truncate(),
                );
                result.more = Some(self.mod_library_more(ui, counts, running, &more_label, None));
            });
            return result;
        }

        let active = self.mod_library_filter_count();
        let filter_text = i18n::localize_str("筛选");
        let filter_label = if active > 0 { format!("{filter_text} ({active}) ▾") } else { format!("{filter_text} ▾") };
        let select_label = i18n::localize_str(if self.multi_select_mode { "退出多选" } else { "多选" });
        let filter_style = if active > 0 { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment };
        let select_style = if self.multi_select_mode { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment };
        let width = ui.available_width().max(1.0);
        let natural = [&*filter_label, select_label.as_ref(), &*more_label]
            .map(|label| mod_toolbar_button_width(ui, label));
        let layout = mod_toolbar_layout(width, natural);
        let [filter_w, select_w, more_w] = layout.action_widths;
        let mut result = ModToolbarResponses::default();

        // Prefer a generous search field on one row with actions. On small
        // panes, give search its own full-width row instead of making it tiny.
        if layout.split_search {
            result.search = Some(pixel_search_box(ui, &mut self.search, "搜索 Mod / 作者…", layout.search_width));
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(MOD_TOOLBAR_GAP, 4.0);
            if !layout.split_search {
                result.search = Some(pixel_search_box(ui, &mut self.search, "搜索 Mod / 作者…", layout.search_width));
            }
            let filter = mod_toolbar_popup(ui, "mod_library_filters", &filter_label, filter_style, Some(filter_w), |ui| {
                self.render_mod_library_filter_menu(ui, counts);
            });
            result.filters = Some(if filter_w < natural[0] { filter.on_hover_text(&filter_label) } else { filter });
            let select = pixel_button_sized(ui, select_label.as_ref(), select_style, Vec2::new(select_w, 28.0));
            select.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, select_label.as_ref()));
            mod_toolbar_focus_outline(ui, &select);
            if select.clicked() {
                self.multi_select_mode = !self.multi_select_mode;
                if !self.multi_select_mode {
                    self.selected_mod_dirs.clear();
                }
            }
            result.select = Some(if select_w < natural[1] { select.on_hover_text(select_label.as_ref()) } else { select });
            let more = self.mod_library_more(
                ui, counts, running, if layout.compact_more { "···" } else { &more_label }, Some(more_w),
            );
            result.more = Some(if layout.compact_more {
                more.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &more_label));
                more.on_hover_text(&more_label)
            } else {
                more
            });
        });

        if self.waiting_for_nxm_before_next_batch && !self.batch_update_queue.is_empty() {
            let label = format!("{} ({})", i18n::localize_str("打开下一个"), self.batch_update_queue.len());
            if pixel_chip_button(ui, &label, PixelBtnStyle::Green).clicked() {
                self.waiting_for_nxm_before_next_batch = false;
                self.pump_batch_update_queue();
            }
        }
        result
    }

    /// Compressed, high-density-content MOD Library with Grid/List mode, Nexus thumbnails, categories,
    /// merged Chinese translations, custom search box, square "查更新" & "添加" buttons, and inline flowchart chain!
    pub(super) fn render_mods_view(&mut self, ui: &mut egui::Ui) {
        if let Some((_, armed_at)) = &self.confirm_delete {
            if armed_at.elapsed() >= Duration::from_secs(5) {
                self.confirm_delete = None;
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(400));
            }
        }
        let conflict_mod_names: std::collections::HashSet<&str> = self
            .conflicts
            .iter()
            .flat_map(|c| [c.mod_a.as_str(), c.mod_b.as_str()])
            .collect();
        let mut issue_mod_dirs: std::collections::HashSet<String> = std::collections::HashSet::new();

        let (mut total, mut enabled_cnt, mut upd_cnt) = (0usize, 0usize, 0usize);
        for m in &self.mods {
            if is_smapi_builtin_mod(m) {
                continue;
            }
            if m.category != ModCategory::Framework && !m.is_unmatched_translation {
                total += 1;
                if m.enabled {
                    enabled_cnt += 1;
                }
            }
            if !m.missing_deps.is_empty()
                || conflict_mod_names.contains(m.name.as_str())
                || self.compat_db.lookup_any(&m.unique_ids).is_some()
            {
                issue_mod_dirs.insert(m.dir_name.clone());
            }
            if self.available_updates.contains_key(&m.dir_name) {
                upd_cnt += 1;
            }
        }
        let issue_cnt = issue_mod_dirs.len();

        // ROW 1: Unified Page Header Banner (1:1 identical title style across all views!)
        let mut do_check_upd = false;
        let mut do_open_add = false;
        page_header_banner(
            ui,
            PixelIcon::Chest,
            "MOD 库",
            |ui| {
                if pixel_button(ui, "+ 添加 Mod", PixelBtnStyle::Green).clicked() {
                    do_open_add = true;
                }
                if pixel_button(ui, "后台查更新", PixelBtnStyle::Gold).clicked() {
                    do_check_upd = true;
                }
            },
        );
        if do_check_upd {
            self.start_silent_batch_update_check();
            self.start_compat_db_sync();
            self.set_status("正在后台静默查更新并同步兼容性库…", false);
        }
        if do_open_add {
            self.open_add_mod_entry();
        }

        self.render_mod_library_toolbar(ui, ModLibraryCounts {
            total, enabled: enabled_cnt, issues: issue_cnt, updates: upd_cnt,
        });
        ui.add_space(6.0);
        if self.mods_sub_tab == 1 {
            self.render_presets_view(ui);
            return;
        }
        if self.mods_sub_tab == 2 {
            self.render_i18n_audit_subview(ui);
            return;
        }
        if self.mods_sub_tab == 3 {
            self.render_bisect_subview(ui);
            return;
        }
        if self.mods_sub_tab == 4 {
            self.render_collections_subview(ui);
            return;
        }
        if let Some(sess) = self.bisect_session.clone() {
            let mut jump_bisect = false;
            let mut abort_bisect = false;
            stardew_card(ui, HONEY_SOFT, BERRY_WARN, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_badge(ui, "二分排错进行中", BERRY_WARN, Color32::WHITE);
                    ui.label(
                        RichText::new(format!(
                            "第 {} 轮 · 剩余嫌疑 {} 个 Mod（原始配置已安全备份）",
                            sess.round,
                            sess.suspects.len()
                        ))
                        .size(12.0)
                        .strong()
                        .color(INK_PRIMARY),
                    );
                    if pixel_chip_button(ui, "回到二分向导", PixelBtnStyle::Green).clicked() {
                        jump_bisect = true;
                    }
                    if pixel_chip_button(ui, "中止并恢复原配置", PixelBtnStyle::Parchment).clicked() {
                        abort_bisect = true;
                    }
                });
            });
            ui.add_space(6.0);
            if jump_bisect {
                self.mods_sub_tab = 3;
                return;
            }
            if abort_bisect {
                self.finish_bisect_and_restore();
            }
        }

        // Protected Collection Read-Only Profile Banner + One-Click Clone
        if self.profiles.is_active_protected() {
            let active_name = self.profiles.active().name.clone();
            let active_id = self.profiles.active_profile_id.clone();
            let mut do_clone = false;
            stardew_card(ui, HONEY_SOFT, GOLD_COIN, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_badge(ui, "受保护只读配置", GOLD_COIN, WOOD_OUTLINE);
                    ui.label(
                        RichText::new(format!(
                            "当前处于合集受保护配置「{active_name}」，已锁定防误改，方便后续无痛跟随合集作者更新。"
                        ))
                        .size(12.5)
                        .color(INK_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pixel_chip_button(ui, "一键克隆为自由配置", PixelBtnStyle::Green).clicked() {
                            do_clone = true;
                        }
                    });
                });
            });
            ui.add_space(6.0);
            if do_clone {
                if self.profiles.clone_profile(&active_id, None).is_some() {
                    self.reload_mods();
                    self.set_status("已一键克隆出自由可编辑配置，现在可以随意增删个人 Mod！", false);
                }
            }
        }

        self.render_view_first_time_guide(ui, "mods", !self.mods.is_empty());

        // Single collapsible 「健康预警条」 merging missing deps, SMAPI compat warnings, and mod conflicts
        let mut missing_map: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        if issue_cnt > 0 {
            for m in &self.mods {
                for dep in &m.missing_deps {
                    *missing_map.entry(dep.clone()).or_insert(0) += 1;
                }
            }
        }
        let compat_flagged: usize = self
            .mods
            .iter()
            .filter(|m| self.compat_db.lookup_any(&m.unique_ids).is_some())
            .count();
        let conflict_cnt = self.conflicts.len();
        let health_issue_types = usize::from(!missing_map.is_empty())
            + usize::from(compat_flagged > 0)
            + usize::from(conflict_cnt > 0);
        if health_issue_types > 0 {
            let mut dep_to_install: Option<String> = None;
            let mut open_conflict_gal = false;
            stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_badge(ui, "健康预警", BERRY_WARN, Color32::WHITE);
                    let mut parts: Vec<String> = Vec::new();
                    if !missing_map.is_empty() {
                        parts.push(format!("缺前置 {} 项", missing_map.len()));
                    }
                    if compat_flagged > 0 {
                        parts.push(format!("兼容性预警 {compat_flagged} 个"));
                    }
                    if conflict_cnt > 0 {
                        parts.push(format!("Mod 冲突 {conflict_cnt} 处"));
                    }
                    ui.label(RichText::new(parts.join(" · ")).size(12.0).strong().color(INK_PRIMARY));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let toggle_lbl = if self.mods_health_alerts_expanded { "收起详情 ▴" } else { "展开详情 ▾" };
                        if pixel_chip_button(ui, toggle_lbl, PixelBtnStyle::Parchment).clicked() {
                            self.mods_health_alerts_expanded = !self.mods_health_alerts_expanded;
                        }
                        if conflict_cnt > 0 && pixel_chip_button(ui, "冲突画廊", PixelBtnStyle::Red).clicked() {
                            open_conflict_gal = true;
                        }
                    });
                });
                if self.mods_health_alerts_expanded {
                    ui.add_space(6.0);
                    if !missing_map.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            pixel_badge(ui, "缺失前置", BERRY_WARN, Color32::WHITE);
                            for (dep_id, cnt) in missing_map.iter().take(6) {
                                ui.label(RichText::new(format!("{dep_id} (影响 {cnt} 个)")).size(12.0).color(INK_PRIMARY));
                                if pixel_chip_button(ui, "一键安装", PixelBtnStyle::Green).clicked() {
                                    dep_to_install = Some(dep_id.clone());
                                }
                            }
                        });
                    }
                    if compat_flagged > 0 {
                        ui.horizontal_wrapped(|ui| {
                            pixel_badge(ui, "兼容性", WOOD_DARK, Color32::WHITE);
                            ui.label(
                                RichText::new(format!(
                                    "{compat_flagged} 个 Mod 被标记为「已失效 / 已废弃 / 需非官方更新」，已在卡片标出。"
                                ))
                                .size(12.0)
                                .color(INK_PRIMARY),
                            );
                        });
                    }
                    if conflict_cnt > 0 {
                        ui.horizontal_wrapped(|ui| {
                            pixel_badge(ui, "排斥冲突", BERRY_WARN, Color32::WHITE);
                            ui.label(
                                RichText::new(format!(
                                    "检测到 {conflict_cnt} 处冲突（{} ⇄ {}）",
                                    self.conflicts[0].mod_a, self.conflicts[0].mod_b
                                ))
                                .size(12.0)
                                .color(BERRY_LO),
                            );
                        });
                    }
                }
            });
            ui.add_space(6.0);
            if let Some(dep_id) = dep_to_install {
                self.install_or_open_missing_dep(&dep_id);
            }
            if open_conflict_gal {
                self.open_conflict_gallery(0, ui.ctx());
            }
        }

        // Hidden-by-default Library & Profile Switcher Drawer
        let mut need_reload = false;
        if self.show_lib_profile_drawer {
            ui.add_space(6.0);
            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(i18n::localize_str("文档库:").as_ref());
                    let cur_lib = self
                        .config
                        .libraries
                        .iter()
                        .find(|l| Some(&l.id) == self.config.active_library_id.as_ref())
                        .map(|l| l.name.clone())
                        .unwrap_or_else(|| "默认库".into());
                    egui::ComboBox::from_id_salt("lib_sel")
                        .selected_text(cur_lib)
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            let cur_id = self.config.active_library_id.clone();
                            for l in self.config.libraries.clone() {
                                if ui.selectable_label(cur_id.as_deref() == Some(&l.id), &l.name).clicked() {
                                    self.config.active_library_id = Some(l.id);
                                    self.config.save();
                                    need_reload = true;
                                }
                            }
                        });
                    if pixel_chip_button(ui, "+ 库", PixelBtnStyle::Parchment).clicked() {
                        self.add_library_dialog();
                    }

                    ui.label(i18n::localize_str("隔离方案:").as_ref());
                    let cur_prof = self.profiles.active().name.clone();
                    egui::ComboBox::from_id_salt("prof_sel")
                        .selected_text(cur_prof)
                        .width(150.0)
                        .show_ui(ui, |ui| {
                            let active_id = self.profiles.active_profile_id.clone();
                            for p in self.profiles.profiles.clone() {
                                if ui.selectable_label(active_id == p.id, &p.name).clicked() {
                                    match self.apply_profile_choice(Some(p.id)) {
                                        Ok(changed) => need_reload |= changed,
                                        Err(reason) => self.set_status(reason, true),
                                    }
                                }
                            }
                        });
                    if pixel_chip_button(ui, "+ 新方案", PixelBtnStyle::Parchment).clicked() {
                        self.show_new_profile_bar = !self.show_new_profile_bar;
                    }
                    if pixel_chip_button(ui, "一键克隆", PixelBtnStyle::Gold).clicked() {
                        let aid = self.profiles.active_profile_id.clone();
                        if self.profiles.clone_profile(&aid, None).is_some() {
                            need_reload = true;
                            self.set_status("已一键克隆当前配置为自由可编辑方案", false);
                        }
                    }
                    if !self.profiles.is_active_protected() {
                        if pixel_chip_button(ui, "全开", PixelBtnStyle::Green).clicked() {
                            self.profiles.active_mut().enabled_mods =
                                self.mods.iter().map(|m| m.dir_name.clone()).collect();
                            self.profiles.save();
                            need_reload = true;
                        }
                        if pixel_chip_button(ui, "全关", PixelBtnStyle::Parchment).clicked() {
                            let prev = self.profiles.active().enabled_mods.clone();
                            if !prev.is_empty() {
                                let prof_id = self.profiles.active_profile_id.clone();
                                self.disable_all_undo = Some((prof_id, prev, Instant::now()));
                                self.profiles.active_mut().enabled_mods.clear();
                                self.profiles.save();
                                need_reload = true;
                                self.set_status("已关闭当前方案全部 Mod（10 秒内可撤销）", false);
                            }
                        }
                    }
                });

                if self.show_new_profile_bar {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.add_sized(
                            Vec2::new(190.0, 26.0),
                            egui::TextEdit::singleline(&mut self.new_profile_name).hint_text(i18n::localize_str("新方案名称").as_ref()),
                        );
                        pixel_checkbox(ui, &mut self.new_profile_copy_current, "复制当前启用项");
                        if pixel_chip_button(ui, "创建", PixelBtnStyle::Green).clicked()
                            && !self.new_profile_name.trim().is_empty()
                        {
                            match self.apply_profile_choice(None) {
                                Ok(changed) => need_reload |= changed,
                                Err(reason) => self.set_status(reason, true),
                            }
                        }
                    });
                }
            });
        }
        if need_reload {
            self.reload_mods();
        }

        if let Some((prof_id, prev_mods, at)) = self.disable_all_undo.clone() {
            let elapsed = at.elapsed().as_secs_f32();
            if elapsed >= 10.0 {
                self.disable_all_undo = None;
            } else {
                let remain = (10.0 - elapsed).ceil() as u32;
                ui.ctx().request_repaint_after(Duration::from_millis(250));
                ui.add_space(6.0);
                let mut do_undo = false;
                let mut do_dismiss = false;
                stardew_card(ui, HONEY_SOFT, GOLD_COIN, |ui| {
                    ui.horizontal(|ui| {
                        pixel_badge(ui, &format!("{remain}s"), GOLD_COIN, INK_PRIMARY);
                        ui.label(
                            RichText::new(format!(
                                "{} ({})",
                                i18n::localize_str("已清空当前方案启用列表，误点可立即恢复"),
                                prev_mods.len()
                            ))
                            .size(12.5)
                            .color(INK_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "关闭", PixelBtnStyle::Parchment).clicked() {
                                do_dismiss = true;
                            }
                            let undo_lbl = format!("{} ({})", i18n::localize_str("撤销全关"), prev_mods.len());
                            if pixel_chip_button(ui, &undo_lbl, PixelBtnStyle::Green).clicked() {
                                do_undo = true;
                            }
                        });
                    });
                });
                if do_undo {
                    if let Some(p) = self.profiles.profiles.iter_mut().find(|p| p.id == prof_id) {
                        p.enabled_mods = prev_mods;
                        self.profiles.save();
                        self.reload_mods();
                        self.set_status("已撤销全关并恢复先前的 Mod 启用状态", false);
                    }
                    self.disable_all_undo = None;
                } else if do_dismiss {
                    self.disable_all_undo = None;
                }
            }
        }

        // Filtered Indices: Main Gameplay / Functional / CP Visual Mods (hiding SMAPI built-ins & separating System Frameworks)
        let query = self.search.trim().to_lowercase();
        let filtered: Vec<usize> = self
            .mods
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                if is_smapi_builtin_mod(m) || m.category == ModCategory::Framework {
                    return false;
                }
                let tab_ok = match self.filter {
                    FilterTab::All => true,
                    FilterTab::Enabled => m.enabled,
                    FilterTab::Issues => issue_mod_dirs.contains(&m.dir_name),
                    FilterTab::Updatable => self.available_updates.contains_key(&m.dir_name),
                };
                let cat_ok = self.category_filter.map(|c| m.category == c).unwrap_or(true);
                let mkey = m.unique_ids.first().map(|s| s.as_str()).unwrap_or(&m.dir_name);
                let meta = self.mod_org.get_meta(mkey);
                let custom_cat_ok = match &self.custom_cat_filter {
                    None => true,
                    Some(cf) => meta.and_then(|x| x.custom_category.as_deref()) == Some(cf.as_str()),
                };
                let tag_ok = match &self.tag_filter {
                    None => true,
                    Some(tf) => meta.map(|x| x.tags.iter().any(|t| t == tf)).unwrap_or(false),
                };
                let q_ok = query.is_empty() || m.search_haystack.contains(&query);
                tab_ok && cat_ok && custom_cat_ok && tag_ok && q_ok
            })
            .map(|(i, _)| i)
            .collect();
        let mut filtered = filtered;
        match self.mod_sort {
            ModSortMode::NameAsc => {
                filtered.sort_by(|&a, &b| {
                    self.mods[a]
                        .name
                        .to_lowercase()
                        .cmp(&self.mods[b].name.to_lowercase())
                });
            }
            ModSortMode::RecentModified => {
                filtered.sort_by(|&a, &b| {
                    self.mods[b]
                        .modified_unix
                        .cmp(&self.mods[a].modified_unix)
                        .then_with(|| self.mods[a].name.to_lowercase().cmp(&self.mods[b].name.to_lowercase()))
                });
            }
            ModSortMode::EnabledFirst => {
                filtered.sort_by(|&a, &b| {
                    self.mods[b]
                        .enabled
                        .cmp(&self.mods[a].enabled)
                        .then_with(|| self.mods[a].name.to_lowercase().cmp(&self.mods[b].name.to_lowercase()))
                });
            }
        }

        // System / Core Framework Mods (placed in discreet bottom collapsible area)
        let framework_indices: Vec<usize> = self
            .mods
            .iter()
            .enumerate()
            .filter(|(_, m)| {
                !is_smapi_builtin_mod(m)
                    && m.category == ModCategory::Framework
                    && (self.filter != FilterTab::Issues || issue_mod_dirs.contains(&m.dir_name))
                    && (query.is_empty() || m.search_haystack.contains(&query))
            })
            .map(|(i, _)| i)
            .collect();

        let mut action_toggle: Option<usize> = None;
        let mut action_delete: Option<usize> = None;
        let mut action_update: Option<(String, Option<u64>)> = None;
        let mut action_skin: Option<(String, PathBuf)> = None;
        let mut action_mod_settings: Option<String> = None;
        let mut action_edit_org: Option<(String, String)> = None;
        let mut chain_enable_dir: Option<String> = None;
        let mut chain_install_dep: Option<(String, Option<u64>)> = None;

        if self.multi_select_mode {
            let mut batch_enable = false;
            let mut batch_disable = false;
            let mut batch_delete = false;
            stardew_card(ui, HONEY_SOFT, JUNIMO_GREEN, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(MOD_TOOLBAR_GAP, 4.0);
                    let sel_cnt = self.selected_mod_dirs.len();
                    pixel_badge(ui, &format!("已选 {sel_cnt} 个 Mod"), JUNIMO_SOFT, JUNIMO_LO);
                    if pixel_chip_button(ui, "全选", PixelBtnStyle::Parchment).clicked() {
                        for &i in &filtered {
                            self.selected_mod_dirs.insert(self.mods[i].dir_name.clone());
                        }
                    }
                    if pixel_chip_button(ui, "取消全选", PixelBtnStyle::Parchment).clicked() {
                        self.selected_mod_dirs.clear();
                    }
                    if sel_cnt > 0 {
                        if pixel_chip_button(ui, "批量启用", PixelBtnStyle::Green).clicked() {
                            batch_enable = true;
                        }
                        if pixel_chip_button(ui, "批量禁用", PixelBtnStyle::Gold).clicked() {
                            batch_disable = true;
                        }
                        if pixel_chip_button(ui, "批量删除", PixelBtnStyle::Red).clicked() {
                            batch_delete = true;
                        }
                    }
                });
            });
            ui.add_space(6.0);
            if batch_enable || batch_disable {
                if self.profiles.is_active_protected() {
                    self.set_status(
                        "当前为受保护的合集专属方案，请先点击「一键克隆为自定义方案」后再批量修改",
                        true,
                    );
                } else {
                    let dirs: Vec<String> = self.selected_mod_dirs.iter().cloned().collect();
                    for d in &dirs {
                        self.profiles.set_enabled_in_active(d, batch_enable);
                    }
                    self.reload_mods();
                    self.set_status(
                        format!(
                            "{} {} 个 Mod",
                            if batch_enable { crate::i18n::localize_str("批量启用") } else { crate::i18n::localize_str("批量禁用") },
                            dirs.len()
                        ),
                        false,
                    );
                }
            } else if batch_delete {
                let targets: Vec<(String, String)> = self
                    .selected_mod_dirs
                    .iter()
                    .filter_map(|d| {
                        self.mods
                            .iter()
                            .find(|x| &x.dir_name == d)
                            .map(|m| (m.dir_name.clone(), m.name.clone()))
                    })
                    .collect();
                if !targets.is_empty() {
                    self.pending_batch_delete = Some((targets, false));
                }
            }
        }

        let controls = ModCardControls::new(ui, self.config.classic_mod_action_display);
        let mut card_actions = Vec::new();
        let total_filtered = filtered.len();
        egui::ScrollArea::vertical()
            .id_salt("mods_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if filtered.is_empty() && framework_indices.is_empty() {
                    ui.add_space(40.0);
                    ui.vertical_centered(|ui| {
                        ui.label(RichText::new(crate::i18n::localize_str("暂无匹配 Mod，点击右上角「添加」或直接拖入文件").as_ref()).color(INK_MUTED));
                    });
                    return;
                }
                if filtered.is_empty() && !framework_indices.is_empty() {
                    self.show_framework_drawer = true;
                }

                // High-performance viewport culling for large Collections (500–2000+ mods stay locked at 60fps!)
                let clip_min_y = ui.clip_rect().top() - 320.0;
                let clip_max_y = ui.clip_rect().bottom() + 320.0;

                if self.library_layout != LibraryLayout::List {
                    let gallery = self.library_layout == LibraryLayout::Gallery;
                    // Keep the grid within its pane even when the user zooms in.
                    let avail_w = ui.available_width();
                    let tgap = 7.0;
                    let cols: usize = if avail_w >= 860.0 { 3 } else if avail_w >= 480.0 { 2 } else { 1 };
                    let tile_w = (avail_w - tgap * (cols as f32 - 1.0)) / cols as f32;
                    let orig_col = Color32::from_rgb(138, 96, 56);

                    for row_chunk in filtered.chunks(cols) {
                        let any_thumb_in_row = !gallery && row_chunk
                            .iter()
                            .any(|&i| self.mods[i].cover_nexus_id.and_then(|id| self.thumb_textures.get(&id)).is_some());
                        let any_tags_in_row = row_chunk.iter().any(|&i| {
                            let mk = self.mods[i].unique_ids.first().cloned().unwrap_or_else(|| self.mods[i].dir_name.clone());
                            self.mod_org.get_meta(&mk).map(|um| um.custom_category.is_some() || !um.tags.is_empty()).unwrap_or(false)
                        });
                        // One budget for painted and culled rows, so large libraries
                        // don't jump when a compact card enters the viewport.
                        let control_rows = row_chunk.iter().map(|&idx| {
                            controls.rows(tile_w - 25.0, ModCardControls::actions(&self.mods[idx], false, self.available_updates.contains_key(&self.mods[idx].dir_name)))
                                .max(controls.rows(tile_w - 25.0, ModCardControls::actions(&self.mods[idx], true, false)))
                        }).max().unwrap_or(1);
                        let est_row_h = compact_mod_grid_row_height(any_thumb_in_row, any_tags_in_row)
                            + if gallery { GALLERY_HEIGHT + 7.0 } else { 0.0 }
                            + (control_rows.saturating_sub(1) as f32) * (MOD_ACTION_HEIGHT + 3.0);
                        let row_has_expanded = row_chunk.iter().any(|&i| {
                            self.expanded_chain_dir.as_deref() == Some(self.mods[i].dir_name.as_str())
                        });
                        let cur_y = ui.cursor().top();
                        if !row_has_expanded && total_filtered > 45 && (cur_y + est_row_h < clip_min_y || cur_y > clip_max_y) {
                            ui.allocate_space(Vec2::new(avail_w, est_row_h + tgap));
                            continue;
                        }
                        let tile_h = est_row_h;

                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = tgap;
                            for &idx in row_chunk {
                                let m = &self.mods[idx];
                                let texture = m.cover_nexus_id.and_then(|id| self.thumb_textures.get(&id));
                                let has_upd = self.available_updates.contains_key(&m.dir_name);
                                let cat_color = category_color(m.category);
                                let fill = if m.enabled { PARCHMENT_INPUT } else { Color32::from_rgb(220, 206, 182) };
                                let is_card_sel = self.multi_select_mode && self.selected_mod_dirs.contains(&m.dir_name);
                                let (disp_name, orig_name) = self.translator.get_pair(&m.name, self.config.auto_translate_zh);

                                let card_clicked = metro_tile_interactive(
                                    ui,
                                    egui::Id::new(("mod_grid_card", &m.dir_name)),
                                    tile_w,
                                    tile_h,
                                    fill,
                                    is_card_sel,
                                    Some(cat_color),
                                    |ui| {
                                    // Pixel action icons keep their 26×24 hit area. Reduce
                                    // only vertical gaps and the now-unused padding below.
                                    ui.spacing_mut().item_spacing.y = 3.0;
                                    ui.spacing_mut().interact_size.y = 0.0;

                                    // Optional Nexus Cover Art Banner
                                    if gallery {
                                        let cover = gallery_cover(ui, texture);
                                        if let Some(id) = gallery_request(
                                            self.library_layout, m.cover_nexus_id, texture.is_some(), ui.is_rect_visible(cover),
                                        ) {
                                            self.thumb_mgr.request(id, &self.config.nexus_api_key);
                                        }
                                    } else if let Some(tex) = texture {
                                        let img_w = ui.available_width();
                                        ui.image((tex.id(), Vec2::new(img_w, 72.0)));
                                        ui.add_space(4.0);
                                    }

                                    // Zone 1: Toggle, category, and status.
                                    ui.horizontal(|ui| {
                                        if self.multi_select_mode {
                                            let mut is_sel = self.selected_mod_dirs.contains(&m.dir_name);
                                            if pixel_checkbox(ui, &mut is_sel, "").clicked() {
                                                if is_sel {
                                                    self.selected_mod_dirs.insert(m.dir_name.clone());
                                                } else {
                                                    self.selected_mod_dirs.remove(&m.dir_name);
                                                }
                                            }
                                        } else if toggle_switch(ui, m.enabled).clicked() {
                                            action_toggle = Some(idx);
                                        }
                                        pixel_badge(ui, m.category.label(), cat_color, Color32::WHITE);
                                        render_locale_badge(ui, self.mod_translations.locale_resources(&m.path, i18n::active_lang()));
                                        if has_upd {
                                            pixel_badge(ui, "可更新", HONEY_SOFT, WOOD_DARK);
                                        }
                                        if !m.missing_deps.is_empty() {
                                            pixel_badge(ui, "缺前置", BERRY_SOFT, BERRY_LO);
                                        }
                                        if let Some(ce) = self.compat_db.lookup_any(&m.unique_ids) {
                                            let (bg, fg) = match ce.status {
                                                CompatStatus::Broken => (BERRY_WARN, Color32::WHITE),
                                                CompatStatus::Obsolete => (HONEY_SOFT, WOOD_DARK),
                                                CompatStatus::UnofficialUpdate => (Color32::from_rgb(218, 232, 250), Color32::from_rgb(28, 72, 148)),
                                                CompatStatus::Ok => (JUNIMO_SOFT, JUNIMO_LO),
                                            };
                                            pixel_badge(ui, ce.status.label_cn(), bg, fg)
                                                .on_hover_text(format!("{}
{}", ce.name, ce.summary));
                                        }
                                    });

                                    // Zone 2: Preset Pixel Icon + Bold Title + Custom Category & Colored Tags
                                    let mkey = m
                                        .unique_ids
                                        .first()
                                        .cloned()
                                        .unwrap_or_else(|| m.dir_name.clone());
                                    let umeta = self.mod_org.get_meta(&mkey).cloned();
                                    ui.horizontal(|ui| {
                                        if let Some(icon) = umeta.as_ref().and_then(|x| x.icon) {
                                            draw_mod_badge_icon(ui, icon, 1.5);
                                        }
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&disp_name)
                                                    .size(14.5)
                                                    .strong()
                                                    .color(if m.enabled { INK_PRIMARY } else { INK_MUTED }),
                                            )
                                            .truncate(),
                                        ).on_hover_text(&disp_name);
                                    });
                                    if let Some(ref um) = umeta {
                                        if um.custom_category.is_some() || !um.tags.is_empty() {
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                if let Some(ref cc) = um.custom_category {
                                                    pixel_badge(ui, &crate::mod_org::display_category(cc), HONEY_SOFT, WOOD_DARK);
                                                }
                                                for tid in um.tags.iter().take(3) {
                                                    if let Some(td) = self.mod_org.tags.iter().find(|t| &t.id == tid) {
                                                        pixel_badge(
                                                            ui,
                                                            &td.name,
                                                            Color32::from_rgb(td.color[0], td.color[1], td.color[2]),
                                                            Color32::WHITE,
                                                        );
                                                    }
                                                }
                                            });
                                        }
                                    }

                                    let (context, color) = match orig_name.as_deref() {
                                        Some(orig) => (orig, orig_col),
                                        None if !m.author.is_empty() => (m.author.as_str(), INK_MUTED),
                                        None => ("", INK_MUTED),
                                    };
                                    render_mod_card_meta(ui, &m.version, context, color);
                                    let confirm = self.confirm_delete.as_ref()
                                        .is_some_and(|(dir, _)| dir == &m.dir_name);
                                    if let Some(action) = controls.render(ui, m, confirm, has_upd) {
                                        card_actions.push((idx, action));
                                    }
                                });
                                if card_clicked {
                                    if self.multi_select_mode {
                                        if !self.selected_mod_dirs.remove(&m.dir_name) {
                                            self.selected_mod_dirs.insert(m.dir_name.clone());
                                        }
                                    } else {
                                        action_mod_settings = Some(m.dir_name.clone());
                                    }
                                }
                            }
                        });
                        ui.add_space(tgap);

                        // Inline Horizontal Flowchart right beneath the row if any Mod in this row has chain expanded!
                        for &idx in row_chunk {
                            let m = &self.mods[idx];
                            if self.expanded_chain_dir.as_deref() == Some(m.dir_name.as_str()) {
                                render_inline_flowchart(
                                    ui,
                                    &self.mods,
                                    m,
                                    &mut chain_enable_dir,
                                    &mut chain_install_dep,
                                );
                                ui.add_space(tgap);
                            }
                        }
                    }
                } else {
                    // List Mode with viewport culling (O(1) per-frame cost on 1000+ mod collections)
                    let list_avail_w = ui.available_width();
                    let estimated_list_row_h = 62.0;
                    for &idx in &filtered {
                        let m = &self.mods[idx];
                        let is_expanded = self.expanded_chain_dir.as_deref() == Some(m.dir_name.as_str());
                        let cur_y = ui.cursor().top();
                        if !is_expanded && total_filtered > 45 && (cur_y + estimated_list_row_h < clip_min_y || cur_y > clip_max_y) {
                            ui.allocate_space(Vec2::new(list_avail_w, estimated_list_row_h));
                            continue;
                        }
                        let cat_color = category_color(m.category);
                        let fill = if m.enabled { PARCHMENT_INPUT } else { Color32::from_rgb(220, 206, 182) };
                        let is_card_sel = self.multi_select_mode && self.selected_mod_dirs.contains(&m.dir_name);

                        let list_card_clicked = stardew_mod_card_interactive(
                            ui,
                            egui::Id::new(("mod_list_card", &m.dir_name)),
                            fill,
                            is_card_sel,
                            cat_color,
                            |ui| {
                            let confirm = self.confirm_delete.as_ref().is_some_and(|(dir, _)| dir == &m.dir_name);
                            let has_upd = self.available_updates.contains_key(&m.dir_name);
                            let control_width = controls.strip_width(ModCardControls::actions(m, confirm, has_upd));
                            let side_by_side = ui.available_width() >= 210.0 + control_width;
                            ui.horizontal_top(|ui| {
                                if self.multi_select_mode {
                                    let mut is_sel = self.selected_mod_dirs.contains(&m.dir_name);
                                    if pixel_checkbox(ui, &mut is_sel, "").clicked() {
                                        if is_sel {
                                            self.selected_mod_dirs.insert(m.dir_name.clone());
                                        } else {
                                            self.selected_mod_dirs.remove(&m.dir_name);
                                        }
                                    }
                                } else if toggle_switch(ui, m.enabled).clicked() {
                                    action_toggle = Some(idx);
                                }
                                ui.add_space(4.0);
                                let entry_width = (ui.available_width() - if side_by_side { control_width + 8.0 } else { 0.0 }).max(1.0);
                                ui.allocate_ui_with_layout(Vec2::new(entry_width, 0.0), Layout::top_down(Align::LEFT), |ui| {
                                    ui.set_width(entry_width);
                                    ui.horizontal_wrapped(|ui| {
                                        let mkey = m
                                            .unique_ids
                                            .first()
                                            .cloned()
                                            .unwrap_or_else(|| m.dir_name.clone());
                                        let umeta = self.mod_org.get_meta(&mkey).cloned();
                                        if let Some(icon) = umeta.as_ref().and_then(|x| x.icon) {
                                            draw_mod_badge_icon(ui, icon, 1.5);
                                        }
                                        let (display_name, orig_name) = self.translator.get_pair(&m.name, self.config.auto_translate_zh);
                                        pixel_bold_label(ui, &display_name, 14.5, if m.enabled { INK_PRIMARY } else { INK_MUTED });
                                        if let Some(ref um) = umeta {
                                            if let Some(ref cc) = um.custom_category {
                                                pixel_badge(ui, &crate::mod_org::display_category(cc), HONEY_SOFT, WOOD_DARK);
                                            }
                                            for tid in &um.tags {
                                                if let Some(td) = self.mod_org.tags.iter().find(|t| &t.id == tid) {
                                                    pixel_badge(
                                                        ui,
                                                        &td.name,
                                                        Color32::from_rgb(td.color[0], td.color[1], td.color[2]),
                                                        Color32::WHITE,
                                                    );
                                                }
                                            }
                                        }
                                        if let Some(orig) = orig_name {
                                            ui.label(RichText::new(orig).size(11.5).color(Color32::from_rgb(138, 96, 56)));
                                        }
                                        pixel_badge(ui, m.category.label(), cat_color, Color32::WHITE);
                                        render_locale_badge(ui, self.mod_translations.locale_resources(&m.path, i18n::active_lang()));
                                        if !m.missing_deps.is_empty() {
                                            pixel_badge(ui, "缺前置", BERRY_SOFT, BERRY_LO);
                                        }
                                    });
                                    render_mod_card_meta(ui, &m.version, &m.author, INK_MUTED);
                                });
                                if side_by_side {
                                    if let Some(action) = controls.render(ui, m, confirm, has_upd) {
                                        card_actions.push((idx, action));
                                    }
                                }
                            });
                            if !side_by_side {
                                if let Some(action) = controls.render(ui, m, confirm, has_upd) {
                                    card_actions.push((idx, action));
                                }
                            }
                        });
                        if list_card_clicked {
                            if self.multi_select_mode {
                                if !self.selected_mod_dirs.remove(&m.dir_name) {
                                    self.selected_mod_dirs.insert(m.dir_name.clone());
                                }
                            } else {
                                action_mod_settings = Some(m.dir_name.clone());
                            }
                        }
                        if self.expanded_chain_dir.as_deref() == Some(m.dir_name.as_str()) {
                            ui.add_space(4.0);
                            render_inline_flowchart(
                                ui,
                                &self.mods,
                                m,
                                &mut chain_enable_dir,
                                &mut chain_install_dep,
                            );
                        }
                        ui.add_space(6.0);
                    }
                }

                // Discreet, low-profile collapsible section for System / Core Framework Mods
                ui.add_space(18.0);
                let fw_total = framework_indices.len();
                let fw_enabled = framework_indices.iter().filter(|&&i| self.mods[i].enabled).count();
                Frame::new()
                    .fill(PARCHMENT_DIM)
                    .corner_radius(CornerRadius::ZERO)
                    .stroke(Stroke::new(1.5_f32, WOOD_BORDER))
                    .inner_margin(Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let arrow = if self.show_framework_drawer { "▾" } else { "▸" };
                            let header_resp = ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(format!(
                                            "{arrow} 底层前置框架 ({fw_total} 个 · 已启用 {fw_enabled} 个)  ·  系统依赖项，平时无需关注"
                                        ))
                                        .size(12.5)
                                        .color(INK_MUTED),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            if header_resp.clicked() {
                                self.show_framework_drawer = !self.show_framework_drawer;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "基础前置安装", PixelBtnStyle::Parchment)
                                    .on_hover_text(i18n::localize_str("一键检查并安装 Content Patcher、SpaceCore、FTM、AT、FS、MEEP 等常用底层前置").as_ref())
                                    .clicked()
                                {
                                    self.show_essentials_modal = true;
                                }
                            });
                        });

                        if self.show_framework_drawer {
                            ui.add_space(8.0);
                            if framework_indices.is_empty() {
                                ui.label(
                                    RichText::new(i18n::localize_str("当前尚未安装底层前置框架，可点击右侧「基础前置安装」一键补齐。").as_ref())
                                        .size(12.0)
                                        .color(INK_MUTED),
                                );
                            } else {
                                for &idx in &framework_indices {
                                    let m = &self.mods[idx];
                                    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                        ui.horizontal(|ui| {
                                            if toggle_switch(ui, m.enabled).clicked() {
                                                action_toggle = Some(idx);
                                            }
                                            ui.add_space(4.0);
                                            let display_name = self
                                                .translator
                                                .cached_label(&m.name, self.config.auto_translate_zh)
                                                .to_string();
                                            pixel_bold_label(
                                                ui,
                                                &display_name,
                                                13.5,
                                                if m.enabled { INK_PRIMARY } else { INK_MUTED },
                                            );
                                            ui.label(
                                                RichText::new(installed_mod_version(&m.version).as_ref())
                                                    .size(11.5)
                                                    .color(INK_MUTED),
                                            );
                                            if self.available_updates.contains_key(&m.dir_name) {
                                                pixel_badge(ui, "可更新", HONEY_SOFT, WOOD_DARK);
                                            }
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if self.confirm_delete.as_ref().map(|(d, _)| d.as_str()) == Some(m.dir_name.as_str()) {
                                                    if pixel_chip_button(ui, "×", PixelBtnStyle::Parchment).clicked() {
                                                        self.confirm_delete = None;
                                                    }
                                                    if pixel_chip_button(ui, "确认删", PixelBtnStyle::Red).clicked() {
                                                        action_delete = Some(idx);
                                                    }
                                                } else if controls.button(ui, ModCardAction::Delete, ui.available_width()).clicked() {
                                                    self.confirm_delete = Some((m.dir_name.clone(), Instant::now()));
                                                }
                                                if pixel_chip_button(ui, "设置", PixelBtnStyle::Wood).clicked() {
                                                    action_mod_settings = Some(m.dir_name.clone());
                                                }
                                                if let Some(nid) = m.nexus_id.filter(|_| self.available_updates.contains_key(&m.dir_name)) {
                                                    if controls.button(ui, ModCardAction::Update, ui.available_width()).clicked() {
                                                        action_update = Some((m.name.clone(), Some(nid)));
                                                    }
                                                }
                                            });
                                        });
                                    });
                                    ui.add_space(4.0);
                                }
                            }
                        }
                    });
            });

        for (idx, action) in card_actions {
            let m = &self.mods[idx];
            match action {
                ModCardAction::Preview => action_skin = Some((m.name.clone(), m.path.clone())),
                ModCardAction::Update => action_update = Some((m.name.clone(), m.nexus_id)),
                ModCardAction::Tag => {
                    let key = m.unique_ids.first().cloned().unwrap_or_else(|| m.dir_name.clone());
                    action_edit_org = Some((key, m.name.clone()));
                }
                ModCardAction::Delete => self.confirm_delete = Some((m.dir_name.clone(), Instant::now())),
                ModCardAction::ConfirmDelete => action_delete = Some(idx),
                ModCardAction::CancelDelete => self.confirm_delete = None,
            }
        }

        if let Some(d) = chain_enable_dir {
            self.profiles.set_enabled_in_active(&d, true);
            self.reload_mods();
            self.set_status("已一键开启前置", false);
        }
        if let Some((dep, nid)) = chain_install_dep {
            self.trigger_mod_update(dep, nid);
        }
        if let Some((title, path)) = action_skin {
            let items = load_cp_skin_previews(&path);
            let ctx = ui.ctx().clone();
            self.skin_preview_textures = items
                .into_iter()
                .enumerate()
                .map(|(i, item)| {
                    let tex = ctx.load_texture(
                        format!("skin_{title}_{i}"),
                        item.to_color_image(),
                        egui::TextureOptions::NEAREST,
                    );
                    (item.label, item.target, tex)
                })
                .collect();
            self.skin_preview_title = Some(title);
        }
        if let Some((mk, mn)) = action_edit_org {
            self.editing_mod_org = Some((mk, mn));
        }
        if let Some(dir) = action_mod_settings {
            self.open_unified_mod_settings(&dir);
        }
        if let Some((name, nid)) = action_update {
            self.trigger_mod_update(name, nid);
        }
        if let Some(idx) = action_toggle {
            if self.profiles.is_active_protected() {
                self.set_status("当前为合集受保护只读配置，请点击上方「一键克隆为自由配置」后再增删 Mod", true);
            } else {
                let dir = self.mods[idx].dir_name.clone();
                let next = !self.mods[idx].enabled;
                self.profiles.set_enabled_in_active(&dir, next);
                self.reload_mods();
            }
        }
        if let Some(idx) = action_delete {
            let entry = &self.mods[idx];
            let dir = entry.dir_name.clone();
            if delete_mod(entry).is_ok() {
                self.profiles.remove_mod_from_all_profiles(&dir);
                self.reload_mods();
                self.set_status("已从库中删除", false);
            }
        }
    }

    pub(super) fn render_presets_view(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            stardew_panel(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add_sized(Vec2::new(190.0, 28.0), egui::TextEdit::singleline(&mut self.new_preset_name).hint_text(i18n::localize_str("预设名称").as_ref()));
                    ui.add_sized(Vec2::new(200.0, 28.0), egui::TextEdit::singleline(&mut self.new_preset_desc).hint_text(i18n::localize_str("简短备注").as_ref()));
                    if pixel_chip_button(ui, "选当前已开", PixelBtnStyle::Parchment).clicked() {
                        self.preset_selected_dirs = self.mods.iter().filter(|m| m.enabled).map(|m| m.dir_name.clone()).collect();
                    }
                    if pixel_button(ui, &format!("生成 ({})", self.preset_selected_dirs.len()), PixelBtnStyle::Green).clicked()
                        && !self.new_preset_name.trim().is_empty()
                        && !self.preset_selected_dirs.is_empty()
                    {
                        let sel: Vec<&ModEntry> = self.mods.iter().filter(|m| self.preset_selected_dirs.contains(&m.dir_name)).collect();
                        let p = self.preset_store.create_from_selection(self.new_preset_name.trim().to_string(), self.new_preset_desc.trim().to_string(), &sel);
                        if let Ok(c) = encode_preset_share_code(&p) {
                            self.last_exported_preset_code = c;
                        }
                        self.new_preset_name.clear();
                        self.new_preset_desc.clear();
                        self.set_status("预设已生成", false);
                    }
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical().id_salt("preset_pick").max_height(95.0).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for m in &self.mods {
                            let mut c = self.preset_selected_dirs.contains(&m.dir_name);
                            if pixel_checkbox(ui, &mut c, &m.name).changed() {
                                if c {
                                    self.preset_selected_dirs.insert(m.dir_name.clone());
                                } else {
                                    self.preset_selected_dirs.remove(&m.dir_name);
                                }
                            }
                        }
                    });
                });
            });

            ui.add_space(10.0);

            stardew_panel(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_sized(Vec2::new(ui.available_width() - 220.0, 28.0), egui::TextEdit::singleline(&mut self.preset_import_code).hint_text(i18n::localize_str("粘贴分享码导入…").as_ref()));
                    if pixel_button(ui, "导入码", PixelBtnStyle::Green).clicked() && !self.preset_import_code.trim().is_empty() {
                        match decode_preset_share_code(&self.preset_import_code) {
                            Ok(p) => {
                                self.preset_store.presets.retain(|x| x.name != p.name);
                                self.preset_store.presets.push(p.clone());
                                self.preset_store.save();
                                self.preset_import_code.clear();
                                self.apply_preset(&p);
                            }
                            Err(e) => self.set_status(e, true),
                        }
                    }
                    if pixel_button(ui, "导文件", PixelBtnStyle::Parchment).clicked() {
                        if let Some(f) = rfd::FileDialog::new().add_filter("JSON", &["json"]).pick_file() {
                            if let Ok(p) = import_preset_from_file(&f) {
                                self.preset_store.presets.push(p.clone());
                                self.preset_store.save();
                                self.apply_preset(&p);
                            }
                        }
                    }
                });
                if !self.preset_missing_mods.is_empty() {
                    ui.add_space(6.0);
                    for (name, nid) in self.preset_missing_mods.clone() {
                        ui.horizontal(|ui| {
                            ui.label(format!("缺失：{name}"));
                            if pixel_chip_button(ui, "补齐下载", PixelBtnStyle::Gold).clicked() {
                                self.trigger_mod_update(name, nid);
                            }
                        });
                    }
                }
            });

            ui.add_space(10.0);
            let mut apply_target = None;
            let mut del_target = None;
            for p in self.preset_store.presets.clone() {
                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                    ui.horizontal(|ui| {
                        pixel_bold_label(ui, &format!("{} ({} Mod)", p.name, p.mods.len()), 14.5, INK_PRIMARY);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "删除", PixelBtnStyle::Red).clicked() {
                                del_target = Some(p.name.clone());
                            }
                            if pixel_chip_button(ui, "导出", PixelBtnStyle::Parchment).clicked() {
                                if let Some(sp) = rfd::FileDialog::new().set_file_name(format!("{}.junimopreset.json", p.name)).save_file() {
                                    let _ = export_preset_to_file(&p, &sp);
                                }
                            }
                            if pixel_chip_button(ui, "复制码", PixelBtnStyle::Gold).clicked() {
                                if let Ok(c) = encode_preset_share_code(&p) {
                                    ui.ctx().copy_text(c.clone());
                                    self.last_exported_preset_code = c;
                                    self.set_status("已复制预设分享码", false);
                                }
                            }
                            if pixel_chip_button(ui, "应用", PixelBtnStyle::Green).clicked() {
                                apply_target = Some(p.clone());
                            }
                        });
                    });
                });
                ui.add_space(6.0);
            }
            if let Some(p) = apply_target {
                self.apply_preset(&p);
            }
            if let Some(n) = del_target {
                self.preset_store.delete_by_name(&n);
            }
        });
    }

    pub(super) fn begin_bisect(&mut self) {
        if self.bisect_session.is_some() || self.is_game_running_any() || self.pending_second_launch_at.is_some() {
            return;
        }
        let profile = self.profiles.active();
        match crate::bisect::BisectSession::start(
            profile.id.clone(), profile.name.clone(), profile.enabled_mods.clone(),
            &self.mods, self.bisect_auto_pin_deps,
        ) {
            Ok(session) => {
                self.bisect_monitor = Default::default();
                self.bisect_session = Some(session);
            }
            Err(err) => self.set_status(err, true),
        }
    }

    pub(super) fn record_bisect_result(&mut self, crashed: bool) {
        self.bisect_monitor = Default::default();
        if let Some(s) = self.bisect_session.as_mut() {
            s.report_verdict(crashed);
        }
    }

    pub(super) fn render_bisect_subview(&mut self, ui: &mut egui::Ui) {
        let profile = self.profiles.active();
        let busy = self.smapi_proc.is_some() || self.smapi_proc_second.is_some()
            || self.pending_second_launch_at.is_some();
        let action = bisect_panel::render_bisect_wizard_panel(
            ui, self.bisect_session.as_ref(), &profile.name, &profile.enabled_mods,
            &self.mods, &mut self.bisect_auto_pin_deps, busy,
            self.paths.game_dir.is_some() && self.paths.smapi_bin.is_some(),
            &self.bisect_monitor,
        );
        match action {
            bisect_panel::BisectPanelAction::None => {}
            bisect_panel::BisectPanelAction::StartSession => self.begin_bisect(),
            bisect_panel::BisectPanelAction::LaunchCurrentRound => {
                if let Some(sess) = self.bisect_session.as_ref() {
                    let active_mods = sess.active_mods_for_current_round(&self.mods);
                    let label = format!("第 {} 轮二分测试", sess.round);
                    self.launch_bisect_test(active_mods, &label);
                }
            }
            bisect_panel::BisectPanelAction::StopRunningGame => {
                if self.bisect_monitor.is_test() { self.stop_embedded_smapi(); }
            }
            bisect_panel::BisectPanelAction::ReportVerdict { crashed } => {
                if !busy && self.bisect_session.as_ref().zip(self.bisect_monitor.feedback.as_ref())
                    .is_some_and(|(s, r)| r.matches(s)) {
                    self.record_bisect_result(crashed);
                }
            }
            bisect_panel::BisectPanelAction::UndoLastRound => {
                self.bisect_monitor.feedback = None;
                let undo_msg = self.bisect_session.as_mut().and_then(|sess| {
                    if sess.undo_last_round() {
                        Some(format!("已撤销上一轮，回到第 {} 轮", sess.round))
                    } else {
                        None
                    }
                });
                if let Some(msg) = undo_msg {
                    self.set_status(msg, false);
                }
            }
            bisect_panel::BisectPanelAction::SwapTestHalf => {
                self.bisect_monitor.feedback = None;
                if let Some(sess) = self.bisect_session.as_mut() {
                    sess.swap_test_half();
                    self.set_status("已切换本轮启用与禁用的半区 Mod", false);
                }
            }
            bisect_panel::BisectPanelAction::IncludePinnedInBisect => {
                self.bisect_monitor.feedback = None;
                if let Some(sess) = self.bisect_session.as_mut() {
                    sess.include_pinned_in_bisect();
                    self.set_status("已将前置框架一并纳入二分嫌疑池", false);
                }
            }
            bisect_panel::BisectPanelAction::VerifyCulpritSolo { culprit } => {
                if let Some(sess) = self.bisect_session.as_ref() {
                    let active_mods = sess.active_mods_for_culprit_verify(&culprit, &self.mods);
                    let label = format!("单独复验 {culprit}");
                    self.launch_bisect_test(active_mods, &label);
                }
            }
            bisect_panel::BisectPanelAction::FinishAndRestore => {
                self.finish_bisect_and_restore();
            }
            bisect_panel::BisectPanelAction::OpenModFolder { dir_name } => {
                let target = self.library_dir.join(&dir_name);
                if target.exists() {
                    Self::open_in_finder(&target);
                }
            }
        }
    }

    pub(super) fn launch_bisect_test(&mut self, active_mods: Vec<String>, label: &str) {
        if self.block_game_start_during_cloud_pull() {
            return;
        }
        if self.is_game_running_any() || self.pending_second_launch_at.is_some() {
            self.set_status(i18n::localize_str("请先退出游戏"), true);
            return;
        }
        let Some(game_dir) = self.paths.game_dir.clone() else {
            self.set_status("请先配置星露谷游戏目录", true);
            return;
        };
        if self.paths.smapi_bin.is_none() {
            self.set_status("尚未安装 SMAPI，请在首页一键安装", true);
            return;
        }
        let Some(session) = self.bisect_session.as_ref() else { return; };
        let profile = self.profiles.active();
        if profile.id != session.profile_id || profile.enabled_mods != session.original_enabled_mods
            || active_mods.is_empty() || active_mods.iter().any(|dir| !self.library_dir.join(dir).is_dir()) {
            self.set_status(i18n::localize_str("方案或 Mod 已变更，请重新排查。"), true);
            return;
        }
        let purpose = if session.status == crate::bisect::BisectStatus::Testing {
            bisect_run::Purpose::Trial(bisect_run::Round::new(session, active_mods.clone()))
        } else { bisect_run::Purpose::Verify };
        let bisect_mods_dir = ProfileStore::profile_bisect_mods_dir(&session.profile_id);
        let summary = match crate::vfs::materialize_vfs_with_options(
            &self.library_dir,
            &bisect_mods_dir,
            &active_mods,
            None,
            false,
        ) {
            Ok(s) => s,
            Err(err) => {
                self.set_status(format!("VFS 二分投影失败：{err}"), true);
                return;
            }
        };
        if let Some(sess) = self.bisect_session.as_mut() {
            sess.record_vfs_switch(&summary);
        }
        self.console_logs.clear();
        self.smart_alerts.clear();
        self.runtime_status.reset();
        match SmapiProcess::spawn(&game_dir, Some(&bisect_mods_dir)) {
            Ok(proc) => {
                if self.config.auto_switch_english_ime {
                    switch_to_english_ime();
                }
                self.bisect_monitor.begin(proc.pid(), purpose);
                self.smapi_proc = Some(proc);
                self.sync_native_game_exit_guard();
                self.game_launched_at = Some(Instant::now());
                self.set_status(label, false);
            }
            Err(err) => self.set_status(err, true),
        }
    }

    fn finish_bisect_and_restore(&mut self) {
        // Testing uses a separate projection. Never write an old snapshot
        // over a profile the user may have edited, switched or removed.
        if self.smapi_proc.is_some() || self.smapi_proc_second.is_some() || self.pending_second_launch_at.is_some()
            || crate::process_ctrl::is_stardew_process_running() {
            self.set_status(i18n::localize_str("请先退出游戏"), true);
            return;
        }
        let Some(sess) = self.bisect_session.take() else { return; };
        self.bisect_monitor = Default::default();
        let dir = ProfileStore::profile_bisect_mods_dir(&sess.profile_id);
        if dir.is_dir() {
            let _ = crate::vfs::clean_dir_entries_safely(&dir);
            let _ = fs::remove_dir(&dir);
        }
        crate::bisect::BisectSession::clear_saved();
    }

    pub(super) fn render_vfs_and_shortlink_panel(&mut self, ui: &mut egui::Ui) {
        stardew_panel(ui, |ui| {
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "文件级虚拟文件树 VFS", 15.5, INK_PRIMARY);
                pixel_badge(ui, "增量零拷贝 · 跨平台", JUNIMO_SOFT, JUNIMO_LO);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, self.config.enable_vfs).clicked() {
                        self.config.enable_vfs = !self.config.enable_vfs;
                        self.config.save();
                        self.set_status(
                            if self.config.enable_vfs {
                                "已开启生产级文件级虚拟文件树 VFS，下次启动将增量零拷贝投影"
                            } else {
                                "已切回经典文件夹级隔离模式"
                            },
                            false,
                        );
                    }
                    ui.label(
                        RichText::new(if self.config.enable_vfs { "已启用" } else { "已关闭" })
                            .size(11.5)
                            .color(INK_MUTED),
                    );
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(i18n::localize_str("纯自研跨平台增量虚拟文件系统：仅对变更文件执行差量零拷贝投影（500–2,000+ Mod 秒级切换），支持 Overwrite 最高优先级叠层、异常崩溃自动恢复与退出原子回写 config.json。").as_ref())
                .size(12.0)
                .color(INK_MUTED),
            );
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                if pixel_chip_button(ui, "立即预演文件树", PixelBtnStyle::Gold).clicked() {
                    let prof = self.profiles.active().clone();
                    let ov_dir = ProfileStore::profile_overwrite_dir(&prof.id);
                    let (entries, conflicts) =
                        crate::vfs::build_virtual_file_tree_with_overwrite(
                            &self.library_dir,
                            &prof.enabled_mods,
                            Some(&ov_dir),
                        );
                    let overwrite_files = entries
                        .iter()
                        .filter(|e| e.owner_mod == crate::vfs::VFS_OVERWRITE_OWNER)
                        .count();
                    self.last_vfs_summary = Some(VfsSummary {
                        total_mods: prof.enabled_mods.len(),
                        total_files: entries.len(),
                        overwrite_files,
                        conflicts,
                        ..Default::default()
                    });
                    self.set_status(
                        format!("VFS 预演完成：共索引 {} 个虚拟文件（含 Overwrite {} 个）", entries.len(), overwrite_files),
                        false,
                    );
                }
                if pixel_chip_button(ui, "健康检查", PixelBtnStyle::Wood).clicked() {
                    let prof = self.profiles.active().clone();
                    let mods_dir = ProfileStore::profile_mods_dir(&prof.id);
                    let ov_dir = ProfileStore::profile_overwrite_dir(&prof.id);
                    let report = verify_vfs_health(
                        &self.library_dir,
                        &mods_dir,
                        &prof.enabled_mods,
                        Some(&ov_dir),
                    );
                    let msg = if report.healthy {
                        format!(
                            "VFS 健康检查通过：{}/{} 个投影文件完整，Overwrite {} 个文件",
                            report.verified_files, report.expected_files, report.overwrite_files
                        )
                    } else {
                        format!(
                            "VFS 发现异常：缺失 {} 个文件，失效链接 {} 个（下次启动将自动增量修复）",
                            report.missing_files, report.broken_symlinks
                        )
                    };
                    self.last_vfs_health = Some(report);
                    self.set_status(msg, false);
                }
                if pixel_chip_button(ui, "打开 Overwrite 目录", PixelBtnStyle::Parchment).clicked() {
                    let ov = ProfileStore::profile_overwrite_dir(&self.profiles.active().id);
                    let _ = fs::create_dir_all(&ov);
                    Self::open_in_finder(&ov);
                }
                if pixel_chip_button(ui, "二分法崩溃定位器", PixelBtnStyle::Parchment).clicked() {
                    self.view = ActiveView::Mods;
                    self.mods_sub_tab = 3;
                }
            });
            if let Some(sum) = &self.last_vfs_summary {
                ui.add_space(6.0);
                stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "最近 VFS 索引：{} 个模组 · {} 个虚拟文件 · {} 处覆写 · 复用 {} / 更新 {} / 移除 {} · Overwrite {}（硬链接 {} / 符号链接 {} / 独立配置 {} · 耗时 {}ms）",
                            sum.total_mods,
                            sum.total_files,
                            sum.conflicts.len(),
                            sum.reused_files,
                            sum.added_or_updated_files,
                            sum.removed_files,
                            sum.overwrite_files,
                            sum.hardlinked_files,
                            sum.symlinked_files,
                            sum.copied_files,
                            sum.elapsed_ms,
                        ))
                        .size(12.2)
                        .color(INK_PRIMARY),
                    );
                    if sum.recovered_dirty_session {
                        ui.label(
                            RichText::new(crate::i18n::localize_str("已自动从上次异常退出会话中恢复配置并完成安全回写").as_ref())
                                .size(11.5)
                                .color(JUNIMO_GREEN),
                        );
                    }
                    for c in sum.conflicts.iter().take(6) {
                        ui.label(
                            RichText::new(format!(
                                "• {} → 生效：{}（覆盖：{}）",
                                c.rel_path,
                                c.winner_mod,
                                c.shadowed_mods.join(", ")
                            ))
                            .size(11.5)
                            .color(INK_MUTED),
                        );
                    }
                });
            }
            if let Some(health) = &self.last_vfs_health {
                ui.add_space(4.0);
                let (bg, border) = if health.healthy {
                    (JUNIMO_SOFT, JUNIMO_GREEN)
                } else {
                    (BERRY_SOFT, BERRY_WARN)
                };
                stardew_card(ui, bg, border, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "VFS 健康状态：{} · 清单 {} · 会话 {} · 已校验 {}/{} · 缺失 {} · 失效链接 {} · Overwrite {}",
                            if health.healthy { "正常" } else { "需修复" },
                            if health.manifest_present { "已建立" } else { "待首次启动" },
                            if health.dirty_session_pending { "待恢复" } else { "干净" },
                            health.verified_files,
                            health.expected_files,
                            health.missing_files,
                            health.broken_symlinks,
                            health.overwrite_files,
                        ))
                        .size(12.0)
                        .color(INK_PRIMARY),
                    );
                    for note in &health.notes {
                        ui.label(RichText::new(format!("• {note}")).size(11.5).color(INK_MUTED));
                    }
                });
            }

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "SMAPI 日志一键短链（smapi.io/log）", 15.5, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let uploading = self.shortlink_rx.is_some();
                    let lbl = if uploading { "正在上传" } else { "一键生成短链" };
                    let clicked = pixel_chip_button(ui, lbl, PixelBtnStyle::Green).clicked();
                    if uploading {
                        junimo_spinner(ui, 20.0);
                    }
                    if clicked && !uploading {
                        let fallback_txt: String = self
                            .console_logs
                            .iter()
                            .map(|l| l.raw.as_str())
                            .collect::<Vec<_>>()
                            .join("\n");
                        self.shortlink_rx = Some(spawn_generate_smapi_shortlink(fallback_txt));
                    }
                    if let Some(sl) = self.last_shortlink.clone() {
                        if pixel_chip_button(ui, "打开短链", PixelBtnStyle::Parchment).clicked() {
                            open_url_in_browser(&sl.url);
                        }
                        if pixel_chip_button(ui, "复制短链", PixelBtnStyle::Gold).clicked() {
                            ui.ctx().copy_text(sl.url.clone());
                            self.set_status("已复制 SMAPI 日志短链", false);
                        }
                    }
                });
            });
            if let Some(sl) = &self.last_shortlink {
                ui.label(
                    RichText::new(format!(
                        "最近短链：{}（来源：{}，{:.1} KB）",
                        sl.url,
                        sl.source_label,
                        sl.bytes_uploaded as f64 / 1024.0
                    ))
                    .size(12.5)
                    .color(JUNIMO_GREEN),
                );
            } else {
                ui.label(
                    RichText::new(i18n::localize_str("自动定位本机 SMAPI-crash.txt / SMAPI-latest.txt 并直传 smapi.io 生成官方短链，大崩溃日志自动截取最新 12MB 尾部防溢出。").as_ref())
                    .size(12.0)
                    .color(INK_MUTED),
                );
            }
        });
    }
}
