//! Classic home: a stable row of destinations, then a contextual shortcut.
//! Controls have separate hit targets. In particular, browsing backups must
//! never start one, and changing game state must not retarget an in-flight click.
use super::*;
use crate::i18n::localize_str;
use egui::{pos2, vec2, Painter, Response, Ui};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Shortcut {
    Mods,
    Farm,
    CoOp,
    Photos,
    Backups,
    BackupNow,
    Keys,
    Editor,
    Tools,
    Checkup,
    Fish,
    Shopping,
    Bisect,
    Search,
    Hide,
}

use Shortcut::*;

const DESTINATIONS: [Shortcut; 3] = [Mods, Farm, CoOp];
const SHELF: [Shortcut; 3] = [Photos, Backups, BackupNow];
const SCENARIOS: [Shortcut; 4] = [Checkup, Fish, Shopping, Bisect];
const GAP: f32 = 6.0;

impl Shortcut {
    fn label(self) -> &'static str {
        match self {
            Mods => "MOD 库",
            Farm => "农场看板",
            CoOp => "联机",
            Photos => "Live Photo",
            Backups => "查看备份",
            BackupNow => "备份全部存档",
            Keys => "快捷键热力图",
            Editor => "上帝编辑",
            Tools => "排障工具",
            Checkup => "存档体检",
            Fish => "此刻可钓与作物",
            Shopping => "献祭与购物清单",
            Bisect => "闪退二分排查",
            Search if cfg!(target_os = "macos") => "快捷搜索 (⌘K)",
            Search => "快捷搜索 (Ctrl+K)",
            Hide => "隐藏场景快捷入口（可在布局编辑模式恢复）",
        }
    }

    fn icon(self) -> PixelIcon {
        match self {
            Mods => PixelIcon::Chest,
            Farm => PixelIcon::Calendar,
            CoOp => PixelIcon::Coop,
            Backups => PixelIcon::Scroll,
            BackupNow => PixelIcon::SaveBox,
            Photos => PixelIcon::Camera,
            Checkup => PixelIcon::Heart,
            Fish => PixelIcon::Parsnip,
            Bisect | Tools => PixelIcon::Alert,
            Search => PixelIcon::Search,
            Keys => PixelIcon::Keyboard,
            Editor => PixelIcon::Coin,
            Shopping | Hide => PixelIcon::Tag,
        }
    }

    fn invoke(self, app: &mut JunimoApp, act: &mut HomeActions) {
        match self {
            Mods => act.go = Some(ActiveView::Mods),
            Farm => act.go = Some(ActiveView::Dashboard),
            CoOp => act.go = Some(ActiveView::P2p),
            Photos => act.go = Some(ActiveView::LivePhoto),
            Backups => act.go = Some(ActiveView::Backup),
            BackupNow => app.run_save_backup("首页备份"),
            Keys => act.go = Some(ActiveView::Keybinds),
            Editor if app.config.god_mode_enabled => act.go = Some(ActiveView::Editor),
            Editor => (),
            Tools => act.go = Some(ActiveView::Tools),
            Checkup => act.go = Some(ActiveView::Checkup),
            Fish => act.open_right_now_tab = Some(0),
            Shopping => act.open_right_now_tab = Some(2),
            Bisect => act.open_bisect = true,
            Search => act.open_palette = true,
            Hide => {
                app.config.show_home_scenario_shortcuts = false;
                app.config.save();
            }
        }
    }
}

fn suggested(testing: bool, live_save: bool) -> Shortcut {
    if testing {
        Bisect
    } else if live_save {
        Fish
    } else {
        Checkup
    }
}

fn photo_phase(phase: &str) -> Option<&'static str> {
    match phase {
        "countdown" => Some("倒计时"),
        "recording" => Some("录制中"),
        "saving" => Some("保存中"),
        _ => None,
    }
}

