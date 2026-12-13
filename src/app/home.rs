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
pub(super) const GAP: f32 = 8.0;
const FLOW_H: f32 = 108.0;
const COOP_BLUE: Color32 = Color32::from_rgb(64, 142, 204);
const STARDROP_PURPLE: Color32 = Color32::from_rgb(128, 84, 176);
const TILE_SHADOW: Color32 = Color32::from_rgba_premultiplied(40, 18, 6, 70);

impl Tile {
    fn id(self) -> &'static str {
        match self {
            Tile::Hero => "hero",
            Tile::Digest => "digest",
            Tile::Wiki => "wiki",
            Tile::Features => "features",
            Tile::Smapi => "smapi",
            Tile::Terminal => "terminal",
            Tile::Monitor => "monitor",
            Tile::Rest => "rest",
            Tile::Loaded => "loaded",
            Tile::Profiler => "profiler",
            Tile::Gmcm => "gmcm",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tile {
    Hero,
    Digest,
    Wiki,
    Features,
    Smapi,
    Terminal,
    Monitor,
    Rest,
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

// Edit mode derives each preview from the persisted order, never from the
// previous preview. Hit targets don't move out from under the pointer when
// different-sized neighbors are re-packed.
type HomeTileSpec = (Tile, usize, usize, bool);

#[derive(Clone, Copy)]
struct HomeGrid {
    area: Rect,
    col_w: f32,
    row_h: f32,
}

impl HomeGrid {
    fn apply_draft(
        self,
        tiles: &mut [HomeTileSpec],
        frame: HomeDragFrame,
    ) -> Option<(Vec<(Tile, Rect)>, f32)> {
        let (source, target) = frame.draft_swap()?;
        let from = tiles.iter().position(|tile| tile.0 == source)?;
        let to = tiles.iter().position(|tile| tile.0 == target)?;
        tiles.swap(from, to);
        let spans: Vec<_> = tiles.iter().map(|tile| (tile.1, tile.2)).collect();
        let (positions, rows) = pack(COLS, &spans);
        Some((self.slots(tiles, &positions), (grid_height(rows, self.row_h) - self.area.height()).max(0.0)))
    }

    fn slots(self, tiles: &[HomeTileSpec], positions: &[(usize, usize)]) -> Vec<(Tile, Rect)> {
        tiles.iter().zip(positions).map(|(&(tile, cols, rows, _), &(col, row))| {
            let min = Pos2::new(
                self.area.left() + col as f32 * (self.col_w + GAP),
                self.area.top() + row as f32 * (self.row_h + GAP),
            );
            let width = if col + cols == COLS {
                self.area.right() - min.x
            } else {
                cols as f32 * self.col_w + (cols as f32 - 1.0) * GAP
            };
            (tile, Rect::from_min_size(min, Vec2::new(width, grid_height(rows, self.row_h))))
        }).collect()
    }
}

fn grid_height(rows: usize, row_height: f32) -> f32 {
    rows as f32 * row_height + GAP * rows.saturating_sub(1) as f32
}

pub(super) struct HomeDrag {
    tile: Tile,
    // Fractional grab offset keeps the same point under the pointer even if
    // an edit spans a monitor/viewport resize.
    grab: Vec2,
}

impl HomeDrag {
    fn new(tile: Tile, rect: Rect, pos: Pos2) -> Self {
        let off = pos - rect.min;
        Self {
            tile,
            grab: Vec2::new(
                (off.x / rect.width().max(1.0)).clamp(0.0, 1.0),
                (off.y / rect.height().max(1.0)).clamp(0.0, 1.0),
            ),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum HomeDragFrame {
    #[default]
    Idle,
    Preview { tile: Tile, target: Option<Tile>, floating: Rect },
    Drop { tile: Tile, target: Tile },
}

impl HomeDragFrame {
    fn draft_swap(self) -> Option<(Tile, Tile)> {
        match self {
            Self::Preview { tile, target: Some(target), .. } | Self::Drop { tile, target } => Some((tile, target)),
            _ => None,
        }
    }

    fn commit(self) -> Option<(Tile, Tile)> {
        match self {
            Self::Drop { tile, target } => Some((tile, target)),
            _ => None,
        }
    }

    fn floating(self) -> Option<(Tile, Rect)> {
        match self {
            Self::Preview { tile, floating, .. } => Some((tile, floating)),
            _ => None,
        }
    }
}

/// Resolve a real egui input frame against the original board, independently
/// of rendering. Only the release frame can produce a persistent swap.
fn update_home_drag(
    drag: &mut Option<HomeDrag>,
    ui: &egui::Ui,
    board: Rect,
    slots: &[(Tile, Rect)],
    editing: bool,
) -> HomeDragFrame {
    let Some(active) = drag.as_ref() else { return HomeDragFrame::Idle };
    let escape = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape));
    let (focused, down, released, pos) = ui.input(|i| (
        i.focused, i.pointer.primary_down(),
        i.pointer.button_released(egui::PointerButton::Primary), i.pointer.interact_pos(),
    ));
    if escape || !focused || !ui.is_enabled() || !editing || (!down && !released) {
        *drag = None;
        ui.ctx().stop_dragging();
        return HomeDragFrame::Idle;
    }

    let tile = active.tile;
    let origin = slots.iter().find(|slot| slot.0 == tile).map(|slot| slot.1);
    let target = pos.filter(|p| board.intersect(ui.clip_rect()).contains(*p))
        .and_then(|p| slots.iter().find(|(_, slot)| slot.expand(GAP * 0.49).contains(p)))
        .map(|slot| slot.0)
        .filter(|&slot| slot != tile);

    if released {
        *drag = None;
        return match (origin, target) {
            (Some(_), Some(target)) => HomeDragFrame::Drop { tile, target },
            _ => HomeDragFrame::Idle,
        };
    }
    if let (Some(pos), Some(origin)) = (pos, origin) {
        let size = origin.size();
        let offset = Vec2::new(active.grab.x * size.x, active.grab.y * size.y);
        HomeDragFrame::Preview { tile, target, floating: Rect::from_min_size(pos - offset, size) }
    } else {
        *drag = None;
        ui.ctx().stop_dragging();
        HomeDragFrame::Idle
    }
}

fn commit_home_swap(layout: &mut [crate::config::HomeTileConfig], source: Tile, target: Tile) -> bool {
    let a = layout.iter().position(|item| item.enabled && item.id == source.id());
    let b = layout.iter().position(|item| item.enabled && item.id == target.id());
    if let (Some(a), Some(b)) = (a, b) {
        if a != b {
            layout.swap(a, b);
            return true;
        }
    }
    false
}

fn home_tile_label(id: &str) -> String {
    let (zh, en) = match id {
        "hero" => ("启动控制", "Launch"),
        "rest" => ("挂机与速眠", "AFK & Rest"),
        "features" => ("功能快捷入口", "Quick Features"),
        "digest" => ("今日星露谷", "Today in Valley"),
        "wiki" => ("星露谷百科", "Stardew Wiki"),
        "monitor" => ("运行监控", "Live Monitor"),
        "smapi" => ("SMAPI 状态", "SMAPI Status"),
        "terminal" => ("SMAPI 终端", "SMAPI Console"),
        "loaded" => ("已加载模组", "Loaded Mods"),
        "profiler" => ("性能分析", "Mod Profiler"),
        "gmcm" => ("模组配置", "Mod Configs"),
        _ => return id.to_string(),
    };
    super::onboarding::t(zh, en).into_owned()
}

fn ink_on(fill: Color32) -> (Color32, Color32, Option<Color32>) {
    let l = 0.299 * fill.r() as f32 + 0.587 * fill.g() as f32 + 0.114 * fill.b() as f32;
    if l < 150.0 {
        (PARCHMENT_HI, mix(fill, Color32::WHITE, 0.72), Some(mix(fill, WOOD_OUTLINE, 0.6)))
    } else {
        (INK_PRIMARY, INK_MUTED, None)
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn text(p: &egui::Painter, pos: Pos2, align: Align2, s: &str, size: f32, color: Color32, bold: bool, shadow: Option<Color32>) {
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
pub(super) fn tile_bg(p: &egui::Painter, rect: Rect, fill: Color32, hovered: bool, pressed: bool) -> Rect {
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

/// The board can scroll behind the page header. Restrict both painting and hit
/// testing to the visible part of the tile, including its nested scroll areas.
fn running_tile_ui(ui: &mut egui::Ui, body: Rect) -> egui::Ui {
    let inner = Rect::from_min_max(
        Pos2::new(body.left() + 10.0, body.top() + 8.0),
        Pos2::new(body.right() - 10.0, body.bottom() - 6.0),
    );
    let mut child = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
    child.shrink_clip_rect(body.shrink(2.0));
    child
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

#[allow(clippy::too_many_arguments)]
fn big_value(p: &egui::Painter, pos: Pos2, main: &str, unit: &str, size: f32, fg: Color32, sub: Color32, shadow: Option<Color32>) {
    let f = FontId::new(size, FontFamily::Proportional);
    let w = p.layout_no_wrap(main.to_string(), f, fg).size().x;
    text(p, pos, Align2::LEFT_BOTTOM, main, size, fg, true, shadow);
    if !unit.is_empty() {
        text(p, pos + Vec2::new(w + 5.0, -3.0), Align2::LEFT_BOTTOM, &i18n::localize_str(unit), 13.0, sub, false, None);
    }
}

pub(super) fn mini_bar(p: &egui::Painter, r: Rect, ratio: f32, fill: Color32, track: Color32) {
    let mut sh = PixelShapes::new();
    pixel_box(&mut sh, r, track, mix(track, WOOD_OUTLINE, 0.5), 1.0, 1.0);
    let w = ((r.width() - 2.0) * ratio.clamp(0.0, 1.0)).floor();
    if w > 0.0 {
        sh.xywh(r.left() + 1.0, r.top() + 1.0, w, r.height() - 2.0, fill);
        sh.xywh(r.left() + 1.0, r.top() + 1.0, w, 1.0, mix(fill, Color32::WHITE, 0.4));
    }
    sh.paint(p);
}

pub(super) fn weather_icon(p: &egui::Painter, c: Pos2, label: &str, time: f32) {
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
        {
            let (k, len) = (0.0, r + 5.0);
            let _ = k;
            sh.xywh(x - 1.0, y - len, 2.0, len * 2.0, GOLD_COIN);
            sh.xywh(x - len, y - 1.0, len * 2.0, 2.0, GOLD_COIN);
        }
        notched_fill(&mut sh, Rect::from_center_size(Pos2::new(x, y), Vec2::splat(r * 2.0 - 4.0)), GOLD_HI, 4.0);
    }
    sh.paint(p);
}

/// A single wheel notch or trackpad gesture advances one digest page. The
/// enclosing vertical ScrollArea reads the *smoothed* delta after its widgets.
#[derive(Clone, Copy, Default)]
struct DigestPager {
    page: usize,
    since: f32,
    slide: f32,
    last_wheel: Option<f32>,
    travel: f32,
    latched: bool,
}

impl DigestPager {
    const PAGES: usize = 3;

    fn update(&mut self, ui: &mut egui::Ui, hovered: bool, time: f32) {
        if !hovered {
            self.last_wheel = None;
            if time - self.since > 4.5 {
                self.step(1, time);
            }
            return;
        }
        // Pause auto-rotation while reading, without resetting the slide animation.
        self.since = self.since.max(time - 0.4);
        if !ui.is_enabled() {
            return;
        }
        let delta = ui.input_mut(|input| {
            let m = input.modifiers;
            if !input.focused || m.ctrl || m.command || m.mac_cmd || m.alt || input.pointer.any_down() {
                return Vec2::ZERO;
            }
            let raw = input.raw_scroll_delta;
            if input.smooth_scroll_delta == Vec2::ZERO {
                return Vec2::ZERO; // Zoom or already handled by another widget.
            }
            // Count only raw movement. Consume its smoothed tail too, otherwise
            // the outer home page drifts after the digest has already switched.
            if raw != Vec2::ZERO || self.last_wheel.is_some_and(|last| time - last < 0.35) {
                input.smooth_scroll_delta = Vec2::ZERO;
            }
            raw
        });
        let movement = if delta.x.abs() > delta.y.abs() { delta.x } else { delta.y };
        if movement == 0.0 {
            return;
        }
        // Trackpads send many small deltas (including inertia); a deliberate
        // reversal or a pause begins a new gesture, not every rendered frame.
        if self.last_wheel.is_none_or(|last| time - last > 0.16)
            || self.travel.signum() != movement.signum()
        {
            self.travel = 0.0;
            self.latched = false;
        }
        self.last_wheel = Some(time);
        self.travel += movement;
        if !self.latched && self.travel.abs() >= 12.0 {
            self.step(if self.travel < 0.0 { 1 } else { -1 }, time);
            self.latched = true;
        }
    }

    fn step(&mut self, step: isize, time: f32) {
        self.page = (self.page as isize + step).rem_euclid(Self::PAGES as isize) as usize;
        self.slide = step.signum() as f32;
        self.since = time;
    }
}

impl JunimoApp {
    /// Unified Home: Metro live tiles packed edge-to-edge, filling the window.
    pub(super) fn render_home_bento_view(&mut self, ui: &mut egui::Ui) {
        let time = ui.input(|i| i.time) as f32;
        let focused = ui.input(|i| i.focused);
        let needs_fast_repaint = focused
            && (self.smapi_proc.is_some()
                || self.home_edit_mode
                || self.live_photo_status.is_busy()
                || !self.nexus_stage.is_empty()
                || self.view_switched_at.elapsed().as_secs_f32() < 0.35);
        ui.ctx()
            .request_repaint_after(Duration::from_millis(if needs_fast_repaint { 60 } else { 1000 }));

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

        if self.config.home_layout.is_empty() {
            self.config.home_layout = crate::config::default_home_layout();
        }
        let editing = self.home_edit_mode;
        // Configurable home layout (persisted in AppConfig.home_layout):
        // In edit mode, show all enabled tiles (including in-game-only tiles) so users can arrange and resize with live preview.
        let mut tiles: Vec<HomeTileSpec> = Vec::new();
        for item in &self.config.home_layout {
            if !item.enabled {
                continue;
            }
            let (tile, runtime_only) = match item.id.as_str() {
                "hero" => (Tile::Hero, false),
                "rest" => {
                    if !is_running && !editing { continue; }
                    (Tile::Rest, !is_running)
                }
                "features" => (Tile::Features, false),
                "digest" => (Tile::Digest, false),
                "wiki" => (Tile::Wiki, false),
                "monitor" => {
                    if !is_running && !editing { continue; }
                    (Tile::Monitor, !is_running)
                }
                "smapi" => {
                    if is_running && !editing { continue; }
                    (Tile::Smapi, is_running)
                }
                "terminal" => (Tile::Terminal, false),
                "loaded" => {
                    if !is_running && !editing { continue; }
                    (Tile::Loaded, !is_running)
                }
                "profiler" => {
                    if (!is_running || !self.config.show_mod_profiler) && !editing { continue; }
                    (Tile::Profiler, !is_running)
                }
                "gmcm" => {
                    if !is_running && !editing { continue; }
                    (Tile::Gmcm, !is_running)
                }
                _ => continue,
            };
            let sw = item.span_w.clamp(1, COLS);
            let min_h = match tile {
                Tile::Features | Tile::Monitor | Tile::Profiler | Tile::Gmcm => 2,
                _ => 1,
            };
            let sh = item.span_h.max(if editing { 1 } else { min_h }).clamp(1, 2);
            tiles.push((tile, sw, sh, runtime_only));
        }
        if tiles.is_empty() {
            tiles.push((Tile::Hero, 2, 2, false));
        }
        let spans: Vec<_> = tiles.iter().map(|t| (t.1, t.2)).collect();
        let (pos, rows) = pack(COLS, &spans);

        let view_h = ui.available_height();
        let mut actions = HomeActions::default();
        let mut committed_swap: Option<(Tile, Tile)> = None;
        let mut resize_change: Option<(String, usize, usize)> = None;
        let mut hide_id: Option<String> = None;
        let mut restore_id: Option<String> = None;
        let mut reset_layout = false;

        egui::ScrollArea::vertical()
            .id_salt("home_tiles_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let w = ui.available_width().max(480.0);
                let top_y = ui.cursor().top();
                self.home_header(ui, w, time);
                if editing {
                    stardew_card(ui, HONEY_SOFT, GOLD_COIN, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            pixel_badge(ui, &super::onboarding::t("布局编辑模式", "Layout Edit Mode"), JUNIMO_SOFT, JUNIMO_GREEN);
                            ui.label(
                                RichText::new(super::onboarding::t(
                                    "直接拖动任意板块排序 · 拖动右下角手柄实时调整大小 · 点击 × 隐藏板块",
                                    "Drag any tile to reorder · Drag bottom-right corner to resize live · Click × to hide",
                                ))
                                .size(12.0)
                                .color(INK_PRIMARY),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if pixel_chip_button(ui, &super::onboarding::t("完成布局", "Done"), PixelBtnStyle::Green).clicked() {
                                    self.home_edit_mode = false;
                                    self.home_drag = None;
                                    self.home_resize_tile = None;
                                }
                                if pixel_chip_button(ui, &super::onboarding::t("重置默认布局", "Reset Default"), PixelBtnStyle::Parchment).clicked() {
                                    reset_layout = true;
                                }
                            });
                        });
                        let hidden: Vec<String> = self.config.home_layout.iter().filter(|t| !t.enabled).map(|t| t.id.clone()).collect();
                        if !hidden.is_empty() {
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new(super::onboarding::t("已隐藏板块（点击恢复）：", "Hidden tiles (click to restore):")).size(11.5).color(INK_MUTED));
                                for hid in hidden {
                                    let lbl = format!("+ {}", home_tile_label(&hid));
                                    if pixel_chip_button(ui, &lbl, PixelBtnStyle::Parchment).clicked() {
                                        restore_id = Some(hid);
                                    }
                                }
                            });
                        }
                    });
                    ui.add_space(6.0);
                }
                self.home_alert_bar(ui, w, &mut actions);
                let used = ui.cursor().top() - top_y;
                let u = ((w - GAP * (COLS as f32 - 1.0)) / COLS as f32).floor();
                // Stretch rows so the board fills one screen when it can.
                let rh = ((view_h - used - FLOW_H - GAP - GAP * (rows as f32 - 1.0) - 4.0) / rows as f32)
                    .clamp(112.0, 148.0)
                    .floor();
                let (area, _) = ui.allocate_exact_size(Vec2::new(w, grid_height(rows, rh)), Sense::hover());
                let grid = HomeGrid { area, col_w: u, row_h: rh };
                let baseline = grid.slots(&tiles, &pos);
                let drag_frame = update_home_drag(&mut self.home_drag, ui, area, &baseline, editing && self.home_edit_mode);
                committed_swap = drag_frame.commit();
                let floating = drag_frame.floating();
                if floating.is_some() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    ui.ctx().request_repaint();
                }
                let (placed, layout_extra) = grid.apply_draft(&mut tiles, drag_frame).unwrap_or((baseline, 0.0));

                let (pointer_pos, pointer_origin, pointer_released) = ui.input(|i| (
                    i.pointer.interact_pos(), i.pointer.press_origin(),
                    i.pointer.button_released(egui::PointerButton::Primary),
                ));

                for (&(tile, cw, chh, runtime_only), &(_, rect)) in tiles.iter().zip(&placed) {
                    let tile_id_str = tile.id();
                    let is_dragging_this = floating.is_some_and(|(dragged, _)| dragged == tile);
                    let r = if editing && !is_dragging_this && self.home_resize_tile.is_none() {
                        // Animate only the displacement relative to the board;
                        // scrolling moves the board immediately.
                        let offset = rect.min - area.min;
                        let id = ui.make_persistent_id(("home_tile_displacement", tile_id_str));
                        let x = ui.ctx().animate_value_with_time(id.with("x"), offset.x, 0.11);
                        let y = ui.ctx().animate_value_with_time(id.with("y"), offset.y, 0.11);
                        Rect::from_min_size(area.min + Vec2::new(x, y), rect.size())
                    } else {
                        rect
                    };
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    if editing && is_dragging_this {
                        let painter = ui.painter();
                        painter.rect_filled(r.shrink(1.0), 4.0, Color32::from_rgba_unmultiplied(93, 175, 79, 44));
                        painter.rect_stroke(r.shrink(1.0), 4.0, Stroke::new(2.5_f32, JUNIMO_GREEN), egui::StrokeKind::Inside);
                        continue;
                    }
                    if editing {
                        // Render the live card without activating its normal controls.
                        ui.scope_builder(UiBuilder::new().max_rect(r), |ui| {
                            ui.add_enabled_ui(false, |ui| {
                                self.home_tile(ui, tile, r, time, &mut actions);
                            });
                        });

                        let is_resizing_this = self.home_resize_tile.as_deref() == Some(tile_id_str);

                        // Interactive controls in top-right (size badge + hide button) and bottom-right resize handle.
                        let resize_rect = Rect::from_min_max(Pos2::new(r.right() - 26.0, r.bottom() - 26.0), r.max);
                        let hide_rect = Rect::from_min_size(Pos2::new(r.right() - 26.0, r.top() + 6.0), Vec2::new(20.0, 20.0));
                        let size_rect = Rect::from_min_size(Pos2::new(r.right() - 78.0, r.top() + 6.0), Vec2::new(48.0, 20.0));

                        let drag_resp = ui.interact(r, Id::new(("home_tile_drag", tile_id_str)), Sense::drag());
                        if self.home_edit_mode && floating.is_none()
                            && self.home_drag.is_none() && self.home_resize_tile.is_none()
                            && drag_resp.drag_started_by(egui::PointerButton::Primary)
                        {
                            if let Some(origin) = pointer_origin.or(pointer_pos) {
                                if resize_rect.expand(4.0).contains(origin) {
                                    self.home_resize_tile = Some(tile_id_str.to_string());
                                } else if !hide_rect.contains(origin) && !size_rect.contains(origin) {
                                    self.home_drag = Some(HomeDrag::new(tile, r, origin));
                                    ui.ctx().request_repaint();
                                }
                            }
                        }
                        if is_resizing_this {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                            if let Some(p) = pointer_pos {
                                let dx = (p.x - r.left()).max(40.0);
                                let dy = (p.y - r.top()).max(40.0);
                                let col_step = u + GAP;
                                let new_w = ((dx + col_step * 0.45) / col_step)
                                    .floor()
                                    .clamp(1.0, COLS as f32) as usize;
                                let new_h = if dy > rh * 1.45 + GAP { 2 } else { 1 };
                                if new_w != cw || new_h != chh {
                                    resize_change = Some((tile_id_str.to_string(), new_w, new_h));
                                }
                            }
                        } else if floating.is_none() && drag_resp.hovered() {
                            if pointer_pos.is_some_and(|p| resize_rect.expand(4.0).contains(p)) {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeNwSe);
                            } else {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                            }
                        }

                        // Paint edit overlay frame, label badge, resize grip, and hide button.
                        let p = ui.painter();
                        let border_col = if is_resizing_this {
                            GOLD_COIN
                        } else {
                            Color32::from_rgba_unmultiplied(212, 160, 44, 210)
                        };
                        let tint = Color32::from_rgba_unmultiplied(40, 24, 12, 22);
                        p.rect_filled(r, 3.0, tint);
                        p.rect_stroke(r.shrink(1.0), 3.0, egui::Stroke::new(2.5_f32, border_col), egui::StrokeKind::Inside);

                        // Top-left drag handle pill + runtime-only indicator
                        let title_pill = Rect::from_min_size(Pos2::new(r.left() + 6.0, r.top() + 6.0), Vec2::new((r.width() - 94.0).clamp(72.0, 175.0), 20.0));
                        p.rect_filled(title_pill, 3.0, Color32::from_rgba_unmultiplied(54, 30, 14, 215));
                        let tag = if runtime_only {
                            format!("⠿ {} ({})", home_tile_label(tile_id_str), super::onboarding::t("运行中", "Live"))
                        } else {
                            format!("⠿ {}", home_tile_label(tile_id_str))
                        };
                        text(p, Pos2::new(title_pill.left() + 6.0, title_pill.center().y), Align2::LEFT_CENTER, &tag, 11.0, PARCHMENT_HI, true, None);

                        // Size cycle button (2x1 -> 4x1 -> 2x2 -> 4x2)
                        let size_resp = ui.interact(size_rect, Id::new(("home_tile_sz", tile_id_str)), Sense::click());
                        p.rect_filled(size_rect, 3.0, if size_resp.hovered() { GOLD_COIN } else { Color32::from_rgba_unmultiplied(54, 30, 14, 215) });
                        text(
                            p,
                            size_rect.center(),
                            Align2::CENTER_CENTER,
                            &format!("{}×{}", cw, chh),
                            11.0,
                            if size_resp.hovered() { WOOD_DARK } else { PARCHMENT_HI },
                            true,
                            None,
                        );
                        if floating.is_none() && size_resp.clicked() {
                            let (nw, nh) = match (cw, chh) {
                                (1, 1) => (2, 1),
                                (2, 1) => (3, 1),
                                (3, 1) => (4, 1),
                                (4, 1) => (2, 2),
                                (2, 2) => (4, 2),
                                _ => (1, 1),
                            };
                            resize_change = Some((tile_id_str.to_string(), nw, nh));
                        }

                        // Hide (×) button (keep Hero always enabled)
                        if tile_id_str != "hero" {
                            let hide_resp = ui.interact(hide_rect, Id::new(("home_tile_hide", tile_id_str)), Sense::click());
                            p.rect_filled(hide_rect, 3.0, if hide_resp.hovered() { BERRY_WARN } else { Color32::from_rgba_unmultiplied(120, 42, 34, 220) });
                            text(p, hide_rect.center(), Align2::CENTER_CENTER, "×", 13.0, Color32::WHITE, true, None);
                            if floating.is_none() && hide_resp.clicked() {
                                hide_id = Some(tile_id_str.to_string());
                            }
                        }

                        // Bottom-right diagonal pixel resize grip
                        let gcol = if is_resizing_this { GOLD_HI } else { PARCHMENT_HI };
                        p.rect_filled(resize_rect, 2.0, Color32::from_rgba_unmultiplied(54, 30, 14, 200));
                        for step in 0..3 {
                            let off = step as f32 * 5.0;
                            p.line_segment(
                                [Pos2::new(resize_rect.left() + 5.0 + off, resize_rect.bottom() - 4.0), Pos2::new(resize_rect.right() - 4.0, resize_rect.top() + 5.0 + off)],
                                egui::Stroke::new(2.0_f32, gcol),
                            );
                        }
                    } else {
                        self.home_tile(ui, tile, r, time, &mut actions);
                    }
                }

                if editing && pointer_released {
                    self.home_resize_tile = None;
                }
                if let Some((tile, rect)) = floating {
                    self.paint_floating_home_tile(ui, tile, rect, time);
                }

                ui.add_space(layout_extra + GAP);
                self.home_scenario_shortcuts_bar(ui, &mut actions, editing);
                ui.add_space(GAP);
                stardew_stage_flowchart(ui, w, stage, is_running, active_cnt, skipped_cnt, err_cnt);
            });

        if reset_layout {
            self.config.home_layout = crate::config::default_home_layout();
            self.config.save();
        } else {
            let mut dirty = false;
            if let Some((source, target)) = committed_swap {
                dirty |= commit_home_swap(&mut self.config.home_layout, source, target);
            }
            if let Some((rid, nw, nh)) = resize_change {
                if let Some(item) = self.config.home_layout.iter_mut().find(|x| x.id == rid) {
                    item.span_w = nw;
                    item.span_h = nh;
                    dirty = true;
                }
            }
            if let Some(hid) = hide_id {
                if let Some(item) = self.config.home_layout.iter_mut().find(|x| x.id == hid) {
                    item.enabled = false;
                    dirty = true;
                }
            }
            if let Some(rid) = restore_id {
                if let Some(item) = self.config.home_layout.iter_mut().find(|x| x.id == rid) {
                    item.enabled = true;
                    dirty = true;
                }
            }
            if dirty {
                self.config.save();
            }
        }

        self.apply_home_actions(actions);
    }

    fn paint_floating_home_tile(&mut self, ui: &mut egui::Ui, tile: Tile, rect: Rect, time: f32) {
        let layer = egui::LayerId::new(egui::Order::Foreground, Id::new("home_floating_tile"));
        let ctx = ui.ctx();
        let clip = ctx.screen_rect();
        let p = ctx.layer_painter(layer).with_clip_rect(clip);
        p.rect_filled(rect.translate(Vec2::new(2.0, 6.0)).expand(1.0), 5.0, TILE_SHADOW);
        let mut floating = ui.new_child(UiBuilder::new().layer_id(layer).max_rect(rect).disabled());
        floating.set_clip_rect(clip.intersect(rect));
        self.home_tile(&mut floating, tile, rect, time, &mut HomeActions::default());
        p.rect_stroke(rect.shrink(0.5), 3.0, Stroke::new(2.5_f32, GOLD_COIN), egui::StrokeKind::Inside);
    }

    fn apply_home_actions(&mut self, a: HomeActions) {
        if a.open_bisect {
            self.view = ActiveView::Mods;
            self.mods_sub_tab = 3;
            self.view_switched_at = Instant::now();
        } else if let Some(sub_tab) = a.open_right_now_tab {
            self.advisor.right_now_sub_tab = sub_tab;
            self.view = ActiveView::RightNow;
            self.view_switched_at = Instant::now();
        } else if let Some(target) = a.go {
            if target == ActiveView::Backup || target == ActiveView::Editor {
                self.refresh_backups();
            }
            if self.view != target {
                self.view = target;
                self.view_switched_at = Instant::now();
            }
        }
        if a.open_palette {
            self.command_palette.open_now();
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
        for i in a.dismiss {
            if let Some(alert) = self.smart_alerts.get_mut(i) {
                alert.resolved = true;
            }
        }
        if a.dismiss_all {
            for alert in &mut self.smart_alerts {
                alert.resolved = true;
            }
        }
    }

    fn home_tile(&mut self, ui: &mut egui::Ui, tile: Tile, r: Rect, time: f32, act: &mut HomeActions) {
        match tile {
            Tile::Hero => self.tile_hero(ui, r, time),
            Tile::Digest => self.tile_digest(ui, r, time, act),
            Tile::Wiki => self.tile_wiki(ui, r, time, act),
            Tile::Features => self.tile_features(ui, r, time, act),
            Tile::Smapi => self.tile_smapi(ui, r, time),
            Tile::Terminal => self.tile_terminal(ui, r, time),
            Tile::Monitor => self.tile_monitor(ui, r),
            Tile::Rest => self.tile_rest(ui, r, time),
            Tile::Loaded => self.tile_loaded(ui, r),
            Tile::Profiler => self.tile_profiler(ui, r),
            Tile::Gmcm => self.tile_gmcm(ui, r, act),
        }
    }

    // ------------------------------------------------------------------------
    // Page header (plain text, outside any card) and the slim alert bar
    // ------------------------------------------------------------------------
    fn home_header(&mut self, ui: &mut egui::Ui, w: f32, time: f32) {
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, 54.0), Sense::hover());
        let p = ui.painter();
        let now = crate::seasons::local_now();
        let greeting = match now.hour {
            5..=10 => "早上好",
            11..=12 => "中午好",
            13..=17 => "下午好",
            _ => "晚上好",
        };
        let running = self.smapi_proc.is_some();
        let err_cnt = self.smart_alerts.iter().filter(|a| !a.resolved && a.severity == AlertSeverity::Error).count();
        let status = if err_cnt > 0 || !self.runtime_status.skipped_mods.is_empty() {
            "运行中发现了问题"
        } else if running && self.game_frozen {
            "星露谷已冻结省电"
        } else if running && self.runtime_status.game_ready {
            "星露谷正在运行"
        } else if running {
            "星露谷正在启动…"
        } else {
            "鹈鹕镇已就绪"
        };
        let hop = ((time * 2.4).sin().max(0.0) * 2.0).floor();
        let mut js = PixelShapes::new();
        junimo(&mut js, r.left() + 2.0, r.top() + 8.0 - hop, 3.0, JUNIMO_GREEN, (time * 10.0) as i32 % 47 == 0);
        js.paint(p);
        let tx = r.left() + 46.0;
        let sep = if i18n::active_lang().is_chinese() { "，" } else { ", " };
        let title = format!("{}{sep}{}", i18n::localize_str(greeting), i18n::localize_str(status));
        text(p, Pos2::new(tx, r.top() + 17.0), Align2::LEFT_CENTER, &title, 22.0, INK_PRIMARY, true, None);
        let enabled_cnt = self
            .mods
            .iter()
            .filter(|m| m.enabled && !is_smapi_builtin_mod(m) && m.category != ModCategory::Framework)
            .count();
        let date_str = if i18n::active_lang().is_chinese() {
            format!("{}月{}日 {}", now.month, now.day, now.weekday_label())
        } else {
            const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
            let m_lbl = MONTHS.get(now.month.saturating_sub(1) as usize).copied().unwrap_or("Jan");
            format!("{m_lbl} {} ({})", now.day, now.weekday_label())
        };
        let sub = format!(
            "{date_str} · {} · {} {} · {} {}",
            now.season().label(),
            i18n::localize_str("方案"),
            self.profiles.active().name,
            enabled_cnt,
            i18n::localize_str("个 Mod 已启用")
        );
        text(p, Pos2::new(tx, r.top() + 42.0), Align2::LEFT_CENTER, &sub, 12.5, INK_MUTED, false, None);

        let slot = Rect::from_min_max(Pos2::new(r.right() - 380.0, r.top() + 6.0), Pos2::new(r.right(), r.top() + 32.0));
        let mut c = ui.new_child(UiBuilder::new().max_rect(slot).layout(Layout::right_to_left(Align::Center)));
        let layout_btn_lbl = if self.home_edit_mode {
            super::onboarding::t("完成布局", "Done Layout")
        } else {
            super::onboarding::t("自定义布局", "Edit Layout")
        };
        if pixel_chip_button(
            &mut c,
            &layout_btn_lbl,
            if self.home_edit_mode { PixelBtnStyle::Green } else { PixelBtnStyle::Parchment },
        )
        .clicked()
        {
            self.home_edit_mode = !self.home_edit_mode;
            if !self.home_edit_mode {
                self.home_drag = None;
                self.home_resize_tile = None;
            }
        }
        if pixel_chip_button(&mut c, "Nexus 主页 ↗", PixelBtnStyle::Parchment).clicked() {
            open_url_in_browser(JUNIMOBOX_NEXUS_MOD_URL);
        }
        if running && pixel_chip_button(&mut c, "检测连接", PixelBtnStyle::Parchment).clicked() {
            self.companion.test_connection();
        }
        ui.add_space(4.0);
    }

    /// One slim bar: the most important alert, collapsed by default; expand to see all,
    /// dismiss any you don't care about.
    fn home_alert_bar(&mut self, ui: &mut egui::Ui, w: f32, act: &mut HomeActions) {
        let mut idx: Vec<usize> = (0..self.smart_alerts.len()).filter(|&i| !self.smart_alerts[i].resolved && self.smart_alerts[i].severity != AlertSeverity::Info).collect();
        if idx.is_empty() {
            return;
        }
        idx.sort_by_key(|&i| (self.smart_alerts[i].severity != AlertSeverity::Error, std::cmp::Reverse(i)));
        let has_err = self.smart_alerts[idx[0]].severity == AlertSeverity::Error;
        let fixable = idx.iter().filter(|&&i| self.smart_alerts[i].fix != AutoFix::None).count();
        let open_id = Id::new("home_alerts_open");
        let mut open = ui.data(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
        let (accent, fill) = if has_err {
            (BERRY_WARN, Color32::from_rgb(252, 234, 222))
        } else {
            (GOLD_COIN, Color32::from_rgb(252, 242, 214))
        };
        let badge = |ui: &mut egui::Ui, a: &SmartAlert| {
            let (t, bg, fg) = if a.severity == AlertSeverity::Error {
                ("报错", BERRY_SOFT, BERRY_WARN)
            } else {
                ("提示", HONEY_SOFT, WOOD_DARK)
            };
            pixel_badge(ui, t, bg, fg);
        };
        let resp = Frame::new()
            .fill(fill)
            .stroke(Stroke::new(2.0_f32, WOOD_OUTLINE))
            .inner_margin(Margin { left: 16, right: 8, top: 5, bottom: 5 })
            .show(ui, |ui| {
                ui.set_width(w - 28.0);
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if pixel_chip_button(ui, "全部忽略", PixelBtnStyle::Parchment)
                            .on_hover_text(i18n::localize_str("本次不再提醒这些问题"))
                            .clicked()
                        {
                            act.dismiss_all = true;
                        }
                        if idx.len() > 1 && pixel_chip_button(ui, if open { "收起" } else { "全部 ▾" }, PixelBtnStyle::Parchment).clicked() {
                            open = !open;
                        }
                        if has_err
                            && pixel_chip_button(ui, "启动二分法定位器", PixelBtnStyle::Red)
                                .on_hover_text(i18n::localize_str("未知崩溃或频繁闪退时，通过二分法快速锁定冲突 Mod").as_ref())
                                .clicked()
                        {
                            act.open_bisect = true;
                        }
                        if fixable > 0 && pixel_chip_button(ui, &format!("一键修复 ({fixable})"), PixelBtnStyle::Green).clicked() {
                            act.fix_all = true;
                        }
                        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                            draw_pixel_icon(ui, PixelIcon::Alert, 1.6);
                            let a = &self.smart_alerts[idx[0]];
                            badge(ui, a);
                            let head = if idx.len() > 1 {
                                format!("{}  {} {} {}", a.title, i18n::localize_str("等"), idx.len(), i18n::localize_str("项"))
                            } else {
                                a.title.clone()
                            };
                            let head_resp = ui
                                .add(egui::Label::new(RichText::new(head).size(13.5).strong().color(INK_PRIMARY)).truncate().sense(Sense::click()))
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(i18n::localize_str("点击查看错误详情与一键修复方案"));
                            if head_resp.clicked() {
                                self.selected_alert_modal = Some(idx[0]);
                            }
                        });
                    });
                });
                if open {
                    ui.add_space(4.0);
                    egui::ScrollArea::vertical().id_salt("home_alert_list").max_height(6.0 * 30.0).show(ui, |ui| {
                        for &i in &idx {
                            let a = &self.smart_alerts[i];
                            ui.horizontal(|ui| {
                                ui.set_min_height(26.0);
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if pixel_chip_button(ui, "忽略", PixelBtnStyle::Parchment).clicked() {
                                        act.dismiss.push(i);
                                    }
                                    if a.fix != AutoFix::None && pixel_chip_button(ui, "修复", PixelBtnStyle::Green).clicked() {
                                        act.fix_idx = Some(i);
                                    }
                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        badge(ui, a);
                                        let r_title = ui
                                            .add(egui::Label::new(RichText::new(&a.title).size(13.0).strong().color(INK_PRIMARY)).sense(Sense::click()))
                                            .on_hover_cursor(CursorIcon::PointingHand)
                                            .on_hover_text(i18n::localize_str("点击查看白话原因与分步修复方案"));
                                        if r_title.clicked() {
                                            self.selected_alert_modal = Some(i);
                                        }
                                        if !a.suggestion.is_empty() {
                                            let r_sug = ui
                                                .add(egui::Label::new(RichText::new(&a.suggestion).size(12.0).color(INK_MUTED)).truncate().sense(Sense::click()))
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .on_hover_text(&a.suggestion);
                                            if r_sug.clicked() {
                                                self.selected_alert_modal = Some(i);
                                            }
                                        }
                                    });
                                });
                            });
                        }
                    });
                }
            });
        let r = resp.response.rect;
        ui.painter().rect_filled(Rect::from_min_size(Pos2::new(r.left() + 2.0, r.top() + 2.0), Vec2::new(5.0, r.height() - 4.0)), 0.0, accent);
        ui.data_mut(|d| d.insert_temp(open_id, open));
        ui.add_space(GAP);
    }

    fn home_scenario_shortcuts_bar(&mut self, ui: &mut egui::Ui, act: &mut HomeActions, editing: bool) {
        if !self.config.show_home_scenario_shortcuts {
            if editing {
                ui.horizontal(|ui| {
                    if pixel_chip_button(ui, "+ 显示场景快捷入口", PixelBtnStyle::Parchment).clicked() {
                        self.config.show_home_scenario_shortcuts = true;
                        self.config.save();
                    }
                });
            }
            return;
        }
        stardew_card(ui, PARCHMENT_CARD, WOOD_OUTLINE, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                draw_pixel_icon(ui, PixelIcon::Sparkle, 1.5);
                pixel_bold_label(ui, "场景快捷入口", 13.5, INK_PRIMARY);
                if pixel_chip_button(ui, "闪退二分排查", PixelBtnStyle::Red)
                    .on_hover_text(i18n::localize_str("通过二分法快速定位导致崩溃或冲突的 Mod").as_ref())
                    .clicked()
                {
                    act.open_bisect = true;
                }
                if pixel_chip_button(ui, "此刻可钓与作物", PixelBtnStyle::Green)
                    .on_hover_text(i18n::localize_str("按当前季节、天气与时间查看可钓鱼类与最晚播种日").as_ref())
                    .clicked()
                {
                    act.open_right_now_tab = Some(0);
                }
                if pixel_chip_button(ui, "献祭与购物清单", PixelBtnStyle::Gold)
                    .on_hover_text(i18n::localize_str("汇总本季必买种子、献祭材料与错过等一年提醒").as_ref())
                    .clicked()
                {
                    act.open_right_now_tab = Some(2);
                }
                if pixel_chip_button(ui, "存档体检", PixelBtnStyle::Parchment)
                    .on_hover_text(i18n::localize_str("查看完美度进度、1.6 精通与爷爷评价").as_ref())
                    .clicked()
                {
                    act.go = Some(ActiveView::Checkup);
                }
                let pal_lbl = if cfg!(target_os = "macos") {
                    "快捷搜索 (⌘K)"
                } else {
                    "快捷搜索 (Ctrl+K)"
                };
                if pixel_chip_button(ui, pal_lbl, PixelBtnStyle::Wood)
                    .on_hover_text(i18n::localize_str("全局搜索 Mod、村民送礼、物品、百科与任意功能入口").as_ref())
                    .clicked()
                {
                    act.open_palette = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if pixel_chip_button(ui, "隐藏", PixelBtnStyle::Parchment)
                        .on_hover_text(i18n::localize_str("隐藏场景快捷入口（可在布局编辑模式恢复）").as_ref())
                        .clicked()
                    {
                        self.config.show_home_scenario_shortcuts = false;
                        self.config.save();
                    }
                });
            });
        });
    }

    // ------------------------------------------------------------------------
    // Grouped cards
    // ------------------------------------------------------------------------

    /// Fixed "常用功能" card: every feature page in one place, each cell with a live stat.
    fn tile_features(&mut self, ui: &mut egui::Ui, r: Rect, time: f32, act: &mut HomeActions) {
        let inner = group_card(ui.painter(), r, PixelIcon::Chest, "常用功能", "");
        let visible = || self.mods.iter().filter(|m| !is_smapi_builtin_mod(m) && m.category != ModCategory::Framework);
        let total = visible().count();
        let enabled = visible().filter(|m| m.enabled).count();
        let upd = self
            .mods
            .iter()
            .filter(|m| !is_smapi_builtin_mod(m) && self.available_updates.contains_key(&m.dir_name))
            .count();
        let live = self.companion.is_live_save_loaded();
        let farm_stat = if live {
            "● 实时数据".to_string()
        } else if let Some(rep) = &self.checkup_report {
            format!("{:.0}% {}", rep.perfection_pct, i18n::localize_str("完美度"))
        } else {
            i18n::localize_str("运势 · 体检").into_owned()
        };
        let cells: [(PixelIcon, &str, String, Color32, ActiveView); 8] = [
            (PixelIcon::Chest, "MOD 库", format!("{enabled}/{total} {}", i18n::localize_str("已启用")), GOLD_COIN, ActiveView::Mods),
            (PixelIcon::Calendar, "农场看板", farm_stat, JUNIMO_GREEN, ActiveView::Dashboard),
            (
                PixelIcon::Sparkle,
                "Live Photo",
                i18n::localize_str(if self.live_photo_status.is_busy() { "● 录制中" } else { "实况照片" }).into_owned(),
                Color32::from_rgb(212, 92, 134),
                ActiveView::LivePhoto,
            ),
            (
                PixelIcon::Keyboard,
                "快捷键热力图",
                i18n::localize_str("按键冲突排查").into_owned(),
                Color32::from_rgb(92, 136, 188),
                ActiveView::Keybinds,
            ),
            (
                PixelIcon::SaveBox,
                "存档备份",
                format!("{} {}", self.backups.len(), i18n::localize_str("份快照")),
                WOOD_MID,
                ActiveView::Backup,
            ),
            (
                PixelIcon::Coop,
                "联机",
                i18n::localize_str(if self.p2p_connected_hint.is_some() { "● 已连通" } else { "好友同玩" }).into_owned(),
                COOP_BLUE,
                ActiveView::P2p,
            ),
            (
                PixelIcon::Coin,
                "上帝编辑",
                i18n::localize_str(if live { "● 实时修改" } else { "金钱 · 好感" }).into_owned(),
                STARDROP_PURPLE,
                ActiveView::Editor,
            ),
            (PixelIcon::Alert, "排障工具", i18n::localize_str("日志 · 方案库").into_owned(), HONEY_GOLD, ActiveView::Tools),
        ];
        let row_h = ((inner.height() - 6.0) * 0.5).max(38.0);
        let top_row = Rect::from_min_size(inner.min, Vec2::new(inner.width(), row_h));
        let bot_row = Rect::from_min_size(Pos2::new(inner.left(), top_row.bottom() + 6.0), Vec2::new(inner.width(), inner.height() - row_h - 6.0));
        let mut rects = split_cols(top_row, 4, 6.0);
        rects.extend(split_cols(bot_row, 4, 6.0));
        for (k, (icon, title, stat, accent, target)) in cells.iter().enumerate() {
            let cr = rects[k];
            let mut resp = ui
                .interact(cr, Id::new(("home_feature", k)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            if *target == ActiveView::Backup {
                resp = resp.on_hover_text(format!(
                    "{} · {} {}",
                    self.config.backup.tier.label(),
                    i18n::localize_str("存档共"),
                    format_bytes(self.saves_size_bytes)
                ));
            }
            let hovered = ui.rect_contains_pointer(cr);
            let body = cell_bg(ui.painter(), cr, PARCHMENT_CARD, hovered);
            let p = ui.painter();
            let mut sh = PixelShapes::new();
            sh.xywh(body.left() + 2.0, body.top() + 2.0, body.width() - 4.0, 3.0, *accent);
            sh.paint(p);
            let spacious = body.height() >= 72.0;
            let px = if spacious { 2.5 } else { 2.0 };
            let top_y = body.top() + if spacious { 14.0 } else { 9.0 };
            paint_pixel_icon_at(p, *icon, Pos2::new(body.left() + 10.0, top_y), px);
            let tx = body.left() + 14.0 + px * 10.0;
            let title_y = top_y + px * 5.0;
            let title_sz = if spacious { 15.0 } else { 13.5 };
            let localized_title = i18n::localize_str(title);
            let title_char_w = if localized_title.is_ascii() { title_sz * 0.54 } else { title_sz * 0.92 };
            let title_max_chars = ((body.right() - tx - 10.0) / title_char_w).max(4.0) as usize;
            text(
                p,
                Pos2::new(tx, title_y),
                Align2::LEFT_CENTER,
                &crate::theme::truncate_ellipsis(&localized_title, title_max_chars),
                title_sz,
                INK_PRIMARY,
                true,
                None,
            );
            let stat_char_w = if stat.is_ascii() { 6.6 } else { 10.0 };
            let max_chars = ((body.width() - 20.0) / stat_char_w).max(4.0) as usize;
            let backup_btn = *target == ActiveView::Backup && body.width() >= 128.0;
            let stat_chars = if backup_btn { max_chars.saturating_sub(5) } else { max_chars };
            let stat_col = if stat.starts_with('●') { JUNIMO_LO } else { INK_MUTED };
            let stat_y = (body.bottom() - if spacious { 16.0 } else { 11.0 }).max(title_y + 20.0);
            text(
                p,
                Pos2::new(body.left() + 10.0, stat_y),
                Align2::LEFT_CENTER,
                &crate::theme::truncate_ellipsis(stat, stat_chars),
                12.0,
                stat_col,
                false,
                None,
            );
            if *target == ActiveView::Mods && upd > 0 {
                let chip = format!("{upd}");
                let cr2 = Rect::from_min_size(Pos2::new(body.right() - 26.0, body.top() + 9.0), Vec2::new(18.0, 16.0));
                let mut s = PixelShapes::new();
                pixel_box(&mut s, cr2, BERRY_WARN, WOOD_OUTLINE, 1.0, 1.0);
                s.paint(p);
                text(p, cr2.center(), Align2::CENTER_CENTER, &chip, 11.0, PARCHMENT_HI, true, None);
            } else if hovered {
                hover_arrow(p, body, *accent, time);
            }
            let mut quick_backup = false;
            if backup_btn {
                let br = Rect::from_min_size(Pos2::new(body.right() - 46.0, body.bottom() - 24.0), Vec2::new(40.0, 19.0));
                let mut child = ui.new_child(UiBuilder::new().max_rect(br));
                quick_backup = pixel_button_sized(&mut child, "备份", PixelBtnStyle::Green, br.size())
                    .on_hover_text(i18n::localize_str("立即备份全部存档"))
                    .clicked();
            }
            if quick_backup {
                self.run_save_backup("首页备份");
            } else if resp.clicked() {
                act.go = Some(*target);
            }
        }
    }

    /// "运行监控" card while the game runs: health, CPU, memory and SMAPI together.
    /// Adaptive 3-band / compact 2-row layout prevents any font overlap at every tile height.
    fn tile_monitor(&mut self, ui: &mut egui::Ui, r: Rect) {
        let uptime = self
            .game_launched_at
            .map(|t| format!("{} {}", i18n::localize_str("已运行"), format_duration_hms(t.elapsed().as_secs())))
            .unwrap_or_default();
        let inner = group_card(ui.painter(), r, PixelIcon::Heart, "运行监控", &uptime);
        let rows = split_rows(inner, 2, 6.0);
        let top = split_cols(rows[0], 2, 6.0);
        let bottom = split_cols(rows[1], 2, 6.0);

        // Top-Left: SMAPI Health
        let health = summarize_smapi_health(&self.runtime_status, &self.smart_alerts);
        let col = if health.health_score >= 85 {
            JUNIMO_GREEN
        } else if health.health_score >= 60 {
            HONEY_GOLD
        } else {
            BERRY_WARN
        };
        let body = cell_bg(ui.painter(), top[0], mix(col, PARCHMENT_HI, 0.84), false);
        let cp = ui.painter().with_clip_rect(body.shrink(2.0));
        let shown = ui.ctx().animate_value_with_time(Id::new("home_health"), health.health_score as f32, 0.8).round();
        let score_str = format!("{shown:.0}");
        let cap = format!(
            "{} {} · {} {} · {} {}",
            i18n::localize_str("正常"),
            health.active_count,
            i18n::localize_str("警告"),
            health.warning_count,
            i18n::localize_str("异常"),
            health.error_or_skipped_count
        );
        let cap = crate::theme::truncate_ellipsis(&cap, ((body.width() - 16.0) / 8.8).max(6.0) as usize);
        if body.height() < 68.0 {
            // Compact cell: label left + score right on top row, caption on bottom row (zero overlap)
            text(&cp, Pos2::new(body.left() + 8.0, body.top() + 14.0), Align2::LEFT_CENTER, &i18n::localize_str("SMAPI 健康度"), 11.5, INK_MUTED, false, None);
            let val_txt = format!("{score_str}{}", i18n::localize_str("分"));
            text(&cp, Pos2::new(body.right() - 8.0, body.top() + 14.0), Align2::RIGHT_CENTER, &val_txt, 15.0, col, true, None);
            text(&cp, Pos2::new(body.left() + 8.0, body.bottom() - 10.0), Align2::LEFT_CENTER, &cap, 10.5, INK_MUTED, false, None);
        } else {
            // Spacious 3-band layout: top label, strictly centered middle value, bottom caption
            let top_y = body.top() + 12.0;
            let bot_y = body.bottom() - 10.0;
            let mid_top = top_y + 8.0;
            let mid_bot = bot_y - 8.0;
            let mid_h = (mid_bot - mid_top).max(16.0);
            let mid_y = (mid_top + mid_bot) * 0.5;
            let val_sz = (mid_h * 0.72).clamp(15.0, 22.0).floor();
            text(&cp, Pos2::new(body.left() + 9.0, top_y), Align2::LEFT_CENTER, &i18n::localize_str("SMAPI 健康度"), 11.5, INK_MUTED, false, None);
            let val_w = cp.layout_no_wrap(score_str.clone(), FontId::new(val_sz, FontFamily::Proportional), col).size().x;
            text(&cp, Pos2::new(body.left() + 9.0, mid_y), Align2::LEFT_CENTER, &score_str, val_sz, col, true, None);
            text(&cp, Pos2::new(body.left() + 13.0 + val_w, mid_y + 2.0), Align2::LEFT_CENTER, &i18n::localize_str("分"), 12.0, INK_MUTED, false, None);
            text(&cp, Pos2::new(body.left() + 9.0, bot_y), Align2::LEFT_CENTER, &cap, 10.5, INK_MUTED, false, None);
        }

        // Top-Right: SMAPI Version & Process Count
        let body = cell_bg(ui.painter(), top[1], PARCHMENT_CARD, false);
        let cp = ui.painter().with_clip_rect(body.shrink(2.0));
        let ver = self.paths.smapi_version.clone().unwrap_or_else(|| "?".into());
        let procs = self.perf_history.latest.process_count.max(1);
        let tag = if self.smapi_proc_second.is_some() {
            format!("{} · {procs} {}", i18n::localize_str("双开"), i18n::localize_str("进程"))
        } else {
            format!("{procs} {}", i18n::localize_str("进程"))
        };
        if body.height() < 68.0 {
            text(&cp, Pos2::new(body.left() + 8.0, body.top() + 14.0), Align2::LEFT_CENTER, "SMAPI", 11.5, INK_MUTED, false, None);
            text(&cp, Pos2::new(body.right() - 8.0, body.top() + 14.0), Align2::RIGHT_CENTER, &ver, 14.5, INK_PRIMARY, true, None);
            if self.smapi_has_update() {
                let slot = Rect::from_min_max(Pos2::new(body.left() + 6.0, body.bottom() - 22.0), Pos2::new(body.right() - 6.0, body.bottom() - 2.0));
                let mut c = ui.new_child(UiBuilder::new().max_rect(slot).layout(Layout::left_to_right(Align::Center)));
                if pixel_chip_button(&mut c, "有新版本", PixelBtnStyle::Gold).on_hover_text(i18n::localize_str("关闭游戏后再更新 SMAPI")).clicked() {
                    self.start_smapi_install();
                }
            } else {
                text(&cp, Pos2::new(body.left() + 8.0, body.bottom() - 10.0), Align2::LEFT_CENTER, &tag, 10.5, INK_MUTED, false, None);
            }
        } else {
            let top_y = body.top() + 12.0;
            let bot_reserve = if self.smapi_has_update() { 24.0 } else { 18.0 };
            let mid_top = top_y + 8.0;
            let mid_bot = body.bottom() - bot_reserve;
            let mid_h = (mid_bot - mid_top).max(15.0);
            let mid_y = (mid_top + mid_bot) * 0.5;
            let ver_sz = (mid_h * 0.65).clamp(14.0, 19.0).floor();
            text(&cp, Pos2::new(body.left() + 9.0, top_y), Align2::LEFT_CENTER, "SMAPI", 11.5, INK_MUTED, false, None);
            text(&cp, Pos2::new(body.left() + 9.0, mid_y), Align2::LEFT_CENTER, &ver, ver_sz, INK_PRIMARY, true, None);
            if self.smapi_has_update() {
                let slot = Rect::from_min_max(Pos2::new(body.left() + 6.0, body.bottom() - 23.0), Pos2::new(body.right() - 6.0, body.bottom() - 3.0));
                let mut c = ui.new_child(UiBuilder::new().max_rect(slot).layout(Layout::left_to_right(Align::Center)));
                if pixel_chip_button(&mut c, "有新版本", PixelBtnStyle::Gold).on_hover_text(i18n::localize_str("关闭游戏后再更新 SMAPI")).clicked() {
                    self.start_smapi_install();
                }
            } else {
                text(&cp, Pos2::new(body.left() + 9.0, body.bottom() - 10.0), Align2::LEFT_CENTER, &tag, 10.5, INK_MUTED, false, None);
            }
        }

        // Bottom: CPU / Memory
        for (k, cpu) in [(0usize, true), (1usize, false)] {
            let body = cell_bg(ui.painter(), bottom[k], PARCHMENT_CARD, false);
            let inner = body.shrink2(Vec2::new(8.0, 4.0));
            let mut c = ui.new_child(UiBuilder::new().max_rect(inner).layout(Layout::top_down(Align::Min)));
            c.shrink_clip_rect(body.shrink(2.0));
            c.spacing_mut().item_spacing.y = 2.0;
            let latest = &self.perf_history.latest;
            let val_sz = if inner.height() < 54.0 { 14.0 } else { 16.0 };
            let header_h = val_sz + 4.0;
            let bars_h = (inner.height() - header_h - 4.0).clamp(10.0, 48.0);
            if cpu {
                let v = latest.cpu_percent;
                let colr = if v >= 140.0 { BERRY_WARN } else if v >= 75.0 { HONEY_GOLD } else { JUNIMO_GREEN };
                c.horizontal(|ui| {
                    ui.label(RichText::new("CPU").size(11.5).color(INK_MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        pixel_bold_label(ui, &format!("{v:.0}%"), val_sz, colr);
                    });
                });
                let max_cpu = self.perf_history.cpu_points.iter().copied().fold(100.0_f32, f32::max);
                pixel_perf_bars(&mut c, &self.perf_history.cpu_points, max_cpu, colr, bars_h);
            } else {
                let mem = latest.mem_mb;
                let peak = self.perf_history.peak_mem_mb.max(mem);
                c.horizontal(|ui| {
                    ui.label(RichText::new(i18n::localize_str("内存")).size(11.5).color(INK_MUTED));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let t = if mem >= 1024.0 { format!("{:.2} GB", mem / 1024.0) } else { format!("{mem:.0} MB") };
                        pixel_bold_label(ui, &t, val_sz, COOP_BLUE);
                    });
                });
                pixel_perf_bars(&mut c, &self.perf_history.mem_points, (peak * 1.15).max(512.0), COOP_BLUE, bars_h);
            }
        }
    }

    /// Give the full card to its controls; only show timing information on the actions it describes.
    fn tile_rest(&mut self, ui: &mut egui::Ui, r: Rect, time: f32) {
        let inner = tile_bg(ui.painter(), r, PARCHMENT_BG, false, false).shrink(7.0);

        let armed = self
            .quick_exit_armed_at
            .is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(4));
        if !armed {
            self.quick_exit_armed_at = None;
        }
        if armed {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }

        // Well-proportioned hero action cards: large icon + top-right tag + lower-left bold headline & subtitle
        let draw_action_tile = |ui: &mut egui::Ui,
                                slot: Rect,
                                id_salt: &str,
                                icon: PixelIcon,
                                fill: Color32,
                                badge: &str,
                                title: &str,
                                sub: &str|
         -> bool {
            let resp = ui
                .interact(slot, Id::new(("rest_action", id_salt)), Sense::click())
                .on_hover_cursor(CursorIcon::PointingHand);
            let hovered = ui.rect_contains_pointer(slot);
            let pressed = resp.is_pointer_button_down_on();
            let paint_fill = if hovered { mix(fill, Color32::WHITE, 0.14) } else { fill };
            let body = tile_bg(ui.painter(), slot, paint_fill, hovered, pressed);
            let (fg, subc, shadow) = ink_on(fill);
            let cp = ui.painter().with_clip_rect(body.shrink(2.0));
            let tall = body.height() >= 108.0;
            let narrow = body.width() < 155.0;

            if tall {
                // Spacious editorial card layout: icon top-left, badge top-right, large bold title + sub bottom-left
                let px = if narrow { 2.8 } else { 3.4 };
                paint_pixel_icon_at(&cp, icon, Pos2::new(body.left() + 14.0, body.top() + 14.0), px);
                if !badge.is_empty() && body.width() >= 130.0 {
                    let bf = FontId::new(10.5, FontFamily::Proportional);
                    let bgal = cp.layout_no_wrap(i18n::localize_str(badge).into_owned(), bf, fg);
                    let bw = bgal.size().x + 12.0;
                    let bh = 18.0;
                    let br = Rect::from_min_size(Pos2::new(body.right() - bw - 12.0, body.top() + 13.0), Vec2::new(bw, bh));
                    let mut sh = PixelShapes::new();
                    pixel_box(&mut sh, br, mix(fill, WOOD_OUTLINE, 0.25), mix(fill, WOOD_OUTLINE, 0.5), 1.0, 1.0);
                    sh.paint(&cp);
                    cp.galley(Pos2::new(br.left() + 6.0, br.center().y - bgal.size().y * 0.5), bgal, fg);
                }
                let title_sz = if narrow { 18.0 } else { 21.5 };
                let sub_sz = if narrow { 11.5 } else { 12.5 };
                let sub_y = body.bottom() - 18.0;
                let title_y = sub_y - 24.0;
                let avail_chars = ((body.width() - 28.0) / (title_sz * 0.94)).max(4.0) as usize;
                let title_fit = crate::theme::truncate_ellipsis(&i18n::localize_str(title), avail_chars);
                text(&cp, Pos2::new(body.left() + 14.0, title_y), Align2::LEFT_CENTER, &title_fit, title_sz, fg, true, shadow);
                if !sub.is_empty() {
                    let sub_chars = ((body.width() - 28.0) / (sub_sz * 0.92)).max(5.0) as usize;
                    let sub_fit = crate::theme::truncate_ellipsis(&i18n::localize_str(sub), sub_chars);
                    text(&cp, Pos2::new(body.left() + 14.0, sub_y), Align2::LEFT_CENTER, &sub_fit, sub_sz, subc, false, None);
                }
                // Crisp accent bar at bottom-left
                let mut bar = PixelShapes::new();
                bar.xywh(body.left() + 14.0, body.bottom() - 7.0, (body.width() * 0.26).clamp(24.0, 56.0), 3.0, mix(fg, fill, 0.35));
                bar.paint(&cp);
            } else {
                let px = if narrow { 2.0 } else { 2.6 };
                let icon_x = body.left() + 12.0;
                let icon_y = body.center().y - px * 5.0;
                paint_pixel_icon_at(&cp, icon, Pos2::new(icon_x, icon_y), px);
                let tx = icon_x + px * 10.0 + 10.0;
                let title_sz = if narrow { 15.0 } else { 17.5 };
                let avail_chars = ((body.right() - tx - 12.0) / (title_sz * 0.95)).max(3.0) as usize;
                let title_fit = crate::theme::truncate_ellipsis(&i18n::localize_str(title), avail_chars);
                if body.height() >= 48.0 && !sub.is_empty() {
                    text(&cp, Pos2::new(tx, body.center().y - 9.0), Align2::LEFT_CENTER, &title_fit, title_sz, fg, true, shadow);
                    let sub_chars = ((body.right() - tx - 10.0) / 10.0).max(4.0) as usize;
                    let sub_fit = crate::theme::truncate_ellipsis(&i18n::localize_str(sub), sub_chars);
                    text(&cp, Pos2::new(tx, body.center().y + 11.0), Align2::LEFT_CENTER, &sub_fit, 11.5, subc, false, None);
                } else {
                    text(&cp, Pos2::new(tx, body.center().y), Align2::LEFT_CENTER, &title_fit, title_sz, fg, true, shadow);
                }
            }
            if hovered {
                hover_arrow(&cp, body, fg, time);
            }
            resp.clicked()
        };

        let freeze_timer;
        let (freeze_fill, freeze_badge, freeze_title, freeze_sub) = if self.game_frozen {
            let elapsed = self.freeze_started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0);
            freeze_timer = format!("{} {}", i18n::localize_str("已冻结"), format_duration_hms(elapsed));
            (COOP_BLUE, "已挂起", "恢复运行", freeze_timer.as_str())
        } else if self.total_frozen_secs > 0 {
            freeze_timer = format!("{} {}", i18n::localize_str("累计冻结"), format_duration_hms(self.total_frozen_secs));
            (GOLD_COIN, "CPU 0%", "冻结省电", freeze_timer.as_str())
        } else {
            (GOLD_COIN, "CPU 0%", "冻结省电", "暂停进程 · 隐藏窗口")
        };
        let (sleep_fill, sleep_badge, sleep_title, sleep_sub) = if armed {
            (BERRY_WARN, "请确认", "再点一次确认", "立即回床保存并退出")
        } else {
            (JUNIMO_GREEN, "安全存档", "回床保存退出", "自动回家睡觉并保存")
        };

        let show_bottom_afk = inner.height() >= 98.0 && inner.width() >= 210.0;
        let gap = 8.0;
        if show_bottom_afk {
            let afk_h = 44.0_f32.min((inner.height() * 0.30).max(38.0));
            let actions_rect = Rect::from_min_max(inner.min, Pos2::new(inner.right(), inner.bottom() - afk_h - gap));
            let afk_rect = Rect::from_min_max(Pos2::new(inner.left(), inner.bottom() - afk_h), inner.max);

            let split_x = actions_rect.left() + ((actions_rect.width() - gap) * 0.50).floor();
            let left_btn = Rect::from_min_max(actions_rect.min, Pos2::new(split_x, actions_rect.bottom()));
            let right_btn = Rect::from_min_max(Pos2::new(split_x + gap, actions_rect.top()), actions_rect.max);

            if draw_action_tile(ui, left_btn, "freeze", PixelIcon::Sparkle, freeze_fill, freeze_badge, freeze_title, freeze_sub) {
                self.toggle_freeze();
            }
            if draw_action_tile(ui, right_btn, "sleep", PixelIcon::SaveBox, sleep_fill, sleep_badge, sleep_title, sleep_sub) {
                self.trigger_quick_sleep_exit(armed);
            }

            // Upgraded Timed AFK control strip with quick presets + custom tactile pill trigger
            let afk_fill = if self.afk_active { Color32::from_rgb(232, 242, 252) } else { PARCHMENT_CARD };
            let afk_body = cell_bg(ui.painter(), afk_rect, afk_fill, false);
            let afk_inner = afk_body.shrink2(Vec2::new(10.0, 4.0));
            let mut c = ui.new_child(UiBuilder::new().max_rect(afk_inner).layout(Layout::left_to_right(Align::Center)));
            c.shrink_clip_rect(afk_body.shrink(2.0));
            // Always reserve the duration and the start/stop button before
            // spending space on the label, progress bar or preset shortcuts.
            if afk_inner.width() >= 300.0 {
                draw_pixel_icon(&mut c, PixelIcon::Calendar, 1.7);
                pixel_bold_label(&mut c, "定时挂机", 13.0, INK_PRIMARY);
            }

            c.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if self.afk_active {
                    let stop_sz = Vec2::new(82.0, 28.0);
                    let (sr, sresp) = ui.allocate_exact_size(stop_sz, Sense::click());
                    let sresp = sresp.on_hover_cursor(CursorIcon::PointingHand);
                    let hov = sresp.hovered();
                    let mut sh = PixelShapes::new();
                    pixel_box(&mut sh, sr, if hov { BERRY_HI } else { BERRY_WARN }, WOOD_OUTLINE, 2.0, 2.0);
                    sh.paint(ui.painter());
                    text(ui.painter(), sr.center(), Align2::CENTER_CENTER, "■ 停止", 12.5, Color32::WHITE, true, None);
                    if sresp.clicked() {
                        self.stop_afk_mode();
                    }
                    let el = self.afk_started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                    let tot = (self.afk_target_minutes as u64 * 60).max(1);
                    let ratio = (el as f32 / tot as f32).clamp(0.0, 1.0);
                    if ui.available_width() >= 144.0 {
                        let bar_w = (ui.available_width() - 96.0).min(120.0);
                        let (br, _) = ui.allocate_exact_size(Vec2::new(bar_w, 10.0), Sense::hover());
                        mini_bar(ui.painter(), br, ratio, COOP_BLUE, PARCHMENT_DIM);
                    }
                    ui.label(
                        RichText::new(format!("{} / {}m", format_duration_hms(el), self.afk_target_minutes))
                            .size(11.5)
                            .strong()
                            .color(COOP_BLUE),
                    );
                } else {
                    // Custom tactile AFK launch pill (replaces boring flat green button)
                    let btn_sz = Vec2::new(98.0, 28.0);
                    let (br, mut bresp) = ui.allocate_exact_size(btn_sz, Sense::click());
                    bresp = bresp.on_hover_cursor(CursorIcon::PointingHand);
                    if self.game_frozen {
                        bresp = bresp.on_hover_text(i18n::localize_str("游戏已冻结，请先恢复运行后再开启定时挂机"));
                    }
                    let hov = bresp.hovered();
                    let prs = bresp.is_pointer_button_down_on();
                    let bfill = if self.game_frozen {
                        PARCHMENT_DIM
                    } else if prs {
                        Color32::from_rgb(44, 106, 160)
                    } else if hov {
                        Color32::from_rgb(82, 160, 224)
                    } else {
                        COOP_BLUE
                    };
                    let bbody = if prs { br.translate(Vec2::new(0.0, 1.0)) } else { br };
                    let mut sh = PixelShapes::new();
                    if !prs {
                        notched_fill(&mut sh, br.translate(Vec2::new(0.0, 2.0)), TILE_SHADOW, 2.0);
                    }
                    pixel_box(&mut sh, bbody, bfill, WOOD_OUTLINE, 2.0, 2.0);
                    let bi = bbody.shrink(2.0);
                    sh.rect(Rect::from_min_max(bi.min, Pos2::new(bi.right(), bi.top() + 2.0)), mix(bfill, Color32::WHITE, 0.32));
                    sh.paint(ui.painter());
                    let lbl_col = if self.game_frozen { INK_MUTED } else { Color32::WHITE };
                    text(ui.painter(), bbody.center(), Align2::CENTER_CENTER, "▶ 开启挂机", 12.5, lbl_col, true, None);
                    if bresp.clicked() {
                        if self.game_frozen {
                            self.set_status("游戏已冻结，请先恢复运行再开启定时挂机", true);
                        } else {
                            self.start_afk_mode();
                        }
                    }

                    ui.add(egui::DragValue::new(&mut self.afk_target_minutes).range(1..=600).suffix(crate::i18n::localize_str(" 分").as_ref()));

                    if ui.available_width() >= 126.0 {
                        for preset in [60u32, 30, 15] {
                            let active = self.afk_target_minutes == preset;
                            let sty = if active { PixelBtnStyle::Gold } else { PixelBtnStyle::Parchment };
                            if pixel_button_sized(ui, &format!("{preset}m"), sty, Vec2::new(36.0, 24.0)).clicked() {
                                self.afk_target_minutes = preset;
                            }
                        }
                    }
                }
            });
        } else {
            let slots = if inner.width() < 300.0 { split_rows(inner, 3, gap) } else { split_cols(inner, 3, gap) };
            if draw_action_tile(ui, slots[0], "freeze_c", PixelIcon::Sparkle, freeze_fill, freeze_badge, freeze_title, freeze_sub) {
                self.toggle_freeze();
            }
            if draw_action_tile(ui, slots[1], "sleep_c", PixelIcon::SaveBox, sleep_fill, sleep_badge, sleep_title, sleep_sub) {
                self.trigger_quick_sleep_exit(armed);
            }
            let afk_sub_buf = if self.afk_active {
                let elapsed = self.afk_started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                format!("{} / {}m", format_duration_hms(elapsed), self.afk_target_minutes)
            } else {
                format!("{} 分钟", self.afk_target_minutes)
            };
            let (afk_fill, afk_badge, afk_title) = if self.afk_active {
                (BERRY_WARN, "计时中", "停止挂机")
            } else {
                (COOP_BLUE, "定时", "定时挂机")
            };
            if draw_action_tile(ui, slots[2], "afk_c", PixelIcon::Calendar, afk_fill, afk_badge, afk_title, &afk_sub_buf) {
                if self.afk_active {
                    self.stop_afk_mode();
                } else if self.game_frozen {
                    self.set_status("游戏已冻结，请先恢复运行再开启定时挂机", true);
                } else {
                    self.start_afk_mode();
                }
            }
        }
    }

    pub(super) fn toggle_freeze(&mut self) {
        let Some(pid) = self.smapi_proc.as_ref().map(|p| p.pid()) else {
            return;
        };
        if self.game_frozen {
            if resume_game_process(pid, true).is_ok() {
                self.total_frozen_secs += self.freeze_started_at.map(|t| t.elapsed().as_secs()).unwrap_or(0);
                self.freeze_started_at = None;
                self.game_frozen = false;
                if std::mem::take(&mut self.restore_pause_on_resume) {
                    self.companion.send_command("set_pause_when_unfocused", Some(true));
                }
                self.set_status("已恢复星露谷运行与窗口", false);
            }
        } else if freeze_game_process(pid, true).is_ok() {
            self.game_frozen = true;
            self.freeze_started_at = Some(Instant::now());
            self.end_afk();
            self.set_status("已冻结星露谷并隐藏窗口（CPU 归零）", false);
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
        let title = if running {
            match self.game_launched_at {
                Some(t0) => format!("{} {}", i18n::localize_str("已运行"), format_duration_hms(t0.elapsed().as_secs())),
                None => i18n::localize_str("星露谷正在运行").into_owned(),
            }
        } else {
            if !i18n::active_lang().is_chinese() { format!("{}: {}", i18n::localize_str("方案"), i18n::localize_str(&self.profiles.active().name)) } else { format!("{}「{}」", i18n::localize_str("方案"), self.profiles.active().name) }
        };
        let tx = ai.left() + 18.0;
        let title = crate::theme::truncate_ellipsis(&title, ((ai.width() - 90.0) / 20.0).max(6.0) as usize);
        text(p, Pos2::new(tx, ai.top() + 24.0), Align2::LEFT_CENTER, &title, 21.0, fg, true, shadow);
        let smapi = if self.paths.smapi_bin.is_none() { i18n::localize_str("未安装").into_owned() } else { self.paths.smapi_version.clone().unwrap_or_else(|| i18n::localize_str("已安装").into_owned()) };
        let mut info = format!("SMAPI {smapi}  ·  {enabled_cnt} {}", i18n::localize_str("个 Mod 已启用"));
        if running && self.smapi_proc_second.is_some() {
            info = format!("{}  ·  {info}", i18n::localize_str("双开中"));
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
        let dual = self.smapi_proc_second.is_some() || self.pending_second_launch_at.is_some();
        let (fill, title, sub) = if !running {
            (GOLD_COIN, "一键双开", "本地测试联机")
        } else if dual {
            (PARCHMENT_CARD, "双开中", "两个窗口都在运行")
        } else {
            (GOLD_COIN, "+ 第 2 窗口", "再开一个测试联机")
        };
        let resp = ui
            .interact(r, Id::new("home_hero_notch"), Sense::click())
            .on_hover_cursor(if running && dual { CursorIcon::Default } else { CursorIcon::PointingHand });
        let hovered = ui.rect_contains_pointer(r) && !(running && dual);
        let body = tile_bg(ui.painter(), r, if hovered { mix(fill, Color32::WHITE, 0.15) } else { fill }, hovered, resp.is_pointer_button_down_on());
        let (fg, subc, shadow) = ink_on(fill);
        let p = ui.painter();
        paint_pixel_icon_at(p, PixelIcon::Coop, Pos2::new(body.left() + 12.0, body.center().y - 13.0), 2.6);
        let tx = body.left() + 46.0;
        text(p, Pos2::new(tx, body.center().y - 8.0), Align2::LEFT_CENTER, &i18n::localize_str(title), 16.0, fg, true, shadow);
        text(p, Pos2::new(tx, body.center().y + 12.0), Align2::LEFT_CENTER, &i18n::localize_str(sub), 11.5, subc, false, None);
        if hovered {
            hover_arrow(p, body, fg, time);
        }
        if resp.clicked() && !(running && dual) {
            self.start_dual_embedded_smapi();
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
        let d = self.derived_dashboard_for(&st);

        // Live badge
        let (bt, bf, bfg) = if live { ("● 实时", JUNIMO_GREEN, Color32::WHITE) } else { ("离线缓存", HONEY_SOFT, WOOD_DARK) };
        let bt = i18n::localize_str(bt);
        let bg = p.layout_no_wrap(bt.to_string(), FontId::new(11.5, FontFamily::Proportional), bfg);
        let br = Rect::from_min_size(Pos2::new(body.right() - bg.size().x - 34.0, body.top() + 9.0), Vec2::new(bg.size().x + 12.0, 18.0));
        let mut sh = PixelShapes::new();
        pixel_box(&mut sh, br, bf, mix(bf, WOOD_OUTLINE, 0.5), 1.5, 2.0);
        sh.paint(&p);
        p.galley(Pos2::new(br.left() + 6.0, br.center().y - bg.size().y * 0.5), bg, bfg);

        let mem = Id::new("home_digest_page");
        let mut pager = ui.data(|m| m.get_temp::<DigestPager>(mem)).unwrap_or(DigestPager {
            since: time, slide: 1.0, ..Default::default()
        });
        pager.update(ui, hovered, time);
        let dots_y = body.bottom() - 12.0;
        for i in 0..DigestPager::PAGES {
            let dr = Rect::from_center_size(Pos2::new(body.right() - 16.0 - (DigestPager::PAGES - 1 - i) as f32 * 12.0, dots_y), Vec2::splat(12.0));
            let dresp = ui.interact(dr, Id::new(("home_digest_dot", i)), Sense::click());
            if dresp.clicked() && i != pager.page {
                pager.step(i as isize - pager.page as isize, time);
            }
            let mut s = PixelShapes::new();
            let c = if i == pager.page { GOLD_COIN } else { mix(fill, WOOD_MID, 0.35) };
            pixel_box(&mut s, Rect::from_center_size(dr.center(), Vec2::splat(7.0)), c, WOOD_OUTLINE, 1.0, 0.0);
            s.paint(&p);
        }
        ui.data_mut(|m| m.insert_temp(mem, pager));

        let page = pager.page;
        let e = 1.0 - (1.0 - ((time - pager.since) / 0.35).clamp(0.0, 1.0)).powi(3);
        if e < 1.0 {
            ui.ctx().request_repaint();
        }
        let dx = (pager.slide * (1.0 - e) * 24.0).round();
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
        child.shrink_clip_rect(inner.expand(2.0));
        let mut searched = false;
        // Custom pixel-styled recessed search bar with leading icon, clear button & docked Go button
        let bar_h = 32.0;
        let bar_w = child.available_width().max(140.0);
        let (bar_rect, _) = child.allocate_exact_size(Vec2::new(bar_w, bar_h), Sense::hover());
        let mut edit_has_focus = false;
        let btn_w = 62.0;
        let has_q = !self.wiki.query.is_empty();
        let clear_w = if has_q { 22.0 } else { 0.0 };
        let edit_rect = Rect::from_min_max(
            Pos2::new(bar_rect.left() + 28.0, bar_rect.top() + 5.0),
            Pos2::new((bar_rect.right() - btn_w - clear_w - 6.0).max(bar_rect.left() + 60.0), bar_rect.bottom() - 5.0),
        );

        let bg_idx = child.painter().add(egui::Shape::Noop);
        let mut edit_ui = child.new_child(UiBuilder::new().max_rect(edit_rect).layout(Layout::left_to_right(Align::Center)));
        let resp = edit_ui.add_sized(
            edit_rect.size(),
            egui::TextEdit::singleline(&mut self.wiki.query)
                .frame(false)
                .hint_text(i18n::localize_str("搜索鱼类、村民喜好、食谱、作物…")),
        );
        if resp.has_focus() {
            edit_has_focus = true;
        }
        let enter = resp.enabled() && resp.lost_focus() && child.input(|i| i.key_pressed(Key::Enter));

        if has_q {
            let clr_rect = Rect::from_min_size(
                Pos2::new(bar_rect.right() - btn_w - 24.0, bar_rect.center().y - 10.0),
                Vec2::splat(20.0),
            );
            let clr_resp = child.interact(clr_rect, Id::new("home_wiki_clear"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            text(child.painter(), clr_rect.center(), Align2::CENTER_CENTER, "×", 14.0, if clr_resp.hovered() { BERRY_WARN } else { INK_MUTED }, true, None);
            if clr_resp.clicked() {
                self.wiki.query.clear();
            }
        }

        let go_rect = Rect::from_min_max(
            Pos2::new(bar_rect.right() - btn_w - 3.0, bar_rect.top() + 3.0),
            Pos2::new(bar_rect.right() - 3.0, bar_rect.bottom() - 3.0),
        );
        let mut go_ui = child.new_child(UiBuilder::new().max_rect(go_rect));
        let go_clicked = pixel_button_sized(&mut go_ui, "查找 →", PixelBtnStyle::Gold, go_rect.size()).clicked();
        if (go_clicked || enter) && !self.wiki.query.trim().is_empty() {
            searched = true;
        }

        // Paint recessed search bar frame + pixel magnifying glass icon underneath
        let mut sh = PixelShapes::new();
        let border_col = if edit_has_focus { JUNIMO_GREEN } else { WOOD_OUTLINE };
        pixel_box(&mut sh, bar_rect, PARCHMENT_HI, border_col, 2.0, 2.0);
        let bi = bar_rect.shrink(2.0);
        sh.rect(Rect::from_min_max(bi.min, Pos2::new(bi.right(), bi.top() + 2.0)), PARCHMENT_DIM);
        let cx = (bar_rect.left() + 14.0).floor();
        let cy = (bar_rect.center().y - 1.0).floor();
        let ic = if edit_has_focus { JUNIMO_LO } else { WOOD_MID };
        sh.xywh(cx - 4.0, cy - 5.0, 6.0, 2.0, ic);
        sh.xywh(cx - 4.0, cy + 1.0, 6.0, 2.0, ic);
        sh.xywh(cx - 6.0, cy - 3.0, 2.0, 4.0, ic);
        sh.xywh(cx + 2.0, cy - 3.0, 2.0, 4.0, ic);
        sh.xywh(cx + 2.0, cy + 2.0, 2.0, 2.0, ic);
        sh.xywh(cx + 4.0, cy + 4.0, 2.0, 2.0, ic);
        child.painter().set(bg_idx, sh.into_shape());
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
        let installed = self.paths.smapi_bin.is_some();
        let cur = self.paths.smapi_version.clone();
        let latest = self.latest_smapi.as_ref().map(|r| r.version.clone());
        let display_ver = if !installed {
            i18n::localize_str("未安装").into_owned()
        } else {
            cur.clone().unwrap_or_else(|| i18n::localize_str("已安装").into_owned())
        };
        let ver_size = if body.width() < 180.0 { 19.5 } else { 24.0 };
        text(
            &p,
            Pos2::new(body.left() + 12.0, body.center().y + 2.0),
            Align2::LEFT_CENTER,
            &display_ver,
            ver_size,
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
        let st = i18n::tr("点击进入专属终端 →", "點擊進入專屬終端 →", "Open Full Terminal →");
        text(p, Pos2::new(body.left() + 26.0, body.bottom() - 13.0), Align2::LEFT_CENTER, st, 11.5, TERM_GREEN, false, None);
        if resp.clicked() {
            self.view = ActiveView::SmapiTerminal;
            self.view_switched_at = Instant::now();
        }
    }

    // ------------------------------------------------------------------------
    // Running-state tiles
    // ------------------------------------------------------------------------

    fn tile_loaded(&mut self, ui: &mut egui::Ui, r: Rect) {
        let body = tile_bg(ui.painter(), r, PARCHMENT_CARD, false, false);
        let mut c = running_tile_ui(ui, body);
        let inner = c.max_rect();
        let n = self.runtime_status.active_mods.len();
        c.horizontal(|ui| {
            draw_pixel_icon(ui, PixelIcon::Chest, 1.8);
            pixel_bold_label(ui, &format!("本次加载 ({n})"), 14.0, INK_PRIMARY);
            if !self.runtime_status.skipped_mods.is_empty() {
                pixel_badge(ui, &format!("跳过 {}", self.runtime_status.skipped_mods.len()), BERRY_SOFT, BERRY_WARN);
            }
        });
        let wrap_w = (inner.width() - 14.0).max(120.0);
        egui::ScrollArea::vertical()
            .id_salt("home_loaded_list")
            .max_height((inner.height() - 28.0).max(24.0))
            .auto_shrink([false, false])
            .show(&mut c, |ui| {
                ui.set_max_width(wrap_w);
                ui.horizontal_wrapped(|ui| {
                    ui.set_max_width(wrap_w);
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                    for s in &self.runtime_status.skipped_mods {
                        pixel_badge(ui, &s.name, BERRY_SOFT, BERRY_WARN);
                    }
                    for m in &self.runtime_status.active_mods {
                        pixel_badge(ui, &m.name, JUNIMO_SOFT, JUNIMO_LO);
                    }
                    if n == 0 && self.runtime_status.skipped_mods.is_empty() {
                        crate::loading_anim::junimo_spinner(ui, 18.0);
                        ui.label(RichText::new(i18n::localize_str("游戏加载中，Mod 会陆续出现在这里")).size(12.0).color(INK_MUTED));
                    }
                });
            });
    }

    fn tile_profiler(&mut self, ui: &mut egui::Ui, r: Rect) {
        let body = tile_bg(ui.painter(), r, PARCHMENT_CARD, false, false);
        let mut c = running_tile_ui(ui, body);
        let inner = c.max_rect();
        let (live_rows, src_tag) = self.profiler_data.best_live_metrics(120);
        let (rows, weight_mode, badge) = if !live_rows.is_empty() {
            (live_rows, false, src_tag)
        } else {
            (self.cached_mod_load_weights.clone(), true, "负载权重分析")
        };
        c.horizontal(|ui| {
            draw_pixel_icon(ui, PixelIcon::Scroll, 1.8);
            pixel_bold_label(ui, &format!("Mod 耗时与负载 ({})", rows.len()), 14.0, INK_PRIMARY);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                pixel_badge(ui, badge, HONEY_SOFT, WOOD_DARK);
            });
        });
        c.add_space(6.0);
        if rows.is_empty() {
            c.label(RichText::new(i18n::localize_str("当前方案暂无已开启 Mod。")).size(12.0).color(INK_MUTED));
            return;
        }
        let sum: f64 = rows.iter().map(|(_, v)| *v).sum::<f64>().max(1.0);
        let max_val = rows.first().map(|(_, m)| *m).unwrap_or(1.0).max(0.1);
        let scroll_h = (inner.height() - 32.0).max(48.0);
        egui::ScrollArea::vertical()
            .id_salt("home_profiler_scroll")
            .max_height(scroll_h)
            .auto_shrink([false, false])
            .show(&mut c, |ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                let row_w = (ui.available_width() - 8.0).max(120.0);
                for (mid, val) in &rows {
                    let pct = (*val / sum * 100.0).min(100.0);
                    let short = mid.rsplit('.').next().unwrap_or(mid);
                    let col = if pct >= 35.0 { BERRY_WARN } else if pct >= 18.0 { HONEY_GOLD } else { JUNIMO_GREEN };
                    let metric_txt = if weight_mode {
                        format!("{val:.1} MB")
                    } else {
                        format!("{val:.0} ms ({pct:.0}%)")
                    };
                    let (row_rect, row_resp) = ui.allocate_exact_size(Vec2::new(row_w, 30.0), Sense::hover());
                    let _ = row_resp.on_hover_text(format!("{mid} — {metric_txt}"));
                    let card_r = cell_bg(ui.painter(), row_rect, CREAM_CARD, false);
                    let name_max_chars = ((card_r.width() - 108.0) / 9.2).max(6.0) as usize;
                    text(
                        ui.painter(),
                        Pos2::new(card_r.left() + 8.0, card_r.top() + 10.0),
                        Align2::LEFT_CENTER,
                        &crate::theme::truncate_ellipsis(short, name_max_chars),
                        12.0,
                        INK_PRIMARY,
                        true,
                        None,
                    );
                    text(
                        ui.painter(),
                        Pos2::new(card_r.right() - 8.0, card_r.top() + 10.0),
                        Align2::RIGHT_CENTER,
                        &metric_txt,
                        11.5,
                        col,
                        true,
                        None,
                    );
                    let bar_r = Rect::from_min_max(
                        Pos2::new(card_r.left() + 8.0, card_r.bottom() - 8.0),
                        Pos2::new(card_r.right() - 8.0, card_r.bottom() - 3.0),
                    );
                    mini_bar(ui.painter(), bar_r, (*val / max_val) as f32, col, PARCHMENT_DIM);
                }
            });
    }

    fn tile_gmcm(&mut self, ui: &mut egui::Ui, r: Rect, act: &mut HomeActions) {
        let body = tile_bg(ui.painter(), r, PARCHMENT_CARD, false, false);
        let mut c = running_tile_ui(ui, body);
        let inner = c.max_rect();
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
        let scroll_h = (inner.height() - 32.0).max(48.0);
        if self.gmcm_connected && !self.gmcm_mods.is_empty() {
            let auto_tr = self.config.auto_translate_zh;
            let items: Vec<(String, String, String, Option<String>)> = self
                .gmcm_mods
                .iter()
                .map(|gm| {
                    let (disp, orig) = self.translator.get_pair(&gm.name, auto_tr);
                    (gm.mod_id.clone(), gm.name.clone(), disp, orig)
                })
                .collect();
            egui::ScrollArea::vertical()
                .id_salt("home_gmcm_v")
                .max_height(scroll_h)
                .auto_shrink([false, false])
                .show(&mut c, |ui| {
                    let avail_w = (ui.available_width() - 8.0).max(160.0);
                    let cols = ((avail_w / 195.0).floor() as usize).clamp(1, 4);
                    let col_gap = 6.0;
                    let card_w = ((avail_w - col_gap * (cols as f32 - 1.0)) / cols as f32).floor();
                    let card_h = 40.0;
                    for chunk in items.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = col_gap;
                            for (mod_id, raw_name, disp, orig) in chunk {
                                let (cr, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), Sense::click());
                                let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                                let hov = resp.hovered();
                                let cb = cell_bg(ui.painter(), cr, if hov { HONEY_SOFT } else { CREAM_CARD }, hov);
                                let max_c = ((cb.width() - 30.0) / 9.5).max(5.0) as usize;
                                if let Some(o) = orig {
                                    text(ui.painter(), Pos2::new(cb.left() + 8.0, cb.top() + 13.0), Align2::LEFT_CENTER, &crate::theme::truncate_ellipsis(disp, max_c), 12.5, INK_PRIMARY, true, None);
                                    text(ui.painter(), Pos2::new(cb.left() + 8.0, cb.bottom() - 10.0), Align2::LEFT_CENTER, &crate::theme::truncate_ellipsis(o, max_c + 3), 10.5, INK_MUTED, false, None);
                                } else {
                                    text(ui.painter(), Pos2::new(cb.left() + 8.0, cb.center().y), Align2::LEFT_CENTER, &crate::theme::truncate_ellipsis(disp, max_c), 12.5, INK_PRIMARY, true, None);
                                }
                                text(ui.painter(), Pos2::new(cb.right() - 10.0, cb.center().y), Align2::RIGHT_CENTER, "›", 14.0, if hov { GOLD_LO } else { INK_MUTED }, true, None);
                                if resp.clicked() {
                                    act.gmcm = Some((mod_id.clone(), raw_name.clone()));
                                }
                            }
                        });
                        ui.add_space(5.0);
                    }
                });
        } else if in_game_ready {
            let cfg: Vec<(String, String)> = self
                .mods
                .iter()
                .filter(|m| m.enabled && !is_smapi_builtin_mod(m) && m.has_config_json)
                .map(|m| (m.dir_name.clone(), m.name.clone()))
                .collect();
            if cfg.is_empty() {
                c.label(RichText::new(i18n::localize_str("当前已开启的 Mod 暂无可调参数。")).size(12.0).color(INK_MUTED));
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("home_gmcm_cfg_v")
                    .max_height(scroll_h)
                    .auto_shrink([false, false])
                    .show(&mut c, |ui| {
                        let avail_w = (ui.available_width() - 8.0).max(160.0);
                        let cols = ((avail_w / 195.0).floor() as usize).clamp(1, 4);
                        let col_gap = 6.0;
                        let card_w = ((avail_w - col_gap * (cols as f32 - 1.0)) / cols as f32).floor();
                        for chunk in cfg.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = col_gap;
                                for (dir, name) in chunk {
                                    let (cr, resp) = ui.allocate_exact_size(Vec2::new(card_w, 34.0), Sense::click());
                                    let resp = resp.on_hover_cursor(CursorIcon::PointingHand);
                                    let hov = resp.hovered();
                                    let cb = cell_bg(ui.painter(), cr, if hov { HONEY_SOFT } else { CREAM_CARD }, hov);
                                    let max_c = ((cb.width() - 28.0) / 9.5).max(5.0) as usize;
                                    text(ui.painter(), Pos2::new(cb.left() + 8.0, cb.center().y), Align2::LEFT_CENTER, &crate::theme::truncate_ellipsis(name, max_c), 12.5, INK_PRIMARY, true, None);
                                    text(ui.painter(), Pos2::new(cb.right() - 10.0, cb.center().y), Align2::RIGHT_CENTER, "›", 14.0, if hov { GOLD_LO } else { INK_MUTED }, true, None);
                                    if resp.clicked() {
                                        act.cfg_dir = Some(dir.clone());
                                    }
                                }
                            });
                            ui.add_space(5.0);
                        }
                    });
            }
        } else {
            c.label(RichText::new(i18n::localize_str("游戏加载完成后，接入祝尼魔设置中心或含 config.json 的 Mod 会出现在这里。")).size(12.0).color(INK_MUTED));
        }
    }

    // ------------------------------------------------------------------------
    // Terminal drawer (full width under the board)
    // ------------------------------------------------------------------------
}

