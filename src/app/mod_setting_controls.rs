//! Typed controls shared by the mod config file editor and live GMCM settings.
use super::*;
use egui::{Response, SliderClamping, TextEdit, WidgetInfo, WidgetType};
use serde_json::Number;

pub(super) mod hotkey;

const MAX_DEPTH: usize = 32;
// egui's numeric widgets use f64 internally. Above this limit neighboring
// integers may map to the same float, so those fields use exact text editing.
const EXACT_INTEGER_LIMIT: f64 = 9_007_199_254_740_991.0;

pub(super) fn gmcm_control_row(
    ui: &mut egui::Ui,
    label: &str,
    description: &str,
    control: impl FnOnce(&mut egui::Ui),
) {
    setting_row(ui, label, description, "", control);
}

fn setting_row(
    ui: &mut egui::Ui,
    label: &str,
    description: &str,
    key_path: &str,
    control: impl FnOnce(&mut egui::Ui),
) {
    let text = RichText::new(label).size(13.0).color(INK_PRIMARY);
    let label_width = ui.fonts(|fonts| {
        fonts
            .layout_no_wrap(label.to_owned(), egui::FontId::proportional(13.0), INK_PRIMARY)
            .size().x
    });
    let heading = |ui: &mut egui::Ui| {
        let response = ui.add(egui::Label::new(text).wrap());
        if !key_path.is_empty() {
            response.on_hover_text(key_path);
        }
    };
    if ui.available_width() >= 218.0 + label_width {
        ui.horizontal(|ui| {
            heading(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), control);
        });
    } else {
        heading(ui);
        control(ui);
    }
    if !description.trim().is_empty() && description.trim() != label.trim() {
        ui.add(egui::Label::new(RichText::new(description).size(11.5).color(INK_MUTED)).wrap());
    }
    ui.add_space(4.0);
}

pub(super) fn setting_switch(ui: &mut egui::Ui, label: &str, value: &mut bool) -> Response {
    let response = ui.horizontal(|ui| {
        let mut response = toggle_switch(ui, *value);
        if response.clicked() {
            *value = !*value;
            response.mark_changed();
        }
        response.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *value, label));
        let state = if *value { i18n::localize_str("开") } else { i18n::localize_str("关") };
        ui.add(egui::Label::new(RichText::new(state.as_ref()).size(12.0).color(INK_PRIMARY)).wrap());
        if response.has_focus() {
            ui.painter().rect_stroke(response.rect.expand(2.0), 1.0, Stroke::new(1.5_f32, WOOD_OUTLINE), egui::StrokeKind::Outside);
        }
        response
    }).inner;
    response
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct NumericSpec {
    bounds: Option<(f64, f64)>,
    step: Option<f64>,
    integer: bool,
}

impl NumericSpec {
    fn live(option: &crate::gmcm::GmcmOption) -> Self {
        let integer = option.kind == "int";
        let bounds = option.min.zip(option.max).filter(|&(lo, hi)| {
            lo.is_finite() && hi.is_finite() && lo < hi && (hi - lo).is_finite()
                && (!integer || (lo.fract() == 0.0 && hi.fract() == 0.0
                    && lo.abs() <= EXACT_INTEGER_LIMIT && hi.abs() <= EXACT_INTEGER_LIMIT))
        });
        let step = option.interval.filter(|step| {
            step.is_finite() && *step > 0.0 && (!integer || step.fract() == 0.0)
        }).or(integer.then_some(1.0));
        Self { bounds, step, integer }
    }

    fn from_json(integer: bool) -> Self {
        // A plain JSON value has a type, but does not declare a min/max.
        Self { bounds: None, step: integer.then_some(1.0), integer }
    }