fn measure(p: &Painter, label: &str, size: f32) -> f32 {
    p.layout_no_wrap(label.to_owned(), FontId::proportional(size), INK_PRIMARY)
        .size()
        .x
        .ceil()
}

// Measure the actual glyphs, not a guess based on character count. A long
// translation can lose its tail, but never paint over a neighbouring control.
fn caption(p: &Painter, r: Rect, label: &str, size: f32, color: Color32, bold: bool) {
    if r.width() < 5.0 || r.height() < 5.0 {
        return;
    }
    let mut job = egui::text::LayoutJob::simple_singleline(label.to_owned(), FontId::proportional(size), color);
    job.wrap.max_width = (r.width() - 1.0).max(1.0);
    job.wrap.max_rows = if r.height() >= 34.0 && size <= 12.5 { 2 } else { 1 };
    job.halign = egui::Align::Center;
    job.wrap.break_anywhere = job.wrap.max_rows == 1;
    let galley = p.layout_job(job);
    let origin = pos2(r.center().x, r.center().y - galley.size().y * 0.5);
    let p = p.with_clip_rect(r);
    if bold {
        p.galley(origin + vec2(0.8, 0.0), galley.clone(), color);
    }
    p.galley(origin, galley, color);
}

fn control(ui: &mut Ui, rect: Rect, id: Id, label: &str) -> Response {
    let response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    response
}

fn highlight(p: &Painter, response: &Response, fill: Option<Color32>) {
    let hot = response.hovered() || response.has_focus();
    if hot || fill.is_some() {
        let mut sh = PixelShapes::new();
        let base = fill.unwrap_or(PARCHMENT_CARD);
        let color = if response.is_pointer_button_down_on() {
            PARCHMENT_DIM
        } else if hot {
            HONEY_SOFT
        } else {
            base
        };
        pixel_box(
            &mut sh,
            response.rect,
            color,
            if hot { WOOD_MID } else { mix(color, WOOD_MID, 0.5) },
            1.5,
            2.0,
        );
        sh.paint(p);
    }
}

fn inline(ui: &mut Ui, rect: Rect, action: Shortcut, label: &str, tip: &str, fill: Option<Color32>) -> Response {
    let response = control(ui, rect, Id::new(("home_shortcut", action)), label);
    let p = ui.painter().with_clip_rect(rect);
    highlight(&p, &response, fill);
    let w = measure(&p, label, 14.0);
    let center = rect.center();
    let show_icon = w + 35.0 <= rect.width() || rect.width() < 52.0;
    let text = if show_icon {
        let x = if rect.width() < 52.0 {
            center.x - 8.0
        } else {
            center.x - (w + 22.0) * 0.5
        };
        paint_pixel_icon_at(&p, action.icon(), pos2(x.round(), center.y.round() - 8.0), 1.6);
        Rect::from_min_max(pos2(x + 22.0, rect.top()), pos2(x + 24.0 + w, rect.bottom()))
    } else {
        rect.shrink2(vec2(4.0, 0.0))
    };
    if rect.width() >= 52.0 {
        caption(
            &p,
            text,
            label,
            if text.width() < w { 12.5 } else { 14.0 },
            INK_PRIMARY,
            fill.is_some(),
        );
    }
    response.on_hover_text(tip)
}

