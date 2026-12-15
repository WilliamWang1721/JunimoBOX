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
pub const JUNIMO_BTN_GREEN: Color32 = Color32::from_rgb(56, 132, 38); // #388426 (WCAG AA 4.67:1 with white)
pub const JUNIMO_BTN_HI: Color32 = Color32::from_rgb(58, 134, 40); // #3A8628 (WCAG AA 4.54:1 with white)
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

// Seasonal accent palette (original pixel colors; no game assets are embedded)
pub const SNOW_WHITE: Color32 = Color32::from_rgb(250, 252, 255);
pub const SNOW_SHADE: Color32 = Color32::from_rgb(196, 222, 242);
pub const ICE_BLUE: Color32 = Color32::from_rgb(160, 208, 240);
pub const BLOSSOM_PINK: Color32 = Color32::from_rgb(246, 140, 176);
pub const AUTUMN_ORANGE: Color32 = Color32::from_rgb(232, 124, 40);
pub const AUTUMN_RED: Color32 = Color32::from_rgb(196, 64, 36);
pub const SOIL_DARK: Color32 = Color32::from_rgb(92, 50, 24);
pub const SOIL_MID: Color32 = Color32::from_rgb(122, 70, 34);

// ============================================================================
// Pixel shape builder & Stardew frame primitives
// ============================================================================

/// Collects flat pixel rects so an entire framed box can be painted *behind* its contents
/// in a single shape (reserved with `Shape::Noop` before the contents are laid out).
pub struct PixelShapes(pub Vec<egui::Shape>);

impl PixelShapes {
    pub fn new() -> Self {
        Self(Vec::with_capacity(64))
    }

    #[inline]
    pub fn rect(&mut self, r: Rect, c: Color32) {
        if r.width() > 0.0 && r.height() > 0.0 && c.a() > 0 {
            self.0.push(egui::Shape::rect_filled(r, 0.0, c));
        }
    }

    #[inline]
    pub fn xywh(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color32) {
        self.rect(Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h)), c);
    }

    pub fn into_shape(self) -> egui::Shape {
        egui::Shape::Vec(self.0)
    }

    pub fn paint(self, p: &egui::Painter) {
        p.add(egui::Shape::Vec(self.0));
    }
}

impl Default for PixelShapes {
    fn default() -> Self {
        Self::new()
    }
}

/// Linear blend between two opaque colors.
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Tiny deterministic integer hash (stable decorative "randomness" without an RNG crate).
#[inline]
pub fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

/// Seed derived from a rect's *size* only, so decorations stay glued to a box while it scrolls.
#[inline]
fn size_seed(r: Rect) -> u32 {
    hash32((r.width().round() as u32).wrapping_mul(7919) ^ (r.height().round() as u32).wrapping_mul(104_729))
}

/// Fill with pixel-notched corners using non-overlapping strips (translucent colors stay even).
pub fn notched_fill(s: &mut PixelShapes, r: Rect, c: Color32, n: f32) {
    let n = n.min(r.width() * 0.5).min(r.height() * 0.5).max(0.0);
    if n <= 0.0 {
        s.rect(r, c);
        return;
    }
    s.rect(Rect::from_min_max(Pos2::new(r.left() + n, r.top()), Pos2::new(r.right() - n, r.bottom())), c);
    s.rect(Rect::from_min_max(Pos2::new(r.left(), r.top() + n), Pos2::new(r.left() + n, r.bottom() - n)), c);
    s.rect(Rect::from_min_max(Pos2::new(r.right() - n, r.top() + n), Pos2::new(r.right(), r.bottom() - n)), c);
}

/// Pixel box: interior fill + outline of thickness `t` with stair-stepped (notched) corners of size `n`.
pub fn pixel_box(s: &mut PixelShapes, r: Rect, fill: Color32, outline: Color32, t: f32, n: f32) {
    let n = n.min(r.width() * 0.5 - 1.0).min(r.height() * 0.5 - 1.0).max(0.0);
    s.rect(r.shrink(t), fill);
    let (l, tp, rt, b) = (r.left(), r.top(), r.right(), r.bottom());
    s.rect(Rect::from_min_max(Pos2::new(l + n, tp), Pos2::new(rt - n, tp + t)), outline);
    s.rect(Rect::from_min_max(Pos2::new(l + n, b - t), Pos2::new(rt - n, b)), outline);
    s.rect(Rect::from_min_max(Pos2::new(l, tp + n), Pos2::new(l + t, b - n)), outline);
    s.rect(Rect::from_min_max(Pos2::new(rt - t, tp + n), Pos2::new(rt, b - n)), outline);
    if n > t {
        let k = n - t;
        for (x, y) in [(l + t, tp + t), (rt - n, tp + t), (l + t, b - n), (rt - n, b - n)] {
            s.xywh(x, y, k, k, outline);
        }
    }
}

/// Soft paper/linen speckle texture inside a filled area (stable while scrolling).
fn paper_grain(s: &mut PixelShapes, area: Rect, fill: Color32) {
    if area.width() < 24.0 || area.height() < 16.0 {
        return;
    }
    let seed = size_seed(area);
    let count = ((area.width() * area.height()) / 2400.0).clamp(2.0, 26.0) as u32;
    let dark = mix(fill, WOOD_MID, 0.09);
    let light = mix(fill, Color32::WHITE, 0.32);
    for i in 0..count {
        let h = hash32(seed ^ i.wrapping_mul(0x9e37_79b9));
        let x = area.left() + (h % 1000) as f32 / 1000.0 * (area.width() - 3.0);
        let y = area.top() + ((h >> 10) % 1000) as f32 / 1000.0 * (area.height() - 2.0);
        let w = if h & 0x10_0000 != 0 { 3.0 } else { 2.0 };
        let c = if h & 0x20_0000 != 0 { dark } else { light };
        s.xywh(x.floor(), y.floor(), w, 1.0, c);
    }
}

/// Classic Stardew dialog frame: dark outline → bevelled warm-wood band with grain & brass nails
/// → inset outline → parchment with top sheen and bottom shade. Total border thickness: 7px.
pub fn wood_frame(s: &mut PixelShapes, r: Rect, fill: Color32) {
    pixel_box(s, r, WOOD_MID, WOOD_OUTLINE, 2.0, 4.0);
    let b = r.shrink(2.0);
    // Band bevel (light from top-left)
    s.rect(Rect::from_min_max(Pos2::new(b.left() + 2.0, b.top()), Pos2::new(b.right() - 2.0, b.top() + 1.0)), WOOD_LIGHT);
    s.rect(Rect::from_min_max(Pos2::new(b.left(), b.top() + 2.0), Pos2::new(b.left() + 1.0, b.bottom() - 2.0)), WOOD_LIGHT);
    s.rect(Rect::from_min_max(Pos2::new(b.left() + 2.0, b.bottom() - 1.0), Pos2::new(b.right() - 2.0, b.bottom())), WOOD_SHADOW);
    s.rect(Rect::from_min_max(Pos2::new(b.right() - 1.0, b.top() + 2.0), Pos2::new(b.right(), b.bottom() - 2.0)), WOOD_SHADOW);

    // Wood grain dashes along each band
    let seed = size_seed(r);
    let grain = mix(WOOD_MID, WOOD_SHADOW, 0.7);
    let mut x = b.left() + 8.0;
    let mut i = 0u32;
    while x < b.right() - 14.0 {
        let h = hash32(seed ^ i);
        let len = 3.0 + (h % 7) as f32;
        s.xywh(x, b.top() + 2.0, len, 1.0, grain);
        s.xywh(x + 5.0, b.bottom() - 3.0, len, 1.0, grain);
        x += 12.0 + ((h >> 8) % 14) as f32;
        i += 1;
    }
    let mut y = b.top() + 10.0;
    while y < b.bottom() - 14.0 {
        let h = hash32(seed ^ i);
        let len = 3.0 + (h % 6) as f32;
        s.xywh(b.left() + 2.0, y, 1.0, len, grain);
        s.xywh(b.right() - 3.0, y + 4.0, 1.0, len, grain);
        y += 13.0 + ((h >> 8) % 12) as f32;
        i += 1;
    }

    // Inset outline + parchment
    let inner = r.shrink(6.0);
    pixel_box(s, inner, fill, WOOD_OUTLINE, 1.0, 0.0);
    let pi = inner.shrink(1.0);
    s.rect(Rect::from_min_max(pi.min, Pos2::new(pi.right(), pi.top() + 2.0)), mix(fill, Color32::WHITE, 0.6));
    s.rect(Rect::from_min_max(Pos2::new(pi.left(), pi.bottom() - 2.0), pi.max), mix(fill, WOOD_MID, 0.22));
    paper_grain(s, pi.shrink(4.0), fill);

    // Brass corner nails
    for (nx, ny) in [
        (b.left() + 1.0, b.top() + 1.0),
        (b.right() - 3.0, b.top() + 1.0),
        (b.left() + 1.0, b.bottom() - 3.0),
        (b.right() - 3.0, b.bottom() - 3.0),
    ] {
        s.xywh(nx, ny, 2.0, 2.0, GOLD_HI);
        s.xywh(nx + 1.0, ny + 1.0, 1.0, 1.0, GOLD_LO);
    }
}

/// Inventory-slot style frame: notched outline + soft inner bevel + faint paper grain.
pub fn slot_frame(s: &mut PixelShapes, r: Rect, fill: Color32, outline: Color32, t: f32) {
    pixel_box(s, r, fill, outline, t, 2.0);
    let i = r.shrink(t);
    s.rect(
        Rect::from_min_max(Pos2::new(i.left() + 1.0, i.top() + 1.0), Pos2::new(i.right() - 1.0, i.top() + 2.5)),
        mix(fill, Color32::WHITE, 0.55),
    );
    s.rect(
        Rect::from_min_max(Pos2::new(i.left() + 1.0, i.bottom() - 2.5), Pos2::new(i.right() - 1.0, i.bottom() - 1.0)),
        mix(fill, WOOD_MID, 0.18),
    );
    paper_grain(s, i.shrink(4.0), fill);
}

/// Text with a hard 1px pixel drop shadow (Stardew-style legibility on colored fills).
pub fn shadow_text(p: &egui::Painter, pos: Pos2, align: Align2, text: &str, font: FontId, fg: Color32, shadow: Color32) {
    p.text(pos + Vec2::new(1.0, 1.0), align, text, font.clone(), shadow);
    p.text(pos, align, text, font, fg);
}

/// Seasonal garland on the top edge of a framed box: spring blossoms, summer sunflowers,
/// fall leaves, or winter snow drifts & icicles.
pub fn season_garland(s: &mut PixelShapes, r: Rect, season: crate::seasons::Season) {
    use crate::seasons::Season;
    let seed = size_seed(r);
    let top = r.top();
    let (x0, x1) = (r.left() + 6.0, r.right() - 6.0);
    if x1 - x0 < 40.0 {
        return;
    }
    match season {
        Season::Winter => {
            // Continuous snow cap resting on the frame (never a dashed line)
            let (l, rt) = (r.left() + 1.0, r.right() - 1.0);
            s.rect(Rect::from_min_max(Pos2::new(l, top - 1.0), Pos2::new(rt, top + 3.0)), SNOW_WHITE);
            s.rect(Rect::from_min_max(Pos2::new(l + 2.0, top + 3.0), Pos2::new(rt - 2.0, top + 4.0)), SNOW_SHADE);
            // Snow draping over both side edges
            s.xywh(r.left() - 1.0, top - 1.0, 3.0, 7.0, SNOW_WHITE);
            s.xywh(r.left() - 1.0, top + 6.0, 2.0, 2.0, SNOW_SHADE);
            s.xywh(r.right() - 2.0, top - 1.0, 3.0, 6.0, SNOW_WHITE);
            s.xywh(r.right() - 1.0, top + 5.0, 2.0, 2.0, SNOW_SHADE);
            // Stepped rounded drifts piled on top
            let mut x = l + 4.0;
            let mut i = 0u32;
            while x < rt - 12.0 {
                let h = hash32(seed ^ i.wrapping_mul(31));
                let w = (12.0 + (h % 18) as f32).min(rt - 4.0 - x);
                let layers = 1 + ((h >> 5) % 3) as i32;
                for k in 1..=layers {
                    let inset = k as f32 * 3.0;
                    let lw = w - inset * 2.0;
                    if lw < 3.0 {
                        break;
                    }
                    s.xywh(x + inset, top - 1.0 - k as f32 * 1.5, lw, 1.5, SNOW_WHITE);
                }
                // Glint on the drift
                s.xywh(x + w * 0.35, top - 1.0, 1.0, 1.0, ICE_BLUE);
                // Icicles hanging inside the frame
                if h.is_multiple_of(3) {
                    let ix = (x + w * 0.6).floor();
                    let il = 3.0 + ((h >> 9) % 4) as f32;
                    s.xywh(ix, top + 4.0, 2.0, il, ICE_BLUE);
                    s.xywh(ix, top + 4.0, 1.0, il - 1.0, SNOW_WHITE);
                }
                x += w + 2.0 + ((h >> 12) % 10) as f32;
                i += 1;
            }
        }
        Season::Spring | Season::Summer => {
            let vine_y = top + 3.0;
            s.rect(Rect::from_min_max(Pos2::new(x0, vine_y), Pos2::new(x1, vine_y + 1.0)), JUNIMO_LO);
            let mut x = x0 + 2.0;
            let mut up = true;
            while x < x1 - 2.0 {
                let ly = if up { top + 1.0 } else { top + 4.0 };
                s.xywh(x, ly, 2.0, 2.0, if up { JUNIMO_HI } else { JUNIMO_GREEN });
                up = !up;
                x += 7.0;
            }
            let mut x = x0 + 14.0 + (seed % 20) as f32;
            let mut i = 0u32;
            while x < x1 - 8.0 {
                let h = hash32(seed ^ (i + 101));
                let (petal, core) = if season == Season::Spring {
                    if h & 1 == 0 { (BLOSSOM_PINK, GOLD_HI) } else { (SNOW_WHITE, BLOSSOM_PINK) }
                } else if h & 1 == 0 {
                    (GOLD_HI, WOOD_SHADOW)
                } else {
                    (BERRY_HI, GOLD_HI)
                };
                let cy = top + 2.0;
                s.xywh(x - 2.0, cy, 2.0, 2.0, petal);
                s.xywh(x + 2.0, cy, 2.0, 2.0, petal);
                s.xywh(x, cy - 2.0, 2.0, 2.0, petal);
                s.xywh(x, cy + 2.0, 2.0, 2.0, petal);
                s.xywh(x, cy, 2.0, 2.0, core);
                x += 38.0 + (h % 30) as f32;
                i += 1;
            }
        }
        Season::Fall => {
            let cols = [AUTUMN_ORANGE, AUTUMN_RED, GOLD_COIN, WOOD_LIGHT];
            let mut x = x0;
            let mut i = 0u32;
            while x < x1 - 4.0 {
                let h = hash32(seed ^ (i + 7));
                let c = cols[(h % 4) as usize];
                let y = top - 1.0 + ((h >> 3) % 5) as f32;
                s.xywh(x + 1.0, y, 2.0, 1.0, c);
                s.xywh(x, y + 1.0, 4.0, 2.0, c);
                s.xywh(x + 1.0, y + 3.0, 1.0, 1.0, mix(c, WOOD_OUTLINE, 0.4));
                x += 9.0 + ((h >> 8) % 16) as f32;
                i += 1;
            }
        }
    }
}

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
    // Reveal a small drag affordance only at the scrollbar edge, not while
    // the user is reading or scrolling the page. Floating bars reserve no width.
    style.spacing.scroll = quiet_scroll_style();
    ctx.set_style(style);
}

