//! Page-local choices never mutate game paths or follow another installation.
use super::*;
use crate::primary_save::PrimarySaveEntry;

#[derive(Default)]
pub(super) struct PageSaves {
    overrides: HashMap<ActiveView, Choice>,
    pending: Option<Choice>,
    picker_page: Option<ActiveView>,
    checked_mount: Option<Instant>,
    advisor_source: Option<(PathBuf, String, u64)>,
    editor: Option<Choice>,
    baseline: Option<SaveGodFields>,
    suspended: Option<SaveGodFields>,
    failed: Option<Choice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Choice {
    game: Option<PathBuf>,
    root: PathBuf,
    folder: String,
}

impl Choice {
    fn new(game: Option<&Path>, entry: &PrimarySaveEntry) -> Self {
        Self {
            game: game.map(Path::to_owned),
            root: entry.saves_root.clone(),
            folder: entry.save_folder.clone(),
        }
    }

    fn resolve<'a>(
        &self,
        game: Option<&Path>,
        saves: &'a [PrimarySaveEntry],
    ) -> Option<&'a PrimarySaveEntry> {
        if self.game.as_deref() != game {
            return None;
        }
        saves
            .iter()
            .find(|s| s.saves_root == self.root && s.save_folder == self.folder)
    }
}

pub(super) fn current_entry(entry: &PrimarySaveEntry) -> bool {
    entry.saves_root.canonicalize().ok().as_ref() == Some(&entry.saves_root)
        && crate::primary_save::read_entry(&entry.saves_root, &entry.save_folder).as_ref()
            == Some(entry)
}

impl JunimoApp {
    pub(super) fn editor_target_current(&self) -> bool {
        self.page_saves
            .editor
            .as_ref()
            .and_then(|id| {
                id.resolve(
                    self.primary_active_game_dir(),
                    self.primary_save_candidates(),
                )
            })
            .is_some_and(|entry| {
                self.save_config_editor
                    .selection_matches(&entry.saves_root, &entry.save_folder)
                    && current_entry(entry)
            })
    }

    pub(super) fn disk_fields_current(&self, fields: &SaveGodFields) -> bool {
        self.editor_target_current()
            && self.page_saves.editor.as_ref().is_some_and(|id| {
                fields.xml_path == id.root.join(&id.folder).join(&id.folder)
                    && load_save_god_fields(&id.root, &id.folder).ok().as_ref()
                        == self.page_saves.baseline.as_ref()
            })
    }

    pub(super) fn reload_disk_fields(&mut self) {
        if let Some(id) = self.page_saves.editor.clone() {
            if self.editor_target_current() {
                match load_save_god_fields(&id.root, &id.folder) {
                    Ok(fields) => {
                        self.pending_backpack_shrink = None;
                        self.saved_disk_fields(&fields);
                        self.god_fields = Some(fields);
                        return;
                    }
                    Err(err) => {
                        self.set_status(err, true);
                        return;
                    }
                }
            }
        }
        self.set_status(i18n::localize_str("主存档不可用"), true);
    }

    // External save drives can disappear while a page remains open. Invalidate
    // the catalog, rather than silently following a matching folder elsewhere.
    pub(super) fn watch_page_mount(&mut self) {
        if self.primary_scanning()
            || !self.has_page_target(self.view)
            || self
                .page_saves
                .checked_mount
                .is_some_and(|last| last.elapsed() < Duration::from_secs(2))
        {
            return;
        }
        self.page_saves.checked_mount = Some(Instant::now());
        if self.page_entry(self.view).is_some_and(|s| {
            let path = s.saves_root.join(&s.save_folder).join(&s.save_folder);
            path.canonicalize().ok().as_ref() != Some(&path) || !path.is_file()
        }) {
            self.refresh_primary_saves();
        }
    }

    pub(super) fn page_telemetry(&self) -> (CacheFreshness, Option<&RawGameState>) {
        if self.companion.is_live_save_loaded() {
            return (CacheFreshness::Live, self.companion.live_state.as_ref());
        }
        match self.page_cache() {
            // An in-memory snapshot left by a disconnected game is not live.
            Some((rec, CacheFreshness::Live)) => (CacheFreshness::SaveUpdated, Some(&rec.state)),
            Some((rec, fresh)) => (*fresh, Some(&rec.state)),
            None => (CacheFreshness::SaveMissing, None),
        }
    }

