//! Merged sections: 「农场看板」 (live dashboard + save checkup) and 「工具棚」 (timelapse,
//! keybinds and troubleshooting tools), switched with pixel folder tabs above the page.

use super::*;
use crate::pixel_icons::{paint_pixel_icon_at, PixelIcon};
use crate::theme::{
    mix, notched_fill, pixel_box, slot_frame, PixelShapes, GOLD_COIN, GOLD_HI, PARCHMENT_CARD,
    WOOD_LIGHT, WOOD_MID, WOOD_OUTLINE,
};
use egui::{Align2, FontFamily, FontId, Pos2, Rect, Sense};

impl JunimoApp {
    /// 「农场看板」: live companion dashboard + offline save checkup in one place.
    pub(super) fn render_farm_board(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let tabs = [
            (PixelIcon::Calendar, "实时看板", "游戏开着时的实时数据"),
            (PixelIcon::Heart, "存档体检", "完美度、爷爷评价、运势预测"),
        ];
        let active = if self.view == ActiveView::Checkup { 1 } else { 0 };
        if let Some(i) = folder_tabs(ui, &tabs, active) {
            let v = if i == 0 { ActiveView::Dashboard } else { ActiveView::Checkup };
            if v != self.view {
                self.view = v;
                self.view_switched_at = Instant::now();
            }
        }
        if self.view == ActiveView::Checkup {
            self.render_checkup_view(ui);
        } else {
            self.render_dashboard_view(ui, ctx);
        }
    }

    /// 「工具棚」: the small standalone tools gathered under one roof.
    pub(super) fn render_tool_shed(&mut self, ui: &mut egui::Ui) {
        let tabs = [
            (PixelIcon::Camera, "延迟摄影", "农场布局与延迟摄影"),
            (PixelIcon::Sparkle, "Live Photo", "游戏实况照片截取与多端导出"),
            (PixelIcon::Keyboard, "快捷键", "按键占用与冲突"),
            (PixelIcon::Alert, "排障工具", "日志、故障方案库"),
        ];
        let active = match self.view {
            ActiveView::LivePhoto => 1,
            ActiveView::Keybinds => 2,
            ActiveView::Tools => 3,
            _ => 0,
        };
        if let Some(i) = folder_tabs(ui, &tabs, active) {
            let v = [
                ActiveView::Studio,
                ActiveView::LivePhoto,
                ActiveView::Keybinds,
                ActiveView::Tools,
            ][i];
            if v != self.view {
                self.view = v;
                self.view_switched_at = Instant::now();
            }
        }
        match self.view {
            ActiveView::LivePhoto => self.render_live_photo_view(ui),
            ActiveView::Keybinds => self.render_keybinds_heatmap_view(ui),
            ActiveView::Tools => self.render_troubleshoot_tools(ui),
            _ => self.render_timelapse_studio_view(ui),
        }
    }

    fn render_troubleshoot_tools(&mut self, ui: &mut egui::Ui) {
        page_header_banner(
            ui,
            PixelIcon::Alert,
            "排障工具",
            "SMAPI 日志短链 · 网页日志解析 · 常见故障方案库 · 开发者日志包",
            |_| {},
        );
        let uploading = self.shortlink_rx.is_some();
        let tools: [(PixelIcon, &str, &str, Color32); 4] = [
            (
                PixelIcon::Scroll,
                if uploading { "正在上传日志" } else { "生成日志短链" },
                "把本次 SMAPI 日志上传到 smapi.io，得到一个可以发给别人的链接",
                JUNIMO_GREEN,
            ),
            (
                PixelIcon::Search,
                "解析网页日志",
                "粘贴别人发来的 smapi.io/log 链接，在这里看健康评分和修复建议",
                Color32::from_rgb(64, 142, 204),
            ),
            (
                PixelIcon::Book,
                "常见故障方案库",
                "闪退、白屏、加载失败等常见问题，一步步对照排查",
                HONEY_GOLD,
            ),
            (
                PixelIcon::SaveBox,
                "导出开发者日志包",
                "把 JunimoBox 与 SMAPI 日志打包成一个文件，方便反馈问题",
                WOOD_DARK,
            ),
        ];
        let gap = 8.0;
        let w = ui.available_width();
        let cw = ((w - gap) / 2.0).floor();
        let ch = 112.0;
        let mut clicked: Option<usize> = None;
        for row in 0..2 {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for col in 0..2 {
                    let i = row * 2 + col;
                    let (icon, title, desc, accent) = tools[i];
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(if col == 0 { cw } else { w - cw - gap }, ch), Sense::click());
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    let hovered = resp.hovered();
                    let body = if hovered { r.translate(Vec2::new(0.0, -2.0)) } else { r };
                    let mut sh = PixelShapes::new();
                    notched_fill(&mut sh, r.translate(Vec2::new(0.0, 3.0)), DROP_SHADOW_C, 3.0);
                    slot_frame(&mut sh, body, PARCHMENT_CARD, if hovered { GOLD_COIN } else { WOOD_OUTLINE }, 2.0);
                    sh.xywh(body.left() + 3.0, body.top() + 3.0, 5.0, body.height() - 6.0, accent);
                    sh.paint(ui.painter());
                    let p = ui.painter();
                    if i == 0 && uploading {
                        crate::loading_anim::paint_hopping_junimo(ui, p, Pos2::new(body.left() + 36.0, body.top() + 50.0), 3.2);
                    } else {
                        paint_pixel_icon_at(p, icon, Pos2::new(body.left() + 20.0, body.top() + 18.0), 3.2);
                    }
                    let tx = body.left() + 66.0;
                    let f = FontId::new(17.0, FontFamily::Proportional);
                    p.text(Pos2::new(tx, body.top() + 30.0), Align2::LEFT_CENTER, title, f.clone(), INK_PRIMARY);
                    p.text(Pos2::new(tx + 0.9, body.top() + 30.0), Align2::LEFT_CENTER, title, f, INK_PRIMARY);
                    let g = p.layout(
                        desc.to_string(),
                        FontId::new(12.5, FontFamily::Proportional),
                        INK_MUTED,
                        body.right() - tx - 34.0,
                    );
                    p.galley(Pos2::new(tx, body.top() + 48.0), g, INK_MUTED);
                    if hovered {
                        p.text(
                            Pos2::new(body.right() - 16.0, body.center().y),
                            Align2::CENTER_CENTER,
                            "→",
                            FontId::new(18.0, FontFamily::Proportional),
                            accent,
                        );
                    }
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                }
            });
            ui.add_space(gap);
        }
        match clicked {
            Some(0) if self.shortlink_rx.is_none() => {
                let fallback_txt: String = self
                    .console_logs
                    .iter()
                    .map(|l| l.raw.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                self.shortlink_rx = Some(spawn_generate_smapi_shortlink(fallback_txt));
            }
            Some(1) => self.show_web_log_modal = true,
            Some(2) => self.show_bug_solutions_modal = true,
            Some(3) => self.export_dev_logs_now(),
            _ => {}
        }
    }
}

