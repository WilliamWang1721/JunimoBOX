use super::*;
use crate::primary_save::{Catalog, Inputs, PrimaryGame, PrimarySaveEntry};

#[derive(Default)]
pub(super) struct Discovery {
    inputs: Option<Inputs>,
    catalog: Catalog,
    pending: Option<Receiver<Catalog>>,
}

impl JunimoApp {
    fn start_primary_scan(&mut self, inputs: Inputs) {
        let (tx, rx) = mpsc::channel();
        self.primary_discovery = Discovery {
            inputs: Some(inputs.clone()),
            pending: Some(rx),
            ..Default::default()
        };
        std::thread::spawn(move || {
            let _ = tx.send(inputs.scan());
        });
    }

    pub(super) fn poll_primary_saves(&mut self, ctx: &egui::Context) {
        if !self
            .primary_discovery
            .inputs
            .as_ref()
            .is_some_and(|inputs| inputs.matches(&self.config, self.paths.game_dir.as_deref()))
        {
            self.start_primary_scan(Inputs::new(&self.config, self.paths.game_dir.clone()));
        }
        if let Some(rx) = &self.primary_discovery.pending {
            match rx.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(120))
                }
                result => {
                    self.primary_discovery.catalog = result.unwrap_or_default();
                    self.primary_discovery.pending = None;
                }
            }
        }
    }

    pub(super) fn refresh_primary_saves(&mut self) {
        if !self.primary_scanning() {
            self.start_primary_scan(Inputs::new(&self.config, self.paths.game_dir.clone()));
        }
    }

    pub(super) fn primary_scanning(&self) -> bool {
        self.primary_discovery.inputs.is_none() || self.primary_discovery.pending.is_some()
    }

    pub(super) fn primary_games(&self) -> &[PrimaryGame] {
        &self.primary_discovery.catalog.games
    }
    pub(super) fn primary_save_candidates(&self) -> &[PrimarySaveEntry] {
        &self.primary_discovery.catalog.saves
    }
    pub(super) fn primary_active_game_dir(&self) -> Option<&Path> {
        self.primary_discovery.catalog.active.as_deref()
    }
    pub(super) fn selected_primary_save(&self) -> Option<&PrimarySaveEntry> {
        self.primary_discovery
            .catalog
            .resolve(self.config.primary_save.as_ref()?)
    }
    pub(super) fn primary_for_active_game(&self) -> Option<&PrimarySaveEntry> {
        if self.config.primary_save.as_ref()?.game_dir != self.primary_active_game_dir()? {
            return None;
        }
        self.selected_primary_save()
    }
    pub(super) fn primary_folder_unique(&self, folder: &str) -> bool {
        self.primary_discovery.catalog.unique(folder)
    }
    pub(super) fn set_primary_save(&mut self, game_dir: &Path, entry: &PrimarySaveEntry) -> bool {
        let Some(choice) = self.primary_discovery.catalog.choice(game_dir, entry) else {
            return false;
        };
        if choice.store(&AppConfig::data_root_dir()).is_err() {
            return false;
        }
        self.config.primary_save = Some(choice);
        true
    }
}

#[cfg(test)]
impl Discovery {
    pub(super) fn page_fixture(inputs: Inputs, catalog: Catalog) -> Self {
        Self { inputs: Some(inputs), catalog, pending: None }
    }
}