fn quiet_scroll_style() -> egui::style::ScrollStyle {
    egui::style::ScrollStyle {
        bar_width: 7.0,
        active_background_opacity: 0.0,
        active_handle_opacity: 0.0,
        interact_background_opacity: 0.18,
        interact_handle_opacity: 0.75,
        ..egui::style::ScrollStyle::floating()
    }
}

#[cfg(test)]
mod quiet_scroll_tests {
    use super::*;

    #[test]
    fn overlay_stays_hidden_over_content_but_wheel_scrolling_works() {
        let ctx = egui::Context::default();
        apply_stardew_theme(&ctx);
        let style = ctx.style().spacing.scroll;
        assert!(style.floating);
        assert_eq!(style.floating_allocated_width, 0.0);
        assert_eq!((style.dormant_handle_opacity, style.active_handle_opacity), (0.0, 0.0));
        assert!(style.interact_handle_opacity > 0.0);

        let mut offset = 0.0;
        for frame in 0..5 {
            let mut input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(300.0, 220.0))),
                time: Some(frame as f64 / 60.0),
                ..Default::default()
            };
            input.events.push(egui::Event::PointerMoved(Pos2::new(120.0, 100.0)));
            if frame == 1 {
                input.events.push(egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: Vec2::new(0.0, -120.0),
                    modifiers: egui::Modifiers::NONE,
                });
            }
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    offset = egui::ScrollArea::vertical().show(ui, |ui| {
                        ui.allocate_space(Vec2::new(120.0, 1100.0));
                    }).state.offset.y;
                });
            });
        }
        assert!(offset > 0.0, "wheel did not move the content");
    }
}

/// Page header wooden ribbon with a pixel icon, title and optional actions.
pub fn page_header_banner(
    ui: &mut Ui,
    icon: PixelIcon,
    title: &str,
    right_slot: impl FnOnce(&mut Ui),
) {
    page_header_banner_impl(ui, icon, title, None::<(f32, fn(&mut Ui))>, right_slot);
}

/// Header with a primary action kept visible even when secondary actions move into the menu.
pub fn page_header_banner_with_primary(
    ui: &mut Ui,
    icon: PixelIcon,
    title: &str,
    primary: (f32, impl FnOnce(&mut Ui)),
    right_slot: impl FnOnce(&mut Ui),
) {
    page_header_banner_impl(ui, icon, title, Some(primary), right_slot);
}

fn page_header_banner_impl(
    ui: &mut Ui,
    icon: PixelIcon,
    title: &str,
    primary: Option<(f32, impl FnOnce(&mut Ui))>,
    right_slot: impl FnOnce(&mut Ui),
) {
    let bg_idx = ui.painter().add(egui::Shape::Noop);
    let resp = Frame::new()
        .inner_margin(Margin::symmetric(16, 12))
        .show(ui, |ui| {
            let avail_w = ui.available_width();
            let ultra_narrow = avail_w < 640.0;
            let has_primary = primary.is_some();
            let primary_width = primary.as_ref().map_or(0.0, |(width, _)| *width);
            ui.horizontal(|ui| {
                draw_pixel_icon(ui, icon, 2.8);
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    let max_title_w = if ultra_narrow {
                        (avail_w - 110.0).max(120.0)
                    } else {
                        (avail_w * 0.56).max(180.0)
                    };
                    let max_title_w = if has_primary {
                        // Leave room for the icon, the primary action and the overflow menu.
                        max_title_w.min((avail_w - primary_width - 96.0).max(0.0))
                    } else {
                        max_title_w
                    };
                    ui.set_max_width(max_title_w);
                    let loc_title = crate::i18n::localize_str(title);
                    ui.add(egui::Label::new(egui::RichText::new(loc_title.as_ref()).size(19.0).color(INK_PRIMARY)).truncate());
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some((_, primary)) = primary {
                        primary(ui);
                    }
                    if ultra_narrow || (has_primary && ui.available_width() < 330.0) {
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
    let mut sh = PixelShapes::new();
    notched_fill(&mut sh, r.translate(Vec2::new(4.0, 4.0)), DROP_SHADOW, 4.0);
    wood_frame(&mut sh, r, PARCHMENT_BG);
    // Golden ribbon under the frame's top band for a hanging-sign feel
    sh.rect(
        Rect::from_min_max(Pos2::new(r.left() + 7.0, r.top() + 9.0), Pos2::new(r.right() - 7.0, r.top() + 10.0)),
        mix(PARCHMENT_BG, GOLD_COIN, 0.45),
    );
    season_garland(&mut sh, r, crate::seasons::current_season());
    ui.painter().set(bg_idx, sh.into_shape());
    ui.add_space(6.0);
}

/// Authentic Stardew Valley elevated wooden-bevel dialog box with hard drop shadow & corner rivets.
pub fn stardew_panel(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    let bg_idx = ui.painter().add(egui::Shape::Noop);
    let resp = Frame::new()
        .inner_margin(Margin::symmetric(16, 13))
        .show(ui, add_contents);
    let r = resp.response.rect;
    let mut sh = PixelShapes::new();
    notched_fill(&mut sh, r.translate(Vec2::new(3.0, 3.0)), DROP_SHADOW, 4.0);
    wood_frame(&mut sh, r, PARCHMENT_BG);
    ui.painter().set(bg_idx, sh.into_shape());
}

/// Common shell for scrollable Classic-theme dialogs. The caller owns only
/// dialog content and state; the screen bounds, header and dismissal are shared.
pub struct ClassicModalSpec<'a> {
    /// Already localized, so dynamic user-provided text is not translated.
    pub title: &'a str,
    pub subtitle: Option<&'a str>,
    pub icon: PixelIcon,
    pub width: f32,
    pub body_height: f32,
}

/// Returns true on the close button, backdrop click, or unhandled Escape.
pub fn classic_modal(
    ctx: &egui::Context,
    id: egui::Id,
    spec: ClassicModalSpec<'_>,
    add_contents: impl FnOnce(&mut Ui),
) -> bool {
    classic_modal_with_action(ctx, id, spec, None, add_contents)
}

/// An explicit completion action replaces the close glyph for live editors.
pub fn classic_modal_with_action(
    ctx: &egui::Context,
    id: egui::Id,
    spec: ClassicModalSpec<'_>,
    action: Option<&str>,
    add_contents: impl FnOnce(&mut Ui),
) -> bool {
    classic_modal_with_footer(ctx, id, spec, action, None, add_contents, |_| {})
}

/// Reserve exactly one action row outside the body clip, if this editor needs one.
pub fn classic_modal_with_footer(
    ctx: &egui::Context,
    id: egui::Id,
    spec: ClassicModalSpec<'_>,
    action: Option<&str>,
    footer_height: Option<f32>,
    add_contents: impl FnOnce(&mut Ui),
    add_footer: impl FnOnce(&mut Ui),
) -> bool {
    const SCREEN_GUTTER: f32 = 12.0;
    // Matches stardew_panel's wood-frame padding. Reserve the gutter outside
    // the entire frame, not just outside its content.
    const WOOD_MARGIN: Vec2 = Vec2::new(32.0, 26.0);
    let screen = ctx.screen_rect();
    let frame_width = spec.width.min((screen.width() - SCREEN_GUTTER * 2.0).max(1.0));
    let content_width = (frame_width - WOOD_MARGIN.x).max(1.0);
    let area = egui::Modal::default_area(id).default_width(frame_width);
    // Reserve room for the fixed action row on the first sizing pass.
    let area = if footer_height.is_some() { area.default_height(screen.height()) } else { area };
    let first_frame = ctx.memory(|m| !m.areas().visible_last_frame(&area.layer()));
    let mut dismiss = false;
    let modal = egui::Modal::new(id)
        .area(area)
        .frame(Frame::new())
        .backdrop_color(Color32::from_rgba_unmultiplied(30, 12, 6, 182))
        .show(ctx, |ui| {
            stardew_panel(ui, |ui| {
                ui.set_width(content_width);
                let start_y = ui.cursor().top();
                let header_bg = ui.painter().add(egui::Shape::Noop);
                let header = Frame::new()
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let available = ui.available_width();
                            let action_width = action.map_or(32.0, |text| {
                                let label = crate::i18n::localize_str(text);
                                let size = ui.painter().layout_no_wrap(
                                    label.into_owned(), FontId::proportional(14.0), Color32::WHITE,
                                ).size();
                                (size.x + 22.0).clamp(64.0, 116.0)
                            });
                            let close_width = available.min(action_width).max(1.0);
                            let gap = if available >= 48.0 { 8.0 } else { 0.0 };
                            let icon_width = if available >= 140.0 { 24.0 + gap } else { 0.0 };
                            ui.spacing_mut().item_spacing.x = gap;
                            if icon_width > 0.0 {
                                draw_pixel_icon(ui, spec.icon, 2.4);
                            }
                            let text_width = (available - close_width - gap - icon_width).max(0.0);
                            if text_width >= 8.0 {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(text_width, 32.0),
                                    egui::Layout::top_down(egui::Align::LEFT),
                                    |ui| {
                                        // Short titles must reserve the same space as truncated titles.
                                        ui.set_min_width(text_width);
                                        ui.spacing_mut().item_spacing.y = 1.0;
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(spec.title)
                                                    .size(17.0)
                                                    .strong()
                                                    .color(INK_PRIMARY),
                                            )
                                            .truncate(),
                                        );
                                        if let Some(subtitle) = spec.subtitle {
                                            ui.add(
                                                egui::Label::new(
                                                    egui::RichText::new(subtitle)
                                                        .size(11.5)
                                                        .color(INK_MUTED),
                                                )
                                                .truncate(),
                                            );
                                        }
                                    },
                                );
                            }
                            let close = pixel_button_sized(
                                ui, action.unwrap_or("×"),
                                if action.is_some() { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                Vec2::new(close_width, 28.0),
                            );
                            let label = crate::i18n::localize_str(action.unwrap_or("关闭窗口"));
                            close.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label.as_ref())
                            });
                            if first_frame {
                                close.request_focus();
                            }
                            if close.has_focus() {
                                ui.painter().rect_stroke(
                                    close.rect.expand(1.0),
                                    0.0,
                                    Stroke::new(1.5_f32, WOOD_OUTLINE),
                                    StrokeKind::Outside,
                                );
                            }
                            dismiss = close.on_hover_text(label).clicked();
                        });
                    });
                let mut header_shapes = PixelShapes::new();
                pixel_box(
                    &mut header_shapes,
                    header.response.rect,
                    PARCHMENT_CARD,
                    WOOD_OUTLINE,
                    2.0,
                    2.0,
                );
                let r = header.response.rect;
                header_shapes.xywh(r.left() + 4.0, r.top() + 3.0, r.width() - 8.0, 2.0, GOLD_COIN);
                ui.painter().set(header_bg, header_shapes.into_shape());

                ui.add_space(8.0);
                let reserved = footer_height.map_or(0.0, |h| h + ui.spacing().item_spacing.y);
                let body_height = (screen.height() - reserved - SCREEN_GUTTER * 2.0 - WOOD_MARGIN.y
                    - (ui.cursor().top() - start_y))
                    .min(spec.body_height)
                    .max(1.0);
                let body_clip = Rect::from_min_size(
                    ui.cursor().min,
                    Vec2::new(content_width, body_height),
                );
                ui.scope(|ui| {
                    // Egui's vertical ScrollArea inherits its parent's horizontal
                    // clip; restrict it here so overflowing children cannot draw
                    // past the wooden frame or over the fixed header.
                    // A previous loading/empty state may have shrunk the egui
                    // Area. Let the scroll viewport grow when results arrive.
                    ui.set_max_height(body_height);
                    ui.set_clip_rect(ui.clip_rect().intersect(body_clip));
                    let scroll = egui::ScrollArea::vertical()
                        .id_salt("classic_modal_body")
                        .auto_shrink([false, true])
                        .max_height(body_height);
                    let scroll = if first_frame {
                        scroll.vertical_scroll_offset(0.0)
                    } else {
                        scroll
                    };
                    scroll.show(ui, add_contents);
                });
                if let Some(height) = footer_height {
                    ui.allocate_ui(Vec2::new(content_width, height), add_footer);
                }
            });
        });
    dismiss || modal.should_close()
}

#[cfg(test)]
mod classic_modal_tests {
    use super::*;

    const MODAL_ID: &str = "classic_shell_test";
    const WIDTH: f32 = 252.0;
    const HEIGHT: f32 = 208.0;

    fn event_key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn click(pos: Pos2) -> Vec<egui::Event> {
        let press = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        vec![egui::Event::PointerMoved(pos), press(true), press(false)]
    }

