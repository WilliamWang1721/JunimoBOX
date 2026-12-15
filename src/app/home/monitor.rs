//! Compact, headerless telemetry for the Classic home board.
use super::*;
use crate::i18n::localize_str;
use crate::smapi_log::SmapiHealthSummary;

const GUTTER: f32 = 6.0;

fn cells(inner: Rect) -> [Rect; 4] {
    if inner.width() < 212.0 && inner.height() >= 202.0 {
        let rows = split_rows(inner, 4, GUTTER);
        return [rows[0], rows[1], rows[2], rows[3]];
    }
    let rows = split_rows(inner, 2, GUTTER);
    let top = split_cols(rows[0], 2, GUTTER);
    let bottom = split_cols(rows[1], 2, GUTTER);
    [top[0], top[1], bottom[0], bottom[1]]
}

fn width(p: &egui::Painter, s: &str, size: f32) -> f32 {
    p.layout_no_wrap(s.to_string(), FontId::proportional(size), INK_PRIMARY).size().x
}

// Preserve the exact reading before the label. If the tile is reduced to a
// miniature in layout edit mode, the enclosing hover text still describes it.
fn heading(p: &egui::Painter, r: Rect, label: &str, value: &str, fallback: &str) {
    let y = r.top() + 13.0;
    let room = r.width() - 14.0;
    let readout = width(p, value, 12.0);
    let label = if width(p, label, 11.5) + readout + 6.0 <= room { label } else { fallback };
    if width(p, label, 11.5) + readout + 6.0 <= room {
        text(p, Pos2::new(r.left() + 7.0, y), Align2::LEFT_CENTER, label, 11.5, INK_MUTED, false, None);
    }
    if readout <= room {
        text(p, Pos2::new(r.right() - 7.0, y), Align2::RIGHT_CENTER, value, 12.0, INK_PRIMARY, true, None);
    } else if width(p, label, 11.5) <= room {
        text(p, Pos2::new(r.left() + 7.0, y), Align2::LEFT_CENTER, label, 11.5, INK_MUTED, false, None);
    }
}

// Five pixel-heart vessels, twenty points each. Only the colored portion is
// clipped, so a partial heart never loses its outline.
fn hearts(p: &egui::Painter, r: Rect, score: Option<u8>, color: Color32) {
    const MASK: [&str; 9] = [
        ".###.###.",
        "#+++#+++#",
        "#+*+++++#",
        "#+++++++#",
        "#+++++++#",
        ".#+++++#.",
        "..#+++#..",
        "...#+#...",
        "....#....",
    ];
    let density = p.pixels_per_point();
    let px = ((r.width() / 54.0).min(r.height() / 9.0).min(3.0) * density).floor() / density;
    if px <= 0.0 {
        return;
    }
    let gap = (((r.width() - px * 45.0) / 4.0).min(3.0 * px) * density).floor() / density;
    let start = ((r.center().x - (px * 45.0 + gap * 4.0) * 0.5) * density).round() / density;
    let y = ((r.center().y - px * 4.5) * density).round() / density;
    let outline = mix(INK_MUTED, PARCHMENT_CARD, if score.is_some() { 0.10 } else { 0.55 });
    let empty = mix(PARCHMENT_CARD, WOOD_MID, 0.13);
    let mut mesh = egui::Mesh::default();
    mesh.reserve_vertices(5 * 64 * 4);
    mesh.reserve_triangles(5 * 64 * 2);
    for i in 0..5 {
        let x = start + (px * 9.0 + gap) * i as f32;
        let fill = (score.unwrap_or(0) as f32 / 20.0 - i as f32).clamp(0.0, 1.0) * 7.0;
        for (row, mask) in MASK.iter().enumerate() {
            for (col, part) in mask.bytes().enumerate() {
                if part == b'.' {
                    continue;
                }
                let covered = (fill + 1.0 - col as f32).clamp(0.0, 1.0);
                let c = match part {
                    b'#' => outline,
                    b'*' => mix(empty, PARCHMENT_HI, covered),
                    _ => mix(empty, color, covered),
                };
                let corner = Pos2::new(x + col as f32 * px, y + row as f32 * px);
                mesh.add_colored_rect(Rect::from_min_size(corner, Vec2::splat(px)), c);
            }
        }
    }
    p.add(egui::Shape::mesh(mesh));
}