/// Deferred actions collected while painting tiles (applied after the board is drawn).
#[derive(Default)]
struct HomeActions {
    go: Option<ActiveView>,
    open_bisect: bool,
    open_right_now_tab: Option<usize>,
    open_palette: bool,
    gmcm: Option<(String, String)>,
    cfg_dir: Option<String>,
    fix_all: bool,
    fix_idx: Option<usize>,
    dismiss: Vec<usize>,
    dismiss_all: bool,
}

/// Group card shell with a small title row; returns the content area for its cells.
pub(super) fn group_card(p: &egui::Painter, rect: Rect, icon: PixelIcon, title: &str, right: &str) -> Rect {
    let body = tile_bg(p, rect, PARCHMENT_BG, false, false);
    paint_pixel_icon_at(p, icon, Pos2::new(body.left() + 10.0, body.top() + 7.0), 1.7);
    text(p, Pos2::new(body.left() + 32.0, body.top() + 16.0), Align2::LEFT_CENTER, &i18n::localize_str(title), 13.5, INK_PRIMARY, true, None);
    if !right.is_empty() {
        text(p, Pos2::new(body.right() - 12.0, body.top() + 16.0), Align2::RIGHT_CENTER, right, 11.5, INK_MUTED, false, None);
    }
    Rect::from_min_max(Pos2::new(body.left() + 7.0, body.top() + 29.0), Pos2::new(body.right() - 7.0, body.bottom() - 7.0))
}