    fn frame(ctx: &egui::Context, events: Vec<egui::Event>) -> (bool, Rect, usize) {
        let mut dismiss = false;
        let mut body_clip = Rect::NOTHING;
        let mut desk_clicks = 0;
        let _ = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(WIDTH, HEIGHT))),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    desk_clicks += usize::from(ui.button("Underlying desk action").clicked());
                });
                dismiss = classic_modal(
                    ctx,
                    egui::Id::new(MODAL_ID),
                    ClassicModalSpec {
                        title: &"Long modal title ".repeat(8),
                        subtitle: Some(&"UnbrokenFileName".repeat(15)),
                        icon: PixelIcon::Palette,
                        width: 600.0,
                        body_height: 420.0,
                    },
                    |ui| {
                        body_clip = ui.clip_rect();
                        for _ in 0..24 {
                            ui.label("Texture preview");
                        }
                    },
                );
            },
        );
        (dismiss, body_clip, desk_clicks)
    }

    #[test]
    fn mod_detail_actions_stay_clickable_while_body_scrolls() {
        use crate::i18n::{self, AppLang};
        for lang in [AppLang::ZhHans, AppLang::En] {
            i18n::set_active_lang(lang);
            for size in [Vec2::new(320.0, 218.0), Vec2::new(1152.0, 700.0)] {
                let ctx = egui::Context::default();
                let frame = |events, scroll: bool, editable: bool| {
                    let mut closed = false;
                    let mut saved = false;
                    let mut footer = Rect::NOTHING;
                    let mut clip = Rect::NOTHING;
                    let mut first_y = 0.0;
                    let _ = ctx.run(egui::RawInput {
                        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size)),
                        events,
                        ..Default::default()
                    }, |ctx| {
                        closed = classic_modal_with_footer(
                            ctx, egui::Id::new("detail_fixture"),
                            ClassicModalSpec {
                                title: &"超长名称LongUnbrokenName".repeat(50),
                                subtitle: None, icon: PixelIcon::Gear,
                                width: 672.0, body_height: size.y,
                            },
                            None, editable.then_some(32.0),
                            |ui| {
                                clip = ui.clip_rect();
                                first_y = ui.cursor().top();
                                ui.add_space(2000.0);
                                if scroll {
                                    ui.scroll_to_cursor(Some(egui::Align::BOTTOM));
                                }
                            },
                            |ui| {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    let button = pixel_button(ui, "保存设置", PixelBtnStyle::Green);
                                    footer = button.rect;
                                    saved = button.clicked();
                                });
                            },
                        );
                    });
                    (closed, saved, footer, clip, first_y)
                };
                // Let the anchored area settle; read_response uses the previous frame.
                for _ in 0..4 { frame(vec![], false, true); }
                let (_, _, footer, clip, start) = frame(vec![], true, true);
                let close = ctx.memory(|m| m.focused()).unwrap();
                let close_rect = ctx.read_response(close).unwrap().rect;
                assert!(close_rect.bottom() < clip.top() && close_rect.left() > size.x / 2.0);
                assert!(footer.top() >= clip.bottom() && footer.bottom() < size.y - 12.0);
                for _ in 0..24 {
                    frame(vec![], false, true);
                }
                let (closed, saved, after, _, end) = frame(click(footer.center()), false, true);
                assert!(end < start && saved && !closed);
                assert_eq!(after, footer);
                assert_eq!(ctx.read_response(close).unwrap().rect, close_rect);
                assert!(frame(click(close_rect.center()), false, true).0);
                assert_eq!(frame(vec![], false, false).2, Rect::NOTHING);
            }
        }
    }

    #[test]
    fn classic_modal_stays_bounded_and_dismisses_on_keyboard_or_backdrop() {
        let ctx = egui::Context::default();
        frame(&ctx, vec![]);
        let (_, body, _) = frame(&ctx, vec![]);
        let focused = ctx.memory(|m| m.focused()).expect("close button receives focus");
        let close = ctx.read_response(focused).expect("visible close button");
        assert!(close.rect.left() >= 12.0 && close.rect.right() <= WIDTH - 12.0);
        assert!(close.rect.bottom() < body.top(), "header overlaps body: {:?}", close.rect);
        assert!(body.left() >= 12.0 && body.right() <= WIDTH - 12.0, "body {body:?}, close {:?}", close.rect);
        assert!(body.height() > 30.0 && body.bottom() <= HEIGHT - 12.0, "{body:?}");
        assert!(!frame(&ctx, click(body.center())).0, "inside click dismisses the dialog");
        assert!(frame(&ctx, vec![event_key(egui::Key::Escape)]).0);

        let ctx = egui::Context::default();
        frame(&ctx, vec![]);
        frame(&ctx, vec![]);
        assert!(frame(&ctx, vec![event_key(egui::Key::Enter)]).0);
        let (_, _, background_clicks) = frame(&ctx, click(Pos2::new(9.0, 12.0)));
        assert_eq!(background_clicks, 0, "click leaked through modal backdrop");
        assert!(frame(&ctx, click(Pos2::new(3.0, 3.0))).0);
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
    let bg_idx = ui.painter().add(egui::Shape::Noop);
    let resp = Frame::new()
        .inner_margin(Margin::symmetric(13, 10))
        .show(ui, |ui| {
            ui.set_min_width(inner_min_w);
            add_contents(ui);
        });
    let r = resp.response.rect;
    let mut sh = PixelShapes::new();
    notched_fill(&mut sh, r.translate(Vec2::new(2.0, 2.0)), DROP_SHADOW, 2.0);
    slot_frame(&mut sh, r, fill, border, 2.0);
    ui.painter().set(bg_idx, sh.into_shape());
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

/// Compact pixel-art icon-only button for clean card toolbars (26x24px).
pub fn pixel_icon_chip_button(
    ui: &mut Ui,
    icon: crate::pixel_icons::PixelIcon,
    style: PixelBtnStyle,
) -> Response {
    let size = Vec2::new(26.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let pressed = resp.is_pointer_button_down_on();
        let (fill, hi, border) = match style {
            PixelBtnStyle::Green => (
                if hovered { JUNIMO_BTN_HI } else { JUNIMO_BTN_GREEN },
                Color32::from_rgb(112, 188, 84),
                WOOD_OUTLINE,
            ),
            PixelBtnStyle::Gold => (
                if hovered { GOLD_HI } else { GOLD_COIN },
                Color32::from_rgb(255, 224, 130),
                WOOD_OUTLINE,
            ),
            PixelBtnStyle::Red => (
                if hovered { Color32::from_rgb(220, 86, 86) } else { BERRY_WARN },
                Color32::from_rgb(245, 132, 132),
                WOOD_OUTLINE,
            ),
            PixelBtnStyle::Wood => (
                if hovered { WOOD_MID } else { WOOD_OUTLINE },
                WOOD_LIGHT,
                WOOD_OUTLINE,
            ),
            PixelBtnStyle::Parchment => (
                if hovered { PARCHMENT_BG } else { PARCHMENT_CARD },
                Color32::WHITE,
                WOOD_MID,
            ),
        };
        let draw_r = if pressed { rect.translate(Vec2::new(0.0, 1.0)) } else { rect };
        let mut sh = PixelShapes::new();
        pixel_box(&mut sh, draw_r, fill, border, 1.5, 2.0);
        sh.xywh(draw_r.left() + 2.0, draw_r.top() + 2.0, draw_r.width() - 4.0, 1.5, hi);
        sh.paint(ui.painter());
        let px = 1.5;
        let side = px * 10.0;
        let origin = Pos2::new(
            (draw_r.center().x - side * 0.5).round(),
            (draw_r.center().y - side * 0.5).round(),
        );
        crate::pixel_icons::paint_pixel_icon_at(ui.painter(), icon, origin, px);
    }
    resp
}

pub fn pixel_button_sized(
    ui: &mut Ui,
    text: &str,
    style: PixelBtnStyle,
    desired: Vec2,
) -> Response {
    pixel_button_with_optional_icon(ui, text, style, desired, None)
}

/// Compact Classic action with a real pixel sprite and an independent text label.
pub fn pixel_icon_text_chip_button(
    ui: &mut Ui,
    icon: PixelIcon,
    text: &str,
    style: PixelBtnStyle,
    width: f32,
) -> Response {
    pixel_button_with_optional_icon(ui, text, style, Vec2::new(width, 28.0), Some(icon))
}

fn pixel_button_with_optional_icon(
    ui: &mut Ui,
    text: &str,
    style: PixelBtnStyle,
    desired: Vec2,
    icon: Option<PixelIcon>,
) -> Response {
    let loc = crate::i18n::localize_str(text);
    let text = loc.as_ref();
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let (base, hi, lo, fg) = match style {
            PixelBtnStyle::Green => (JUNIMO_BTN_GREEN, JUNIMO_BTN_HI, JUNIMO_LO, Color32::WHITE),
            PixelBtnStyle::Gold => (GOLD_COIN, GOLD_HI, GOLD_LO, INK_PRIMARY),
            PixelBtnStyle::Wood => (WOOD_MID, WOOD_LIGHT, WOOD_SHADOW, PARCHMENT_HI),
            PixelBtnStyle::Red => (BERRY_WARN, BERRY_HI, BERRY_LO, Color32::WHITE),
            PixelBtnStyle::Parchment => (PARCHMENT_INPUT, PARCHMENT_HI, PARCHMENT_SHADOW, INK_PRIMARY),
        };
        let pressed = response.is_pointer_button_down_on();
        let hovered = response.hovered();
        let fill = if pressed {
            lo
        } else if hovered {
            hi
        } else {
            base
        };
        let body = if pressed { rect.translate(Vec2::new(0.0, 1.0)) } else { rect };
        let mut sh = PixelShapes::new();
        if !pressed {
            notched_fill(&mut sh, rect.translate(Vec2::new(0.0, 2.0)), DROP_SHADOW, 2.0);
        }
        pixel_box(&mut sh, body, fill, WOOD_OUTLINE, 2.0, 2.0);
        let inner = body.shrink(2.0);
        if pressed {
            sh.rect(
                Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.top() + 2.0)),
                mix(lo, WOOD_OUTLINE, 0.35),
            );
        } else {
            let top_hi = if hovered { mix(hi, Color32::WHITE, 0.4) } else { hi };
            sh.rect(Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.top() + 2.0)), top_hi);
            sh.rect(Rect::from_min_max(Pos2::new(inner.left(), inner.bottom() - 2.0), inner.max), lo);
            if inner.width() > 14.0 && inner.height() > 10.0 {
                sh.xywh(inner.left() + 2.0, inner.top() + 3.0, 2.0, 2.0, mix(hi, Color32::WHITE, 0.55));
            }
        }
        let p = ui.painter();
        sh.paint(p);

        let icon_reserve = if let Some(icon) = icon {
            crate::pixel_icons::paint_pixel_icon_at(
                p, icon, Pos2::new(body.left() + 6.0, (body.center().y - 7.5).round()), 1.5,
            );
            21.0
        } else {
            0.0
        };
        let max_text_w = (body.width() - 8.0 - icon_reserve).max(12.0);
        let mut font_size = 14.0_f32;
        let mut display_text = text.to_string();
        let measured = p.layout_no_wrap(display_text.clone(), FontId::new(font_size, FontFamily::Proportional), fg);
        if measured.size().x > max_text_w {
            font_size = (font_size * (max_text_w / measured.size().x)).clamp(10.5, 14.0);
            let measured2 = p.layout_no_wrap(display_text.clone(), FontId::new(font_size, FontFamily::Proportional), fg);
            if measured2.size().x > max_text_w {
                let ratio = max_text_w / measured2.size().x;
                let keep = ((display_text.chars().count() as f32 * ratio).floor() as usize).saturating_sub(1).max(2);
                display_text = truncate_ellipsis(&display_text, keep);
            }
        }
        let font = FontId::new(font_size, FontFamily::Proportional);
        let pos = Pos2::new(body.center().x + icon_reserve / 2.0, body.center().y);
        if fg == Color32::WHITE || fg == PARCHMENT_HI {
            shadow_text(p, pos, Align2::CENTER_CENTER, &display_text, font, fg, mix(lo, WOOD_OUTLINE, 0.5));
        } else {
            p.text(pos, Align2::CENTER_CENTER, &display_text, font, fg);
        }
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
    let desired = Vec2::new(ui.available_width(), 35.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let (fill, hi, lo, fg) = if active {
            (PARCHMENT_BG, PARCHMENT_HI, PARCHMENT_SHADOW, INK_PRIMARY)
        } else if hovered {
            (WOOD_LIGHT, GOLD_HI, WOOD_MID, INK_PRIMARY)
        } else {
            (WOOD_MID, WOOD_LIGHT, WOOD_SHADOW, PARCHMENT_HI)
        };
        let mut sh = PixelShapes::new();
        notched_fill(&mut sh, rect.translate(Vec2::new(0.0, 2.0)), Color32::from_rgba_unmultiplied(20, 8, 2, 90), 2.0);
        pixel_box(&mut sh, rect, fill, WOOD_OUTLINE, 2.0, 2.0);
        let inner = rect.shrink(2.0);
        sh.rect(Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.top() + 2.0)), hi);
        sh.rect(Rect::from_min_max(Pos2::new(inner.left(), inner.bottom() - 2.0), inner.max), lo);
        let cy = rect.center().y;
        if active {
            // Junimo-green bookmark ribbon
            sh.xywh(rect.left() + 4.0, rect.top() + 6.0, 4.0, rect.height() - 12.0, JUNIMO_GREEN);
            sh.xywh(rect.left() + 4.0, rect.top() + 6.0, 4.0, 2.0, JUNIMO_HI);
            sh.xywh(rect.left() + 4.0, rect.bottom() - 8.0, 4.0, 2.0, JUNIMO_LO);
            // Stair-stepped pixel pointer arrow on the right
            let ax = rect.right() - 13.0;
            for (k, hgt) in [(0.0, 8.0), (2.0, 6.0), (4.0, 4.0), (6.0, 2.0)] {
                sh.xywh(ax + k, cy - hgt * 0.5, 2.0, hgt, WOOD_MID);
            }
        } else if hovered {
            // Little gold twinkle
            let sx = rect.right() - 12.0;
            sh.xywh(sx - 1.0, cy - 4.0, 2.0, 8.0, PARCHMENT_HI);
            sh.xywh(sx - 4.0, cy - 1.0, 8.0, 2.0, PARCHMENT_HI);
        }
        let p = ui.painter();
        sh.paint(p);

        let font = FontId::new(14.5, FontFamily::Proportional);
        let pos = Pos2::new(rect.left() + 38.0, cy);
        if active || hovered {
            p.text(pos, Align2::LEFT_CENTER, label, font, fg);
        } else {
            shadow_text(p, pos, Align2::LEFT_CENTER, label, font, fg, WOOD_OUTLINE);
        }

        let icon_rect = Rect::from_min_size(
            Pos2::new(rect.left() + 12.0, cy - 10.0),
            Vec2::splat(20.0),
        );
        let mut child_ui = ui.new_child(egui::UiBuilder::new().max_rect(icon_rect));
        draw_pixel_icon(&mut child_ui, icon, 2.0);
    }
    response
}

/// Decorative barn-wood plank horizontal lines on sidebar background.
pub fn paint_sidebar_wood_grain(ui: &Ui) {
    // Sidebar frame margins are (10, 12); paint the full plank wall inside the 3px border.
    let r = ui.max_rect().expand2(Vec2::new(10.0, 12.0)).shrink(3.0);
    let mut sh = PixelShapes::new();
    let plank_h: f32 = 26.0;
    let light_plank = Color32::from_rgb(86, 41, 23);
    let seam_hi = Color32::from_rgb(98, 50, 27);
    let grain = Color32::from_rgb(70, 31, 16);
    let nail = Color32::from_rgb(132, 84, 50);
    let mut y = r.top();
    let mut row = 0u32;
    while y < r.bottom() {
        let h = hash32(row.wrapping_mul(2654) ^ 0xa11ce);
        let ph = plank_h.min(r.bottom() - y);
        sh.rect(
            Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width(), ph)),
            if row.is_multiple_of(2) { WOOD_BAR_BG } else { light_plank },
        );
        sh.xywh(r.left(), y, r.width(), 2.0, WOOD_PLANK_LINE);
        sh.xywh(r.left(), y + 2.0, r.width(), 1.0, seam_hi);
        // Grain streaks
        for k in 0..3u32 {
            let g = hash32(h ^ k);
            let gx = r.left() + (g % 1000) as f32 / 1000.0 * (r.width() - 30.0);
            let gy = y + 7.0 + ((g >> 10) % 14) as f32;
            sh.xywh(gx.floor(), gy, 12.0 + ((g >> 4) % 22) as f32, 1.0, grain);
        }
        // Butt joint with nails
        let jx = (r.left() + 24.0 + (h % 1000) as f32 / 1000.0 * (r.width() - 48.0)).floor();
        sh.xywh(jx, y + 3.0, 2.0, ph - 3.0, WOOD_PLANK_LINE);
        sh.xywh(jx - 5.0, y + 8.0, 2.0, 2.0, nail);
        sh.xywh(jx + 5.0, y + ph - 8.0, 2.0, 2.0, nail);
        y += plank_h;
        row += 1;
    }
    ui.painter().add(sh.into_shape());
}

/// Crisp Stardew pixel toggle switch.
pub fn toggle_switch(ui: &mut Ui, on: bool) -> Response {
    let desired = Vec2::new(44.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let t = ui.ctx().animate_bool_with_time(response.id, on, 0.12);
        let bg = mix(PARCHMENT_DIM, JUNIMO_GREEN, t);
        let mut sh = PixelShapes::new();
        pixel_box(&mut sh, rect, bg, WOOD_OUTLINE, 2.0, 2.0);
        let inner = rect.shrink(2.0);
        // Recessed track shading
        sh.rect(Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.top() + 2.0)), mix(bg, WOOD_OUTLINE, 0.28));
        if t > 0.5 {
            sh.xywh(inner.left() + 5.0, inner.center().y - 1.0, 2.0, 2.0, JUNIMO_HI);
            sh.xywh(inner.left() + 9.0, inner.center().y - 3.0, 2.0, 2.0, JUNIMO_HI);
        } else {
            sh.xywh(inner.right() - 9.0, inner.center().y - 1.0, 4.0, 2.0, PARCHMENT_SHADOW);
        }
        let x_off = rect.left() + 4.0 + (rect.width() - 24.0) * t;
        let thumb = Rect::from_min_size(Pos2::new(x_off.round(), rect.top() + 4.0), Vec2::new(16.0, 16.0));
        pixel_box(&mut sh, thumb, PARCHMENT_HI, WOOD_OUTLINE, 1.5, 2.0);
        let ti = thumb.shrink(1.5);
        sh.rect(Rect::from_min_max(Pos2::new(ti.left(), ti.bottom() - 2.0), ti.max), PARCHMENT_SHADOW);
        sh.xywh(thumb.center().x - 3.0, thumb.center().y - 2.0, 1.0, 4.0, PARCHMENT_SHADOW);
        sh.xywh(thumb.center().x + 2.0, thumb.center().y - 2.0, 1.0, 4.0, PARCHMENT_SHADOW);
        ui.painter().add(sh.into_shape());
    }
    response
}

