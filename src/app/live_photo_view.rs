//! Dedicated 「Live Photo」 studio tab inside 「工具棚」.
//! Synchronizes in-game Companion Mod countdown & recording with a pixel-art viewfinder UI
//! and multi-platform export (iOS Live Photo JPG+MOV, Android Motion Photo JPG, Desktop MP4).

use super::*;
use crate::live_photo::{LivePhotoExportTargets, LivePhotoTriggerMode};
use crate::pixel_icons::{paint_pixel_icon_at, PixelIcon};
use crate::theme::{
    pixel_box, pixel_timing_slider, slot_frame, PixelShapes, GOLD_COIN, GOLD_HI, PARCHMENT_CARD, WOOD_OUTLINE,
};
use egui::{Align2, FontFamily, FontId, Pos2, Rect, Sense, Stroke};

const LIVE_CRIMSON: Color32 = Color32::from_rgb(220, 68, 62);
const IOS_BLUE: Color32 = Color32::from_rgb(56, 128, 214);
const IOS_BLUE_SOFT: Color32 = Color32::from_rgb(222, 238, 252);
const ANDROID_GREEN: Color32 = Color32::from_rgb(58, 156, 84);
const ANDROID_GREEN_SOFT: Color32 = Color32::from_rgb(222, 246, 228);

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
            "伴生 MOD 游戏内同步倒计时 · 兼容 iOS Live Photo / Android 实况照片 / 电脑版 MP4 · 支持 JunimoBOX 边框",
            |ui| {
                if is_live {
                    pixel_badge(
                        ui,
                        &format!(
                            "{} {}",
                            i18n::localize_str("● 已连接 · 快捷键"),
                            if self.config.enable_companion_live_photo {
                                std::borrow::Cow::Borrowed(self.config.live_photo_hotkey.as_str())
                            } else {
                                i18n::localize_str("已关闭")
                            }
                        ),
                        JUNIMO_SOFT,
                        JUNIMO_LO,
                    );
                } else if self.companion.connected {
                    pixel_badge(ui, "游戏在标题界面 · 请先载入存档", HONEY_SOFT, WOOD_DARK);
                } else {
                    pixel_badge(ui, "游戏未运行 · 等待伴生网关", PARCHMENT_DIM, INK_MUTED);
                }
                if pixel_chip_button(ui, "打开导出目录", PixelBtnStyle::Parchment).clicked() {
                    // Prefer the actual export location: the fallback is not always
                    // Desktop (for example, on a localized or headless system).
                    let dir = self
                        .live_photo_last_result
                        .as_ref()
                        .and_then(|result| result.outputs.first())
                        .and_then(|file| file.path.parent())
                        .filter(|dir| dir.is_dir())
                        .map(Path::to_path_buf)
                        .or_else(|| self.config.default_save_dir.clone())
                        .or_else(|| crate::config::user_home_dir().map(|h| h.join("Desktop")).filter(|dir| dir.is_dir()))
                        .unwrap_or_else(|| AppConfig::data_root_dir().join("live_photos"));
                    let _ = std::fs::create_dir_all(&dir);
                    Self::open_in_finder(&dir);
                }
            },
        );

        egui::ScrollArea::vertical()
            .id_salt("live_photo_studio_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let total_w = ui.available_width();
                let gap = 12.0;
                let stacked = total_w < 820.0;

                if stacked {
                    self.render_live_photo_left_stage(ui, is_live, &phase, is_busy, is_exporting);
                    ui.add_space(10.0);
                    self.render_live_photo_right_controls(ui, is_busy, is_exporting);
                } else {
                    let left_w = ((total_w - gap) * 0.55).floor();
                    let right_w = (total_w - gap - left_w).max(300.0);
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.allocate_ui_with_layout(
                            Vec2::new(left_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                self.render_live_photo_left_stage(ui, is_live, &phase, is_busy, is_exporting);
                            },
                        );
                        ui.allocate_ui_with_layout(
                            Vec2::new(right_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                self.render_live_photo_right_controls(ui, is_busy, is_exporting);
                            },
                        );
                    });
                }
            });
    }

    fn render_live_photo_left_stage(
        &mut self,
        ui: &mut egui::Ui,
        is_live: bool,
        phase: &str,
        is_busy: bool,
        is_exporting: bool,
    ) {
        // 1. Pixel Viewfinder Stage
        stardew_panel(ui, |ui| {
            self.paint_live_photo_viewfinder(ui, phase, is_exporting);
            ui.add_space(10.0);

            // Shutter control bar
            ui.horizontal_wrapped(|ui| {
                if is_busy {
                    if pixel_button(ui, "✕ 取消本次实况拍摄", PixelBtnStyle::Red).clicked() {
                        self.companion.cancel_live_photo();
                        self.live_photo_status.phase = "idle".to_string();
                        self.set_status("已取消 Live Photo 拍摄", false);
                    }
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(i18n::localize_str("游戏画面正在同步倒计时 / 录制中，无需切出游戏").as_ref())
                            .size(12.0)
                            .color(INK_MUTED),
                    );
                } else {
                    let mode_cta = match self.config.live_photo_trigger_mode {
                        LivePhotoTriggerMode::StartAfterCountdown => {
                            if self.config.live_photo_countdown_sec > 0.05 {
                                i18n::localize_str("🎬 开始 {cd}s 倒计时 → 录制 {dur}s")
                                    .replace("{cd}", &format!("{:.0}", self.config.live_photo_countdown_sec))
                                    .replace("{dur}", &format!("{:.1}", self.config.live_photo_duration_sec))
                            } else {
                                i18n::localize_str("🎬 立即开始录制 {dur}s 实况")
                                    .replace("{dur}", &format!("{:.1}", self.config.live_photo_duration_sec))
                            }
                        }
                        LivePhotoTriggerMode::StopAtCountdown => {
                            i18n::localize_str("🎬 立即录制并在 {cd}s 倒计时结束时定格")
                                .replace("{cd}", &format!("{:.0}", self.config.live_photo_countdown_sec.max(1.0)))
                        }
                    };
                    let btn_style = if is_live && !is_exporting {
                        PixelBtnStyle::Green
                    } else {
                        PixelBtnStyle::Parchment
                    };
                    if pixel_button(ui, &mode_cta, btn_style).clicked() {
                        if !is_live {
                            self.set_status("请先启动星露谷并载入存档，伴生 MOD 将在游戏内同步倒计时并截取实况画面", true);
                        } else if !self.config.enable_companion_live_photo {
                            self.set_status("请在「系统设置 → 伴生 MOD」中先启用 Live Photo 功能", true);
                        } else if !is_exporting {
                            self.trigger_save_action(PendingSaveAction::CompanionLivePhoto);
                        }
                    }
                    if self.config.enable_companion_live_photo {
                        pixel_badge(
                            ui,
                            &i18n::localize_str("游戏内按 {key} 也可直接触发").replace("{key}", &self.config.live_photo_hotkey),
                            HONEY_SOFT,
                            WOOD_DARK,
                        );
                    }
                }
            });

            if !self.live_photo_last_msg.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    RichText::new(&self.live_photo_last_msg)
                        .size(12.0)
                        .color(JUNIMO_GREEN),
                );
            }
        });

        ui.add_space(10.0);

        // 2. Recent Export Results & Instant Re-Export Dock
        stardew_panel(ui, |ui| {
            ui.horizontal(|ui| {
                pixel_bold_label(ui, "最近一次实况成品", 15.0, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if self.live_photo_last_job.is_some()
                        && !is_exporting
                        && pixel_chip_button(ui, "按当前右侧设置重新导出", PixelBtnStyle::Gold)
                            .clicked()
                    {
                        if let Some(job) = self.live_photo_last_job.clone() {
                            self.spawn_live_photo_export(job);
                        }
                    }
                });
            });
            ui.add_space(6.0);

            if let Some(res) = self.live_photo_last_result.clone() {
                if let Some(warn) = &res.warning {
                    ui.label(RichText::new(warn).size(11.5).color(BERRY_WARN));
                    ui.add_space(4.0);
                }
                for item in &res.outputs {
                    let (bg, fg) = match item.platform {
                        "iOS" => (IOS_BLUE_SOFT, IOS_BLUE),
                        "Android" => (ANDROID_GREEN_SOFT, ANDROID_GREEN),
                        "PC" => (HONEY_SOFT, WOOD_DARK),
                        _ => (PARCHMENT_DIM, INK_MUTED),
                    };
                    ui.horizontal(|ui| {
                        pixel_badge(ui, item.platform, bg, fg);
                        ui.label(
                            RichText::new(&item.label)
                                .size(12.5)
                                .color(INK_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if pixel_chip_button(ui, "定位文件", PixelBtnStyle::Parchment).clicked() {
                                Self::open_in_finder(&item.path);
                            }
                        });
                    });
                    ui.add_space(3.0);
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        i18n::localize_str("素材规格：{w}×{h} · {fps} fps · 共 {n} 帧（切换边框或格式后可直接点右上角「重新导出」，无需重拍）")
                            .replace("{w}", &res.job.width.to_string())
                            .replace("{h}", &res.job.height.to_string())
                            .replace("{fps}", &res.job.fps.to_string())
                            .replace("{n}", &res.job.frame_count.to_string()),
                    )
                    .size(11.0)
                    .color(INK_MUTED),
                );
            } else {
                ui.label(
                    RichText::new(i18n::localize_str("尚未生成实况成品。拍摄完成后将自动按导出配置生成文件，并展示在这里方便一键定位或换格式重导。").as_ref())
                        .size(12.0)
                        .color(INK_MUTED),
                );
            }
        });
    }

    fn paint_live_photo_viewfinder(&mut self, ui: &mut egui::Ui, phase: &str, is_exporting: bool) {
        let w = ui.available_width();
        let h = (w * 0.56).clamp(210.0, 320.0);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());

        // Dark camera viewfinder backdrop with crisp wooden pixel bezel
        let mut sh = PixelShapes::new();
        pixel_box(&mut sh, rect, Color32::from_rgb(28, 17, 12), WOOD_OUTLINE, 3.0, 4.0);
        let inner = rect.shrink(6.0);
        sh.rect(inner, Color32::from_rgb(38, 24, 17));
        sh.paint(ui.painter());

        // If idle/ready and we have a preview image, paint it aspect-fitted inside inner viewport
        if !matches!(phase, "countdown" | "recording" | "saving") && !is_exporting {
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
        }

        let p = ui.painter();
        // Viewfinder corner reticles
        let ret_col = match phase {
            "recording" => LIVE_CRIMSON,
            "countdown" => GOLD_HI,
            _ => Color32::from_rgba_unmultiplied(242, 198, 118, 175),
        };
        let arm = 16.0;
        let pad = 12.0;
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

        // Top-left live pill & top-right specs pill
        let top_pill = match phase {
            "countdown" => {
                if self.live_photo_status.mode == "stop_at_countdown" {
                    ("● LIVE 录制倒计时", LIVE_CRIMSON)
                } else {
                    ("◎ LIVE 准备倒计时", GOLD_HI)
                }
            }
            "recording" => ("● LIVE REC", LIVE_CRIMSON),
            "saving" => ("◎ 正在保存帧…", GOLD_HI),
            _ if is_exporting => ("◎ 正在封装实况…", GOLD_HI),
            _ => ("◎ LIVE PHOTO", GOLD_COIN),
        };
        let pill_rect = Rect::from_min_size(Pos2::new(rl + 6.0, rt + 4.0), Vec2::new(142.0, 24.0));
        p.rect_filled(pill_rect, 4.0, Color32::from_rgba_unmultiplied(24, 12, 8, 200));
        p.text(
            pill_rect.center(),
            Align2::CENTER_CENTER,
            i18n::localize_str(top_pill.0).as_ref(),
            FontId::new(12.0, FontFamily::Proportional),
            top_pill.1,
        );

        let spec_str = format!(
            "{} FPS · {:.1}s · {}",
            self.config.live_photo_fps,
            self.config.live_photo_duration_sec,
            i18n::localize_str(if self.config.live_photo_hide_hud { "纯净无UI" } else { "含游戏UI" })
        );
        let spec_rect = Rect::from_min_size(Pos2::new(rr - 188.0, rt + 4.0), Vec2::new(182.0, 24.0));
        p.rect_filled(spec_rect, 4.0, Color32::from_rgba_unmultiplied(24, 12, 8, 200));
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
                FontId::new(66.0, FontFamily::Proportional),
                num_col,
            );
            p.text(
                inner.center() + Vec2::new(0.0, 28.0),
                Align2::CENTER_CENTER,
                i18n::localize_str(if is_stop_mode {
                    "正在录制 · 倒计时结束自动定格停止"
                } else {
                    "游戏界面已同步倒计时 · 归零后自动开始录制"
                }).as_ref(),
                FontId::new(13.5, FontFamily::Proportional),
                Color32::from_rgb(255, 242, 214),
            );

            // Progress bar
            let bar_w = (inner.width() * 0.62).min(320.0);
            let bar_rect = Rect::from_center_size(inner.center() + Vec2::new(0.0, 56.0), Vec2::new(bar_w, 8.0));
            p.rect_filled(bar_rect, 3.0, Color32::from_rgb(76, 46, 28));
            let pct = (rem_ms as f32 / total_ms as f32).clamp(0.0, 1.0);
            let fill = Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * pct, bar_rect.height()));
            p.rect_filled(fill, 3.0, num_col);
            ui.ctx().request_repaint_after(Duration::from_millis(60));
        } else if phase == "recording" {
            let el_ms = self.live_photo_status.recording_elapsed_ms;
            let tot_ms = self.live_photo_status.recording_total_ms.max(1);
            p.text(
                inner.center() - Vec2::new(0.0, 18.0),
                Align2::CENTER_CENTER,
                format!("{:.1}s / {:.1}s", el_ms as f32 / 1000.0, tot_ms as f32 / 1000.0),
                FontId::new(38.0, FontFamily::Proportional),
                LIVE_CRIMSON,
            );
            p.text(
                inner.center() + Vec2::new(0.0, 22.0),
                Align2::CENTER_CENTER,
                i18n::localize_str("正在采集游戏实况画面 · 已捕获 {n} 帧").replace("{n}", &self.live_photo_status.captured_frames.to_string()),
                FontId::new(13.0, FontFamily::Proportional),
                Color32::from_rgb(255, 232, 228),
            );
            let bar_w = (inner.width() * 0.62).min(320.0);
            let bar_rect = Rect::from_center_size(inner.center() + Vec2::new(0.0, 48.0), Vec2::new(bar_w, 8.0));
            p.rect_filled(bar_rect, 3.0, Color32::from_rgb(84, 34, 30));
            let pct = (el_ms as f32 / tot_ms as f32).clamp(0.0, 1.0);
            let fill = Rect::from_min_size(bar_rect.min, Vec2::new(bar_rect.width() * pct, bar_rect.height()));
            p.rect_filled(fill, 3.0, LIVE_CRIMSON);
            ui.ctx().request_repaint_after(Duration::from_millis(60));
        } else if phase == "saving" || is_exporting {
            crate::loading_anim::paint_hopping_junimo(ui, p, inner.center() - Vec2::new(0.0, 18.0), 4.0);
            p.text(
                inner.center() + Vec2::new(0.0, 32.0),
                Align2::CENTER_CENTER,
                i18n::localize_str(if is_exporting {
                    "正在封装多端实况照片并叠加边框…"
                } else {
                    "伴生 MOD 正在落盘实况帧序列…"
                }).as_ref(),
                FontId::new(13.5, FontFamily::Proportional),
                Color32::from_rgb(255, 240, 206),
            );
            ui.ctx().request_repaint_after(Duration::from_millis(80));
        } else if self.live_photo_preview_tex.is_none() {
            paint_pixel_icon_at(p, PixelIcon::Camera, inner.center() - Vec2::new(18.0, 40.0), 3.6);
            p.text(
                inner.center() + Vec2::new(0.0, 16.0),
                Align2::CENTER_CENTER,
                i18n::localize_str("准备就绪 · 捕获星露谷鲜活瞬间").as_ref(),
                FontId::new(15.5, FontFamily::Proportional),
                Color32::from_rgb(255, 244, 218),
            );
            p.text(
                inner.center() + Vec2::new(0.0, 40.0),
                Align2::CENTER_CENTER,
                i18n::localize_str("点击下方按钮或在游戏内按 {key}，游戏画面将同步倒计时")
                    .replace("{key}", &self.config.live_photo_hotkey),
                FontId::new(12.0, FontFamily::Proportional),
                Color32::from_rgb(218, 192, 152),
            );
        }
    }

    fn render_live_photo_right_controls(&mut self, ui: &mut egui::Ui, is_busy: bool, _is_exporting: bool) {
        let mut config_changed = false;

        // Card 1: Recording trigger mode & timing
        stardew_panel(ui, |ui| {
            pixel_bold_label(ui, "1. 录制时机与节奏", 15.0, INK_PRIMARY);
            ui.add_space(6.0);

            // Two visual trigger-mode selector cards
            let cw = ((ui.available_width() - 8.0) / 2.0).max(120.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                for (mode, title, timeline, desc) in [
                    (
                        LivePhotoTriggerMode::StartAfterCountdown,
                        LivePhotoTriggerMode::StartAfterCountdown.label(),
                        "[倒计时] ▸ [● 录制]",
                        "归零后从第 0 秒开始录制",
                    ),
                    (
                        LivePhotoTriggerMode::StopAtCountdown,
                        LivePhotoTriggerMode::StopAtCountdown.label(),
                        "[● 录制+倒计时] ▸ [定格]",
                        "归零瞬间定格保存前 N 秒",
                    ),
                ] {
                    let active = self.config.live_photo_trigger_mode == mode;
                    let (r, resp) = ui.allocate_exact_size(Vec2::new(cw, 74.0), Sense::click());
                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                    let mut sh = PixelShapes::new();
                    let fill = if active { JUNIMO_SOFT } else { PARCHMENT_CARD };
                    let border = if active { JUNIMO_GREEN } else if resp.hovered() { GOLD_COIN } else { WOOD_OUTLINE };
                    slot_frame(&mut sh, r, fill, border, 2.0);
                    if active {
                        sh.xywh(r.left() + 3.0, r.top() + 3.0, r.width() - 6.0, 3.0, JUNIMO_GREEN);
                    }
                    sh.paint(ui.painter());
                    let p = ui.painter();
                    p.text(
                        Pos2::new(r.left() + 10.0, r.top() + 19.0),
                        Align2::LEFT_CENTER,
                        i18n::localize_str(title).as_ref(),
                        FontId::new(12.5, FontFamily::Proportional),
                        if active { JUNIMO_LO } else { INK_PRIMARY },
                    );
                    p.text(
                        Pos2::new(r.left() + 10.0, r.top() + 40.0),
                        Align2::LEFT_CENTER,
                        i18n::localize_str(timeline).as_ref(),
                        FontId::new(11.5, FontFamily::Proportional),
                        if active { WOOD_DARK } else { INK_MUTED },
                    );
                    p.text(
                        Pos2::new(r.left() + 10.0, r.top() + 58.0),
                        Align2::LEFT_CENTER,
                        i18n::localize_str(desc).as_ref(),
                        FontId::new(10.5, FontFamily::Proportional),
                        INK_MUTED,
                    );
                    if resp.clicked() && !is_busy && !active {
                        self.config.live_photo_trigger_mode = mode;
                        config_changed = true;
                    }
                }
            });

            ui.add_space(10.0);

            // Countdown seconds
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(i18n::localize_str("倒计时秒数：").as_ref()).size(12.5).color(INK_PRIMARY));
                for sec in [0.0f32, 2.0, 3.0, 5.0, 8.0] {
                    let sel = (self.config.live_photo_countdown_sec - sec).abs() < 0.05;
                    let lbl = if sec == 0.0 { "无倒计时".to_string() } else { format!("{sec:.0}s") };
                    if pixel_chip_button(
                        ui,
                        &lbl,
                        if sel { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                        && !is_busy
                    {
                        self.config.live_photo_countdown_sec = sec;
                        config_changed = true;
                    }
                }
            });
            ui.add_space(4.0);
            let timing = pixel_timing_slider(
                ui,
                i18n::localize_str("精细调节：").as_ref(),
                i18n::localize_str("倒计时秒数：").as_ref(),
                &mut self.config.live_photo_countdown_sec,
                0.0..=15.0,
                1.0,
                i18n::localize_str(" 秒").as_ref(),
                !is_busy,
            );
            if timing.drag_stopped_by(egui::PointerButton::Primary) || (timing.changed() && !timing.dragged()) {
                config_changed = true;
            }

            ui.add_space(8.0);

            // Recording duration seconds
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(i18n::localize_str("录制时长：").as_ref()).size(12.5).color(INK_PRIMARY));
                for sec in [1.5f32, 3.0, 5.0, 8.0, 10.0] {
                    let sel = (self.config.live_photo_duration_sec - sec).abs() < 0.05;
                    if pixel_chip_button(
                        ui,
                        &format!("{sec:.1}s"),
                        if sel { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                        && !is_busy
                    {
                        self.config.live_photo_duration_sec = sec;
                        config_changed = true;
                    }
                }
            });
            ui.add_space(4.0);
            let timing = pixel_timing_slider(
                ui,
                i18n::localize_str("精细调节：").as_ref(),
                i18n::localize_str("录制时长：").as_ref(),
                &mut self.config.live_photo_duration_sec,
                1.0..=15.0,
                0.5,
                i18n::localize_str(" 秒").as_ref(),
                !is_busy,
            );
            if timing.drag_stopped_by(egui::PointerButton::Primary) || (timing.changed() && !timing.dragged()) {
                config_changed = true;
            }

            ui.add_space(8.0);

            // FPS & Hide HUD
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(i18n::localize_str("帧率：").as_ref()).size(12.5).color(INK_PRIMARY));
                for fps in [15u8, 20, 24] {
                    let sel = self.config.live_photo_fps == fps;
                    if pixel_chip_button(
                        ui,
                        &format!("{fps} fps"),
                        if sel { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                        && !is_busy
                    {
                        self.config.live_photo_fps = fps;
                        config_changed = true;
                    }
                }
                ui.add_space(8.0);
                ui.label(RichText::new(i18n::localize_str("纯净无 UI：").as_ref()).size(12.5).color(INK_PRIMARY));
                if toggle_switch(ui, self.config.live_photo_hide_hud).clicked() && !is_busy {
                    self.config.live_photo_hide_hud = !self.config.live_photo_hide_hud;
                    config_changed = true;
                }
            });
        });

        ui.add_space(10.0);

        // Card 2: Multi-platform export & JunimoBOX Brand Frame
        stardew_panel(ui, |ui| {
            pixel_bold_label(ui, "2. 导出格式与 JunimoBOX 边框", 15.0, INK_PRIMARY);
            ui.add_space(6.0);

            ui.horizontal_wrapped(|ui| {
                if pixel_chip_button(
                    ui,
                    "跟随系统默认导出格式",
                    if !self.live_photo_use_custom_export {
                        PixelBtnStyle::Green
                    } else {
                        PixelBtnStyle::Parchment
                    },
                )
                .clicked()
                {
                    self.live_photo_use_custom_export = false;
                }
                if pixel_chip_button(
                    ui,
                    "自定义本次导出格式",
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
                    self.live_photo_use_custom_export = true;
                }
            });

            ui.add_space(6.0);

            if !self.live_photo_use_custom_export {
                pixel_badge(
                    ui,
                    &format!("{}{}", i18n::localize_str("当前默认："), i18n::localize_str(self.config.live_photo_default_format.label())),
                    JUNIMO_SOFT,
                    JUNIMO_LO,
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(i18n::localize_str("可在「系统设置 → 伴生 MOD」修改全局默认格式，或点上方「自定义本次导出格式」临时多选。").as_ref())
                        .size(11.0)
                        .color(INK_MUTED),
                );
            } else {
                ui.horizontal_wrapped(|ui| {
                    if pixel_chip_button(
                        ui,
                        if self.live_photo_custom_ios { "✓ iOS Live Photo (JPG+MOV)" } else { "iOS Live Photo (JPG+MOV)" },
                        if self.live_photo_custom_ios { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.live_photo_custom_ios = !self.live_photo_custom_ios;
                    }
                    if pixel_chip_button(
                        ui,
                        if self.live_photo_custom_android { "✓ Android 实况 (单文件JPG)" } else { "Android 实况 (单文件JPG)" },
                        if self.live_photo_custom_android { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.live_photo_custom_android = !self.live_photo_custom_android;
                    }
                    if pixel_chip_button(
                        ui,
                        if self.live_photo_custom_mp4 { "✓ 电脑版标准 MP4" } else { "电脑版标准 MP4" },
                        if self.live_photo_custom_mp4 { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.live_photo_custom_mp4 = !self.live_photo_custom_mp4;
                    }
                });
            }

            ui.add_space(10.0);

            // Brand frame toggle & caption
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(i18n::localize_str("为 Live 图片叠加 JunimoBOX 像素木框：").as_ref())
                        .size(12.5)
                        .color(INK_PRIMARY),
                );
                if toggle_switch(ui, self.config.live_photo_add_frame).clicked() {
                    self.config.live_photo_add_frame = !self.config.live_photo_add_frame;
                    self.config.save();
                }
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
                    ui.label(RichText::new(i18n::localize_str("边框来源：").as_ref()).size(12.0).color(INK_MUTED));
                    if pixel_chip_button(
                        ui,
                        "默认 JunimoBOX 木框",
                        if !has_custom { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        self.config.live_photo_custom_frame_path = None;
                        self.config.save();
                    }
                    if pixel_chip_button(
                        ui,
                        if has_custom { "更换自定义边框 PNG…" } else { "导入自定义边框 PNG…" },
                        if has_custom { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment },
                    )
                    .clicked()
                    {
                        if let Some(file) = rfd::FileDialog::new()
                            .set_title(i18n::localize_str("选择透明镂空 PNG 边框图片").as_ref())
                            .add_filter(i18n::localize_str("PNG 边框图").as_ref(), &["png"])
                            .pick_file()
                        {
                            self.config.live_photo_custom_frame_path = Some(file);
                            self.config.save();
                        }
                    }
                });
                if let Some(cf) = self.config.live_photo_custom_frame_path.as_deref() {
                    let fname = cf.file_name().and_then(|n| n.to_str()).unwrap_or("custom_frame.png");
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        pixel_badge(ui, &format!("{}{fname}", i18n::localize_str("已导入：")), HONEY_SOFT, WOOD_DARK);
                        ui.label(
                            RichText::new(i18n::localize_str("将按画面尺寸自动适配并叠加到静态图与实况视频").as_ref())
                                .size(11.0)
                                .color(INK_MUTED),
                        );
                    });
                } else {
                    ui.add_space(5.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(i18n::localize_str("边框底栏文字：").as_ref()).size(12.0).color(INK_MUTED));
                        ui.add(
                            egui::TextEdit::singleline(&mut self.live_photo_custom_caption)
                                .desired_width((ui.available_width() - 10.0).max(120.0))
                                .hint_text(i18n::localize_str("留空自动填游戏日期（如 Y2 FALL D08）").as_ref()),
                        );
                    });
                }
            }

            ui.add_space(8.0);
            ui.label(
                RichText::new(i18n::localize_str("提示：iOS 需将同名的 .jpg 与 .mov 一并隔空投送或导入 Apple「照片」即可识别为原生实况；Android 直接传单张 .jpg 即可长按播放。").as_ref())
                    .size(11.0)
                    .color(INK_MUTED),
            );
        });

        if config_changed {
            self.config.save();
            self.sync_live_photo_config_to_companion();
        }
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
        self.companion.sync_live_photo_config(crate::live_photo::LivePhotoCompanionConfig {
            enabled: self.config.enable_companion_live_photo,
            hotkey: self.config.live_photo_hotkey.clone(),
            countdown_sec: self.config.live_photo_countdown_sec,
            duration_sec: self.config.live_photo_duration_sec,
            fps: self.config.live_photo_fps,
            mode: self.config.live_photo_trigger_mode.as_wire().to_string(),
            hide_hud: self.config.live_photo_hide_hud,
        });
    }

    pub(super) fn spawn_live_photo_export(&mut self, job: crate::live_photo::LivePhotoReadyJob) {
        let targets = self.current_live_photo_export_targets();
        let out_dir = self.config.default_save_dir.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.live_photo_export_rx = Some(rx);
        self.live_photo_last_job = Some(job.clone());
        std::thread::spawn(move || {
            let res = crate::live_photo::export_live_photo_job(&job, &targets, out_dir.as_deref());
            let _ = tx.send(res);
        });
    }
}