fn more(
    ui: &mut Ui,
    rect: Rect,
    group: &'static str,
    entries: impl Iterator<Item = Shortcut>,
) -> Option<Shortcut> {
    let label = localize_str(group);
    let id = Id::new(("home_more", group));
    let trigger = control(ui, rect, id, &label);
    let p = ui.painter().with_clip_rect(rect);
    highlight(&p, &trigger, None);
    let show_label = rect.width() >= measure(&p, &label, 13.0) + 24.0;
    let center = rect.center();
    let mut sh = PixelShapes::new();
    if show_label {
        caption(
            &p,
            Rect::from_min_max(rect.min, rect.max - vec2(14.0, 0.0)),
            &label,
            13.0,
            INK_MUTED,
            true,
        );
        for i in 0..3 {
            let d = 2.0 * i as f32;
            sh.xywh(
                rect.right() - 15.0 + d,
                center.y - 3.0 + d,
                10.0 - 2.0 * d,
                2.0,
                INK_MUTED,
            );
        }
    } else {
        for dx in [-8.0, -2.0, 4.0] {
            sh.xywh(center.x + dx, center.y - 2.0, 4.0, 4.0, INK_MUTED);
        }
    }
    sh.paint(&p);
    let popup = id.with("popup");
    if !ui.is_enabled() || (!trigger.clicked() && !ui.memory(|m| m.is_popup_open(popup))) {
        if !show_label {
            trigger.on_hover_text(label);
        }
        return None;
    }
    let rows = entries
        .map(|action| {
            let mut row = classic_menu::Entry::new(action, localize_str(action.label()).into_owned());
            row.divider = matches!(action, Hide | BackupNow);
            row
        })
        .collect::<Vec<_>>();
    classic_menu::show(ui, popup, &trigger, &rows)
}

// A tiny inventory shelf, garden bed and pair of travelling stars. These
// accents are decorative: only the explicit status line uses live state.
fn vignette(p: &Painter, bounds: Rect, action: Shortcut, hot: bool) {
    let c = bounds.center();
    let px = (bounds.height() / 13.0)
        .min(bounds.width() / 23.0)
        .floor()
        .clamp(1.5, 5.0);
    let origin = pos2((c.x - 5.0 * px).round(), (c.y - 5.0 * px).round());
    let accent = match action {
        Mods => GOLD_LO,
        Farm => JUNIMO_LO,
        _ => COOP_BLUE,
    };
    let mut sh = PixelShapes::new();
    let x = origin.x;
    let y = origin.y + 9.0 * px;
    let shadow = mix(PARCHMENT_CARD, accent, 0.30);
    sh.xywh(x - px, y, 12.0 * px, px, shadow);
    sh.xywh(x, y + px, 10.0 * px, px, shadow);
    sh.paint(p);
    let lift = if hot { -px } else { 0.0 };
    let hero = origin + vec2(0.0, lift);
    paint_pixel_icon_at(p, action.icon(), hero, px);
    if bounds.width() >= 22.0 * px {
        let (a, b) = match action {
            Mods => (PixelIcon::Sparkle, PixelIcon::Gear),
            Farm => (PixelIcon::Parsnip, PixelIcon::Pumpkin),
            _ => (PixelIcon::Sparkle, PixelIcon::Sparkle),
        };
        paint_pixel_icon_at(
            p,
            a,
            origin + vec2(-5.0 * px, if action == Farm { 5.0 * px } else { px }),
            px * 0.40,
        );
        paint_pixel_icon_at(
            p,
            b,
            origin + vec2(10.5 * px, if action == CoOp { 4.0 * px } else { 4.5 * px }),
            px * 0.50,
        );
    }
}