/// Sharp pixel badge tag with crisp dark outline.
/// Upgrades known low-contrast light-background badge/button pairs to WCAG AA (>= 4.5:1).
#[inline]
pub fn accessible_fg_for_bg(fill: Color32, fg: Color32) -> Color32 {
    if fill == JUNIMO_SOFT && fg == JUNIMO_GREEN {
        JUNIMO_LO
    } else if fill == BERRY_SOFT && fg == BERRY_WARN {
        BERRY_LO
    } else if (fill == GOLD_COIN || fill == GOLD_HI || fill == HONEY_SOFT) && fg == Color32::WHITE {
        INK_PRIMARY
    } else {
        fg
    }
}

/// One bounded line for a wrapped row. Reserve a point for font rounding
/// (particularly at fractional column widths and non-integral display scales).
fn wrapped_line(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    job.wrap.max_width = (width - 1.0).max(0.0);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.painter().layout_job(job)
}

pub fn pixel_badge(ui: &mut Ui, text: &str, fill: Color32, fg: Color32) -> Response {
    let fill = if fill == JUNIMO_GREEN && fg == Color32::WHITE {
        JUNIMO_BTN_GREEN
    } else {
        fill
    };
    let fg = accessible_fg_for_bg(fill, fg);
    let loc = crate::i18n::localize_str(text);
    let raw = loc.as_ref();
    let has_check = raw.starts_with("✓ ") || raw.ends_with(" ✓") || raw == "✓";
    let clean = raw.trim_start_matches("✓ ").trim_end_matches(" ✓");
    let clean = if raw == "✓" { "" } else { clean };
    // Frame::begin sizes itself from the *remainder* of this row. Move the
    // whole badge first, or a trailing sliver can turn a label into a tower
    // of individual glyphs and expand every subsequent dashboard column.
    let label = if ui.layout().is_horizontal() && ui.layout().main_wrap() {
        let check = if !has_check { 0.0 } else if clean.is_empty() { 10.0 } else { 14.0 };
        let extras = 14.0 + check; // 7pt padding on each side, plus the check icon.
        // Only a label wider than the entire row should elide. egui shows
        // its full text on hover; other layouts retain their wrap behavior.
        let galley = wrapped_line(ui, clean, FontId::proportional(12.5), fg, ui.available_width() - extras);
        if ui.available_size_before_wrap().x < (galley.size().x + extras).min(ui.available_width()) {
            ui.end_row();
        }
        egui::Label::new(galley)
    } else {
        egui::Label::new(egui::RichText::new(clean).size(12.5).color(fg))
    };
    let bg_idx = ui.painter().add(egui::Shape::Noop);
    let resp = Frame::new()
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            if has_check {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let (cr, _) = ui.allocate_exact_size(Vec2::new(10.0, 12.0), Sense::hover());
                    paint_pixel_check(ui.painter(), cr.center(), 9.0, fg);
                    if !clean.is_empty() {
                        ui.add(label);
                    }
                });
            } else {
                ui.add(label);
            }
        })
        .response;
    let r = resp.rect;
    let mut sh = PixelShapes::new();
    pixel_box(&mut sh, r, fill, WOOD_OUTLINE, 1.5, 2.0);
    sh.rect(
        Rect::from_min_max(Pos2::new(r.left() + 2.0, r.top() + 1.5), Pos2::new(r.right() - 2.0, r.top() + 2.5)),
        mix(fill, Color32::WHITE, 0.45),
    );
    ui.painter().set(bg_idx, sh.into_shape());
    resp
}

pub fn draw_pixel_junimo(ui: &mut Ui, pixel_size: f32) {
    draw_pixel_icon(ui, PixelIcon::Junimo, pixel_size);
}

/// Subtle Stardew warm wood/linen pixel texture on the Layer-1 desk background.
pub fn paint_desk_pattern(ui: &Ui) {
    // Central panel margin is 16px: cover the whole floor, not just the content rect.
    let r = ui.max_rect().expand(16.0);
    let mut sh = PixelShapes::new();
    let plank_h: f32 = 32.0;
    let shades = [
        DESK_BG,
        Color32::from_rgb(226, 179, 113),
        Color32::from_rgb(218, 169, 103),
        Color32::from_rgb(224, 177, 110),
    ];
    let seam = mix(DESK_BG, WOOD_MID, 0.30);
    let seam_hi = mix(DESK_BG, Color32::WHITE, 0.20);
    let nail = mix(DESK_BG, WOOD_OUTLINE, 0.38);
    let mut y = r.top();
    let mut row = 0u32;
    while y < r.bottom() {
        let h = hash32(row.wrapping_mul(0x51ed) ^ 0xdec0);
        let base = shades[(h % 4) as usize];
        let ph = plank_h.min(r.bottom() - y);
        sh.rect(Rect::from_min_size(Pos2::new(r.left(), y), Vec2::new(r.width(), ph)), base);
        sh.xywh(r.left(), y, r.width(), 2.0, seam);
        sh.xywh(r.left(), y + 2.0, r.width(), 1.0, seam_hi);

        // Long grain streaks
        let grain = mix(base, WOOD_MID, 0.13);
        let n_grain = (r.width() / 90.0) as u32 + 2;
        for k in 0..n_grain {
            let g = hash32(h ^ k.wrapping_mul(0x27d4_eb2d));
            let gx = r.left() + (g % 10_000) as f32 / 10_000.0 * r.width();
            let gy = y + 7.0 + ((g >> 14) % 20) as f32;
            sh.xywh(gx.floor(), gy, 14.0 + ((g >> 4) % 46) as f32, 1.0, grain);
        }
        // Occasional wood knot
        if h.is_multiple_of(3) {
            let kx = (r.left() + ((h >> 6) % 10_000) as f32 / 10_000.0 * (r.width() - 20.0)).floor();
            let ky = y + 12.0 + ((h >> 3) % 8) as f32;
            sh.xywh(kx, ky, 6.0, 2.0, mix(base, WOOD_MID, 0.30));
            sh.xywh(kx + 1.0, ky + 2.0, 4.0, 1.0, mix(base, WOOD_MID, 0.22));
        }
        // Staggered butt joints with nail pairs
        let span = 300.0;
        let mut jx = r.left() - ((h >> 8) % 300) as f32;
        let mut j = 0u32;
        while jx < r.right() {
            if jx > r.left() + 4.0 {
                let x = jx.floor();
                sh.xywh(x, y + 3.0, 2.0, ph - 3.0, seam);
                sh.xywh(x + 2.0, y + 3.0, 1.0, ph - 3.0, seam_hi);
                sh.xywh(x - 6.0, y + 8.0, 2.0, 2.0, nail);
                sh.xywh(x - 6.0, y + ph - 9.0, 2.0, 2.0, nail);
                sh.xywh(x + 6.0, y + 8.0, 2.0, 2.0, nail);
                sh.xywh(x + 6.0, y + ph - 9.0, 2.0, 2.0, nail);
            }
            jx += span + (hash32(h ^ (j + 99)) % 120) as f32;
            j += 1;
        }
        y += plank_h;
        row += 1;
    }
    ui.painter().add(sh.into_shape());
}

/// Draw a Classic-theme timing ruler: a dark recessed track, measured gold
/// progress, a high-contrast notched thumb, and a separate current value plaque.
pub fn pixel_timing_slider(
    ui: &mut Ui,
    label: &str,
    accessible_label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    suffix: &str,
    enabled: bool,
) -> Response {
    let (lo, hi) = (*range.start(), *range.end());
    debug_assert!(lo.is_finite() && hi.is_finite() && lo < hi && step.is_finite() && step > 0.0);
    let snap = |v: f32| (lo + ((v.clamp(lo, hi) - lo) / step).round() * step).clamp(lo, hi);
    let mut shown = if value.is_finite() { snap(*value) } else { lo };
    let formatted = |v: f32| {
        if step.fract() == 0.0 { format!("{v:.0}{suffix}") } else { format!("{v:.1}{suffix}") }
    };
    let width = ui.available_width().max(1.0);
    let number_font = FontId::new(13.0, FontFamily::Proportional);
    let number_color = PARCHMENT_HI;
    let badge_w = [lo, hi, shown].into_iter()
        .map(|v| ui.painter().layout_no_wrap(formatted(v), number_font.clone(), number_color).size().x)
        .fold(0.0, f32::max);
    let badge_w = (badge_w + 18.0).max(55.0).min(width);
    let stacked = width - badge_w < 92.0;
    let label_width = if stacked { width } else { (width - badge_w - 8.0).max(1.0) };
    let label_galley = ui.painter().layout(label.to_owned(), FontId::proportional(12.5), INK_PRIMARY, label_width);
    let label_h = label_galley.size().y;
    let header_h = if stacked { label_h + 27.0 } else { label_h.max(24.0) };
    let (header, _) = ui.allocate_exact_size(Vec2::new(width, header_h), Sense::hover());

    // Keep the 30-point hit target independent of the drawn track. No
    // keyboard Tab stop or press reaction is registered while recording.
    let (hit, mut response) = ui.allocate_exact_size(
        Vec2::new(width, 30.0),
        if enabled { Sense::click_and_drag() } else { Sense::hover() },
    );
    let enabled = enabled && ui.is_enabled();
    let pad = (hit.width() / 2.0).min(13.0);
    let left = hit.left() + pad;
    let right = hit.right() - pad;
    let active_primary = response.dragged_by(egui::PointerButton::Primary)
        || response.drag_stopped_by(egui::PointerButton::Primary)
        || response.clicked_by(egui::PointerButton::Primary);

    let mut interacted = false;
    if enabled && active_primary {
        if let Some(pos) = response.interact_pointer_pos() {
            let fraction = ((pos.x - left) / (right - left).max(1.0)).clamp(0.0, 1.0);
            shown = snap(lo + (hi - lo) * fraction);
            interacted = true;
            if !response.has_focus() {
                response.request_focus();
            }
        }
    }
    if enabled && response.has_focus() {
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, egui::EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..Default::default()
        }));
        let (motion, home, end) = ui.input_mut(|i| {
            let none = egui::Modifiers::NONE;
            let plus = i.count_and_consume_key(none, egui::Key::ArrowRight) + i.count_and_consume_key(none, egui::Key::ArrowUp);
            let minus = i.count_and_consume_key(none, egui::Key::ArrowLeft) + i.count_and_consume_key(none, egui::Key::ArrowDown);
            (plus as f32 - minus as f32, i.consume_key(none, egui::Key::Home), i.consume_key(none, egui::Key::End))
        });
        if home || end || motion != 0.0 {
            shown = if home { lo } else if end { hi } else { snap(shown + step * motion) };
            interacted = true;
        }
    }
    if enabled {
        if response.dragged_by(egui::PointerButton::Primary) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else {
            response = response.on_hover_cursor(egui::CursorIcon::Grab);
        }
        if interacted && *value != shown {
            *value = shown;
            response.mark_changed();
        }
    }
    response.widget_info(|| egui::WidgetInfo::slider(enabled, f64::from(shown), accessible_label));

    let p = &ui.painter().with_clip_rect(header.union(hit));
    let label_top = if stacked { header.top() } else { header.center().y - label_h / 2.0 };
    p.galley(Pos2::new(header.left(), label_top), label_galley, INK_PRIMARY);
    let plaque_top = if stacked { header.bottom() - 24.0 } else { header.center().y - 12.0 };
    let plaque = Rect::from_min_size(Pos2::new(header.right() - badge_w, plaque_top), Vec2::new(badge_w, 24.0));
    let mut sh = PixelShapes::new();
    pixel_box(&mut sh, plaque, WOOD_BAR_BG, WOOD_OUTLINE, 2.0, 2.0);
    sh.xywh(plaque.left() + 3.0, plaque.top() + 3.0, 2.0, 18.0, GOLD_COIN);

    if hit.width() >= 5.0 && ui.is_rect_visible(hit) {
        let cy = hit.center().y;
        let rail = Rect::from_min_max(Pos2::new(hit.left() + 2.0, cy - 6.0), Pos2::new(hit.right() - 2.0, cy + 6.0));
        pixel_box(&mut sh, rail, WOOD_BAR_BG, WOOD_OUTLINE, 2.0, 2.0);
        let x = egui::lerp(left..=right, ((shown - lo) / (hi - lo)).clamp(0.0, 1.0));
        let accent = if enabled { GOLD_COIN } else { PARCHMENT_DIM };
        sh.xywh(rail.left() + 2.0, cy - 3.0, x - rail.left() - 2.0, 6.0, accent);
        // End stops / quarter ticks remain recognizable on the most narrow ruler.
        if right - left >= 104.0 {
            for tick in 0..=4 {
                let xx = egui::lerp(left..=right, tick as f32 / 4.0);
                sh.xywh(xx.floor() - 1.0, cy - 2.0, 2.0, 4.0, if xx <= x { WOOD_OUTLINE } else { PARCHMENT_DIM });
            }
        }
        let thumb = Rect::from_center_size(Pos2::new(x, cy), Vec2::new(hit.width().min(22.0), 20.0));
        let thumb_color = if !enabled { PARCHMENT_DIM }
            else if response.hovered() || response.dragged() { GOLD_HI }
            else { PARCHMENT_HI };
        pixel_box(&mut sh, thumb, thumb_color, WOOD_OUTLINE, 2.0, 3.0);
        if thumb.width() >= 16.0 {
            for dx in [-4.0, 0.0, 4.0] {
                sh.xywh(x.floor() + dx - 1.0, cy - 5.0, 2.0, 10.0, WOOD_BAR_BG);
            }
        }
    }
    sh.paint(p);
    let value_clip = p.with_clip_rect(plaque.shrink2(Vec2::new(3.0, 0.0)));
    value_clip.text(plaque.center() + Vec2::new(2.0, 0.0), Align2::CENTER_CENTER, formatted(shown), number_font, number_color);
    if enabled && response.has_focus() {
        // Dark outline is independently visible against the parchment even
        // when gold/green distinctions are unavailable to the player.
        p.rect_stroke(hit.shrink(1.0), 2.0, Stroke::new(2.0_f32, WOOD_OUTLINE), StrokeKind::Inside);
    }

    response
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
        let fill = if selected {
            HONEY_SOFT
        } else if response.hovered() {
            PARCHMENT_HI
        } else {
            PARCHMENT_CARD
        };
        let mut sh = PixelShapes::new();
        notched_fill(&mut sh, rect.translate(Vec2::new(3.0, 3.0)), DROP_SHADOW, 2.0);
        slot_frame(&mut sh, rect, fill, WOOD_OUTLINE, if selected { 2.5 } else { 2.0 });
        // Semantic status ribbon with bevel
        let stripe = Rect::from_min_size(Pos2::new(rect.left() + 3.0, rect.top() + 3.0), Vec2::new(5.0, rect.height() - 6.0));
        sh.rect(stripe, accent);
        sh.rect(Rect::from_min_size(stripe.min, Vec2::new(5.0, 2.0)), mix(accent, Color32::WHITE, 0.4));
        sh.rect(Rect::from_min_max(Pos2::new(stripe.left(), stripe.bottom() - 2.0), stripe.max), mix(accent, WOOD_OUTLINE, 0.35));
        if selected {
            // Gold inner trim + corner star
            let gi = rect.shrink(4.0);
            sh.rect(Rect::from_min_max(Pos2::new(gi.left() + 6.0, gi.top()), Pos2::new(gi.right(), gi.top() + 1.0)), GOLD_COIN);
            sh.rect(Rect::from_min_max(Pos2::new(gi.left() + 6.0, gi.bottom() - 1.0), Pos2::new(gi.right(), gi.bottom())), GOLD_COIN);
            let sx = rect.right() - 10.0;
            let sy = rect.top() + 9.0;
            sh.xywh(sx - 1.0, sy - 3.0, 2.0, 6.0, GOLD_COIN);
            sh.xywh(sx - 3.0, sy - 1.0, 6.0, 2.0, GOLD_COIN);
            sh.xywh(sx - 1.0, sy - 1.0, 2.0, 2.0, GOLD_HI);
        }
        let p = ui.painter();
        sh.paint(p);
        p.text(
            Pos2::new(rect.left() + 14.0, rect.top() + 16.0),
            Align2::LEFT_CENTER,
            label,
            FontId::new(12.5, FontFamily::Proportional),
            INK_MUTED,
        );
        // Huge 38px double-pass bold number on the right with a warm pixel drop shadow
        let num_pos = Pos2::new(rect.right() - 14.0, rect.center().y + 5.0);
        let num_font = FontId::new(38.0, FontFamily::Proportional);
        p.text(
            Pos2::new(num_pos.x + 2.0, num_pos.y + 2.0),
            Align2::RIGHT_CENTER,
            value,
            num_font.clone(),
            mix(fill, accent, 0.35),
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


/// Authentic Stardew pixel progress bar with dark wood trough, bright fill & crisp centered text.
pub fn pixel_progress_bar(ui: &mut Ui, ratio: f32, text: &str, fill: Color32) {
    let width = ui.available_width().max(120.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 26.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let mut sh = PixelShapes::new();
    pixel_box(&mut sh, rect, WOOD_BAR_BG, WOOD_OUTLINE, 2.0, 2.0);
    let inner = rect.shrink(2.0);
    // Recessed trough shadow
    sh.rect(Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.top() + 2.0)), WOOD_PLANK_LINE);
    let fill_w = (inner.width() * ratio.clamp(0.0, 1.0)).round();
    if fill_w > 0.0 {
        let filled = Rect::from_min_size(inner.min, Vec2::new(fill_w, inner.height()));
        sh.rect(filled, fill);
        sh.rect(Rect::from_min_size(filled.min, Vec2::new(fill_w, 3.0)), mix(fill, Color32::WHITE, 0.45));
        sh.rect(
            Rect::from_min_max(Pos2::new(filled.left(), filled.bottom() - 3.0), filled.max),
            mix(fill, WOOD_OUTLINE, 0.3),
        );
        // Segment ticks every 10px (pixel "energy bar" look)
        let tick = mix(fill, WOOD_OUTLINE, 0.18);
        let mut x = filled.left() + 10.0;
        while x < filled.right() - 1.0 {
            sh.xywh(x, filled.top() + 3.0, 1.0, filled.height() - 6.0, tick);
            x += 10.0;
        }
        // Bright leading edge
        if fill_w > 3.0 && fill_w < inner.width() {
            sh.xywh(filled.right() - 2.0, filled.top(), 2.0, filled.height(), mix(fill, Color32::WHITE, 0.6));
        }
    }
    let p = ui.painter();
    sh.paint(p);
    shadow_text(
        p,
        rect.center(),
        Align2::CENTER_CENTER,
        &crate::i18n::localize_str(text),
        FontId::new(13.0, FontFamily::Proportional),
        Color32::WHITE,
        WOOD_OUTLINE,
    );
}