    fn widget(self, ui: &mut egui::Ui, value: &mut f64, label: &str) -> Response {
        if let Some((lo, hi)) = self.bounds {
            ui.scope(|ui| {
                let width = ui.available_width();
                let style = ui.style_mut();
                style.spacing.slider_width = (width - 80.0).clamp(1.0, 130.0);
                style.visuals.selection.bg_fill = GOLD_COIN;
                style.visuals.widgets.inactive.bg_fill = WOOD_BAR_BG;
                style.visuals.widgets.inactive.weak_bg_fill = PARCHMENT_INPUT;
                for widget in [
                    &mut style.visuals.widgets.inactive,
                    &mut style.visuals.widgets.hovered,
                    &mut style.visuals.widgets.active,
                ] {
                    widget.bg_stroke = Stroke::new(1.5_f32, WOOD_OUTLINE);
                    widget.fg_stroke = Stroke::new(1.5_f32, INK_PRIMARY);
                    widget.corner_radius = CornerRadius::same(2);
                }
                style.visuals.widgets.hovered.weak_bg_fill = HONEY_SOFT;
                style.visuals.widgets.active.weak_bg_fill = GOLD_COIN;
                let mut slider = egui::Slider::new(value, lo..=hi)
                    .clamping(SliderClamping::Edits)
                    .trailing_fill(true)
                    .text_color(INK_PRIMARY)
                    .show_value(width >= 138.0)
                    .smart_aim(self.step.is_none());
                if let Some(step) = self.step {
                    slider = slider.step_by(step);
                }
                if self.integer {
                    slider = slider.fixed_decimals(0);
                }
                let response = ui.add(slider);
                response.widget_info(|| WidgetInfo::slider(ui.is_enabled(), *value, label));
                if width < 138.0 {
                    ui.add(egui::Label::new(value.to_string()).wrap());
                }
                response
            }).inner.on_hover_text(format!("{label} · {lo}–{hi}"))
        } else {
            let speed = self.step.unwrap_or(0.1);
            let mut input = egui::DragValue::new(value).speed(speed);
            if self.integer {
                input = input.fixed_decimals(0).range(-EXACT_INTEGER_LIMIT..=EXACT_INTEGER_LIMIT)
                    .clamp_existing_to_range(false);
            }
            ui.add(input).on_hover_text(i18n::localize_str("拖动调整，点击输入").as_ref())
        }
    }
}

pub(super) fn edit_live_number(
    ui: &mut egui::Ui,
    mod_id: &str,
    option: &crate::gmcm::GmcmOption,
    label: &str,
) -> Option<Value> {
    let original = option.value.as_ref()?.as_f64()?;
    let spec = NumericSpec::live(option);
    if !original.is_finite() || (spec.integer && original.abs() > EXACT_INTEGER_LIMIT) {
        return None;
    }
    let id = ui.make_persistent_id(("gmcm-number-drag", mod_id, &option.field_id));
    let frame = ui.ctx().cumulative_pass_nr();
    let draft = ui.data_mut(|data| data.remove_temp::<(u64, f64)>(id))
        .filter(|(last, _)| frame.saturating_sub(*last) <= 1);
    let mut value = draft.map_or(original, |(_, value)| value);
    let response = spec.widget(ui, &mut value, label);
    // The desktop UI tracks the pointer immediately; send only the committed
    // value to GMCM on release, not a save request for every pointer move.
    if response.dragged() {
        ui.data_mut(|data| data.insert_temp(id, (frame, value)));
        return None;
    }
    if !(response.changed() || (response.drag_stopped() && draft.is_some()))
        || !value.is_finite() || value == original
    {
        return None;
    }
    if spec.integer {
        Some(Value::from(value as i64))
    } else {
        Number::from_f64(value).map(Value::Number)
    }
}

