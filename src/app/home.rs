//! Home: a Metro-style live-tile board. Tiles of different sizes are packed edge-to-edge on a
//! 4-column grid whose row height stretches to fill the window; the launch control is an
//! L-shaped hero button with a docked side button in its notch.

use super::onboarding::{check_chip, junimo};
use super::*;
use crate::pixel_icons::{paint_pixel_icon_at, PixelIcon};
use crate::theme::{
    hash32, mix, notched_fill, pixel_box, slot_frame, PixelShapes, BERRY_HI, BERRY_LO,
    GOLD_COIN, GOLD_HI, GOLD_LO, JUNIMO_HI, JUNIMO_LO, PARCHMENT_CARD, SNOW_WHITE,
    WOOD_MID, WOOD_OUTLINE,
};
use egui::{Align2, FontFamily, FontId, Id, Pos2, Rect, Sense, UiBuilder};

const COLS: usize = 4;
const GAP: f32 = 8.0;
const FLOW_H: f32 = 108.0;
const COOP_BLUE: Color32 = Color32::from_rgb(64, 142, 204);
const STARDROP_PURPLE: Color32 = Color32::from_rgb(128, 84, 176);
const TILE_SHADOW: Color32 = Color32::from_rgba_premultiplied(40, 18, 6, 70);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tile {
    Hero,
    Alerts,
    Digest,
    Mods,
    Backup,
    Wiki,
    Coop,
    God,
    Smapi,
    Farm,
    Tools,
    Terminal,
    Health,
    Cpu,
    Mem,
    Afk,
    Loaded,
    Profiler,
    Gmcm,
}

/// Dense first-fit packing on a fixed-column grid (like CSS `grid-auto-flow: dense`).
fn pack(cols: usize, spans: &[(usize, usize)]) -> (Vec<(usize, usize)>, usize) {
    let mut occ: Vec<Vec<bool>> = Vec::new();
    let mut out = Vec::with_capacity(spans.len());
    for &(w, h) in spans {
        let w = w.clamp(1, cols);
        let mut row = 0;
        'search: loop {
            while occ.len() < row + h {
                occ.push(vec![false; cols]);
            }
            for col in 0..=(cols - w) {
                let free = (row..row + h).all(|r| (col..col + w).all(|c| !occ[r][c]));
                if free {
                    for r in occ.iter_mut().skip(row).take(h) {
                        for cell in r.iter_mut().skip(col).take(w) {
                            *cell = true;
                        }
                    }
                    out.push((col, row));
                    break 'search;
                }
            }
            row += 1;
        }
    }
    (out, occ.len())
}

/// Text colors that stay readable on a given tile fill.
fn ink_on(fill: Color32) -> (Color32, Color32, Option<Color32>) {
    let l = 0.299 * fill.r() as f32 + 0.587 * fill.g() as f32 + 0.114 * fill.b() as f32;
    if l < 150.0 {
        (PARCHMENT_HI, mix(fill, Color32::WHITE, 0.72), Some(mix(fill, WOOD_OUTLINE, 0.6)))
    } else {
        (INK_PRIMARY, INK_MUTED, None)
    }
}

fn text(p: &egui::Painter, pos: Pos2, align: Align2, s: &str, size: f32, color: Color32, bold: bool, shadow: Option<Color32>) {
    let f = FontId::new(size, FontFamily::Proportional);
    if let Some(sh) = shadow {
        p.text(pos + Vec2::new(1.0, 1.0), align, s, f.clone(), sh);
        if bold {
            p.text(pos + Vec2::new(1.9, 1.0), align, s, f.clone(), sh);
        }
    }
    p.text(pos, align, s, f.clone(), color);
    if bold {
        p.text(pos + Vec2::new(0.9, 0.0), align, s, f, color);
    }
}

/// Bevelled pixel tile background; returns the (possibly lifted) body rect.
fn tile_bg(p: &egui::Painter, rect: Rect, fill: Color32, hovered: bool, pressed: bool) -> Rect {
    let body = if pressed {
        rect.translate(Vec2::new(0.0, 1.0))
    } else if hovered {
        rect.translate(Vec2::new(0.0, -2.0))
    } else {
        rect
    };
    let mut sh = PixelShapes::new();
    if !pressed {
        notched_fill(&mut sh, rect.translate(Vec2::new(0.0, 3.0)), TILE_SHADOW, 3.0);
    }
    let outline = if hovered { mix(WOOD_OUTLINE, GOLD_LO, 0.55) } else { WOOD_OUTLINE };
    slot_frame(&mut sh, body, fill, outline, 2.0);
    let i = body.shrink(2.0);
    sh.rect(Rect::from_min_max(i.min, Pos2::new(i.right(), i.top() + 2.0)), mix(fill, Color32::WHITE, 0.3));
    sh.paint(p);
    body
}

fn tile_header(p: &egui::Painter, body: Rect, icon: PixelIcon, label: &str, fg: Color32, shadow: Option<Color32>) {
    paint_pixel_icon_at(p, icon, Pos2::new(body.left() + 11.0, body.top() + 9.0), 2.0);
    text(p, Pos2::new(body.left() + 37.0, body.top() + 19.0), Align2::LEFT_CENTER, &i18n::localize_str(label), 13.5, fg, true, shadow);
}

/// Small chevron in the top-right corner that slides in when a tile is hovered.
fn hover_arrow(p: &egui::Painter, body: Rect, color: Color32, time: f32) {
    let x = (body.right() - 16.0 + ((time * 6.0).sin() * 1.5).round()).floor();
    let y = (body.top() + 12.0).floor();
    let mut sh = PixelShapes::new();
    for (k, h) in [(0.0, 10.0), (2.0, 6.0), (4.0, 2.0)] {
        sh.xywh(x + k, y + (10.0 - h) * 0.5, 2.0, h, color);
    }
    sh.paint(p);
}

fn big_value(p: &egui::Painter, pos: Pos2, main: &str, unit: &str, size: f32, fg: Color32, sub: Color32, shadow: Option<Color32>) {
    let f = FontId::new(size, FontFamily::Proportional);
    let w = p.layout_no_wrap(main.to_string(), f, fg).size().x;
    text(p, pos, Align2::LEFT_BOTTOM, main, size, fg, true, shadow);
    if !unit.is_empty() {
        text(p, pos + Vec2::new(w + 5.0, -3.0), Align2::LEFT_BOTTOM, &i18n::localize_str(unit), 13.0, sub, false, None);
    }
}

fn mini_bar(p: &egui::Painter, r: Rect, ratio: f32, fill: Color32, track: Color32) {
    let mut sh = PixelShapes::new();
    pixel_box(&mut sh, r, track, mix(track, WOOD_OUTLINE, 0.5), 1.0, 1.0);
    let w = ((r.width() - 2.0) * ratio.clamp(0.0, 1.0)).floor();
    if w > 0.0 {
        sh.xywh(r.left() + 1.0, r.top() + 1.0, w, r.height() - 2.0, fill);
        sh.xywh(r.left() + 1.0, r.top() + 1.0, w, 1.0, mix(fill, Color32::WHITE, 0.4));
    }
    sh.paint(p);
}

fn weather_icon(p: &egui::Painter, c: Pos2, label: &str, time: f32) {
    let mut sh = PixelShapes::new();
    let (x, y) = (c.x.floor(), c.y.floor());
    let cloud = |sh: &mut PixelShapes, col: Color32| {
        notched_fill(sh, Rect::from_min_size(Pos2::new(x - 13.0, y - 2.0), Vec2::new(26.0, 10.0)), col, 3.0);
        notched_fill(sh, Rect::from_min_size(Pos2::new(x - 7.0, y - 9.0), Vec2::new(14.0, 10.0)), col, 3.0);
    };
    if label.contains('雨') || label.contains("Rain") {
        cloud(&mut sh, Color32::from_rgb(170, 184, 204));
        for k in 0..3 {
            let dy = ((time * 8.0 + k as f32 * 1.7).fract() * 8.0).floor();
            sh.xywh(x - 8.0 + k as f32 * 7.0, y + 10.0 + dy, 2.0, 4.0, COOP_BLUE);
        }
        if label.contains('雷') {
            sh.xywh(x + 2.0, y + 8.0, 3.0, 4.0, GOLD_HI);
            sh.xywh(x, y + 12.0, 3.0, 4.0, GOLD_HI);
        }
    } else if label.contains('雪') {
        cloud(&mut sh, Color32::from_rgb(214, 224, 238));
        for k in 0..3 {
            let dy = ((time * 3.0 + k as f32 * 1.3).fract() * 8.0).floor();
            sh.xywh(x - 8.0 + k as f32 * 7.0, y + 10.0 + dy, 3.0, 3.0, SNOW_WHITE);
        }
    } else if label.contains('风') {
        for (k, w) in [(0.0, 22.0), (6.0, 16.0), (12.0, 20.0)] {
            let dx = ((time * 2.0 + k).sin() * 2.0).round();
            sh.xywh(x - 11.0 + dx, y - 6.0 + k, w, 2.0, Color32::from_rgb(150, 200, 120));
        }
    } else {
        let r = 9.0 + ((time * 2.0).sin() * 0.8).round();
        for (k, len) in [(0.0, r + 5.0)] {
            let _ = k;
            sh.xywh(x - 1.0, y - len, 2.0, len * 2.0, GOLD_COIN);
            sh.xywh(x - len, y - 1.0, len * 2.0, 2.0, GOLD_COIN);
        }
        notched_fill(&mut sh, Rect::from_center_size(Pos2::new(x, y), Vec2::splat(r * 2.0 - 4.0)), GOLD_HI, 4.0);
    }
    sh.paint(p);
}

