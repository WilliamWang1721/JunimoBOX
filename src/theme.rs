use crate::pixel_icons::{draw_pixel_icon, PixelIcon};
use egui::{
    Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin,
    Pos2, Rect, Response, Sense, Stroke, StrokeKind, Style, TextStyle, Ui, Vec2, Visuals,
};

// Authentic Stardew Valley High-Contrast Pixel Palette (4 Distinct Depth Layers)
pub const WOOD_OUTLINE: Color32 = Color32::from_rgb(58, 22, 11); // #3A160B (crisp high-contrast outline)
pub const WOOD_BAR_BG: Color32 = Color32::from_rgb(78, 36, 20); // #4E2414 (deep barn-wood sidebar)
pub const WOOD_PLANK_LINE: Color32 = Color32::from_rgb(62, 27, 14);
pub const WOOD_MID: Color32 = Color32::from_rgb(154, 82, 36); // #9A5224
pub const WOOD_LIGHT: Color32 = Color32::from_rgb(214, 142, 74); // #D68E4A
pub const WOOD_SHADOW: Color32 = Color32::from_rgb(108, 52, 22); // #6C3416

pub const DESK_BG: Color32 = Color32::from_rgb(222, 174, 108); // #DEAE6C (Layer 1 desk backdrop)
pub const PARCHMENT_BG: Color32 = Color32::from_rgb(252, 228, 178); // #FCE4B2 (Layer 2 main panel)
pub const PARCHMENT_CARD: Color32 = Color32::from_rgb(255, 246, 222); // #FFF6DE (Layer 3 elevated slot)
pub const PARCHMENT_INPUT: Color32 = Color32::from_rgb(255, 251, 240); // #FFFBF0 (crisp dropdown/input fill)
pub const PARCHMENT_DIM: Color32 = Color32::from_rgb(230, 198, 142); // #E6C68E (disabled slot)
pub const PARCHMENT_OUTER: Color32 = Color32::from_rgb(240, 206, 146);
pub const PARCHMENT_SHADOW: Color32 = Color32::from_rgb(196, 142, 78);
pub const PARCHMENT_HI: Color32 = Color32::from_rgb(255, 252, 242);
pub const DROP_SHADOW: Color32 = Color32::from_rgba_premultiplied(74, 34, 14, 72);

pub const INK_PRIMARY: Color32 = Color32::from_rgb(43, 17, 7); // #2B1107 (ultra-crisp dark text)
pub const INK_MUTED: Color32 = Color32::from_rgb(104, 58, 28); // #683A1C (readable warm brown)

pub const JUNIMO_GREEN: Color32 = Color32::from_rgb(76, 158, 52); // #4C9E34
pub const JUNIMO_HI: Color32 = Color32::from_rgb(118, 198, 84);
pub const JUNIMO_LO: Color32 = Color32::from_rgb(46, 106, 28);
pub const JUNIMO_SOFT: Color32 = Color32::from_rgb(218, 244, 194);

pub const GOLD_COIN: Color32 = Color32::from_rgb(232, 162, 34);
pub const GOLD_HI: Color32 = Color32::from_rgb(255, 214, 98);
pub const GOLD_LO: Color32 = Color32::from_rgb(170, 104, 16);
pub const HONEY_SOFT: Color32 = Color32::from_rgb(255, 238, 178);

pub const BERRY_WARN: Color32 = Color32::from_rgb(198, 62, 46);
pub const BERRY_HI: Color32 = Color32::from_rgb(232, 104, 88);
pub const BERRY_LO: Color32 = Color32::from_rgb(134, 34, 24);
pub const BERRY_SOFT: Color32 = Color32::from_rgb(252, 214, 200);

pub const TERM_BG: Color32 = Color32::from_rgb(27, 20, 29);
pub const TERM_TEXT: Color32 = Color32::from_rgb(248, 236, 208);
pub const TERM_DIM: Color32 = Color32::from_rgb(156, 136, 124);
pub const TERM_GREEN: Color32 = Color32::from_rgb(132, 218, 112);
pub const TERM_GOLD: Color32 = Color32::from_rgb(250, 202, 88);
pub const TERM_RED: Color32 = Color32::from_rgb(246, 118, 98);

const PIXEL_FONT_BYTES: &[u8] = include_bytes!("../assets/pixel.ttf");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PixelBtnStyle {
    Green,
    Gold,
    Wood,
    Red,
    Parchment,
}