fn health(ui: &mut egui::Ui, r: Rect, summary: &SmapiHealthSummary, ready: bool) {
    let h = summary;
    let err = h.error_or_skipped_count;
    let warn = h.warning_count;
    let observations = ready || h.active_count + err + warn > 0;
    let (status, color) = if !observations {
        (localize_str("加载中").into_owned(), WOOD_MID)
    } else if err > 0 {
        (format!("{} {err}", localize_str("异常")), BERRY_WARN)
    } else if warn > 0 {
        (format!("{} {warn}", localize_str("警告")), HONEY_GOLD)
    } else {
        (format!("{} {}", localize_str("正常"), h.active_count), JUNIMO_GREEN)
    };
    let title = localize_str("SMAPI 健康度");
    let score = observations.then_some(h.health_score);
    let reading = score.map(|v| format!("{v}/100")).unwrap_or_else(|| "—".into());
    let counts = format!(
        "{} {} · {} {warn} · {} {err}",
        localize_str("正常"),
        h.active_count,
        localize_str("警告"),
        localize_str("异常")
    );
    let fill = if observations { mix(color, PARCHMENT_CARD, 0.91) } else { PARCHMENT_CARD };
    let p = ui.painter().with_clip_rect(cell_bg(ui.painter(), r, fill, false).shrink(2.0));
    let roomy = r.height() >= 65.0;
    heading(&p, r, &title, &reading, if roomy { "SMAPI" } else { &status });
    let caption = if observations && width(&p, &counts, 11.0) <= r.width() - 14.0 { &counts } else { &status };
    if roomy && width(&p, caption, 11.0) <= r.width() - 12.0 {
        text(
            &p,
            Pos2::new(r.center().x, r.bottom() - 14.0),
            Align2::CENTER_CENTER,
            caption,
            11.0,
            INK_MUTED,
            false,
            None,
        );
    }
    hearts(
        &p,
        Rect::from_min_max(r.min + egui::vec2(8.0, 24.0), r.max - egui::vec2(8.0, if roomy { 24.0 } else { 5.0 })),
        score,
        color,
    );
    ui.interact(r, ui.id().with("smapi_health"), Sense::hover()).on_hover_text(if observations {
        format!("{title} · {reading}\n{counts}")
    } else {
        format!("{title} · {status}")
    });
}

impl JunimoApp {
    pub(super) fn tile_monitor(&mut self, ui: &mut egui::Ui, r: Rect) {
        let inner = tile_bg(ui.painter(), r, PARCHMENT_BG, false, false).shrink(7.0);
        let [hearts, session, cpu, memory] = cells(inner);
        health(
            ui,
            hearts,
            &summarize_smapi_health(&self.runtime_status, &self.smart_alerts),
            self.runtime_status.game_ready,
        );
        self.monitor_session(ui, session);
        let history = &self.perf_history;
        let sample = &history.latest;
        let usage = sample.cpu_percent;
        let cpu_color = if usage >= 140.0 {
            BERRY_WARN
        } else if usage >= 75.0 {
            HONEY_GOLD
        } else {
            JUNIMO_GREEN
        };
        let cpu_max = history.cpu_points.iter().copied().filter(|x| x.is_finite()).fold(100.0_f32, f32::max);
        let mem = sample.mem_mb;
        let mem_str = if mem >= 1024.0 { format!("{:.2} GB", mem / 1024.0) } else { format!("{mem:.0} MB") };
        let ram = localize_str("内存");
        for (r, label, value, points, scale, color, trace) in [
            (cpu, "CPU", format!("{usage:.0}%"), &history.cpu_points, cpu_max, cpu_color, true),
            (
                memory,
                ram.as_ref(),
                mem_str,
                &history.mem_points,
                (history.peak_mem_mb * 1.15).max(512.0),
                COOP_BLUE,
                false,
            ),
        ] {
            let p = ui.painter().with_clip_rect(cell_bg(ui.painter(), r, PARCHMENT_CARD, false).shrink(2.0));
            let plot = Rect::from_min_max(r.min + egui::vec2(6.0, 24.0), r.max - Vec2::splat(6.0));
            if sample.process_count > 0 && points.back().is_some_and(|v| v.is_finite() && *v >= 0.0) {
                heading(&p, r, label, &value, if trace { "CPU" } else { "RAM" });
                pixel_perf_bars(&p, plot, points, scale, color, trace);
                ui.interact(r, ui.id().with(("monitor_metric", trace)), Sense::hover())
                    .on_hover_text(format!("{label} · {value}"));
            } else {
                heading(&p, r, label, "—", if trace { "CPU" } else { "RAM" });
                let waiting = localize_str("加载中");
                if plot.height() >= 14.0 && width(&p, &waiting, 11.0) <= plot.width() {
                    text(&p, plot.center(), Align2::CENTER_CENTER, &waiting, 11.0, INK_MUTED, false, None);
                }
            }
        }
    }