fn destination(
    app: &JunimoApp,
    ui: &mut Ui,
    rect: Rect,
    action: Shortcut,
    status: Option<&str>,
    time: f32,
) -> bool {
    let label = localize_str(action.label());
    let tip = status.map_or_else(|| label.to_string(), |s| format!("{label} · {s}"));
    let response = control(ui, rect, Id::new(("home_shortcut", action)), &tip).on_hover_ui(|ui| {
        ui.label(tip);
        // Detailed counts are still available on demand, without traversing
        // every installed mod on every frame of the resting home screen.
        match action {
            Mods => {
                let mut total = 0;
                let mut enabled = 0;
                let mut updates = 0;
                for item in app.mods.iter().filter(|m| !is_smapi_builtin_mod(m)) {
                    updates += usize::from(app.available_updates.contains_key(&item.dir_name));
                    if item.category != ModCategory::Framework {
                        total += 1;
                        enabled += usize::from(item.enabled);
                    }
                }
                if total > 0 {
                    ui.label(format!("{enabled}/{total} {}", localize_str("已启用")));
                }
                if updates > 0 {
                    ui.label(format!("{updates} {}", localize_str("可更新")));
                }
            }
            Farm if status.is_none() => {
                if let Some(report) = &app.checkup_report {
                    ui.label(format!("{:.0}% {}", report.perfection_pct, localize_str("完美度")));
                }
            }
            _ => {}
        }
    });
    let hot = response.hovered() || response.has_focus();
    let accent = match action {
        Mods => GOLD_COIN,
        Farm => JUNIMO_GREEN,
        _ => COOP_BLUE,
    };
    let body = cell_bg(ui.painter(), rect, mix(PARCHMENT_CARD, accent, 0.08), hot);
    let p = ui.painter().with_clip_rect(body.shrink(2.0));
    let inside = body.shrink(6.0);
    let stacked = inside.height() >= 74.0;
    let font = if inside.width() > 126.0 && stacked { 16.0 } else { 13.5 };
    let has_status = status.is_some() && inside.height() >= if stacked { 94.0 } else { 38.0 };
    // All three destinations keep the same baseline. A status may
    // appear or disappear while the game is running; never reflow an icon.
    let mut title = inside;
    let status_y = if stacked && inside.height() >= 94.0 {
        inside.center().y + (inside.height() * 0.32).min(48.0)
    } else if has_status {
        inside.bottom() - 17.0
    } else {
        inside.bottom()
    };
    title.max.y = status_y;
    if stacked {
        let sprite = Rect::from_min_max(title.min, title.max - vec2(0.0, 23.0));
        let sprite = Rect::from_min_max(
            pos2(sprite.left(), (sprite.bottom() - 74.0).max(sprite.top())),
            sprite.max,
        );
        vignette(&p, sprite, action, hot);
        title.min.y = sprite.bottom();
        if hot {
            hover_arrow(&p, body, WOOD_MID, time);
        }
    } else if inside.width() >= 21.0 + measure(&p, &label, font) {
        paint_pixel_icon_at(&p, action.icon(), pos2(inside.left(), title.center().y - 9.0), 1.8);
        title.min.x += 21.0;
    }
    if let Some(status) = status {
        if has_status {
            caption(
                &p,
                Rect::from_min_max(
                    pos2(inside.left(), title.bottom()),
                    pos2(inside.right(), title.bottom() + 17.0),
                ),
                status,
                12.0,
                if action == Mods { BERRY_LO } else { JUNIMO_LO },
                false,
            );
        } else {
            paint_pixel_icon_at(&p, PixelIcon::Sparkle, body.min + vec2(4.0, 3.0), 1.0);
        }
    }
    caption(&p, title, &label, font, INK_PRIMARY, true);
    response.clicked()
}