pub fn apply_stardew_theme(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    fonts.font_data.insert(
        "stardew_pixel".to_owned(),
        FontData::from_static(PIXEL_FONT_BYTES).into(),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "stardew_pixel".to_owned());
    fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default()
        .insert(0, "stardew_pixel".to_owned());
    ctx.set_fonts(fonts);

    let mut visuals = Visuals::light();
    visuals.panel_fill = DESK_BG;
    visuals.window_fill = PARCHMENT_INPUT;
    visuals.extreme_bg_color = PARCHMENT_INPUT;
    visuals.faint_bg_color = PARCHMENT_BG;
    visuals.override_text_color = Some(INK_PRIMARY);
    visuals.selection.bg_fill = GOLD_HI;
    visuals.selection.stroke = Stroke::new(2.0_f32, WOOD_OUTLINE);

    let sharp = CornerRadius::ZERO;
    visuals.window_corner_radius = sharp;
    visuals.window_stroke = Stroke::new(2.5_f32, WOOD_OUTLINE);
    visuals.popup_shadow = egui::epaint::Shadow {
        offset: [4, 4],
        blur: 0,
        spread: 0,
        color: Color32::from_rgba_unmultiplied(58, 22, 11, 130),
    };

    // High-contrast borders & ink across EVERY widget state (fixes invisible gray ComboBoxes!)
    visuals.widgets.noninteractive.bg_fill = PARCHMENT_CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(2.0_f32, WOOD_OUTLINE);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.5_f32, INK_PRIMARY);
    visuals.widgets.noninteractive.corner_radius = sharp;

    visuals.widgets.inactive.bg_fill = PARCHMENT_INPUT;
    visuals.widgets.inactive.weak_bg_fill = PARCHMENT_INPUT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(2.0_f32, WOOD_OUTLINE);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.5_f32, INK_PRIMARY);
    visuals.widgets.inactive.corner_radius = sharp;

    visuals.widgets.hovered.bg_fill = GOLD_HI;
    visuals.widgets.hovered.weak_bg_fill = GOLD_HI;
    visuals.widgets.hovered.bg_stroke = Stroke::new(2.0_f32, WOOD_OUTLINE);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.5_f32, INK_PRIMARY);
    visuals.widgets.hovered.corner_radius = sharp;

    visuals.widgets.active.bg_fill = GOLD_COIN;
    visuals.widgets.active.bg_stroke = Stroke::new(2.0_f32, WOOD_OUTLINE);
    visuals.widgets.active.fg_stroke = Stroke::new(1.5_f32, INK_PRIMARY);
    visuals.widgets.active.corner_radius = sharp;

    visuals.widgets.open.bg_fill = PARCHMENT_INPUT;
    visuals.widgets.open.weak_bg_fill = PARCHMENT_INPUT;
    visuals.widgets.open.bg_stroke = Stroke::new(2.0_f32, WOOD_OUTLINE);
    visuals.widgets.open.fg_stroke = Stroke::new(1.5_f32, INK_PRIMARY);
    visuals.widgets.open.corner_radius = sharp;

    let mut style = Style {
        visuals,
        ..Default::default()
    };
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(20.0, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(15.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(14.5, FontFamily::Proportional),
    );
    style
        .text_styles
        .insert(TextStyle::Small, FontId::new(13.0, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(13.5, FontFamily::Monospace),
    );
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.combo_height = 240.0;
    style.spacing.interact_size.y = 28.0;
    ctx.set_style(style);
}

/// Page header wooden ribbon with pixel icon, bold title, and subtitle for strong visual hierarchy.
pub fn page_header_banner(
    ui: &mut Ui,
    icon: PixelIcon,
    title: &str,
    subtitle: &str,
    right_slot: impl FnOnce(&mut Ui),
) {
    let resp = Frame::new()
        .fill(PARCHMENT_BG)
        .corner_radius(CornerRadius::ZERO)
        .stroke(Stroke::new(2.5_f32, WOOD_OUTLINE))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            let avail_w = ui.available_width();
            let ultra_narrow = avail_w < 640.0;
            ui.horizontal(|ui| {
                draw_pixel_icon(ui, icon, 2.8);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let max_title_w = if ultra_narrow {
                        (avail_w - 110.0).max(120.0)
                    } else {
                        (avail_w * 0.56).max(180.0)
                    };
                    ui.set_max_width(max_title_w);
                    let loc_title = crate::i18n::localize_str(title);
                    ui.add(egui::Label::new(egui::RichText::new(loc_title.as_ref()).size(19.0).color(INK_PRIMARY)).truncate());
                    if avail_w >= 460.0 {
                        let loc_sub = crate::i18n::localize_str(subtitle);
                        ui.add(egui::Label::new(egui::RichText::new(loc_sub.as_ref()).size(12.5).color(INK_MUTED)).truncate());
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ultra_narrow {
                        ui.menu_button(
                            egui::RichText::new("···").size(16.0).strong().color(INK_PRIMARY),
                            |ui| {
                                ui.set_min_width(150.0);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 6.0;
                                    right_slot(ui);
                                });
                            },
                        );
                    } else {
                        right_slot(ui);
                    }
                });
            });
        });

    let r = resp.response.rect;
    let p = ui.painter();
    // Hard pixel drop shadow + inner golden trim
    p.rect_filled(
        Rect::from_min_max(Pos2::new(r.left() + 4.0, r.bottom()), Pos2::new(r.right() + 4.0, r.bottom() + 4.0)),
        0.0,
        DROP_SHADOW,
    );
    p.rect_filled(
        Rect::from_min_max(Pos2::new(r.right(), r.top() + 4.0), Pos2::new(r.right() + 4.0, r.bottom() + 4.0)),
        0.0,
        DROP_SHADOW,
    );
    p.line_segment(
        [Pos2::new(r.left() + 3.0, r.top() + 3.0), Pos2::new(r.right() - 3.0, r.top() + 3.0)],
        Stroke::new(2.0_f32, PARCHMENT_HI),
    );
    // Corner brass studs
    for c in [
        Pos2::new(r.left() + 5.0, r.top() + 5.0),
        Pos2::new(r.right() - 9.0, r.top() + 5.0),
        Pos2::new(r.left() + 5.0, r.bottom() - 9.0),
        Pos2::new(r.right() - 9.0, r.bottom() - 9.0),
    ] {
        p.rect_filled(Rect::from_min_size(c, Vec2::splat(4.0)), 0.0, GOLD_COIN);
        p.rect_stroke(
            Rect::from_min_size(c, Vec2::splat(4.0)),
            0.0,
            Stroke::new(1.0_f32, WOOD_OUTLINE),
            StrokeKind::Inside,
        );
    }
    ui.add_space(6.0);
}

/// Authentic Stardew Valley elevated wooden-bevel dialog box with hard drop shadow & corner rivets.
pub fn stardew_panel(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    let resp = Frame::new()
        .fill(PARCHMENT_BG)
        .corner_radius(CornerRadius::ZERO)
        .stroke(Stroke::new(2.0_f32, WOOD_OUTLINE))
        .inner_margin(Margin::symmetric(16, 13))
        .show(ui, add_contents);

    let r = resp.response.rect;
    let p = ui.painter();
    p.rect_filled(
        Rect::from_min_max(Pos2::new(r.left() + 3.0, r.bottom()), Pos2::new(r.right() + 3.0, r.bottom() + 3.0)),
        0.0,
        DROP_SHADOW,
    );
    p.rect_filled(
        Rect::from_min_max(Pos2::new(r.right(), r.top() + 3.0), Pos2::new(r.right() + 3.0, r.bottom() + 3.0)),
        0.0,
        DROP_SHADOW,
    );
    p.line_segment(
        [Pos2::new(r.left() + 2.0, r.top() + 2.5), Pos2::new(r.right() - 2.0, r.top() + 2.5)],
        Stroke::new(2.0_f32, PARCHMENT_HI),
    );
    p.line_segment(
        [Pos2::new(r.left() + 2.0, r.bottom() - 2.5), Pos2::new(r.right() - 2.0, r.bottom() - 2.5)],
        Stroke::new(2.0_f32, PARCHMENT_SHADOW),
    );
    for corner in [
        Pos2::new(r.left() + 5.0, r.top() + 5.0),
        Pos2::new(r.right() - 8.0, r.top() + 5.0),
        Pos2::new(r.left() + 5.0, r.bottom() - 8.0),
        Pos2::new(r.right() - 8.0, r.bottom() - 8.0),
    ] {
        p.rect_filled(Rect::from_min_size(corner, Vec2::splat(3.0)), 0.0, WOOD_MID);
    }
}

/// Crisp Stardew pixel card (Layer 3 elevated slot for Mod rows & alerts).
pub fn stardew_card(
    ui: &mut Ui,
    fill: Color32,
    border: Color32,
    add_contents: impl FnOnce(&mut Ui),
) {
    let inner_min_w = (ui.available_width() - 30.0).max(40.0);
    let resp = Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::ZERO)
        .stroke(Stroke::new(2.0_f32, border))
        .inner_margin(Margin::symmetric(13, 10))
        .show(ui, |ui| {
            ui.set_min_width(inner_min_w);
            add_contents(ui);
        });

    let r = resp.response.rect;
    let p = ui.painter();
    p.rect_filled(
        Rect::from_min_max(Pos2::new(r.left() + 2.0, r.bottom()), Pos2::new(r.right() + 2.0, r.bottom() + 2.0)),
        0.0,
        DROP_SHADOW,
    );
    p.line_segment(
        [Pos2::new(r.left() + 2.0, r.top() + 2.0), Pos2::new(r.right() - 2.0, r.top() + 2.0)],
        Stroke::new(1.5_f32, PARCHMENT_HI),
    );
    p.line_segment(
        [Pos2::new(r.left() + 2.0, r.bottom() - 2.0), Pos2::new(r.right() - 2.0, r.bottom() - 2.0)],
        Stroke::new(2.0_f32, PARCHMENT_SHADOW),
    );
}

