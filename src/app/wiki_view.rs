//! Extracted view/controller submodule `wiki_view` from `src/app.rs`.

use super::*;
use crate::pixel_icons::paint_pixel_icon_at;
use crate::theme::{mix, GOLD_LO, WOOD_MID};
use egui::{Align2, Pos2, Rect};
const WIKI_BLUE: Color32 = Color32::from_rgb(64, 142, 204);

const WIKI_HEADER_TITLE: &str = "百科";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum WikiHeaderAction {
    Sources,
    Back,
    Forward,
    SwitchLanguage,
}

type WikiActionSpec = (WikiHeaderAction, &'static str, PixelBtnStyle);

pub(super) fn wiki_language_switch_visible() -> bool {
    i18n::active_lang() == AppLang::ZhHans
}

fn wiki_header_actions(lang: WikiLang, back: bool, forward: bool, can_switch_language: bool) -> Vec<WikiActionSpec> {
    use WikiHeaderAction::*;
    let mut actions = Vec::with_capacity(3);
    if back {
        actions.push((Back, "← 返回", PixelBtnStyle::Wood));
    }
    if forward {
        actions.push((Forward, "前进 →", PixelBtnStyle::Wood));
    }
    if can_switch_language && wiki_language_switch_visible() {
        actions.push((SwitchLanguage, match lang {
            WikiLang::Zh => "切至 English",
            WikiLang::En => "切至 中文",
        }, PixelBtnStyle::Gold));
    }
    actions
}

fn wiki_source_visual(source_id: &str) -> (PixelIcon, Color32, &'static str, &'static str) {
    match source_id {
        "stardew_zh" => (PixelIcon::Book, JUNIMO_GREEN, "官方中文", "官方权威中文词条与数据"),
        "stardew_en" => (PixelIcon::Book, GOLD_LO, "官方英文", "更新最快的英文原版百科"),
        "bwiki_zh" => (PixelIcon::Scroll, WIKI_BLUE, "国内镜像", "BWIKI 中文镜像，国内直连"),
        "stardew_modding" => (PixelIcon::Gear, Color32::from_rgb(122, 92, 168), "模组开发", "SMAPI、模组制作与技术文档"),
        "stardew_fandom" => (PixelIcon::Sparkle, Color32::from_rgb(186, 112, 54), "社区百科", "Fandom 社区整理与攻略"),
        "sve_wiki_gg" => (PixelIcon::Sparkle, JUNIMO_LO, "扩展模组", "Stardew Valley Expanded 专属"),
        "ridgeside_wiki_gg" => (PixelIcon::Sparkle, WIKI_BLUE, "扩展模组", "Ridgeside Village 专属"),
        _ => (PixelIcon::Book, WOOD_MID, "自定义源", "自定义 MediaWiki 百科站点"),
    }
}

#[cfg(test)]
fn render_wiki_header(
    ui: &mut egui::Ui,
    actions: &[WikiActionSpec],
    observe: impl FnMut(WikiHeaderAction, egui::Rect),
) -> Option<WikiHeaderAction> {
    render_wiki_header_with_sources(ui, actions, None, observe).0
}

/// Renders the wiki header; when `source_picker` is provided, clicking the top-left
/// `百科 ▾` title opens an in-place dropdown menu instead of jumping back to the full-screen source picker.
fn render_wiki_header_with_sources(
    ui: &mut egui::Ui,
    actions: &[WikiActionSpec],
    source_picker: Option<(&[crate::wiki::WikiSource], Option<&str>)>,
    mut observe: impl FnMut(WikiHeaderAction, egui::Rect),
) -> (Option<WikiHeaderAction>, Option<Option<String>>) {
    let mut clicked = None;
    let mut picked_source: Option<Option<String>> = None;
    stardew_panel(ui, |ui| {
        const GAP: f32 = 8.0;
        const ICON: f32 = 26.0;
        const TITLE_SIZE: f32 = 19.0;
        let width = ui.available_width().max(1.0);
        ui.set_min_width(width);
        ui.spacing_mut().item_spacing.x = GAP;
        let measure = |key: &str, size| {
            ui.painter().layout_no_wrap(
                i18n::localize_str(key).into_owned(),
                egui::FontId::proportional(size),
                INK_PRIMARY,
            ).size().x.ceil()
        };
        let title_width = measure(WIKI_HEADER_TITLE, TITLE_SIZE) + ICON + GAP * 2.0 + 20.0;
        let action_widths: Vec<f32> = actions.iter().map(|(_, text, _)| {
            (measure(text, 14.0) + 18.0).min(width)
        }).collect();
        let toolbar_width = action_widths.iter().sum::<f32>()
            + GAP * actions.len().saturating_sub(1) as f32;
        let inline = title_width + GAP * 2.0 + toolbar_width <= width;
        let mut sources_clicked = false;
        let mut title_trigger: Option<egui::Response> = None;
        let mut render_title = |ui: &mut egui::Ui| {
            ui.horizontal(|ui| {
                if width >= ICON * 2.0 {
                    draw_pixel_icon(ui, PixelIcon::Scroll, ICON / 10.0);
                }
                let title = ui.add(egui::Label::new(RichText::new(i18n::localize_str(WIKI_HEADER_TITLE).as_ref())
                    .size(TITLE_SIZE).color(INK_PRIMARY)).truncate().sense(egui::Sense::click()));
                let arrow = ui.add(egui::Label::new(RichText::new("▾").size(15.0).color(WOOD_MID)).sense(egui::Sense::click()));
                let resp = title.union(arrow).on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(i18n::localize_str("切换百科来源").as_ref());
                sources_clicked = resp.clicked();
                title_trigger = Some(resp);
            });
        };
        let mut render_button = |ui: &mut egui::Ui, index: usize| {
            let (action, text, style) = actions[index];
            let button = pixel_button_sized(ui, text, style, Vec2::new(action_widths[index], 28.0))
                .on_hover_text(i18n::localize_str(text).as_ref());
            observe(action, button.rect);
            if button.clicked() {
                clicked = Some(action);
            }
        };
        if inline {
            ui.horizontal(|ui| {
                render_title(ui);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    for index in (0..actions.len()).rev() {
                        render_button(ui, index);
                    }
                });
            });
        } else {
            render_title(ui);
            ui.add_space(5.0);
            ui.horizontal_wrapped(|ui| {
                for index in 0..actions.len() {
                    render_button(ui, index);
                }
            });
        }
        if let (Some((sources, active_single)), Some(trigger)) = (source_picker, title_trigger) {
            let popup_id = egui::Id::new("wiki_header_source_popup");
            if sources_clicked {
                ui.memory_mut(|mem| mem.toggle_popup(popup_id));
            }
            egui::popup_below_widget(ui, popup_id, &trigger, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                ui.set_min_width(248.0);
                ui.set_max_width(300.0);
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.label(RichText::new(i18n::localize_str("切换百科来源").as_ref()).size(11.5).strong().color(INK_MUTED));
                ui.add_space(2.0);
                for source in sources {
                    let is_cur = active_single == Some(source.id.as_str());
                    let (icon, accent, tag, _) = wiki_source_visual(&source.id);
                    let row_w = ui.available_width();
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 34.0), egui::Sense::click());
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    let bg = if is_cur {
                        JUNIMO_SOFT
                    } else if resp.hovered() {
                        PARCHMENT_HI
                    } else {
                        CREAM_CARD
                    };
                    let border = if is_cur {
                        JUNIMO_GREEN
                    } else if resp.hovered() {
                        accent
                    } else {
                        WOOD_BORDER
                    };
                    let p = ui.painter();
                    let mut sh = PixelShapes::new();
                    pixel_box(&mut sh, rect, bg, border, 1.5, 1.0);
                    sh.paint(p);
                    paint_pixel_icon_at(p, icon, Pos2::new(rect.left() + 8.0, rect.center().y - 8.0), 1.6);
                    p.text(
                        Pos2::new(rect.left() + 30.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        source_label(source),
                        egui::FontId::proportional(13.0),
                        INK_PRIMARY,
                    );
                    if is_cur {
                        p.circle_filled(Pos2::new(rect.right() - 12.0, rect.center().y), 4.0, JUNIMO_GREEN);
                    } else {
                        p.text(
                            Pos2::new(rect.right() - 8.0, rect.center().y),
                            Align2::RIGHT_CENTER,
                            i18n::localize_str(tag).as_ref(),
                            egui::FontId::proportional(10.5),
                            INK_MUTED,
                        );
                    }
                    if resp.clicked() {
                        picked_source = Some(Some(source.id.clone()));
                        ui.memory_mut(|mem| mem.close_popup());
                    }
                }
                if sources.len() > 1 {
                    ui.separator();
                    let is_all = active_single.is_none();
                    let row_w = ui.available_width();
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(row_w, 34.0), egui::Sense::click());
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    let bg = if is_all {
                        HONEY_SOFT
                    } else if resp.hovered() {
                        PARCHMENT_HI
                    } else {
                        CREAM_CARD
                    };
                    let border = if is_all { GOLD_COIN } else if resp.hovered() { GOLD_LO } else { WOOD_BORDER };
                    let p = ui.painter();
                    let mut sh = PixelShapes::new();
                    pixel_box(&mut sh, rect, bg, border, 1.5, 1.0);
                    sh.paint(p);
                    paint_pixel_icon_at(p, PixelIcon::Stardrop, Pos2::new(rect.left() + 8.0, rect.center().y - 8.0), 1.6);
                    p.text(
                        Pos2::new(rect.left() + 30.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        i18n::localize_str("全部来源").as_ref(),
                        egui::FontId::proportional(13.0),
                        INK_PRIMARY,
                    );
                    if is_all {
                        p.circle_filled(Pos2::new(rect.right() - 12.0, rect.center().y), 4.0, GOLD_COIN);
                    }
                    if resp.clicked() {
                        picked_source = Some(None);
                        ui.memory_mut(|mem| mem.close_popup());
                    }
                }
            });
        } else if sources_clicked {
            clicked = Some(WikiHeaderAction::Sources);
        }
    });
    ui.add_space(6.0);
    (clicked, picked_source)
}

