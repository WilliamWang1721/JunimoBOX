//! A save root is not owned by a game installation. Only the user may pair them.
use crate::{
    config::AppConfig,
    mods::{normalize_game_dir, GamePaths},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrimarySave {
    pub game_dir: PathBuf,
    pub saves_root: PathBuf,
    pub save_folder: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrimarySaveEntry {
    pub saves_root: PathBuf,
    pub save_folder: String,
    pub player_name: String,
    pub farm_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrimaryGame {
    pub game_dir: PathBuf,
    pub name: String,
}

const PREF: &str = "primary-save.local.json";

impl PrimarySave {
    pub(crate) fn load(dir: &Path) -> Option<Self> {
        let path = dir.join(PREF);
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 65536 {
            return None;
        }
        serde_json::from_slice(&fs::read(path).ok()?).ok()
    }

    pub(crate) fn store(&self, dir: &Path) -> std::io::Result<()> {
        crate::config::atomic_write_private(&dir.join(PREF), serde_json::to_vec(self)?)
    }
}

#[derive(Default)]
pub(crate) struct Catalog {
    pub games: Vec<PrimaryGame>,
    pub saves: Vec<PrimarySaveEntry>,
    pub active: Option<PathBuf>,
    ambiguous: HashSet<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Inputs {
    active: Option<PathBuf>,
    configured: Vec<PrimaryGame>,
    extra: Vec<PathBuf>,
}

impl Inputs {
    pub fn new(config: &AppConfig, active: Option<PathBuf>) -> Self {
        let mut configured: Vec<_> = config
            .games
            .iter()
            .map(|g| PrimaryGame {
                game_dir: g.game_dir.clone(),
                name: g.name.clone(),
            })
            .collect();
        for path in [active.as_ref(), config.game_dir.as_ref()]
            .into_iter()
            .flatten()
        {
            configured.push(PrimaryGame {
                game_dir: path.clone(),
                name: String::new(),
            });
        }
        Self {
            active,
            configured,
            extra: config.extra_save_dirs.clone(),
        }
    }

    pub fn matches(&self, config: &AppConfig, active: Option<&Path>) -> bool {
        self.active.as_deref() == active
            && self.extra == config.extra_save_dirs
            && self
                .configured
                .iter()
                .map(|g| (&g.game_dir, g.name.as_str()))
                .eq(config
                    .games
                    .iter()
                    .map(|g| (&g.game_dir, g.name.as_str()))
                    .chain(
                        [self.active.as_ref(), config.game_dir.as_ref()]
                            .into_iter()
                            .flatten()
                            .map(|p| (p, "")),
                    ))
    }

    pub fn scan(mut self) -> Catalog {
        self.configured.extend(
            GamePaths::known_game_candidates()
                .into_iter()
                .map(|game_dir| PrimaryGame {
                    game_dir,
                    name: String::new(),
                }),
        );
        self.extra
            .extend(crate::backup::known_save_roots_for_restore());
        Catalog::collect(self.active.as_deref(), self.configured, self.extra)
    }
}

fn game_path(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let path = normalize_game_dir(path.to_owned()).canonicalize().ok()?;
    [
        "Stardew Valley.exe",
        "Stardew Valley",
        "StardewValley",
        "Stardew Valley.dll",
        "StardewModdingAPI",
        "StardewModdingAPI.exe",
    ]
    .iter()
    .any(|file| path.join(file).is_file())
    .then_some(path)
}

impl Catalog {
    pub(crate) fn collect(active: Option<&Path>, games: Vec<PrimaryGame>, roots: Vec<PathBuf>) -> Self {
        let mut out = Self {
            active: active.and_then(game_path),
            ..Self::default()
        };
        let mut seen = HashSet::new();
        for g in games {
            let Some(game_dir) = game_path(&g.game_dir) else {
                continue;
            };
            if seen.insert(game_dir.clone()) {
                let name = if g.name.trim().is_empty() {
                    AppConfig::infer_game_kind(&game_dir).label().to_owned()
                } else {
                    g.name
                };
                out.games.push(PrimaryGame { game_dir, name });
            }
        }
        seen.clear();
        let mut folders = HashSet::new();
        for root in roots.into_iter().filter(|p| p.is_absolute()) {
            let Ok(root) = root.canonicalize() else {
                continue;
            };
            if !seen.insert(root.clone()) {
                continue;
            }
            let Ok(entries) = fs::read_dir(&root) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(folder) = entry.file_name().into_string() else {
                    continue;
                };
                // A second unreadable save still makes folder-only caches ambiguous.
                if !folders.insert(folder.clone()) {
                    out.ambiguous.insert(folder.clone());
                }
                if let Some(save) = read_entry(&root, &folder) {
                    out.saves.push(save);
                }
            }
        }
        out.saves.sort_by(|a, b| {
            (&a.player_name, &a.farm_name, &a.saves_root, &a.save_folder).cmp(&(
                &b.player_name,
                &b.farm_name,
                &b.saves_root,
                &b.save_folder,
            ))
        });
        out
    }

    pub fn unique(&self, folder: &str) -> bool {
        !self.ambiguous.contains(folder) && self.saves.iter().any(|s| s.save_folder == folder)
    }

    pub fn resolve(&self, p: &PrimarySave) -> Option<&PrimarySaveEntry> {
        if !self.games.iter().any(|game| game.game_dir == p.game_dir) {
            return None;
        }
        self.saves
            .iter()
            .find(|s| s.saves_root == p.saves_root && s.save_folder == p.save_folder)
    }

    pub fn choice(&self, game: &Path, entry: &PrimarySaveEntry) -> Option<PrimarySave> {
        let p = PrimarySave {
            game_dir: game.to_owned(),
            saves_root: entry.saves_root.clone(),
            save_folder: entry.save_folder.clone(),
        };
        // Validate only a known pair. Never traverse a path from persisted JSON.
        if self.resolve(&p)? != entry
            || game_path(game)?.as_path() != game
            || entry.saves_root.canonicalize().ok()? != entry.saves_root
            || &read_entry(&entry.saves_root, &entry.save_folder)? != entry
        {
            return None;
        }
        Some(p)
    }
}

fn plain(path: &Path, directory: bool) -> bool {
    let Ok(meta) = path.symlink_metadata() else {
        return false;
    };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return false;
        }
    }
    if directory {
        meta.is_dir()
    } else {
        meta.is_file() && meta.len() != 0
    }
}

pub(crate) fn read_entry(root: &Path, folder: &str) -> Option<PrimarySaveEntry> {
    if folder.starts_with('.') || folder.contains(['/', '\\']) || folder.is_empty() {
        return None;
    }
    let dir = root.join(folder);
    let main = dir.join(folder);
    if !plain(&dir, true) || !plain(&main, false) {
        return None;
    }
    let (player_name, farm_name) = [dir.join("SaveGameInfo"), main].iter().find_map(|path| {
        if !plain(path, false) {
            return None;
        }
        let mut bytes = Vec::new();
        fs::File::open(path)
            .ok()?
            .take(1024 * 1024)
            .read_to_end(&mut bytes)
            .ok()?;
        names(&bytes)
    })?;
    Some(PrimarySaveEntry {
        saves_root: root.to_owned(),
        save_folder: folder.to_owned(),
        player_name,
        farm_name,
    })
}

// Read only the farmer's own fields, never the first pet, item or NPC named in XML.
fn names(bytes: &[u8]) -> Option<(String, String)> {
    use quick_xml::{escape::unescape, events::Event, Reader};
    let mut reader = Reader::from_reader(bytes);
    let mut stack = Vec::<Vec<u8>>::new();
    let (mut player, mut farm) = (None, None);
    loop {
        match reader.read_event().ok()? {
            Event::Start(e) => {
                let field = e.name();
                let owner = matches!(stack.as_slice(), [a] if a == b"Farmer")
                    || matches!(stack.as_slice(), [a,b] if a == b"SaveGame" && b == b"player");
                if owner && matches!(field.as_ref(), b"name" | b"farmName") {
                    let text = reader.read_text(field).ok()?;
                    let raw = text.decode().ok()?;
                    if raw.contains('<') || raw.len() > 1024 {
                        return None;
                    }
                    let value = unescape(raw.trim()).ok()?.into_owned();
                    if value.is_empty() {
                        return None;
                    }
                    if field.as_ref() == b"name" {
                        player = Some(value)
                    } else {
                        farm = Some(value)
                    }
                    if player.is_some() && farm.is_some() {
                        return Some((player?, farm?));
                    }
                } else {
                    if stack.len() >= 64 {
                        return None;
                    }
                    stack.push(field.as_ref().to_vec());
                }
            }
            Event::End(_) => {
                stack.pop()?;
                if stack.is_empty() {
                    return None;
                }
            }
            Event::Eof | Event::DocType(_) => return None,
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::{unique_temp_path, TempPathGuard};

    fn fixture() -> TempPathGuard {
        let tmp = TempPathGuard::new(unique_temp_path("primary_save_fixture", ""));
        fs::create_dir_all(tmp.path()).unwrap();
        tmp
    }
    fn game(base: &Path, name: &str) -> PrimaryGame {
        let game_dir = base.join(name);
        fs::create_dir_all(&game_dir).unwrap();
        fs::write(game_dir.join("Stardew Valley.dll"), "test marker").unwrap();
        PrimaryGame {
            game_dir,
            name: name.into(),
        }
    }

    const MAIN: &str =
        "<SaveGame><player><name>Will</name><farmName>River</farmName></player></SaveGame>";
    fn save(base: &Path, root: &str) -> PathBuf {
        let path = base.join(root);
        let dir = path.join("Will_456");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("Will_456"), MAIN).unwrap();
        fs::write(dir.join("SaveGameInfo"),"<Farmer><pet><name>Cat</name></pet><name>Will &amp; Mia</name><farmName>春天</farmName></Farmer>").unwrap();
        path.canonicalize().unwrap()
    }

    #[test]
    fn explicit_pairs_survive_roundtrip_without_binding_shared_saves_to_a_game() {
        let tmp = fixture();
        let first = game(tmp.path(), "Steam");
        let other = game(tmp.path(), "GOG");
        let root = save(tmp.path(), "Saves");
        let second = save(tmp.path(), "More");
        let catalog = Catalog::collect(
            Some(&first.game_dir),
            vec![first.clone(), first.clone(), other.clone()],
            vec![root.clone(), root.join("."), second.clone()],
        );
        assert_eq!(catalog.games.len(), 2);
        assert_eq!(catalog.saves.len(), 2);
        assert!(!catalog.unique("Will_456"));
        assert!(PrimarySave::load(tmp.path()).is_none());
        let entry = catalog
            .saves
            .iter()
            .find(|s| s.saves_root == second)
            .unwrap();
        assert_eq!(entry.player_name, "Will & Mia");
        assert_eq!(entry.farm_name, "春天");
        let chosen = catalog
            .choice(&other.game_dir.canonicalize().unwrap(), entry)
            .unwrap();
        assert_ne!(catalog.active, Some(chosen.game_dir.clone()));
        chosen.store(tmp.path()).unwrap();
        let persisted = PrimarySave::load(tmp.path()).unwrap();
        assert_eq!(persisted, chosen);
        assert_eq!(catalog.resolve(&persisted), Some(entry));
        let mut cfg = AppConfig::default();
        cfg.primary_save = Some(persisted);
        let json = serde_json::to_value(&cfg).unwrap();
        assert!(json.get("primary_save").is_none());
        assert_eq!(
            fs::read_to_string(second.join("Will_456/Will_456")).unwrap(),
            MAIN
        );
        fs::rename(&second, tmp.path().join("Moved")).unwrap();
        assert!(catalog.choice(&chosen.game_dir, entry).is_none());
        let fresh = Catalog::collect(None, vec![other.clone()], vec![root, second]);
        assert!(fresh.resolve(&chosen).is_none());
        assert!(fresh.unique("Will_456"));
        fs::write(tmp.path().join(PREF), "not json").unwrap();
        assert!(PrimarySave::load(tmp.path()).is_none());
    }

    #[test]
    fn rejects_stale_game_and_does_not_scan_arbitrary_nested_folders() {
        let tmp = fixture();
        let g = game(tmp.path(), "Native");
        let root = save(tmp.path(), "Saves");
        save(&root, "Nested");
        let c = Catalog::collect(None, vec![g.clone()], vec![root.clone()]);
        assert_eq!(c.saves.len(), 1);
        let mut choice = c.choice(&c.games[0].game_dir, &c.saves[0]).unwrap();
        choice.save_folder = "../Will_456".into();
        assert!(c.resolve(&choice).is_none());
        fs::rename(&g.game_dir, tmp.path().join("MovedGame")).unwrap();
        assert!(c.choice(&c.games[0].game_dir, &c.saves[0]).is_none());
        assert!(Catalog::collect(None, vec![g], vec![root]).games.is_empty());
    }

    #[test]
    fn read_only_metadata_fallback_checks_owner_and_skips_dtd_and_bad_xml() {
        let tmp = fixture();
        let root = save(tmp.path(), "Saves");
        fs::write(
            root.join("Will_456/SaveGameInfo"),
            "<Farmer><item><name>wrong</name></item></Farmer>",
        )
        .unwrap();
        let save = read_entry(&root, "Will_456").unwrap();
        assert_eq!(save.player_name, "Will");
        assert_eq!(save.farm_name, "River");
        assert!(
            names(b"<!DOCTYPE Farmer><Farmer><name>X</name><farmName>Y</farmName></Farmer>")
                .is_none()
        );
        assert!(names(b"<Farmer><name>X</name><farmName>").is_none());
        assert!(names(b"<Item><name>X</name><farmName>Y</farmName></Item>").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn dedupes_root_aliases_without_following_child_links() {
        use std::os::unix::fs::symlink;
        let tmp = fixture();
        let root = save(tmp.path(), "Saves");
        let alias = tmp.path().join("Alias");
        symlink(&root, &alias).unwrap();
        symlink(root.join("Will_456"), root.join("Copy")).unwrap();
        let c = Catalog::collect(None, vec![], vec![alias, root.clone()]);
        assert_eq!(c.saves.len(), 1);
        assert!(c.unique("Will_456"));
        fs::rename(root.join("Will_456/Will_456"), tmp.path().join("real")).unwrap();
        symlink(tmp.path().join("real"), root.join("Will_456/Will_456")).unwrap();
        assert!(read_entry(&root, "Will_456").is_none());
    }
}