impl JunimoApp {
    /// Unified Home: Metro live tiles packed edge-to-edge, filling the window.
    pub(super) fn render_home_bento_view(&mut self, ui: &mut egui::Ui) {
        let time = ui.input(|i| i.time) as f32;
        let focused = ui.input(|i| i.focused);
        ui.ctx()
            .request_repaint_after(Duration::from_millis(if focused { 60 } else { 1000 }));

        let is_running = self.smapi_proc.is_some();
        let active_cnt = self.runtime_status.active_mods.len();
        let skipped_cnt = self.runtime_status.skipped_mods.len();
        let err_cnt = self
            .smart_alerts
            .iter()
            .filter(|a| !a.resolved && a.severity == AlertSeverity::Error)
            .count();
        let stage: usize = if !is_running && !self.runtime_status.game_ready && active_cnt == 0 {
            0
        } else if self.runtime_status.game_ready {
            3
        } else if active_cnt > 0 || skipped_cnt > 0 {
            2
        } else {
            1
        };

        // Tile list (order matters: dense packing fills holes top-left first)
        let mut tiles: Vec<(Tile, usize, usize)> = vec![(Tile::Hero, 2, 2)];
        let alert_rows = if self.smart_alerts.is_empty() {
            0
        } else if self.smart_alerts.len() > 2 {
            2
        } else {
            1
        };
        if is_running {
            tiles.extend([(Tile::Health, 1, 1), (Tile::Cpu, 1, 1), (Tile::Mem, 1, 1), (Tile::Afk, 1, 1)]);
            if alert_rows > 0 {
                tiles.push((Tile::Alerts, 4, alert_rows));
            }
            if self.config.show_mod_profiler {
                tiles.extend([(Tile::Loaded, 2, 1), (Tile::Profiler, 2, 1)]);
            } else {
                tiles.push((Tile::Loaded, 4, 1));
            }
            tiles.push((Tile::Gmcm, 4, 1));
            tiles.extend([
                (Tile::Mods, 1, 1),
                (Tile::Backup, 1, 1),
                (Tile::Wiki, 2, 1),
                (Tile::Digest, 2, 1),
                (Tile::Smapi, 1, 1),
                (Tile::Terminal, 1, 1),
                (Tile::Coop, 1, 1),
                (Tile::God, 1, 1),
                (Tile::Farm, 1, 1),
                (Tile::Tools, 1, 1),
            ]);
        } else {
            tiles.extend([(Tile::Digest, 2, 1), (Tile::Mods, 1, 1), (Tile::Backup, 1, 1)]);
            if alert_rows > 0 {
                tiles.push((Tile::Alerts, 4, alert_rows));
            }
            tiles.extend([
                (Tile::Wiki, 2, 1),
                (Tile::Coop, 1, 1),
                (Tile::God, 1, 1),
                (Tile::Smapi, 1, 1),
                (Tile::Farm, 1, 1),
                (Tile::Tools, 1, 1),
                (Tile::Terminal, 1, 1),
            ]);
        }
        let spans: Vec<(usize, usize)> = tiles.iter().map(|t| (t.1, t.2)).collect();
        let (pos, rows) = pack(COLS, &spans);

        let view_h = ui.available_height();
        let mut actions = HomeActions::default();

        egui::ScrollArea::vertical()
            .id_salt("home_tiles_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let w = ui.available_width().max(480.0);
                let u = ((w - GAP * (COLS as f32 - 1.0)) / COLS as f32).floor();
                // Stretch rows so the board fills one screen when it can.
                let rh = ((view_h - FLOW_H - GAP - GAP * (rows as f32 - 1.0) - 4.0) / rows as f32)
                    .clamp(86.0, 132.0)
                    .floor();
                let grid_h = rows as f32 * rh + GAP * (rows as f32 - 1.0);
                let (area, _) = ui.allocate_exact_size(Vec2::new(w, grid_h), Sense::hover());
                for (k, &(tile, cw, chh)) in tiles.iter().enumerate() {
                    let (col, row) = pos[k];
                    let min = Pos2::new(area.left() + col as f32 * (u + GAP), area.top() + row as f32 * (rh + GAP));
                    let tw = if col + cw == COLS { area.right() - min.x } else { cw as f32 * u + (cw as f32 - 1.0) * GAP };
                    let r = Rect::from_min_size(min, Vec2::new(tw, chh as f32 * rh + (chh as f32 - 1.0) * GAP));
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    self.home_tile(ui, tile, r, time, &mut actions);
                }

                ui.add_space(GAP);
                stardew_stage_flowchart(ui, w, stage, is_running, active_cnt, skipped_cnt, err_cnt);
                self.home_terminal_drawer(ui, w);
            });

