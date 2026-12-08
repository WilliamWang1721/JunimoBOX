//! Bundled release changelog loader (`assets/changelog.json`, auto-populated by GitHub Actions).

use serde::{Deserialize, Serialize};

const BUNDLED_CHANGELOG_JSON: &str = include_str!("../assets/changelog.json");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangelogSection {
    pub title: String,
    pub items: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangelogEntry {
    pub version: String,
    pub date: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub sections: Vec<ChangelogSection>,
}

pub fn load_bundled_changelog() -> Vec<ChangelogEntry> {
    serde_json::from_str::<Vec<ChangelogEntry>>(BUNDLED_CHANGELOG_JSON).unwrap_or_default()
}