    pub(super) fn page_entry(&self, page: ActiveView) -> Option<&PrimarySaveEntry> {
        match self.page_saves.overrides.get(&page) {
            Some(choice) => choice.resolve(
                self.primary_active_game_dir(),
                self.primary_save_candidates(),
            ),
            // Read-only offline views can follow an explicitly paired second
            // installation. Editors, room bindings and backups must not do so.
            None if matches!(
                page,
                ActiveView::Dashboard
                    | ActiveView::RightNow
                    | ActiveView::ShoppingList
                    | ActiveView::Checkup
                    | ActiveView::Predictor
            ) =>
            {
                self.selected_primary_save()
            }
            None => self.primary_for_active_game(),
        }
    }

    pub(super) fn has_page_target(&self, page: ActiveView) -> bool {
        self.page_saves.overrides.contains_key(&page) || self.config.primary_save.is_some()
    }

    // Legacy Companion records contain no saves_root. Never guess between two
    // roots with the same folder, and never substitute another farm on a miss.
    pub(super) fn page_cache(&self) -> Option<&(CachedCompanionRecord, CacheFreshness)> {
        if !self.has_page_target(self.view) {
            return self.cached_dashboards.iter().find(|(r, _)| {
                r.save_folder == r.state.save_folder && self.primary_folder_unique(&r.save_folder)
            });
        }
        let folder = &self.page_entry(self.view)?.save_folder;
        if !self.primary_folder_unique(folder) {
            return None;
        }
        self.cached_dashboards
            .iter()
            .find(|(r, _)| r.save_folder == *folder && r.state.save_folder == *folder)
    }

    pub(super) fn refresh_page_reports(&mut self, live: bool) {
        let entry = if live {
            self.companion.live_state.as_ref().and_then(|state| {
                self.primary_save_candidates().iter().find(|s| {
                    s.save_folder == state.save_folder && self.primary_folder_unique(&s.save_folder)
                })
            })
        } else if self.has_page_target(self.view) {
            self.page_entry(self.view)
        } else if self.view == ActiveView::Checkup {
            self.primary_save_candidates().first()
        } else {
            self.page_cache().and_then(|(rec, _)| {
                self.primary_save_candidates().iter().find(|s| {
                    s.save_folder == rec.save_folder && self.primary_folder_unique(&s.save_folder)
                })
            })
        };
        let next = entry.map(|e| (e.saves_root.clone(), e.save_folder.clone()));
        if self.checkup_selected_save != next {
            self.checkup_selected_save = next;
            self.checkup_report = None;
            self.predictor_report = None;
            self.advisor.shopping.items.clear();
            self.checkup_last_watch = Instant::now() - Duration::from_secs(3);
        }
        if self.checkup_last_watch.elapsed() < Duration::from_secs(2) {
            return;
        }
        self.checkup_last_watch = Instant::now();
        let Some((root, folder)) = &self.checkup_selected_save else {
            return;
        };
        let xml_path = root.join(folder).join(folder);
        let mtime = save_file_mtime(&xml_path);
        if self
            .checkup_report
            .as_ref()
            .is_some_and(|r| r.xml_path == xml_path && r.file_mtime_secs == mtime)
        {
            return;
        }
        self.checkup_report = parse_save_checkup(root, folder).ok();
        self.predictor_report = predict_from_save_xml(root, folder, 14).ok();
    }

    // Seed the simulator once per source; edits after opening stay editable.
    pub(super) fn seed_today_from_disk(&mut self) {
        if self.companion.is_live_save_loaded() {
            self.page_saves.advisor_source = None;
            return;
        }
        let cache = self.page_cache();
        let source = self.checkup_selected_save.as_ref().map(|(root, folder)| {
            (
                root.clone(),
                folder.clone(),
                cache.map_or_else(
                    || {
                        self.checkup_report
                            .as_ref()
                            .map_or(0, |r| r.file_mtime_secs)
                    },
                    |(r, _)| r.cached_at_unix,
                ),
            )
        });
        if source == self.page_saves.advisor_source {
            return;
        }
        let (season, day, time, weather) = if let Some((rec, _)) = cache {
            let raw = &rec.state;
            (
                &*raw.season,
                raw.day_of_month as u32,
                raw.time_of_day.max(600) as u32,
                crate::right_now::WeatherReq::from_live_str(&raw.weather_today),
            )
        } else if let Some(report) = &self.checkup_report {
            (
                report.season_cn,
                report.day as u32,
                900,
                crate::right_now::WeatherReq::Sunny,
            )
        } else {
            self.page_saves.advisor_source = None;
            return;
        };
        self.advisor.season = crate::right_now::GameSeason::from_str_loose(season)
            .unwrap_or(crate::right_now::GameSeason::Spring);
        self.advisor.day_of_month = day.clamp(1, 28);
        self.advisor.time_of_day = time;
        self.advisor.weather = weather;
        self.page_saves.advisor_source = source;
    }