        self.apply_home_actions(actions);
    }

    fn apply_home_actions(&mut self, a: HomeActions) {
        if let Some(target) = a.go {
            if target == ActiveView::Backup || target == ActiveView::Editor {
                self.refresh_backups();
            }
            if self.view != target {
                self.view = target;
                self.view_switched_at = Instant::now();
            }
        }
        if let Some((gid, gname)) = a.gmcm {
            self.open_unified_mod_settings_by_gmcm_id(&gid, &gname);
        }
        if let Some(dir) = a.cfg_dir {
            self.open_unified_mod_settings(&dir);
        }
        if a.fix_all {
            self.auto_fix_all_local();
        } else if let Some(i) = a.fix_idx {
            self.apply_autofix(i);
        }
    }

    fn home_tile(&mut self, ui: &mut egui::Ui, tile: Tile, r: Rect, time: f32, act: &mut HomeActions) {
        match tile {
            Tile::Hero => self.tile_hero(ui, r, time),
            Tile::Alerts => self.tile_alerts(ui, r, act),
            Tile::Digest => self.tile_digest(ui, r, time, act),
            Tile::Mods => self.tile_mods(ui, r, time, act),
            Tile::Backup => self.tile_backup(ui, r, time, act),
            Tile::Wiki => self.tile_wiki(ui, r, time, act),
            Tile::Coop => self.tile_simple_nav(
                ui,
                r,
                time,
                act,
                "coop",
                COOP_BLUE,
                PixelIcon::Coop,
                "联机",
                if self.p2p_connected_hint.is_some() { "● 已连通" } else { "好友同玩" },
                if self.p2p_connected_hint.is_some() { "通道已连通，可以互传 Mod" } else { "比对双方 Mod · 缺的直接互传" },
                ActiveView::P2p,
            ),
            Tile::God => self.tile_simple_nav(
                ui,
                r,
                time,
                act,
                "god",
                STARDROP_PURPLE,
                PixelIcon::Coin,
                "上帝编辑",
                if self.companion.is_live_save_loaded() { "● 实时" } else { "离线" },
                if self.companion.is_live_save_loaded() { "游戏内实时修改已就绪" } else { "金钱、体力、好感等数值" },
                ActiveView::Editor,
            ),
            Tile::Smapi => self.tile_smapi(ui, r, time),
            Tile::Farm => self.tile_farm(ui, r, time, act),
            Tile::Tools => self.tile_tools(ui, r, time, act),
            Tile::Terminal => self.tile_terminal(ui, r, time),
            Tile::Health => self.tile_health(ui, r),
            Tile::Cpu => self.tile_perf(ui, r, true),
            Tile::Mem => self.tile_perf(ui, r, false),
            Tile::Afk => self.tile_afk(ui, r),
            Tile::Loaded => self.tile_loaded(ui, r),
            Tile::Profiler => self.tile_profiler(ui, r),
            Tile::Gmcm => self.tile_gmcm(ui, r, act),
        }
    }

    // ------------------------------------------------------------------------
    // Hero: L-shaped launch button with a docked side button in its notch
    // ------------------------------------------------------------------------
    fn tile_hero(&mut self, ui: &mut egui::Ui, rect: Rect, time: f32) {
        let running = self.smapi_proc.is_some();
        let nw = (rect.width() * 0.40).floor();
        let nh = (rect.height() * 0.36).floor().max(56.0);
        let notch = Rect::from_min_max(Pos2::new(rect.right() - nw, rect.bottom() - nh), rect.max);
        let a = Rect::from_min_max(rect.min, Pos2::new(rect.right(), notch.top() - GAP));
        let b = Rect::from_min_max(Pos2::new(rect.left(), rect.top() + 12.0), Pos2::new(notch.left() - GAP, rect.bottom()));

        let id = Id::new("home_hero");
        let ra = ui.interact(a, id.with("a"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let rb = ui.interact(b, id.with("b"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let hovered = ui.rect_contains_pointer(a) || ui.rect_contains_pointer(b);
        let pressed = ra.is_pointer_button_down_on() || rb.is_pointer_button_down_on();
        let clicked = ra.clicked() || rb.clicked();

        let (base, hi, lo) = if running {
            (BERRY_WARN, BERRY_HI, BERRY_LO)
        } else {
            (JUNIMO_GREEN, JUNIMO_HI, JUNIMO_LO)
        };
        let fill = if pressed {
            lo
        } else if hovered {
            mix(base, hi, 0.45)
        } else {
            base
        };
        let off = if pressed { Vec2::new(0.0, 2.0) } else { Vec2::ZERO };
        let (a2, b2) = (a.translate(off), b.translate(off));

        let p = ui.painter();
        let mut sh = PixelShapes::new();
        if !pressed {
            notched_fill(&mut sh, a.translate(Vec2::new(0.0, 4.0)), TILE_SHADOW, 4.0);
            notched_fill(&mut sh, b.translate(Vec2::new(0.0, 4.0)), TILE_SHADOW, 4.0);
        }
        pixel_box(&mut sh, a2, fill, WOOD_OUTLINE, 3.0, 4.0);
        pixel_box(&mut sh, b2, fill, WOOD_OUTLINE, 3.0, 4.0);
        let bi = b2.shrink(3.0);
        let ai = a2.shrink(3.0);
        sh.rect(bi, fill);
        sh.rect(ai, fill);
        // Bevel: light from the top-left, shade along the bottom edges
        sh.rect(Rect::from_min_max(ai.min, Pos2::new(ai.right(), ai.top() + 3.0)), mix(fill, Color32::WHITE, 0.35));
        sh.rect(Rect::from_min_max(Pos2::new(ai.left(), ai.top() + 3.0), Pos2::new(ai.left() + 2.0, bi.bottom())), mix(fill, Color32::WHITE, 0.2));
        sh.rect(Rect::from_min_max(Pos2::new(bi.left(), bi.bottom() - 3.0), bi.max), lo);
        sh.rect(Rect::from_min_max(Pos2::new(bi.right(), ai.bottom() - 3.0), ai.max), lo);
        // Field of tiny twinkles
        for k in 0..10u32 {
            let h = hash32(k.wrapping_mul(7919).wrapping_add(31));
            let x = ai.left() + 10.0 + (h % 1000) as f32 / 1000.0 * (ai.width() - 20.0);
            let y = ai.top() + 8.0 + ((h >> 10) % 1000) as f32 / 1000.0 * (bi.bottom() - ai.top() - 16.0);
            let inside = ai.contains(Pos2::new(x, y)) || bi.contains(Pos2::new(x, y));
            let tw = ((time * 1.7 + k as f32 * 2.1).sin() * 0.5 + 0.5) * 0.35;
            if inside && tw > 0.12 {
                sh.xywh(x.floor(), y.floor(), 2.0, 2.0, mix(fill, Color32::WHITE, tw));
            }
        }
        sh.paint(p);

        // Periodic diagonal shimmer sweep (and continuous while hovered)
        let cycle = if hovered { 1.6 } else { 5.0 };
        let k = (time % cycle) / 0.9;
        if k <= 1.0 {
            let total = rect.width() + 160.0;
            let x0 = rect.left() - 80.0 + k * total;
            for clip in [ai, bi] {
                let cp = p.with_clip_rect(clip);
                let mut s = PixelShapes::new();
                let mut y = rect.top();
                while y < rect.bottom() {
                    let x = (x0 + (y - rect.top()) * 0.45).floor();
                    s.xywh(x, y, 14.0, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 46));
                    s.xywh(x + 18.0, y, 4.0, 4.0, Color32::from_rgba_unmultiplied(255, 255, 255, 30));
                    y += 4.0;
                }
                s.paint(&cp);
            }
        }

        // Status (upper arm)
        let (fg, sub, shadow) = ink_on(base);
        let enabled_cnt = self
            .mods
            .iter()
            .filter(|m| m.enabled && !is_smapi_builtin_mod(m) && m.category != ModCategory::Framework)
            .count();
        let err_cnt = self
            .smart_alerts
            .iter()
            .filter(|a| !a.resolved && a.severity == AlertSeverity::Error)
            .count();
        let title = if err_cnt > 0 || !self.runtime_status.skipped_mods.is_empty() {
            "发现运行异常"
        } else if running && self.runtime_status.game_ready {
            "星露谷运行中"
        } else if running {
            "正在启动星露谷…"
        } else {
            "鹈鹕镇已就绪"
        };
        let tx = ai.left() + 18.0;
        text(p, Pos2::new(tx, ai.top() + 24.0), Align2::LEFT_CENTER, &i18n::localize_str(title), 21.0, fg, true, shadow);
        let smapi = self.paths.smapi_version.clone().unwrap_or_else(|| "未安装".into());
        let mut info = format!("SMAPI {smapi}  ·  {enabled_cnt} 个 Mod  ·  {}", self.profiles.active().name);
        if running {
            if let Some(t0) = self.game_launched_at {
                info = format!("{}  ·  {info}", format_duration_hms(t0.elapsed().as_secs()));
            }
        }
        let info = crate::theme::truncate_ellipsis(&info, ((ai.width() - 110.0) / 7.0).max(12.0) as usize);
        text(p, Pos2::new(tx, ai.top() + 50.0), Align2::LEFT_CENTER, &info, 13.0, sub, false, None);

        // Hopping Junimo on the upper arm
        let hop = if hovered { ((time * 9.0).sin().abs() * 6.0).floor() } else { ((time * 2.2).sin().max(0.0) * 3.0).floor() };
        let mut js = PixelShapes::new();
        let blink = (time * 10.0) as i32 % 43 == 0;
        junimo(&mut js, ai.right() - 52.0, ai.top() + 18.0 - hop, 3.5, if running { PARCHMENT_HI } else { GOLD_COIN }, blink);
        js.paint(p);

        // Big action label (lower arm): pixel play/stop glyph + text, sized to fit
        let label = if running { "停止星露谷物语" } else { "启动星露谷物语" };
        let label = i18n::localize_str(label);
        let size = ((bi.width() - 70.0) / (label.chars().count() as f32 * 0.95)).clamp(15.0, 27.0).floor();
        let ly = bi.bottom() - 30.0;
        let gx = bi.left() + 18.0;
        let mut g = PixelShapes::new();
        let pulse = if hovered { ((time * 6.0).sin() * 1.5).round() } else { 0.0 };
        if running {
            g.xywh(gx - 1.0, ly - 11.0, 24.0, 24.0, WOOD_OUTLINE);
            g.xywh(gx + 1.0, ly - 9.0, 20.0, 20.0, PARCHMENT_HI);
        } else {
            for i in 0..8 {
                let h = 26.0 - i as f32 * 3.0;
                g.xywh(gx + i as f32 * 3.0 + pulse, ly - h * 0.5 - 1.0, 3.0, h + 2.0, WOOD_OUTLINE);
            }
            for i in 0..7 {
                let h = 22.0 - i as f32 * 3.0;
                g.xywh(gx + 1.0 + i as f32 * 3.0 + pulse, ly - h * 0.5, 3.0, h, PARCHMENT_HI);
            }
        }
        g.paint(p);
        text(p, Pos2::new(gx + 36.0, ly + 1.0), Align2::LEFT_CENTER, &label, size, fg, true, shadow);

        if clicked {
            if running {
                self.stop_embedded_smapi();
            } else {
                self.start_embedded_smapi();
            }
        }

        self.tile_hero_notch(ui, notch, time);
    }

    fn tile_hero_notch(&mut self, ui: &mut egui::Ui, r: Rect, time: f32) {
        let running = self.smapi_proc.is_some();
        let (fill, title, sub) = if !running {
            (GOLD_COIN, "一键双开", "本地测试联机")
        } else if self.game_frozen {
            (JUNIMO_GREEN, "恢复运行", "解冻并显示窗口")
        } else {
            (COOP_BLUE, "冻结省电", "隐藏窗口 · CPU 归零")
        };
        let resp = ui
            .interact(r, Id::new("home_hero_notch"), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let hovered = ui.rect_contains_pointer(r);
        let body = tile_bg(ui.painter(), r, if hovered { mix(fill, Color32::WHITE, 0.15) } else { fill }, hovered, resp.is_pointer_button_down_on());
        let (fg, subc, shadow) = ink_on(fill);
        let p = ui.painter();
        let icon = if !running { PixelIcon::Coop } else { PixelIcon::Gear };
        paint_pixel_icon_at(p, icon, Pos2::new(body.left() + 12.0, body.center().y - 13.0), 2.6);
        let tx = body.left() + 46.0;
        text(p, Pos2::new(tx, body.center().y - 8.0), Align2::LEFT_CENTER, &i18n::localize_str(title), 16.0, fg, true, shadow);
        text(p, Pos2::new(tx, body.center().y + 12.0), Align2::LEFT_CENTER, &i18n::localize_str(sub), 11.5, subc, false, None);
        if hovered {
            hover_arrow(p, body, fg, time);
        }
        if resp.clicked() {
            if !running {
                self.start_dual_embedded_smapi();
            } else if self.game_frozen {
                if let Some(proc) = &self.smapi_proc {
                    if resume_game_process(proc.pid(), true).is_ok() {
                        self.total_frozen_secs += self.freeze_started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                        self.freeze_started_at = None;
                        self.game_frozen = false;
                        self.set_status("已恢复星露谷运行与窗口", false);
                    }
                }
            } else if let Some(proc) = &self.smapi_proc {
                if freeze_game_process(proc.pid(), true).is_ok() {
                    self.game_frozen = true;
                    self.freeze_started_at = Some(Instant::now());
                    self.afk_active = false;
                    self.set_status("已冻结星露谷并隐藏窗口（CPU 归零）", false);
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    // Navigation tiles
    // ------------------------------------------------------------------------

    /// Common clickable tile shell. Returns (body, hovered, clicked).
    fn nav_shell(ui: &mut egui::Ui, r: Rect, key: &str, fill: Color32) -> (Rect, bool, bool) {
        let resp = ui
            .interact(r, Id::new(("home_tile", key)), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        let hovered = ui.rect_contains_pointer(r);
        let body = tile_bg(ui.painter(), r, fill, hovered, resp.is_pointer_button_down_on());
        (body, hovered, resp.clicked())
    }

    #[allow(clippy::too_many_arguments)]
    fn tile_simple_nav(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        time: f32,
        act: &mut HomeActions,
        key: &str,
        fill: Color32,
        icon: PixelIcon,
        title: &str,
        badge: &str,
        caption: &str,
        target: ActiveView,
    ) {
        let (body, hovered, clicked) = Self::nav_shell(ui, r, key, fill);
        let (fg, sub, shadow) = ink_on(fill);
        let p = ui.painter();
        // Oversized faded icon as tile art
        let mut faint = p.clone();
        faint.multiply_opacity(0.22);
        let art_px = (body.height() / 18.0).clamp(3.0, 5.5);
        paint_pixel_icon_at(&faint, icon, Pos2::new(body.right() - art_px * 10.0 - 6.0, body.bottom() - art_px * 10.0 - 4.0), art_px);
        tile_header(p, body, icon, title, fg, shadow);
        text(p, Pos2::new(body.left() + 12.0, body.center().y + 6.0), Align2::LEFT_CENTER, &i18n::localize_str(badge), 22.0, fg, true, shadow);
        let cap = crate::theme::truncate_ellipsis(&i18n::localize_str(caption), ((body.width() - 20.0) / 11.5) as usize);
        text(p, Pos2::new(body.left() + 12.0, body.bottom() - 16.0), Align2::LEFT_CENTER, &cap, 12.0, sub, false, None);
        if hovered {
            hover_arrow(p, body, fg, time);
        }
        if clicked {
            act.go = Some(target);
        }
    }

    fn tile_mods(&mut self, ui: &mut egui::Ui, r: Rect, time: f32, act: &mut HomeActions) {
        let visible = || self.mods.iter().filter(|m| !is_smapi_builtin_mod(m) && m.category != ModCategory::Framework);
        let total = visible().count();
        let enabled = visible().filter(|m| m.enabled).count();
        let upd = self
            .mods
            .iter()
            .filter(|m| !is_smapi_builtin_mod(m) && self.available_updates.contains_key(&m.dir_name))
            .count();
        let fill = GOLD_COIN;
        let (body, hovered, clicked) = Self::nav_shell(ui, r, "mods", fill);
        let (fg, sub, shadow) = ink_on(fill);
        let p = ui.painter();
        tile_header(p, body, PixelIcon::Chest, "MOD 库", fg, shadow);
        let shown = ui.ctx().animate_value_with_time(Id::new("home_mods_count"), enabled as f32, 0.6).round() as usize;
        big_value(p, Pos2::new(body.left() + 12.0, body.center().y + 16.0), &shown.to_string(), &format!("/ {total}"), 30.0, fg, sub, shadow);
        let bar = Rect::from_min_size(Pos2::new(body.left() + 12.0, body.bottom() - 16.0), Vec2::new(body.width() - 24.0, 7.0));
        mini_bar(p, bar, if total == 0 { 0.0 } else { enabled as f32 / total as f32 }, JUNIMO_GREEN, mix(fill, WOOD_OUTLINE, 0.25));
        if upd > 0 {
            let chip = format!("{upd} {}", i18n::localize_str("可更新"));
            let g = p.layout_no_wrap(chip.clone(), FontId::new(11.5, FontFamily::Proportional), PARCHMENT_HI);
            let cr = Rect::from_min_size(Pos2::new(body.right() - g.size().x - 22.0, body.top() + 34.0), Vec2::new(g.size().x + 12.0, 18.0));
            let mut sh = PixelShapes::new();
            pixel_box(&mut sh, cr, BERRY_WARN, WOOD_OUTLINE, 1.5, 2.0);
            sh.paint(p);
            p.galley(Pos2::new(cr.left() + 6.0, cr.center().y - g.size().y * 0.5), g, PARCHMENT_HI);
        }
        if hovered {
            hover_arrow(p, body, fg, time);
        }
        if clicked {
            act.go = Some(ActiveView::Mods);
        }
    }

    fn tile_backup(&mut self, ui: &mut egui::Ui, r: Rect, time: f32, act: &mut HomeActions) {
        let fill = WOOD_MID;
        let (body, hovered, clicked) = Self::nav_shell(ui, r, "backup", fill);
        let (fg, sub, shadow) = ink_on(fill);
        let p = ui.painter().clone();
        tile_header(&p, body, PixelIcon::SaveBox, "存档备份", fg, shadow);
        big_value(&p, Pos2::new(body.left() + 12.0, body.center().y + 14.0), &self.backups.len().to_string(), "份快照", 28.0, fg, sub, shadow);
        let cap = format!("{} · {}", self.config.backup.tier.label(), format_bytes(self.saves_size_bytes));
        text(&p, Pos2::new(body.left() + 12.0, body.bottom() - 15.0), Align2::LEFT_CENTER, &cap, 12.0, sub, false, None);
        // Quick action docked in the corner
        let btn = Rect::from_min_size(Pos2::new(body.right() - 58.0, body.bottom() - 30.0), Vec2::new(48.0, 22.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(btn));
        if pixel_button_sized(&mut child, "备份", PixelBtnStyle::Green, btn.size())
            .on_hover_text("立即备份全部存档")
            .clicked()
        {
            self.run_save_backup("首页备份");
        } else if clicked {
            act.go = Some(ActiveView::Backup);
        }
        if hovered {
            hover_arrow(&p, body, fg, time);
        }
    }

    /// Live tile that flips between today's luck/weather, money and bundle progress.
    fn tile_digest(&mut self, ui: &mut egui::Ui, r: Rect, time: f32, act: &mut HomeActions) {
        let fill = PARCHMENT_CARD;
        let (body, hovered, clicked) = Self::nav_shell(ui, r, "digest", fill);
        let p = ui.painter().clone();
        let snap: Option<(RawGameState, bool)> = if self.companion.is_live_save_loaded() {
            self.companion.live_state.clone().map(|st| (st, true))
        } else {
            self.cached_dashboards.first().map(|(rec, _)| (rec.state.clone(), false))
        };
        tile_header(&p, body, PixelIcon::Sparkle, "今日谷内", INK_PRIMARY, None);
        if clicked {
            act.go = Some(ActiveView::Dashboard);
        }
        let Some((st, live)) = snap else {
            let g = p.layout(
                i18n::localize_str("进入一次存档后，这里会轮流显示今日运势、明日天气、资金和献祭进度。").into_owned(),
                FontId::new(12.5, FontFamily::Proportional),
                INK_MUTED,
                body.width() - 24.0,
            );
            p.galley(Pos2::new(body.left() + 12.0, body.top() + 36.0), g, INK_MUTED);
            if hovered {
                hover_arrow(&p, body, INK_PRIMARY, time);
            }
            return;
        };
        let d = compute_derived(&st);

        // Live badge
        let (bt, bf, bfg) = if live { ("● 实时", JUNIMO_GREEN, Color32::WHITE) } else { ("离线缓存", HONEY_SOFT, WOOD_DARK) };
        let bt = i18n::localize_str(bt);
        let bg = p.layout_no_wrap(bt.to_string(), FontId::new(11.5, FontFamily::Proportional), bfg);
        let br = Rect::from_min_size(Pos2::new(body.right() - bg.size().x - 34.0, body.top() + 9.0), Vec2::new(bg.size().x + 12.0, 18.0));
        let mut sh = PixelShapes::new();
        pixel_box(&mut sh, br, bf, mix(bf, WOOD_OUTLINE, 0.5), 1.5, 2.0);
        sh.paint(&p);
        p.galley(Pos2::new(br.left() + 6.0, br.center().y - bg.size().y * 0.5), bg, bfg);

        // Page rotation (paused while hovered); dots are clickable
        const PAGES: usize = 3;
        const PERIOD: f32 = 4.5;
        let mem = Id::new("home_digest_page");
        let (mut page, mut since) = ui.data(|m| m.get_temp::<(usize, f32)>(mem)).unwrap_or((0, time));
        if hovered {
            since = since.max(time - 0.4);
        } else if time - since > PERIOD {
            page = (page + 1) % PAGES;
            since = time;
        }
        let dots_y = body.bottom() - 12.0;
        for i in 0..PAGES {
            let dr = Rect::from_center_size(Pos2::new(body.right() - 16.0 - (PAGES - 1 - i) as f32 * 12.0, dots_y), Vec2::splat(12.0));
            let dresp = ui.interact(dr, Id::new(("home_digest_dot", i)), Sense::click());
            if dresp.clicked() {
                page = i;
                since = time;
            }
            let mut s = PixelShapes::new();
            let c = if i == page { GOLD_COIN } else { mix(fill, WOOD_MID, 0.35) };
            pixel_box(&mut s, Rect::from_center_size(dr.center(), Vec2::splat(7.0)), c, WOOD_OUTLINE, 1.0, 0.0);
            s.paint(&p);
        }
        ui.data_mut(|m| m.insert_temp(mem, (page, since)));

        let e = 1.0 - (1.0 - ((time - since) / 0.35).clamp(0.0, 1.0)).powi(3);
        let dx = ((1.0 - e) * 24.0).round();
        let cp = p.with_clip_rect(Rect::from_min_max(Pos2::new(body.left() + 4.0, body.top() + 30.0), Pos2::new(body.right() - 4.0, body.bottom() - 4.0)));
        let x0 = body.left() + 12.0 + dx;
        let ink = INK_PRIMARY.gamma_multiply(e);
        let muted = INK_MUTED.gamma_multiply(e);
        let mid = body.top() + 30.0 + (body.height() - 46.0) * 0.5;
        match page {
            0 => {
                weather_icon(&cp, Pos2::new(x0 + 16.0, mid), d.weather_tomorrow_label, time);
                text(&cp, Pos2::new(x0 + 42.0, mid - 9.0), Align2::LEFT_CENTER, &format!("{} {}", i18n::localize_str("明日"), d.weather_tomorrow_label), 17.0, ink, true, None);
                text(&cp, Pos2::new(x0 + 42.0, mid + 12.0), Align2::LEFT_CENTER, &format!("{} · {}", st.farm_name, d.calendar_label), 12.0, muted, false, None);
                let lx = body.center().x + 30.0 + dx;
                if lx < body.right() - 90.0 {
                    text(&cp, Pos2::new(lx, mid - 9.0), Align2::LEFT_CENTER, &format!("{} {}", i18n::localize_str("运势"), d.luck_percent_label), 17.0, ink, true, None);
                    text(&cp, Pos2::new(lx, mid + 12.0), Align2::LEFT_CENTER, d.luck_label, 12.0, muted, false, None);
                }
            }
            1 => {
                big_value(&cp, Pos2::new(x0, mid + 12.0), &format_gold_compact(st.money), "g", 28.0, GOLD_LO.gamma_multiply(e), muted, None);
                let lx = body.center().x + 30.0 + dx;
                if lx < body.right() - 90.0 {
                    text(&cp, Pos2::new(lx, mid - 9.0), Align2::LEFT_CENTER, &format!("+{}", format_gold_compact(st.shipping_bin_value)), 17.0, ink, true, None);
                    text(&cp, Pos2::new(lx, mid + 12.0), Align2::LEFT_CENTER, &i18n::localize_str("今日出货箱"), 12.0, muted, false, None);
                }
            }
            _ => {
                let ratio = if d.total_bundles == 0 { 0.0 } else { d.completed_bundles as f32 / d.total_bundles as f32 };
                text(&cp, Pos2::new(x0, mid - 10.0), Align2::LEFT_CENTER, &format!("{} {}/{}", i18n::localize_str("献祭收集包"), d.completed_bundles, d.total_bundles), 16.0, ink, true, None);
                let bar = Rect::from_min_size(Pos2::new(x0, mid + 4.0), Vec2::new((body.width() * 0.55).floor(), 9.0));
                mini_bar(&cp, bar, ratio, JUNIMO_GREEN, PARCHMENT_DIM);
                let lx = bar.right() + 16.0;
                text(&cp, Pos2::new(lx, mid - 10.0), Align2::LEFT_CENTER, &format!("{}", d.farm_todo_count), 20.0, ink, true, None);
                text(&cp, Pos2::new(lx, mid + 10.0), Align2::LEFT_CENTER, &i18n::localize_str("件农场待办"), 12.0, muted, false, None);
            }
        }
        if hovered {
            hover_arrow(&p, body, INK_PRIMARY, time);
        }
    }

    fn tile_wiki(&mut self, ui: &mut egui::Ui, r: Rect, time: f32, act: &mut HomeActions) {
        let fill = Color32::from_rgb(236, 244, 222);
        let (body, hovered, clicked) = Self::nav_shell(ui, r, "wiki", fill);
        let p = ui.painter().clone();
        tile_header(&p, body, PixelIcon::Book, "星露谷百科", INK_PRIMARY, None);
        let inner = Rect::from_min_max(Pos2::new(body.left() + 12.0, body.top() + 32.0), Pos2::new(body.right() - 12.0, body.bottom() - 8.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
        child.set_clip_rect(inner.expand(2.0));
        let mut searched = false;
        child.horizontal(|ui| {
            let resp = ui.add_sized(
                Vec2::new((ui.available_width() - 58.0).max(80.0), 26.0),
                egui::TextEdit::singleline(&mut self.wiki.query).hint_text(i18n::localize_str("搜索：鱼、村民、礼物…")),
            );
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (pixel_button_sized(ui, "搜索", PixelBtnStyle::Green, Vec2::new(50.0, 26.0)).clicked() || enter)
                && !self.wiki.query.trim().is_empty()
            {
                searched = true;
            }
        });
        if inner.height() > 56.0 {
            child.add_space(6.0);
            let lang = self.wiki.lang;
            let mut open: Option<String> = None;
            child.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (label, target) in lang.quick_topics().iter().take(5) {
                    if ui.available_width() < 60.0 {
                        break;
                    }
                    if pixel_chip_button(ui, label, PixelBtnStyle::Parchment).clicked() {
                        open = Some(target.to_string());
                    }
                }
            });
            if let Some(t) = open {
                self.wiki.open_page(lang, t, false, true);
                act.go = Some(ActiveView::Wiki);
            }
        }
        if searched {
            let q = self.wiki.query.trim().to_string();
            self.wiki.trigger_search();
            self.config.wiki_recent_searches.retain(|x| x != &q);
            self.config.wiki_recent_searches.insert(0, q);
            self.config.wiki_recent_searches.truncate(10);
            self.config.save();
            act.go = Some(ActiveView::Wiki);
        } else if clicked {
            act.go = Some(ActiveView::Wiki);
        }
        if hovered {
            hover_arrow(&p, body, INK_PRIMARY, time);
        }
    }

    fn tile_smapi(&mut self, ui: &mut egui::Ui, r: Rect, time: f32) {
        let fill = PARCHMENT_CARD;
        let resp = ui.interact(r, Id::new(("home_tile", "smapi")), Sense::hover());
        let _ = resp;
        let hovered = ui.rect_contains_pointer(r);
        let body = tile_bg(ui.painter(), r, fill, false, false);
        let p = ui.painter().clone();
        tile_header(&p, body, PixelIcon::Scroll, "SMAPI", INK_PRIMARY, None);
        let cur = self.paths.smapi_version.clone();
        let latest = self.latest_smapi.as_ref().map(|r| r.version.clone());
        text(
            &p,
            Pos2::new(body.left() + 12.0, body.center().y + 2.0),
            Align2::LEFT_CENTER,
            &cur.clone().unwrap_or_else(|| i18n::localize_str("未安装").into_owned()),
            24.0,
            INK_PRIMARY,
            true,
            None,
        );
        let slot = Rect::from_min_size(Pos2::new(body.left() + 10.0, body.bottom() - 32.0), Vec2::new(body.width() - 20.0, 24.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(slot).layout(Layout::left_to_right(Align::Center)));
        if self.paths.smapi_bin.is_none() {
            if pixel_chip_button(&mut child, "一键安装", PixelBtnStyle::Green).clicked() {
                self.start_smapi_install();
            }
        } else if self.smapi_has_update() {
            let lbl = format!("{} {}", i18n::localize_str("更新到"), latest.unwrap_or_default());
            if pixel_chip_button(&mut child, &lbl, PixelBtnStyle::Gold).clicked() {
                self.start_smapi_install();
            }
        } else {
            check_chip(&mut child, &i18n::localize_str("已是最新版"), true);
        }
        if self.install_rx.is_some() {
            let bar = Rect::from_min_size(Pos2::new(body.left() + 12.0, body.top() + 34.0), Vec2::new(body.width() - 24.0, 6.0));
            mini_bar(&p, bar, self.install_progress, JUNIMO_GREEN, PARCHMENT_DIM);
        }
        let _ = (hovered, time);
    }

    fn tile_farm(&mut self, ui: &mut egui::Ui, r: Rect, time: f32, act: &mut HomeActions) {
        let fill = Color32::from_rgb(226, 240, 206);
        let (body, hovered, clicked) = Self::nav_shell(ui, r, "farm", fill);
        let p = ui.painter();
        tile_header(p, body, PixelIcon::Heart, "农场看板", INK_PRIMARY, None);
        if let Some(rep) = &self.checkup_report {
            big_value(p, Pos2::new(body.left() + 12.0, body.center().y + 14.0), &format!("{:.0}", rep.perfection_pct), "% 完美度", 28.0, JUNIMO_LO, INK_MUTED, None);
            // Grandpa's candles
            let mut sh = PixelShapes::new();
            for k in 0..4u8 {
                let x = body.left() + 12.0 + k as f32 * 14.0;
                let y = body.bottom() - 22.0;
                sh.xywh(x, y + 4.0, 6.0, 10.0, if k < rep.grandpa_candles { PARCHMENT_HI } else { PARCHMENT_DIM });
                if k < rep.grandpa_candles {
                    let fl = ((time * 8.0 + k as f32).sin() * 0.8).round();
                    sh.xywh(x + 2.0, y - 1.0 + fl, 2.0, 4.0, GOLD_COIN);
                }
            }
            sh.paint(p);
            text(p, Pos2::new(body.left() + 70.0, body.bottom() - 15.0), Align2::LEFT_CENTER, &i18n::localize_str("爷爷的蜡烛"), 11.5, INK_MUTED, false, None);
        } else {
            text(p, Pos2::new(body.left() + 12.0, body.center().y + 4.0), Align2::LEFT_CENTER, &i18n::localize_str("体检 · 预测"), 20.0, INK_PRIMARY, true, None);
            text(p, Pos2::new(body.left() + 12.0, body.bottom() - 15.0), Align2::LEFT_CENTER, &i18n::localize_str("完美度、运势、矿层"), 12.0, INK_MUTED, false, None);
        }
        if hovered {
            hover_arrow(p, body, INK_PRIMARY, time);
        }
        if clicked {
            act.go = Some(if self.checkup_report.is_some() { ActiveView::Checkup } else { ActiveView::Dashboard });
        }
    }

    fn tile_tools(&mut self, ui: &mut egui::Ui, r: Rect, time: f32, act: &mut HomeActions) {
        let fill = Color32::from_rgb(240, 222, 196);
        let (body, hovered, clicked) = Self::nav_shell(ui, r, "tools", fill);
        let p = ui.painter();
        tile_header(p, body, PixelIcon::Gear, "工具棚", INK_PRIMARY, None);
        let icons = [PixelIcon::Camera, PixelIcon::Keyboard, PixelIcon::Alert];
        let n = icons.len() as f32;
        let slot = ((body.width() - 24.0 - 6.0 * (n - 1.0)) / n).min(40.0).floor();
        for (i, icon) in icons.iter().enumerate() {
            let x = body.left() + 12.0 + i as f32 * (slot + 6.0);
            let y = body.center().y - slot * 0.5 + 4.0;
            let b = if hovered { ((time * 5.0 + i as f32 * 1.1).sin() * 2.0).round() } else { 0.0 };
            let sr = Rect::from_min_size(Pos2::new(x, y + b), Vec2::splat(slot));
            let mut sh = PixelShapes::new();
            slot_frame(&mut sh, sr, PARCHMENT_HI, WOOD_MID, 1.5);
            sh.paint(p);
            let px = (slot / 14.0).max(1.4);
            paint_pixel_icon_at(p, *icon, sr.center() - Vec2::splat(px * 5.0), px);
        }
        text(p, Pos2::new(body.left() + 12.0, body.bottom() - 13.0), Align2::LEFT_CENTER, &i18n::localize_str("延迟摄影 · 快捷键 · 排障"), 11.5, INK_MUTED, false, None);
        if hovered {
            hover_arrow(p, body, INK_PRIMARY, time);
        }
        if clicked {
            act.go = Some(ActiveView::Studio);
        }
    }

    fn tile_terminal(&mut self, ui: &mut egui::Ui, r: Rect, time: f32) {
        let fill = TERM_BG;
        let resp = ui
            .interact(r, Id::new(("home_tile", "terminal")), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text(i18n::localize_str("点击展开 / 收起下方的 SMAPI 终端"));
        let hovered = ui.rect_contains_pointer(r);
        let body = tile_bg(ui.painter(), r, fill, hovered, resp.is_pointer_button_down_on());
        let p = ui.painter();
        tile_header(p, body, PixelIcon::Keyboard, "SMAPI 终端", TERM_TEXT, Some(Color32::BLACK));
        let cp = p.with_clip_rect(body.shrink(4.0));
        let lines: Vec<&LogLine> = self.console_logs.iter().rev().take(3).collect();
        let mono = FontId::monospace(10.5);
        if lines.is_empty() {
            cp.text(Pos2::new(body.left() + 12.0, body.top() + 40.0), Align2::LEFT_CENTER, "$ _", mono.clone(), TERM_DIM);
        }
        for (k, line) in lines.iter().rev().enumerate() {
            let c = match line.level {
                LogLevel::Error => TERM_RED,
                LogLevel::Warn => TERM_GOLD,
                LogLevel::Alert => TERM_GREEN,
                LogLevel::Trace | LogLevel::Debug => TERM_DIM,
                LogLevel::Info => TERM_TEXT,
            };
            let s = crate::theme::truncate_ellipsis(&line.raw, ((body.width() - 24.0) / 6.4) as usize);
            cp.text(Pos2::new(body.left() + 12.0, body.top() + 40.0 + k as f32 * 13.0), Align2::LEFT_CENTER, s, mono.clone(), c);
        }
        // Blinking cursor + state
        if (time * 2.0) as i32 % 2 == 0 {
            let mut sh = PixelShapes::new();
            sh.xywh(body.left() + 12.0, body.bottom() - 18.0, 7.0, 10.0, TERM_GREEN);
            sh.paint(p);
        }
        let st = if self.show_terminal_drawer { "已展开 ▼" } else { "点击展开" };
        text(p, Pos2::new(body.left() + 26.0, body.bottom() - 13.0), Align2::LEFT_CENTER, &i18n::localize_str(st), 11.5, TERM_DIM, false, None);
        if resp.clicked() {
            self.show_terminal_drawer = !self.show_terminal_drawer;
        }
    }

    // ------------------------------------------------------------------------
    // Running-state tiles
    // ------------------------------------------------------------------------

    fn tile_health(&mut self, ui: &mut egui::Ui, r: Rect) {
        let health = summarize_smapi_health(&self.runtime_status, &self.smart_alerts);
        let col = if health.health_score >= 85 {
            JUNIMO_GREEN
        } else if health.health_score >= 60 {
            HONEY_GOLD
        } else {
            BERRY_WARN
        };
        let body = tile_bg(ui.painter(), r, mix(col, PARCHMENT_HI, 0.82), false, false);
        let p = ui.painter();
        tile_header(p, body, PixelIcon::Heart, "SMAPI 健康度", INK_PRIMARY, None);
        let shown = ui.ctx().animate_value_with_time(Id::new("home_health"), health.health_score as f32, 0.8).round();
        big_value(p, Pos2::new(body.left() + 12.0, body.center().y + 16.0), &format!("{shown:.0}"), "分", 32.0, col, INK_MUTED, None);
        let cap = format!(
            "{} {} · {} {} · {} {}",
            i18n::localize_str("正常"),
            health.active_count,
            i18n::localize_str("警告"),
            health.warning_count,
            i18n::localize_str("异常"),
            health.error_or_skipped_count
        );
        text(p, Pos2::new(body.left() + 12.0, body.bottom() - 15.0), Align2::LEFT_CENTER, &cap, 11.5, INK_MUTED, false, None);
    }

    fn tile_perf(&mut self, ui: &mut egui::Ui, r: Rect, cpu: bool) {
        let body = tile_bg(ui.painter(), r, PARCHMENT_CARD, false, false);
        let inner = Rect::from_min_max(Pos2::new(body.left() + 10.0, body.top() + 8.0), Pos2::new(body.right() - 10.0, body.bottom() - 8.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
        c.set_clip_rect(body.shrink(2.0));
        let latest = &self.perf_history.latest;
        if cpu {
            let v = latest.cpu_percent;
            let colr = if v >= 140.0 { BERRY_WARN } else if v >= 75.0 { HONEY_GOLD } else { JUNIMO_GREEN };
            c.horizontal(|ui| {
                pixel_bold_label(ui, "CPU", 13.5, INK_PRIMARY);
                let procs = latest.process_count.max(1);
                let tag = if self.smapi_proc_second.is_some() { format!("双开 · {procs} 进程") } else { format!("{procs} 进程") };
                ui.label(RichText::new(tag).size(11.0).color(INK_MUTED));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    pixel_bold_label(ui, &format!("{v:.0}%"), 19.0, colr);
                });
            });
            let max_cpu = self.perf_history.cpu_points.iter().copied().fold(100.0_f32, f32::max);
            pixel_perf_bars(&mut c, &self.perf_history.cpu_points, max_cpu, colr, (inner.height() - 30.0).max(20.0));
        } else {
            let mem = latest.mem_mb;
            let peak = self.perf_history.peak_mem_mb.max(mem);
            c.horizontal(|ui| {
                pixel_bold_label(ui, "内存", 13.5, INK_PRIMARY);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let t = if mem >= 1024.0 { format!("{:.2} GB", mem / 1024.0) } else { format!("{mem:.0} MB") };
                    pixel_bold_label(ui, &t, 19.0, COOP_BLUE);
                });
            });
            pixel_perf_bars(&mut c, &self.perf_history.mem_points, (peak * 1.15).max(512.0), COOP_BLUE, (inner.height() - 30.0).max(20.0));
        }
    }

    fn tile_afk(&mut self, ui: &mut egui::Ui, r: Rect) {
        let body = tile_bg(ui.painter(), r, Color32::from_rgb(222, 236, 246), false, false);
        let p = ui.painter().clone();
        tile_header(&p, body, PixelIcon::Calendar, "定时挂机", INK_PRIMARY, None);
        let inner = Rect::from_min_max(Pos2::new(body.left() + 10.0, body.top() + 32.0), Pos2::new(body.right() - 10.0, body.bottom() - 6.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
        c.set_clip_rect(body.shrink(2.0));
        let frozen_now = self.freeze_started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0);
        let total_frozen = self.total_frozen_secs + if self.game_frozen { frozen_now } else { 0 };
        if self.afk_active {
            let el = self.afk_started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0);
            pixel_bold_label(&mut c, &format_duration_hms(el), 18.0, COOP_BLUE);
            c.label(RichText::new(format!("/ {} {}", self.afk_target_minutes, i18n::localize_str("分钟后冻结"))).size(11.5).color(INK_MUTED));
            if pixel_chip_button(&mut c, "停止挂机", PixelBtnStyle::Red).clicked() {
                set_game_window_visible(true);
                self.afk_active = false;
            }
        } else if self.game_frozen {
            pixel_bold_label(&mut c, "已冻结", 18.0, COOP_BLUE);
            c.label(RichText::new(format!("{} {}", i18n::localize_str("累计"), format_duration_hms(total_frozen))).size(11.5).color(INK_MUTED));
        } else {
            c.horizontal(|ui| {
                ui.add(egui::DragValue::new(&mut self.afk_target_minutes).range(1..=600).suffix(" 分"));
                if pixel_chip_button(ui, "开始", PixelBtnStyle::Green).clicked() {
                    set_game_window_visible(false);
                    self.afk_active = true;
                    self.afk_started_at = Some(Instant::now());
                    self.set_status(format!("已开启后台挂机（{} 分钟后自动冻结提醒）", self.afk_target_minutes), false);
                }
            });
            c.label(RichText::new(i18n::localize_str("隐藏窗口，游戏时间继续走")).size(11.5).color(INK_MUTED));
        }
    }

    fn tile_loaded(&mut self, ui: &mut egui::Ui, r: Rect) {
        let body = tile_bg(ui.painter(), r, PARCHMENT_CARD, false, false);
        let inner = Rect::from_min_max(Pos2::new(body.left() + 10.0, body.top() + 8.0), Pos2::new(body.right() - 10.0, body.bottom() - 6.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
        c.set_clip_rect(body.shrink(2.0));
        let n = self.runtime_status.active_mods.len();
        c.horizontal(|ui| {
            draw_pixel_icon(ui, PixelIcon::Chest, 1.8);
            pixel_bold_label(ui, &format!("本次加载 ({n})"), 14.0, INK_PRIMARY);
            if !self.runtime_status.skipped_mods.is_empty() {
                pixel_badge(ui, &format!("跳过 {}", self.runtime_status.skipped_mods.len()), BERRY_SOFT, BERRY_WARN);
            }
        });
        egui::ScrollArea::vertical()
            .id_salt("home_loaded_list")
            .max_height((inner.height() - 26.0).max(20.0))
            .show(&mut c, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(4.0, 3.0);
                    for s in &self.runtime_status.skipped_mods {
                        pixel_badge(ui, &crate::theme::truncate_ellipsis(&s.name, 18), BERRY_SOFT, BERRY_WARN);
                    }
                    for m in &self.runtime_status.active_mods {
                        pixel_badge(ui, &crate::theme::truncate_ellipsis(&m.name, 18), JUNIMO_SOFT, JUNIMO_LO);
                    }
                    if n == 0 && self.runtime_status.skipped_mods.is_empty() {
                        ui.label(RichText::new(i18n::localize_str("游戏加载中，Mod 会陆续出现在这里…")).size(12.0).color(INK_MUTED));
                    }
                });
            });
    }

    fn tile_profiler(&mut self, ui: &mut egui::Ui, r: Rect) {
        let body = tile_bg(ui.painter(), r, PARCHMENT_CARD, false, false);
        let inner = Rect::from_min_max(Pos2::new(body.left() + 10.0, body.top() + 8.0), Pos2::new(body.right() - 10.0, body.bottom() - 6.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
        c.set_clip_rect(body.shrink(2.0));
        let max_rows = (((inner.height() - 26.0) / 22.0).floor() as usize).clamp(1, 5);
        let (live_rows, src_tag) = self.profiler_data.best_live_metrics(max_rows);
        let (rows, weight_mode, badge) = if !live_rows.is_empty() {
            (live_rows, false, src_tag)
        } else {
            (estimate_mod_load_weights(&self.mods, max_rows), true, "负载权重分析")
        };
        c.horizontal(|ui| {
            draw_pixel_icon(ui, PixelIcon::Scroll, 1.8);
            pixel_bold_label(ui, "Mod 耗时与负载", 14.0, INK_PRIMARY);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                pixel_badge(ui, badge, HONEY_SOFT, WOOD_DARK);
            });
        });
        if rows.is_empty() {
            c.label(RichText::new(i18n::localize_str("当前方案暂无已开启 Mod。")).size(12.0).color(INK_MUTED));
            return;
        }
        let sum: f64 = rows.iter().map(|(_, v)| *v).sum::<f64>().max(1.0);
        let max = rows.first().map(|(_, m)| *m).unwrap_or(1.0).max(0.1);
        for (mid, val) in &rows {
            let pct = (*val / sum * 100.0).min(100.0);
            let name = crate::theme::truncate_ellipsis(mid.rsplit('.').next().unwrap_or(mid), 14);
            let col = if pct >= 40.0 { BERRY_WARN } else if pct >= 22.0 { HONEY_GOLD } else { JUNIMO_GREEN };
            let lbl = if weight_mode { format!("{name} · {val:.1}MB") } else { format!("{name} · {val:.0}ms") };
            pixel_progress_bar(&mut c, (*val / max) as f32, &lbl, col);
            c.add_space(2.0);
        }
    }

    fn tile_gmcm(&mut self, ui: &mut egui::Ui, r: Rect, act: &mut HomeActions) {
        let body = tile_bg(ui.painter(), r, PARCHMENT_CARD, false, false);
        let inner = Rect::from_min_max(Pos2::new(body.left() + 10.0, body.top() + 8.0), Pos2::new(body.right() - 10.0, body.bottom() - 6.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
        c.set_clip_rect(body.shrink(2.0));
        let in_game_ready = self.companion.connected || self.runtime_status.game_ready;
        c.horizontal(|ui| {
            draw_pixel_icon(ui, PixelIcon::Gear, 1.8);
            pixel_bold_label(ui, "祝尼魔设置中心", 14.0, INK_PRIMARY);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if pixel_chip_button(ui, "刷新", PixelBtnStyle::Parchment).clicked() {
                    self.companion.request_gmcm_mods();
                    self.companion.force_poll();
                }
                if self.gmcm_connected && !self.gmcm_mods.is_empty() {
                    pixel_badge(ui, &format!("实时同步 · {} 个", self.gmcm_mods.len()), JUNIMO_SOFT, JUNIMO_GREEN);
                } else if in_game_ready {
                    pixel_badge(ui, "config.json 快捷调参", JUNIMO_SOFT, JUNIMO_GREEN);
                } else {
                    pixel_badge(ui, "等待游戏加载…", HONEY_SOFT, WOOD_DARK);
                }
            });
        });
        c.add_space(6.0);
        if self.gmcm_connected && !self.gmcm_mods.is_empty() {
            let auto_tr = self.config.auto_translate_zh;
            egui::ScrollArea::horizontal().id_salt("home_gmcm_h").show(&mut c, |ui| {
                ui.horizontal(|ui| {
                    for gm in &self.gmcm_mods {
                        let (disp, orig) = self.translator.get_pair(&gm.name, auto_tr);
                        let t = match orig {
                            Some(o) => format!("{disp} ({o})"),
                            None => disp,
                        };
                        if pixel_chip_button(ui, &t, PixelBtnStyle::Gold).clicked() {
                            act.gmcm = Some((gm.mod_id.clone(), gm.name.clone()));
                        }
                    }
                });
            });
        } else if in_game_ready {
            let cfg: Vec<(String, String)> = self
                .mods
                .iter()
                .filter(|m| m.enabled && !is_smapi_builtin_mod(m) && m.path.join("config.json").is_file())
                .take(16)
                .map(|m| (m.dir_name.clone(), m.name.clone()))
                .collect();
            if cfg.is_empty() {
                c.label(RichText::new(i18n::localize_str("当前已开启的 Mod 暂无可调参数。")).size(12.0).color(INK_MUTED));
            } else {
                egui::ScrollArea::horizontal().id_salt("home_gmcm_cfg").show(&mut c, |ui| {
                    ui.horizontal(|ui| {
                        for (dir, name) in cfg {
                            if pixel_chip_button(ui, &crate::theme::truncate_ellipsis(&name, 16), PixelBtnStyle::Gold).clicked() {
                                act.cfg_dir = Some(dir);
                            }
                        }
                    });
                });
            }
        } else {
            c.label(RichText::new(i18n::localize_str("游戏加载完成后，接入祝尼魔设置中心或含 config.json 的 Mod 会出现在这里。")).size(12.0).color(INK_MUTED));
        }
    }

    fn tile_alerts(&mut self, ui: &mut egui::Ui, r: Rect, act: &mut HomeActions) {
        let unresolved_err = self.smart_alerts.iter().any(|a| !a.resolved && a.severity == AlertSeverity::Error);
        let fill = if unresolved_err { Color32::from_rgb(252, 226, 214) } else { HONEY_SOFT };
        let body = tile_bg(ui.painter(), r, fill, false, false);
        let mut sh = PixelShapes::new();
        sh.xywh(body.left() + 3.0, body.top() + 3.0, 5.0, body.height() - 6.0, if unresolved_err { BERRY_WARN } else { GOLD_COIN });
        sh.paint(ui.painter());
        let inner = Rect::from_min_max(Pos2::new(body.left() + 16.0, body.top() + 8.0), Pos2::new(body.right() - 10.0, body.bottom() - 6.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
        c.set_clip_rect(body.shrink(2.0));
        let fixable = self.smart_alerts.iter().filter(|a| !a.resolved && a.fix != AutoFix::None).count();
        c.horizontal(|ui| {
            draw_pixel_icon(ui, PixelIcon::Alert, 1.8);
            pixel_bold_label(ui, &format!("诊断提醒 ({})", self.smart_alerts.len()), 14.5, INK_PRIMARY);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if fixable > 0 && pixel_chip_button(ui, &format!("一键修复 ({fixable})"), PixelBtnStyle::Green).clicked() {
                    act.fix_all = true;
                }
            });
        });
        c.add_space(4.0);
        let max_rows = (((inner.height() - 28.0) / 24.0).floor() as usize).max(1);
        egui::ScrollArea::vertical()
            .id_salt("home_alerts_sc")
            .max_height(inner.height() - 28.0)
            .show(&mut c, |ui| {
                for (idx, a) in self.smart_alerts.iter().enumerate().rev().take(max_rows.max(5)) {
                    ui.horizontal(|ui| {
                        pixel_badge(
                            ui,
                            if a.resolved { "已修" } else if a.severity == AlertSeverity::Error { "报错" } else { "提示" },
                            if a.resolved { JUNIMO_SOFT } else if a.severity == AlertSeverity::Error { BERRY_SOFT } else { HONEY_SOFT },
                            INK_PRIMARY,
                        );
                        ui.add(egui::Label::new(RichText::new(&a.title).size(12.5).color(INK_PRIMARY)).truncate());
                        if !a.resolved && a.fix != AutoFix::None {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, "修复", PixelBtnStyle::Green).clicked() {
                                    act.fix_idx = Some(idx);
                                }
                            });
                        }
                    });
                }
            });
    }

    // ------------------------------------------------------------------------
    // Terminal drawer (full width under the board)
    // ------------------------------------------------------------------------
    fn home_terminal_drawer(&mut self, ui: &mut egui::Ui, w: f32) {
        let term_h = ui.ctx().animate_value_with_time(
            Id::new("home_term_drawer_h"),
            if self.show_terminal_drawer { 215.0 } else { 0.0 },
            0.24,
        );
        if term_h <= 6.0 {
            return;
        }
        ui.add_space(GAP);
        Frame::new()
            .fill(TERM_BG)
            .stroke(Stroke::new(2.0_f32, WOOD_BORDER))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(w - 24.0);
                egui::ScrollArea::vertical()
                    .id_salt("home_term_sc")
                    .max_height(term_h)
                    .stick_to_bottom(self.auto_scroll)
                    .show(ui, |ui| {
                        if self.console_logs.is_empty() {
                            ui.label(RichText::new("尚未启动游戏").monospace().color(TERM_DIM));
                        } else {
                            for line in &self.console_logs {
                                let c = match line.level {
                                    LogLevel::Error => TERM_RED,
                                    LogLevel::Warn => TERM_GOLD,
                                    LogLevel::Alert => TERM_GREEN,
                                    LogLevel::Trace | LogLevel::Debug => TERM_DIM,
                                    LogLevel::Info => TERM_TEXT,
                                };
                                ui.label(RichText::new(&line.raw).monospace().size(12.0).color(c));
                            }
                        }
                    });
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    pixel_badge(
                        ui,
                        if self.config.enable_debug_mode { "Debug Mode 已开启" } else { "Debug Mode 未开启" },
                        if self.config.enable_debug_mode { JUNIMO_SOFT } else { WARM_SURFACE },
                        if self.config.enable_debug_mode { JUNIMO_GREEN } else { INK_MUTED },
                    );
                    for (lbl, cmd) in [("补丁诊断", "patch summary"), ("事件列表", "list_items"), ("帮助指令", "help")] {
                        if pixel_chip_button(ui, lbl, PixelBtnStyle::Parchment).clicked() {
                            if let Some(p) = self.smapi_proc.as_mut() {
                                if p.send_command(cmd).is_ok() {
                                    self.push_console_line(&format!("> {cmd}"));
                                }
                            }
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let resp = ui.add_sized(
                        Vec2::new((ui.available_width() - 80.0).max(140.0), 26.0),
                        egui::TextEdit::singleline(&mut self.cmd_input).hint_text("SMAPI / Debug 指令…"),
                    );
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if (pixel_chip_button(ui, "发送", PixelBtnStyle::Green).clicked() || enter) && !self.cmd_input.trim().is_empty() {
                        let cmd = self.cmd_input.trim().to_string();
                        self.cmd_input.clear();
                        if let Some(p) = self.smapi_proc.as_mut() {
                            if p.send_command(&cmd).is_ok() {
                                self.push_console_line(&format!("> {cmd}"));
                            }
                        }
                    }
                });
            });
    }
}

/// Deferred actions collected while painting tiles (applied after the board is drawn).
#[derive(Default)]
struct HomeActions {
    go: Option<ActiveView>,
    gmcm: Option<(String, String)>,
    cfg_dir: Option<String>,
    fix_all: bool,
    fix_idx: Option<usize>,
}

#[cfg(test)]
mod tests {
    use super::pack;

    #[test]
    fn packs_tiles_densely_without_overlap() {
        let spans = [(2, 2), (2, 1), (1, 1), (1, 1), (2, 1), (1, 1), (1, 1), (4, 1)];
        let (pos, rows) = pack(4, &spans);
        assert_eq!(pos[0], (0, 0));
        assert_eq!(pos[1], (2, 0));
        assert_eq!(pos[2], (2, 1));
        assert_eq!(pos[3], (3, 1));
        assert_eq!(pos[4], (0, 2));
        assert_eq!(pos[7], (0, 3));
        assert_eq!(rows, 4);
        // No two tiles share a cell
        let mut cells = std::collections::HashSet::new();
        for (k, &(w, h)) in spans.iter().enumerate() {
            let (c, r) = pos[k];
            for y in r..r + h {
                for x in c..c + w {
                    assert!(cells.insert((x, y)));
                }
            }
        }
    }
}
