//! Local QR rendering for the exact share code shown in co-op.
use egui::{Color32, Pos2, Rect, Sense, Ui, Vec2};
use qrcode::{EcLevel, QrCode};

const QUIET_MODULES: usize = 4;
const MAX_SIDE: f32 = 192.0;

fn encode(room_code: &str) -> Option<QrCode> {
    if room_code.is_empty() {
        return None;
    }
    QrCode::with_error_correction_level(room_code.as_bytes(), EcLevel::M).ok()
}

fn module_size(available: f32, pixels_per_point: f32, modules: usize) -> Option<f32> {
    if available.is_nan() || !pixels_per_point.is_finite() || pixels_per_point <= 0.0 {
        return None;
    }
    // Reserve one device pixel for snapping the square's origin forward.
    let total_pixels = (available.min(MAX_SIDE) * pixels_per_point).floor() - 1.0;
    let module_pixels = (total_pixels / modules as f32).floor();
    (module_pixels >= 1.0).then_some(module_pixels / pixels_per_point)
}

pub(super) fn render_room_code(ui: &mut Ui, room_code: &str) {
    let Some(code) = encode(room_code) else { return };
    let pixels_per_point = ui.pixels_per_point();
    let total = code.width() + QUIET_MODULES * 2;
    let Some(module) = module_size(ui.available_width(), pixels_per_point, total) else { return };
    let side = total as f32 * module;
    let (allocation, _) = ui.allocate_exact_size(Vec2::splat(side + 1.0 / pixels_per_point), Sense::hover());
    if !ui.is_rect_visible(allocation) {
        return;
    }

    let snap = |coord: f32| (coord * pixels_per_point).ceil() / pixels_per_point;
    let origin = Pos2::new(snap(allocation.min.x), snap(allocation.min.y));
    let painter = ui.painter();
    painter.rect_filled(Rect::from_min_size(origin, Vec2::splat(side)), 0.0, Color32::WHITE);
    let point = |x, y| origin + Vec2::new(
        (x + QUIET_MODULES) as f32 * module,
        (y + QUIET_MODULES) as f32 * module,
    );
    // Group adjacent dark modules in each row. Every edge is aligned to a
    // physical pixel and the white four-module margin never gets rounded.
    for y in 0..code.width() {
        let mut start = None;
        for x in 0..=code.width() {
            let dark = x < code.width() && code[(x, y)] == qrcode::Color::Dark;
            if dark {
                start.get_or_insert(x);
            } else if let Some(left) = start.take() {
                painter.rect_filled(
                    Rect::from_min_max(point(left, y), point(x, y + 1)),
                    0.0,
                    Color32::BLACK,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_codes_keep_the_exact_payload_and_scale_as_whole_pixels() {
        let invite = crate::p2p::candidates::fixture_invite().encode();
        let versioned = encode(&invite).unwrap();
        assert_eq!(versioned.to_colors(),
            QrCode::with_error_correction_level(invite.as_bytes(), EcLevel::M).unwrap().to_colors());
        assert!(module_size(110.0, 1.0, versioned.width() + 8).is_some());
        let sample = "JBOXLAN:MTAuMjExLjU1LjI6NDkzMjk";
        let code = encode(sample).unwrap();
        let direct = QrCode::with_error_correction_level(sample.as_bytes(), EcLevel::M).unwrap();
        assert_eq!(code.to_colors(), direct.to_colors());
        assert!(encode("").is_none());
        let total_modules = code.width() + 8;
        for factor in [1.0_f32, 1.25, 1.5, 2.0] {
            let available = 110.0;
            let module = module_size(available, factor, total_modules).unwrap();
            let physical = module * factor;
            assert!((physical - physical.round()).abs() < f32::EPSILON * 8.0);
            assert!(module * total_modules as f32 + 1.0 / factor <= available);
            assert!(module_size(16.0, factor, total_modules).is_none());
        }
    }

    #[test]
    fn painted_room_code_has_four_white_modules_and_does_not_overflow() {
        let code = "JBOXLAN:MTAuMjExLjU1LjI6NDkzMjk";
        let ctx = egui::Context::default();
        let viewport = Rect::from_min_size(Pos2::ZERO, Vec2::new(109.0, 190.0));
        let out = ctx.run(egui::RawInput {
            screen_rect: Some(viewport),
            ..Default::default()
        }, |ctx| {
            egui::CentralPanel::default().frame(egui::Frame::NONE).show(ctx, |ui| {
                render_room_code(ui, code);
            });
        });
        let mut black_bounds = Rect::NOTHING;
        let mut white_box = None;
        for shape in out.shapes {
            if let egui::Shape::Rect(rect) = shape.shape {
                if rect.fill == Color32::WHITE {
                    white_box = Some(rect.rect);
                } else if rect.fill == Color32::BLACK {
                    black_bounds = black_bounds.union(rect.rect);
                }
            }
        }
        let white = white_box.expect("white QR screen rectangle");
        assert!(viewport.contains_rect(white));
        let total_modules = encode(code).unwrap().width() + 8;
        let quiet = white.width() * 4.0 / total_modules as f32;
        assert!((black_bounds.min.x - white.min.x - quiet).abs() < 0.01);
        assert!((black_bounds.min.y - white.min.y - quiet).abs() < 0.01);
        assert!((white.max.x - black_bounds.max.x - quiet).abs() < 0.01);
        assert!((white.max.y - black_bounds.max.y - quiet).abs() < 0.01);
    }
}
