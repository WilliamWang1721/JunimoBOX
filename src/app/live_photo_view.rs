//! Dedicated 「Live Photo」 studio tab inside 「工具棚」.
//! Synchronizes in-game Companion Mod countdown & recording with a hero pixel-art viewfinder,
//! a tactile vintage self-timer rotary dial, a collapsible secondary parameters menu,
//! and a fullscreen live playback & save-location review theater.

use super::*;
use crate::live_photo::{LivePhotoExportTargets, LivePhotoReadyJob, LivePhotoTriggerMode};
use crate::pixel_icons::{paint_pixel_icon_at, PixelIcon};
use crate::theme::{
    pixel_box, slot_frame, PixelShapes, GOLD_COIN, GOLD_HI, WOOD_OUTLINE,
};
use egui::{Align2, FontFamily, FontId, Pos2, Rect, Sense, Stroke};

const LIVE_CRIMSON: Color32 = Color32::from_rgb(220, 68, 62);
const LIVE_CRIMSON_HI: Color32 = Color32::from_rgb(246, 98, 88);
const LIVE_CRIMSON_LO: Color32 = Color32::from_rgb(152, 34, 30);
const IOS_BLUE: Color32 = Color32::from_rgb(56, 128, 214);
const IOS_BLUE_SOFT: Color32 = Color32::from_rgb(222, 238, 252);
const ANDROID_GREEN: Color32 = Color32::from_rgb(58, 156, 84);
const ANDROID_GREEN_SOFT: Color32 = Color32::from_rgb(222, 246, 228);

const DIAL_STOPS: [f32; 7] = [0.0, 2.0, 3.0, 5.0, 8.0, 10.0, 15.0];

fn countdown_mood(sec: f32) -> (&'static str, &'static str) {
    let s = sec.round() as i32;
    match s {
        ..=0 => ("瞬间抓拍", "按下即录，零延迟"),
        1..=2 => ("眨眼预备", "刚抬手就开拍"),
        3 => ("摆好 Pose", "3·2·1 微笑定格"),
        4..=6 => ("从容走位", "慢步入镜不慌张"),
        _ => ("全员集结", "大片级充裕准备"),
    }
}