#[derive(Default, Debug, PartialEq)]
struct WikiSearchIntent {
    submit: bool,
    pick: Option<String>,
    clear: bool,
}

fn render_wiki_search(
    ui: &mut egui::Ui,
    query: &mut String,
    history: &[String],
    busy: bool,
) -> WikiSearchIntent {
    let mut result = WikiSearchIntent::default();
    ui.horizontal_wrapped(|ui| {
        let width = ui.available_width();
        let gap = ui.spacing().item_spacing.x;
        let button_w = ui.painter().layout_no_wrap(
            i18n::localize_str("搜索").into_owned(), egui::FontId::proportional(14.0), INK_PRIMARY
        ).size().x.ceil() + 24.0;
        let history_w = if history.is_empty() { 0.0 } else { 28.0 + gap };
        let busy_w = if busy { 22.0 + gap } else { 0.0 };
        let inline_search = width - button_w - history_w - busy_w - gap * 2.0;
        let search_w = if inline_search >= 100.0 { inline_search } else { width };
        let search = pixel_search_box(ui, query, "搜索百科词条", search_w);
        result.submit = search.enabled() && search.lost_focus()
            && ui.input(|input| input.key_pressed(Key::Enter));
        if !history.is_empty() {
            let desc = i18n::localize_str("最近搜索：");
            let button = pixel_button_sized(ui, "▾", PixelBtnStyle::Parchment, Vec2::new(28.0, 28.0))
                .on_hover_text(desc.as_ref());
            button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), desc.as_ref()));
            let id = ui.make_persistent_id("wiki_search_history");
            if button.clicked() {
                ui.memory_mut(|mem| mem.toggle_popup(id));
            }
            egui::popup_below_widget(ui, id, &button, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                ui.set_max_width(width.clamp(80.0, 220.0));
                ui.weak(desc.as_ref());
                for term in history {
                    if ui.add(egui::Button::new(term).truncate()).on_hover_text(term).clicked() {
                        result.pick = Some(term.clone());
                    }
                }
                ui.separator();
                result.clear = ui.button(i18n::localize_str("清空").as_ref()).clicked();
                if result.clear || result.pick.is_some() {
                    ui.memory_mut(|mem| mem.close_popup());
                }
            });
        }
        if pixel_button_sized(ui, "搜索", PixelBtnStyle::Green, Vec2::new(button_w, 28.0)).clicked() {
            result.submit = true;
        }
        if busy {
            junimo_spinner(ui, 22.0);
        }
    });
    result
}

fn source_label(source: &crate::wiki::WikiSource) -> &str {
    match source.id.as_str() {
        "stardew_zh" => "Stardew Valley · 中文",
        "stardew_en" => "Stardew Valley · English",
        "bwiki_zh" => "BWIKI · 中文",
        "stardew_modding" => "Stardew Modding",
        "stardew_fandom" => "Stardew Valley · Fandom",
        "sve_wiki_gg" => "Stardew Valley Expanded",
        "ridgeside_wiki_gg" => "Ridgeside Village",
        _ => &source.name,
    }
}

fn wiki_result_button(
    ui: &mut egui::Ui,
    text: &str,
    label: &str,
    style: PixelBtnStyle,
    row_width: f32,
) -> egui::Response {
    let width = ui.painter().layout_no_wrap(
        text.to_owned(), egui::FontId::proportional(13.5), INK_PRIMARY,
    ).size().x.ceil() + 18.0;
    let response = pixel_button_sized(ui, text, style, Vec2::new(width.min(row_width), 28.0));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    response.on_hover_text(label)
}

fn wiki_home_card(
    ui: &mut egui::Ui,
    size: Vec2,
    icon: PixelIcon,
    accent: Color32,
    title: &str,
    tag: &str,
    subtitle: &str,
    highlight_gold: bool,
    compact: bool,
    hover_tip: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let resp = resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(hover_tip);
    let hot = resp.hovered() || resp.has_focus();
    let base_fill = if highlight_gold { HONEY_SOFT } else { CREAM_CARD };
    let fill = if hot { mix(base_fill, accent, 0.12) } else { base_fill };
    let border = if hot { accent } else if highlight_gold { GOLD_COIN } else { WOOD_BORDER };
    let body = if hot { rect.translate(Vec2::new(0.0, -1.0)) } else { rect };

    let p = ui.painter();
    let mut sh = PixelShapes::new();
    pixel_box(&mut sh, body, fill, border, 2.0, 2.0);
    // Crisp left accent stripe inside card
    sh.xywh(body.left() + 3.0, body.top() + 5.0, 3.0, (body.height() - 10.0).max(4.0), accent);
    sh.paint(p);

    let badge_sz = if compact { 28.0 } else { 36.0 };
    let badge_rect = Rect::from_min_size(
        Pos2::new(body.left() + 12.0, body.center().y - badge_sz * 0.5),
        Vec2::splat(badge_sz),
    );
    let mut bsh = PixelShapes::new();
    pixel_box(&mut bsh, badge_rect, mix(PARCHMENT_BG, accent, 0.18), mix(border, accent, 0.45), 1.5, 1.0);
    bsh.paint(p);
    let icon_scale = if compact { 1.7 } else { 2.2 };
    let icon_px = 10.0 * icon_scale;
    paint_pixel_icon_at(
        p,
        icon,
        Pos2::new(badge_rect.center().x - icon_px * 0.5, badge_rect.center().y - icon_px * 0.5),
        icon_scale,
    );

    let text_left = badge_rect.right() + 10.0;
    let arrow_x = body.right() - if hot { 11.0 } else { 13.0 };
    let text_right = (arrow_x - 10.0).max(text_left + 20.0);
    let cp = p.with_clip_rect(Rect::from_min_max(
        Pos2::new(text_left, body.top() + 4.0),
        Pos2::new(text_right, body.bottom() - 4.0),
    ));

    if compact {
        cp.text(
            Pos2::new(text_left, body.center().y),
            Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(13.5),
            INK_PRIMARY,
        );
    } else {
        let title_y = body.top() + 21.0;
        let title_galley = cp.layout_no_wrap(
            title.to_owned(),
            egui::FontId::proportional(14.5),
            INK_PRIMARY,
        );
        let title_w = title_galley.size().x;
        cp.galley(Pos2::new(text_left, title_y - title_galley.size().y * 0.5), title_galley, INK_PRIMARY);

        // Concise colored tag pill next to title if space permits
        let tag_str = i18n::localize_str(tag);
        let tag_galley = cp.layout_no_wrap(tag_str.into_owned(), egui::FontId::proportional(10.5), accent);
        let pill_w = tag_galley.size().x + 10.0;
        let pill_x = text_left + title_w + 8.0;
        if pill_x + pill_w <= text_right {
            let pill_r = Rect::from_min_size(Pos2::new(pill_x, title_y - 9.0), Vec2::new(pill_w, 18.0));
            let mut psh = PixelShapes::new();
            pixel_box(&mut psh, pill_r, mix(CREAM_CARD, accent, 0.16), mix(WOOD_BORDER, accent, 0.55), 1.0, 1.0);
            psh.paint(&cp);
            cp.galley(
                Pos2::new(pill_r.center().x - tag_galley.size().x * 0.5, pill_r.center().y - tag_galley.size().y * 0.5),
                tag_galley,
                accent,
            );
        }

        cp.text(
            Pos2::new(text_left, body.bottom() - 18.0),
            Align2::LEFT_CENTER,
            i18n::localize_str(subtitle).as_ref(),
            egui::FontId::proportional(11.5),
            INK_MUTED,
        );
    }

    p.text(
        Pos2::new(arrow_x, body.center().y),
        Align2::RIGHT_CENTER,
        "▸",
        egui::FontId::proportional(14.0),
        if hot { accent } else { INK_MUTED },
    );
    resp
}