pub fn show_pixel_toast_at(
    ctx: &egui::Context,
    msg: &str,
    is_err: bool,
    x_offset: f32,
    center_screen: bool,
) -> bool {
    let mut dismissed = false;
    let screen = ctx.screen_rect();
    let max_toast_w = if center_screen {
        (screen.width() - 40.0).clamp(240.0, 620.0)
    } else {
        let right_pane_w = (screen.width() - x_offset * 2.0).max(280.0);
        (right_pane_w - 32.0).clamp(240.0, 620.0)
    };
    let (anchor, offset) = if center_screen {
        (Align2::CENTER_TOP, Vec2::new(0.0, 14.0))
    } else {
        (Align2::CENTER_TOP, Vec2::new(x_offset, 14.0))
    };
    let area_resp = egui::Area::new(egui::Id::new("junimo_pixel_toast"))
        .order(egui::Order::Debug)
        .interactable(true)
        .anchor(anchor, offset)
        .constrain(true)
        .show(ctx, |ui| {
            let bg = if is_err { BERRY_SOFT } else { HONEY_SOFT };
            let bg_idx = ui.painter().add(egui::Shape::Noop);
            let resp = Frame::new()
                .inner_margin(Margin {
                    left: 14,
                    right: 12,
                    top: 11,
                    bottom: 11,
                })
                .show(ui, |ui| {
                    ui.set_max_width(max_toast_w);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        draw_pixel_icon(ui, if is_err { PixelIcon::Alert } else { PixelIcon::Junimo }, 2.0);
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(crate::i18n::localize_str(msg).as_ref())
                                    .size(13.5)
                                    .color(INK_PRIMARY),
                            )
                            .wrap(),
                        );
                        if pixel_chip_button(ui, "×", PixelBtnStyle::Parchment).clicked() {
                            dismissed = true;
                        }
                    });
                });
            let r = resp.response.rect;
            let mut sh = PixelShapes::new();
            notched_fill(&mut sh, r.translate(Vec2::new(3.0, 3.0)), DROP_SHADOW, 4.0);
            wood_frame(&mut sh, r, bg);
            ui.painter().set(bg_idx, sh.into_shape());
        });
    ctx.move_to_top(area_resp.response.layer_id);
    dismissed
}

fn has_cjk(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            c as u32,
            0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x3040..=0x30FF | 0xAC00..=0xD7AF
        )
    })
}

/// Crisp pixel bold label. Avoids horizontal double-strike on small dense CJK
/// glyphs (<= 15.5px, e.g. 「工具棚」) so 12px pixel glyphs never blur into solid blocks.
pub fn pixel_bold_label(ui: &mut Ui, text: &str, size: f32, color: Color32) {
    let loc = crate::i18n::localize_str(text);
    let raw = loc.as_ref();
    let (lead_check, clean) = if let Some(rest) = raw.strip_prefix("✓ ") {
        (true, rest)
    } else {
        (false, raw)
    };
    let check_w = if lead_check { size * 0.9 + 4.0 } else { 0.0 };
    let font = FontId::new(size, FontFamily::Proportional);
    let galley = ui.painter().layout_no_wrap(clean.to_string(), font.clone(), color);
    // A mod-defined title can be wider than an entire wrapped column.
    // Preserve the full text on hover rather than growing the column.
    if ui.layout().is_horizontal() && ui.layout().main_wrap()
        && galley.size().x + check_w + 2.0 > ui.available_width()
    {
        ui.add(egui::Label::new(wrapped_line(ui, raw, font, color, ui.available_width())));
        return;
    }
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(galley.size().x + check_w + 2.0, galley.size().y + 2.0),
        Sense::hover(),
    );
    if ui.is_rect_visible(rect) {
        let p = ui.painter();
        if lead_check {
            paint_pixel_check(p, Pos2::new(rect.left() + size * 0.45, rect.center().y), (size * 0.72).clamp(8.0, 14.0), color);
        }
        let tx = rect.left() + check_w;
        if size <= 15.5 && has_cjk(clean) {
            // Subtle crisp vertical shadow keeps dense CJK strokes razor-sharp.
            let shadow = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 38);
            p.text(Pos2::new(tx, rect.center().y + 0.8), Align2::LEFT_CENTER, clean, font.clone(), shadow);
            p.text(Pos2::new(tx, rect.center().y), Align2::LEFT_CENTER, clean, font, color);
        } else {
            p.text(Pos2::new(tx, rect.center().y), Align2::LEFT_CENTER, clean, font.clone(), color);
            p.text(Pos2::new(tx + 0.75, rect.center().y), Align2::LEFT_CENTER, clean, font, color);
        }
    }
}

/// Crisp custom-painted pixel checkmark (replaces Unicode ✓ which is missing in pixel fonts).
pub fn paint_pixel_check(painter: &egui::Painter, center: Pos2, size: f32, color: Color32) {
    let px = (size / 7.0).clamp(1.2, 2.6);
    let ox = (center.x - px * 3.5).round();
    let oy = (center.y - px * 3.0).round();
    // 7x6 pixel checkmark bitmap
    const PIXELS: [(f32, f32); 9] = [
        (0.0, 3.0), (1.0, 4.0), (2.0, 5.0),
        (3.0, 4.0), (4.0, 3.0), (5.0, 2.0), (6.0, 1.0),
        (2.0, 4.0), (3.0, 3.0),
    ];
    for (cx, cy) in PIXELS {
        painter.rect_filled(
            Rect::from_min_size(Pos2::new(ox + cx * px, oy + cy * px), Vec2::splat(px.ceil())),
            0.0,
            color,
        );
    }
}

/// Stardew pixel-style checkbox replacing native egui `ui.checkbox`.
pub fn pixel_checkbox(ui: &mut Ui, checked: &mut bool, label: &str) -> Response {
    let loc = crate::i18n::localize_str(label);
    let text = loc.as_ref();
    let box_side = 16.0_f32;
    let font = FontId::new(13.0, FontFamily::Proportional);
    let galley = if text.is_empty() {
        None
    } else {
        Some(ui.painter().layout_no_wrap(text.to_string(), font.clone(), INK_PRIMARY))
    };
    let text_w = galley.as_ref().map(|g| g.size().x + 6.0).unwrap_or(0.0);
    let h = galley.as_ref().map(|g| g.size().y.max(box_side + 2.0)).unwrap_or(box_side + 2.0);
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(box_side + text_w, h), Sense::click());
    resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    if resp.clicked() {
        *checked = !*checked;
        resp.mark_changed();
    }
    if ui.is_rect_visible(rect) {
        let box_rect = Rect::from_min_size(
            Pos2::new(rect.left(), rect.center().y - box_side * 0.5),
            Vec2::splat(box_side),
        );
        let hovered = resp.hovered();
        let fill = if *checked {
            if hovered { JUNIMO_HI } else { JUNIMO_GREEN }
        } else if hovered {
            PARCHMENT_HI
        } else {
            PARCHMENT_INPUT
        };
        let mut sh = PixelShapes::new();
        pixel_box(&mut sh, box_rect, fill, WOOD_OUTLINE, 1.5, 1.5);
        let inner = box_rect.shrink(1.5);
        sh.rect(
            Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.top() + 1.5)),
            if *checked { mix(JUNIMO_HI, Color32::WHITE, 0.35) } else { PARCHMENT_DIM },
        );
        let p = ui.painter();
        sh.paint(p);
        if *checked {
            paint_pixel_check(p, box_rect.center(), 10.0, Color32::WHITE);
        }
        if !text.is_empty() {
            p.text(
                Pos2::new(box_rect.right() + 6.0, rect.center().y),
                Align2::LEFT_CENTER,
                text,
                font,
                INK_PRIMARY,
            );
        }
    }
    resp
}


/// Custom-painted pixel-art flag for each supported UI language (24x16 aspect).
pub fn paint_pixel_flag(painter: &egui::Painter, rect: Rect, lang: crate::i18n::AppLang) {
    use crate::i18n::AppLang;
    let r = rect;
    let w = r.width();
    let h = r.height();
    let x = r.left();
    let y = r.top();
    let fill = |rx: f32, ry: f32, rw: f32, rh: f32, c: Color32| {
        painter.rect_filled(Rect::from_min_size(Pos2::new(x + rx, y + ry), Vec2::new(rw, rh)), 0.0, c);
    };
    let red = Color32::from_rgb(212, 42, 42);
    let blue = Color32::from_rgb(36, 86, 178);
    let navy = Color32::from_rgb(24, 52, 128);
    let yellow = Color32::from_rgb(245, 206, 48);
    let green = Color32::from_rgb(34, 148, 66);
    let black = Color32::from_rgb(32, 32, 36);
    let white = Color32::from_rgb(248, 248, 248);

    match lang {
        AppLang::ZhHans | AppLang::ZhHant => {
            fill(0.0, 0.0, w, h, red);
            fill(w * 0.12, h * 0.18, w * 0.18, h * 0.28, yellow);
            fill(w * 0.35, h * 0.12, w * 0.08, h * 0.12, yellow);
            fill(w * 0.40, h * 0.28, w * 0.08, h * 0.12, yellow);
            fill(w * 0.36, h * 0.44, w * 0.08, h * 0.12, yellow);
        }
        AppLang::En => {
            for i in 0..7 {
                let sy = (i as f32) * (h / 7.0);
                fill(0.0, sy, w, (h / 7.0).ceil(), if i % 2 == 0 { red } else { white });
            }
            fill(0.0, 0.0, w * 0.45, h * 0.55, navy);
            fill(w * 0.08, h * 0.14, w * 0.08, h * 0.1, white);
            fill(w * 0.26, h * 0.14, w * 0.08, h * 0.1, white);
            fill(w * 0.17, h * 0.32, w * 0.08, h * 0.1, white);
        }
        AppLang::Fr => {
            fill(0.0, 0.0, w / 3.0, h, blue);
            fill(w / 3.0, 0.0, w / 3.0, h, white);
            fill(2.0 * w / 3.0, 0.0, w / 3.0 + 0.5, h, red);
        }
        AppLang::Ru => {
            fill(0.0, 0.0, w, h / 3.0, white);
            fill(0.0, h / 3.0, w, h / 3.0, blue);
            fill(0.0, 2.0 * h / 3.0, w, h / 3.0 + 0.5, red);
        }
        AppLang::Es => {
            fill(0.0, 0.0, w, h * 0.26, red);
            fill(0.0, h * 0.26, w, h * 0.48, yellow);
            fill(0.0, h * 0.74, w, h * 0.26 + 0.5, red);
            fill(w * 0.22, h * 0.36, w * 0.14, h * 0.26, red);
        }
        AppLang::Ja => {
            fill(0.0, 0.0, w, h, white);
            let d = h * 0.52;
            fill((w - d) * 0.5, (h - d) * 0.5, d, d, red);
        }
        AppLang::Ko => {
            fill(0.0, 0.0, w, h, white);
            let d = h * 0.46;
            fill((w - d) * 0.5, (h - d) * 0.5, d, d * 0.5, red);
            fill((w - d) * 0.5, h * 0.5, d, d * 0.5, blue);
            fill(w * 0.12, h * 0.18, w * 0.14, h * 0.12, black);
            fill(w * 0.74, h * 0.18, w * 0.14, h * 0.12, black);
            fill(w * 0.12, h * 0.70, w * 0.14, h * 0.12, black);
            fill(w * 0.74, h * 0.70, w * 0.14, h * 0.12, black);
        }
        AppLang::De => {
            fill(0.0, 0.0, w, h / 3.0, black);
            fill(0.0, h / 3.0, w, h / 3.0, red);
            fill(0.0, 2.0 * h / 3.0, w, h / 3.0 + 0.5, yellow);
        }
        AppLang::PtBr => {
            fill(0.0, 0.0, w, h, green);
            fill(w * 0.20, h * 0.22, w * 0.60, h * 0.56, yellow);
            let d = h * 0.38;
            fill((w - d) * 0.5, (h - d) * 0.5, d, d, navy);
        }
    }
    painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, WOOD_OUTLINE), egui::StrokeKind::Inside);
}