impl JunimoApp {
    pub(super) fn tile_features(&mut self, ui: &mut Ui, r: Rect, time: f32, act: &mut HomeActions) {
        let mut area = r;
        // The surrounding grid may be wider than a small viewport; keep
        // these controls inside the visible edge without changing grid packing.
        if ui.is_enabled() {
            area.max.x = area.right().min(ui.clip_rect().right());
        }
        if area.width() < 44.0 {
            return;
        }
        let inside = tile_bg(ui.painter(), area, PARCHMENT_BG, false, false).shrink(8.0);
        let wide = inside.width() >= 310.0;
        let shelf = wide && inside.height() >= 140.0;
        // The layout editor already paints the drag handle, size picker,
        // hide button and resize grip. Never stack active controls underneath.
        if ui.is_enabled() {
            let header = Rect::from_min_size(inside.min, vec2(inside.width(), 28.0));
            let more_w = (measure(ui.painter(), &localize_str("其他工具"), 13.0) + 28.0).min(header.width());
            let more_w = if header.width() < more_w + 105.0 {
                header.width().min(34.0)
            } else {
                more_w
            };
            let menu = Rect::from_min_max(pos2(header.right() - more_w, header.top()), header.max);
            let title = localize_str("常用功能");
            let title_w = (menu.left() - header.left() - 4.0).max(0.0);
            let icon = title_w >= measure(ui.painter(), &title, 14.0) + 26.0;
            if icon {
                paint_pixel_icon_at(ui.painter(), PixelIcon::Stardrop, header.min + vec2(3.0, 5.0), 1.8);
            }
            let start = header.left() + if icon { 26.0 } else { 0.0 };
            let end = (start + measure(ui.painter(), &title, 14.0) + 2.0).min(menu.left() - 2.0);
            caption(
                ui.painter(),
                Rect::from_min_max(pos2(start, header.top()), pos2(end, header.bottom())),
                &title,
                14.0,
                INK_PRIMARY,
                true,
            );
            let overflow = [Keys, Tools, Editor, Photos, Backups, BackupNow]
                .into_iter()
                .filter(|s| (*s != Editor || self.config.god_mode_enabled) && (!shelf || !SHELF.contains(s)));
            if let Some(choice) = more(ui, menu, "其他工具", overflow) {
                choice.invoke(self, act);
            }
        }

        let mut main = Rect::from_min_max(inside.min + vec2(0.0, 33.0), inside.max);
        if shelf {
            main.max.y -= 44.0;
        }
        let slots = if wide || main.height() < 102.0 {
            split_cols(main, 3, GAP)
        } else {
            split_rows(main, 3, GAP)
        };
        let updates = !self.available_updates.is_empty()
            && self
                .mods
                .iter()
                .any(|m| !is_smapi_builtin_mod(m) && self.available_updates.contains_key(&m.dir_name));
        let flags = [
            updates.then_some("有新版本"),
            self.companion.is_live_save_loaded().then_some("实时数据"),
            self.p2p_connected_hint.is_some().then_some("已连通"),
        ];
        for ((action, rect), flag) in DESTINATIONS.into_iter().zip(slots).zip(flags) {
            if destination(self, ui, rect, action, flag.map(localize_str).as_deref(), time) {
                action.invoke(self, act);
            }
        }

        if shelf {
            let mut row = Rect::from_min_max(pos2(inside.left(), main.bottom() + GAP), inside.max);
            if !ui.is_enabled() {
                row.max.x -= 22.0;
            }
            let mut slots = split_cols(row, 3, GAP);
            if row.width() < 470.0 {
                slots[1].max.x -= 10.0;
                slots[2].min.x -= 10.0;
            }
            for (action, rect) in SHELF.into_iter().zip(slots) {
                let mut label = localize_str(action.label()).into_owned();
                if action == Photos {
                    if let Some(phase) = photo_phase(&self.live_photo_status.phase) {
                        label.push_str(&format!(" · {}", localize_str(phase)));
                    }
                }
                let tip = match action {
                    Backups => format!(
                        "{label} · {} {}\n{} · {} {}",
                        self.backups.len(),
                        localize_str("份快照"),
                        self.config.backup.tier.label(),
                        localize_str("存档共"),
                        format_bytes(self.saves_size_bytes)
                    ),
                    BackupNow => localize_str("立即备份全部存档").into_owned(),
                    _ => label.clone(),
                };
                if inline(
                    ui,
                    rect,
                    action,
                    &label,
                    &tip,
                    (action == BackupNow).then_some(PARCHMENT_CARD),
                )
                .clicked()
                {
                    action.invoke(self, act);
                }
            }
        }
    }

