//! Keep the picker stationary while both greeting layers share one reserved slot.
use super::*;

const PERIOD: f32 = 2.2;
const FADE: f32 = 0.32;

fn greeting(lang: AppLang) -> &'static str {
    match lang {
        AppLang::ZhHans => "简体中文 · 欢迎使用祝尼魔盒子",
        AppLang::ZhHant => "繁體中文 · 歡迎使用祝尼魔盒子",
        AppLang::En => "English · Welcome to JunimoBOX",
        AppLang::Fr => "Français · Bienvenue sur JunimoBOX",
        AppLang::Ru => "Русский · Добро пожаловать в JunimoBOX",
        AppLang::Es => "Español · Bienvenido a JunimoBOX",
        AppLang::Ja => "日本語 · JunimoBOX へようこそ",
        AppLang::Ko => "한국어 · JunimoBOX에 오신 것을 환영합니다",
        AppLang::De => "Deutsch · Willkommen bei JunimoBOX",
        AppLang::PtBr => "Português · Bem-vindo ao JunimoBOX",
    }
}

fn layers(
    time: f32,
    choice: Option<AppLang>,
    current: AppLang,
    motion: bool,
) -> [(AppLang, f32); 2] {
    if choice.is_some() || !motion {
        return [(choice.unwrap_or(current), 1.0), (current, 0.0)];
    }
    let langs = AppLang::all();
    let time = time.max(0.0);
    let i = ((time / PERIOD).floor() as usize) % langs.len();
    let u = ((time % PERIOD - (PERIOD - FADE)) / FADE).clamp(0.0, 1.0);
    let mix = u * u * (3.0 - 2.0 * u);
    [(langs[i], 1.0 - mix), (langs[(i + 1) % langs.len()], mix)]
}

pub(super) fn banner(ui: &mut egui::Ui, time: f32, choice: Option<AppLang>) -> bool {
    let current = i18n::active_lang();
    let label = format!("{} ({})", t("选择语言", "Language"), current.label());
    let mut clicked = false;
    stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
        let available = ui.available_width();
        let picker = (ui
            .painter()
            .layout_no_wrap(label.clone(), FontId::proportional(13.5), INK_PRIMARY)
            .size()
            .x
            + 24.0)
            .ceil()
            .min(available);
        let remaining = available - picker - ui.spacing().item_spacing.x;
        let stacked = remaining < 270.0;
        let width = if stacked { available } else { remaining };
        let text_width = (width - 34.0).max(1.0);
        let layout = |lang| {
            ui.painter().layout(
                greeting(lang).into(),
                FontId::proportional(13.0),
                INK_PRIMARY,
                text_width,
            )
        };
        // egui caches galleys. Reserve the tallest translation even while
        // only one is visible, including wrapping in small windows.
        let height = AppLang::all()
            .into_iter()
            .map(|l| layout(l).size().y)
            .fold(28.0, f32::max)
            .ceil();
        let frames = layers(time, choice, current, ui.style().animation_time > 0.0);
        let content = |ui: &mut egui::Ui| {
            let (slot, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
            for (lang, weight) in frames {
                if weight <= 0.0 {
                    continue;
                }
                let mut painter = ui.painter_at(slot);
                painter.multiply_opacity(weight);
                let flag = Rect::from_center_size(
                    Pos2::new(slot.left() + 12.0, slot.center().y),
                    Vec2::new(24.0, 16.0),
                );
                paint_pixel_flag(&painter, flag, lang);
                let text = painter.layout(
                    greeting(lang).into(),
                    FontId::proportional(13.0),
                    INK_PRIMARY,
                    text_width,
                );
                painter.galley(
                    Pos2::new(slot.left() + 34.0, slot.center().y - text.size().y * 0.5),
                    text,
                    INK_PRIMARY,
                );
            }
        };
        let mut choose = |ui: &mut egui::Ui| {
            clicked = pixel_button_sized(ui, &label, PixelBtnStyle::Gold, Vec2::new(picker, 28.0))
                .on_hover_text(&label)
                .clicked();
        };
        if stacked {
            content(ui);
            choose(ui);
        } else {
            ui.horizontal(|ui| {
                content(ui);
                choose(ui);
            });
        }
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rotation_blends_across_wrap_and_freezes_even_on_default() {
        let current = AppLang::En;
        let langs = AppLang::all();
        for i in 0..langs.len() {
            let boundary = PERIOD * (i + 1) as f32;
            let pair = layers(boundary - FADE / 2.0, None, current, true);
            assert_eq!(
                (pair[0].0, pair[1].0),
                (langs[i], langs[(i + 1) % langs.len()])
            );
            assert!((pair[0].1 - 0.5).abs() < 0.001 && (pair[0].1 + pair[1].1 - 1.0).abs() < 0.001);
            assert_eq!(
                layers(boundary + 0.001, None, current, true)[0],
                (pair[1].0, 1.0)
            );
            assert_eq!(
                layers(boundary, Some(current), current, true)[0],
                (current, 1.0)
            );
            assert_eq!(
                layers(boundary, Some(AppLang::Fr), current, true)[0],
                (AppLang::Fr, 1.0)
            );
            assert_eq!(layers(boundary, None, current, false)[0], (current, 1.0));
        }
    }

    #[test]
    fn choice_lives_through_back_but_not_a_new_wizard() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx));
        app.open_onboarding();
        app.onboarding_language = Some(i18n::active_lang());
        app.ob_go(1);
        app.ob_go(0);
        assert_eq!(app.onboarding_language, Some(i18n::active_lang()));
        app.open_onboarding();
        assert!(app.onboarding_language.is_none());
    }

    #[test]
    fn banner_bounds_do_not_jump_in_narrow_or_wide_windows() {
        let ctx = egui::Context::default();
        for width in [245.0, 800.0] {
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width, 300.0));
            let mut expected = None;
            for i in 0..10 {
                for dt in [0.1, PERIOD - FADE / 2.0] {
                    let mut bounds = Rect::NOTHING;
                    let output = ctx.run(
                        egui::RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |ctx| {
                            egui::CentralPanel::default().show(ctx, |ui| {
                                banner(ui, i as f32 * PERIOD + dt, None);
                                bounds = ui.min_rect();
                            });
                        },
                    );
                    assert!(screen.contains_rect(bounds));
                    assert_eq!(*expected.get_or_insert(bounds), bounds);
                    let mut count = 0;
                    for shape in output.shapes {
                        if let Shape::Text(text) = shape.shape {
                            if AppLang::all()
                                .iter()
                                .any(|l| greeting(*l) == text.galley.text())
                            {
                                count += 1;
                                assert!(
                                    shape
                                        .clip_rect
                                        .expand(2.0)
                                        .contains_rect(text.visual_bounding_rect()),
                                    "clipped {}",
                                    text.galley.text()
                                );
                            }
                        }
                    }
                    assert_eq!(count, if dt < 1.0 { 1 } else { 2 });
                }
            }
        }
    }
}