/// Custom Stardew pixel-framed search box with exact 28px height matching pixel_chip_button!
pub fn pixel_search_box(ui: &mut Ui, query: &mut String, hint: &str, width: f32) -> egui::Response {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::hover());
    let mut sh = PixelShapes::new();
    pixel_box(&mut sh, rect, PARCHMENT_INPUT, WOOD_OUTLINE, 2.0, 2.0);
    let inner = rect.shrink(2.0);
    sh.rect(Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.top() + 2.0)), PARCHMENT_DIM);
    ui.painter().add(sh.into_shape());

    let inner = rect.shrink2(Vec2::new(6.0, 2.0));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    child.spacing_mut().item_spacing.x = 5.0;
    draw_pixel_icon(&mut child, PixelIcon::Search, 1.6);
    let has_query = !query.is_empty();
    let clear_reserve = if has_query { 23.0 } else { 0.0 };
    let edit_w = (inner.width() - 21.0 - clear_reserve).max(40.0);
    let edit_resp = child.add_sized(
        Vec2::new(edit_w, 20.0),
        egui::TextEdit::singleline(query)
            .desired_width(edit_w)
            .frame(false)
            .font(FontId::new(13.0, FontFamily::Proportional))
            .hint_text(egui::RichText::new(crate::i18n::localize_str(hint).as_ref()).size(12.5).color(INK_MUTED)),
    );
    if has_query {
        let (clr_rect, clr_resp) = child.allocate_exact_size(Vec2::new(18.0, 18.0), Sense::click());
        let clr_resp = clr_resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        if child.is_rect_visible(clr_rect) {
            let mut xsh = PixelShapes::new();
            let center = Pos2::new(clr_rect.center().x, clr_rect.center().y + 0.5);
            if clr_resp.hovered() || clr_resp.is_pointer_button_down_on() {
                let bg = if clr_resp.is_pointer_button_down_on() {
                    PARCHMENT_DIM
                } else {
                    mix(PARCHMENT_INPUT, PARCHMENT_DIM, 0.5)
                };
                xsh.rect(Rect::from_center_size(center, Vec2::splat(16.0)), bg);
            }
            let fg = if clr_resp.is_pointer_button_down_on() {
                BERRY_WARN
            } else if clr_resp.hovered() {
                INK_PRIMARY
            } else {
                INK_MUTED
            };
            let px = 1.5;
            let origin = Pos2::new((center.x - 3.0 * px).round(), (center.y - 3.0 * px).round());
            for (r, cols) in [
                (0, &[0, 1, 4, 5][..]),
                (1, &[1, 2, 3, 4][..]),
                (2, &[2, 3][..]),
                (3, &[2, 3][..]),
                (4, &[1, 2, 3, 4][..]),
                (5, &[0, 1, 4, 5][..]),
            ] {
                for &c in cols {
                    xsh.xywh(origin.x + c as f32 * px, origin.y + r as f32 * px, px, px, fg);
                }
            }
            child.painter().add(xsh.into_shape());
        }
        if clr_resp.clicked() {
            query.clear();
        }
    }
    edit_resp
}

/// Truncates a UTF-8 string cleanly by character count with an ellipsis (`…`).
pub fn truncate_ellipsis(s: &str, max_chars: usize) -> String {
    if max_chars < 2 {
        return s.to_string();
    }
    let mut it = s.char_indices();
    let Some((cut_byte, _)) = it.nth(max_chars - 1) else {
        return s.to_string();
    };
    if it.next().is_none() {
        return s.to_string();
    }
    let mut out = String::with_capacity(cut_byte + '…'.len_utf8());
    out.push_str(&s[..cut_byte]);
    out.push('…');
    out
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
        format!("{} G", format_money_commas(money))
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
    let total_angle = std::f32::consts::TAU * clamped;
    let start_angle = -std::f32::consts::FRAC_PI_2;
    // Split wedges > PI into convex halves so convex_polygon never draws a concave chord.
    let mut drawn = 0.0_f32;
    while drawn < total_angle {
        let span = (total_angle - drawn).min(std::f32::consts::PI);
        let segs = ((span / std::f32::consts::TAU * 48.0).ceil() as usize).max(4);
        let mut pts = Vec::with_capacity(segs + 2);
        pts.push(center);
        for i in 0..=segs {
            let a = start_angle + drawn + span * (i as f32 / segs as f32);
            pts.push(Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin()));
        }
        p.add(egui::Shape::convex_polygon(pts, used_color, Stroke::NONE));
        drawn += span;
    }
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
    let bg_idx = ui.painter().add(egui::Shape::Noop);
    let resp = Frame::new()
        .inner_margin(Margin::symmetric(14, 11))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                draw_pixel_icon(ui, PixelIcon::Coin, 3.0);
                ui.add_space(4.0);
                ui.label(egui::RichText::new("G").size(22.0).color(WOOD_MID));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    // In-game style counter: every digit sits in its own recessed slot.
                    let digits: Vec<char> = money.unsigned_abs().to_string().chars().collect();
                    let slots = digits.len().max(8);
                    let (slot_w, slot_h, gap) = (17.0_f32, 28.0_f32, 2.0_f32);
                    let need = slots as f32 * (slot_w + gap) + if money < 0 { 14.0 } else { 0.0 };
                    if ui.available_width() < need {
                        pixel_bold_label(ui, &format_money_commas(money), 26.0, INK_PRIMARY);
                        return;
                    }
                    let (area, _) = ui.allocate_exact_size(Vec2::new(need, slot_h), Sense::hover());
                    let mut sh = PixelShapes::new();
                    let x0 = area.right() - slots as f32 * (slot_w + gap) + gap;
                    for i in 0..slots {
                        let sr = Rect::from_min_size(Pos2::new(x0 + i as f32 * (slot_w + gap), area.top()), Vec2::new(slot_w, slot_h));
                        pixel_box(&mut sh, sr, Color32::from_rgb(250, 206, 118), WOOD_SHADOW, 1.5, 2.0);
                        sh.rect(
                            Rect::from_min_max(Pos2::new(sr.left() + 1.5, sr.top() + 1.5), Pos2::new(sr.right() - 1.5, sr.top() + 3.5)),
                            Color32::from_rgb(222, 160, 72),
                        );
                    }
                    let p = ui.painter();
                    sh.paint(p);
                    let font = FontId::new(20.0, FontFamily::Proportional);
                    let lead = slots - digits.len();
                    for (k, ch) in digits.iter().enumerate() {
                        let c = Pos2::new(x0 + (lead + k) as f32 * (slot_w + gap) + slot_w * 0.5, area.center().y + 1.0);
                        shadow_text(p, c, Align2::CENTER_CENTER, &ch.to_string(), font.clone(), Color32::from_rgb(150, 36, 18), GOLD_HI);
                    }
                    if money < 0 {
                        p.text(Pos2::new(area.left() + 4.0, area.center().y), Align2::LEFT_CENTER, "-", font, BERRY_LO);
                    }
                });
            });
        });
    let r = resp.response.rect;
    let mut sh = PixelShapes::new();
    notched_fill(&mut sh, r.translate(Vec2::new(3.0, 3.0)), DROP_SHADOW, 4.0);
    wood_frame(&mut sh, r, Color32::from_rgb(255, 224, 130));
    ui.painter().set(bg_idx, sh.into_shape());
}

fn format_money_commas(v: i64) -> String {
    let s = v.unsigned_abs().to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3 + 1);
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