/// Inset cell inside a group card.
pub(super) fn cell_bg(p: &egui::Painter, r: Rect, fill: Color32, hovered: bool) -> Rect {
    let body = if hovered { r.translate(Vec2::new(0.0, -1.0)) } else { r };
    let mut sh = PixelShapes::new();
    let outline = if hovered { GOLD_LO } else { mix(fill, WOOD_OUTLINE, 0.45) };
    slot_frame(&mut sh, body, if hovered { mix(fill, Color32::WHITE, 0.35) } else { fill }, outline, 1.5);
    sh.paint(p);
    body
}

/// Splits `r` into `n` equal columns (the last one absorbs rounding) separated by `gap`.
pub(super) fn split_cols(r: Rect, n: usize, gap: f32) -> Vec<Rect> {
    let w = ((r.width() - gap * (n as f32 - 1.0)) / n as f32).floor();
    (0..n)
        .map(|k| {
            let x = r.left() + k as f32 * (w + gap);
            let right = if k + 1 == n { r.right() } else { x + w };
            Rect::from_min_max(Pos2::new(x, r.top()), Pos2::new(right, r.bottom()))
        })
        .collect()
}

pub(super) fn split_rows(r: Rect, n: usize, gap: f32) -> Vec<Rect> {
    let h = ((r.height() - gap * (n as f32 - 1.0)) / n as f32).floor();
    (0..n)
        .map(|k| {
            let y = r.top() + k as f32 * (h + gap);
            let bottom = if k + 1 == n { r.bottom() } else { y + h };
            Rect::from_min_max(Pos2::new(r.left(), y), Pos2::new(r.right(), bottom))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::pack;

    #[test]
    fn scrolled_tile_clips_header_and_nested_mod_buttons_to_the_board() {
        use super::{pixel_chip_button, running_tile_ui, PixelBtnStyle};
        use egui::{pos2, vec2, Rect, ScrollArea, Sense};

        egui::__run_test_ui(|ui| {
            // A scrolled GMCM tile: header offscreen, first row partly visible.
            let viewport = Rect::from_min_max(pos2(12.0, 80.0), pos2(410.0, 145.0));
            ui.shrink_clip_rect(viewport);
            let body = Rect::from_min_size(pos2(20.0, 16.0), vec2(400.0, 230.0));
            let mut child = running_tile_ui(ui, body);
            assert_eq!(child.clip_rect(), viewport.intersect(body.shrink(2.0)));
            let refresh = pixel_chip_button(&mut child, "Refresh", PixelBtnStyle::Parchment);
            assert!(!refresh.interact_rect.is_positive());

            ScrollArea::vertical().max_height(150.0).show(&mut child, |ui| {
                assert!(viewport.contains_rect(ui.painter().clip_rect()));
                let mut rows = Vec::new();
                for _ in 0..4 {
                    let (_, response) = ui.allocate_exact_size(vec2(160.0, 40.0), Sense::click());
                    rows.push(response);
                }
                assert!(rows[0].rect.top() < viewport.top());
                assert_eq!(rows[0].interact_rect.top(), viewport.top());
                assert!(rows[0].interact_rect.is_positive());
                assert_eq!(rows[1].interact_rect, rows[1].rect);
                assert!(!rows[3].interact_rect.is_positive());
            });
        });
    }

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

#[cfg(test)]
mod digest_tests {
    use super::DigestPager;
    use egui::{vec2, Context, Event, Modifiers, MouseWheelUnit, Pos2, RawInput, Rect, Vec2};

    /// Run the actual egui wheel conversion and parent ScrollArea, including
    /// frame-to-frame smoothing. A page turn should never scroll both.
    fn frame(
        ctx: &Context,
        pager: &mut DigestPager,
        time: f32,
        pointer: Pos2,
        delta: Vec2,
        modifiers: Modifiers,
        enabled: bool,
    ) -> f32 {
        let mut events = vec![Event::PointerMoved(pointer)];
        if delta != Vec2::ZERO {
            events.push(Event::MouseWheel { unit: MouseWheelUnit::Point, delta, modifiers });
        }
        let mut offset = 0.0;
        let _ = ctx.run(RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
            time: Some(time.into()), events, modifiers, ..Default::default()
        }, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                offset = egui::ScrollArea::vertical().show(ui, |ui| {
                    let tile = Rect::from_min_size(ui.min_rect().min, vec2(240.0, 112.0));
                    ui.add_enabled_ui(enabled, |ui| {
                        pager.update(ui, ui.rect_contains_pointer(tile), time);
                    });
                    ui.set_min_size(vec2(375.0, 700.0));
                }).state.offset.y;
            });
        });
        offset
    }

    #[test]
    fn digest_wheel_cycles_both_ways_without_scrolling_home() {
        let ctx = Context::default();
        let mut pager = DigestPager::default();
        let inside = Pos2::new(80.0, 50.0);
        let mut turn = |time, delta, page| {
            assert_eq!(frame(&ctx, &mut pager, time, inside, delta, Modifiers::NONE, true), 0.0);
            assert_eq!(pager.page, page);
        };
        turn(0.0, Vec2::ZERO, 0);
        turn(0.1, vec2(0.0, -40.0), 1);
        turn(0.12, Vec2::ZERO, 1);
        turn(0.14, vec2(40.0, 1.0), 0);
        turn(0.4, vec2(0.0, 40.0), 2);
        turn(0.65, vec2(-40.0, 0.0), 0);
        for n in 1..=12 {
            turn(1.0 + n as f32 * 0.016, vec2(-4.0, 0.0), usize::from(n >= 3));
        }
        // Hover keeps the manual selection; leaving resumes timed rotation.
        turn(6.0, Vec2::ZERO, 1);
        frame(&ctx, &mut pager, 11.0, Pos2::new(320.0, 50.0), Vec2::ZERO, Modifiers::NONE, true);
        assert_eq!(pager.page, 2);
    }

    #[test]
    fn digest_does_not_intercept_scroll_outside_or_during_layout_edit_and_zoom() {
        for (x, enabled, modifiers) in [
            (320.0, true, Modifiers::NONE),
            (80.0, false, Modifiers::NONE),
            (80.0, true, Modifiers::CTRL),
            (80.0, true, Modifiers::COMMAND),
        ] {
            let ctx = Context::default();
            let mut pager = DigestPager::default();
            let pos = Pos2::new(x, 50.0);
            frame(&ctx, &mut pager, 0.0, pos, Vec2::ZERO, modifiers, enabled);
            let offset = frame(&ctx, &mut pager, 0.1, pos, vec2(0.0, -40.0), modifiers, enabled);
            assert_eq!(pager.page, 0);
            if modifiers == Modifiers::NONE {
                assert!(offset > 0.0);
            }
        }
    }
}