fn wiki_home(
    ui: &mut egui::Ui,
    wiki: &mut WikiManager,
    mut observe: impl FnMut(Option<&str>, egui::Rect),
) {
    let mut picked: Option<Option<String>> = None;
    let sources: Vec<crate::wiki::WikiSource> = wiki.active_sources().to_vec();
    let show_all = sources.len() > 1;
    let avail_w = ui.available_width().max(1.0);
    let two_col = avail_w >= 520.0;
    let content_w = if two_col { avail_w.min(680.0) } else { avail_w.min(390.0) }.max(1.0);

    egui::ScrollArea::vertical().id_salt("wiki_source_home").show(ui, |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space((ui.clip_rect().height() * 0.05).clamp(10.0, 32.0));
            ui.allocate_ui_with_layout(
                Vec2::new(content_w, 0.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.set_width(content_w);
                    // Framed hero header
                    stardew_panel(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            draw_pixel_icon(ui, PixelIcon::Book, if two_col { 2.8 } else { 2.2 });
                            ui.add_space(6.0);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(i18n::localize_str("百科来源").as_ref())
                                        .size(if two_col { 20.0 } else { 17.5 })
                                        .strong()
                                        .color(INK_PRIMARY),
                                );
                                if two_col {
                                    ui.label(
                                        RichText::new(i18n::localize_str("选择单个权威站点精准查阅，或一键跨站聚合检索").as_ref())
                                            .size(12.0)
                                            .color(INK_MUTED),
                                    );
                                }
                            });
                        });
                    });

                    ui.add_space(12.0);

                    // Build card entries: if sources count is odd, pair All Sources into the 2-col grid;
                    // if even (e.g. 4 default sources), render All Sources as a full-width golden banner below.
                    enum Entry<'a> {
                        One(&'a crate::wiki::WikiSource),
                        All,
                    }
                    let all_full_width = two_col && show_all && sources.len() % 2 == 0;
                    let mut entries: Vec<Entry<'_>> = sources.iter().map(Entry::One).collect();
                    if show_all && !all_full_width {
                        entries.push(Entry::All);
                    }

                    if two_col {
                        let gap = 10.0;
                        let card_w = ((content_w - gap) * 0.5).floor().max(180.0);
                        let card_h = 68.0;
                        for row in entries.chunks(2) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = gap;
                                for entry in row {
                                    match entry {
                                        Entry::One(source) => {
                                            let (icon, accent, tag, sub) = wiki_source_visual(&source.id);
                                            let r = wiki_home_card(
                                                ui,
                                                Vec2::new(card_w, card_h),
                                                icon,
                                                accent,
                                                source_label(source),
                                                tag,
                                                sub,
                                                false,
                                                false,
                                                &source.name,
                                            );
                                            observe(Some(&source.id), r.rect);
                                            if r.clicked() {
                                                picked = Some(Some(source.id.clone()));
                                            }
                                        }
                                        Entry::All => {
                                            let all_lbl = i18n::localize_str("全部来源");
                                            let r = wiki_home_card(
                                                ui,
                                                Vec2::new(card_w, card_h),
                                                PixelIcon::Stardrop,
                                                GOLD_LO,
                                                all_lbl.as_ref(),
                                                "跨站聚合",
                                                "同时检索全部已启用百科来源",
                                                true,
                                                false,
                                                all_lbl.as_ref(),
                                            );
                                            observe(None, r.rect);
                                            if r.clicked() {
                                                picked = Some(None);
                                            }
                                        }
                                    }
                                }
                            });
                            ui.add_space(10.0);
                        }
                        if all_full_width {
                            let all_lbl = i18n::localize_str("全部来源");
                            let r = wiki_home_card(
                                ui,
                                Vec2::new(content_w, 60.0),
                                PixelIcon::Stardrop,
                                GOLD_LO,
                                all_lbl.as_ref(),
                                "跨站聚合",
                                "同时检索全部已启用百科来源，自动汇总最相关词条",
                                true,
                                false,
                                all_lbl.as_ref(),
                            );
                            observe(None, r.rect);
                            if r.clicked() {
                                picked = Some(None);
                            }
                            ui.add_space(10.0);
                        }
                    } else {
                        let card_h = 46.0;
                        for entry in &entries {
                            match entry {
                                Entry::One(source) => {
                                    let (icon, accent, tag, sub) = wiki_source_visual(&source.id);
                                    let r = wiki_home_card(
                                        ui,
                                        Vec2::new(content_w, card_h),
                                        icon,
                                        accent,
                                        source_label(source),
                                        tag,
                                        sub,
                                        false,
                                        true,
                                        &source.name,
                                    );
                                    observe(Some(&source.id), r.rect);
                                    if r.clicked() {
                                        picked = Some(Some(source.id.clone()));
                                    }
                                }
                                Entry::All => {
                                    let all_lbl = i18n::localize_str("全部来源");
                                    let r = wiki_home_card(
                                        ui,
                                        Vec2::new(content_w, card_h),
                                        PixelIcon::Stardrop,
                                        GOLD_LO,
                                        all_lbl.as_ref(),
                                        "跨站聚合",
                                        "同时检索全部已启用百科来源",
                                        true,
                                        true,
                                        all_lbl.as_ref(),
                                    );
                                    observe(None, r.rect);
                                    if r.clicked() {
                                        picked = Some(None);
                                    }
                                }
                            }
                            ui.add_space(6.0);
                        }
                    }
                },
            );
        });
    });
    if let Some(id) = picked {
        wiki.choose_source(id.as_deref());
        ui.ctx().request_repaint();
    }
}

impl JunimoApp {
    pub(super) fn render_wiki_view(&mut self, ui: &mut egui::Ui) {
        if self.wiki.at_home {
            wiki_home(ui, &mut self.wiki, |_,_| {});
            return;
        }
        let selected = self.wiki.single_source();
        let current_source = self.wiki.current_source();
        let opposite_source = self.wiki.lang.opposite().default_source_id();
        let can_switch_lang = !selected || (!current_source.is_expansion_source()
            && self.wiki.active_sources().iter().any(|source| source.id == opposite_source));
        let actions = wiki_header_actions(
            self.wiki.lang,
            self.wiki.can_go_back(),
            self.wiki.can_go_forward(),
            can_switch_lang,
        );
        let active_sources_snapshot: Vec<crate::wiki::WikiSource> = self.wiki.active_sources().to_vec();
        let active_single = if selected { Some(current_source.id.as_str()) } else { None };
        let (header_action, switched_source) = render_wiki_header_with_sources(
            ui,
            &actions,
            Some((&active_sources_snapshot, active_single)),
            |_, _| {},
        );
        if let Some(choice) = switched_source {
            self.wiki.choose_source(choice.as_deref());
            if let Some(id) = choice {
                if self.config.wiki_display_mode == WikiDisplayMode::Selected {
                    self.config.wiki_selected_source_id = Some(id);
                    self.config.save();
                }
            }
            ui.ctx().request_repaint();
        }
        match header_action {
            Some(WikiHeaderAction::Sources) => {}
            Some(WikiHeaderAction::SwitchLanguage) => {
                self.wiki.switch_language();
                self.config.wiki_lang = self.wiki.lang.code().to_string();
                if selected && self.config.wiki_display_mode == WikiDisplayMode::Selected {
                    self.config.wiki_selected_source_id = Some(self.wiki.active_source_id.clone());
                }
                self.config.save();
            }
            Some(WikiHeaderAction::Back) => self.wiki.go_back(),
            Some(WikiHeaderAction::Forward) => self.wiki.go_forward(),
            None => {}
        }

        self.render_view_first_time_guide(ui, "wiki", self.wiki.current_page.is_some());
        {
            let family = if self.config.wiki_font_preset == "mono" {
                egui::FontFamily::Monospace
            } else {
                egui::FontFamily::Proportional
            };
            let sz = self.config.wiki_font_size.clamp(11.0, 22.0);
            ui.style_mut().text_styles.insert(egui::TextStyle::Body, egui::FontId::new(sz, family));
        }

        let mut reset_scroll = false;
        stardew_panel(ui, |ui| {
            // Keep search at a stable position when the selected article loads.
            let label = if selected {source_label(&current_source)} else {"全部来源"};
            pixel_bold_label(ui, label, 14.0, INK_PRIMARY);
            ui.add_space(5.0);
            let busy = self.wiki.searching || self.wiki.webview_verifying;
            let intent = render_wiki_search(ui, &mut self.wiki.query, &self.wiki.recent_searches, busy);
            if intent.clear {
                self.wiki.recent_searches.clear();
            }
            let picked = intent.pick.is_some();
            if let Some(term) = intent.pick {
                self.wiki.query = term;
            }
            if intent.submit || picked {
                self.wiki.submit_query();
                reset_scroll = true;
                ui.ctx().request_repaint();
            }
        });

        ui.add_space(8.0);
        // Search stays accessible; results, feedback and article share the same
        // scroll viewport even when the results alone exceed a small window.
        let scroll = egui::ScrollArea::vertical()
            .id_salt("wiki_content_scroll")
            .auto_shrink([false, false]);
        let scroll = if reset_scroll { scroll.vertical_scroll_offset(0.0) } else { scroll };
        ui.scope(|ui| {
            ui.set_clip_rect(ui.clip_rect().intersect(ui.available_rect_before_wrap()));
            scroll.show(ui, |ui| self.render_wiki_content(ui));
        });
    }