/// Tactile Stardew pixel button (comfortable 32px height, crisp 14.5px text).
pub fn pixel_button(ui: &mut Ui, text: &str, style: PixelBtnStyle) -> Response {
    let font = FontId::new(14.5, FontFamily::Proportional);
    let loc = crate::i18n::localize_str(text);
    let galley = ui
        .painter()
        .layout_no_wrap(loc.to_string(), font, Color32::WHITE);
    let desired = Vec2::new(galley.size().x + 24.0, 32.0);
    pixel_button_sized(ui, text, style, desired)
}

/// Compact but super-readable action button for card rows (28px height, 13.5px text).
pub fn pixel_chip_button(ui: &mut Ui, text: &str, style: PixelBtnStyle) -> Response {
    let font = FontId::new(13.5, FontFamily::Proportional);
    let loc = crate::i18n::localize_str(text);
    let galley = ui
        .painter()
        .layout_no_wrap(loc.to_string(), font, Color32::WHITE);
    let desired = Vec2::new(galley.size().x + 18.0, 28.0);
    pixel_button_sized(ui, text, style, desired)
}

pub fn pixel_button_sized(
    ui: &mut Ui,
    text: &str,
    style: PixelBtnStyle,
    desired: Vec2,
) -> Response {
    let loc = crate::i18n::localize_str(text);
    let text = loc.as_ref();
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let (base, hi, lo, fg) = match style {
            PixelBtnStyle::Green => (JUNIMO_GREEN, JUNIMO_HI, JUNIMO_LO, Color32::WHITE),
            PixelBtnStyle::Gold => (GOLD_COIN, GOLD_HI, GOLD_LO, INK_PRIMARY),
            PixelBtnStyle::Wood => (WOOD_MID, WOOD_LIGHT, WOOD_SHADOW, PARCHMENT_HI),
            PixelBtnStyle::Red => (BERRY_WARN, BERRY_HI, BERRY_LO, Color32::WHITE),
            PixelBtnStyle::Parchment => (PARCHMENT_INPUT, PARCHMENT_HI, PARCHMENT_SHADOW, INK_PRIMARY),
        };
        let fill = if response.is_pointer_button_down_on() {
            lo
        } else if response.hovered() {
            hi
        } else {
            base
        };
        let p = ui.painter();
        p.rect_filled(rect, 0.0, fill);
        if !response.is_pointer_button_down_on() {
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
                    Pos2::new(rect.right() - 2.0, rect.top() + 4.0),
                ),
                0.0,
                hi,
            );
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(rect.left() + 2.0, rect.bottom() - 4.0),
                    Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
                ),
                0.0,
                lo,
            );
        }
        p.rect_stroke(
            rect,
            0.0,
            Stroke::new(2.0_f32, WOOD_OUTLINE),
            StrokeKind::Inside,
        );

        let y_shift = if response.is_pointer_button_down_on() { 1.0 } else { 0.0 };
        p.text(
            Pos2::new(rect.center().x, rect.center().y + y_shift),
            Align2::CENTER_CENTER,
            text,
            FontId::new(14.0, FontFamily::Proportional),
            fg,
        );
    }
    response
}

/// Sidebar carved Stardew wooden navigation tab with embedded pixel icon!
pub fn sidebar_pixel_tab_with_icon(
    ui: &mut Ui,
    icon: PixelIcon,
    label: &str,
    active: bool,
) -> Response {
    let loc = crate::i18n::localize_str(label);
    let label = loc.as_ref();
    let desired = Vec2::new(ui.available_width(), 38.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let (fill, hi, lo, fg) = if active {
            (PARCHMENT_BG, PARCHMENT_HI, PARCHMENT_SHADOW, INK_PRIMARY)
        } else if response.hovered() {
            (WOOD_LIGHT, GOLD_HI, WOOD_MID, INK_PRIMARY)
        } else {
            (WOOD_MID, WOOD_LIGHT, WOOD_SHADOW, PARCHMENT_HI)
        };
        p.rect_filled(rect, 0.0, fill);
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(rect.left() + 2.0, rect.top() + 2.0),
                Pos2::new(rect.right() - 2.0, rect.top() + 4.0),
            ),
            0.0,
            hi,
        );
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(rect.left() + 2.0, rect.bottom() - 4.0),
                Pos2::new(rect.right() - 2.0, rect.bottom() - 2.0),
            ),
            0.0,
            lo,
        );
        p.rect_stroke(
            rect,
            0.0,
            Stroke::new(2.0_f32, WOOD_OUTLINE),
            StrokeKind::Inside,
        );

        if active {
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(rect.left() + 4.0, rect.top() + 7.0),
                    Vec2::new(4.0, 24.0),
                ),
                0.0,
                JUNIMO_GREEN,
            );
        }

        p.text(
            Pos2::new(rect.left() + 38.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::new(14.5, FontFamily::Proportional),
            fg,
        );

        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 12.0, rect.center().y - 10.0),
            Vec2::splat(20.0),
        );
        let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(icon_rect));
        draw_pixel_icon(&mut child_ui, icon, 2.0);
    }
    response
}

/// Decorative barn-wood plank horizontal lines on sidebar background.
pub fn paint_sidebar_wood_grain(ui: &Ui) {
    let r = ui.max_rect();
    let p = ui.painter();
    let mut y = r.top() + 44.0;
    while y < r.bottom() {
        p.line_segment(
            [Pos2::new(r.left() + 3.0, y), Pos2::new(r.right() - 3.0, y)],
            Stroke::new(1.5_f32, WOOD_PLANK_LINE),
        );
        y += 52.0;
    }
}

/// Crisp Stardew pixel toggle switch.
pub fn toggle_switch(ui: &mut Ui, on: bool) -> Response {
    let desired = Vec2::new(44.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let bg = if on { JUNIMO_GREEN } else { PARCHMENT_DIM };
        p.rect_filled(rect, 0.0, bg);
        p.rect_stroke(
            rect,
            0.0,
            Stroke::new(2.0_f32, WOOD_OUTLINE),
            StrokeKind::Inside,
        );

        let thumb_x = if on { rect.right() - 20.0 } else { rect.left() + 4.0 };
        let thumb = Rect::from_min_size(Pos2::new(thumb_x, rect.top() + 4.0), Vec2::new(16.0, 16.0));
        p.rect_filled(thumb, 0.0, PARCHMENT_HI);
        p.rect_stroke(
            thumb,
            0.0,
            Stroke::new(1.5_f32, WOOD_OUTLINE),
            StrokeKind::Inside,
        );
    }
    response
}

/// Sharp pixel badge tag with crisp dark outline.
pub fn pixel_badge(ui: &mut Ui, text: &str, fill: Color32, fg: Color32) -> Response {
    let loc = crate::i18n::localize_str(text);
    let text = loc.as_ref();
    Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::ZERO)
        .stroke(Stroke::new(1.5_f32, WOOD_OUTLINE))
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).size(12.5).color(fg));
        })
        .response
}

pub fn draw_pixel_junimo(ui: &mut Ui, pixel_size: f32) {
    draw_pixel_icon(ui, PixelIcon::Junimo, pixel_size);
}