    fn monitor_session(&mut self, ui: &mut egui::Ui, r: Rect) {
        let p = ui.painter().with_clip_rect(cell_bg(ui.painter(), r, PARCHMENT_CARD, false).shrink(2.0));
        let version = self.paths.smapi_version.as_deref().unwrap_or("—");
        let count = self.perf_history.latest.process_count;
        let elapsed = self.game_launched_at.map(|t| format_duration_hms(t.elapsed().as_secs()));
        let uptime = elapsed.as_deref().unwrap_or("—");
        let processes = if count == 0 { "—".into() } else { format!("{count} {}", localize_str("进程")) };
        let tag = if self.smapi_proc_second.is_some() {
            format!("{} · {processes}", localize_str("双开"))
        } else {
            processes
        };
        let running = localize_str("已运行");
        let update = self.smapi_has_update();
        let roomy = r.height() >= 70.0;
        heading(&p, r, "SMAPI", version, "");
        ui.interact(r, ui.id().with("smapi_session"), Sense::hover())
            .on_hover_text(format!("SMAPI {version}\n{running} {uptime}\n{tag}"));
        if roomy || !update {
            let y = if roomy { r.center().y - if update { 6.0 } else { 0.0 } } else { r.bottom() - 12.0 };
            let sz = if roomy && r.width() >= 125.0 { 18.0 } else { 12.0 };
            let w = width(&p, uptime, sz);
            if w <= r.width() - 12.0 {
                let prefix = width(&p, &running, 11.0) + 6.0;
                let show_label = prefix + w <= r.width() - 12.0;
                let x = r.center().x - w * 0.5 + if show_label { prefix * 0.5 } else { 0.0 };
                if show_label {
                    text(&p, Pos2::new(x - 6.0, y), Align2::RIGHT_CENTER, &running, 11.0, INK_MUTED, false, None);
                }
                text(&p, Pos2::new(x, y), Align2::LEFT_CENTER, uptime, sz, INK_PRIMARY, true, None);
            }
        }
        if update {
            let available = localize_str("有新版本");
            let w = (width(&p, &available, 13.5) + 18.0).min(r.width() - 12.0);
            let icon_only = width(&p, &available, 10.5) + 8.0 > w;
            let w = if icon_only { 26.0 } else { w };
            let h = if roomy || icon_only { 24.0 } else { 20.0 };
            let rect = Rect::from_center_size(Pos2::new(r.center().x, r.bottom() - h * 0.5 - 5.0), Vec2::new(w, h));
            let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::left_to_right(Align::Center)));
            child.shrink_clip_rect(r.shrink(2.0));
            let response = if !icon_only {
                pixel_button_sized(&mut child, "有新版本", PixelBtnStyle::Gold, rect.size())
            } else {
                pixel_icon_chip_button(&mut child, PixelIcon::Update, PixelBtnStyle::Gold)
            };
            if response.on_hover_text(localize_str("关闭游戏后再更新 SMAPI")).clicked() {
                if self.is_game_running_any() {
                    self.set_status(localize_str("关闭游戏后再更新 SMAPI"), true);
                } else {
                    self.start_smapi_install();
                }
            }
        } else if roomy && width(&p, &tag, 11.0) <= r.width() - 10.0 {
            text(
                &p,
                Pos2::new(r.center().x, r.bottom() - 14.0),
                Align2::CENTER_CENTER,
                &tag,
                11.0,
                INK_MUTED,
                false,
                None,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(ctx: &egui::Context, app: &mut JunimoApp, w: f32, events: Vec<egui::Event>) -> Vec<String> {
        fn collect(shape: &egui::Shape, labels: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => labels.push(t.galley.text().to_owned()),
                egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, labels)),
                _ => (),
            }
        }
        let tile = Rect::from_min_size(egui::pos2(12.0, 12.0), Vec2::new(w, 232.0));
        let output = ctx.run(
            egui::RawInput { screen_rect: Some(tile.expand(12.0)), focused: true, events, ..Default::default() },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.tile_monitor(ui, tile));
            },
        );
        let mut result = Vec::new();
        for clipped in &output.shapes {
            collect(&clipped.shape, &mut result);
        }
        result
    }

    #[test]
    fn monitor_keeps_four_disjoint_cells_at_each_home_span() {
        for w in [114.0, 165.0, 228.0, 440.0, 900.0] {
            for h in [112.0, 232.0, 304.0] {
                let inner = Rect::from_min_size(Pos2::ZERO, Vec2::new(w, h)).shrink(7.0);
                let parts = cells(inner);
                for (i, item) in parts.iter().enumerate() {
                    assert!(inner.contains_rect(*item) && item.is_positive());
                    assert!(parts[..i].iter().all(|other| !item.intersects(*other)));
                }
                if w <= 165.0 && h >= 232.0 {
                    assert!(parts.iter().all(|cell| cell.width() == inner.width()));
                }
            }
        }
    }

    #[test]
    fn monitor_uses_real_readings_or_placeholders_and_never_paints_the_group_title() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::with_config(&eframe::CreationContext::_new_kittest(ctx.clone()), AppConfig::default);
        i18n::set_active_lang(AppLang::En);
        app.paths.smapi_version = Some("4.3.2".into());
        let empty = labels(&ctx, &mut app, 440.0, vec![]);
        assert!(empty.iter().any(|s| s == "Loading"));
        assert!(!empty.iter().any(|s| matches!(s.as_str(), "0%" | "0 MB" | "100/100" | "1 processes")));
        app.runtime_status.game_ready = true;
        app.perf_history.push(PerfSample { cpu_percent: 176.0, mem_mb: 3072.0, process_count: 2 });
        for lang in AppLang::all() {
            i18n::set_active_lang(lang);
            for w in [114.0, 226.0, 440.0] {
                let painted = labels(&ctx, &mut app, w, vec![]);
                for expected in ["176%", "3.00 GB", "100/100", "4.3.2", "CPU"] {
                    assert!(painted.iter().any(|s| s == expected), "{lang:?} at {w}: {painted:?}");
                }
                assert!(!painted.iter().any(|s| s == &home_tile_label("monitor")));
            }
        }
        app.runtime_status
            .skipped_mods
            .push(crate::smapi_log::SkippedModItem { name: "Skipped".into(), reason: String::new() });
        app.perf_history.push(PerfSample::default());
        let interrupted = labels(&ctx, &mut app, 440.0, vec![]);
        assert!(interrupted.iter().any(|s| s == "82/100"));
        assert!(!interrupted.iter().any(|s| s == "0%" || s == "0 MB"));
        assert!(!app.perf_history.cpu_points.back().unwrap().is_finite());
        assert!(!app.perf_history.mem_points.back().unwrap().is_finite());
    }

    #[test]
    fn smapi_update_action_stays_reachable_without_launching_an_installer() {
        let ctx = egui::Context::default();
        let mut app = JunimoApp::with_config(&eframe::CreationContext::_new_kittest(ctx.clone()), AppConfig::default);
        i18n::set_active_lang(AppLang::En);
        app.paths.game_dir = None;
        app.paths.smapi_version = Some("4.3.2".into());
        app.latest_smapi = Some(crate::smapi::SmapiRelease { version: "4.4.0".into(), download_url: String::new() });
        for w in [440.0, 114.0] {
            app.status_msg = None;
            let rendered = labels(&ctx, &mut app, w, vec![]);
            if w >= 440.0 {
                assert!(rendered.iter().any(|s| s == "Update available"));
            }
            let tile = Rect::from_min_size(egui::pos2(12.0, 12.0), Vec2::new(w, 232.0));
            let session = cells(tile.shrink(7.0))[1];
            let pos = Pos2::new(session.center().x, session.bottom() - 16.0);
            for pressed in [true, false] {
                labels(
                    &ctx,
                    &mut app,
                    w,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
            assert!(app.status_msg.is_some(), "update action unreachable at {w}");
            assert!(app.install_rx.is_none());
        }
    }

    #[test]
    fn chart_keeps_pending_and_missing_readings_empty() {
        let ctx = egui::Context::default();
        let chart =
            Rect::from_min_size(egui::pos2(20.0, 20.0), Vec2::new(crate::perf::HISTORY_LEN as f32 * 4.0 + 6.0, 70.0));
        let history = [32.0, f32::NAN, 144.0].into_iter().collect();
        let result = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                pixel_perf_bars(ui.painter(), chart, &history, 144.0, JUNIMO_GREEN, true);
            });
        });
        let mut samples = Vec::new();
        for shape in &result.shapes {
            if let egui::Shape::Rect(rect) = &shape.shape {
                if rect.fill == mix(PARCHMENT_CARD, JUNIMO_GREEN, 0.33) {
                    samples.push(rect.rect);
                }
            }
        }
        assert_eq!(samples.len(), 2);
        let plot = chart.shrink(3.0);
        assert_eq!(samples[0].left(), plot.right() - 12.0);
        assert_eq!(samples[1].left() - samples[0].right(), 4.0);
        assert_eq!(samples[1].right_top(), plot.right_top());
    }
}