    fn render_wiki_content(&mut self, ui: &mut egui::Ui) {
        let mut reveal_page = false;
        // Aggregated Search Results (merged by title, with per-source version chips)
        if !self.wiki.search_groups.is_empty() || !self.wiki.search_cf_warnings.is_empty() {
            ui.add_space(6.0);
            let groups = self.wiki.search_groups.clone();
            let cf_warns = self.wiki.search_cf_warnings.clone();
            let mut picked_variant: Option<(String, String, Vec<WikiPageVariant>)> = None;
            let mut verify_cf_search: Option<crate::wiki::CfChallengeInfo> = None;
            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                ui.horizontal(|ui| {
                    pixel_bold_label(
                        ui,
                        &format!("聚合搜索结果（{} 个词条）", groups.len()),
                        13.5,
                        INK_PRIMARY,
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pixel_chip_button(ui, "收起", PixelBtnStyle::Parchment).clicked() {
                            self.wiki.search_groups.clear();
                            self.wiki.search_cf_warnings.clear();
                        }
                    });
                });
                if !cf_warns.is_empty() {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(crate::i18n::localize_str("以下维基源触发 CF 防护：").as_ref())
                                .size(11.5)
                                .color(BERRY_WARN),
                        );
                        for cf in &cf_warns {
                            if pixel_chip_button(
                                ui,
                                &format!("WebView 验证「{}」", cf.source_name),
                                PixelBtnStyle::Gold,
                            )
                            .clicked()
                            {
                                verify_cf_search = Some(cf.clone());
                            }
                        }
                    });
                }
                ui.add_space(4.0);
                for grp in groups.iter().take(10) {
                    let variants: Vec<WikiPageVariant> = grp
                        .variants
                        .iter()
                        .map(|v| WikiPageVariant {
                            source_id: v.source_id.clone(),
                            source_tag: v.source_tag.clone(),
                            title: v.title.clone(),
                        })
                        .collect();
                    let row_width = ui.available_width().max(1.0);
                    ui.horizontal_wrapped(|ui| {
                        let label = grp.variants.first().map_or_else(|| grp.display_title.clone(), |v| {
                            format!("{} · {}", grp.display_title, v.source_tag)
                        });
                        if wiki_result_button(ui, &grp.display_title, &label, PixelBtnStyle::Gold, row_width).clicked() {
                            if let Some(first) = grp.variants.first() {
                                picked_variant = Some((
                                    first.source_id.clone(),
                                    first.title.clone(),
                                    variants.clone(),
                                ));
                            }
                        }
                        for v in &grp.variants {
                            let label = format!("{} · {}", grp.display_title, v.source_tag);
                            if wiki_result_button(ui, &v.source_tag, &label, PixelBtnStyle::Parchment, row_width).clicked() {
                                picked_variant = Some((
                                    v.source_id.clone(),
                                    v.title.clone(),
                                    variants.clone(),
                                ));
                            }
                        }
                        if let Some(snip) = grp.variants.iter().find(|v| !v.snippet.is_empty()).map(|v| &v.snippet) {
                            ui.label(RichText::new(snip).size(12.0).color(INK_MUTED));
                        }
                    });
                }
            });
            if let Some(cf) = verify_cf_search {
                self.wiki.start_webview_verify(cf, None, true);
            }
            if let Some((src_id, title, variants)) = picked_variant {
                self.wiki_scroll_target = None;
                self.wiki.open_selected_variant(&src_id, title, variants);
                reveal_page = true;
                ui.ctx().request_repaint();
            }
        }

        ui.add_space(8.0);
        if reveal_page {
            ui.scroll_to_cursor(Some(Align::TOP));
        }

        // Dedicated Cloudflare 403 Native WebView Closed-Loop Verification Banner
        if let Some(cf) = self.wiki.pending_cf.clone() {
            stardew_card(ui, HONEY_SOFT, WOOD_DARK, |ui| {
                ui.horizontal(|ui| {
                    draw_pixel_icon(ui, PixelIcon::Sparkle, 2.0);
                    pixel_bold_label(
                        ui,
                        &format!("「{}」触发了 Cloudflare 人机验证（403）", cf.source_name),
                        14.5,
                        INK_PRIMARY,
                    );
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "{} — 点击下方拉起系统原生 WebView 完成验证，通过后将自动在 WebView 内请求 API 并回传至此渲染，同时缓存会话凭证避免重复验证。",
                        cf.detail
                    ))
                    .size(12.0)
                    .color(INK_MUTED),
                );
                ui.add_space(6.0);
                let mut do_webview = false;
                let mut do_direct_retry = false;
                let mut do_bwiki = false;
                let mut do_browser = false;
                ui.horizontal_wrapped(|ui| {
                    if self.config.wiki_webview_fallback
                        && pixel_button(
                            ui,
                            if self.wiki.webview_verifying {
                                "等待原生 WebView 验证…"
                            } else {
                                "拉起原生 WebView 验证并渲染"
                            },
                            PixelBtnStyle::Green,
                        )
                        .clicked()
                    {
                        do_webview = true;
                    }
                    if pixel_chip_button(ui, "切换强制直连重试", PixelBtnStyle::Gold).clicked() {
                        do_direct_retry = true;
                    }
                    if cf.source_id != "bwiki_zh"
                        && pixel_chip_button(ui, "改用 BWIKI 中文百科", PixelBtnStyle::Parchment).clicked()
                    {
                        do_bwiki = true;
                    }
                    if pixel_chip_button(ui, "系统浏览器打开", PixelBtnStyle::Parchment).clicked() {
                        do_browser = true;
                    }
                });
                if do_webview {
                    let cur_title = self
                        .wiki
                        .current_page
                        .as_ref()
                        .map(|p| p.title.clone())
                        .or_else(|| {
                            let q = self.wiki.query.trim();
                            if q.is_empty() { None } else { Some(q.to_string()) }
                        });
                    self.wiki.start_webview_verify(cf.clone(), cur_title, false);
                }
                if do_direct_retry {
                    self.config.wiki_network_mode = WikiNetworkMode::Direct;
                    self.config.save();
                    self.wiki.sync_config(&self.config);
                    let target = self
                        .wiki
                        .current_page
                        .as_ref()
                        .map(|p| p.title.clone())
                        .unwrap_or_else(|| {
                            let q = self.wiki.query.trim();
                            if q.is_empty() { "铱锭".to_string() } else { q.to_string() }
                        });
                    self.wiki.open_page_in_source(&cf.source_id, target, true, false, None);
                }
                if do_bwiki {
                    let target = self
                        .wiki
                        .current_page
                        .as_ref()
                        .map(|p| p.title.clone())
                        .unwrap_or_else(|| {
                            let q = self.wiki.query.trim();
                            if q.is_empty() { "铱锭".to_string() } else { q.to_string() }
                        });
                    self.wiki.open_page_in_source("bwiki_zh", target, false, true, None);
                }
                if do_browser {
                    open_url_in_browser(&cf.page_url);
                }
            });
            ui.add_space(6.0);
        } else if let Some(err) = self.wiki.last_error.clone() {
            if let Some(sol) = match_bug_solution(&err) {
                if let Some(act) = self.render_visual_bug_solution_card(ui, &sol) {
                    self.execute_bug_fix_action(act);
                }
            } else {
                stardew_card(ui, BERRY_SOFT, BERRY_WARN, |ui| {
                    ui.label(RichText::new(err).size(13.5).color(BERRY_WARN));
                });
            }
            ui.add_space(6.0);
        }

        if let Some(note) = self.wiki.notice.clone() {
            stardew_card(ui, HONEY_SOFT, WOOD_BORDER, |ui| {
                ui.label(RichText::new(note).size(13.0).color(INK_PRIMARY));
            });
            ui.add_space(6.0);
        }

        if self.wiki.loading_page || self.wiki.webview_verifying {
            stardew_panel(ui, |ui| {
                if self.wiki.loading_page {
                    if let Some((source_id, title)) = self.wiki.history_idx.and_then(|i| self.wiki.history.get(i)) {
                        let source = self.wiki.current_source();
                        if source.id == *source_id {
                            ui.label(format!("{title} · {}", source.short_tag));
                        }
                    }
                }
                junimo_loader(
                    ui,
                    Some(if self.wiki.webview_verifying {
                        "等待原生 WebView 完成人机验证并回传数据"
                    } else {
                        "祝尼魔正在翻百科"
                    }),
                );
            });
            return;
        }

        let Some(page) = self.wiki.current_page.clone() else {
            return;
        };

        let mut nav_target: Option<String> = None;
        let mut ext_target: Option<String> = None;

        ui.scope(|ui| {
                let total_w = ui.available_width().max(1.0);
                let has_sidebar = !self.wiki_toc_collapsed && (page.infobox.is_some() || !page.sections.is_empty());
                let side_by_side = has_sidebar && total_w >= 620.0;
                let gap = 8.0;
                let right_w = if side_by_side {
                    (total_w * 0.30).clamp(220.0, 290.0)
                } else {
                    total_w
                };
                let left_w = if side_by_side { total_w - gap - right_w } else { total_w };

                let article_layout = if side_by_side {
                    Layout::left_to_right(Align::Min)
                } else {
                    Layout::top_down(Align::Min)
                };
                ui.with_layout(article_layout, |ui| {
                    ui.spacing_mut().item_spacing.x = gap;

                    // Left: Main rich-text article
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, 0.0),
                        Layout::top_down(Align::LEFT),
                        |ui| {
                            stardew_panel(ui, |ui| {
                                let mut switch_variant: Option<(String, String)> = None;
                                ui.horizontal_wrapped(|ui| {
                                    let heading = ui.add(egui::Label::new(
                                        RichText::new(&page.display_title).size(20.0).strong().color(INK_PRIMARY)
                                    ).wrap().sense(egui::Sense::click()));
                                    heading.context_menu(|ui| {
                                        if ui.button(i18n::localize_str("刷新").as_ref()).clicked() {
                                            self.wiki.open_page_in_source(&page.source_id, page.title.clone(), true, false, None);
                                            ui.close_menu();
                                        }
                                        if ui.button(i18n::localize_str("浏览器打开").as_ref()).clicked() {
                                            open_url_in_browser(&page.source_url);
                                            ui.close_menu();
                                        }
                                    });
                                    pixel_badge(ui, &page.source_tag, CREAM_CARD, WOOD_DARK);
                                    if page.infobox.is_some() || !page.sections.is_empty() {
                                        let label = if self.wiki_toc_collapsed { "展开目录 ◂" } else { "收起目录 ▸" };
                                        if pixel_chip_button(ui, label, PixelBtnStyle::Parchment).clicked() {
                                            self.wiki_toc_collapsed = !self.wiki_toc_collapsed;
                                        }
                                    }
                                });
                                if self.wiki.current_variants.len() > 1 {
                                    ui.add_space(4.0);
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new(crate::i18n::localize_str("切换维基版本：").as_ref()).size(12.0).color(INK_MUTED));
                                        for v in &self.wiki.current_variants {
                                            let is_cur = v.source_id == page.source_id;
                                            if pixel_chip_button(
                                                ui,
                                                &v.source_tag,
                                                if is_cur { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                                            )
                                            .clicked()
                                                && !is_cur
                                            {
                                                switch_variant = Some((v.source_id.clone(), v.title.clone()));
                                            }
                                        }
                                    });
                                }
                                if let Some((sid, stitle)) = switch_variant {
                                    self.wiki_scroll_target = None;
                                    self.wiki.open_selected_variant(&sid, stitle, self.wiki.current_variants.clone());
                                    ui.ctx().request_repaint();
                                }
                                ui.add_space(8.0);

                                for block in &page.blocks {
                                    match block {
                                        WikiBlock::Heading { level, text } => {
                                            ui.add_space(8.0);
                                            let sz = match level {
                                                2 => 16.5,
                                                3 => 15.0,
                                                _ => 14.0,
                                            };
                                            let heading_resp = ui.label(RichText::new(text).size(sz).strong().color(WOOD_DARK));
                                            if self.wiki_scroll_target.as_deref() == Some(text.as_str()) {
                                                heading_resp.scroll_to_me(Some(Align::TOP));
                                                self.wiki_scroll_target = None;
                                            }
                                            ui.separator();
                                        }
                                        WikiBlock::Paragraph { inlines } => {
                                            ui.horizontal_wrapped(|ui| {
                                                ui.spacing_mut().item_spacing.x = 3.0;
                                                for inl in inlines {
                                                    match inl {
                                                        WikiInline::Text { text } => {
                                                            let mut rt = RichText::new(text)
                                                                .size(self.config.wiki_font_size.clamp(11.0, 22.0))
                                                                .extra_letter_spacing(self.config.wiki_letter_spacing.clamp(0.0, 3.0))
                                                                .color(INK_PRIMARY);
                                                            if self.config.wiki_font_preset == "mono" {
                                                                rt = rt.monospace();
                                                            }
                                                            ui.label(rt);
                                                        }
                                                        WikiInline::Bold { text } => {
                                                            let mut rt = RichText::new(text)
                                                                .strong()
                                                                .size(self.config.wiki_font_size.clamp(11.0, 22.0))
                                                                .extra_letter_spacing(self.config.wiki_letter_spacing.clamp(0.0, 3.0))
                                                                .color(INK_PRIMARY);
                                                            if self.config.wiki_font_preset == "mono" {
                                                                rt = rt.monospace();
                                                            }
                                                            ui.label(rt);
                                                        }
                                                        WikiInline::Italic { text } => {
                                                            ui.label(
                                                                RichText::new(text)
                                                                    .italics()
                                                                    .size(self.config.wiki_font_size.clamp(11.0, 22.0))
                                                                    .extra_letter_spacing(self.config.wiki_letter_spacing.clamp(0.0, 3.0))
                                                                    .color(INK_MUTED),
                                                            );
                                                        }
                                                        WikiInline::Code { text } => {
                                                            ui.label(RichText::new(text).monospace().size(13.0).color(WOOD_DARK));
                                                        }
                                                        WikiInline::Link { text, target, external } => {
                                                            let resp = ui
                                                                .add(
                                                                    egui::Label::new(
                                                                        RichText::new(text)
                                                                            .size(self.config.wiki_font_size.clamp(11.0, 22.0))
                                                                            .extra_letter_spacing(self.config.wiki_letter_spacing.clamp(0.0, 3.0))
                                                                            .color(JUNIMO_GREEN)
                                                                            .underline(),
                                                                    )
                                                                    .sense(egui::Sense::click()),
                                                                )
                                                                .on_hover_cursor(CursorIcon::PointingHand);
                                                            if resp.clicked() {
                                                                if *external {
                                                                    ext_target = Some(target.clone());
                                                                } else {
                                                                    nav_target = Some(target.clone());
                                                                }
                                                            }
                                                        }
                                                        WikiInline::InlineImage { url, alt } => {
                                                            let on_screen = ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, Vec2::splat(20.0)));
                                                            match self.wiki.image_state_if_visible(url, on_screen) {
                                                                WikiImageState::Ready(tex) => {
                                                                    let sz = tex.size_vec2();
                                                                    let scale = (20.0 / sz.y.max(1.0)).min(1.0);
                                                                    ui.image((tex.id(), sz * scale));
                                                                }
                                                                WikiImageState::Loading => junimo_spinner(ui, 18.0),
                                                                WikiImageState::Failed => {
                                                                    if !alt.is_empty() {
                                                                        ui.label(RichText::new(format!("[{alt}]")).size(11.5).color(INK_MUTED));
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            });
                                            ui.add_space(4.0);
                                        }
                                        WikiBlock::List { ordered, items } => {
                                            for (idx, item) in items.iter().enumerate() {
                                                ui.horizontal_wrapped(|ui| {
                                                    let bullet = if *ordered {
                                                        format!("{}.", idx + 1)
                                                    } else {
                                                        "•".to_string()
                                                    };
                                                    ui.label(RichText::new(bullet).size(13.5).color(WOOD_DARK));
                                                    for inl in item {
                                                        match inl {
                                                            WikiInline::Link { text, target, external } => {
                                                                let resp = ui
                                                                    .add(
                                                                        egui::Label::new(
                                                                            RichText::new(text)
                                                                                .size(13.5)
                                                                                .color(JUNIMO_GREEN)
                                                                                .underline(),
                                                                        )
                                                                        .sense(egui::Sense::click()),
                                                                    )
                                                                    .on_hover_cursor(CursorIcon::PointingHand);
                                                                if resp.clicked() {
                                                                    if *external {
                                                                        ext_target = Some(target.clone());
                                                                    } else {
                                                                        nav_target = Some(target.clone());
                                                                    }
                                                                }
                                                            }
                                                            WikiInline::Bold { text } => {
                                                                ui.label(RichText::new(text).strong().size(13.5).color(INK_PRIMARY));
                                                            }
                                                            WikiInline::Text { text }
                                                            | WikiInline::Italic { text }
                                                            | WikiInline::Code { text } => {
                                                                ui.label(RichText::new(text).size(13.5).color(INK_PRIMARY));
                                                            }
                                                            WikiInline::InlineImage { url, .. } => {
                                                                let on_screen = ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, Vec2::splat(18.0)));
                                                                match self.wiki.image_state_if_visible(url, on_screen) {
                                                                    WikiImageState::Ready(tex) => {
                                                                        let sz = tex.size_vec2();
                                                                        let scale = (18.0 / sz.y.max(1.0)).min(1.0);
                                                                        ui.image((tex.id(), sz * scale));
                                                                    }
                                                                    WikiImageState::Loading => junimo_spinner(ui, 18.0),
                                                                    WikiImageState::Failed => {}
                                                                }
                                                            }
                                                        }
                                                    }
                                                });
                                            }
                                            ui.add_space(4.0);
                                        }
                                        WikiBlock::Quote { text } => {
                                            stardew_card(ui, HONEY_SOFT, WOOD_BORDER, |ui| {
                                                ui.label(RichText::new(text).italics().size(13.0).color(INK_PRIMARY));
                                            });
                                            ui.add_space(4.0);
                                        }
                                        WikiBlock::Image { url, alt, caption } => {
                                            let ph = Vec2::new(120.0, 84.0);
                                            let on_screen = ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, ph));
                                            let shown = match self.wiki.image_state_if_visible(url, on_screen) {
                                                WikiImageState::Ready(tex) => {
                                                    let sz = tex.size_vec2();
                                                    let max_w = (left_w - 48.0).clamp(1.0, 360.0);
                                                    let scale = (max_w / sz.x.max(1.0)).min(1.0);
                                                    ui.image((tex.id(), sz * scale));
                                                    true
                                                }
                                                WikiImageState::Loading => {
                                                    junimo_image_placeholder(ui, ph);
                                                    true
                                                }
                                                WikiImageState::Failed => false,
                                            };
                                            if shown {
                                                if !caption.is_empty() || !alt.is_empty() {
                                                    ui.label(
                                                        RichText::new(if !caption.is_empty() { caption } else { alt })
                                                            .size(11.5)
                                                            .color(INK_MUTED),
                                                    );
                                                }
                                                ui.add_space(4.0);
                                            }
                                        }
                                        WikiBlock::Table { headers, rows } => {
                                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                                egui::ScrollArea::horizontal()
                                                    .id_salt(format!("wiki_tbl_{}", rows.len()))
                                                    .show(ui, |ui| {
                                                        egui::Grid::new(format!("wiki_grid_{}_{}", headers.len(), rows.len()))
                                                            .striped(true)
                                                            .spacing([12.0, 5.0])
                                                            .show(ui, |ui| {
                                                                if !headers.is_empty() {
                                                                    for h in headers {
                                                                        ui.label(RichText::new(h).strong().size(12.5).color(WOOD_DARK));
                                                                    }
                                                                    ui.end_row();
                                                                }
                                                                for row in rows.iter().take(25) {
                                                                    for cell in row {
                                                                        ui.label(RichText::new(cell).size(12.5).color(INK_PRIMARY));
                                                                    }
                                                                    ui.end_row();
                                                                }
                                                            });
                                                    });
                                            });
                                            ui.add_space(6.0);
                                        }
                                    }
                                }
                            });
                        },
                    );

                    // Right: Infobox + Table of Contents
                    if has_sidebar {
                        ui.allocate_ui_with_layout(
                            Vec2::new(right_w, 0.0),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                if let Some(ib) = &page.infobox {
                                    stardew_panel(ui, |ui| {
                                        if !ib.title.is_empty() {
                                            pixel_bold_label(ui, &ib.title, 15.5, INK_PRIMARY);
                                            ui.add_space(4.0);
                                        }
                                        if let Some(img_url) = &ib.image_url {
                                            match self.wiki.image_state(img_url) {
                                                WikiImageState::Ready(tex) => {
                                                    let sz = tex.size_vec2();
                                                    let scale = (96.0 / sz.x.max(sz.y).max(1.0)).min(2.0);
                                                    ui.centered_and_justified(|ui| {
                                                        ui.image((tex.id(), sz * scale));
                                                    });
                                                    ui.add_space(6.0);
                                                }
                                                WikiImageState::Loading => {
                                                    ui.vertical_centered(|ui| {
                                                        junimo_image_placeholder(ui, Vec2::splat(96.0));
                                                    });
                                                    ui.add_space(6.0);
                                                }
                                                WikiImageState::Failed => {}
                                            }
                                        }
                                        for row in &ib.rows {
                                            stardew_card(ui, CREAM_CARD, WOOD_BORDER, |ui| {
                                                ui.label(RichText::new(&row.label).strong().size(12.0).color(INK_MUTED));
                                                ui.label(RichText::new(&row.value).size(12.5).color(INK_PRIMARY));
                                            });
                                            ui.add_space(4.0);
                                        }
                                    });
                                    ui.add_space(8.0);
                                }
                                if !page.sections.is_empty() {
                                    stardew_panel(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            pixel_bold_label(ui, "页面目录", 14.5, INK_PRIMARY);
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if pixel_chip_button(ui, "收起 ▸", PixelBtnStyle::Parchment).clicked() {
                                                    self.wiki_toc_collapsed = true;
                                                }
                                            });
                                        });
                                        ui.add_space(4.0);
                                        for sec in &page.sections {
                                            let indent = ((sec.level.saturating_sub(2)) as f32) * 10.0;
                                            ui.horizontal(|ui| {
                                                ui.add_space(indent);
                                                let lbl = format!("{} {}", sec.number, sec.title);
                                                if ui
                                                    .add(
                                                        egui::Label::new(
                                                            RichText::new(lbl)
                                                                .size(12.5)
                                                                .color(JUNIMO_GREEN),
                                                        )
                                                        .sense(egui::Sense::click()),
                                                    )
                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                    .clicked()
                                                {
                                                    self.wiki_scroll_target = Some(sec.title.clone());
                                                }
                                            });
                                        }
                                    });
                                }
                            },
                        );
                    }
                });
        });

        if let Some(target) = nav_target {
            let lang = self.wiki.lang;
            self.wiki.open_page(lang, target, false, true);
        }
        if let Some(u) = ext_target {
            open_url_in_browser(&u);
        }
    }
}