/// Recognize common legacy representations without changing the JSON type or
/// spelling. Explicit GMCM choices do not use this heuristic.
#[derive(Clone, Copy, Debug, PartialEq)]
enum BooleanFormat {
    Native,
    Integer,
    Text { off: &'static str, on: &'static str, case: TokenCase },
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum TokenCase { Original, Upper, Title }

impl TokenCase {
    fn format(self, word: &str) -> String {
        match self {
            Self::Original => word.to_owned(),
            Self::Upper => word.to_ascii_uppercase(),
            Self::Title => {
                let mut word = word.to_owned();
                word[..1].make_ascii_uppercase(); // Title is used only for ASCII pairs.
                word
            }
        }
    }
}

impl BooleanFormat {
    fn read(value: &Value, key: Option<&str>) -> Option<(bool, Self)> {
        let switch_key = key.is_some_and(is_boolean_key);
        match value {
            Value::Bool(on) => Some((*on, Self::Native)),
            Value::Number(n) if switch_key && key.is_some_and(|key| !has_quantity_suffix(key)) => match n.as_u64() {
                Some(0) => Some((false, Self::Integer)),
                Some(1) => Some((true, Self::Integer)),
                _ => None,
            },
            Value::String(text) => {
                // "Mode": "On" could be an enum (e.g. On/Off/Auto).
                // Only treat those ambiguous pairs as boolean for toggle-like keys.
                let pairs = [
                    ("false", "true", false),
                    ("off", "on", true),
                    ("no", "yes", true),
                    ("disabled", "enabled", true),
                    ("0", "1", true),
                    ("关", "开", true),
                    ("关闭", "开启", true),
                    ("禁用", "启用", true),
                    ("關", "開", true),
                    ("停用", "啟用", true),
                    ("否", "是", true),
                ];
                for (off, on, requires_key) in pairs {
                    if (requires_key && !switch_key)
                        || (off == "0" && key.is_some_and(has_quantity_suffix))
                        || !(text.eq_ignore_ascii_case(off) || text.eq_ignore_ascii_case(on))
                    {
                        continue;
                    }
                    let variants: &[TokenCase] = if off.is_ascii() && off.bytes().all(|b| b.is_ascii_alphabetic()) {
                        &[TokenCase::Original, TokenCase::Upper, TokenCase::Title]
                    } else {
                        &[TokenCase::Original]
                    };
                    for &case in variants {
                        let selected = if text == &case.format(on) {
                            true
                        } else if text == &case.format(off) {
                            false
                        } else {
                            continue;
                        };
                        return Some((selected, Self::Text { off, on, case }));
                    }
                }
                None
            }
            _ => None,
        }
    }