/// Subtle Stardew warm wood/linen pixel texture on the Layer-1 desk background.
pub fn paint_desk_pattern(ui: &Ui) {
    let r = ui.max_rect();
    let p = ui.painter();
    let dot_color = Color32::from_rgba_unmultiplied(120, 68, 28, 28);
    let step = 24.0;
    let mut y = r.top() + 12.0;
    let mut row = 0usize;
    while y < r.bottom() {
        let mut x = r.left() + if row % 2 == 0 { 12.0 } else { 24.0 };
        while x < r.right() {
            p.rect_filled(Rect::from_min_size(Pos2::new(x, y), Vec2::splat(2.0)), 0.0, dot_color);
            x += step;
        }
        y += step;
        row += 1;
    }
}

/// Interactive Stardew KPI Stat Card (clickable to filter!).
pub fn pixel_kpi_card(
    ui: &mut Ui,
    label: &str,
    value: &str,
    accent: Color32,
    selected: bool,
    width: f32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 72.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        let fill = if selected {
            HONEY_SOFT
        } else if response.hovered() {
            PARCHMENT_HI
        } else {
            PARCHMENT_CARD
        };
        // Hard drop shadow
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(rect.left() + 3.0, rect.bottom()),
                Pos2::new(rect.right() + 3.0, rect.bottom() + 3.0),
            ),
            0.0,
            DROP_SHADOW,
        );
        p.rect_filled(rect, 0.0, fill);
        // 5px left semantic status bar
        p.rect_filled(
            Rect::from_min_size(Pos2::new(rect.left() + 2.0, rect.top() + 2.0), Vec2::new(5.0, rect.height() - 4.0)),
            0.0,
            accent,
        );
        p.rect_stroke(
            rect,
            0.0,
            Stroke::new(if selected { 2.5_f32 } else { 2.0_f32 }, WOOD_OUTLINE),
            StrokeKind::Inside,
        );
        p.text(
            Pos2::new(rect.left() + 14.0, rect.top() + 16.0),
            Align2::LEFT_CENTER,
            label,
            FontId::new(12.5, FontFamily::Proportional),
            INK_MUTED,
        );
        // Huge 38px double-pass bold number on the right (taller than the top-left label!)
        let num_pos = Pos2::new(rect.right() - 14.0, rect.center().y + 5.0);
        let num_font = FontId::new(38.0, FontFamily::Proportional);
        p.text(
            Pos2::new(num_pos.x + 1.5, num_pos.y + 1.5),
            Align2::RIGHT_CENTER,
            value,
            num_font.clone(),
            Color32::from_rgba_unmultiplied(64, 30, 12, 48),
        );
        p.text(num_pos, Align2::RIGHT_CENTER, value, num_font.clone(), INK_PRIMARY);
        p.text(
            Pos2::new(num_pos.x + 1.2, num_pos.y),
            Align2::RIGHT_CENTER,
            value,
            num_font,
            INK_PRIMARY,
        );
    }
    response
}

/// Stardew Mod row card with 5px semantic left status stripe for instant visual scanning.
pub fn stardew_mod_card(
    ui: &mut Ui,
    fill: Color32,
    border: Color32,
    status_stripe: Color32,
    add_contents: impl FnOnce(&mut Ui),
) {
    let resp = Frame::new()
        .fill(fill)
        .corner_radius(CornerRadius::ZERO)
        .stroke(Stroke::new(2.0_f32, border))
        .inner_margin(Margin {
            left: 16,
            right: 12,
            top: 9,
            bottom: 9,
        })
        .show(ui, add_contents);

    let r = resp.response.rect;
    let p = ui.painter();
    p.rect_filled(
        Rect::from_min_max(
            Pos2::new(r.left() + 2.0, r.bottom()),
            Pos2::new(r.right() + 2.0, r.bottom() + 2.0),
        ),
        0.0,
        DROP_SHADOW,
    );
    p.rect_filled(
        Rect::from_min_size(
            Pos2::new(r.left() + 2.0, r.top() + 2.0),
            Vec2::new(5.0, r.height() - 4.0),
        ),
        0.0,
        status_stripe,
    );
    p.line_segment(
        [Pos2::new(r.left() + 7.0, r.top() + 2.0), Pos2::new(r.right() - 2.0, r.top() + 2.0)],
        Stroke::new(1.5_f32, PARCHMENT_HI),
    );
    p.line_segment(
        [Pos2::new(r.left() + 7.0, r.bottom() - 2.0), Pos2::new(r.right() - 2.0, r.bottom() - 2.0)],
        Stroke::new(2.0_f32, PARCHMENT_SHADOW),
    );
}

/// Authentic Stardew pixel progress bar with dark wood trough, bright fill & crisp centered text.
pub fn pixel_progress_bar(ui: &mut Ui, ratio: f32, text: &str, fill: Color32) {
    let width = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    p.rect_filled(rect, 0.0, WOOD_BAR_BG);
    let inner = rect.shrink(2.0);
    let fill_w = (inner.width() * ratio.clamp(0.0, 1.0)).round();
    if fill_w > 0.0 {
        let filled = Rect::from_min_size(inner.min, Vec2::new(fill_w, inner.height()));
        p.rect_filled(filled, 0.0, fill);
        p.rect_filled(
            Rect::from_min_size(filled.min, Vec2::new(fill_w, 3.0)),
            0.0,
            PARCHMENT_HI,
        );
    }
    p.rect_stroke(
        rect,
        0.0,
        Stroke::new(2.0_f32, WOOD_OUTLINE),
        StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::new(13.0, FontFamily::Proportional),
        Color32::WHITE,
    );
}

/// Floating auto-dismiss Stardew Toast notification banner.
pub fn show_pixel_toast(ctx: &egui::Context, msg: &str, is_err: bool) -> bool {
    let mut dismissed = false;
    egui::Area::new(egui::Id::new("junimo_pixel_toast"))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_TOP, Vec2::new(60.0, 42.0))
        .show(ctx, |ui| {
            let accent = if is_err { BERRY_WARN } else { JUNIMO_GREEN };
            let bg = if is_err { BERRY_SOFT } else { HONEY_SOFT };
            let resp = Frame::new()
                .fill(bg)
                .corner_radius(CornerRadius::ZERO)
                .stroke(Stroke::new(2.0_f32, WOOD_OUTLINE))
                .inner_margin(Margin {
                    left: 14,
                    right: 10,
                    top: 8,
                    bottom: 8,
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new(msg).size(13.5).color(INK_PRIMARY));
                        ui.add_space(6.0);
                        if pixel_chip_button(ui, "×", PixelBtnStyle::Parchment).clicked() {
                            dismissed = true;
                        }
                    });
                });
            let r = resp.response.rect;
            let p = ui.painter();
            p.rect_filled(
                Rect::from_min_max(
                    Pos2::new(r.left() + 3.0, r.bottom()),
                    Pos2::new(r.right() + 3.0, r.bottom() + 3.0),
                ),
                0.0,
                DROP_SHADOW,
            );
            p.rect_filled(
                Rect::from_min_size(Pos2::new(r.left() + 2.0, r.top() + 2.0), Vec2::new(5.0, r.height() - 4.0)),
                0.0,
                accent,
            );
        });
    dismissed
}