/// A small, time-ordered history. Never stretch a single sample across an empty
/// window: the right edge is now, and every earlier sample has its own slot.
pub fn pixel_perf_bars(
    p: &egui::Painter,
    rect: Rect,
    points: &std::collections::VecDeque<f32>,
    max_val: f32,
    color: Color32,
    trace: bool,
) {
    if rect.width() < 10.0 || rect.height() < 7.0 {
        return;
    }
    let p = p.with_clip_rect(rect);
    let plot = rect.shrink(3.0);
    let grid = mix(PARCHMENT_CARD, WOOD_MID, 0.20);
    for y in [plot.top(), plot.center().y, plot.bottom()] {
        p.hline(plot.x_range(), y, Stroke::new(1.0_f32, grid));
    }
    let slots = crate::perf::HISTORY_LEN;
    let step = plot.width() / slots as f32;
    let mut previous = None;
    let ink = mix(color, WOOD_OUTLINE, 0.27);
    let wash = mix(PARCHMENT_CARD, color, 0.33);
    // Walk oldest to newest. The latest point is always visible, even on a
    // 1-column tile. Multi-core CPU samples can legitimately exceed 100%.
    for (age, sample) in points.iter().rev().take(slots).enumerate().rev() {
        if !sample.is_finite() || *sample < 0.0 {
            previous = None;
            continue;
        }
        let right = plot.right() - age as f32 * step;
        let left = right - step;
        let y = plot.bottom() - plot.height() * (*sample / max_val.max(1.0)).clamp(0.0, 1.0);
        let x = right - if trace { 0.0 } else { step.min(6.0) * 0.18 };
        let start = left + if trace { 0.0 } else { step.min(6.0) * 0.18 };
        if y < plot.bottom() {
            p.rect_filled(
                Rect::from_min_max(Pos2::new(start, y), Pos2::new(x, plot.bottom())),
                0.0,
                if trace { wash } else { mix(color, PARCHMENT_CARD, 0.23) },
            );
        }
        let stroke = Stroke::new(if trace { 2.0_f32 } else { 1.5_f32 }, ink);
        if let Some(prev) = previous.filter(|_| trace) {
            p.line_segment([Pos2::new(start, prev), Pos2::new(start, y)], stroke);
        }
        p.hline(start..=x, y, stroke);
        if age == 0 {
            p.rect_filled(Rect::from_center_size(Pos2::new(x, y), Vec2::splat(5.0)), 0.0, ink);
        }
        previous = Some(y);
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
        let mut sh = PixelShapes::new();
        // Hard pixel drop shadow (notched to match the frame)
        notched_fill(&mut sh, rect.translate(Vec2::new(3.0, 3.0)), DROP_SHADOW, 2.0);
        slot_frame(&mut sh, rect, fill, WOOD_OUTLINE, 2.5);
        if let Some(acc) = accent {
            let stripe = Rect::from_min_size(Pos2::new(rect.left() + 3.5, rect.top() + 3.5), Vec2::new(5.0, rect.height() - 7.0));
            sh.rect(stripe, acc);
            sh.rect(Rect::from_min_size(stripe.min, Vec2::new(5.0, 2.0)), mix(acc, Color32::WHITE, 0.4));
            sh.rect(Rect::from_min_max(Pos2::new(stripe.left(), stripe.bottom() - 2.0), stripe.max), mix(acc, WOOD_OUTLINE, 0.35));
        }
        ui.painter().add(sh.into_shape());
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


/// Interactive whole-card clickable Metro tile with crisp high-contrast elevation,
/// pixel hover lift (-2px), warm gold hover border, and pointing-hand cursor.
/// Returns `true` when the card body itself was clicked (ignoring clicks on inner buttons/toggles).
#[allow(clippy::too_many_arguments)]
pub fn metro_tile_interactive(
    ui: &mut Ui,
    id: egui::Id,
    width: f32,
    height: f32,
    fill: Color32,
    selected: bool,
    accent: Option<Color32>,
    add_contents: impl FnOnce(&mut Ui),
) -> bool {
    let w = width.max(60.0);
    let h = height.max(44.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let bg_idx = ui.painter().add(egui::Shape::Noop);

    // Reserve a click-sense hit layer underneath children so inner buttons always take priority.
    let card_resp = ui.interact(rect, id, Sense::click());
    let pointer_in = ui
        .ctx()
        .pointer_hover_pos()
        .is_some_and(|p| rect.contains(p) && ui.clip_rect().contains(p));
    let hovered = card_resp.hovered() || pointer_in;
    if card_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let body_rect = if hovered {
        rect.translate(Vec2::new(0.0, -2.0))
    } else {
        rect
    };

    if ui.is_rect_visible(rect) {
        let mut sh = PixelShapes::new();
        let shadow_off = if hovered { Vec2::new(3.0, 5.0) } else { Vec2::new(3.0, 3.0) };
        let shadow_col = if hovered {
            Color32::from_rgba_premultiplied(54, 22, 8, 108)
        } else {
            Color32::from_rgba_premultiplied(54, 22, 8, 86)
        };
        notched_fill(&mut sh, body_rect.translate(shadow_off), shadow_col, 2.0);
        let draw_fill = if selected {
            JUNIMO_SOFT
        } else if hovered {
            mix(fill, Color32::WHITE, 0.25)
        } else {
            fill
        };
        let outline = if selected {
            JUNIMO_GREEN
        } else if hovered {
            GOLD_COIN
        } else {
            WOOD_OUTLINE
        };
        slot_frame(&mut sh, body_rect, draw_fill, outline, 2.5);
        // Crisp top highlight bevel for unmistakable depth separation from background
        let inner_top = body_rect.shrink(3.0);
        sh.rect(
            Rect::from_min_max(inner_top.min, Pos2::new(inner_top.right(), inner_top.top() + 2.0)),
            mix(draw_fill, Color32::WHITE, 0.45),
        );
        if let Some(acc) = accent {
            let stripe = Rect::from_min_size(
                Pos2::new(body_rect.left() + 3.5, body_rect.top() + 3.5),
                Vec2::new(6.0, body_rect.height() - 7.0),
            );
            sh.rect(stripe, acc);
            sh.rect(Rect::from_min_size(stripe.min, Vec2::new(6.0, 2.0)), mix(acc, Color32::WHITE, 0.4));
            sh.rect(
                Rect::from_min_max(Pos2::new(stripe.left(), stripe.bottom() - 2.0), stripe.max),
                mix(acc, WOOD_OUTLINE, 0.35),
            );
        }
        ui.painter().set(bg_idx, sh.into_shape());
    }

    let left_pad = if accent.is_some() { 15.0 } else { 11.0 };
    let inner = Rect::from_min_max(
        Pos2::new(body_rect.left() + left_pad, body_rect.top() + 9.0),
        Pos2::new(body_rect.right() - 10.0, body_rect.bottom() - 8.0),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::top_down(egui::Align::LEFT)),
    );
    child.set_clip_rect(inner.intersect(ui.clip_rect()));
    add_contents(&mut child);

    card_resp.clicked()
}

/// Interactive whole-card clickable Stardew list mod card with hover lift & gold highlight.
pub fn stardew_mod_card_interactive(
    ui: &mut Ui,
    id: egui::Id,
    fill: Color32,
    selected: bool,
    status_stripe: Color32,
    add_contents: impl FnOnce(&mut Ui),
) -> bool {
    let bg_idx = ui.painter().add(egui::Shape::Noop);
    let resp = Frame::new()
        .inner_margin(Margin {
            left: 17,
            right: 12,
            top: 6,
            bottom: 6,
        })
        .show(ui, add_contents);

    let r = resp.response.rect;
    let card_resp = ui.interact(r, id, Sense::click());
    let pointer_in = ui
        .ctx()
        .pointer_hover_pos()
        .is_some_and(|p| r.contains(p) && ui.clip_rect().contains(p));
    let hovered = card_resp.hovered() || pointer_in;
    if card_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let body = if hovered { r.translate(Vec2::new(0.0, -1.5)) } else { r };
    let mut sh = PixelShapes::new();
    let shadow_col = if hovered {
        Color32::from_rgba_premultiplied(54, 22, 8, 102)
    } else {
        Color32::from_rgba_premultiplied(54, 22, 8, 82)
    };
    notched_fill(&mut sh, body.translate(Vec2::new(2.0, if hovered { 4.0 } else { 2.0 })), shadow_col, 2.0);
    let draw_fill = if selected {
        JUNIMO_SOFT
    } else if hovered {
        mix(fill, Color32::WHITE, 0.25)
    } else {
        fill
    };
    let border = if selected {
        JUNIMO_GREEN
    } else if hovered {
        GOLD_COIN
    } else {
        WOOD_OUTLINE
    };
    slot_frame(&mut sh, body, draw_fill, border, 2.2);
    let stripe = Rect::from_min_size(Pos2::new(body.left() + 3.0, body.top() + 3.0), Vec2::new(6.0, body.height() - 6.0));
    sh.rect(stripe, status_stripe);
    sh.rect(Rect::from_min_size(stripe.min, Vec2::new(6.0, 2.0)), mix(status_stripe, Color32::WHITE, 0.4));
    ui.painter().set(bg_idx, sh.into_shape());

    card_resp.clicked()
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
        // Request gentle ~12fps retro pixel animation cadence only when focused or running
        if is_running || ui.ctx().input(|i| i.focused) {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(85));
        }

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

        let season = crate::seasons::current_season();
        let winter = season == crate::seasons::Season::Winter;
        if winter {
            // 3a. Gentle pixel snowfall across the winter sky
            let fall_h = (sky_rect.height() - 2.0).max(10.0);
            for i in 0..16 {
                let fi = i as f64;
                let fx = ((fi * 47.3 + (time * 0.9 + fi).sin() * 4.0).rem_euclid((sky_rect.width() - 4.0) as f64)) as f32;
                let fy = ((time * (9.0 + (i % 3) as f64 * 4.0) + fi * 13.7).rem_euclid(fall_h as f64)) as f32;
                let sz = if i % 3 == 0 { 3.0 } else { 2.0 };
                p.rect_filled(
                    Rect::from_min_size(Pos2::new((sky_rect.left() + 2.0 + fx).floor(), (sky_rect.top() + fy).floor()), Vec2::splat(sz)),
                    0.0,
                    SNOW_WHITE,
                );
            }
        }
        // 3. Twinkling Pixel Sparkles / Fireflies
        for i in 0..(if winter { 0 } else { 7 }) {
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
        let (g_top, g_body, flower_cols) = match season {
            crate::seasons::Season::Spring => (
                JUNIMO_HI,
                Color32::from_rgb(92, 166, 62),
                [GOLD_HI, BLOSSOM_PINK, Color32::from_rgb(138, 214, 250)],
            ),
            crate::seasons::Season::Summer => (
                Color32::from_rgb(96, 184, 64),
                Color32::from_rgb(70, 146, 48),
                [GOLD_HI, BERRY_HI, SNOW_WHITE],
            ),
            crate::seasons::Season::Fall => (
                Color32::from_rgb(214, 150, 64),
                Color32::from_rgb(170, 112, 48),
                [AUTUMN_ORANGE, AUTUMN_RED, GOLD_COIN],
            ),
            crate::seasons::Season::Winter => (SNOW_WHITE, SNOW_SHADE, [ICE_BLUE, SNOW_WHITE, ICE_BLUE]),
        };
        p.rect_filled(Rect::from_min_max(Pos2::new(rect.left(), grass_top), Pos2::new(rect.right(), grass_top + 6.0)), 0.0, g_top);
        p.rect_filled(Rect::from_min_max(Pos2::new(rect.left(), grass_top + 6.0), rect.max), 0.0, g_body);
        // Wooden fence posts along meadow edge
        let mut fx = rect.left() + 12.0;
        while fx < rect.right() - 10.0 {
            p.rect_filled(Rect::from_min_size(Pos2::new(fx, grass_top - 8.0), Vec2::new(4.0, 10.0)), 0.0, WOOD_MID);
            if winter {
                p.rect_filled(Rect::from_min_size(Pos2::new(fx - 1.0, grass_top - 10.0), Vec2::new(6.0, 2.0)), 0.0, SNOW_WHITE);
            }
            fx += 28.0;
        }
        p.rect_filled(Rect::from_min_size(Pos2::new(rect.left(), grass_top - 5.0), Vec2::new(rect.width(), 2.0)), 0.0, WOOD_LIGHT);
        // Wildflowers (pixel dots)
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
                (BERRY_SOFT, BERRY_LO, "!")
            } else if done {
                (JUNIMO_SOFT, JUNIMO_LO, "✓")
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

/// Stardew-style HUD calendar & clock for the sidebar: season / day / weekday / time, with a tiny
/// sky window (sun or moon by hour; snow, petals, fireflies or leaves by season).
/// Returns the HUD's rect (used as a spotlight anchor by the feature tour).
pub fn sidebar_calendar_hud(ui: &mut Ui) -> Rect {
    use crate::i18n::tr;
    let now = crate::seasons::local_now();
    let season = now.season();
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 50.0), Sense::hover());
    // Animate only while the window is focused; otherwise just keep the clock fresh (≈0% CPU).
    let focused = ui.ctx().input(|i| i.focused);
    ui.ctx().request_repaint_after(if focused {
        std::time::Duration::from_millis(160)
    } else {
        std::time::Duration::from_secs(20)
    });
    if ui.is_rect_visible(rect) {
        let time = ui.ctx().input(|i| i.time) as f32;
        let mut sh = PixelShapes::new();
        notched_fill(&mut sh, rect.translate(Vec2::new(0.0, 3.0)), Color32::from_rgba_unmultiplied(20, 8, 2, 110), 4.0);
        wood_frame(&mut sh, rect, PARCHMENT_BG);
        let sky = Rect::from_min_size(Pos2::new(rect.left() + 9.0, rect.top() + 9.0), Vec2::new(40.0, rect.height() - 18.0));
        sh.rect(sky.expand(1.0), WOOD_OUTLINE);
        paint_sky_scene(&mut sh, sky, &now, season, time);
        let p = ui.painter();
        sh.paint(p);

        let tx = sky.right() + 8.0;
        let line1 = format!("{} {}{}", season.label(), now.day, tr("日", "日", ""));
        let f1 = FontId::new(15.0, FontFamily::Proportional);
        p.text(Pos2::new(tx, rect.top() + 18.0), Align2::LEFT_CENTER, &line1, f1.clone(), INK_PRIMARY);
        p.text(Pos2::new(tx + 0.9, rect.top() + 18.0), Align2::LEFT_CENTER, &line1, f1, INK_PRIMARY);
        let line2 = format!("{}  {:02}:{:02}", now.weekday_label(), now.hour, now.minute);
        p.text(
            Pos2::new(tx, rect.bottom() - 16.0),
            Align2::LEFT_CENTER,
            line2,
            FontId::new(12.5, FontFamily::Proportional),
            INK_MUTED,
        );
    }
    resp.on_hover_text(format!(
        "{}-{:02}-{:02}  {:02}:{:02}",
        now.year, now.month, now.day, now.hour, now.minute
    ));
    rect
}

fn paint_sky_scene(sh: &mut PixelShapes, r: Rect, now: &crate::seasons::LocalStamp, season: crate::seasons::Season, time: f32) {
    use crate::seasons::Season;
    let hf = now.hour_f();
    let night = !(5.0..20.0).contains(&hf);
    let (top, bot) = if night {
        (Color32::from_rgb(30, 34, 80), Color32::from_rgb(58, 62, 124))
    } else if hf < 7.0 {
        (Color32::from_rgb(150, 168, 220), Color32::from_rgb(246, 188, 132))
    } else if hf < 17.0 {
        (Color32::from_rgb(98, 164, 220), Color32::from_rgb(168, 214, 242))
    } else {
        (Color32::from_rgb(118, 94, 160), Color32::from_rgb(234, 136, 92))
    };
    let ground_h = 7.0;
    let sky_h = r.height() - ground_h;
    sh.rect(Rect::from_min_size(r.min, Vec2::new(r.width(), (sky_h * 0.5).ceil())), top);
    sh.rect(
        Rect::from_min_max(Pos2::new(r.left(), r.top() + (sky_h * 0.5).floor()), Pos2::new(r.right(), r.top() + sky_h)),
        bot,
    );

    // Sun arcs across the window by daylight hour; moon & twinkling stars at night.
    if (6.0..19.0).contains(&hf) {
        let frac = (hf - 6.0) / 13.0;
        let x = (r.left() + 3.0 + frac * (r.width() - 12.0)).floor();
        let y = (r.top() + sky_h - 9.0 - (frac * std::f32::consts::PI).sin() * (sky_h - 13.0)).floor();
        sh.xywh(x, y, 6.0, 6.0, GOLD_COIN);
        sh.xywh(x + 1.0, y + 1.0, 4.0, 4.0, GOLD_HI);
        sh.xywh(x + 2.0, y - 2.0, 2.0, 1.0, GOLD_HI);
        sh.xywh(x + 2.0, y + 7.0, 2.0, 1.0, GOLD_HI);
        sh.xywh(x - 2.0, y + 2.0, 1.0, 2.0, GOLD_HI);
        sh.xywh(x + 7.0, y + 2.0, 1.0, 2.0, GOLD_HI);
    } else {
        let (mx, my) = (r.right() - 13.0, r.top() + 4.0);
        notched_fill(sh, Rect::from_min_size(Pos2::new(mx, my), Vec2::splat(7.0)), Color32::from_rgb(246, 238, 196), 1.0);
        sh.xywh(mx + 3.0, my, 4.0, 5.0, top);
        for i in 0..5u32 {
            let h = hash32(i + 77);
            if ((time * 1.7 + i as f32 * 1.3).sin()) > -0.2 {
                let sx = r.left() + 2.0 + (h % 24) as f32;
                let sy = r.top() + 2.0 + ((h >> 5) % 14) as f32;
                sh.xywh(sx, sy, 1.0, 1.0, SNOW_WHITE);
            }
        }
    }

    // Seasonal ground strip
    let g = Rect::from_min_max(Pos2::new(r.left(), r.bottom() - ground_h), r.max);
    let (g_top, g_body) = match season {
        Season::Spring => (JUNIMO_HI, JUNIMO_GREEN),
        Season::Summer => (Color32::from_rgb(96, 184, 64), JUNIMO_LO),
        Season::Fall => (Color32::from_rgb(220, 150, 62), Color32::from_rgb(166, 104, 44)),
        Season::Winter => (SNOW_WHITE, SNOW_SHADE),
    };
    sh.rect(g, g_body);
    sh.rect(Rect::from_min_size(g.min, Vec2::new(g.width(), 2.0)), g_top);
    for i in 0..4u32 {
        let x = g.left() + 3.0 + i as f32 * 10.0;
        let c = match season {
            Season::Spring => if i % 2 == 0 { BLOSSOM_PINK } else { GOLD_HI },
            Season::Summer => if i % 2 == 0 { GOLD_HI } else { BERRY_HI },
            Season::Fall => if i % 2 == 0 { AUTUMN_RED } else { GOLD_COIN },
            Season::Winter => ICE_BLUE,
        };
        sh.xywh(x, g.top() + 3.0 + (i % 2) as f32 * 2.0, 2.0, 1.0, c);
    }

    // Seasonal particles (wrap inside the sky area)
    let w = r.width() - 2.0;
    let span_h = sky_h - 1.0;
    for i in 0..6u32 {
        let fi = i as f32;
        match season {
            Season::Winter => {
                let y = r.top() + (time * (5.0 + (i % 3) as f32 * 2.0) + fi * 9.3).rem_euclid(span_h);
                let x = r.left() + (fi * 6.7 + (time * 0.9 + fi).sin() * 2.0).rem_euclid(w);
                let sz = if i % 2 == 0 { 2.0 } else { 1.0 };
                sh.xywh(x.floor(), y.floor(), sz, sz, SNOW_WHITE);
            }
            Season::Spring => {
                let y = r.top() + (time * 4.0 + fi * 7.1).rem_euclid(span_h);
                let x = r.left() + (time * 5.0 + fi * 8.3).rem_euclid(w);
                sh.xywh(x.floor(), y.floor(), 2.0, 1.0, if i % 2 == 0 { BLOSSOM_PINK } else { SNOW_WHITE });
            }
            Season::Fall => {
                let y = r.top() + (time * 3.0 + fi * 8.9).rem_euclid(span_h - 1.0);
                let x = r.left() + (fi * 7.3 + (time * 1.4 + fi).sin() * 3.0).rem_euclid(w - 1.0);
                sh.xywh(x.floor(), y.floor(), 2.0, 2.0, if i % 2 == 0 { AUTUMN_ORANGE } else { AUTUMN_RED });
            }
            Season::Summer => {
                if night {
                    if (time * 2.6 + fi * 1.9).sin() > 0.2 {
                        let h = hash32(i + 501);
                        let x = r.left() + 2.0 + (h % 34) as f32 + (time + fi).sin() * 1.5;
                        let y = r.top() + 6.0 + ((h >> 6) % 16) as f32 + (time * 0.7 + fi).cos() * 1.5;
                        sh.xywh(x.floor(), y.floor(), 1.0, 1.0, GOLD_HI);
                    }
                } else if i == 0 {
                    // A lone white butterfly fluttering across
                    let x = r.left() + 2.0 + (time * 4.0).rem_euclid(w - 6.0);
                    let y = r.top() + sky_h * 0.55 + (time * 2.2).sin() * 3.0;
                    let open = ((time * 7.0) as i32) % 2 == 0;
                    let ww = if open { 2.0 } else { 1.0 };
                    sh.xywh(x.floor() - ww, y.floor(), ww, 2.0, SNOW_WHITE);
                    sh.xywh(x.floor() + 1.0, y.floor(), ww, 2.0, SNOW_WHITE);
                    sh.xywh(x.floor(), y.floor(), 1.0, 2.0, WOOD_OUTLINE);
                }
            }
        }
    }
}

/// Seasonal mini farm plot for the sidebar footer: tilled soil, crops by season,
/// fence posts, and a little wandering Junimo that changes color every lap.
pub fn sidebar_garden_strip(ui: &mut Ui, width: f32) {
    use crate::pixel_icons::paint_pixel_icon_at;
    use crate::seasons::Season;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let season = crate::seasons::current_season();
    let time = ui.ctx().input(|i| i.time) as f32;
    let mut sh = PixelShapes::new();

    let soil = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 12.0), rect.max);
    pixel_box(&mut sh, soil, SOIL_MID, WOOD_OUTLINE, 2.0, 2.0);
    for row in [4.0, 7.0] {
        let mut x = soil.left() + 4.0 + if row > 5.0 { 3.0 } else { 0.0 };
        while x < soil.right() - 8.0 {
            sh.xywh(x, soil.top() + row, 5.0, 1.0, SOIL_DARK);
            x += 8.0;
        }
    }
    if season == Season::Winter {
        sh.rect(
            Rect::from_min_max(Pos2::new(soil.left() + 2.0, soil.top() - 1.0), Pos2::new(soil.right() - 2.0, soil.top() + 3.0)),
            SNOW_WHITE,
        );
        sh.rect(
            Rect::from_min_max(Pos2::new(soil.left() + 2.0, soil.top() + 3.0), Pos2::new(soil.right() - 2.0, soil.top() + 4.0)),
            SNOW_SHADE,
        );
    }
    // Fence posts at both ends
    for x in [rect.left() + 1.0, rect.right() - 8.0] {
        let post = Rect::from_min_size(Pos2::new(x, rect.top() + 8.0), Vec2::new(7.0, 20.0));
        pixel_box(&mut sh, post, WOOD_MID, WOOD_OUTLINE, 1.5, 2.0);
        sh.xywh(post.left() + 1.5, post.top() + 1.5, 2.0, post.height() - 3.0, WOOD_LIGHT);
        if season == Season::Winter {
            sh.xywh(post.left() - 1.0, post.top() - 2.0, 9.0, 3.0, SNOW_WHITE);
        }
    }
    let p = ui.painter();
    sh.paint(p);

    // Crops (1.5px-per-pixel sprites, 15px tall) planted along the bed
    let px = 1.5;
    let mut cx = rect.left() + 13.0;
    let mut k = 0u32;
    let crop_y = soil.top() - 13.0;
    while cx < rect.right() - 24.0 {
        match season {
            Season::Spring => {
                let icon = if k % 3 == 1 { PixelIcon::Blossom } else { PixelIcon::Parsnip };
                paint_pixel_icon_at(p, icon, Pos2::new(cx, crop_y), px);
            }
            Season::Fall => {
                paint_pixel_icon_at(p, PixelIcon::Pumpkin, Pos2::new(cx, crop_y + 3.0), px);
            }
            Season::Summer => {
                let mut c = PixelShapes::new();
                let base_y = soil.top() + 1.0;
                c.xywh(cx + 6.0, base_y - 13.0, 2.0, 13.0, JUNIMO_GREEN);
                c.xywh(cx + 3.0, base_y - 7.0, 3.0, 2.0, JUNIMO_HI);
                c.xywh(cx + 8.0, base_y - 9.0, 3.0, 2.0, JUNIMO_HI);
                if k.is_multiple_of(2) {
                    // Sunflower
                    c.xywh(cx + 3.0, base_y - 18.0, 8.0, 6.0, GOLD_COIN);
                    c.xywh(cx + 4.0, base_y - 17.0, 6.0, 4.0, GOLD_HI);
                    c.xywh(cx + 5.0, base_y - 16.0, 4.0, 2.0, WOOD_SHADOW);
                } else {
                    // Tomato vine
                    c.xywh(cx + 2.0, base_y - 12.0, 4.0, 4.0, BERRY_WARN);
                    c.xywh(cx + 2.0, base_y - 12.0, 1.0, 1.0, BERRY_HI);
                    c.xywh(cx + 9.0, base_y - 6.0, 3.0, 3.0, BERRY_WARN);
                }
                c.paint(p);
            }
            Season::Winter => {
                let mut c = PixelShapes::new();
                let base_y = soil.top();
                if k % 3 == 1 {
                    // Snowman
                    notched_fill(&mut c, Rect::from_min_size(Pos2::new(cx + 2.0, base_y - 9.0), Vec2::new(10.0, 9.0)), SNOW_WHITE, 2.0);
                    notched_fill(&mut c, Rect::from_min_size(Pos2::new(cx + 4.0, base_y - 15.0), Vec2::new(6.0, 6.0)), SNOW_WHITE, 1.0);
                    c.xywh(cx + 5.0, base_y - 13.0, 1.0, 1.0, INK_PRIMARY);
                    c.xywh(cx + 8.0, base_y - 13.0, 1.0, 1.0, INK_PRIMARY);
                    c.xywh(cx + 9.0, base_y - 12.0, 2.0, 1.0, AUTUMN_ORANGE);
                    c.xywh(cx + 4.0, base_y - 10.0, 6.0, 1.0, BERRY_WARN);
                } else {
                    // Holly bush with berries
                    notched_fill(&mut c, Rect::from_min_size(Pos2::new(cx + 2.0, base_y - 8.0), Vec2::new(10.0, 8.0)), JUNIMO_LO, 2.0);
                    c.xywh(cx + 4.0, base_y - 7.0, 3.0, 2.0, JUNIMO_GREEN);
                    c.xywh(cx + 8.0, base_y - 6.0, 2.0, 2.0, BERRY_WARN);
                    c.xywh(cx + 5.0, base_y - 4.0, 2.0, 2.0, BERRY_WARN);
                    c.xywh(cx + 3.0, base_y - 9.0, 8.0, 2.0, SNOW_WHITE);
                }
                c.paint(p);
            }
        }
        cx += 22.0;
        k += 1;
    }

    // Wandering Junimo
    let track = (width - 30.0).max(20.0);
    let dist = time * 9.0;
    let lap = (dist / track) as u32;
    let jx = (rect.left() + 12.0 + dist.rem_euclid(track)).floor();
    let hop = ((time * 6.0).sin().abs() * 3.0).floor();
    let jy = soil.top() - 9.0 - hop;
    let colors = [
        JUNIMO_GREEN,
        GOLD_COIN,
        BLOSSOM_PINK,
        Color32::from_rgb(98, 166, 226),
        Color32::from_rgb(168, 84, 198),
    ];
    let body = colors[(lap % colors.len() as u32) as usize];
    let mut j = PixelShapes::new();
    j.xywh(jx + 3.0, jy - 4.0, 1.0, 3.0, WOOD_OUTLINE);
    j.xywh(jx + 4.0, jy - 4.0, 2.0, 1.0, JUNIMO_HI);
    notched_fill(&mut j, Rect::from_min_size(Pos2::new(jx - 1.0, jy - 1.0), Vec2::new(10.0, 9.0)), WOOD_OUTLINE, 2.0);
    notched_fill(&mut j, Rect::from_min_size(Pos2::new(jx, jy), Vec2::new(8.0, 7.0)), body, 1.0);
    j.xywh(jx + 1.0, jy + 1.0, 2.0, 1.0, mix(body, Color32::WHITE, 0.45));
    if ((time * 10.0) as i32) % 40 != 0 {
        j.xywh(jx + 2.0, jy + 3.0, 1.0, 2.0, WOOD_OUTLINE);
        j.xywh(jx + 5.0, jy + 3.0, 1.0, 2.0, WOOD_OUTLINE);
    }
    j.paint(p);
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