pub(super) fn strip_md_block_prefix(line: &str) -> (&'static str, &str) {
    let t = line.trim();
    if let Some(rest) = t.strip_prefix("#### ") {
        return ("h4", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("### ") {
        return ("h3", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("## ") {
        return ("h2", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("# ") {
        return ("h1", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("> ") {
        return ("quote", rest.trim());
    }
    if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("• ")) {
        return ("bullet", rest.trim());
    }
    if let Some(dot_idx) = t.find(". ") {
        if dot_idx > 0 && dot_idx <= 3 && t[..dot_idx].chars().all(|c| c.is_ascii_digit()) {
            return ("num", t[dot_idx + 2..].trim());
        }
    }
    ("p", t)
}

pub(super) fn is_md_divider(line: &str) -> bool {
    let t = line.trim();
    t.len() >= 3 && (t.chars().all(|c| c == '-') || t.chars().all(|c| c == '*') || t.chars().all(|c| c == '_'))
}

pub(super) fn extract_markdown_translatable_lines(md: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_code = false;
    for raw in md.lines() {
        let t = raw.trim();
        if t.starts_with("```") {
            in_code = !in_code;
            continue;
        }
        if in_code || t.is_empty() || is_md_divider(t) {
            continue;
        }
        let (_, clean) = strip_md_block_prefix(t);
        if !clean.is_empty() {
            out.push(clean.to_string());
        }
    }
    out
}

pub(super) fn build_inline_rich_job(text: &str, base_size: f32, base_color: Color32) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut i = 0usize;
    let mut buf = String::new();

    let flush = |job: &mut egui::text::LayoutJob, buf: &mut String, fmt: egui::TextFormat| {
        if !buf.is_empty() {
            job.append(buf, 0.0, fmt);
            buf.clear();
        }
    };

    let base_fmt = || egui::TextFormat {
        font_id: egui::FontId::new(base_size, egui::FontFamily::Proportional),
        color: base_color,
        ..Default::default()
    };

    while i < n {
        // Inline code: `...`
        if chars[i] == '`' {
            if let Some(end) = (i + 1..n).find(|&j| chars[j] == '`') {
                flush(&mut job, &mut buf, base_fmt());
                let code: String = chars[i + 1..end].iter().collect();
                job.append(
                    &format!(" {code} "),
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::new((base_size - 1.0).max(10.5), egui::FontFamily::Monospace),
                        color: WOOD_DARK,
                        background: PARCHMENT_DIM,
                        ..Default::default()
                    },
                );
                i = end + 1;
                continue;
            }
        }
        // Bold: **...**
        if i + 1 < n && chars[i] == '*' && chars[i + 1] == '*' {
            if let Some(end) = (i + 2..n.saturating_sub(1)).find(|&j| chars[j] == '*' && chars[j + 1] == '*') {
                flush(&mut job, &mut buf, base_fmt());
                let bold_txt: String = chars[i + 2..end].iter().collect();
                job.append(
                    &bold_txt,
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::new(base_size + 0.5, egui::FontFamily::Proportional),
                        color: WOOD_DARK,
                        ..Default::default()
                    },
                );
                i = end + 2;
                continue;
            }
        }
        // Italic: *...*
        if chars[i] == '*' {
            if let Some(end) = (i + 1..n).find(|&j| chars[j] == '*') {
                flush(&mut job, &mut buf, base_fmt());
                let it_txt: String = chars[i + 1..end].iter().collect();
                job.append(
                    &it_txt,
                    0.0,
                    egui::TextFormat {
                        font_id: egui::FontId::new(base_size, egui::FontFamily::Proportional),
                        color: INK_MUTED,
                        italics: true,
                        ..Default::default()
                    },
                );
                i = end + 1;
                continue;
            }
        }
        // Markdown link: [label](url) -> render clean underlined label
        if chars[i] == '[' {
            if let Some(close_br) = (i + 1..n).find(|&j| chars[j] == ']') {
                if close_br + 1 < n && chars[close_br + 1] == '(' {
                    if let Some(close_p) = (close_br + 2..n).find(|&j| chars[j] == ')') {
                        flush(&mut job, &mut buf, base_fmt());
                        let lbl: String = chars[i + 1..close_br].iter().collect();
                        job.append(
                            &lbl,
                            0.0,
                            egui::TextFormat {
                                font_id: egui::FontId::new(base_size, egui::FontFamily::Proportional),
                                color: JUNIMO_LO,
                                underline: egui::Stroke::new(1.0_f32, JUNIMO_LO),
                                ..Default::default()
                            },
                        );
                        i = close_p + 1;
                        continue;
                    }
                }
            }
        }
        buf.push(chars[i]);
        i += 1;
    }
    flush(&mut job, &mut buf, base_fmt());
    job
}

pub(super) fn render_markdown_rich_text(
    ui: &mut egui::Ui,
    md: &str,
    translator: &mut TranslateManager,
    translate_enabled: bool,
) {
    let mut in_code = false;
    let mut code_buf: Vec<String> = Vec::new();
    let mut num_idx = 0usize;

    for raw in md.lines() {
        let trimmed = raw.trim();
        if trimmed.starts_with("```") {
            if in_code {
                if !code_buf.is_empty() {
                    let block = code_buf.join("\n");
                    egui::Frame::new()
                        .fill(PARCHMENT_DIM)
                        .stroke(egui::Stroke::new(1.0_f32, WOOD_BORDER))
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(block)
                                    .font(egui::FontId::new(11.5, egui::FontFamily::Monospace))
                                    .color(WOOD_DARK),
                            );
                        });
                    ui.add_space(4.0);
                    code_buf.clear();
                }
                in_code = false;
            } else {
                in_code = true;
            }
            continue;
        }
        if in_code {
            code_buf.push(raw.to_string());
            continue;
        }
        if trimmed.is_empty() {
            num_idx = 0;
            ui.add_space(4.0);
            continue;
        }
        if is_md_divider(trimmed) {
            ui.add_space(4.0);
            let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, 0.0, WOOD_BORDER.gamma_multiply(0.45));
            ui.add_space(4.0);
            continue;
        }

        let (kind, clean) = strip_md_block_prefix(trimmed);
        let display = translator.get_or_request(clean, translate_enabled).to_string();

        match kind {
            "h1" => {
                num_idx = 0;
                ui.add_space(6.0);
                pixel_bold_label(ui, &display, 16.5, INK_PRIMARY);
                ui.add_space(2.0);
            }
            "h2" => {
                num_idx = 0;
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let (bar, _) = ui.allocate_exact_size(Vec2::new(4.0, 16.0), egui::Sense::hover());
                    ui.painter().rect_filled(bar, 1.0, JUNIMO_GREEN);
                    pixel_bold_label(ui, &display, 14.5, WOOD_DARK);
                });
                ui.add_space(2.0);
            }
            "h3" | "h4" => {
                num_idx = 0;
                ui.add_space(5.0);
                pixel_bold_label(ui, &display, 13.5, JUNIMO_LO);
                ui.add_space(1.0);
            }
            "quote" => {
                num_idx = 0;
                ui.horizontal(|ui| {
                    let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 16.0), egui::Sense::hover());
                    ui.painter().rect_filled(bar, 0.0, GOLD_COIN);
                    ui.label(build_inline_rich_job(&display, 12.0, INK_MUTED));
                });
            }
            "bullet" => {
                num_idx = 0;
                ui.horizontal_top(|ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new("▸").size(12.0).color(JUNIMO_GREEN));
                    ui.label(build_inline_rich_job(&display, 12.5, INK_PRIMARY));
                });
            }
            "num" => {
                num_idx += 1;
                ui.horizontal_top(|ui| {
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("{num_idx}.")).size(12.0).strong().color(WOOD_DARK));
                    ui.label(build_inline_rich_job(&display, 12.5, INK_PRIMARY));
                });
            }
            _ => {
                num_idx = 0;
                ui.label(build_inline_rich_job(&display, 12.5, INK_PRIMARY));
            }
        }
    }
}