#[cfg(test)]
mod home_drag_tests {
    use super::*;
    use crate::config::HomeTileConfig;

    struct Editor {
        ctx: egui::Context,
        layout: Vec<HomeTileConfig>,
        drag: Option<HomeDrag>,
        commits: usize,
    }

    struct EditFrame {
        plan: HomeDragFrame,
        baseline: Vec<(Tile, Rect)>,
        preview: Vec<(Tile, Rect)>,
    }

    impl Editor {
        fn new() -> Self {
            let item = |id: &str, enabled, span_w, span_h| HomeTileConfig {
                id: id.to_owned(),
                enabled,
                span_w,
                span_h,
            };
            Self {
                ctx: egui::Context::default(),
                layout: vec![
                    item("hero", true, 2, 1),
                    item("terminal", false, 1, 1),
                    item("rest", true, 1, 1),
                    item("digest", true, 1, 2),
                ],
                drag: None,
                commits: 0,
            }
        }

        fn frame(&mut self, events: Vec<egui::Event>, width: f32, focused: bool) -> EditFrame {
            let ctx = self.ctx.clone();
            let screen = Rect::from_min_size(Pos2::ZERO, Vec2::new(width + 100.0, 480.0));
            let mut result = None;
            let _ = ctx.run(egui::RawInput {
                screen_rect: Some(screen), events, focused, ..Default::default()
            }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let mut tiles: Vec<_> = self.layout.iter().filter(|item| item.enabled).map(|item| {
                        let tile = match item.id.as_str() {
                            "hero" => Tile::Hero,
                            "rest" => Tile::Rest,
                            "digest" => Tile::Digest,
                            _ => unreachable!(),
                        };
                        (tile, item.span_w, item.span_h, false)
                    }).collect();
                    let spans: Vec<_> = tiles.iter().map(|tile| (tile.1, tile.2)).collect();
                    let (positions, rows) = pack(COLS, &spans);
                    let row_h = 120.0;
                    let col_w = ((width - GAP * (COLS as f32 - 1.0)) / COLS as f32).floor();
                    let (area, _) = ui.allocate_exact_size(Vec2::new(width, grid_height(rows, row_h)), Sense::hover());
                    let grid = HomeGrid { area, col_w, row_h };
                    let baseline = grid.slots(&tiles, &positions);
                    let plan = update_home_drag(&mut self.drag, ui, area, &baseline, true);
                    let preview = grid.apply_draft(&mut tiles, plan).map(|(slots, _)| slots)
                        .unwrap_or_else(|| baseline.clone());
                    // Real egui primary drag widgets, using the same capture
                    // predicate and original press position as the home board.
                    for &(tile, rect) in &preview {
                        let response = ui.interact(rect, Id::new(("home_tile_drag", tile.id())), Sense::drag());
                        if self.drag.is_none() && response.drag_started_by(egui::PointerButton::Primary) {
                            if let Some(pos) = ui.input(|input| input.pointer.press_origin()) {
                                self.drag = Some(HomeDrag::new(tile, rect, pos));
                            }
                        }
                    }
                    if let Some((source, target)) = plan.commit() {
                        self.commits += usize::from(commit_home_swap(&mut self.layout, source, target));
                    }
                    result = Some(EditFrame { plan, baseline, preview });
                });
            });
            result.unwrap()
        }
    }

    fn pointer(pos: Pos2, button: egui::PointerButton, pressed: bool) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton { pos, button, pressed, modifiers: egui::Modifiers::NONE },
        ]
    }

    fn rect(slots: &[(Tile, Rect)], tile: Tile) -> Rect {
        slots.iter().find(|entry| entry.0 == tile).unwrap().1
    }

    #[test]
    fn mouse_moves_live_card_and_displaces_neighbor_before_one_release_commit() {
        let mut app = Editor::new();
        let initial = app.frame(vec![], 510.0, true);
        let hero = rect(&initial.baseline, Tile::Hero);
        let grab = hero.min + Vec2::new(44.0, 30.0);
        let target = rect(&initial.baseline, Tile::Rest).center();
        app.frame(pointer(grab, egui::PointerButton::Primary, true), 510.0, true);
        assert!(app.drag.is_some(), "the actual egui card captures the press");

        let draft = app.frame(vec![egui::Event::PointerMoved(target)], 510.0, true);
        let (tile, floating) = draft.plan.floating().expect("card lifted before release");
        assert_eq!(tile, Tile::Hero);
        assert!((floating.min.distance(target - Vec2::new(44.0, 30.0))) < 0.1);
        assert_eq!(draft.plan.draft_swap(), Some((Tile::Hero, Tile::Rest)));
        assert_eq!(rect(&draft.preview, Tile::Rest).min, hero.min, "neighbor reflows immediately");
        assert_eq!(app.commits, 0);
        assert_eq!(app.layout[0].id, "hero");
        assert_eq!(app.layout[1].id, "terminal");
        assert!(!app.layout[1].enabled);

        // Reflow doesn't change hit testing: the original target still wins.
        let stayed = app.frame(vec![egui::Event::PointerMoved(target)], 510.0, true);
        assert_eq!(stayed.plan.draft_swap(), Some((Tile::Hero, Tile::Rest)));
        let dropped = app.frame(pointer(target, egui::PointerButton::Primary, false), 510.0, true);
        assert_eq!(dropped.plan.commit(), Some((Tile::Hero, Tile::Rest)));
        assert!(dropped.plan.floating().is_none());
        assert_eq!(app.layout.iter().map(|item| item.id.as_str()).collect::<Vec<_>>(),
            ["rest", "terminal", "hero", "digest"]);
        assert_eq!(app.layout[2].span_w, 2);
        assert_eq!(app.commits, 1);
        assert!(app.drag.is_none());
        app.frame(vec![], 510.0, true);
        assert_eq!(app.commits, 1);
    }

    #[test]
    fn escape_focus_loss_and_drop_outside_never_save_a_draft() {
        for exit in ["escape", "focus", "outside"] {
            let mut app = Editor::new();
            let initial = app.frame(vec![], 510.0, true);
            let grab = rect(&initial.baseline, Tile::Hero).center();
            let target = rect(&initial.baseline, Tile::Rest).center();
            app.frame(pointer(grab, egui::PointerButton::Primary, true), 510.0, true);
            app.frame(vec![egui::Event::PointerMoved(target)], 510.0, true);
            match exit {
                "escape" => {
                    let key = egui::Event::Key {
                        key: Key::Escape, physical_key: None, pressed: true, repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    };
                    let cancelled = app.frame(vec![key], 510.0, true);
                    assert_eq!(cancelled.plan, HomeDragFrame::Idle);
                    assert_eq!(cancelled.preview, initial.baseline);
                    app.frame(pointer(target, egui::PointerButton::Primary, false), 510.0, true);
                }
                "focus" => {
                    assert_eq!(app.frame(vec![], 510.0, false).plan, HomeDragFrame::Idle);
                }
                _ => {
                    let outside = Pos2::new(550.0, 400.0);
                    assert_eq!(app.frame(pointer(outside, egui::PointerButton::Primary, false), 510.0, true).plan,
                        HomeDragFrame::Idle);
                }
            }
            assert_eq!(app.commits, 0, "{exit}");
            assert_eq!(app.layout[0].id, "hero");
            assert!(app.drag.is_none());
        }
    }

    #[test]
    fn grabbing_point_tracks_window_resize_and_right_button_cannot_commit() {
        let mut app = Editor::new();
        let initial = app.frame(vec![], 610.0, true);
        let hero = rect(&initial.baseline, Tile::Hero);
        let grab = hero.min + Vec2::new(hero.width() * 0.75, hero.height() * 0.25);
        app.frame(pointer(grab, egui::PointerButton::Secondary, true), 610.0, true);
        assert!(app.drag.is_none());
        app.frame(pointer(grab, egui::PointerButton::Secondary, false), 610.0, true);
        app.frame(pointer(grab, egui::PointerButton::Primary, true), 610.0, true);
        let cursor = Pos2::new(290.0, 90.0);
        let resized = app.frame(vec![egui::Event::PointerMoved(cursor)], 420.0, true);
        let (_, floating) = resized.plan.floating().unwrap();
        assert_eq!(floating.width(), rect(&resized.baseline, Tile::Hero).width());
        let still_on_cursor = floating.min + Vec2::new(floating.width() * 0.75, floating.height() * 0.25);
        assert!(still_on_cursor.distance(cursor) < 0.1);
        app.frame(pointer(cursor, egui::PointerButton::Secondary, true), 420.0, true);
        let released_secondary = app.frame(pointer(cursor, egui::PointerButton::Secondary, false), 420.0, true);
        assert!(released_secondary.plan.floating().is_some());
        assert_eq!(app.commits, 0);
    }
    #[test]
    fn home_editor_paints_the_real_floating_card_before_releasing() {
        fn edit_label_pos(shape: &egui::Shape, label: &str) -> Option<Pos2> {
            match shape {
                egui::Shape::Text(text) if text.galley.text() == label => Some(text.pos),
                egui::Shape::Vec(shapes) => shapes.iter().find_map(|shape| edit_label_pos(shape, label)),
                _ => None,
            }
        }

        fn floating_outline(shape: &egui::Shape) -> Option<Rect> {
            match shape {
                egui::Shape::Rect(rect) if rect.stroke.color == GOLD_COIN
                    && (rect.stroke.width - 2.5).abs() < 0.01 => Some(rect.rect),
                egui::Shape::Vec(shapes) => shapes.iter().find_map(floating_outline),
                _ => None,
            }
        }

        let ctx = egui::Context::default();
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(ctx.clone()));
        i18n::set_active_lang(i18n::AppLang::En);
        app.config.home_layout = crate::config::default_home_layout();
        app.home_edit_mode = true;
        let original = serde_json::to_value(&app.config.home_layout).unwrap();
        let board = Rect::from_min_size(Pos2::ZERO, Vec2::new(950.0, 700.0));
        let mut draw = |events| {
            ctx.run(egui::RawInput { screen_rect: Some(board), focused: true, events, ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.render_home_bento_view(ui));
            })
        };
        let first = draw(vec![]);
        let title = format!("⠿ {}", home_tile_label(Tile::Hero.id()));
        let label = first.shapes.iter().find_map(|shape| edit_label_pos(&shape.shape, &title)).expect("edit tile title");
        let grab = label + Vec2::new(30.0, 32.0);
        draw(pointer(grab, egui::PointerButton::Primary, true));
        let still_held = draw(vec![]);
        let raised = still_held.shapes.iter().find_map(|shape| floating_outline(&shape.shape)).expect("raised live card");
        let movement = Vec2::new(100.0, 22.0);
        let moved = draw(vec![egui::Event::PointerMoved(grab + movement)]);
        let followed = moved.shapes.iter().find_map(|shape| floating_outline(&shape.shape)).expect("floating outline while mouse held");
        assert!((followed.min - raised.min - movement).length() < 0.1, "the rendered outline must move with the cursor");
        assert_eq!(raised.size(), followed.size());

        let escape = egui::Event::Key {
            key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE,
        };
        let cancelled = draw(vec![escape]);
        assert!(cancelled.shapes.iter().all(|shape| floating_outline(&shape.shape).is_none()));
        draw(pointer(grab + movement, egui::PointerButton::Primary, false));
        assert_eq!(serde_json::to_value(&app.config.home_layout).unwrap(), original);
    }

}