impl JunimoApp {
    pub(super) fn render_live_photo_view(&mut self, ui: &mut egui::Ui) {
        let is_live = self.companion.is_live_save_loaded();
        let phase = self.live_photo_status.phase.clone();
        let is_busy = self.live_photo_status.is_busy();
        let is_exporting = self.live_photo_export_rx.is_some();

        page_header_banner(
            ui,
            PixelIcon::Sparkle,
            "Live Photo 实况摄影棚",
            |ui| {
                let status_label = if is_live {
                    format!(
                        "{} {}",
                        i18n::localize_str("● 已连接 ·"),
                        if self.config.enable_companion_live_photo {
                            self.config.live_photo_hotkey.as_str()
                        } else {
                            "已关闭"
                        }
                    )
                } else if self.companion.connected {
                    i18n::localize_str("请先载入存档").into_owned()
                } else {
                    format!(
                        "{} · {}",
                        i18n::localize_str("等待游戏"),
                        self.config.live_photo_hotkey
                    )
                };
                let (bg, fg) = if is_live {
                    (JUNIMO_SOFT, JUNIMO_LO)
                } else if self.companion.connected {
                    (HONEY_SOFT, WOOD_DARK)
                } else {
                    (PARCHMENT_DIM, INK_MUTED)
                };
                let badge_resp = ui
                    .scope(|ui| pixel_badge(ui, &status_label, bg, fg))
                    .response
                    .interact(Sense::click())
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(i18n::localize_str("点击打开快捷键热力图自定义快捷键"));
                if badge_resp.clicked() {
                    self.selected_keybind_cap =
                        crate::keybinds::normalize_key_cap(&self.config.live_photo_hotkey)
                            .into_iter()
                            .next();
                    self.view = ActiveView::Keybinds;
                }

                if pixel_chip_button(ui, "⚙ 设置", PixelBtnStyle::Parchment)
                    .on_hover_text(i18n::localize_str("快捷键、默认导出格式、导出目录与自动保存"))
                    .clicked()
                {
                    self.show_live_photo_settings_modal = true;
                }
            },
        );

        egui::ScrollArea::vertical()
            .id_salt("live_photo_studio_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let total_w = ui.available_width();
                let gap = 14.0;
                let stacked = total_w < 820.0;

                if stacked {
                    self.render_live_photo_hero_stage(ui, is_live, &phase, is_busy, is_exporting);
                    ui.add_space(10.0);
                    self.render_live_photo_side_dock(ui, is_busy);
                } else {
                    let left_w = ((total_w - gap) * 0.65).floor();
                    let right_w = (total_w - gap - left_w).max(270.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.allocate_ui_with_layout(
                            Vec2::new(left_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                self.render_live_photo_hero_stage(
                                    ui,
                                    is_live,
                                    &phase,
                                    is_busy,
                                    is_exporting,
                                );
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(right_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                self.render_live_photo_side_dock(ui, is_busy);
                            },
                        );
                    });
                }
            });
    }

    fn render_live_photo_hero_stage(
        &mut self,
        ui: &mut egui::Ui,
        is_live: bool,
        phase: &str,
        is_busy: bool,
        is_exporting: bool,
    ) {
        stardew_panel(ui, |ui| {
            let open_preview = self.paint_live_photo_viewfinder(ui, phase, is_exporting);
            if open_preview {
                if let Some(job) = self.live_photo_last_job.clone() {
                    self.open_live_photo_fullscreen_review(job);
                } else if self.live_photo_preview_tex.is_some() {
                    self.live_photo_fullscreen_open = true;
                }
            }

            ui.add_space(14.0);

            // Centered bespoke shutter release bar
            ui.vertical_centered(|ui| {
                let clicked = self.paint_shutter_release_button(ui, is_live, is_busy, is_exporting);
                if clicked {
                    if is_busy {
                        self.companion.cancel_live_photo();
                        self.live_photo_status.phase = "idle".to_string();
                        self.set_status("已取消 Live Photo 拍摄", false);
                    } else if !is_live {
                        self.set_status(
                            "请先启动星露谷并载入存档，伴生 MOD 将在游戏内同步录制实况画面",
                            true,
                        );
                    } else if !self.config.enable_companion_live_photo {
                        self.set_status("请先在「⚙ 设置」或「系统设置 → 伴生 MOD」中启用 Live Photo", true);
                    } else if !is_exporting {
                        self.trigger_save_action(PendingSaveAction::CompanionLivePhoto);
                    }
                }

                ui.add_space(6.0);
                let hint = i18n::localize_str("游戏内按 {key}：单击倒计时 · 双击直录")
                    .replace("{key}", &self.config.live_photo_hotkey);
                let resp = ui
                    .add(
                        egui::Label::new(RichText::new(hint).size(11.5).color(INK_MUTED))
                            .sense(Sense::click()),
                    )
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .on_hover_text(i18n::localize_str("点击自定义快捷键"));
                if resp.clicked() {
                    self.show_live_photo_settings_modal = true;
                }
            });

            if !self.live_photo_last_msg.is_empty() {
                ui.add_space(6.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(&self.live_photo_last_msg)
                            .size(12.0)
                            .color(JUNIMO_GREEN),
                    );
                });
            }
        });

        // Compact recent capture strip (only shown when a capture/export exists)
        if self.live_photo_last_result.is_some() || self.live_photo_last_job.is_some() {
            ui.add_space(10.0);
            stardew_panel(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    pixel_bold_label(ui, "最近拍摄", 14.0, INK_PRIMARY);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if let Some(job) = self.live_photo_last_job.clone() {
                            if !is_exporting
                                && pixel_chip_button(ui, "重新导出", PixelBtnStyle::Gold).clicked()
                            {
                                self.spawn_live_photo_export(job.clone(), None);
                            }
                            if pixel_chip_button(ui, "全屏预览", PixelBtnStyle::Green).clicked() {
                                self.open_live_photo_fullscreen_review(job);
                            }
                        }
                    });
                });

                if let Some(res) = self.live_photo_last_result.clone() {
                    ui.add_space(6.0);
                    if let Some(warn) = &res.warning {
                        ui.label(RichText::new(warn).size(11.0).color(BERRY_WARN));
                        ui.add_space(4.0);
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        for item in &res.outputs {
                            let (bg, fg) = match item.platform {
                                "iOS" => (IOS_BLUE_SOFT, IOS_BLUE),
                                "Android" => (ANDROID_GREEN_SOFT, ANDROID_GREEN),
                                "PC" => (HONEY_SOFT, WOOD_DARK),
                                _ => (PARCHMENT_DIM, INK_MUTED),
                            };
                            let chip_text = format!("{} · {}", item.platform, item.label);
                            let resp = ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(chip_text).size(11.5).color(fg),
                                    )
                                    .fill(bg)
                                    .stroke(Stroke::new(1.5_f32, WOOD_OUTLINE)),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(i18n::localize_str("点击在文件管理器中定位"));
                            if resp.clicked() {
                                Self::open_in_finder(&item.path);
                            }
                        }
                    });
                }
            });
        }
    }

    fn paint_shutter_release_button(
        &self,
        ui: &mut egui::Ui,
        is_live: bool,
        is_busy: bool,
        is_exporting: bool,
    ) -> bool {
        let btn_w = 212.0;
        let btn_h = 52.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(btn_w, btn_h), Sense::click());
        let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
        let hovered = resp.hovered();
        let pressed = resp.is_pointer_button_down_on();
        let lift = if pressed {
            2.0
        } else if hovered {
            -1.0
        } else {
            0.0
        };
        let r = rect.translate(Vec2::new(0.0, lift));

        let (fill, hi, lo, text_col, dot_col, label) = if is_busy {
            (
                LIVE_CRIMSON,
                LIVE_CRIMSON_HI,
                LIVE_CRIMSON_LO,
                Color32::WHITE,
                Color32::WHITE,
                i18n::localize_str("取消拍摄").into_owned(),
            )
        } else if is_live && !is_exporting {
            let lbl = if self.config.live_photo_countdown_sec <= 0.05 {
                i18n::localize_str("立即开拍").into_owned()
            } else {
                i18n::localize_str("拍一张").into_owned()
            };
            (
                LIVE_CRIMSON,
                LIVE_CRIMSON_HI,
                LIVE_CRIMSON_LO,
                Color32::WHITE,
                GOLD_HI,
                lbl,
            )
        } else {
            (
                Color32::from_rgb(184, 136, 78),
                Color32::from_rgb(214, 168, 108),
                Color32::from_rgb(126, 86, 44),
                Color32::from_rgb(255, 248, 232),
                GOLD_HI,
                if self.config.live_photo_countdown_sec <= 0.05 {
                    i18n::localize_str("立即开拍").into_owned()
                } else {
                    i18n::localize_str("拍一张").into_owned()
                },
            )
        };

        let mut sh = PixelShapes::new();
        // Ground drop shadow
        if !pressed {
            sh.rect(
                Rect::from_min_max(
                    Pos2::new(rect.left() + 2.0, rect.top() + 5.0),
                    Pos2::new(rect.right() - 2.0, rect.bottom() + 2.0),
                ),
                Color32::from_rgba_unmultiplied(32, 16, 8, 140),
            );
        }
        // Outer metallic gold-wood shutter housing
        pixel_box(&mut sh, r, fill, WOOD_OUTLINE, 3.0, 4.0);
        // Inner top highlight & bottom bevel
        sh.xywh(r.left() + 5.0, r.top() + 4.0, r.width() - 10.0, 4.0, hi);
        sh.xywh(r.left() + 5.0, r.bottom() - 8.0, r.width() - 10.0, 4.0, lo);
        sh.paint(ui.painter());

        let p = ui.painter();
        // Left tactile shutter aperture ring
        let ring_center = Pos2::new(r.left() + 34.0, r.center().y - 1.0);
        p.circle_stroke(ring_center, 11.5, Stroke::new(2.5_f32, Color32::from_rgba_unmultiplied(255, 244, 220, 225)));
        if is_busy {
            p.rect_filled(Rect::from_center_size(ring_center, Vec2::splat(9.0)), 1.5, dot_col);
        } else {
            p.circle_filled(ring_center, 6.5, dot_col);
        }

        // Concise bold action text
        p.text(
            Pos2::new(r.center().x + 6.0, r.center().y - 1.0),
            Align2::CENTER_CENTER,
            label,
            FontId::new(17.5, FontFamily::Proportional),
            text_col,
        );

        // Subtle countdown tag on right edge when idle with countdown > 0
        if !is_busy && self.config.live_photo_countdown_sec > 0.05 {
            let tag = format!("{:.0}s", self.config.live_photo_countdown_sec);
            let tag_rect = Rect::from_center_size(
                Pos2::new(r.right() - 28.0, r.center().y - 1.0),
                Vec2::new(30.0, 20.0),
            );
            p.rect_filled(tag_rect, 4.0, Color32::from_rgba_unmultiplied(28, 10, 8, 130));
            p.text(
                tag_rect.center(),
                Align2::CENTER_CENTER,
                tag,
                FontId::new(11.5, FontFamily::Proportional),
                GOLD_HI,
            );
        }

        resp.clicked()
    }

    fn paint_live_photo_viewfinder(
        &mut self,
        ui: &mut egui::Ui,
        phase: &str,
        is_exporting: bool,
    ) -> bool {
        let w = ui.available_width();
        let h = (w * 0.56).clamp(260.0, 390.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
        let mut request_fullscreen = false;

        // Dark camera viewfinder backdrop with crisp wooden pixel bezel
        let mut sh = PixelShapes::new();
        pixel_box(
            &mut sh,
            rect,
            Color32::from_rgb(26, 15, 10),
            WOOD_OUTLINE,
            3.0,
            4.0,
        );
        let inner = rect.shrink(7.0);
        sh.rect(inner, Color32::from_rgb(34, 21, 15));
        sh.paint(ui.painter());

        let has_preview = !matches!(phase, "countdown" | "recording" | "saving")
            && !is_exporting
            && self.live_photo_preview_tex.is_some();

        if has_preview {
            if let Some(tex) = &self.live_photo_preview_tex {
                let tsize = tex.size_vec2();
                if tsize.x > 0.0 && tsize.y > 0.0 {
                    let scale = (inner.width() / tsize.x).min(inner.height() / tsize.y);
                    let draw_sz = tsize * scale;
                    let draw_rect = Rect::from_center_size(inner.center(), draw_sz);
                    ui.painter().image(
                        tex.id(),
                        draw_rect,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
            }
            if resp.clicked() {
                request_fullscreen = true;
            }
        }

        let p = ui.painter();
        // Viewfinder corner reticles
        let ret_col = match phase {
            "recording" => LIVE_CRIMSON,
            "countdown" => GOLD_HI,
            _ => Color32::from_rgba_unmultiplied(242, 198, 118, 195),
        };
        let arm = 20.0;
        let pad = 14.0;
        let rl = inner.left() + pad;
        let rr = inner.right() - pad;
        let rt = inner.top() + pad;
        let rb = inner.bottom() - pad;
        let st = Stroke::new(2.5_f32, ret_col);
        p.line_segment([Pos2::new(rl, rt + arm), Pos2::new(rl, rt)], st);
        p.line_segment([Pos2::new(rl, rt), Pos2::new(rl + arm, rt)], st);
        p.line_segment([Pos2::new(rr - arm, rt), Pos2::new(rr, rt)], st);
        p.line_segment([Pos2::new(rr, rt), Pos2::new(rr, rt + arm)], st);
        p.line_segment([Pos2::new(rl, rb - arm), Pos2::new(rl, rb)], st);
        p.line_segment([Pos2::new(rl, rb), Pos2::new(rl + arm, rb)], st);
        p.line_segment([Pos2::new(rr - arm, rb), Pos2::new(rr, rb)], st);
        p.line_segment([Pos2::new(rr, rb), Pos2::new(rr, rb - arm)], st);

        // Top-left live pill & top-right compact spec pill
        let top_pill = match phase {
            "countdown" => {
                if self.live_photo_status.mode == "stop_at_countdown" {
                    ("● LIVE 录制中", LIVE_CRIMSON)
                } else {
                    ("◎ LIVE 倒计时", GOLD_HI)
                }
            }
            "recording" => ("● LIVE REC", LIVE_CRIMSON),
            "saving" => ("◎ 落盘中…", GOLD_HI),
            _ if is_exporting => ("◎ 导出中…", GOLD_HI),
            _ => ("◎ LIVE", GOLD_COIN),
        };
        let pill_rect = Rect::from_min_size(Pos2::new(rl + 6.0, rt + 4.0), Vec2::new(108.0, 24.0));
        p.rect_filled(pill_rect, 4.0, Color32::from_rgba_unmultiplied(20, 10, 6, 205));
        p.text(
            pill_rect.center(),
            Align2::CENTER_CENTER,
            i18n::localize_str(top_pill.0).as_ref(),
            FontId::new(12.0, FontFamily::Proportional),
            top_pill.1,
        );

        let spec_str = format!(
            "{:.1}s · {}fps",
            self.config.live_photo_duration_sec, self.config.live_photo_fps
        );
        let spec_rect = Rect::from_min_size(Pos2::new(rr - 106.0, rt + 4.0), Vec2::new(100.0, 24.0));
        p.rect_filled(spec_rect, 4.0, Color32::from_rgba_unmultiplied(20, 10, 6, 205));
        p.text(
            spec_rect.center(),
            Align2::CENTER_CENTER,
            spec_str,
            FontId::new(11.5, FontFamily::Proportional),
            Color32::from_rgb(245, 228, 194),
        );

        // Center stage content by state
        if phase == "countdown" {
            let rem_ms = self.live_photo_status.countdown_remaining_ms;
            let total_ms = self.live_photo_status.countdown_total_ms.max(1);
            let sec_num = ((rem_ms as f32) / 1000.0).ceil().max(1.0) as u32;
            let is_stop_mode = self.live_photo_status.mode == "stop_at_countdown";
            let num_col = if is_stop_mode { LIVE_CRIMSON } else { GOLD_HI };

            p.text(
                inner.center() - Vec2::new(0.0, 22.0),
                Align2::CENTER_CENTER,
                format!("{sec_num}"),
                FontId::new(72.0, FontFamily::Proportional),
                num_col,
            );
            p.text(
                inner.center() + Vec2::new(0.0, 32.0),
                Align2::CENTER_CENTER,
                i18n::localize_str(if is_stop_mode {
                    "正在录制 · 归零自动定格"
                } else {
                    "游戏同步倒计时中 · 双击快捷键可立即开录"
                })
                .as_ref(),
                FontId::new(13.0, FontFamily::Proportional),
                Color32::from_rgb(255, 242, 214),
            );

            let bar_w = (inner.width() * 0.6).min(320.0);
            let bar_rect = Rect::from_center_size(
                inner.center() + Vec2::new(0.0, 58.0),
                Vec2::new(bar_w, 8.0),
            );
            p.rect_filled(bar_rect, 3.0, Color32::from_rgb(76, 46, 28));
            let pct = (rem_ms as f32 / total_ms as f32).clamp(0.0, 1.0);
            let fill = Rect::from_min_size(
                bar_rect.min,
                Vec2::new(bar_rect.width() * pct, bar_rect.height()),
            );
            p.rect_filled(fill, 3.0, num_col);
            ui.ctx().request_repaint_after(Duration::from_millis(60));
        } else if phase == "recording" {
            let el_ms = self.live_photo_status.recording_elapsed_ms;
            let tot_ms = self.live_photo_status.recording_total_ms.max(1);
            p.text(
                inner.center() - Vec2::new(0.0, 18.0),
                Align2::CENTER_CENTER,
                format!("{:.1}s / {:.1}s", el_ms as f32 / 1000.0, tot_ms as f32 / 1000.0),
                FontId::new(42.0, FontFamily::Proportional),
                LIVE_CRIMSON,
            );
            p.text(
                inner.center() + Vec2::new(0.0, 24.0),
                Align2::CENTER_CENTER,
                i18n::localize_str("正在采集游戏实况 · 已捕获 {n} 帧")
                    .replace("{n}", &self.live_photo_status.captured_frames.to_string()),
                FontId::new(13.0, FontFamily::Proportional),
                Color32::from_rgb(255, 232, 228),
            );
            let bar_w = (inner.width() * 0.6).min(320.0);
            let bar_rect = Rect::from_center_size(
                inner.center() + Vec2::new(0.0, 50.0),
                Vec2::new(bar_w, 8.0),
            );
            p.rect_filled(bar_rect, 3.0, Color32::from_rgb(84, 34, 30));
            let pct = (el_ms as f32 / tot_ms as f32).clamp(0.0, 1.0);
            let fill = Rect::from_min_size(
                bar_rect.min,
                Vec2::new(bar_rect.width() * pct, bar_rect.height()),
            );
            p.rect_filled(fill, 3.0, LIVE_CRIMSON);
            ui.ctx().request_repaint_after(Duration::from_millis(60));
        } else if phase == "saving" || is_exporting {
            crate::loading_anim::paint_hopping_junimo(
                ui,
                p,
                inner.center() - Vec2::new(0.0, 18.0),
                4.0,
            );
            p.text(
                inner.center() + Vec2::new(0.0, 32.0),
                Align2::CENTER_CENTER,
                i18n::localize_str(if is_exporting {
                    "正在封装实况照片…"
                } else {
                    "正在读取实况画面…"
                })
                .as_ref(),
                FontId::new(13.5, FontFamily::Proportional),
                Color32::from_rgb(255, 240, 206),
            );
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        } else if has_preview {
            // Subtle bottom-right fullscreen hint pill over preview
            let fs_rect = Rect::from_min_size(
                Pos2::new(rr - 104.0, rb - 28.0),
                Vec2::new(98.0, 24.0),
            );
            p.rect_filled(fs_rect, 4.0, Color32::from_rgba_unmultiplied(20, 10, 6, 210));
            p.text(
                fs_rect.center(),
                Align2::CENTER_CENTER,
                i18n::localize_str("点击全屏").as_ref(),
                FontId::new(11.5, FontFamily::Proportional),
                GOLD_HI,
            );
        } else {
            // Subtle center crosshair + vintage camera mark
            let c = inner.center();
            let cross_col = Color32::from_rgba_unmultiplied(242, 198, 118, 65);
            p.line_segment([c - Vec2::new(14.0, 0.0), c + Vec2::new(14.0, 0.0)], Stroke::new(1.5_f32, cross_col));
            p.line_segment([c - Vec2::new(0.0, 14.0), c + Vec2::new(0.0, 14.0)], Stroke::new(1.5_f32, cross_col));
            paint_pixel_icon_at(p, PixelIcon::Camera, c - Vec2::new(18.0, 44.0), 3.6);
            p.text(
                c + Vec2::new(0.0, 16.0),
                Align2::CENTER_CENTER,
                i18n::localize_str("星露谷实况取景框").as_ref(),
                FontId::new(16.0, FontFamily::Proportional),
                Color32::from_rgb(255, 244, 218),
            );
            p.text(
                c + Vec2::new(0.0, 40.0),
                Align2::CENTER_CENTER,
                i18n::localize_str("拍摄完成后将自动全屏预览，挑选心仪位置保存").as_ref(),
                FontId::new(11.5, FontFamily::Proportional),
                Color32::from_rgb(208, 184, 146),
            );
        }

        request_fullscreen
    }

    fn render_live_photo_side_dock(&mut self, ui: &mut egui::Ui, is_busy: bool) {
        let mut config_changed = false;

        // 1. Tactile Vintage Self-Timer Rotary Dial (Interactive Countdown Control)
        stardew_panel(ui, |ui| {
            let (mood_title, mood_sub) = countdown_mood(self.config.live_photo_countdown_sec);
            ui.horizontal(|ui| {
                pixel_bold_label(ui, mood_title, 15.0, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let delay_badge = if self.config.live_photo_countdown_sec <= 0.05 {
                        "0s 直录".to_string()
                    } else {
                        format!("{:.0}s 延时", self.config.live_photo_countdown_sec)
                    };
                    pixel_badge(ui, &delay_badge, HONEY_SOFT, WOOD_DARK);
                });
            });
            ui.label(
                RichText::new(i18n::localize_str(mood_sub).as_ref())
                    .size(11.5)
                    .color(INK_MUTED),
            );
            ui.add_space(6.0);

            if self.paint_shutter_timer_dial(ui, !is_busy) {
                config_changed = true;
            }
        });

        ui.add_space(10.0);

        // 2. Compact Duration + Minimal Frame Card
        stardew_panel(ui, |ui| {
            // Duration segmented pills (no redundant fine slider)
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "录制时长", 13.5, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("{:.1}s", self.config.live_photo_duration_sec))
                            .size(12.0)
                            .strong()
                            .color(JUNIMO_LO),
                    );
                });
            });
            ui.add_space(5.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for sec in [1.5f32, 3.0, 5.0, 8.0] {
                    let sel = (self.config.live_photo_duration_sec - sec).abs() < 0.05;
                    let lbl = if (sec - sec.round()).abs() < 0.05 {
                        format!("{sec:.0}s")
                    } else {
                        format!("{sec:.1}s")
                    };
                    if pixel_chip_button(
                        ui,
                        &lbl,
                        if sel {
                            PixelBtnStyle::Green
                        } else {
                            PixelBtnStyle::Parchment
                        },
                    )
                    .clicked()
                        && !is_busy
                    {
                        self.config.live_photo_duration_sec = sec;
                        config_changed = true;
                    }
                }
            });

            ui.add_space(10.0);
            ui.separator();
            ui.add_space(8.0);

            // Minimal Frame control (zero verbose prose)
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "相框", 13.5, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if toggle_switch(ui, self.config.live_photo_add_frame).clicked() {
                        self.config.live_photo_add_frame = !self.config.live_photo_add_frame;
                        self.config.save();
                    }
                });
            });

            if self.config.live_photo_add_frame {
                ui.add_space(6.0);
                let has_custom = self
                    .config
                    .live_photo_custom_frame_path
                    .as_deref()
                    .map(|p| p.is_file())
                    .unwrap_or(false);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if pixel_chip_button(
                        ui,
                        "木框",
                        if !has_custom {
                            PixelBtnStyle::Green
                        } else {
                            PixelBtnStyle::Parchment
                        },
                    )
                    .clicked()
                    {
                        self.config.live_photo_custom_frame_path = None;
                        self.config.save();
                    }
                    if pixel_chip_button(
                        ui,
                        if has_custom { "更换 PNG…" } else { "自定义 PNG…" },
                        if has_custom {
                            PixelBtnStyle::Gold
                        } else {
                            PixelBtnStyle::Parchment
                        },
                    )
                    .clicked()
                    {
                        if let Some(file) = rfd::FileDialog::new()
                            .set_title(i18n::localize_str("选择透明镂空 PNG 相框").as_ref())
                            .add_filter("PNG", &["png"])
                            .pick_file()
                        {
                            self.config.live_photo_custom_frame_path = Some(file);
                            self.config.save();
                        }
                    }
                });
                if !has_custom {
                    ui.add_space(5.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.live_photo_custom_caption)
                            .desired_width(ui.available_width())
                            .hint_text(i18n::localize_str("底栏水印（留空自动填游戏日期）").as_ref()),
                    );
                }
            }
        });

        ui.add_space(10.0);

        // 3. Collapsible Secondary Menu (FPS, Hide HUD, Trigger Mode, Custom Format Override)
        stardew_panel(ui, |ui| {
            let arrow = if self.live_photo_advanced_open { "▾" } else { "▸" };
            let header_resp = ui
                .horizontal(|ui| {
                    let btn = ui
                        .add(
                            egui::Label::new(
                                RichText::new(format!("{arrow} {}", i18n::localize_str("高级参数")))
                                    .size(13.5)
                                    .strong()
                                    .color(INK_PRIMARY),
                            )
                            .sense(Sense::click()),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let summary = format!(
                            "{}fps · {}",
                            self.config.live_photo_fps,
                            i18n::localize_str(if self.config.live_photo_hide_hud {
                                "无UI"
                            } else {
                                "含UI"
                            })
                        );
                        ui.label(RichText::new(summary).size(11.0).color(INK_MUTED));
                    });
                    btn
                })
                .inner;
            if header_resp.clicked() {
                self.live_photo_advanced_open = !self.live_photo_advanced_open;
            }

            if self.live_photo_advanced_open {
                ui.add_space(8.0);
                // Frame rate
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(i18n::localize_str("帧率").as_ref()).size(12.0).color(INK_MUTED));
                    for fps in [15u8, 20, 24] {
                        let sel = self.config.live_photo_fps == fps;
                        if pixel_chip_button(
                            ui,
                            &format!("{fps}"),
                            if sel {
                                PixelBtnStyle::Gold
                            } else {
                                PixelBtnStyle::Parchment
                            },
                        )
                        .clicked()
                            && !is_busy
                        {
                            self.config.live_photo_fps = fps;
                            config_changed = true;
                        }
                    }
                });

                ui.add_space(6.0);
                // Pure no-UI toggle
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(i18n::localize_str("纯净无 UI").as_ref())
                            .size(12.0)
                            .color(INK_PRIMARY),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, self.config.live_photo_hide_hud).clicked() && !is_busy {
                            self.config.live_photo_hide_hud = !self.config.live_photo_hide_hud;
                            config_changed = true;
                        }
                    });
                });

                ui.add_space(6.0);
                // Countdown trigger mode
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(i18n::localize_str("触发时机").as_ref())
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                    for (mode, short_lbl) in [
                        (LivePhotoTriggerMode::StartAfterCountdown, "归零开录"),
                        (LivePhotoTriggerMode::StopAtCountdown, "归零定格"),
                    ] {
                        let sel = self.config.live_photo_trigger_mode == mode;
                        if pixel_chip_button(
                            ui,
                            short_lbl,
                            if sel {
                                PixelBtnStyle::Green
                            } else {
                                PixelBtnStyle::Parchment
                            },
                        )
                        .clicked()
                            && !is_busy
                        {
                            self.config.live_photo_trigger_mode = mode;
                            config_changed = true;
                        }
                    }
                });

                ui.add_space(6.0);
                // Temporary export format override
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(i18n::localize_str("导出格式").as_ref())
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                    if pixel_chip_button(
                        ui,
                        if self.live_photo_use_custom_export {
                            "临时自定义"
                        } else {
                            "跟随默认"
                        },
                        if self.live_photo_use_custom_export {
                            PixelBtnStyle::Gold
                        } else {
                            PixelBtnStyle::Parchment
                        },
                    )
                    .clicked()
                    {
                        if !self.live_photo_use_custom_export {
                            let (i, a, m) = self.config.live_photo_default_format.to_flags();
                            self.live_photo_custom_ios = i;
                            self.live_photo_custom_android = a;
                            self.live_photo_custom_mp4 = m;
                        }
                        self.live_photo_use_custom_export = !self.live_photo_use_custom_export;
                    }
                });
                if self.live_photo_use_custom_export {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        for (flag, name) in [
                            (&mut self.live_photo_custom_ios, "iOS"),
                            (&mut self.live_photo_custom_android, "Android"),
                            (&mut self.live_photo_custom_mp4, "MP4"),
                        ] {
                            let lbl = if *flag {
                                format!("● {name}")
                            } else {
                                name.to_string()
                            };
                            if pixel_chip_button(
                                ui,
                                &lbl,
                                if *flag {
                                    PixelBtnStyle::Green
                                } else {
                                    PixelBtnStyle::Parchment
                                },
                            )
                            .clicked()
                            {
                                *flag = !*flag;
                            }
                        }
                    });
                }
            }
        });

        if config_changed {
            self.config.save();
            self.sync_live_photo_config_to_companion();
        }
    }

    /// Custom-painted tactile mechanical camera self-timer rotary dial.
    /// Supports dragging, scroll wheel stepping, clicking detent ticks, and -/+ clickers.
    fn paint_shutter_timer_dial(&mut self, ui: &mut egui::Ui, enabled: bool) -> bool {
        let mut changed = false;
        let w = ui.available_width();
        let h = 122.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click_and_drag());
        let resp = if enabled {
            resp.on_hover_cursor(CursorIcon::Grab)
        } else {
            resp
        };

        // Mechanical dial housing
        let mut sh = PixelShapes::new();
        slot_frame(&mut sh, rect, Color32::from_rgb(42, 26, 17), WOOD_OUTLINE, 2.0);
        sh.paint(ui.painter());

        let center = Pos2::new(rect.center().x, rect.top() + 82.0);
        let radius = (w * 0.29).clamp(42.0, 54.0);

        // Side mechanical - / + step zones
        let minus_rect = Rect::from_center_size(
            Pos2::new(rect.left() + 24.0, center.y),
            Vec2::new(28.0, 28.0),
        );
        let plus_rect = Rect::from_center_size(
            Pos2::new(rect.right() - 24.0, center.y),
            Vec2::new(28.0, 28.0),
        );

        let cur = self.config.live_photo_countdown_sec.clamp(0.0, 15.0);
        let mut next = cur;

        if enabled {
            // Drag left/right to rotate dial
            if resp.dragged() {
                let delta = resp.drag_delta().x;
                if delta.abs() > 0.1 {
                    next = (cur + delta * 0.08).clamp(0.0, 15.0);
                }
            } else if resp.drag_stopped() {
                next = cur.round().clamp(0.0, 15.0);
                changed = true;
            }
            // Mouse wheel stepping over dial
            if resp.hovered() {
                let scroll_y = ui.input(|i| i.raw_scroll_delta.y);
                if scroll_y.abs() > 1.0 {
                    let step = if scroll_y > 0.0 { 1.0 } else { -1.0 };
                    next = (cur.round() + step).clamp(0.0, 15.0);
                    changed = true;
                }
            }
            // Click detection: - / + buttons or nearest detent stop
            if resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    if minus_rect.contains(pos) {
                        next = (cur.round() - 1.0).clamp(0.0, 15.0);
                        changed = true;
                    } else if plus_rect.contains(pos) {
                        next = (cur.round() + 1.0).clamp(0.0, 15.0);
                        changed = true;
                    } else {
                        // Map click angle along upper semicircle (PI..=0) to nearest detent stop
                        let v = pos - center;
                        let angle = (-v.y).atan2(v.x); // 0 at right, PI at left
                        let norm = (1.0 - (angle / std::f32::consts::PI)).clamp(0.0, 1.0);
                        let raw_sec = norm * 15.0;
                        // Snap to nearest preset stop if close, otherwise round integer
                        let nearest_stop = DIAL_STOPS
                            .iter()
                            .copied()
                            .min_by(|a, b| (a - raw_sec).abs().total_cmp(&(b - raw_sec).abs()))
                            .unwrap_or(raw_sec.round());
                        next = if (nearest_stop - raw_sec).abs() <= 1.2 {
                            nearest_stop
                        } else {
                            raw_sec.round().clamp(0.0, 15.0)
                        };
                        changed = true;
                    }
                }
            }
        }

        if (next - cur).abs() > 0.01 {
            self.config.live_photo_countdown_sec = next;
            if !resp.dragged() {
                changed = true;
            }
        }

        let p = ui.painter();
        let display_sec = self.config.live_photo_countdown_sec.round().clamp(0.0, 15.0);

        // Draw semicircular brass track (left = 0s, right = 15s)
        let steps = 30;
        let active_frac = (self.config.live_photo_countdown_sec / 15.0).clamp(0.0, 1.0);
        for i in 0..steps {
            let t0 = i as f32 / steps as f32;
            let t1 = (i + 1) as f32 / steps as f32;
            let a0 = std::f32::consts::PI * (1.0 - t0);
            let a1 = std::f32::consts::PI * (1.0 - t1);
            let p0 = center + Vec2::new(a0.cos(), -a0.sin()) * radius;
            let p1 = center + Vec2::new(a1.cos(), -a1.sin()) * radius;
            let col = if t1 <= active_frac + 0.001 {
                GOLD_HI
            } else {
                Color32::from_rgb(94, 62, 42)
            };
            p.line_segment([p0, p1], Stroke::new(4.5_f32, col));
        }

        // Detent tick marks & labels
        for &stop in &DIAL_STOPS {
            let frac = stop / 15.0;
            let a = std::f32::consts::PI * (1.0 - frac);
            let dir = Vec2::new(a.cos(), -a.sin());
            let inner_pt = center + dir * (radius - 6.0);
            let outer_pt = center + dir * (radius + 5.0);
            let is_sel = (display_sec - stop).abs() < 0.5;
            p.line_segment(
                [inner_pt, outer_pt],
                Stroke::new(
                    if is_sel { 2.5_f32 } else { 1.5_f32 },
                    if is_sel {
                        GOLD_HI
                    } else {
                        Color32::from_rgb(176, 142, 104)
                    },
                ),
            );
            let lbl_pt = center + dir * (radius + 15.0);
            p.text(
                lbl_pt,
                Align2::CENTER_CENTER,
                format!("{stop:.0}"),
                FontId::new(if is_sel { 11.0 } else { 9.5 }, FontFamily::Proportional),
                if is_sel {
                    GOLD_HI
                } else {
                    Color32::from_rgb(184, 158, 126)
                },
            );
        }

        // Glowing brass pointer knob on the arc
        let ptr_a = std::f32::consts::PI * (1.0 - active_frac);
        let ptr_dir = Vec2::new(ptr_a.cos(), -ptr_a.sin());
        let knob_pos = center + ptr_dir * radius;
        p.line_segment(
            [center + ptr_dir * 16.0, knob_pos],
            Stroke::new(2.5_f32, GOLD_COIN),
        );
        p.circle_filled(knob_pos, 6.0, GOLD_HI);
        p.circle_stroke(knob_pos, 6.0, Stroke::new(1.5_f32, WOOD_OUTLINE));

        // Center shutter hub readout
        p.circle_filled(center, 22.0, Color32::from_rgb(28, 16, 10));
        p.circle_stroke(center, 22.0, Stroke::new(2.0_f32, GOLD_COIN));
        p.text(
            center,
            Align2::CENTER_CENTER,
            format!("{display_sec:.0}s"),
            FontId::new(15.5, FontFamily::Proportional),
            Color32::from_rgb(255, 244, 212),
        );

        // - / + tactile clicker buttons
        for (r, sym) in [(minus_rect, "−"), (plus_rect, "+")] {
            let hov = enabled && resp.hover_pos().is_some_and(|hp| r.contains(hp));
            p.rect_filled(
                r,
                4.0,
                if hov {
                    Color32::from_rgb(92, 58, 36)
                } else {
                    Color32::from_rgb(62, 38, 24)
                },
            );
            p.rect_stroke(r, 4.0, Stroke::new(1.5_f32, GOLD_COIN), egui::StrokeKind::Inside);
            p.text(
                r.center(),
                Align2::CENTER_CENTER,
                sym,
                FontId::new(15.0, FontFamily::Proportional),
                GOLD_HI,
            );
        }

        changed
    }

    /// Opens the fullscreen Live Photo preview theater and asynchronously loads
    /// the captured frames for smooth in-app playback before the user decides where to save.
    pub(super) fn open_live_photo_fullscreen_review(&mut self, job: LivePhotoReadyJob) {
        self.live_photo_last_job = Some(job.clone());
        self.live_photo_fullscreen_open = true;
        self.live_photo_fullscreen_playing = true;
        self.live_photo_fullscreen_frame_idx = 0;
        self.live_photo_fullscreen_last_tick = Instant::now();
        if self.live_photo_fullscreen_save_dir.is_none() {
            self.live_photo_fullscreen_save_dir = Some(
                crate::live_photo::resolve_live_photo_output_dir(
                    self.config.live_photo_export_dir.as_deref(),
                    self.config.default_save_dir.as_deref(),
                ),
            );
        }
        // Sync format checkboxes from default format when opening a new capture
        if !self.live_photo_use_custom_export {
            let (i, a, m) = self.config.live_photo_default_format.to_flags();
            self.live_photo_custom_ios = i;
            self.live_photo_custom_android = a;
            self.live_photo_custom_mp4 = m;
        }
        self.live_photo_fullscreen_framed = self.config.live_photo_add_frame;
        self.spawn_live_photo_preview_loader(job);
    }

    fn spawn_live_photo_preview_loader(&mut self, job: LivePhotoReadyJob) {
        let add_frame = self.live_photo_fullscreen_framed;
        let caption = self.live_photo_custom_caption.clone();
        let custom_frame = self
            .config
            .live_photo_custom_frame_path
            .clone()
            .filter(|p| p.is_file());
        let job_id = job.job_id.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.live_photo_fullscreen_frames.clear();
        self.live_photo_fullscreen_frames_rx = Some(rx);
        std::thread::spawn(move || {
            let res = crate::live_photo::load_live_photo_preview_frames(
                &job,
                add_frame,
                &caption,
                custom_frame.as_deref(),
                1280,
            )
            .map(|frames| (job_id, frames));
            let _ = tx.send(res);
        });
    }

    /// Fullscreen Live Photo review theater: plays the newly captured Live Photo directly,
    /// lets the user toggle frame/format, choose a save directory, and save on demand.
    pub(super) fn render_live_photo_fullscreen_modal(&mut self, ctx: &egui::Context) {
        if !self.live_photo_fullscreen_open {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.live_photo_fullscreen_open = false;
            return;
        }

        let screen = ctx.screen_rect();
        let is_exporting = self.live_photo_export_rx.is_some();
        let job_opt = self.live_photo_last_job.clone();
        let fps = job_opt
            .as_ref()
            .map(|j| j.fps.clamp(8, 30))
            .unwrap_or(self.config.live_photo_fps.clamp(8, 30));

        // Advance playback frame smoothly
        if self.live_photo_fullscreen_playing && self.live_photo_fullscreen_frames.len() > 1 {
            let frame_dur = Duration::from_secs_f32(1.0 / fps as f32);
            if self.live_photo_fullscreen_last_tick.elapsed() >= frame_dur {
                self.live_photo_fullscreen_last_tick = Instant::now();
                self.live_photo_fullscreen_frame_idx =
                    (self.live_photo_fullscreen_frame_idx + 1) % self.live_photo_fullscreen_frames.len();
            }
            ctx.request_repaint_after(Duration::from_millis(33));
        } else if self.live_photo_fullscreen_frames_rx.is_some() || is_exporting {
            ctx.request_repaint_after(Duration::from_millis(60));
        }

        egui::Area::new(egui::Id::new("lp_fullscreen_theater"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                ui.set_min_size(screen.size());
                ui.set_max_size(screen.size());

                // Fullscreen dark theater backdrop
                ui.painter()
                    .rect_filled(screen, 0.0, Color32::from_rgba_unmultiplied(16, 10, 7, 246));

                // Top floating bar
                let top_h = 52.0;
                let bot_h = 74.0;
                let pad = 20.0;

                let top_rect = Rect::from_min_max(
                    Pos2::new(screen.left() + pad, screen.top() + 12.0),
                    Pos2::new(screen.right() - pad, screen.top() + top_h),
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(top_rect), |ui| {
                    ui.horizontal(|ui| {
                        pixel_badge(ui, "● LIVE 实况预览", LIVE_CRIMSON, Color32::WHITE);
                        if let Some(job) = &job_opt {
                            let meta = format!(
                                "{} · {}×{} · {}fps · {} 帧",
                                job.game_date.replace('_', " "),
                                job.width,
                                job.height,
                                job.fps,
                                job.frame_count
                            );
                            ui.label(
                                RichText::new(meta)
                                    .size(12.5)
                                    .color(Color32::from_rgb(232, 212, 180)),
                            );
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            if pixel_chip_button(ui, "× 关闭", PixelBtnStyle::Parchment).clicked() {
                                self.live_photo_fullscreen_open = false;
                            }
                            let frame_lbl = if self.live_photo_fullscreen_framed {
                                "相框：开"
                            } else {
                                "相框：关"
                            };
                            if pixel_chip_button(
                                ui,
                                frame_lbl,
                                if self.live_photo_fullscreen_framed {
                                    PixelBtnStyle::Gold
                                } else {
                                    PixelBtnStyle::Parchment
                                },
                            )
                            .clicked()
                            {
                                self.live_photo_fullscreen_framed = !self.live_photo_fullscreen_framed;
                                self.config.live_photo_add_frame = self.live_photo_fullscreen_framed;
                                self.config.save();
                                if let Some(job) = job_opt.clone() {
                                    self.spawn_live_photo_preview_loader(job);
                                }
                            }
                            if pixel_chip_button(
                                ui,
                                if self.live_photo_fullscreen_playing {
                                    "|| 暂停"
                                } else {
                                    "▸ 播放"
                                },
                                PixelBtnStyle::Wood,
                            )
                            .clicked()
                            {
                                self.live_photo_fullscreen_playing =
                                    !self.live_photo_fullscreen_playing;
                            }
                        });
                    });
                });

                // Center live canvas stage
                let stage_rect = Rect::from_min_max(
                    Pos2::new(screen.left() + pad, screen.top() + top_h + 6.0),
                    Pos2::new(screen.right() - pad, screen.bottom() - bot_h - 10.0),
                );
                let active_tex = self
                    .live_photo_fullscreen_frames
                    .get(self.live_photo_fullscreen_frame_idx)
                    .or(self.live_photo_preview_tex.as_ref());

                if let Some(tex) = active_tex {
                    let tsize = tex.size_vec2();
                    if tsize.x > 0.0 && tsize.y > 0.0 {
                        let scale =
                            (stage_rect.width() / tsize.x).min(stage_rect.height() / tsize.y);
                        let draw_sz = tsize * scale;
                        let draw_rect = Rect::from_center_size(stage_rect.center(), draw_sz);
                        ui.painter().rect_stroke(
                            draw_rect.expand(2.0),
                            4.0,
                            Stroke::new(2.0_f32, GOLD_COIN),
                            egui::StrokeKind::Outside,
                        );
                        ui.painter().image(
                            tex.id(),
                            draw_rect,
                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                            Color32::WHITE,
                        );
                        // Live playback progress hairline along bottom of frame
                        if self.live_photo_fullscreen_frames.len() > 1 {
                            let pct = (self.live_photo_fullscreen_frame_idx as f32 + 1.0)
                                / self.live_photo_fullscreen_frames.len() as f32;
                            let bar = Rect::from_min_max(
                                Pos2::new(draw_rect.left(), draw_rect.bottom() + 6.0),
                                Pos2::new(draw_rect.right(), draw_rect.bottom() + 10.0),
                            );
                            ui.painter()
                                .rect_filled(bar, 2.0, Color32::from_rgb(64, 42, 28));
                            ui.painter().rect_filled(
                                Rect::from_min_size(
                                    bar.min,
                                    Vec2::new(bar.width() * pct, bar.height()),
                                ),
                                2.0,
                                GOLD_HI,
                            );
                        }
                    }
                } else {
                    crate::loading_anim::paint_hopping_junimo(
                        ui,
                        ui.painter(),
                        stage_rect.center() - Vec2::new(0.0, 16.0),
                        4.5,
                    );
                    ui.painter().text(
                        stage_rect.center() + Vec2::new(0.0, 36.0),
                        Align2::CENTER_CENTER,
                        i18n::localize_str("正在渲染实况画面…").as_ref(),
                        FontId::new(14.5, FontFamily::Proportional),
                        Color32::from_rgb(255, 240, 206),
                    );
                }

                // Bottom floating save dock
                let bot_rect = Rect::from_min_max(
                    Pos2::new(screen.left() + pad, screen.bottom() - bot_h),
                    Pos2::new(screen.right() - pad, screen.bottom() - 12.0),
                );
                ui.painter().rect_filled(
                    bot_rect,
                    8.0,
                    Color32::from_rgba_unmultiplied(36, 22, 14, 242),
                );
                ui.painter().rect_stroke(
                    bot_rect,
                    8.0,
                    Stroke::new(2.0_f32, WOOD_BORDER),
                    egui::StrokeKind::Inside,
                );

                let inner_bot = bot_rect.shrink2(Vec2::new(14.0, 10.0));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner_bot), |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        // Format selectors (initialized from user's default format)
                        for (flag, name) in [
                            (&mut self.live_photo_custom_mp4, "MP4"),
                            (&mut self.live_photo_custom_ios, "iOS"),
                            (&mut self.live_photo_custom_android, "Android"),
                        ] {
                            let lbl = if *flag {
                                format!("● {name}")
                            } else {
                                name.to_string()
                            };
                            if pixel_chip_button(
                                ui,
                                &lbl,
                                if *flag {
                                    PixelBtnStyle::Green
                                } else {
                                    PixelBtnStyle::Parchment
                                },
                            )
                            .clicked()
                            {
                                *flag = !*flag;
                            }
                        }

                        ui.add_space(6.0);
                        let target_dir = self
                            .live_photo_fullscreen_save_dir
                            .clone()
                            .unwrap_or_else(|| {
                                crate::live_photo::resolve_live_photo_output_dir(
                                    self.config.live_photo_export_dir.as_deref(),
                                    self.config.default_save_dir.as_deref(),
                                )
                            });
                        let dir_name = target_dir
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("Desktop");
                        if pixel_chip_button(
                            ui,
                            &format!("目录: {dir_name} · 更改位置…"),
                            PixelBtnStyle::Parchment,
                        )
                        .on_hover_text(target_dir.display().to_string())
                        .clicked()
                        {
                            if let Some(dir) = rfd::FileDialog::new()
                                .set_title(i18n::localize_str("选择此次 Live Photo 保存位置").as_ref())
                                .pick_folder()
                            {
                                self.live_photo_fullscreen_save_dir = Some(dir);
                            }
                        }

                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let save_lbl = if is_exporting {
                                "正在保存…"
                            } else {
                                "保存实况图"
                            };
                            if pixel_button(ui, save_lbl, PixelBtnStyle::Gold).clicked()
                                && !is_exporting
                            {
                                if let Some(job) = job_opt.clone() {
                                    let targets = LivePhotoExportTargets {
                                        ios: self.live_photo_custom_ios,
                                        android: self.live_photo_custom_android,
                                        mp4: self.live_photo_custom_mp4,
                                        add_frame: self.live_photo_fullscreen_framed,
                                        caption: self.live_photo_custom_caption.clone(),
                                        custom_frame_path: self
                                            .config
                                            .live_photo_custom_frame_path
                                            .clone()
                                            .filter(|p| p.is_file()),
                                    };
                                    self.spawn_live_photo_export_with_targets(
                                        job,
                                        targets,
                                        Some(target_dir),
                                    );
                                    self.live_photo_fullscreen_open = false;
                                }
                            }
                            if pixel_chip_button(ui, "暂不保存", PixelBtnStyle::Parchment).clicked() {
                                self.live_photo_fullscreen_open = false;
                            }
                        });
                    });
                });
            });
    }

    pub(super) fn current_live_photo_export_targets(&self) -> LivePhotoExportTargets {
        let custom_frame = self
            .config
            .live_photo_custom_frame_path
            .clone()
            .filter(|p| p.is_file());
        if self.live_photo_use_custom_export {
            LivePhotoExportTargets {
                ios: self.live_photo_custom_ios,
                android: self.live_photo_custom_android,
                mp4: self.live_photo_custom_mp4,
                add_frame: self.config.live_photo_add_frame,
                caption: self.live_photo_custom_caption.clone(),
                custom_frame_path: custom_frame,
            }
        } else {
            LivePhotoExportTargets::from_default(
                self.config.live_photo_default_format,
                self.config.live_photo_add_frame,
                self.live_photo_custom_caption.clone(),
                custom_frame,
            )
        }
    }

    pub(super) fn sync_live_photo_config_to_companion(&self) {
        if !self.companion.connected {
            return;
        }
        self.companion
            .sync_live_photo_config(crate::live_photo::LivePhotoCompanionConfig {
                enabled: self.config.enable_companion_live_photo,
                hotkey: self.config.live_photo_hotkey.clone(),
                countdown_sec: self.config.live_photo_countdown_sec,
                duration_sec: self.config.live_photo_duration_sec,
                fps: self.config.live_photo_fps,
                mode: self.config.live_photo_trigger_mode.as_wire().to_string(),
                hide_hud: self.config.live_photo_hide_hud,
            });
    }

    pub(super) fn spawn_live_photo_export(
        &mut self,
        job: LivePhotoReadyJob,
        override_dir: Option<PathBuf>,
    ) {
        let targets = self.current_live_photo_export_targets();
        self.spawn_live_photo_export_with_targets(job, targets, override_dir);
    }

    pub(super) fn spawn_live_photo_export_with_targets(
        &mut self,
        job: LivePhotoReadyJob,
        targets: LivePhotoExportTargets,
        override_dir: Option<PathBuf>,
    ) {
        let out_dir = override_dir.or_else(|| {
            Some(crate::live_photo::resolve_live_photo_output_dir(
                self.config.live_photo_export_dir.as_deref(),
                self.config.default_save_dir.as_deref(),
            ))
        });
        let (tx, rx) = std::sync::mpsc::channel();
        self.live_photo_export_rx = Some(rx);
        self.live_photo_last_job = Some(job.clone());
        std::thread::spawn(move || {
            let res = crate::live_photo::export_live_photo_job(&job, &targets, out_dir.as_deref());
            let _ = tx.send(res);
        });
    }
}
