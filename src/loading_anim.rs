//! Small pixel-art loading animations (hopping Junimos) used in place of plain
//! "loading…" text. Everything is painted with the same pixel-grid sprites as the
//! rest of the app, so it costs a few rects per frame and needs no assets.

use crate::pixel_icons::pixel_palette_color;
use crate::theme::{INK_MUTED, PARCHMENT_CARD, PARCHMENT_SHADOW};
use egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::time::Duration;

/// Repaint interval while an animation is on screen (~30 fps is plenty for pixel hops).
const FRAME: Duration = Duration::from_millis(33);

/// Junimo colours: (body, highlight, shade) as letters understood by `paint_pixel_grid`.
const TINTS: [(char, char, char); 4] = [
    ('G', 'H', 'A'),
    ('Y', 'h', 'o'),
    ('C', 'I', 'C'),
    ('P', 'k', 'P'),
];

/// 10×10 Junimo, legs down. `G/H/A` are swapped for the tint; `K` eyes, `r` blush.
const JUNIMO_STAND: [&str; 10] = [
    "....BBGG..",
    "....B.....",
    "..GGGGGG..",
    ".GHHGGGGG.",
    "AGGGGGGGGA",
    "GGKGGGGKGG",
    "GGrGGGGrGG",
    ".GGGGGGGG.",
    "..G....G..",
    "..G....G..",
];

/// Mid-hop: legs tucked, arms up.
const JUNIMO_HOP: [&str; 10] = [
    "....BBGG..",
    "A...B....A",
    "A.GGGGGG.A",
    ".GHHGGGGG.",
    ".GGGGGGGG.",
    "GGKGGGGKGG",
    "GGrGGGGrGG",
    ".GGGGGGGG.",
    ".GG....GG.",
    "..........",
];

fn paint_tinted_grid(
    painter: &egui::Painter,
    origin: Pos2,
    px: f32,
    frame: &[&str; 10],
    tint: (char, char, char),
    blink: bool,
) {
    let mut shapes = Vec::with_capacity(64);
    for (row, line) in frame.iter().enumerate() {
        for (col, raw_ch) in line.chars().enumerate() {
            let ch = match raw_ch {
                'G' => tint.0,
                'H' => tint.1,
                'A' => tint.2,
                'K' if blink && row == 5 => tint.0,
                other => other,
            };
            let Some(color) = pixel_palette_color(ch) else {
                continue;
            };
            let cell = Rect::from_min_size(
                Pos2::new(origin.x + col as f32 * px, origin.y + row as f32 * px),
                Vec2::splat(px),
            );
            shapes.push(egui::Shape::rect_filled(cell, 0.0, color));
        }
    }
    painter.add(egui::Shape::Vec(shapes));
}

/// Paints one Junimo whose feet rest at `ground` (centre x, ground y).
fn paint_junimo(
    painter: &egui::Painter,
    ground: Pos2,
    px: f32,
    hop_rows: f32,
    time: f64,
    phase: f64,
    tint: (char, char, char),
) {
    let cycle = (time * 2.6 + phase).rem_euclid(1.0); // one hop per ~0.38 s
                                                      // Hop curve: a quick arc, then a short rest on the ground.
    let lift = if cycle < 0.7 {
        (cycle / 0.7 * std::f64::consts::PI).sin()
    } else {
        0.0
    };
    let height = (lift * (px * hop_rows) as f64).round() as f32;
    let airborne = lift > 0.25;
    let blink = ((time + phase * 3.0) * 0.45).rem_euclid(1.0) > 0.94;

    // Shadow shrinks as the Junimo rises.
    let shadow_w = px * (8.0 - (lift as f32) * 3.0);
    painter.rect_filled(
        Rect::from_center_size(
            Pos2::new(ground.x, ground.y + px * 0.5),
            Vec2::new(shadow_w, px),
        ),
        px * 0.5,
        Color32::from_rgba_unmultiplied(74, 34, 14, 46),
    );

    let frame = if airborne { &JUNIMO_HOP } else { &JUNIMO_STAND };
    let origin = Pos2::new(
        (ground.x - px * 5.0).round(),
        (ground.y - px * 10.0 - height).round(),
    );
    paint_tinted_grid(painter, origin, px, frame, tint, blink);
}

/// The big loader: a row of three Junimos hopping in a wave, with an optional
/// one-line caption underneath. Takes the full available width.
pub fn junimo_loader(ui: &mut Ui, caption: Option<&str>) {
    let px = 3.0;
    let caption_h = if caption.is_some() { 22.0 } else { 0.0 };
    let height = px * 16.0 + caption_h + 12.0;
    let width = ui.available_width().max(160.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter_at(rect.expand(2.0));
    let time = ui.input(|i| i.time);
    let ground_y = rect.top() + 6.0 + px * 15.0;
    let spacing = px * 14.0;
    for (i, tint) in TINTS.iter().take(3).enumerate() {
        let x = rect.center().x + (i as f32 - 1.0) * spacing;
        paint_junimo(
            &painter,
            Pos2::new(x, ground_y),
            px,
            5.0,
            time,
            -(i as f64) * 0.18,
            *tint,
        );
    }
    if let Some(text) = caption {
        let dots = ".".repeat(((time * 2.0) as usize % 3) + 1);
        painter.text(
            Pos2::new(rect.center().x, ground_y + 14.0),
            Align2::CENTER_TOP,
            format!("{text}{dots}"),
            FontId::proportional(12.5),
            INK_MUTED,
        );
    }
    ui.ctx().request_repaint_after(FRAME);
}

/// A tiny single hopping Junimo that sits inline (next to a button or a label).
/// `side` is the square size in points (about 18–24 reads well beside text).
pub fn junimo_spinner(ui: &mut Ui, side: f32) {
    let px = (side / 12.0).round().max(2.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(px * 12.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let time = ui.input(|i| i.time);
    let painter = ui.painter_at(rect.expand(px * 2.0));
    paint_junimo(
        &painter,
        Pos2::new(rect.center().x, rect.bottom() - px),
        px,
        2.0,
        time,
        0.0,
        TINTS[0],
    );
    ui.ctx().request_repaint_after(FRAME);
}

/// Paints one hopping Junimo straight onto `painter` (for custom-drawn tiles),
/// feet at `ground`, and keeps the animation running.
pub fn paint_hopping_junimo(ui: &Ui, painter: &egui::Painter, ground: Pos2, px: f32) {
    let time = ui.input(|i| i.time);
    paint_junimo(painter, ground, px, 4.0, time, 0.0, TINTS[0]);
    ui.ctx().request_repaint_after(FRAME);
}

/// A soft card of the given size with one Junimo hopping in the middle; stands in
/// for an image that is still downloading. Returns the card's rect so the caller
/// can tell whether it's on screen.
pub fn junimo_image_placeholder(ui: &mut Ui, size: Vec2) -> Rect {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    if !ui.is_rect_visible(rect) {
        return rect;
    }
    let painter = ui.painter_at(rect.expand(1.0));
    painter.rect_filled(rect, 4.0, PARCHMENT_CARD);
    painter.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0_f32, PARCHMENT_SHADOW),
        egui::StrokeKind::Inside,
    );
    let px = (size.y.min(size.x) / 22.0).clamp(1.0, 3.0).floor();
    let time = ui.input(|i| i.time);
    let ground = Pos2::new(rect.center().x, rect.center().y + px * 5.0);
    paint_junimo(&painter, ground, px, 4.0, time, 0.3, TINTS[1]);
    ui.ctx().request_repaint_after(FRAME);
    rect
}