/// Crisp double-pass bold pixel text (makes Mod names pop cleanly without blur).
pub fn pixel_bold_label(ui: &mut Ui, text: &str, size: f32, color: Color32) {
    let loc = crate::i18n::localize_str(text);
    let text = loc.as_ref();
    let font = FontId::new(size, FontFamily::Proportional);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font.clone(), color);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(galley.size().x + 2.0, galley.size().y + 2.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        p.text(Pos2::new(rect.left(), rect.center().y), Align2::LEFT_CENTER, text, font.clone(), color);
        p.text(Pos2::new(rect.left() + 0.9, rect.center().y), Align2::LEFT_CENTER, text, font, color);
    }
}

/// Independent square Stardew action button (for "查更新" and "添加").
pub fn pixel_square_button(ui: &mut Ui, label: &str, style: PixelBtnStyle, side: f32) -> Response {
    pixel_button_sized(ui, label, style, Vec2::new(side, side))
}

/// Custom Stardew pixel-framed search box with exact 28px height matching pixel_chip_button!
pub fn pixel_search_box(ui: &mut Ui, query: &mut String, hint: &str, width: f32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 0.0, PARCHMENT_INPUT);
    p.rect_stroke(rect, 0.0, Stroke::new(2.0_f32, WOOD_OUTLINE), egui::StrokeKind::Inside);

    let inner = rect.shrink2(Vec2::new(6.0, 2.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 5.0;
    draw_pixel_icon(&mut child, PixelIcon::Search, 1.6);
    let clear_reserve = if query.is_empty() { 0.0 } else { 22.0 };
    let edit_w = (inner.width() - 24.0 - clear_reserve).max(60.0);
    child.add_sized(
        Vec2::new(edit_w, 20.0),
        egui::TextEdit::singleline(query)
            .frame(false)
            .font(FontId::new(13.0, FontFamily::Proportional))
            .hint_text(egui::RichText::new(hint).size(12.5).color(INK_MUTED)),
    );
    if !query.is_empty() {
        let clr_btn = child.add_sized(
            Vec2::new(18.0, 18.0),
            egui::Button::new(egui::RichText::new("×").size(12.0).color(INK_PRIMARY))
                .fill(PARCHMENT_DIM)
                .stroke(Stroke::NONE),
        );
        if clr_btn.clicked() {
            query.clear();
        }
    }
}

/// Truncates a UTF-8 string cleanly by character count with an ellipsis (`…`).
pub fn truncate_ellipsis(s: &str, max_chars: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars || max_chars < 2 {
        s.to_string()
    } else {
        let mut out: String = chars[..max_chars - 1].iter().collect();
        out.push('…');
        out
    }
}

/// Formats Stardew gold amounts compactly so huge numbers (e.g. 999,999,999 G) never overflow badges.
pub fn format_gold_compact(money: i64) -> String {
    let abs = money.unsigned_abs();
    let sign = if money < 0 { "-" } else { "" };
    if abs >= 100_000_000 {
        format!("{sign}{:.2}亿 G", (abs as f64) / 100_000_000.0)
    } else if abs >= 10_000_000 {
        format!("{sign}{:.1}万 G", (abs as f64) / 10_000.0)
    } else {
        let raw = abs.to_string();
        let mut out = String::with_capacity(raw.len() + 4);
        for (i, ch) in raw.chars().rev().enumerate() {
            if i > 0 && i % 3 == 0 {
                out.push(',');
            }
            out.push(ch);
        }
        let grouped: String = out.chars().rev().collect();
        format!("{sign}{grouped} G")
    }
}

/// Pixel-styled Pie Chart for Save Backup retention & storage preference visualization.
pub fn pixel_pie_chart(
    ui: &mut Ui,
    ratio: f32,
    used_color: Color32,
    free_color: Color32,
    center_label: &str,
    radius: f32,
) {
    let side = radius * 2.0 + 8.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    let center = rect.center();
    p.circle_filled(center, radius, free_color);

    let clamped = ratio.clamp(0.02, 0.99);
    let steps = 48usize;
    let max_angle = std::f32::consts::TAU * clamped;
    let start_angle = -std::f32::consts::FRAC_PI_2;
    let mut pts = Vec::with_capacity(steps + 2);
    pts.push(center);
    for i in 0..=steps {
        let a = start_angle + max_angle * (i as f32 / steps as f32);
        pts.push(Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin()));
    }
    p.add(egui::Shape::convex_polygon(pts, used_color, Stroke::NONE));
    p.circle_stroke(center, radius, Stroke::new(2.5_f32, WOOD_OUTLINE));

    // Inner parchment hole (donut-pie look for crisp label)
    let inner_r = radius * 0.56;
    p.circle_filled(center, inner_r, PARCHMENT_CARD);
    p.circle_stroke(center, inner_r, Stroke::new(2.0_f32, WOOD_OUTLINE));
    p.text(
        center,
        Align2::CENTER_CENTER,
        center_label,
        FontId::new(13.5, FontFamily::Proportional),
        INK_PRIMARY,
    );
}

/// Skeuomorphic Stardew Valley in-game Gold Coin Counter box!
pub fn stardew_gold_coin_bar(ui: &mut Ui, money: i64) {
    let resp = Frame::new()
        .fill(Color32::from_rgb(255, 224, 130))
        .corner_radius(CornerRadius::ZERO)
        .stroke(Stroke::new(3.0_f32, WOOD_OUTLINE))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                draw_pixel_icon(ui, PixelIcon::Coin, 3.0);
                ui.add_space(6.0);
                ui.label(egui::RichText::new("G").size(22.0).color(WOOD_MID));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let formatted = format_money_commas(money);
                    pixel_bold_label(ui, &formatted, 26.0, INK_PRIMARY);
                });
            });
        });
    let r = resp.response.rect;
    ui.painter().line_segment(
        [Pos2::new(r.left() + 3.0, r.top() + 3.0), Pos2::new(r.right() - 3.0, r.top() + 3.0)],
        Stroke::new(2.0_f32, GOLD_HI),
    );
}

fn format_money_commas(v: i64) -> String {
    let s = v.abs().to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    if v < 0 {
        out.push('-');
    }
    out.chars().rev().collect()
}

/// Stardew-style recessed wooden trough with blocky pixel bar chart for live CPU / Memory telemetry.
pub fn pixel_perf_bars(
    ui: &mut Ui,
    points: &std::collections::VecDeque<f32>,
    max_val: f32,
    bar_color: Color32,
    height: f32,
) {
    let width = ui.available_width().max(110.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
    let p = ui.painter();

    // Recessed dark wooden trough + crisp 2px pixel outline
    p.rect_filled(rect, 0.0, WOOD_BAR_BG);
    p.rect_stroke(rect, 0.0, Stroke::new(2.0_f32, WOOD_OUTLINE), egui::StrokeKind::Inside);

    // Subtle horizontal pixel reference lines (50% and 75%)
    for frac in [0.5_f32, 0.75_f32] {
        let y = rect.bottom() - 3.0 - (rect.height() - 6.0) * frac;
        p.line_segment(
            [Pos2::new(rect.left() + 3.0, y), Pos2::new(rect.right() - 3.0, y)],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(245, 224, 180, 32)),
        );
    }

    let slots = 36usize;
    let inner = rect.shrink(4.0);
    let step = inner.width() / slots as f32;
    let bar_w = (step - 1.5).max(2.0);
    let denom = max_val.max(1.0);
    let start_slot = slots.saturating_sub(points.len());

    let hi_color = Color32::from_rgb(
        bar_color.r().saturating_add(36),
        bar_color.g().saturating_add(36),
        bar_color.b().saturating_add(36),
    );

    for (idx, val) in points.iter().enumerate() {
        let slot = start_slot + idx;
        let ratio = (*val / denom).clamp(0.04, 1.0);
        let bh = (inner.height() * ratio).max(3.0);
        let x0 = inner.left() + slot as f32 * step;
        let bar_rect = egui::Rect::from_min_max(
            Pos2::new(x0, inner.bottom() - bh),
            Pos2::new((x0 + bar_w).min(inner.right()), inner.bottom()),
        );
        p.rect_filled(bar_rect, 0.0, bar_color);
        let cap = egui::Rect::from_min_max(
            bar_rect.min,
            Pos2::new(bar_rect.right(), (bar_rect.top() + 2.0).min(bar_rect.bottom())),
        );
        p.rect_filled(cap, 0.0, hi_color);
    }
}