    pub(super) fn home_scenario_shortcuts_bar(&mut self, ui: &mut Ui, act: &mut HomeActions, editing: bool) {
        if !self.config.show_home_scenario_shortcuts {
            if editing && pixel_chip_button(ui, "+ 显示场景快捷入口", PixelBtnStyle::Parchment).clicked() {
                self.config.show_home_scenario_shortcuts = true;
                self.config.save();
            }
            return;
        }
        let width = ui.available_width().min(ui.clip_rect().right() - ui.cursor().left());
        if width < 44.0 {
            return;
        }
        let (rect, _) = ui.allocate_exact_size(vec2(width, 50.0), Sense::hover());
        let area = tile_bg(ui.painter(), rect, PARCHMENT_CARD, false, false).shrink(8.0);
        let testing = self
            .bisect_session
            .as_ref()
            .is_some_and(|s| s.status == crate::bisect::BisectStatus::Testing);
        let action = suggested(testing, self.companion.is_live_save_loaded());
        let label = localize_str(if action == Bisect {
            "继续排查"
        } else {
            action.label()
        });
        let hint = localize_str(match action {
            Bisect => "通过二分法快速定位导致崩溃或冲突的 Mod",
            Fish => "按当前季节、天气与时间查看可钓鱼类与最晚播种日",
            _ => "查看完美度进度、1.6 精通与爷爷评价",
        });
        let title = localize_str("场景快捷入口");
        let search = localize_str(Search.label());
        let button_w = measure(ui.painter(), &label, 14.0) + 46.0;
        let search_w = measure(ui.painter(), &search, 14.0) + 40.0;
        let title_w = measure(ui.painter(), &title, 13.0) + 16.0;
        let more_w = measure(ui.painter(), &localize_str("更多场景"), 13.0) + 28.0;
        let total = area.width();
        let more_w = if total >= button_w + more_w + 50.0 {
            more_w
        } else {
            total.min(34.0)
        };
        let room = total - more_w - GAP;
        let search_w = if room >= button_w + search_w + GAP {
            search_w
        } else if room >= 94.0 {
            34.0
        } else {
            0.0
        };
        let menu = Rect::from_min_max(pos2(area.right() - more_w, area.top()), area.max);
        let mut left = area.left();
        if room >= title_w + button_w + search_w + 2.0 * GAP {
            caption(
                ui.painter(),
                Rect::from_min_size(area.min, vec2(title_w, area.height())),
                &title,
                13.0,
                INK_MUTED,
                false,
            );
            left += title_w + GAP;
        }
        let right = menu.left() - if search_w > 0.0 { search_w + 2.0 * GAP } else { GAP };
        let primary = right - left >= 48.0;
        if primary {
            let r = Rect::from_min_max(
                pos2(left, area.top()),
                pos2((left + button_w).min(right), area.bottom()),
            );
            if inline(ui, r, action, &label, &format!("{label}\n{hint}"), Some(JUNIMO_SOFT)).clicked() {
                action.invoke(self, act);
            }
        }
        if search_w > 0.0 {
            let r = Rect::from_min_size(pos2(right + GAP, area.top()), vec2(search_w, area.height()));
            let tip = format!(
                "{}\n{}",
                search,
                localize_str("全局搜索 Mod、村民送礼、物品、百科与任意功能入口")
            );
            if inline(ui, r, Search, &search, &tip, None).clicked() {
                Search.invoke(self, act);
            }
        }
        let entries = SCENARIOS
            .into_iter()
            .filter(|s| !primary || *s != action)
            .chain((search_w == 0.0).then_some(Search))
            .chain([Hide]);
        if let Some(choice) = more(ui, menu, "更多场景", entries) {
            choice.invoke(self, act);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, Event, Key, Modifiers, PointerButton};

    fn fixture() -> (Context, JunimoApp) {
        let ctx = Context::default();
        let cc = eframe::CreationContext::_new_kittest(ctx.clone());
        let mut app = JunimoApp::with_config(&cc, AppConfig::default);
        app.config.show_home_scenario_shortcuts = true;
        app.bisect_session = None;
        (ctx, app)
    }

    fn draw(ctx: &Context, app: &mut JunimoApp, width: f32, events: Vec<Event>) -> HomeActions {
        let mut act = HomeActions::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width.max(300.0) + 24.0, 520.0))),
            focused: true,
            events,
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let r = Rect::from_min_size(pos2(12.0, 12.0), vec2(width, 232.0));
                app.tile_features(ui, r, 0.0, &mut act);
                let strip = Rect::from_min_size(pos2(12.0, 252.0), vec2(width, 80.0));
                let mut sub = ui.new_child(UiBuilder::new().max_rect(strip));
                app.home_scenario_shortcuts_bar(&mut sub, &mut act, false);
            });
        });
        act
    }

    fn shortcut(ctx: &Context, action: Shortcut) -> Response {
        ctx.read_response(Id::new(("home_shortcut", action)))
            .unwrap_or_else(|| panic!("{action:?} missing"))
    }

    fn key(key: Key) -> Vec<Event> {
        [true, false]
            .into_iter()
            .map(|pressed| Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            })
            .collect()
    }

    fn click(pos: Pos2) -> Vec<Event> {
        let press = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        vec![Event::PointerMoved(pos), press(true), press(false)]
    }

    #[test]
    fn home_controls_fit_all_locales_and_single_column_layouts() {
        let (ctx, mut app) = fixture();
        for lang in AppLang::all() {
            i18n::set_active_lang(lang);
            for width in [114.0, 228.0, 326.0, 390.0, 480.0, 820.0] {
                // read_response can return the previous frame's widget after a resize.
                for _ in 0..2 {
                    draw(&ctx, &mut app, width, vec![]);
                }
                let mut rects = vec![
                    ctx.read_response(Id::new(("home_more", "其他工具"))).unwrap().rect,
                    ctx.read_response(Id::new(("home_more", "更多场景"))).unwrap().rect,
                ];
                for choice in DESTINATIONS.into_iter().chain([Checkup]) {
                    rects.push(shortcut(&ctx, choice).rect);
                }
                if width >= 326.0 {
                    rects.extend(SHELF.into_iter().map(|choice| shortcut(&ctx, choice).rect));
                }
                if width > 114.0 {
                    rects.push(shortcut(&ctx, Search).rect);
                }
                for (i, r) in rects.iter().enumerate() {
                    assert!(
                        r.left() >= 12.0 && r.right() <= 12.0 + width && r.height() >= 28.0 && r.width() >= 30.0,
                        "{lang:?}, {width}: {r:?}"
                    );
                    assert!(
                        rects[..i].iter().all(|other| !r.intersects(*other)),
                        "{lang:?}, {width}: {rects:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn home_pointer_routes_do_not_overlap_the_immediate_backup() {
        let (ctx, mut app) = fixture();
        draw(&ctx, &mut app, 390.0, vec![]);
        for (action, target) in [
            (Mods, ActiveView::Mods),
            (Farm, ActiveView::Dashboard),
            (CoOp, ActiveView::P2p),
            (Photos, ActiveView::LivePhoto),
            (Backups, ActiveView::Backup),
            (Checkup, ActiveView::Checkup),
        ] {
            let rect = shortcut(&ctx, action).rect;
            assert!(!rect.intersects(shortcut(&ctx, BackupNow).rect));
            assert_eq!(draw(&ctx, &mut app, 390.0, click(rect.center())).go, Some(target));
        }
        let search = shortcut(&ctx, Search);
        search.request_focus();
        assert!(draw(&ctx, &mut app, 390.0, key(Key::Enter)).open_palette);
        app.config.show_home_scenario_shortcuts = false;
        for _ in 0..2 {
            draw(&ctx, &mut app, 390.0, vec![]);
        }
        assert!(ctx.read_response(search.id).is_none());
    }

    #[test]
    fn home_overflow_keeps_tools_and_respects_editor_opt_in() {
        let id = Id::new(("home_more", "其他工具"));
        let popup = id.with("popup");
        for width in [114.0, 820.0] {
            for enabled in [false, true] {
                let (ctx, mut app) = fixture();
                app.config.god_mode_enabled = enabled;
                let mut frame = |events| draw(&ctx, &mut app, width, events);
                frame(vec![]);
                let button = ctx.read_response(id).unwrap();
                button.request_focus();
                frame(key(Key::Enter));
                frame(vec![]);
                assert!(ctx.memory(|m| m.is_popup_open(popup)));
                for (choice, visible) in [
                    (Keys, true),
                    (Tools, true),
                    (Editor, enabled),
                    (BackupNow, width == 114.0),
                    (Backups, width == 114.0),
                    (Photos, width == 114.0),
                ] {
                    assert_eq!(
                        ctx.read_response(popup.with(choice)).is_some(),
                        visible,
                        "{choice:?}, {width}"
                    );
                }
                frame(key(Key::Escape));
                assert!(!ctx.memory(|m| m.any_popup_open()));
                assert!(button.has_focus());
                frame(key(Key::Enter));
                frame(vec![]);
                frame(key(Key::ArrowDown));
                if enabled {
                    frame(key(Key::ArrowDown));
                }
                assert_eq!(
                    frame(key(Key::Enter)).go,
                    Some(if enabled { ActiveView::Editor } else { ActiveView::Tools })
                );
            }
        }
    }

    #[test]
    fn home_layout_editing_leaves_the_header_and_resize_grip_free() {
        let (ctx, mut app) = fixture();
        let mut act = HomeActions::default();
        let r = Rect::from_min_size(pos2(12.0, 12.0), vec2(390.0, 232.0));
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.add_enabled_ui(false, |ui| app.tile_features(ui, r, 0.0, &mut act));
            });
        });
        assert!(ctx.read_response(Id::new(("home_more", "其他工具"))).is_none());
        let grip = Rect::from_min_max(r.max - vec2(26.0, 26.0), r.max);
        for action in DESTINATIONS.into_iter().chain(SHELF) {
            let button = shortcut(&ctx, action);
            assert!(!button.enabled());
            assert!(button.rect.top() > r.top() + 26.0);
            assert!(!button.rect.intersects(grip));
        }
        assert!(act.go.is_none());
    }

    #[test]
    fn home_context_uses_loaded_save_and_preserves_other_scenarios() {
        assert_eq!(suggested(true, true), Bisect);
        assert_eq!(suggested(true, false), Bisect);
        let (ctx, mut app) = fixture();
        app.companion.live_state = Some(crate::companion::RawGameState {
            is_loaded: true,
            ..Default::default()
        });
        app.companion.connected = false;
        draw(&ctx, &mut app, 390.0, vec![]);
        assert!(shortcut(&ctx, Checkup).enabled());
        app.companion.connected = true;
        draw(&ctx, &mut app, 390.0, vec![]);
        let fish = shortcut(&ctx, Fish);
        assert_eq!(
            draw(&ctx, &mut app, 390.0, click(fish.rect.center())).open_right_now_tab,
            Some(0)
        );
        let id = Id::new(("home_more", "更多场景"));
        let popup = id.with("popup");
        let mut frame = |events| draw(&ctx, &mut app, 390.0, events);
        let trigger = ctx.read_response(id).unwrap();
        frame(click(trigger.rect.center()));
        frame(vec![]);
        for choice in [Checkup, Shopping, Bisect, Hide] {
            assert!(ctx.read_response(popup.with(choice)).is_some(), "{choice:?}");
        }
        assert!(ctx.read_response(popup.with(Fish)).is_none());
        frame(key(Key::ArrowDown));
        assert_eq!(frame(key(Key::Enter)).open_right_now_tab, Some(2));
        frame(click(trigger.rect.center()));
        frame(vec![]);
        frame(key(Key::End));
        frame(key(Key::ArrowUp));
        assert!(frame(key(Key::Enter)).open_bisect);
        assert_eq!(photo_phase("saving"), Some("保存中"));
        assert_eq!(photo_phase("recording"), Some("录制中"));
        assert_eq!(photo_phase("countdown"), Some("倒计时"));
        assert_eq!(photo_phase("idle"), None);
    }
}