#[cfg(test)]
mod wiki_header_tests {
    use super::*;

    fn painted_text(rects: &mut Vec<egui::Rect>, shape: &egui::Shape, text: &str) {
        match shape {
            egui::Shape::Text(shape) if shape.galley.text() == text => {
                rects.push(shape.galley.rect.translate(shape.pos.to_vec2()));
            }
            egui::Shape::Vec(shapes) => {
                for shape in shapes {
                    painted_text(rects, shape, text);
                }
            }
            _ => {}
        }
    }

    #[test]
    fn narrow_classic_wiki_scrolls_results_and_reveals_clicked_cached_source() {
        use crate::wiki::{AggregatedSearchGroup, WikiSearchHit};
        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        i18n::set_active_lang(AppLang::ZhHans);
        app.config.seen_view_guides.push("wiki".into());
        app.wiki.choose_source(None);
        app.wiki.query = "江岛".into();
        let sources = [("stardew_zh", "官方中文"), ("bwiki_zh", "BWIKI"), ("stardew_en", "Official EN")];
        app.wiki.search_groups = (0..10).map(|i| {
            let title = if i == 0 { "江岛".into() } else { format!("江岛条目{i}") };
            AggregatedSearchGroup {
                display_title: title.clone(), normalized_key: title.clone(),
                variants: sources.iter().map(|(id, tag)| WikiSearchHit {
                    source_id: (*id).into(), source_tag: (*tag).into(), title: title.clone(),
                    snippet: format!("Offline fixture result {i}: {}", "long excerpt ".repeat(10)),
                }).collect(),
            }
        }).collect();
        let page: crate::wiki::WikiPage = serde_json::from_value(serde_json::json!({
            "lang":"zh","source_id":"bwiki_zh","source_tag":"BWIKI","title":"江岛",
            "display_title":"BWIKI fixture article","source_url":"https://example.invalid/wiki",
            "fetched_at":0,"from_cache":true,"infobox":null,"sections":[],"image_urls":[],
            "blocks":[],"langlinks":{}
        })).unwrap();
        app.wiki.remember_test_page(&page);
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(328.0, 390.0));
        let mut frame_index = 0;
        let mut frame = |app: &mut JunimoApp, events| {
            let time = frame_index as f64 * 0.1;
            frame_index += 1;
            ctx.run(egui::RawInput { screen_rect: Some(bounds), time: Some(time), events, ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.render_wiki_view(ui));
            })
        };
        let visible = |output: &egui::FullOutput, text: &str| {
            output.shapes.iter().flat_map(|clipped| {
                let mut rects = Vec::new();
                painted_text(&mut rects, &clipped.shape, text);
                rects.into_iter().filter(move |r| clipped.clip_rect.contains(r.center()) && bounds.contains(r.center()))
                    .map(|r| r.center())
            }).next()
        };
        let wheel = |amount| vec![
            egui::Event::PointerMoved(egui::pos2(155.0, 295.0)),
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point, delta: Vec2::new(0.0, amount),
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let settle = |frame: &mut dyn FnMut(&mut JunimoApp, Vec<egui::Event>) -> egui::FullOutput, app: &mut JunimoApp| {
            for _ in 0..15 { frame(app, vec![]); }
            frame(app, vec![])
        };
        let initial = settle(&mut frame, &mut app);
        let search = visible(&initial, "搜索").unwrap();
        assert!(visible(&initial, "江岛条目9").is_none());
        frame(&mut app, wheel(-2000.0));
        let bottom = settle(&mut frame, &mut app);
        assert!(visible(&bottom, "江岛条目9").is_some(), "wheel must reach results beyond the viewport");
        assert_eq!(visible(&bottom, "搜索"), Some(search));
        frame(&mut app, wheel(2000.0));
        let top = settle(&mut frame, &mut app);
        let chip = visible(&top, "BWIKI").expect("first BWIKI result chip");
        let button = |pressed| egui::Event::PointerButton {
            pos: chip, button: egui::PointerButton::Primary, pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut app, vec![egui::Event::PointerMoved(chip), button(true)]);
        let clicked = frame(&mut app, vec![button(false)]);
        assert!(clicked.platform_output.commands.is_empty(), "must not launch an external browser");
        let article = settle(&mut frame, &mut app);
        assert_eq!(app.wiki.current_page.as_ref().unwrap().source_id, "bwiki_zh");
        assert!(visible(&article, "BWIKI fixture article").is_some(), "clicked source article should be revealed");
        assert_eq!(visible(&article, "搜索"), Some(search));
    }

    #[test]
    fn source_picker_is_clickable_after_restart_without_opening_an_article() {
        let config: AppConfig = serde_json::from_value(serde_json::json!({
            "wiki_enabled_sources":["stardew_en","sve_wiki_gg","ridgeside_wiki_gg"]
        })).unwrap();
        for locale in i18n::AppLang::all() {
            i18n::set_active_lang(locale);
            for width in [256.0, 780.0] {
                let mut wiki = WikiManager::new(WikiLang::En);
                wiki.sync_config(&config);
                let ctx = egui::Context::default();
                crate::theme::apply_stardew_theme(&ctx);
                let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 580.0));
                let frame = |wiki:&mut WikiManager, events| {
                    let mut buttons = Vec::new();
                    let _ = ctx.run(egui::RawInput { screen_rect: Some(bounds), events, ..Default::default() }, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            wiki_home(ui, wiki, |id, rect| buttons.push((id.map(str::to_owned),rect)));
                        });
                    });
                    buttons
                };
                let buttons = frame(&mut wiki, Vec::new());
                assert!(wiki.at_home && wiki.current_page.is_none() && !wiki.loading_page);
                assert_eq!(buttons.len(),4);
                for (i, (_, rect)) in buttons.iter().enumerate() {
                    assert!(bounds.contains_rect(*rect));
                    assert!(buttons.iter().skip(i+1).all(|(_,other)| !rect.intersects(*other)));
                }
                let pos = buttons.iter().find(|(id,_)|id.as_deref()==Some("sve_wiki_gg")).unwrap().1.center();
                let button = |pressed| egui::Event::PointerButton {
                    pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
                };
                frame(&mut wiki,vec![egui::Event::PointerMoved(pos), button(true), button(false)]);
                assert!(!wiki.at_home && wiki.single_source());
                assert_eq!(wiki.current_source().id, "sve_wiki_gg");
                assert!(!wiki.searching && !wiki.loading_page && wiki.current_page.is_none());
            }
        }
    }

    #[test]
    fn wiki_header_has_one_title_and_keeps_controls_clickable() {
        for locale in i18n::AppLang::all() {
            i18n::set_active_lang(locale);
            for (width, language) in [(250.0, WikiLang::En), (560.0, WikiLang::Zh), (780.0, WikiLang::Zh), (1070.0, WikiLang::En)] {
                let ctx = egui::Context::default();
                crate::theme::apply_stardew_theme(&ctx);
                let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 320.0));
                let actions = wiki_header_actions(language, true, true, true);
                let simplified = locale == AppLang::ZhHans;
                assert_eq!(actions.len(), if simplified { 3 } else { 2 });
                assert!(!wiki_header_actions(language, true, true, false)
                    .iter().any(|a| a.0 == WikiHeaderAction::SwitchLanguage));
                let frame = |events| {
                    let mut controls = Vec::new();
                    let mut clicked = None;
                    let output = ctx.run(egui::RawInput { screen_rect: Some(bounds), events, ..Default::default() }, |ctx| {
                        egui::CentralPanel::default().show(ctx, |ui| {
                            clicked = render_wiki_header(ui, &actions, |action, rect| controls.push((action, rect)));
                        });
                    });
                    (controls, clicked, output)
                };
                let (controls, clicked, out) = frame(Vec::new());
                assert!(clicked.is_none());
                assert_eq!(controls.len(), actions.len());
                let mut title = Vec::new();
                let mut switch = Vec::new();
                let switch_label = match language {
                    WikiLang::Zh => "切至 English",
                    WikiLang::En => "切至 中文",
                };
                let mut description = Vec::new();
                for shape in out.shapes {
                    painted_text(&mut switch, &shape.shape, i18n::localize_str(switch_label).as_ref());
                    painted_text(&mut title, &shape.shape, i18n::localize_str(WIKI_HEADER_TITLE).as_ref());
                    painted_text(&mut description, &shape.shape, i18n::localize_str("查阅物品、村民和地点。").as_ref());
                }
                assert_eq!(switch.is_empty(), !simplified, "locale {locale:?}, width {width}");
                assert_eq!(controls.iter().any(|(a,_)| *a == WikiHeaderAction::SwitchLanguage), simplified);
                assert_eq!(title.len(), 1, "locale {locale:?}, width {width}");
                assert!(description.is_empty(), "subtitle rendered at {locale:?}, width {width}");
                for (index, (action, rect)) in controls.iter().enumerate() {
                    assert!(bounds.contains_rect(*rect), "{action:?}: {rect:?}, locale {locale:?}, width {width}");
                    assert!(!title[0].intersects(*rect), "{action:?} overlapped title at {locale:?}, width {width}");
                    for (_, other) in &controls[index + 1..] {
                        assert!(!rect.intersects(*other), "{action:?} overlapped another action at {locale:?}, width {width}");
                    }
                }

                for &(action, _, _) in &actions {
                    let pos = controls.iter().find(|(candidate, _)| *candidate == action).unwrap().1.center();
                    let button = |pressed| egui::Event::PointerButton {
                        pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
                    };
                    let (_, clicked, _) = frame(vec![egui::Event::PointerMoved(pos), button(true), button(false)]);
                    assert_eq!(clicked, Some(action), "locale {locale:?}, width {width}");
                }
            }
        }
    }

    #[test]
    fn wiki_search_history_is_hidden_until_requested_and_remains_clickable() {
        let ctx = egui::Context::default();
        crate::theme::apply_stardew_theme(&ctx);
        let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(260.0, 320.0));
        let history = ["Sophia".to_owned(), "Iridium Bar".to_owned()];
        let frame = |events| {
            let mut result = WikiSearchIntent::default();
            let output = ctx.run(egui::RawInput { screen_rect: Some(bounds), events, ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    result = render_wiki_search(ui, &mut String::new(), &history, false);
                });
            });
            (result, output)
        };
        let find = |out: &egui::FullOutput, text| {
            let mut matches = Vec::new();
            for shape in &out.shapes { painted_text(&mut matches, &shape.shape, text); }
            matches.first().copied()
        };
        let press = |pos| {
            let button = |pressed| egui::Event::PointerButton {
                pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE,
            };
            vec![egui::Event::PointerMoved(pos), button(true), button(false)]
        };
        let (_, out) = frame(Vec::new());
        assert!(find(&out, "Sophia").is_none());
        let toggle = find(&out, "▾").expect("history chevron").center();
        let (_, _) = frame(press(toggle));
        let (_, out) = frame(Vec::new());
        let term = find(&out, "Sophia").expect("history menu appears only after click").center();
        assert_eq!(frame(press(term)).0.pick.as_deref(), Some("Sophia"));
        assert!(find(&frame(Vec::new()).1, "Sophia").is_none());
    }
}