/// Strict Windows-Metro-style Stardew Tile: locked exact (width, height), clipped content,
/// crisp 2.5px wooden outline, top parchment sheen, optional left accent stripe, zero overflow!
pub fn metro_tile(
    ui: &mut Ui,
    width: f32,
    height: f32,
    fill: Color32,
    accent: Option<Color32>,
    add_contents: impl FnOnce(&mut Ui),
) {
    let w = width.max(60.0);
    let h = height.max(44.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        // Crisp 2.5px hard pixel drop shadow
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(rect.left() + 3.0, rect.bottom()),
                Pos2::new(rect.right() + 3.0, rect.bottom() + 3.0),
            ),
            0.0,
            DROP_SHADOW,
        );
        p.rect_filled(
            Rect::from_min_max(
                Pos2::new(rect.right(), rect.top() + 3.0),
                Pos2::new(rect.right() + 3.0, rect.bottom() + 3.0),
            ),
            0.0,
            DROP_SHADOW,
        );
        p.rect_filled(rect, 0.0, fill);
        // Subtle top parchment highlight sheen
        p.line_segment(
            [Pos2::new(rect.left() + 3.0, rect.top() + 3.0), Pos2::new(rect.right() - 3.0, rect.top() + 3.0)],
            Stroke::new(2.0_f32, PARCHMENT_HI),
        );
        if let Some(acc) = accent {
            p.rect_filled(
                Rect::from_min_size(Pos2::new(rect.left() + 2.5, rect.top() + 2.5), Vec2::new(5.5, rect.height() - 5.0)),
                0.0,
                acc,
            );
        }
        p.rect_stroke(rect, 0.0, Stroke::new(2.5_f32, WOOD_OUTLINE), StrokeKind::Inside);
    }

    let left_pad = if accent.is_some() { 14.0 } else { 11.0 };
    let inner = Rect::from_min_max(
        Pos2::new(rect.left() + left_pad, rect.top() + 9.0),
        Pos2::new(rect.right() - 10.0, rect.bottom() - 8.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
    );
    child.set_clip_rect(inner.intersect(ui.clip_rect()));
    add_contents(&mut child);
}

/// Compact Stardew page banner that fits cleanly in Row 1 alongside square action buttons.
pub fn compact_page_banner(
    ui: &mut Ui,
    width: f32,
    height: f32,
    icon: PixelIcon,
    title: &str,
    subtitle: &str,
) {
    metro_tile(ui, width, height, PARCHMENT_BG, Some(GOLD_COIN), |ui| {
        ui.horizontal_centered(|ui| {
            draw_pixel_icon(ui, icon, 2.7);
            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                pixel_bold_label(ui, title, 19.0, INK_PRIMARY);
                ui.add(egui::Label::new(egui::RichText::new(subtitle).size(12.0).color(INK_MUTED)).truncate());
            });
        });
    });
}

/// Big, chunky Stardew game-style Hero Action Button (for prominent Launch Game CTA).
pub fn stardew_hero_button(
    ui: &mut Ui,
    text: &str,
    style: PixelBtnStyle,
    desired: Vec2,
) -> Response {
    let resp = pixel_button_sized(ui, text, style, desired);
    if ui.is_rect_visible(resp.rect) {
        let time = ui.ctx().input(|i| i.time);
        let p = ui.painter();
        let r = resp.rect;
        // Animated pixel sparkles on hover or active green hero button
        if resp.hovered() || matches!(style, PixelBtnStyle::Green) {
            let sparkle_phase = ((time * 4.0) as i32) % 4;
            let pts = [
                Pos2::new(r.left() + 10.0, r.top() + 8.0),
                Pos2::new(r.right() - 12.0, r.top() + 9.0),
                Pos2::new(r.left() + 14.0, r.bottom() - 10.0),
                Pos2::new(r.right() - 14.0, r.bottom() - 10.0),
            ];
            for (idx, pt) in pts.iter().enumerate() {
                if (idx as i32 == sparkle_phase) || (resp.hovered() && (idx as i32 == (sparkle_phase + 2) % 4)) {
                    p.rect_filled(Rect::from_center_size(*pt, Vec2::new(6.0, 2.0)), 0.0, GOLD_HI);
                    p.rect_filled(Rect::from_center_size(*pt, Vec2::new(2.0, 6.0)), 0.0, GOLD_HI);
                }
            }
            if resp.hovered() {
                p.rect_stroke(r.shrink(2.0), 0.0, Stroke::new(2.0_f32, GOLD_HI), StrokeKind::Inside);
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(85));
            }
        }
    }
    resp
}