    fn write(self, enabled: bool) -> Value {
        match self {
            Self::Native => Value::Bool(enabled),
            Self::Integer => Value::from(u64::from(enabled)),
            Self::Text { off, on, case } => Value::String(case.format(if enabled { on } else { off })),
        }
    }
}

fn is_boolean_key(key: &str) -> bool {
    let words = readable_key(key).to_ascii_lowercase();
    let mut words = words.split_whitespace();
    matches!(words.next(), Some("enable" | "enabled" | "disable" | "disabled" | "allow" | "use" | "show" | "hide" | "toggle" | "开启" | "启用" | "开关" | "啟用" | "開關"))
        || matches!(words.last(), Some("enabled" | "disabled"))
        || key.ends_with("开关") || key.ends_with("開關")
}

fn has_quantity_suffix(key: &str) -> bool {
    matches!(readable_key(key).to_ascii_lowercase().split_whitespace().last(),
        Some("amount" | "count" | "distance" | "duration" | "id" | "index" | "interval"
            | "level" | "limit" | "max" | "min" | "radius" | "range" | "speed" | "size"
            | "threshold" | "time" | "version"))
}

fn readable_key(key: &str) -> String {
    // Keep the original key for storage/hover, but turn e.g. "HarvestFruitTrees"
    // into words for both human reading and the optional text translator.
    if key.is_empty() || !key.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-')) {
        return key.to_owned();
    }
    let bytes = key.as_bytes();
    let mut out = String::new();
    for (i, &b) in bytes.iter().enumerate() {
        if matches!(b, b'_' | b'-') {
            if !out.is_empty() && !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        if i > 0 && !out.ends_with(' ') && b.is_ascii_uppercase()
            && (bytes[i - 1].is_ascii_lowercase()
                || (bytes[i - 1].is_ascii_uppercase() && bytes.get(i + 1).is_some_and(u8::is_ascii_lowercase)))
        {
            out.push(' ');
        }
        out.push(char::from(b));
    }
    let text = out.trim_end();
    if text.is_empty() { key.to_owned() } else { text.to_owned() }
}

pub(super) fn collect_config_labels(value: &Value, labels: &mut Vec<String>, depth: usize) {
    if depth >= MAX_DEPTH { return; }
    match value {
        Value::Object(map) => {
            for (key, child) in map {
                labels.push(readable_key(key));
                collect_config_labels(child, labels, depth + 1);
            }
        }
        Value::Array(list) => {
            for child in list {
                collect_config_labels(child, labels, depth + 1);
            }
        }
        _ => {}
    }
}

pub(super) fn render_config_fields(
    ui: &mut egui::Ui,
    value: &mut Value,
    translator: &mut TranslateManager,
    auto_tr: bool,
) {
    render_children(ui, value, "", translator, auto_tr, 0);
}

fn render_children(
    ui: &mut egui::Ui,
    value: &mut Value,
    path: &str,
    translator: &mut TranslateManager,
    auto_tr: bool,
    depth: usize,
) {
    match value {
        Value::Object(map) if !map.is_empty() => {
            for (key, child) in map {
                let child_path = if path.is_empty() { key.to_owned() } else { format!("{path}.{key}") };
                let readable = readable_key(key);
                let display = translator.cached_label(&readable, auto_tr).to_owned();
                ui.push_id(("key", key), |ui| {
                    render_config_value(ui, child, &display, &child_path, Some(key), translator, auto_tr, depth + 1);
                });
            }
        }
        Value::Array(list) if !list.is_empty() => {
            for (index, child) in list.iter_mut().enumerate() {
                let child_path = format!("{path}[{index}]");
                let display = format!("#{}", index + 1);
                ui.push_id(("index", index), |ui| {
                    render_config_value(ui, child, &display, &child_path, None, translator, auto_tr, depth + 1);
                });
            }
        }
        _ => {
            let label = i18n::localize_str("配置值");
            render_config_value(ui, value, &label, path, None, translator, auto_tr, depth);
        }
    }
}

fn render_config_value(
    ui: &mut egui::Ui,
    value: &mut Value,
    label: &str,
    path: &str,
    raw_key: Option<&str>,
    translator: &mut TranslateManager,
    auto_tr: bool,
    depth: usize,
) {
    if let Some((mut on, format)) = BooleanFormat::read(value, raw_key) {
        setting_row(ui, label, "", path, |ui| {
            if setting_switch(ui, label, &mut on).changed() {
                *value = format.write(on);
            }
        });
        return;
    }
    match value {
        Value::Object(map) if map.is_empty() => {
            setting_row(ui, label, "", path, |ui| { ui.weak("{}"); });
        }
        Value::Array(list) if list.is_empty() => {
            setting_row(ui, label, "", path, |ui| { ui.weak("[]"); });
        }
        Value::Object(_) | Value::Array(_) if depth < MAX_DEPTH => {
            egui::CollapsingHeader::new(label).id_salt("subgroup")
                .show(ui, |ui| render_children(ui, value, path, translator, auto_tr, depth))
                .header_response.on_hover_text(path);
        }
        Value::Object(_) | Value::Array(_) => {
            setting_row(ui, label, "", path, |ui| {
                ui.add(egui::Label::new(i18n::localize_str("请在 JSON 中编辑").as_ref()).wrap());
            });
        }
        _ => setting_row(ui, label, "", path, |ui| match value {
            Value::String(text) if crate::hotkey_mapping::config_binding(path, text)
                || ui.memory(|m| m.has_focus(ui.make_persistent_id("shortcut"))) => {
                hotkey::editor(ui, ui.make_persistent_id("shortcut"), text, None);
            }
            Value::String(text) => {
                let width = ui.available_width().clamp(1.0, 200.0);
                ui.add(TextEdit::singleline(text).desired_width(width));
            }
            Value::Number(number) => edit_json_number(ui, number, label),
            Value::Null => { ui.weak(i18n::localize_str("未填写").as_ref()); }
            _ => {}
        }),
    }
}

fn edit_json_number(ui: &mut egui::Ui, number: &mut Number, label: &str) {
    let integer = !number.is_f64();
    let Some(mut value) = number.as_f64() else { return; };
    if integer && value.abs() > EXACT_INTEGER_LIMIT {
        let id = ui.make_persistent_id("exact-integer");
        let mut draft = ui.data_mut(|data| data.remove_temp::<String>(id))
            .unwrap_or_else(|| number.to_string());
        let width = ui.available_width().clamp(1.0, 200.0);
        let response = ui.add(TextEdit::singleline(&mut draft).id(id).desired_width(width));
        if response.has_focus() {
            ui.data_mut(|data| data.insert_temp(id, draft));
        } else if response.lost_focus() {
            if let Ok(value) = draft.trim().parse::<i64>() {
                *number = Number::from(value);
            } else if let Ok(value) = draft.trim().parse::<u64>() {
                *number = Number::from(value);
            }
        }
        return;
    }
    if NumericSpec::from_json(integer).widget(ui, &mut value, label).changed() {
        if integer {
            *number = Number::from(value as i64);
        } else if let Some(updated) = Number::from_f64(value) {
            *number = updated;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{CentralPanel, Context, Event, Modifiers, PointerButton, Pos2, RawInput, Rect};
    use serde_json::json;

    fn click(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    fn draw(ctx: &Context, width: f32, events: Vec<Event>, f: impl FnOnce(&mut egui::Ui)) -> egui::FullOutput {
        let mut f = Some(f);
        ctx.run(RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(width, 440.0))),
            events, ..Default::default()
        }, |ctx| {
            CentralPanel::default().show(ctx, |ui| {
                if let Some(f) = f.take() { f(ui); }
            });
        })
    }

    #[test]
    fn recognizes_presets_without_changing_json_representation() {
        for (key, before, after) in [
            ("Feature", json!(true), json!(false)),
            ("Feature", json!("False"), json!("True")),
            ("ShowGrid", json!("OFF"), json!("ON")),
            ("AllowMusic", json!("Yes"), json!("No")),
            ("FeatureEnabled", json!("disabled"), json!("enabled")),
            ("EnableTractor", json!(0), json!(1)),
            ("RequireEnabled", json!("1"), json!("0")),
            ("游戏内开关", json!("开启"), json!("关闭")),
        ] {
            let (on, format) = BooleanFormat::read(&before, Some(key)).unwrap();
            assert_eq!(format.write(on), before, "{key}");
            assert_eq!(format.write(!on), after, "{key}");
        }
        for (key, value) in [
            ("TractorSpeed", json!(1)),
            ("UseCount", json!("1")),
            ("ShowRange", json!(1)),
            ("LightingMode", json!("On")),
            ("WindowState", json!("enabled")),
            ("IsEnabled", json!("Auto")),
            ("EnableMod", json!(1.0)),
            ("EnableMod", json!(2)),
            ("Label", json!("true story")),
        ] {
            assert_eq!(BooleanFormat::read(&value, Some(key)), None, "{key}");
        }
        assert_eq!(BooleanFormat::read(&json!(1), None), None);
    }

    #[test]
    fn renders_localized_switch_and_edits_actual_nested_config() {
        fn printed(shape: &egui::epaint::Shape, expected: &str) -> bool {
            match shape {
                egui::epaint::Shape::Text(shape) => shape.galley.text() == expected,
                egui::epaint::Shape::Vec(children) => children.iter().any(|s| printed(s, expected)),
                _ => false,
            }
        }
        let mut translator = TranslateManager::new_for_lang(i18n::AppLang::Fr);
        let mut value = json!([{"FeatureEnabled":"OFF","TractorSpeed":1}]);
        let mut switch = Rect::NOTHING;
        i18n::set_active_lang(i18n::AppLang::Fr);
        let ctx = Context::default();

        fn get_setting(value: &mut Value) -> &mut Value { value.get_mut(0).unwrap().get_mut("FeatureEnabled").unwrap() }
        let output = draw(&ctx, 270.0, vec![], |ui| {
            let current = get_setting(&mut value);
            let (mut on, _) = BooleanFormat::read(current, Some("FeatureEnabled")).unwrap();
            switch = setting_switch(ui, "Feature Enabled", &mut on).rect;
        });
        assert!(output.shapes.iter().any(|s| printed(&s.shape, "Désactivé")));
        let pos = switch.center();
        for pressed in [true, false] {
            let output = draw(&ctx, 270.0, vec![Event::PointerMoved(pos), click(pos, pressed)], |ui| {
                let current = get_setting(&mut value);
                let (mut on, format) = BooleanFormat::read(current, Some("FeatureEnabled")).unwrap();
                if setting_switch(ui, "Feature Enabled", &mut on).changed() {
                    *current = format.write(on);
                }
            });
            assert!(output.shapes.iter().any(|s| printed(&s.shape, if pressed { "Désactivé" } else { "Activé" })));
        }
        assert_eq!(value, json!([{"FeatureEnabled":"ON","TractorSpeed":1}]));
        draw(&ctx, 250.0, vec![], |ui| render_config_fields(ui, &mut value, &mut translator, false));
        assert_eq!(value, json!([{"FeatureEnabled":"ON","TractorSpeed":1}]));
        i18n::set_active_lang(i18n::AppLang::ZhHans);
    }

    #[test]
    fn collects_humanized_labels_inside_nested_arrays() {
        let mut labels = Vec::new();
        collect_config_labels(&json!({
            "HTTPServer": [{"show_grid":true,"工具":false}],
            "TractorSpeed": 1
        }), &mut labels, 0);
        assert_eq!(labels, ["HTTP Server", "show grid", "工具", "Tractor Speed"]);
    }

    #[test]
    fn bounded_live_slider_defers_write_until_pointer_release() {
        let options: crate::gmcm::GmcmModSchema = serde_json::from_value(json!({
            "modId":"Pathoschild.TractorMod", "name":"Tractor Mod",
            "options":[
                {"fieldId":"speed","name":"Tractor Speed","kind":"int","min":-5,"max":10,"interval":1,"value":0},
                {"fieldId":"distance","name":"Distance","kind":"int","min":0,"max":16,"value":1},
                {"fieldId":"unbounded","name":"Other","kind":"float","value":3.0},
                {"fieldId":"malformed","name":"Invalid bounds","kind":"int","min":9,"max":5,"value":3}
            ]
        })).unwrap();
        let speed = &options.options[0];
        let spec = NumericSpec::live(speed);
        assert_eq!(spec.bounds, Some((-5.0, 10.0)));
        assert_eq!(NumericSpec::live(&options.options[1]).bounds, Some((0.0, 16.0)));
        assert_eq!(NumericSpec::live(&options.options[2]).bounds, None);
        assert_eq!(NumericSpec::live(&options.options[3]).bounds, None);
        let ctx = Context::default();
        let mut rect = Rect::NOTHING;
        draw(&ctx, 250.0, vec![], |ui| {
            let mut value = 0.0;
            rect = spec.widget(ui, &mut value, "Tractor Speed").rect;
            assert!(rect.right() <= ui.max_rect().right() + 1.0);
            assert_eq!(value, 0.0);
        });
        let left = Pos2::new(rect.left() + 20.0, rect.center().y);
        let right = Pos2::new(rect.left() + 112.0, rect.center().y);
        let mut outcome = None;
        for (index, events) in [
            vec![Event::PointerMoved(left), click(left, true)],
            vec![Event::PointerMoved(right)],
            vec![click(right, false)],
            vec![],
        ].into_iter().enumerate() {
            let mut snapshot = speed.clone();
            if index >= 2 { snapshot.value = Some(json!(1)); } // refresh during drag
            draw(&ctx, 250.0, events, |ui| {
                outcome = edit_live_number(ui, &options.mod_id, &snapshot, &snapshot.name);
            });
            if index == 2 {
                let updated = outcome.as_ref().and_then(Value::as_i64).expect("release did not commit");
                assert!((6..=10).contains(&updated), "{updated}");
            } else {
                assert!(outcome.is_none(), "unexpected write at frame {index}: {outcome:?}");
            }
        }
    }
}
