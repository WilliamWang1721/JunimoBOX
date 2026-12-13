use crate::mods::{ModCategory, ModEntry};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;

// Clean-Room Mod Bisect Wizard (二分法崩溃定位器).
// Pairs with JunimoBOX Production VFS incremental switching to isolate crash/freeze/white-screen
// culprit mods in 7-11 rounds across 500-2,000+ modpacks, with crash-safe session persistence,
// dependency-aware framework pinning, undo support, and guaranteed one-click original config restore.

const BISECT_SESSION_FILE: &str = "bisect_session.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum BisectStatus {
    Testing,
    CulpritFound { culprit: String },
    ConflictOrIntermittent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BisectRoundRecord {
    pub round: usize,
    pub tested_count: usize,
    pub disabled_count: usize,
    pub verdict_crashed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct BisectStepSnapshot {
    round: usize,
    suspects: Vec<String>,
    cleared_mods: Vec<String>,
    current_test_half: Vec<String>,
    current_disabled_half: Vec<String>,
    status: BisectStatus,
    #[serde(default)]
    pinned_mods: Vec<String>,
    #[serde(default)]
    auto_pin_dependencies: bool,
    #[serde(default)]
    initial_suspect_count: usize,
    #[serde(default = "default_true")]
    pushed_history: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BisectSession {
    pub profile_id: String,
    pub profile_name: String,
    /// Exact original enabled mod list & load order to guarantee lossless restoration.
    pub original_enabled_mods: Vec<String>,
    pub auto_pin_dependencies: bool,
    pub pinned_mods: Vec<String>,
    pub suspects: Vec<String>,
    pub cleared_mods: Vec<String>,
    pub current_test_half: Vec<String>,
    pub current_disabled_half: Vec<String>,
    pub round: usize,
    pub initial_suspect_count: usize,
    pub status: BisectStatus,
    #[serde(default)]
    pub history: Vec<BisectRoundRecord>,
    #[serde(default)]
    undo_stack: Vec<BisectStepSnapshot>,
    #[serde(default)]
    pub last_vfs_elapsed_ms: Option<u64>,
    #[serde(default)]
    pub last_vfs_reused: usize,
    #[serde(default)]
    pub last_vfs_changed: usize,
    #[serde(default)]
    pub last_vfs_removed: usize,
}

/// Detect enabled mods that serve as core frameworks or required dependencies of other enabled mods.
pub fn detect_framework_dependencies(
    enabled_mods: &[String],
    installed_mods: &[ModEntry],
) -> Vec<String> {
    let enabled_set: HashSet<String> = enabled_mods.iter().map(|m| m.to_lowercase()).collect();
    let mut uid_to_dir: HashMap<String, String> = HashMap::new();
    let mut framework_dirs: HashSet<String> = HashSet::new();

    for m in installed_mods {
        let dir_low = m.dir_name.to_lowercase();
        if !enabled_set.contains(&dir_low) {
            continue;
        }
        if m.category == ModCategory::Framework {
            framework_dirs.insert(dir_low.clone());
        }
        for uid in &m.unique_ids {
            uid_to_dir.insert(uid.to_lowercase(), m.dir_name.clone());
        }
    }

    for m in installed_mods {
        let dir_low = m.dir_name.to_lowercase();
        if !enabled_set.contains(&dir_low) {
            continue;
        }
        for dep_uid in &m.required_deps {
            if let Some(provider_dir) = uid_to_dir.get(&dep_uid.to_lowercase()) {
                if !provider_dir.eq_ignore_ascii_case(&m.dir_name) {
                    framework_dirs.insert(provider_dir.to_lowercase());
                }
            }
        }
    }

    enabled_mods
        .iter()
        .filter(|m| framework_dirs.contains(&m.to_lowercase()))
        .cloned()
        .collect()
}

impl BisectSession {
    fn session_path() -> PathBuf {
        crate::config::AppConfig::data_root_dir().join(BISECT_SESSION_FILE)
    }

    pub fn load() -> Option<Self> {
        let raw = fs::read_to_string(Self::session_path()).ok()?;
        serde_json::from_str(&raw).ok()
    }

    pub fn save(&self) {
        let path = Self::session_path();
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = crate::config::atomic_write(&path, json);
        }
    }

    pub fn clear_saved() {
        let path = Self::session_path();
        if path.is_file() {
            let _ = fs::remove_file(path);
        }
    }

    /// Start a new Mod Bisect session from the active profile's enabled mod list.
    pub fn start(
        profile_id: String,
        profile_name: String,
        original_enabled_mods: Vec<String>,
        installed_mods: &[ModEntry],
        auto_pin_dependencies: bool,
    ) -> Result<Self, String> {
        if original_enabled_mods.len() < 2 {
            return Err("当前方案已启用的 Mod 少于 2 个，无需二分排查".into());
        }

        let mut pinned_mods = if auto_pin_dependencies {
            detect_framework_dependencies(&original_enabled_mods, installed_mods)
        } else {
            Vec::new()
        };

        let mut pinned_set: HashSet<String> =
            pinned_mods.iter().map(|m| m.to_lowercase()).collect();
        let mut suspects: Vec<String> = original_enabled_mods
            .iter()
            .filter(|m| !pinned_set.contains(&m.to_lowercase()))
            .cloned()
            .collect();

        // If every enabled mod is a framework/dependency (or only 1 non-framework left),
        // fall back to bisecting all enabled mods so the wizard can still run.
        if suspects.len() < 2 {
            pinned_mods.clear();
            pinned_set.clear();
            suspects = original_enabled_mods.clone();
        }
        let _ = pinned_set;

        let initial_suspect_count = suspects.len();
        let mid = suspects.len() / 2;
        let current_test_half = suspects[..mid].to_vec();
        let current_disabled_half = suspects[mid..].to_vec();

        let session = Self {
            profile_id,
            profile_name,
            original_enabled_mods,
            auto_pin_dependencies,
            pinned_mods,
            suspects,
            cleared_mods: Vec::new(),
            current_test_half,
            current_disabled_half,
            round: 1,
            initial_suspect_count,
            status: BisectStatus::Testing,
            history: Vec::new(),
            undo_stack: Vec::new(),
            last_vfs_elapsed_ms: None,
            last_vfs_reused: 0,
            last_vfs_changed: 0,
            last_vfs_removed: 0,
        };
        session.save();
        Ok(session)
    }

    pub fn estimated_total_rounds(&self) -> usize {
        if self.initial_suspect_count <= 1 {
            return 1;
        }
        (self.initial_suspect_count as f64).log2().ceil() as usize
    }

    pub fn remaining_estimated_rounds(&self) -> usize {
        if self.status != BisectStatus::Testing || self.suspects.len() <= 1 {
            return 0;
        }
        (self.suspects.len() as f64).log2().ceil() as usize
    }

    pub fn progress_ratio(&self) -> f32 {
        if self.status != BisectStatus::Testing {
            return 1.0;
        }
        if self.initial_suspect_count <= 1 {
            return 1.0;
        }
        let eliminated = self
            .initial_suspect_count
            .saturating_sub(self.suspects.len());
        (eliminated as f32 / (self.initial_suspect_count - 1) as f32).clamp(0.0, 1.0)
    }

    /// Compute the exact ordered mod list to project into `BisectMods` for the current round,
    /// preserving original load order and optionally pulling in transitive required dependencies.
    pub fn active_mods_for_current_round(&self, installed_mods: &[ModEntry]) -> Vec<String> {
        let mut active: HashSet<String> = self
            .pinned_mods
            .iter()
            .chain(self.current_test_half.iter())
            .map(|m| m.to_lowercase())
            .collect();

        if self.auto_pin_dependencies {
            self.expand_transitive_deps(&mut active, installed_mods);
        }

        self.original_enabled_mods
            .iter()
            .filter(|m| active.contains(&m.to_lowercase()))
            .cloned()
            .collect()
    }

    /// Compute a minimal verification mod list containing only the culprit (+ pinned/required deps).
    pub fn active_mods_for_culprit_verify(
        &self,
        culprit: &str,
        installed_mods: &[ModEntry],
    ) -> Vec<String> {
        let mut active: HashSet<String> = self
            .pinned_mods
            .iter()
            .map(|m| m.to_lowercase())
            .collect();
        active.insert(culprit.to_lowercase());
        self.expand_transitive_deps(&mut active, installed_mods);
        self.original_enabled_mods
            .iter()
            .filter(|m| active.contains(&m.to_lowercase()))
            .cloned()
            .collect()
    }

    fn expand_transitive_deps(
        &self,
        active: &mut HashSet<String>,
        installed_mods: &[ModEntry],
    ) {
        let orig_set: HashSet<String> = self
            .original_enabled_mods
            .iter()
            .map(|m| m.to_lowercase())
            .collect();
        let mut uid_to_dir: HashMap<String, String> = HashMap::new();
        let mut dir_to_deps: HashMap<String, Vec<String>> = HashMap::new();

        for m in installed_mods {
            let dir_low = m.dir_name.to_lowercase();
            if !orig_set.contains(&dir_low) {
                continue;
            }
            for uid in &m.unique_ids {
                uid_to_dir.insert(uid.to_lowercase(), dir_low.clone());
            }
            dir_to_deps.insert(dir_low, m.required_deps.clone());
        }

        let mut queue: VecDeque<String> = active.iter().cloned().collect();
        while let Some(cur_dir) = queue.pop_front() {
            if let Some(deps) = dir_to_deps.get(&cur_dir) {
                for dep_uid in deps {
                    if let Some(provider_dir) = uid_to_dir.get(&dep_uid.to_lowercase()) {
                        if active.insert(provider_dir.clone()) {
                            queue.push_back(provider_dir.clone());
                        }
                    }
                }
            }
        }
    }

    /// Record the user's verdict for the current round (`crashed = true` or `false` for normal).
    pub fn report_verdict(&mut self, crashed: bool) {
        if self.status != BisectStatus::Testing {
            return;
        }

        self.undo_stack.push(BisectStepSnapshot {
            round: self.round,
            suspects: self.suspects.clone(),
            cleared_mods: self.cleared_mods.clone(),
            current_test_half: self.current_test_half.clone(),
            current_disabled_half: self.current_disabled_half.clone(),
            status: self.status.clone(),
            pinned_mods: self.pinned_mods.clone(),
            auto_pin_dependencies: self.auto_pin_dependencies,
            initial_suspect_count: self.initial_suspect_count,
            pushed_history: true,
        });

        self.history.push(BisectRoundRecord {
            round: self.round,
            tested_count: self.current_test_half.len(),
            disabled_count: self.current_disabled_half.len(),
            verdict_crashed: crashed,
        });

        if crashed {
            self.cleared_mods.append(&mut self.current_disabled_half);
            self.suspects = std::mem::take(&mut self.current_test_half);
        } else {
            self.cleared_mods.append(&mut self.current_test_half);
            self.suspects = std::mem::take(&mut self.current_disabled_half);
        }

        match self.suspects.len() {
            0 => {
                self.status = BisectStatus::ConflictOrIntermittent;
                self.current_test_half.clear();
                self.current_disabled_half.clear();
            }
            1 => {
                let culprit = self.suspects[0].clone();
                self.status = BisectStatus::CulpritFound { culprit };
                self.current_test_half = self.suspects.clone();
                self.current_disabled_half.clear();
            }
            n => {
                self.round += 1;
                let mid = n / 2;
                self.current_test_half = self.suspects[..mid].to_vec();
                self.current_disabled_half = self.suspects[mid..].to_vec();
            }
        }

        self.save();
    }

    /// Undo the most recent verdict or pinned-pool expansion and restore the exact previous state.
    pub fn undo_last_round(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        if prev.pushed_history {
            let _ = self.history.pop();
        }
        self.round = prev.round;
        self.suspects = prev.suspects;
        self.cleared_mods = prev.cleared_mods;
        self.current_test_half = prev.current_test_half;
        self.current_disabled_half = prev.current_disabled_half;
        self.status = prev.status;
        self.pinned_mods = prev.pinned_mods;
        self.auto_pin_dependencies = prev.auto_pin_dependencies;
        if prev.initial_suspect_count > 0 {
            self.initial_suspect_count = prev.initial_suspect_count;
        }
        self.save();
        true
    }

    /// Swap the active and disabled halves of the current round (useful for checking 2-mod conflicts).
    pub fn swap_test_half(&mut self) {
        if self.status != BisectStatus::Testing {
            return;
        }
        std::mem::swap(&mut self.current_test_half, &mut self.current_disabled_half);
        self.save();
    }

    /// Move all pinned framework mods into the suspect pool and restart halving (if a framework is suspected).
    pub fn include_pinned_in_bisect(&mut self) {
        if self.pinned_mods.is_empty() {
            return;
        }
        self.undo_stack.push(BisectStepSnapshot {
            round: self.round,
            suspects: self.suspects.clone(),
            cleared_mods: self.cleared_mods.clone(),
            current_test_half: self.current_test_half.clone(),
            current_disabled_half: self.current_disabled_half.clone(),
            status: self.status.clone(),
            pinned_mods: self.pinned_mods.clone(),
            auto_pin_dependencies: self.auto_pin_dependencies,
            initial_suspect_count: self.initial_suspect_count,
            pushed_history: false,
        });
        let mut combined: Vec<String> = std::mem::take(&mut self.pinned_mods);
        combined.append(&mut self.suspects);
        self.auto_pin_dependencies = false;
        self.suspects = combined;
        self.initial_suspect_count = self.suspects.len();
        self.status = BisectStatus::Testing;
        if self.suspects.len() >= 2 {
            let mid = self.suspects.len() / 2;
            self.current_test_half = self.suspects[..mid].to_vec();
            self.current_disabled_half = self.suspects[mid..].to_vec();
        }
        self.save();
    }

    pub fn record_vfs_switch(&mut self, summary: &crate::vfs::VfsSummary) {
        self.last_vfs_elapsed_ms = Some(summary.elapsed_ms);
        self.last_vfs_reused = summary.reused_files;
        self.last_vfs_changed = summary.added_or_updated_files;
        self.last_vfs_removed = summary.removed_files;
        self.save();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// Return the original enabled mod list, optionally with the locked culprit removed.
    pub fn restored_enabled_mods(&self, disable_culprit: Option<&str>) -> Vec<String> {
        match disable_culprit {
            Some(bad) => self
                .original_enabled_mods
                .iter()
                .filter(|m| !m.eq_ignore_ascii_case(bad))
                .cloned()
                .collect(),
            None => self.original_enabled_mods.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_mod(dir: &str, uid: &str, deps: &[&str], category: ModCategory) -> ModEntry {
        ModEntry {
            dir_name: dir.to_string(),
            path: PathBuf::from(dir),
            enabled: true,
            name: dir.to_string(),
            author: "Tester".to_string(),
            version: "1.0.0".to_string(),
            description: String::new(),
            unique_ids: vec![uid.to_string()],
            required_deps: deps.iter().map(|d| d.to_string()).collect(),
            missing_deps: Vec::new(),
            nexus_id: None,
            cover_nexus_id: None,
            category,
            translations: Vec::new(),
            attached_translations: Vec::new(),
            is_unmatched_translation: false,
            search_haystack: String::new(),
            has_config_json: false,
            has_previewable_skins: false,
            modified_unix: 0,
        }
    }

    #[test]
    fn bisects_1000_mods_within_10_rounds_and_locks_exact_culprit() {
        let total = 1000usize;
        let culprit = "Mod_0739".to_string();
        let enabled: Vec<String> = (0..total).map(|i| format!("Mod_{i:04}")).collect();
        let installed: Vec<ModEntry> = enabled
            .iter()
            .map(|d| make_mod(d, d, &[], ModCategory::Other))
            .collect();

        let mut session = BisectSession::start(
            "default".into(),
            "默认方案".into(),
            enabled.clone(),
            &installed,
            true,
        )
        .unwrap();
        assert_eq!(session.estimated_total_rounds(), 10);

        let mut steps = 0usize;
        while session.status == BisectStatus::Testing {
            let active = session.active_mods_for_current_round(&installed);
            let crashed = active.iter().any(|m| m == &culprit);
            session.report_verdict(crashed);
            steps += 1;
            assert!(steps <= 10, "exceeded 10 rounds for 1000 mods");
        }

        assert_eq!(
            session.status,
            BisectStatus::CulpritFound {
                culprit: culprit.clone()
            }
        );

        let restored_clean = session.restored_enabled_mods(Some(&culprit));
        assert_eq!(restored_clean.len(), total - 1);
        assert!(!restored_clean.contains(&culprit));
        assert_eq!(session.restored_enabled_mods(None), enabled);
        BisectSession::clear_saved();
    }

    #[test]
    fn pins_framework_dependencies_and_supports_undo() {
        let installed = vec![
            make_mod("ContentPatcher", "Pathoschild.ContentPatcher", &[], ModCategory::Framework),
            make_mod("PackA", "Author.PackA", &["Pathoschild.ContentPatcher"], ModCategory::Expansion),
            make_mod("PackB", "Author.PackB", &["Pathoschild.ContentPatcher"], ModCategory::Expansion),
            make_mod("PackC", "Author.PackC", &["Pathoschild.ContentPatcher"], ModCategory::Expansion),
        ];
        let enabled: Vec<String> = installed.iter().map(|m| m.dir_name.clone()).collect();

        let mut session = BisectSession::start(
            "default".into(),
            "测试".into(),
            enabled,
            &installed,
            true,
        )
        .unwrap();

        assert_eq!(session.pinned_mods, vec!["ContentPatcher".to_string()]);
        assert_eq!(session.suspects.len(), 3);

        let round1_active = session.active_mods_for_current_round(&installed);
        assert_eq!(round1_active[0], "ContentPatcher");

        let before_suspects = session.suspects.clone();
        session.report_verdict(false);
        assert_ne!(session.suspects, before_suspects);
        assert!(session.can_undo());
        assert!(session.undo_last_round());
        assert_eq!(session.suspects, before_suspects);
        assert_eq!(session.round, 1);
        BisectSession::clear_saved();
    }

    #[test]
    fn undo_after_include_pinned_restores_pinned_and_preserves_history() {
        let mods = vec![
            make_mod("ContentPatcher", "Pathoschild.ContentPatcher", &[], ModCategory::Framework),
            make_mod("ModA", "A.A", &["Pathoschild.ContentPatcher"], ModCategory::Utility),
            make_mod("ModB", "B.B", &["Pathoschild.ContentPatcher"], ModCategory::Utility),
            make_mod("ModC", "C.C", &["Pathoschild.ContentPatcher"], ModCategory::Utility),
        ];
        let enabled: Vec<String> = mods.iter().map(|m| m.dir_name.clone()).collect();
        let mut sess = BisectSession::start("p1".into(), "Default".into(), enabled, &mods, true).unwrap();
        assert_eq!(sess.pinned_mods, vec!["ContentPatcher".to_string()]);
        sess.report_verdict(false);
        assert_eq!(sess.history.len(), 1);
        let prev_suspects = sess.suspects.clone();
        let prev_initial = sess.initial_suspect_count;

        sess.include_pinned_in_bisect();
        assert!(sess.pinned_mods.is_empty());
        assert!(!sess.auto_pin_dependencies);
        assert_eq!(sess.history.len(), 1);

        assert!(sess.undo_last_round());
        assert_eq!(sess.pinned_mods, vec!["ContentPatcher".to_string()]);
        assert!(sess.auto_pin_dependencies);
        assert_eq!(sess.suspects, prev_suspects);
        assert_eq!(sess.initial_suspect_count, prev_initial);
        assert_eq!(sess.history.len(), 1);
    }
}