/// Richly illustrated & pixel-animated Stardew Valley Panorama 4-Stage Launch Progress Bar!
/// Features drifting pixel clouds, twinkling fireflies, meadow grass & wooden fence,
/// 4 Stardew landmarks, marching diagonal pixel progress rail, and a bouncing blinking Junimo sprite.
pub fn stardew_stage_flowchart(
    ui: &mut Ui,
    width: f32,
    stage: usize,
    is_running: bool,
    active_cnt: usize,
    skipped_cnt: usize,
    err_cnt: usize,
) {
    let height = 108.0;
    metro_tile(ui, width, height, PARCHMENT_BG, Some(WOOD_OUTLINE), |ui| {
        let inner_w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(inner_w, height - 18.0), Sense::hover());
        let p = ui.painter();
        let time = ui.ctx().input(|i| i.time);
        // Request gentle ~12fps retro pixel animation cadence
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(85));

        // 1. Layered Pixel-Stepped Stardew Sky Backdrop
        let sky_rect = Rect::from_min_max(rect.min, Pos2::new(rect.right(), rect.bottom() - 24.0));
        let (sky_top, sky_mid, sky_bot) = if err_cnt > 0 || skipped_cnt > 0 {
            (
                Color32::from_rgb(138, 72, 68),
                Color32::from_rgb(186, 112, 86),
                Color32::from_rgb(236, 178, 126),
            )
        } else if stage >= 3 {
            (
                Color32::from_rgb(78, 152, 212),
                Color32::from_rgb(126, 192, 232),
                Color32::from_rgb(198, 232, 240),
            )
        } else if is_running {
            (
                Color32::from_rgb(92, 134, 196),
                Color32::from_rgb(154, 174, 218),
                Color32::from_rgb(242, 208, 152),
            )
        } else {
            (
                Color32::from_rgb(104, 168, 218),
                Color32::from_rgb(158, 206, 236),
                Color32::from_rgb(232, 236, 204),
            )
        };
        let band_h = sky_rect.height() / 3.0;
        p.rect_filled(Rect::from_min_size(sky_rect.min, Vec2::new(sky_rect.width(), band_h + 1.0)), 0.0, sky_top);
        p.rect_filled(Rect::from_min_size(Pos2::new(sky_rect.left(), sky_rect.top() + band_h), Vec2::new(sky_rect.width(), band_h + 1.0)), 0.0, sky_mid);
        p.rect_filled(Rect::from_min_size(Pos2::new(sky_rect.left(), sky_rect.top() + band_h * 2.0), Vec2::new(sky_rect.width(), band_h + 1.0)), 0.0, sky_bot);

        // 2. Drifting Pixel Clouds (snapped to 2px grid!)
        let cloud_col = Color32::from_rgba_unmultiplied(255, 252, 242, 220);
        let cloud_shadow = Color32::from_rgba_unmultiplied(216, 224, 232, 170);
        let span_cloud = (sky_rect.width() + 80.0).max(200.0);
        for (idx, (speed, y_off, cw)) in [(12.0_f64, 10.0_f32, 42.0_f32), (8.0, 22.0, 32.0), (15.0, 14.0, 36.0)].iter().enumerate() {
            let raw_x = ((time * speed + (idx as f64) * 190.0) % (span_cloud as f64)) as f32;
            let cx = sky_rect.left() - 40.0 + ((raw_x / 2.0).floor() * 2.0);
            let cy = sky_rect.top() + *y_off;
            if cx + *cw > sky_rect.left() && cx < sky_rect.right() {
                p.rect_filled(Rect::from_min_size(Pos2::new(cx, cy + 6.0), Vec2::new(*cw, 8.0)), 0.0, cloud_shadow);
                p.rect_filled(Rect::from_min_size(Pos2::new(cx + 4.0, cy), Vec2::new(*cw - 8.0, 10.0)), 0.0, cloud_col);
                p.rect_filled(Rect::from_min_size(Pos2::new(cx, cy + 4.0), Vec2::new(*cw, 8.0)), 0.0, cloud_col);
            }
        }

        // 3. Twinkling Pixel Sparkles / Fireflies
        for i in 0..7 {
            let phase = (time * 3.2 + i as f64 * 1.1).sin();
            if phase > 0.25 {
                let sx = sky_rect.left() + 24.0 + ((i as f32 + 0.5) / 7.0) * (sky_rect.width() - 48.0);
                let sy = sky_rect.top() + 8.0 + ((i * 19) % 28) as f32;
                let sz = if phase > 0.72 { 4.0 } else { 2.0 };
                p.rect_filled(Rect::from_center_size(Pos2::new(sx, sy), Vec2::splat(sz)), 0.0, GOLD_HI);
            }
        }

        // 4. Pixel Meadow Grass + Wooden Farm Fence + Wildflowers
        let grass_top = rect.bottom() - 24.0;
        p.rect_filled(Rect::from_min_max(Pos2::new(rect.left(), grass_top), Pos2::new(rect.right(), grass_top + 6.0)), 0.0, JUNIMO_HI);
        p.rect_filled(Rect::from_min_max(Pos2::new(rect.left(), grass_top + 6.0), rect.max), 0.0, Color32::from_rgb(92, 166, 62));
        // Wooden fence posts along meadow edge
        let mut fx = rect.left() + 12.0;
        while fx < rect.right() - 10.0 {
            p.rect_filled(Rect::from_min_size(Pos2::new(fx, grass_top - 8.0), Vec2::new(4.0, 10.0)), 0.0, WOOD_MID);
            fx += 28.0;
        }
        p.rect_filled(Rect::from_min_size(Pos2::new(rect.left(), grass_top - 5.0), Vec2::new(rect.width(), 2.0)), 0.0, WOOD_LIGHT);
        // Wildflowers (pixel dots)
        let flower_cols = [GOLD_HI, Color32::from_rgb(246, 134, 168), Color32::from_rgb(138, 214, 250)];
        for i in 0..10 {
            let wx = rect.left() + 18.0 + ((i as f32) / 10.0) * (rect.width() - 36.0);
            let wy = grass_top + 8.0 + ((i * 7) % 14) as f32;
            p.rect_filled(Rect::from_min_size(Pos2::new(wx, wy), Vec2::splat(3.0)), 0.0, flower_cols[i % 3]);
        }

        // Crisp outer pixel border around panorama canvas
        p.rect_stroke(rect, 0.0, Stroke::new(2.0_f32, WOOD_OUTLINE), StrokeKind::Inside);

        // 5. 4 Stardew Landmarks & Animated Marching Progress Rail
        let stations = [
            ("农场小屋", "SMAPI 就绪"),
            ("社区中心", if is_running { "启动进程中" } else { "等待出发" }),
            ("祝尼魔小屋", if active_cnt > 0 { "已加载 Mod" } else { "装载模组" }),
            ("鹈鹕镇广场", if stage >= 3 { "谷内运行中" } else { "准备进入" }),
        ];
        let count = stations.len();
        let margin_x = 64.0_f32.min(rect.width() * 0.13);
        let span_w = (rect.width() - margin_x * 2.0).max(120.0);
        let cy = rect.top() + 45.0;

        let xs: Vec<f32> = (0..count)
            .map(|i| rect.left() + margin_x + span_w * (i as f32 / (count - 1) as f32))
            .collect();

        // Wooden rail track
        let track_rect = Rect::from_min_max(Pos2::new(xs[0], cy - 6.0), Pos2::new(xs[count - 1], cy + 6.0));
        p.rect_filled(track_rect, 0.0, WOOD_BAR_BG);
        p.rect_stroke(track_rect, 0.0, Stroke::new(2.0_f32, WOOD_OUTLINE), StrokeKind::Inside);

        let progress_frac = if stage == 0 && !is_running {
            0.0_f32
        } else {
            (stage.min(3) as f32) / 3.0
        };
        if progress_frac > 0.0 {
            let fill_w = (xs[count - 1] - xs[0]) * progress_frac;
            let prog_rect = Rect::from_min_max(Pos2::new(xs[0] + 2.0, cy - 4.0), Pos2::new(xs[0] + fill_w, cy + 4.0));
            let track_col = if err_cnt > 0 || skipped_cnt > 0 { GOLD_COIN } else { JUNIMO_GREEN };
            p.rect_filled(prog_rect, 0.0, track_col);
            // Marching pixel highlight dashes
            let shift = ((time * 28.0) as i32 % 12) as f32;
            let mut hx = prog_rect.left() - 12.0 + shift;
            while hx < prog_rect.right() {
                let x0 = hx.max(prog_rect.left());
                let x1 = (hx + 5.0).min(prog_rect.right());
                if x1 > x0 {
                    p.rect_filled(
                        Rect::from_min_max(Pos2::new(x0, cy - 3.0), Pos2::new(x1, cy - 1.0)),
                        0.0,
                        Color32::from_rgba_unmultiplied(255, 255, 255, 130),
                    );
                }
                hx += 12.0;
            }
        }

        // Draw each station medallion + label
        for (i, (title, sub)) in stations.iter().enumerate() {
            let cx = xs[i];
            let done = stage > i || (stage == 3 && i == 3);
            let active = stage == i && is_running && !done;
            let has_err = i == 2 && (err_cnt > 0 || skipped_cnt > 0);

            let (box_fill, gem_col, icon_txt) = if has_err {
                (BERRY_SOFT, BERRY_WARN, "!")
            } else if done {
                (JUNIMO_SOFT, JUNIMO_GREEN, "✓")
            } else if active {
                (HONEY_SOFT, GOLD_COIN, "▶")
            } else {
                (PARCHMENT_CARD, PARCHMENT_DIM, ["1", "2", "3", "4"][i])
            };

            let node_r = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(34.0, 34.0));
            p.rect_filled(node_r.translate(Vec2::new(2.0, 2.0)), 0.0, DROP_SHADOW);
            p.rect_filled(node_r, 0.0, box_fill);
            p.rect_stroke(node_r, 0.0, Stroke::new(2.5_f32, WOOD_OUTLINE), StrokeKind::Inside);
            let gem_r = node_r.shrink(5.0);
            p.rect_filled(gem_r, 0.0, gem_col);
            p.rect_stroke(gem_r, 0.0, Stroke::new(1.5_f32, WOOD_OUTLINE), StrokeKind::Inside);
            p.text(
                gem_r.center(),
                Align2::CENTER_CENTER,
                icon_txt,
                FontId::new(13.0, FontFamily::Proportional),
                if done || has_err { Color32::WHITE } else { INK_PRIMARY },
            );

            // Crisp pill label on grass below
            let pill_r = Rect::from_center_size(Pos2::new(cx, rect.bottom() - 14.0), Vec2::new(92.0, 22.0));
            p.rect_filled(pill_r, 0.0, Color32::from_rgba_unmultiplied(43, 17, 7, 175));
            p.text(
                Pos2::new(cx, rect.bottom() - 18.0),
                Align2::CENTER_CENTER,
                *title,
                FontId::new(11.5, FontFamily::Proportional),
                PARCHMENT_HI,
            );
            p.text(
                Pos2::new(cx, rect.bottom() - 7.0),
                Align2::CENTER_CENTER,
                *sub,
                FontId::new(9.5, FontFamily::Proportional),
                GOLD_HI,
            );
        }

        // 6. Animated Bouncing & Blinking Pixel Junimo Sprite perched above active station!
        let j_idx = stage.min(3);
        let jx = xs[j_idx];
        let hop = ((((time * 5.2).sin().abs() * 8.0) / 2.0).floor() * 2.0) as f32;
        let jy = cy - 23.0 - hop;
        let blinking = ((time * 10.0) as i32 % 35) == 0;
        let j_body = if err_cnt > 0 || skipped_cnt > 0 {
            BERRY_HI
        } else if stage >= 3 {
            JUNIMO_HI
        } else {
            JUNIMO_GREEN
        };
        let px = 2.5_f32;
        // Stem + leaf
        p.rect_filled(Rect::from_min_size(Pos2::new(jx - px, jy - px * 4.5), Vec2::new(px, px * 1.5)), 0.0, WOOD_OUTLINE);
        p.rect_filled(Rect::from_min_size(Pos2::new(jx, jy - px * 5.0), Vec2::new(px * 2.0, px)), 0.0, JUNIMO_HI);
        // Junimo rounded-pixel body
        let body_r = Rect::from_center_size(Pos2::new(jx, jy), Vec2::new(px * 7.0, px * 6.0));
        p.rect_filled(body_r, 0.0, j_body);
        p.rect_stroke(body_r, 0.0, Stroke::new(1.5_f32, WOOD_OUTLINE), StrokeKind::Inside);
        // Eyes (blink periodically!)
        if !blinking {
            p.rect_filled(Rect::from_min_size(Pos2::new(jx - px * 1.8, jy - px * 0.6), Vec2::splat(px)), 0.0, WOOD_OUTLINE);
            p.rect_filled(Rect::from_min_size(Pos2::new(jx + px * 0.8, jy - px * 0.6), Vec2::splat(px)), 0.0, WOOD_OUTLINE);
        } else {
            p.rect_filled(Rect::from_min_size(Pos2::new(jx - px * 2.0, jy), Vec2::new(px * 1.4, 1.5)), 0.0, WOOD_OUTLINE);
            p.rect_filled(Rect::from_min_size(Pos2::new(jx + px * 0.6, jy), Vec2::new(px * 1.4, 1.5)), 0.0, WOOD_OUTLINE);
        }
        // Little pixel arms
        let arm_dy = if hop > 3.0 { -px } else { 0.0 };
        p.rect_filled(Rect::from_min_size(Pos2::new(body_r.left() - px, jy + arm_dy), Vec2::splat(px)), 0.0, WOOD_OUTLINE);
        p.rect_filled(Rect::from_min_size(Pos2::new(body_r.right(), jy + arm_dy), Vec2::splat(px)), 0.0, WOOD_OUTLINE);
    });
}