const DROP_SHADOW_C: Color32 = Color32::from_rgba_premultiplied(40, 18, 6, 70);

/// Pixel folder tabs sitting on top of the page; returns the clicked index.
pub(super) fn folder_tabs(ui: &mut egui::Ui, tabs: &[(PixelIcon, &str, &str)], active: usize) -> Option<usize> {
    let mut clicked = None;
    let h = 44.0;
    let w = ui.available_width();
    let tab_w = ((w - 6.0 * (tabs.len() as f32 - 1.0)) / tabs.len() as f32).min(230.0).floor();
    let (strip, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    // Shelf line the tabs stand on
    let mut sh = PixelShapes::new();
    sh.xywh(strip.left(), strip.bottom() - 3.0, w, 3.0, WOOD_OUTLINE);
    sh.paint(ui.painter());
    for (i, (icon, label, hint)) in tabs.iter().enumerate() {
        let x = strip.left() + i as f32 * (tab_w + 6.0);
        let is_active = i == active;
        let r = Rect::from_min_size(Pos2::new(x, strip.top() + if is_active { 0.0 } else { 5.0 }), Vec2::new(tab_w, h - if is_active { 0.0 } else { 5.0 }));
        let resp = ui
            .interact(r, ui.id().with(("folder_tab", i)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(*hint);
        let hovered = resp.hovered();
        let fill = if is_active {
            PARCHMENT_BG
        } else if hovered {
            WOOD_LIGHT
        } else {
            WOOD_MID
        };
        let mut sh = PixelShapes::new();
        // Tab body with only the top corners notched; the active tab merges into the shelf.
        pixel_box(&mut sh, r, fill, WOOD_OUTLINE, 2.0, 3.0);
        let inner = r.shrink(2.0);
        sh.rect(
            Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.top() + 2.0)),
            mix(fill, Color32::WHITE, 0.35),
        );
        if is_active {
            sh.xywh(r.left() + 2.0, r.bottom() - 4.0, r.width() - 4.0, 4.0, fill);
            sh.xywh(r.left() + 6.0, r.top() + 2.0, r.width() - 12.0, 3.0, GOLD_HI);
        } else {
            sh.rect(
                Rect::from_min_max(Pos2::new(inner.left(), inner.bottom() - 2.0), inner.max),
                mix(fill, WOOD_OUTLINE, 0.25),
            );
        }
        sh.paint(ui.painter());
        let p = ui.painter();
        paint_pixel_icon_at(p, *icon, Pos2::new(r.left() + 12.0, r.center().y - 10.0), 2.0);
        let label = i18n::localize_str(label);
        let f = FontId::new(15.0, FontFamily::Proportional);
        let fg = if is_active || hovered { INK_PRIMARY } else { PARCHMENT_HI };
        let pos = Pos2::new(r.left() + 40.0, r.center().y);
        if !is_active && !hovered {
            p.text(pos + Vec2::new(1.0, 1.0), Align2::LEFT_CENTER, label.as_ref(), f.clone(), WOOD_OUTLINE);
        }
        p.text(pos, Align2::LEFT_CENTER, label.as_ref(), f.clone(), fg);
        if is_active {
            p.text(pos + Vec2::new(0.9, 0.0), Align2::LEFT_CENTER, label.as_ref(), f, fg);
        }
        if resp.clicked() && !is_active {
            clicked = Some(i);
        }
    }
    ui.add_space(6.0);
    clicked
}