    pub(super) fn page_selector(&mut self, ui: &mut egui::Ui) {
        let label = self
            .page_entry(self.view)
            .map(|s| format!("{} · {}", s.farm_name, s.player_name))
            .unwrap_or_else(|| {
                i18n::localize_str(
                    if self.has_page_target(self.view) && !self.primary_scanning() {
                        "主存档不可用"
                    } else {
                        "选择存档"
                    },
                )
                .into_owned()
            });
        if pixel_chip_button(ui, &truncate_ellipsis(&label, 20), PixelBtnStyle::Gold)
            .on_hover_text(label)
            .clicked()
        {
            self.open_page_picker();
        }
    }

    pub(super) fn open_page_picker(&mut self) {
        self.page_saves.pending = None;
        self.page_saves.picker_page = Some(self.view);
        self.refresh_primary_saves();
        self.show_save_picker_modal = true;
    }

    pub(super) fn page_picker_modal(&mut self, ctx: &egui::Context) {
        if self.page_saves.picker_page != Some(self.view) {
            self.show_save_picker_modal = false;
            return;
        }
        let mut pending = self.page_saves.pending.take();
        let mut confirm = None;
        let game = self.primary_active_game_dir();
        let title = i18n::localize_str("选择星露谷农场存档");
        let close = crate::theme::classic_modal(
            ctx,
            egui::Id::new(("page_save_picker", self.view)),
            crate::theme::ClassicModalSpec {
                title: &title,
                subtitle: None,
                icon: PixelIcon::SaveBox,
                width: 590.0,
                body_height: 390.0,
            },
            |ui| {
                if self.primary_scanning() {
                    ui.spinner();
                } else if let Some(entry) = pending
                    .as_ref()
                    .and_then(|c| c.resolve(game, self.primary_save_candidates()))
                {
                    ui.strong(format!("{} · {}", entry.farm_name, entry.player_name));
                    ui.label(
                        entry
                            .saves_root
                            .join(&entry.save_folder)
                            .display()
                            .to_string(),
                    );
                    if let Some(path) = game {
                        ui.weak(path.display().to_string());
                    }
                    ui.horizontal_wrapped(|ui| {
                        if pixel_button(ui, "仅此页面", PixelBtnStyle::Green).clicked() {
                            confirm = Some((entry.clone(), false));
                        }
                        if ui
                            .add_enabled_ui(game.is_some(), |ui| {
                                pixel_button(ui, "设为主存档", PixelBtnStyle::Gold)
                            })
                            .inner
                            .clicked()
                        {
                            confirm = Some((entry.clone(), true));
                        }
                    });
                } else if self.primary_save_candidates().is_empty() {
                    ui.label(
                        i18n::localize_str("未找到本地存档，可在「系统设置」中添加额外存档目录。")
                            .as_ref(),
                    );
                } else {
                    for entry in self.primary_save_candidates() {
                        let label = format!("{} · {}", entry.farm_name, entry.player_name);
                        let selected = self.page_entry(self.view) == Some(entry);
                        ui.push_id((&entry.saves_root, &entry.save_folder), |ui| {
                            let path = entry.saves_root.join(&entry.save_folder);
                            let preview = self.save_previews.iter().find(|card| {
                                card.saves_root == entry.saves_root
                                    && card.save_folder == entry.save_folder
                            });
                            let fill = if selected { JUNIMO_SOFT } else { CREAM_CARD };
                            let response = Frame::new()
                                .fill(fill)
                                .stroke(egui::Stroke::new(1.5_f32, WOOD_BORDER))
                                .inner_margin(Margin::same(7))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        if let Some(card) = preview {
                                            draw_pixel_farmer(
                                                ui,
                                                2.5,
                                                card.hair_rgb,
                                                card.shirt_rgb,
                                            );
                                        } else {
                                            draw_pixel_icon(ui, PixelIcon::SaveBox, 2.5);
                                        }
                                        ui.vertical(|ui| {
                                            ui.set_width(ui.available_width());
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(label)
                                                        .strong()
                                                        .color(INK_PRIMARY),
                                                )
                                                .truncate(),
                                            );
                                            ui.add(
                                                egui::Label::new(
                                                    RichText::new(path.display().to_string())
                                                        .small()
                                                        .color(INK_MUTED),
                                                )
                                                .truncate(),
                                            );
                                        });
                                    });
                                })
                                .response;
                            if ui
                                .interact(
                                    response.rect,
                                    response.id.with("select"),
                                    egui::Sense::click(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text(path.display().to_string())
                                .clicked()
                            {
                                pending = Some(Choice::new(game, entry));
                            }
                        });
                    }
                }
            },
        );
        self.show_save_picker_modal = !close && confirm.is_none();
        if self.show_save_picker_modal {
            self.page_saves.pending = pending;
        } else if let Some((entry, promote)) = confirm.filter(|_| !close) {
            self.apply_page_save(entry, promote);
        }
    }

    fn apply_page_save(&mut self, entry: PrimarySaveEntry, promote: bool) {
        let choice = Choice::new(self.primary_active_game_dir(), &entry);
        if self.view == ActiveView::Editor && self.editor_has_draft() {
            self.set_status("请先保存或放弃未保存的配置修改", true);
            return;
        }
        if !current_entry(&entry) {
            self.set_status(i18n::localize_str("主存档不可用"), true);
            return;
        }
        if promote {
            if !choice
                .game
                .as_deref()
                .is_some_and(|game| self.set_primary_save(game, &entry))
            {
                self.set_status(i18n::localize_str("主存档不可用"), true);
                return;
            }
            self.page_saves.overrides.remove(&self.view);
        } else {
            self.page_saves.overrides.insert(self.view, choice);
        }
        self.page_saves.failed = None;
        if self.view == ActiveView::Predictor {
            self.predictor_panel.follow_live = true;
        }
        if self.view == ActiveView::RightNow {
            self.page_saves.advisor_source = None;
            self.advisor.follow_live = true;
        }
    }

    pub(super) fn editor_has_draft(&self) -> bool {
        self.save_config_editor.is_dirty()
            || self.pending_backpack_shrink.is_some()
            || self.page_saves.suspended.is_some()
            || self.god_fields.as_ref().is_some_and(|f| {
                !f.xml_path.as_os_str().is_empty() && self.page_saves.baseline.as_ref() != Some(f)
            })
    }

    pub(super) fn suspend_disk_draft(&mut self) {
        if self.editor_has_draft()
            && self
                .god_fields
                .as_ref()
                .is_some_and(|f| !f.xml_path.as_os_str().is_empty())
        {
            self.page_saves.suspended = self.god_fields.take();
        }
    }

    pub(super) fn saved_disk_fields(&mut self, fields: &SaveGodFields) {
        self.page_saves.baseline = Some(fields.clone());
    }

    pub(super) fn prepare_editor_default(&mut self) {
        let live = self.companion.is_live_save_loaded();
        if !live {
            if let Some(fields) = self.page_saves.suspended.take() {
                self.god_fields = Some(fields);
            }
        }
        if self.primary_scanning() || self.editor_has_draft() {
            return;
        }
        let choice = self
            .page_entry(ActiveView::Editor)
            .map(|e| Choice::new(self.primary_active_game_dir(), e));
        if self.page_saves.editor == choice && (live || self.god_fields.is_some()) {
            return;
        }
        if self.page_saves.editor != choice {
            self.page_saves.editor = None;
            self.save_config_editor = SaveConfigEditor::default();
            self.page_saves.baseline = None;
            if !live {
                self.god_fields = None;
            }
        }
        let Some(choice) = choice else { return };
        if self.page_saves.failed.as_ref() == Some(&choice) {
            return;
        }
        if !choice
            .resolve(
                self.primary_active_game_dir(),
                self.primary_save_candidates(),
            )
            .is_some_and(current_entry)
        {
            self.page_saves.failed = Some(choice);
            self.set_status(i18n::localize_str("主存档不可用"), true);
            return;
        }
        if !live {
            match load_save_god_fields(&choice.root, &choice.folder) {
                Ok(fields) => {
                    self.saved_disk_fields(&fields);
                    self.god_fields = Some(fields);
                }
                Err(err) => {
                    self.page_saves.failed = Some(choice);
                    self.set_status(err, true);
                    return;
                }
            }
        }
        self.save_config_editor
            .select(choice.root.clone(), choice.folder.clone());
        if self.show_advanced_editor {
            self.save_config_editor.load_if_needed();
        }
        self.page_saves.editor = Some(choice);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_defaults_keep_dirty_editor_and_live_telemetry_separate() {
        use crate::primary_save::{Catalog, Inputs, PrimaryGame, PrimarySave};
        let tmp =
            crate::util::TempPathGuard::new(crate::util::unique_temp_path("page_defaults", ""));
        let game = tmp.path().join("game");
        std::fs::create_dir_all(&game).unwrap();
        std::fs::write(game.join("Stardew Valley.dll"), "fixture").unwrap();
        let game = game.canonicalize().unwrap();
        let mut roots = Vec::new();
        for (root, money, day) in [("One", 150, 4), ("Two", 275, 19)] {
            let dir = tmp.path().join(root).join("Farm_123");
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("Farm_123"), format!("<SaveGame><player><name>Will</name><farmName>River</farmName><money>{money}</money></player><dayOfMonth>{day}</dayOfMonth></SaveGame>")).unwrap();
            roots.push(dir.parent().unwrap().canonicalize().unwrap());
        }
        let mut app = JunimoApp::new(&eframe::CreationContext::_new_kittest(
            egui::Context::default(),
        ));
        let second_game = game.parent().unwrap().join("GOG");
        std::fs::create_dir_all(&second_game).unwrap();
        std::fs::write(second_game.join("Stardew Valley.dll"), "fixture").unwrap();
        let catalog = Catalog::collect(
            Some(&game),
            vec![
                PrimaryGame {
                    game_dir: game.clone(),
                    name: "Game".into(),
                },
                PrimaryGame {
                    game_dir: second_game.clone(),
                    name: "GOG".into(),
                },
            ],
            roots.clone(),
        );
        app.primary_discovery = super::super::primary_defaults::Discovery::page_fixture(
            Inputs::new(&app.config, Some(game.clone())),
            catalog,
        );
        app.config.primary_save = Some(PrimarySave {
            game_dir: game.clone(),
            saves_root: roots[0].clone(),
            save_folder: "Farm_123".into(),
        });
        for page in [
            ActiveView::Dashboard,
            ActiveView::RightNow,
            ActiveView::Checkup,
            ActiveView::Predictor,
            ActiveView::Backup,
            ActiveView::P2p,
            ActiveView::Editor,
        ] {
            assert_eq!(app.page_entry(page).unwrap().saves_root, roots[0]);
        }
        app.config.primary_save.as_mut().unwrap().game_dir = second_game;
        for page in [
            ActiveView::Dashboard,
            ActiveView::RightNow,
            ActiveView::Checkup,
            ActiveView::Predictor,
        ] {
            assert_eq!(app.page_entry(page).unwrap().saves_root, roots[0]);
        }
        for page in [ActiveView::Editor, ActiveView::Backup, ActiveView::P2p] {
            assert!(app.page_entry(page).is_none());
        }
        assert_eq!(app.primary_active_game_dir(), Some(game.as_path()));
        app.config.primary_save.as_mut().unwrap().game_dir = game;
        app.view = ActiveView::Checkup;
        app.refresh_page_reports(false);
        let first = app.checkup_report.as_ref().unwrap();
        assert_eq!((first.money, first.day), (150, 4));
        app.view = ActiveView::Editor;
        app.prepare_editor_default();
        let second = crate::primary_save::read_entry(&roots[1], "Farm_123").unwrap();
        let mut original = app.god_fields.clone().unwrap();
        assert_eq!(original.money, 150);
        original.money = 999;
        app.god_fields = Some(original.clone());
        app.apply_page_save(second.clone(), false);
        assert_eq!(
            app.page_entry(ActiveView::Editor).unwrap().saves_root,
            roots[0]
        );
        app.suspend_disk_draft();
        app.prepare_editor_default();
        assert_eq!(app.god_fields.as_ref(), Some(&original));
        app.reload_disk_fields();
        app.apply_page_save(second, false);
        app.prepare_editor_default();
        assert_eq!(app.god_fields.as_ref().unwrap().money, 275);
        assert_eq!(
            app.page_entry(ActiveView::Checkup).unwrap().saves_root,
            roots[0]
        );
        app.view = ActiveView::Dashboard;
        app.cached_dashboards = vec![(
            CachedCompanionRecord {
                save_folder: "Farm_123".into(),
                save_mtime_secs: 10,
                cached_at_unix: 11,
                state: RawGameState {
                    save_folder: "Farm_123".into(),
                    ..Default::default()
                },
            },
            CacheFreshness::ExactMatch,
        )];
        assert!(
            app.page_cache().is_none(),
            "ambiguous cache must not cross roots"
        );
        app.view = ActiveView::RightNow;
        app.apply_page_save(
            crate::primary_save::read_entry(&roots[1], "Farm_123").unwrap(),
            false,
        );
        app.refresh_page_reports(false);
        let second = app.checkup_report.as_ref().unwrap();
        assert_eq!((second.money, second.day), (275, 19));
        app.view = ActiveView::Dashboard;
        std::fs::rename(&roots[0], tmp.path().join("detached")).unwrap();
        app.watch_page_mount();
        assert!(app.primary_scanning());
        let game = app.config.primary_save.as_ref().unwrap().game_dir.clone();
        let rescanned = Catalog::collect(
            Some(&game),
            vec![PrimaryGame {
                game_dir: game.clone(),
                name: "Game".into(),
            }],
            roots.clone(),
        );
        app.primary_discovery = super::super::primary_defaults::Discovery::page_fixture(
            Inputs::new(&app.config, Some(game.clone())),
            rescanned,
        );
        assert!(app.primary_folder_unique("Farm_123"));
        assert!(app.page_entry(ActiveView::Dashboard).is_none());
        assert_eq!(app.page_telemetry().0, CacheFreshness::SaveMissing);
        assert!(app.page_telemetry().1.is_none());
        app.refresh_page_reports(false);
        assert!(app.checkup_report.is_none() && app.predictor_report.is_none());
        app.companion.set_fixture_live_snapshot(
            RawGameState {
                is_loaded: true,
                save_folder: "Other_2".into(),
                ..Default::default()
            },
            Instant::now(),
        );
        let (freshness, actual) = app.page_telemetry();
        assert_eq!(freshness, CacheFreshness::Live);
        assert_eq!(actual.unwrap().save_folder, "Other_2");
        app.refresh_page_reports(true);
        assert!(app.checkup_selected_save.is_none());
        assert_eq!(
            app.config.primary_save.as_ref().unwrap().saves_root,
            roots[0]
        );
    }

    #[test]
    fn page_entry_detects_deleted_or_replaced_saves() {
        let fixture =
            crate::util::TempPathGuard::new(crate::util::unique_temp_path("page_save", ""));
        let path = fixture.path().join("Will_1");
        std::fs::create_dir_all(&path).unwrap();
        let xml = path.join("Will_1");
        let data =
            "<SaveGame><player><name>Will</name><farmName>River</farmName></player></SaveGame>";
        std::fs::write(&xml, data).unwrap();
        let entry =
            crate::primary_save::read_entry(&fixture.path().canonicalize().unwrap(), "Will_1")
                .unwrap();
        assert!(current_entry(&entry));
        std::fs::write(&xml, data.replace("River", "Lake")).unwrap();
        assert!(!current_entry(&entry));
        std::fs::remove_file(xml).unwrap();
        assert!(!current_entry(&entry));
    }

    #[test]
    fn page_choice_never_rebinds_to_a_namesake_or_another_install() {
        let mut saves = vec![PrimarySaveEntry {
            saves_root: "one".into(),
            save_folder: "Farm_1".into(),
            player_name: "Robin".into(),
            farm_name: "Oak".into(),
        }];
        let choice = Choice::new(Some(Path::new("game-a")), &saves[0]);
        saves.insert(
            0,
            PrimarySaveEntry {
                saves_root: "two".into(),
                ..saves[0].clone()
            },
        );
        assert_eq!(
            choice.resolve(Some(Path::new("game-a")), &saves),
            Some(&saves[1])
        );
        assert_eq!(choice.resolve(Some(Path::new("game-b")), &saves), None);
        assert_eq!(choice.resolve(Some(Path::new("game-a")), &saves[..1]), None);
    }
}