/// Apply optional live color & corner-radius overrides from a user-installed `native-egui` theme pack.
pub fn apply_native_theme_tokens(ctx: &egui::Context, tokens: Option<&crate::theme_registry::NativeThemeTokens>) {
    apply_stardew_theme(ctx);
    let Some(t) = tokens else {
        return;
    };
    let mut style = (*ctx.style()).clone();
    if let Some(hex) = t.desk_bg.as_deref().and_then(crate::theme_registry::parse_hex_color) {
        style.visuals.panel_fill = hex;
    }
    if let Some(hex) = t.panel_bg.as_deref().and_then(crate::theme_registry::parse_hex_color) {
        style.visuals.faint_bg_color = hex;
        style.visuals.window_fill = hex;
    }
    if let Some(hex) = t.card_bg.as_deref().and_then(crate::theme_registry::parse_hex_color) {
        style.visuals.widgets.noninteractive.bg_fill = hex;
        style.visuals.widgets.inactive.bg_fill = hex;
    }
    if let Some(hex) = t.ink_primary.as_deref().and_then(crate::theme_registry::parse_hex_color) {
        style.visuals.override_text_color = Some(hex);
    }
    if let Some(hex) = t.accent_primary.as_deref().and_then(crate::theme_registry::parse_hex_color) {
        style.visuals.selection.bg_fill = hex;
    }
    if let Some(hex) = t.border_color.as_deref().and_then(crate::theme_registry::parse_hex_color) {
        style.visuals.window_stroke.color = hex;
        style.visuals.widgets.inactive.bg_stroke.color = hex;
        style.visuals.widgets.noninteractive.bg_stroke.color = hex;
    }
    if let Some(r) = t.corner_radius {
        let cr = CornerRadius::same(r.clamp(0.0, 24.0) as u8);
        style.visuals.window_corner_radius = cr;
        style.visuals.widgets.noninteractive.corner_radius = cr;
        style.visuals.widgets.inactive.corner_radius = cr;
        style.visuals.widgets.hovered.corner_radius = cr;
        style.visuals.widgets.active.corner_radius = cr;
    }
    ctx.set_style(style);
}