#[cfg(test)]
mod contrast_tests {
    use super::*;

    fn rel_luminance(c: Color32) -> f64 {
        let ch = |v: u8| {
            let s = v as f64 / 255.0;
            if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(c.r()) + 0.7152 * ch(c.g()) + 0.0722 * ch(c.b())
    }

    fn contrast_ratio(a: Color32, b: Color32) -> f64 {
        let (la, lb) = (rel_luminance(a), rel_luminance(b));
        let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn pixel_timing_slider_uses_high_contrast_legible_palette() {
        // Text contrast, plus non-text contrast for the rail, focus, thumb and grip.
        assert!(contrast_ratio(INK_PRIMARY, PARCHMENT_BG) >= 4.5);
        assert!(contrast_ratio(PARCHMENT_HI, WOOD_BAR_BG) >= 4.5);
        assert!(contrast_ratio(WOOD_OUTLINE, PARCHMENT_BG) >= 3.0);
        assert!(contrast_ratio(GOLD_COIN, WOOD_BAR_BG) >= 3.0);
        assert!(contrast_ratio(WOOD_BAR_BG, PARCHMENT_HI) >= 3.0);
        assert!(contrast_ratio(WOOD_BAR_BG, GOLD_HI) >= 3.0);
    }

    fn timing_frame(
        ctx: &egui::Context,
        width: f32,
        value: &mut f32,
        enabled: bool,
        events: Vec<egui::Event>,
    ) -> Response {
        let mut response = None;
        let output = ctx.run(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 240.0))),
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    response = Some(pixel_timing_slider(
                        ui,
                        "Fine tune the recording duration:",
                        "Recording duration",
                        value,
                        1.0..=15.0,
                        0.5,
                        " seconds",
                        enabled,
                    ));
                });
            },
        );
        // Even at a narrow width, the painter (including the numeric badge) is clipped.
        for clipped in &output.shapes {
            assert!(clipped.clip_rect.right() <= width);
        }
        response.expect("timing slider rendered")
    }

    fn primary_button(pos: Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    fn slider_key(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }
    }

    #[test]
    fn pixel_timing_slider_handles_click_drag_and_keyboard_in_narrow_layout() {
        let ctx = egui::Context::default();
        let mut value = 5.5;
        let frame = timing_frame(&ctx, 126.0, &mut value, true, vec![]);
        let hit = frame.rect;
        assert!(hit.right() <= 126.0);
        assert_eq!(hit.height(), 30.0);
        let left = Pos2::new(hit.left() + 5.0, hit.center().y);
        let right = Pos2::new(hit.right() - 5.0, hit.center().y);
        assert!(timing_frame(
            &ctx, 126.0, &mut value, true,
            vec![egui::Event::PointerMoved(left), primary_button(left, true), primary_button(left, false)],
        ).changed());
        assert_eq!(value, 1.0);
        timing_frame(&ctx, 126.0, &mut value, true, vec![primary_button(left, true)]);
        let dragging = timing_frame(&ctx, 126.0, &mut value, true, vec![egui::Event::PointerMoved(right)]);
        assert!(dragging.dragged_by(egui::PointerButton::Primary));
        assert_eq!(value, 15.0);
        let stopped = timing_frame(&ctx, 126.0, &mut value, true, vec![primary_button(right, false)]);
        assert!(stopped.drag_stopped_by(egui::PointerButton::Primary));
        assert!(stopped.has_focus());
        timing_frame(&ctx, 126.0, &mut value, true, vec![slider_key(egui::Key::Home)]);
        assert_eq!(value, 1.0);
        let keyboard = timing_frame(&ctx, 126.0, &mut value, true, vec![slider_key(egui::Key::ArrowRight)]);
        assert!(keyboard.changed());
        assert_eq!(value, 1.5);
        timing_frame(&ctx, 126.0, &mut value, true, vec![slider_key(egui::Key::End)]);
        assert_eq!(value, 15.0);
    }

    #[test]
    fn pixel_timing_slider_is_inactive_during_recording() {
        let ctx = egui::Context::default();
        let mut value = 5.5;
        let hit = timing_frame(&ctx, 300.0, &mut value, false, vec![]).rect;
        let right = Pos2::new(hit.right() - 5.0, hit.center().y);
        let disabled = timing_frame(
            &ctx, 300.0, &mut value, false,
            vec![egui::Event::PointerMoved(right), primary_button(right, true),
                 primary_button(right, false), slider_key(egui::Key::End)],
        );
        assert!(!disabled.changed());
        assert!(!disabled.has_focus());
        assert_eq!(value, 5.5);
    }

    #[test]
    fn wcag_aa_light_badges_and_gold_buttons() {
        assert!(contrast_ratio(JUNIMO_LO, JUNIMO_SOFT) >= 4.5);
        assert!(contrast_ratio(BERRY_LO, BERRY_SOFT) >= 4.5);
        assert!(contrast_ratio(INK_PRIMARY, GOLD_COIN) >= 4.5);
        assert!(contrast_ratio(Color32::WHITE, JUNIMO_BTN_GREEN) >= 4.5);
        assert!(contrast_ratio(Color32::WHITE, JUNIMO_BTN_HI) >= 4.5);
        assert_eq!(accessible_fg_for_bg(JUNIMO_SOFT, JUNIMO_GREEN), JUNIMO_LO);
        assert_eq!(accessible_fg_for_bg(BERRY_SOFT, BERRY_WARN), BERRY_LO);
        assert_eq!(accessible_fg_for_bg(GOLD_COIN, Color32::WHITE), INK_PRIMARY);
    }
}


/// Redesigned recessed pixel quick-search bar for the top-left sidebar.
pub fn sidebar_quick_search_bar(ui: &mut Ui, shortcut_text: &str) -> Response {
    let desired = Vec2::new(ui.available_width(), 34.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let hovered = response.hovered();
        let pressed = response.is_pointer_button_down_on();
        let fill = if pressed {
            Color32::from_rgb(64, 30, 14)
        } else if hovered {
            Color32::from_rgb(82, 40, 20)
        } else {
            Color32::from_rgb(70, 33, 16)
        };
        let border = if hovered { GOLD_COIN } else { Color32::from_rgb(42, 18, 8) };
        let mut sh = PixelShapes::new();
        pixel_box(&mut sh, rect, fill, border, 2.0, 2.0);
        let inner = rect.shrink(2.0);
        // Subtle recessed inner top shadow
        sh.rect(
            Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.top() + 2.0)),
            Color32::from_rgba_unmultiplied(18, 6, 2, 120),
        );
        // Crisp pixel magnifying glass icon on the left
        let cx = (rect.left() + 14.0).floor();
        let cy = (rect.center().y - 1.0).floor();
        let ic = if hovered { GOLD_HI } else { PARCHMENT_HI };
        sh.xywh(cx - 4.0, cy - 5.0, 6.0, 2.0, ic);
        sh.xywh(cx - 4.0, cy + 1.0, 6.0, 2.0, ic);
        sh.xywh(cx - 6.0, cy - 3.0, 2.0, 4.0, ic);
        sh.xywh(cx + 2.0, cy - 3.0, 2.0, 4.0, ic);
        sh.xywh(cx + 2.0, cy + 2.0, 2.0, 2.0, ic);
        sh.xywh(cx + 4.0, cy + 4.0, 2.0, 2.0, ic);

        // Right-aligned keycap badge
        let p = ui.painter();
        let kf = FontId::new(10.5, FontFamily::Monospace);
        let kgal = p.layout_no_wrap(shortcut_text.to_string(), kf, if hovered { INK_PRIMARY } else { PARCHMENT_HI });
        let kw = (kgal.size().x + 10.0).max(26.0);
        let kh = 18.0;
        let krect = Rect::from_min_size(
            Pos2::new(rect.right() - kw - 7.0, rect.center().y - kh * 0.5),
            Vec2::new(kw, kh),
        );
        let kfill = if hovered { GOLD_COIN } else { Color32::from_rgb(98, 52, 26) };
        let kborder = if hovered { GOLD_LO } else { WOOD_OUTLINE };
        pixel_box(&mut sh, krect, kfill, kborder, 1.0, 1.0);
        sh.paint(p);

        let placeholder = crate::i18n::localize_str("快速搜索…");
        p.text(
            Pos2::new(rect.left() + 26.0, rect.center().y),
            Align2::LEFT_CENTER,
            placeholder.as_ref(),
            FontId::new(12.5, FontFamily::Proportional),
            if hovered { PARCHMENT_HI } else { PARCHMENT_DIM },
        );
        p.galley(
            Pos2::new(krect.center().x - kgal.size().x * 0.5, krect.center().y - kgal.size().y * 0.5),
            kgal,
            Color32::WHITE,
        );
    }
    response
}

/// Custom-designed pixel-art shortcut keycap floating cleanly to the RIGHT of a sidebar tab
/// (replaces ugly default OS/egui cursor tooltips).
pub fn paint_custom_shortcut_badge_right(ctx: &egui::Context, anchor_rect: Rect, shortcut_text: &str) {
    let pos = Pos2::new(anchor_rect.right() + 10.0, anchor_rect.center().y);
    egui::Area::new(egui::Id::new(("custom_tab_shortcut", anchor_rect.top().round() as i32)))
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(Pos2::new(pos.x, pos.y - 14.0))
        .show(ctx, |ui| {
            let font = FontId::new(12.0, FontFamily::Monospace);
            let galley = ui.painter().layout_no_wrap(shortcut_text.to_string(), font, GOLD_HI);
            let box_w = (galley.size().x + 18.0).max(40.0);
            let box_h = 28.0;
            let (rect, _) = ui.allocate_exact_size(Vec2::new(box_w + 6.0, box_h), Sense::hover());
            let p = ui.painter();
            let body = Rect::from_min_size(Pos2::new(rect.left() + 6.0, rect.top()), Vec2::new(box_w, box_h));
            let mut sh = PixelShapes::new();
            // Drop shadow
            notched_fill(&mut sh, body.translate(Vec2::new(2.0, 2.0)), Color32::from_rgba_unmultiplied(15, 6, 2, 130), 2.0);
            // Outer dark-wood pixel keycap frame with gold rim
            pixel_box(&mut sh, body, Color32::from_rgb(56, 28, 14), GOLD_COIN, 2.0, 2.0);
            let inner = body.shrink(2.0);
            sh.rect(
                Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.top() + 2.0)),
                Color32::from_rgb(92, 48, 24),
            );
            sh.rect(
                Rect::from_min_max(Pos2::new(inner.left(), inner.bottom() - 2.0), inner.max),
                Color32::from_rgb(36, 16, 7),
            );
            // Left-pointing pixel triangle pointer connecting to the tab
            let cy = body.center().y.floor();
            sh.xywh(body.left() - 2.0, cy - 4.0, 2.0, 8.0, GOLD_COIN);
            sh.xywh(body.left() - 4.0, cy - 2.0, 2.0, 4.0, GOLD_COIN);
            sh.xywh(body.left() - 2.0, cy - 2.0, 2.0, 4.0, Color32::from_rgb(56, 28, 14));
            sh.paint(p);

            p.galley(
                Pos2::new(body.center().x - galley.size().x * 0.5, body.center().y - galley.size().y * 0.5),
                galley,
                GOLD_HI,
            );
        });
}
