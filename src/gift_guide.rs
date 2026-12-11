//! Villager gift preference helper: Wiki-backed (via existing `wiki` sources & cache)
//! with a built-in Stardew Valley 1.6 fallback table for all 34 vanilla villagers so
//! offline / Cloudflare-blocked sessions still work immediately.

use crate::companion::{RawNpcInfo, RawOwnedItem};
use crate::config::AppConfig;
use crate::wiki::{self, WikiFetchConfig, WikiLang, WikiSource};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

const CACHE_FILE_NAME: &str = "gift_prefs_v1.json";
const AUTO_SYNC_TTL_SECS: u64 = 7 * 24 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct GiftItem {
    #[serde(default)]
    pub en: String,
    #[serde(default)]
    pub zh: String,
}

impl GiftItem {
    pub fn pair(en: &str, zh: &str) -> Self {
        Self {
            en: en.to_string(),
            zh: zh.to_string(),
        }
    }

    pub fn label(&self, prefer_zh: bool) -> &str {
        if prefer_zh {
            if !self.zh.is_empty() {
                &self.zh
            } else {
                &self.en
            }
        } else if !self.en.is_empty() {
            &self.en
        } else {
            &self.zh
        }
    }

    pub fn matches_query(&self, q_lower: &str) -> bool {
        (!self.zh.is_empty() && self.zh.to_lowercase().contains(q_lower))
            || (!self.en.is_empty() && self.en.to_lowercase().contains(q_lower))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NpcGiftPrefs {
    pub npc_key: String,
    #[serde(default)]
    pub zh_name: String,
    #[serde(default)]
    pub loved: Vec<GiftItem>,
    #[serde(default)]
    pub liked: Vec<GiftItem>,
    #[serde(default)]
    pub hated_universals: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GiftDataSource {
    Builtin,
    WikiDiskCache,
    WikiLive,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DiskGiftCache {
    synced_at: u64,
    source_id: String,
    npcs: HashMap<String, NpcGiftPrefs>,
}

#[derive(Debug, Clone)]
pub struct GiftCatalog {
    by_key: HashMap<String, NpcGiftPrefs>,
    zh_to_key: HashMap<String, String>,
    item_zh_to_en: HashMap<String, String>,
    item_en_to_zh: HashMap<String, String>,
    pub source: GiftDataSource,
    pub synced_at: u64,
}

#[derive(Debug, Clone, Default)]
pub struct OwnedItemIndex {
    by_name: HashMap<String, (i32, i32)>,
}

#[derive(Debug, Clone)]
pub struct ResolvedGift {
    pub label: String,
    pub bag_count: i32,
    pub chest_count: i32,
    pub is_universal: bool,
}

impl ResolvedGift {
    pub fn is_owned(&self) -> bool {
        self.bag_count > 0 || self.chest_count > 0
    }
}

#[derive(Debug, Clone, Default)]
pub struct ResolvedNpcGifts {
    pub loved: Vec<ResolvedGift>,
    pub liked: Vec<ResolvedGift>,
    pub has_loved_in_bag: bool,
    pub has_loved_in_chest: bool,
}

impl ResolvedNpcGifts {
    pub fn has_any_loved_owned(&self) -> bool {
        self.has_loved_in_bag || self.has_loved_in_chest
    }
}

/// Returns true if the villager can still receive a gift today under Stardew Valley rules
/// (not gifted today, and either <2 gifts this week, birthday today, or married to player).
pub fn can_gift_today(npc: &RawNpcInfo) -> bool {
    npc.gifts_today == 0
        && (npc.gifts_this_week < 2
            || npc.is_birthday_today
            || npc.status.eq_ignore_ascii_case("Married"))
}

impl OwnedItemIndex {
    pub fn from_raw(items: &[RawOwnedItem]) -> Self {
        let mut by_name: HashMap<String, (i32, i32)> = HashMap::with_capacity(items.len() * 2);
        for it in items {
            if it.bag_count <= 0 && it.chest_count <= 0 {
                continue;
            }
            let n = normalize_key(&it.name);
            let d = normalize_key(&it.display_name);
            if !n.is_empty() {
                let e = by_name.entry(n.clone()).or_insert((0, 0));
                e.0 += it.bag_count;
                e.1 += it.chest_count;
            }
            if !d.is_empty() && d != n {
                let e = by_name.entry(d).or_insert((0, 0));
                e.0 += it.bag_count;
                e.1 += it.chest_count;
            }
        }
        Self { by_name }
    }

    pub fn lookup(&self, item: &GiftItem) -> (i32, i32) {
        if !item.en.is_empty() {
            if let Some(&c) = self.by_name.get(&normalize_key(&item.en)) {
                return c;
            }
        }
        if !item.zh.is_empty() {
            if let Some(&c) = self.by_name.get(&normalize_key(&item.zh)) {
                return c;
            }
        }
        (0, 0)
    }

    pub fn is_empty(&self) -> bool {
        self.by_name.is_empty()
    }
}

fn normalize_key(s: &str) -> String {
    s.trim().to_lowercase()
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn cache_path() -> PathBuf {
    wiki::wiki_cache_root().join(CACHE_FILE_NAME)
}

impl GiftCatalog {
    pub fn builtin() -> Self {
        let mut by_key = HashMap::new();
        let mut zh_to_key = HashMap::new();
        let mut item_zh_to_en = HashMap::new();
        let mut item_en_to_zh = HashMap::new();

        for (en, zh) in universal_loved_pairs() {
            item_zh_to_en.insert(normalize_key(zh), (*en).to_string());
            item_en_to_zh.insert(normalize_key(en), (*zh).to_string());
        }

        for p in builtin_villager_prefs() {
            for it in p.loved.iter().chain(p.liked.iter()) {
                if !it.en.is_empty() && !it.zh.is_empty() {
                    item_zh_to_en.entry(normalize_key(&it.zh)).or_insert_with(|| it.en.clone());
                    item_en_to_zh.entry(normalize_key(&it.en)).or_insert_with(|| it.zh.clone());
                }
            }
            let k = normalize_key(&p.npc_key);
            if !p.zh_name.is_empty() {
                zh_to_key.insert(normalize_key(&p.zh_name), k.clone());
            }
            by_key.insert(k, p);
        }

        Self {
            by_key,
            zh_to_key,
            item_zh_to_en,
            item_en_to_zh,
            source: GiftDataSource::Builtin,
            synced_at: 0,
        }
    }

    pub fn load_or_builtin() -> Self {
        let mut cat = Self::builtin();
        if let Ok(text) = fs::read_to_string(cache_path()) {
            if let Ok(disk) = serde_json::from_str::<DiskGiftCache>(&text) {
                if !disk.npcs.is_empty() {
                    cat.merge_wiki_npcs(disk.npcs);
                    cat.source = GiftDataSource::WikiDiskCache;
                    cat.synced_at = disk.synced_at;
                }
            }
        }
        cat
    }

    pub fn merge_wiki_npcs(&mut self, incoming: HashMap<String, NpcGiftPrefs>) {
        for (raw_k, mut prefs) in incoming {
            let k = normalize_key(&raw_k);
            // Preserve bilingual item mappings and universal-love exceptions from builtin
            if let Some(existing) = self.by_key.get(&k) {
                if prefs.zh_name.is_empty() {
                    prefs.zh_name = existing.zh_name.clone();
                }
                if prefs.hated_universals.is_empty() {
                    prefs.hated_universals = existing.hated_universals.clone();
                }
                if prefs.loved.is_empty() {
                    prefs.loved = existing.loved.clone();
                }
                if prefs.liked.is_empty() {
                    prefs.liked = existing.liked.clone();
                }
            }
            if !prefs.zh_name.is_empty() {
                self.zh_to_key.insert(normalize_key(&prefs.zh_name), k.clone());
            }
            self.by_key.insert(k, prefs);
        }
    }

    pub fn all_npcs(&self) -> impl Iterator<Item = &NpcGiftPrefs> {
        self.by_key.values()
    }

    pub fn all_items(&self) -> impl Iterator<Item = (&str, &str)> {
        self.item_en_to_zh.iter().map(|(en, zh)| (en.as_str(), zh.as_str()))
    }

    pub fn lookup(&self, npc_key: &str, display_name: &str) -> Option<&NpcGiftPrefs> {
        let k = normalize_key(npc_key);
        if let Some(p) = self.by_key.get(&k) {
            return Some(p);
        }
        let d = normalize_key(display_name);
        if let Some(p) = self.by_key.get(&d) {
            return Some(p);
        }
        if let Some(mapped) = self.zh_to_key.get(&d).or_else(|| self.zh_to_key.get(&k)) {
            return self.by_key.get(mapped);
        }
        None
    }

    pub fn resolve_npc_gifts(
        &self,
        npc: &RawNpcInfo,
        owned: &OwnedItemIndex,
        prefer_zh: bool,
    ) -> ResolvedNpcGifts {
        let Some(prefs) = self.lookup(&npc.name, &npc.display_name) else {
            return ResolvedNpcGifts::default();
        };

        let mut loved = Vec::with_capacity(prefs.loved.len() + 2);
        let mut seen_loved = HashSet::new();
        let mut has_loved_in_bag = false;
        let mut has_loved_in_chest = false;

        for it in &prefs.loved {
            let (bag, chest) = owned.lookup(it);
            if bag > 0 {
                has_loved_in_bag = true;
            }
            if chest > 0 {
                has_loved_in_chest = true;
            }
            let lbl = it.label(prefer_zh).to_string();
            seen_loved.insert(normalize_key(&it.en));
            seen_loved.insert(normalize_key(&it.zh));
            loved.push(ResolvedGift {
                label: lbl,
                bag_count: bag,
                chest_count: chest,
                is_universal: false,
            });
        }

        // Only surface Universal Loved items when the player actually owns them (and NPC doesn't hate them)
        if !owned.is_empty() {
            for (u_en, u_zh) in universal_loved_pairs() {
                if prefs.hated_universals.iter().any(|h| h.eq_ignore_ascii_case(u_en)) {
                    continue;
                }
                if seen_loved.contains(&normalize_key(u_en)) {
                    continue;
                }
                let gi = GiftItem::pair(u_en, u_zh);
                let (bag, chest) = owned.lookup(&gi);
                if bag > 0 || chest > 0 {
                    if bag > 0 {
                        has_loved_in_bag = true;
                    }
                    if chest > 0 {
                        has_loved_in_chest = true;
                    }
                    loved.push(ResolvedGift {
                        label: gi.label(prefer_zh).to_string(),
                        bag_count: bag,
                        chest_count: chest,
                        is_universal: true,
                    });
                }
            }
        }

        loved.sort_by(|a, b| {
            (b.bag_count > 0)
                .cmp(&(a.bag_count > 0))
                .then_with(|| (b.chest_count > 0).cmp(&(a.chest_count > 0)))
                .then_with(|| a.is_universal.cmp(&b.is_universal))
        });

        let mut liked = Vec::with_capacity(prefs.liked.len());
        for it in &prefs.liked {
            let (bag, chest) = owned.lookup(it);
            liked.push(ResolvedGift {
                label: it.label(prefer_zh).to_string(),
                bag_count: bag,
                chest_count: chest,
                is_universal: false,
            });
        }
        liked.sort_by(|a, b| {
            (b.bag_count > 0)
                .cmp(&(a.bag_count > 0))
                .then_with(|| (b.chest_count > 0).cmp(&(a.chest_count > 0)))
        });

        ResolvedNpcGifts {
            loved,
            liked,
            has_loved_in_bag,
            has_loved_in_chest,
        }
    }

    /// Formats a concise "what to bring" gift recommendation for a birthday NPC.
    pub fn birthday_recommendation(
        &self,
        npc_key: &str,
        display_name: &str,
        owned: &OwnedItemIndex,
        prefer_zh: bool,
    ) -> Option<String> {
        let prefs = self.lookup(npc_key, display_name)?;
        let dummy = RawNpcInfo {
            name: prefs.npc_key.clone(),
            display_name: display_name.to_string(),
            ..Default::default()
        };
        let resolved = self.resolve_npc_gifts(&dummy, owned, prefer_zh);
        let sep = if prefer_zh { "、" } else { ", " };

        let owned_loved: Vec<String> = resolved
            .loved
            .iter()
            .filter(|g| g.is_owned())
            .take(2)
            .map(|g| format_gift_with_stock(g, prefer_zh))
            .collect();
        if !owned_loved.is_empty() {
            return Some(owned_loved.join(sep));
        }

        let owned_liked: Vec<String> = resolved
            .liked
            .iter()
            .filter(|g| g.is_owned())
            .take(1)
            .map(|g| format_gift_with_stock(g, prefer_zh))
            .collect();
        let top_loved: Vec<String> = resolved
            .loved
            .iter()
            .take(if owned_liked.is_empty() { 3 } else { 2 })
            .map(|g| g.label.clone())
            .collect();

        if !owned_liked.is_empty() && !top_loved.is_empty() {
            let loved_lbl = if prefer_zh { "最爱" } else { "Loved" };
            return Some(format!("{} | {loved_lbl}: {}", owned_liked[0], top_loved.join(sep)));
        }
        if !top_loved.is_empty() {
            return Some(top_loved.join(sep));
        }
        None
    }

    /// Resolves the best Wiki page title for a villager in the requested Wiki language.
    pub fn wiki_page_title(&self, npc: &RawNpcInfo, lang: WikiLang) -> String {
        match lang {
            WikiLang::Zh => self
                .lookup(&npc.name, &npc.display_name)
                .filter(|p| !p.zh_name.is_empty())
                .map(|p| p.zh_name.clone())
                .unwrap_or_else(|| {
                    if !npc.display_name.is_empty() {
                        npc.display_name.clone()
                    } else {
                        npc.name.clone()
                    }
                }),
            WikiLang::En => {
                if !npc.name.is_empty() {
                    npc.name.clone()
                } else {
                    npc.display_name.clone()
                }
            }
        }
    }

    pub fn matches_npc_gift_query(&self, npc: &RawNpcInfo, q_lower: &str) -> bool {
        let Some(prefs) = self.lookup(&npc.name, &npc.display_name) else {
            return false;
        };
        prefs
            .loved
            .iter()
            .chain(prefs.liked.iter())
            .any(|g| g.matches_query(q_lower))
    }

    fn enrich_item(&self, text: &str, is_zh: bool) -> GiftItem {
        let clean = text.trim();
        let key = normalize_key(clean);
        if is_zh {
            let en = self.item_zh_to_en.get(&key).cloned().unwrap_or_default();
            GiftItem {
                en,
                zh: clean.to_string(),
            }
        } else {
            let zh = self.item_en_to_zh.get(&key).cloned().unwrap_or_default();
            GiftItem {
                en: clean.to_string(),
                zh,
            }
        }
    }
}

fn format_gift_with_stock(g: &ResolvedGift, prefer_zh: bool) -> String {
    if g.bag_count > 0 {
        if prefer_zh {
            format!("{}[背包×{}]", g.label, g.bag_count)
        } else {
            format!("{} [Bag×{}]", g.label, g.bag_count)
        }
    } else if g.chest_count > 0 {
        if prefer_zh {
            format!("{}[箱×{}]", g.label, g.chest_count)
        } else {
            format!("{} [Chest×{}]", g.label, g.chest_count)
        }
    } else {
        g.label.clone()
    }
}

// ==================== Async Wiki Sync Controller ====================

struct SyncOutcome {
    npcs: HashMap<String, NpcGiftPrefs>,
    source_id: String,
    synced_at: u64,
}

pub struct GiftGuideState {
    pub catalog: GiftCatalog,
    sync_rx: Option<Receiver<Result<SyncOutcome, String>>>,
    pub syncing: bool,
    pub last_status: Option<String>,
    auto_sync_attempted: bool,
}

impl GiftGuideState {
    pub fn new() -> Self {
        Self {
            catalog: GiftCatalog::load_or_builtin(),
            sync_rx: None,
            syncing: false,
            last_status: None,
            auto_sync_attempted: false,
        }
    }

    /// Triggers one silent background Wiki sync if no recent Wiki cache exists.
    pub fn maybe_auto_sync(&mut self, cfg: &AppConfig) {
        if self.auto_sync_attempted || self.syncing {
            return;
        }
        self.auto_sync_attempted = true;
        let fresh = self.catalog.source != GiftDataSource::Builtin
            && now_unix().saturating_sub(self.catalog.synced_at) < AUTO_SYNC_TTL_SECS;
        if !fresh {
            self.trigger_sync(cfg);
        }
    }

    pub fn trigger_sync(&mut self, cfg: &AppConfig) {
        if self.syncing {
            return;
        }
        let sources = wiki::active_wiki_sources(cfg);
        let fetch_cfg = WikiFetchConfig::from_app_config(cfg);
        let base_catalog = GiftCatalog::builtin();
        let (tx, rx) = mpsc::channel();
        self.sync_rx = Some(rx);
        self.syncing = true;
        self.last_status = None;

        thread::spawn(move || {
            let res = fetch_and_parse_from_wiki(&sources, &fetch_cfg, &base_catalog);
            let _ = tx.send(res);
        });
    }

    pub fn poll(&mut self) -> bool {
        let Some(rx) = &self.sync_rx else {
            return false;
        };
        match rx.try_recv() {
            Ok(Ok(outcome)) => {
                let count = outcome.npcs.len();
                let disk = DiskGiftCache {
                    synced_at: outcome.synced_at,
                    source_id: outcome.source_id,
                    npcs: outcome.npcs.clone(),
                };
                if let Ok(json) = serde_json::to_string(&disk) {
                    let path = cache_path();
                    if let Some(parent) = path.parent() {
                        let _ = fs::create_dir_all(parent);
                    }
                    let _ = fs::write(path, json);
                }
                self.catalog.merge_wiki_npcs(outcome.npcs);
                self.catalog.source = GiftDataSource::WikiLive;
                self.catalog.synced_at = outcome.synced_at;
                self.syncing = false;
                self.sync_rx = None;
                self.last_status = Some(format!("Wiki 已同步 {count} 位村民"));
                true
            }
            Ok(Err(err)) => {
                self.syncing = false;
                self.sync_rx = None;
                self.last_status = Some(format!("使用本地缓存（Wiki 暂不可用: {err}）"));
                true
            }
            Err(mpsc::TryRecvError::Empty) => false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.syncing = false;
                self.sync_rx = None;
                true
            }
        }
    }
}

fn fetch_and_parse_from_wiki(
    active_sources: &[WikiSource],
    fetch_cfg: &WikiFetchConfig,
    base: &GiftCatalog,
) -> Result<SyncOutcome, String> {
    let mut candidates: Vec<(WikiSource, &'static str)> = Vec::new();
    for s in active_sources {
        let title = match s.lang {
            WikiLang::Zh => "礼物列表",
            WikiLang::En => "List of All Gifts",
        };
        candidates.push((s.clone(), title));
    }
    // Always keep builtin zh/en sources as fallback candidates if not already listed
    for (id, title) in [("stardew_zh", "礼物列表"), ("stardew_en", "List of All Gifts")] {
        if !candidates.iter().any(|(s, _)| s.id == id) {
            candidates.push((wiki::find_wiki_source(id, &[]), title));
        }
    }

    let mut last_err = String::from("no wiki source available");
    for (source, title) in candidates {
        match wiki::fetch_wiki_raw_html_for_source(&source, title, fetch_cfg) {
            Ok(html) => {
                let parsed = parse_gift_list_html(&html, source.lang == WikiLang::Zh, base);
                if parsed.len() >= 10 {
                    return Ok(SyncOutcome {
                        npcs: parsed,
                        source_id: source.id,
                        synced_at: now_unix(),
                    });
                }
                last_err = format!("parsed {} entries from {}", parsed.len(), source.name);
            }
            Err(e) => {
                last_err = e;
            }
        }
    }
    Err(last_err)
}

// ==================== MediaWiki HTML Gift-Table Parser ====================

pub fn parse_gift_list_html(
    html: &str,
    is_zh: bool,
    base: &GiftCatalog,
) -> HashMap<String, NpcGiftPrefs> {
    let mut out = HashMap::new();
    let low = html.to_ascii_lowercase();
    let mut pos = 0;

    while let Some(rel) = low[pos..].find("<tr") {
        let tr_start = pos + rel;
        let Some((tr_inner, next_pos)) = extract_tag_inner(html, &low, tr_start, "tr") else {
            break;
        };
        pos = next_pos;

        let cells = extract_td_cells(&tr_inner);
        if cells.len() < 4 {
            continue;
        }

        let villager_raw = extract_first_anchor_or_text(&cells[0]);
        let villager_clean = villager_raw.trim();
        if villager_clean.is_empty()
            || villager_clean == "普遍"
            || villager_clean.eq_ignore_ascii_case("Universal")
            || villager_clean.eq_ignore_ascii_case("Universals")
            || villager_clean == "村民"
            || villager_clean.eq_ignore_ascii_case("Villager")
        {
            continue;
        }

        let (npc_key, zh_name) = if is_zh {
            let mapped = base
                .zh_to_key
                .get(&normalize_key(villager_clean))
                .and_then(|k| base.by_key.get(k))
                .map(|p| p.npc_key.clone())
                .unwrap_or_else(|| villager_clean.to_string());
            (mapped, villager_clean.to_string())
        } else {
            let mapped_zh = base
                .by_key
                .get(&normalize_key(villager_clean))
                .map(|p| p.zh_name.clone())
                .unwrap_or_default();
            (villager_clean.to_string(), mapped_zh)
        };

        let loved = extract_gift_items_from_cell(&cells[2], is_zh, base);
        let liked = extract_gift_items_from_cell(&cells[3], is_zh, base);
        if loved.is_empty() && liked.is_empty() {
            continue;
        }

        let key = normalize_key(&npc_key);
        out.insert(
            key,
            NpcGiftPrefs {
                npc_key,
                zh_name,
                loved,
                liked,
                hated_universals: Vec::new(),
            },
        );
    }

    out
}

fn extract_tag_inner<'a>(
    html: &'a str,
    low: &str,
    start: usize,
    tag: &str,
) -> Option<(&'a str, usize)> {
    let open_end = html[start..].find('>')? + start + 1;
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let mut depth = 1usize;
    let mut cur = open_end;

    while cur < low.len() {
        let next_open = low[cur..].find(&open_pat).map(|i| cur + i);
        let next_close = low[cur..].find(&close_pat).map(|i| cur + i);
        match (next_open, next_close) {
            (Some(o), Some(c)) if o < c => {
                // Ensure `<tr` doesn't match `<track`
                let after = low.as_bytes().get(o + open_pat.len()).copied().unwrap_or(b' ');
                if after == b'>' || after.is_ascii_whitespace() {
                    depth += 1;
                }
                cur = o + open_pat.len();
            }
            (_, Some(c)) => {
                depth -= 1;
                if depth == 0 {
                    return Some((&html[open_end..c], c + close_pat.len()));
                }
                cur = c + close_pat.len();
            }
            _ => return None,
        }
    }
    None
}

fn extract_td_cells(tr_inner: &str) -> Vec<String> {
    let low = tr_inner.to_ascii_lowercase();
    let mut cells = Vec::new();
    let mut pos = 0;
    while pos < low.len() {
        let next_td = low[pos..].find("<td").map(|i| pos + i);
        let next_th = low[pos..].find("<th").map(|i| pos + i);
        let (start, tag) = match (next_td, next_th) {
            (Some(a), Some(b)) if a < b => (a, "td"),
            (Some(_), Some(b)) => (b, "th"),
            (Some(a), None) => (a, "td"),
            (None, Some(b)) => (b, "th"),
            (None, None) => break,
        };
        let Some((inner, next_pos)) = extract_tag_inner(tr_inner, &low, start, tag) else {
            break;
        };
        cells.push(inner.to_string());
        pos = next_pos;
    }
    cells
}

fn extract_first_anchor_or_text(cell_html: &str) -> String {
    let low = cell_html.to_ascii_lowercase();
    let mut pos = 0;
    while let Some(rel) = low[pos..].find("<a") {
        let start = pos + rel;
        if let Some((inner, next)) = extract_tag_inner(cell_html, &low, start, "a") {
            let txt = wiki::strip_html_tags(inner).trim().to_string();
            if !txt.is_empty() {
                return txt;
            }
            pos = next;
        } else {
            break;
        }
    }
    wiki::strip_html_tags(cell_html).trim().to_string()
}

fn extract_gift_items_from_cell(
    cell_html: &str,
    is_zh: bool,
    base: &GiftCatalog,
) -> Vec<GiftItem> {
    let low = cell_html.to_ascii_lowercase();
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    let mut pos = 0;

    while let Some(rel) = low[pos..].find("<a") {
        let start = pos + rel;
        let Some((inner, next)) = extract_tag_inner(cell_html, &low, start, "a") else {
            break;
        };
        pos = next;
        let txt = wiki::strip_html_tags(inner).trim().to_string();
        if txt.is_empty() || is_generic_gift_phrase(&txt) {
            continue;
        }
        let k = normalize_key(&txt);
        if seen.insert(k) {
            items.push(base.enrich_item(&txt, is_zh));
        }
    }
    items
}

fn is_generic_gift_phrase(s: &str) -> bool {
    let low = s.to_lowercase();
    low.starts_with("all ")
        || low.starts_with("see ")
        || low.starts_with("universal")
        || s.starts_with("所有")
        || s.starts_with("参见")
        || s.starts_with("普遍")
        || s.contains("（除了")
        || low.contains("(except")
}

// ==================== Built-in Stardew Valley 1.6 Fallback Cache ====================

fn universal_loved_pairs() -> &'static [(&'static str, &'static str)] {
    &[
        ("Prismatic Shard", "五彩碎片"),
        ("Rabbit's Foot", "兔子的脚"),
        ("Pearl", "珍珠"),
        ("Golden Pumpkin", "黄金南瓜"),
        ("Magic Rock Candy", "魔法糖冰棍"),
        ("Stardrop Tea", "星之果茶"),
    ]
}

fn items(pairs: &[(&str, &str)]) -> Vec<GiftItem> {
    pairs.iter().map(|(e, z)| GiftItem::pair(e, z)).collect()
}

fn npc(
    key: &str,
    zh: &str,
    loved: &[(&str, &str)],
    liked: &[(&str, &str)],
    hated_universals: &[&str],
) -> NpcGiftPrefs {
    NpcGiftPrefs {
        npc_key: key.to_string(),
        zh_name: zh.to_string(),
        loved: items(loved),
        liked: items(liked),
        hated_universals: hated_universals.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn builtin_villager_prefs() -> Vec<NpcGiftPrefs> {
    vec![
        // ---------- Bachelors (6) ----------
        npc(
            "Alex",
            "亚历克斯",
            &[
                ("Complete Breakfast", "完美早餐"),
                ("Salmon Dinner", "鲑鱼晚餐"),
                ("Jack Be Nimble, Jack Be Thick", "铜墙铁壁"),
            ],
            &[
                ("Egg", "蛋"),
                ("Large Egg", "大鸡蛋"),
                ("Field Snack", "工作小食"),
                ("Dinosaur Egg", "恐龙蛋"),
                ("Parrot Egg", "鹦鹉蛋"),
            ],
            &[],
        ),
        npc(
            "Elliott",
            "艾利欧特",
            &[
                ("Crab Cakes", "蟹黄糕"),
                ("Duck Feather", "鸭毛"),
                ("Lobster", "龙虾"),
                ("Pomegranate", "石榴"),
                ("Squid Ink", "鱿鱼墨汁"),
                ("Tom Kha Soup", "椰汁汤"),
            ],
            &[
                ("Octopus", "章鱼"),
                ("Squid", "鱿鱼"),
                ("Apple", "苹果"),
                ("Peach", "桃子"),
                ("Orange", "橙子"),
                ("Coffee", "咖啡"),
            ],
            &[],
        ),
        npc(
            "Harvey",
            "哈维",
            &[
                ("Coffee", "咖啡"),
                ("Pickles", "腌菜"),
                ("Super Meal", "巨无霸餐"),
                ("Truffle Oil", "松露油"),
                ("Wine", "果酒"),
            ],
            &[
                ("Daffodil", "黄水仙"),
                ("Dandelion", "蒲公英"),
                ("Leek", "韭葱"),
                ("Quartz", "石英"),
                ("Spring Onion", "大葱"),
                ("Duck Egg", "鸭蛋"),
                ("Goat Milk", "羊奶"),
            ],
            &[],
        ),
        npc(
            "Sam",
            "山姆",
            &[
                ("Cactus Fruit", "仙人掌果子"),
                ("Maple Bar", "枫糖棒"),
                ("Pizza", "披萨"),
                ("Tigerseye", "虎眼石"),
            ],
            &[
                ("Joja Cola", "Joja可乐"),
                ("Egg", "蛋"),
                ("Large Egg", "大鸡蛋"),
                ("Coffee", "咖啡"),
            ],
            &[],
        ),
        npc(
            "Sebastian",
            "塞巴斯蒂安",
            &[
                ("Frozen Tear", "泪晶"),
                ("Obsidian", "黑曜石"),
                ("Pumpkin Soup", "南瓜汤"),
                ("Sashimi", "生鱼片"),
                ("Void Egg", "虚空蛋"),
                ("Frog Egg", "青蛙蛋"),
            ],
            &[
                ("Quartz", "石英"),
                ("Flounder", "比目鱼"),
                ("Coffee", "咖啡"),
                ("Combat Quarterly", "战斗季刊"),
                ("Monster Compendium", "怪物图鉴"),
            ],
            &[],
        ),
        npc(
            "Shane",
            "谢恩",
            &[
                ("Beer", "啤酒"),
                ("Hot Pepper", "辣椒"),
                ("Pepper Poppers", "爆炒青椒"),
                ("Pizza", "披萨"),
            ],
            &[
                ("Egg", "蛋"),
                ("Large Egg", "大鸡蛋"),
                ("Strawberry", "草莓"),
                ("Blueberry", "蓝莓"),
                ("Coffee", "咖啡"),
            ],
            &[],
        ),
        // ---------- Bachelorettes (6) ----------
        npc(
            "Abigail",
            "阿比盖尔",
            &[
                ("Amethyst", "紫水晶"),
                ("Banana Pudding", "香蕉布丁"),
                ("Blackberry Cobbler", "黑莓脆皮饼"),
                ("Chocolate Cake", "巧克力蛋糕"),
                ("Monster Compendium", "怪物图鉴"),
                ("Pufferfish", "河豚"),
                ("Pumpkin", "南瓜"),
                ("Spicy Eel", "香辣鳗鱼"),
            ],
            &[
                ("Quartz", "石英"),
                ("Ancient Sword", "古剑"),
                ("Basilisk Paw", "蜥怪的爪子"),
                ("Bone Flute", "骨笛"),
                ("Combat Quarterly", "战斗季刊"),
            ],
            &[],
        ),
        npc(
            "Emily",
            "艾米丽",
            &[
                ("Amethyst", "紫水晶"),
                ("Aquamarine", "海蓝宝石"),
                ("Cloth", "布料"),
                ("Emerald", "绿宝石"),
                ("Jade", "翡翠"),
                ("Parrot Egg", "鹦鹉蛋"),
                ("Ruby", "红宝石"),
                ("Survival Burger", "救生汉堡"),
                ("Topaz", "黄水晶"),
                ("Wool", "动物毛"),
            ],
            &[
                ("Daffodil", "黄水仙"),
                ("Quartz", "石英"),
                ("Diamond", "钻石"),
                ("Coffee", "咖啡"),
            ],
            &[],
        ),
        npc(
            "Haley",
            "海莉",
            &[
                ("Coconut", "椰子"),
                ("Fruit Salad", "水果沙拉"),
                ("Pink Cake", "粉红蛋糕"),
                ("Sunflower", "向日葵"),
            ],
            &[
                ("Daffodil", "黄水仙"),
                ("Tulip", "郁金香"),
                ("Sweet Pea", "甜豌豆"),
                ("Diamond", "钻石"),
            ],
            &["Prismatic Shard"],
        ),
        npc(
            "Leah",
            "莉亚",
            &[
                ("Goat Cheese", "山羊奶酪"),
                ("Poppyseed Muffin", "虞美人籽松糕"),
                ("Salad", "沙拉"),
                ("Stir Fry", "蔬菜什锦盖饭"),
                ("Truffle", "松露"),
                ("Vegetable Medley", "蔬菜杂烩"),
                ("Wine", "果酒"),
            ],
            &[
                ("Driftwood", "浮木"),
                ("Daffodil", "黄水仙"),
                ("Dandelion", "蒲公英"),
                ("Leek", "韭葱"),
                ("Spring Onion", "大葱"),
                ("Hazelnut", "榛子"),
                ("Cheese", "奶酪"),
                ("Coffee", "咖啡"),
            ],
            &[],
        ),
        npc(
            "Maru",
            "玛鲁",
            &[
                ("Battery Pack", "电池组"),
                ("Cauliflower", "花椰菜"),
                ("Cheese Cauliflower", "乳酪花椰菜"),
                ("Diamond", "钻石"),
                ("Dwarf Gadget", "矮人小工具"),
                ("Gold Bar", "金锭"),
                ("Iridium Bar", "铱锭"),
                ("Miner's Treat", "矿工特供"),
                ("Pepper Poppers", "爆炒青椒"),
                ("Radioactive Bar", "放射性矿锭"),
                ("Rhubarb Pie", "大黄派"),
                ("Strawberry", "草莓"),
            ],
            &[
                ("Copper Bar", "铜锭"),
                ("Iron Bar", "铁锭"),
                ("Oak Resin", "橡树树脂"),
                ("Pine Tar", "松焦油"),
                ("Quartz", "石英"),
                ("Chanterelle", "鸡油菌"),
            ],
            &[],
        ),
        npc(
            "Penny",
            "潘妮",
            &[
                ("Diamond", "钻石"),
                ("Emerald", "绿宝石"),
                ("Melon", "甜瓜"),
                ("Poppy", "虞美人花"),
                ("Poppyseed Muffin", "虞美人籽松糕"),
                ("Red Plate", "红之盛宴"),
                ("Roots Platter", "块茎拼盘"),
                ("Sandfish", "沙鱼"),
                ("Tom Kha Soup", "椰汁汤"),
            ],
            &[
                ("Dandelion", "蒲公英"),
                ("Leek", "韭葱"),
                ("Milk", "牛奶"),
                ("Large Milk", "大壶牛奶"),
                ("Goat Milk", "羊奶"),
            ],
            &["Rabbit's Foot"],
        ),
        // ---------- Non-Marriage Villagers (22) ----------
        npc(
            "Caroline",
            "卡洛琳",
            &[
                ("Fish Taco", "鱼肉卷"),
                ("Green Tea", "绿茶"),
                ("Summer Spangle", "夏季亮片"),
                ("Tropical Curry", "热带咖喱"),
            ],
            &[
                ("Daffodil", "黄水仙"),
                ("Tea Leaves", "茶叶"),
                ("Wild Horseradish", "野山葵"),
                ("Tulip", "郁金香"),
            ],
            &[],
        ),
        npc(
            "Clint",
            "克林特",
            &[
                ("Amethyst", "紫水晶"),
                ("Aquamarine", "海蓝宝石"),
                ("Artichoke Dip", "水煮洋蓟"),
                ("Emerald", "绿宝石"),
                ("Fiddlehead Risotto", "意式蕨菜炖饭"),
                ("Gold Bar", "金锭"),
                ("Iridium Bar", "铱锭"),
                ("Jade", "翡翠"),
                ("Omni Geode", "万象晶球"),
                ("Ruby", "红宝石"),
                ("Topaz", "黄水晶"),
            ],
            &[
                ("Copper Bar", "铜锭"),
                ("Iron Bar", "铁锭"),
                ("Mining Monthly", "采矿月刊"),
            ],
            &[],
        ),
        npc(
            "Demetrius",
            "德米特里厄斯",
            &[
                ("Bean Hotpot", "豆类火锅"),
                ("Ice Cream", "冰淇淋"),
                ("Rice Pudding", "大米布丁"),
                ("Strawberry", "草莓"),
            ],
            &[
                ("Purple Mushroom", "紫蘑菇"),
                ("Egg", "蛋"),
                ("Melon", "甜瓜"),
                ("Blueberry", "蓝莓"),
                ("Coffee", "咖啡"),
            ],
            &[],
        ),
        npc(
            "Dwarf",
            "矮人",
            &[
                ("Amethyst", "紫水晶"),
                ("Aquamarine", "海蓝宝石"),
                ("Emerald", "绿宝石"),
                ("Jade", "翡翠"),
                ("Lava Eel", "熔岩鳗鱼"),
                ("Lemon Stone", "柠檬石"),
                ("Omni Geode", "万象晶球"),
                ("Ruby", "红宝石"),
                ("Topaz", "黄水晶"),
            ],
            &[
                ("Cave Carrot", "山洞萝卜"),
                ("Quartz", "石英"),
                ("Diamond", "钻石"),
                ("Dwarf Scroll I", "矮人卷轴 I"),
            ],
            &[],
        ),
        npc(
            "Evelyn",
            "艾芙琳",
            &[
                ("Beet", "甜菜"),
                ("Chocolate Cake", "巧克力蛋糕"),
                ("Diamond", "钻石"),
                ("Fairy Rose", "玫瑰仙子"),
                ("Raisins", "葡萄干"),
                ("Stuffing", "塞料面包"),
                ("Tulip", "郁金香"),
            ],
            &[
                ("Daffodil", "黄水仙"),
                ("Broken Glasses", "破损的眼镜"),
                ("Clam", "蛤"),
                ("Coral", "珊瑚"),
                ("Milk", "牛奶"),
            ],
            &[],
        ),
        npc(
            "George",
            "乔治",
            &[("Fried Mushroom", "炒蘑菇"), ("Leek", "韭葱")],
            &[
                ("Daffodil", "黄水仙"),
                ("Coffee", "咖啡"),
                ("Cheese", "奶酪"),
            ],
            &[],
        ),
        npc(
            "Gus",
            "格斯",
            &[
                ("Diamond", "钻石"),
                ("Escargot", "法式田螺"),
                ("Fish Taco", "鱼肉卷"),
                ("Orange", "橙子"),
                ("Tropical Curry", "热带咖喱"),
            ],
            &[
                ("Daffodil", "黄水仙"),
                ("Truffle", "松露"),
                ("Coffee", "咖啡"),
                ("Beer", "啤酒"),
            ],
            &[],
        ),
        npc(
            "Jas",
            "贾斯",
            &[
                ("Ancient Doll", "古代玩偶"),
                ("Fairy Box", "仙女盒"),
                ("Fairy Rose", "玫瑰仙子"),
                ("Pink Cake", "粉红蛋糕"),
                ("Plum Pudding", "葡萄干布丁"),
                ("Strange Doll", "诡异玩偶"),
            ],
            &[
                ("Coconut", "椰子"),
                ("Daffodil", "黄水仙"),
                ("Milk", "牛奶"),
                ("Honey", "蜂蜜"),
            ],
            &[],
        ),
        npc(
            "Jodi",
            "乔迪",
            &[
                ("Chocolate Cake", "巧克力蛋糕"),
                ("Crispy Bass", "香酥鲈鱼"),
                ("Diamond", "钻石"),
                ("Eggplant Parmesan", "帕尔玛奶酪茄子"),
                ("Fried Eel", "炒鳗鱼"),
                ("Pancakes", "薄煎饼"),
                ("Rhubarb Pie", "大黄派"),
                ("Vegetable Medley", "蔬菜杂烩"),
            ],
            &[
                ("Egg", "蛋"),
                ("Milk", "牛奶"),
                ("Strawberry", "草莓"),
                ("Apple", "苹果"),
            ],
            &[],
        ),
        npc(
            "Kent",
            "肯特",
            &[
                ("Fiddlehead Risotto", "意式蕨菜炖饭"),
                ("Roasted Hazelnuts", "烤榛子"),
            ],
            &[
                ("Daffodil", "黄水仙"),
                ("Egg", "蛋"),
                ("Apple", "苹果"),
                ("Coffee", "咖啡"),
            ],
            &[],
        ),
        npc(
            "Krobus",
            "科罗布斯",
            &[
                ("Diamond", "钻石"),
                ("Iridium Bar", "铱锭"),
                ("Monster Compendium", "怪物图鉴"),
                ("Pumpkin", "南瓜"),
                ("Void Egg", "虚空蛋"),
                ("Void Mayonnaise", "虚空蛋黄酱"),
                ("Wild Horseradish", "野山葵"),
            ],
            &[
                ("Gold Bar", "金锭"),
                ("Quartz", "石英"),
                ("Seafoam Pudding", "海泡布丁"),
            ],
            &[],
        ),
        npc(
            "Leo",
            "雷欧",
            &[
                ("Duck Feather", "鸭毛"),
                ("Mango", "芒果"),
                ("Ostrich Egg", "鸵鸟蛋"),
                ("Parrot Egg", "鹦鹉蛋"),
                ("Poi", "夏威夷芋泥"),
            ],
            &[
                ("Dragon Tooth", "龙牙"),
                ("Mango Sticky Rice", "芒果糯米饭"),
                ("Nautilus Shell", "鹦鹉螺"),
                ("Quartz", "石英"),
                ("Rainbow Shell", "彩虹贝壳"),
                ("Sea Urchin", "海胆"),
                ("Spice Berry", "香味浆果"),
            ],
            &[],
        ),
        npc(
            "Lewis",
            "刘易斯",
            &[
                ("Autumn's Bounty", "秋日恩赐"),
                ("Glazed Yams", "琉璃山药"),
                ("Green Tea", "绿茶"),
                ("Hot Pepper", "辣椒"),
                ("Vegetable Medley", "蔬菜杂烩"),
            ],
            &[
                ("Blueberry", "蓝莓"),
                ("Cactus Fruit", "仙人掌果子"),
                ("Coconut", "椰子"),
                ("Parsnip", "防风草"),
                ("Coffee", "咖啡"),
            ],
            &[],
        ),
        npc(
            "Linus",
            "莱纳斯",
            &[
                ("Blueberry Tart", "蓝莓千层酥"),
                ("Cactus Fruit", "仙人掌果子"),
                ("Coconut", "椰子"),
                ("Dish O' The Sea", "海之菜肴"),
                ("Yam", "山药"),
            ],
            &[
                ("Daffodil", "黄水仙"),
                ("Dandelion", "蒲公英"),
                ("Leek", "韭葱"),
                ("Wild Horseradish", "野山葵"),
                ("Hazelnut", "榛子"),
                ("Blackberry", "黑莓"),
                ("Spring Onion", "大葱"),
                ("Egg", "蛋"),
            ],
            &[],
        ),
        npc(
            "Marnie",
            "玛妮",
            &[
                ("Diamond", "钻石"),
                ("Farmer's Lunch", "农夫午餐"),
                ("Pink Cake", "粉红蛋糕"),
                ("Pumpkin Pie", "南瓜派"),
            ],
            &[
                ("Egg", "蛋"),
                ("Milk", "牛奶"),
                ("Quartz", "石英"),
                ("Cheese", "奶酪"),
            ],
            &[],
        ),
        npc(
            "Pam",
            "潘姆",
            &[
                ("Beer", "啤酒"),
                ("Cactus Fruit", "仙人掌果子"),
                ("Glazed Yams", "琉璃山药"),
                ("Mead", "蜜蜂酒"),
                ("Pale Ale", "淡啤酒"),
                ("Parsnip", "防风草"),
                ("Parsnip Soup", "防风草汤"),
                ("Piña Colada", "椰林飘香"),
            ],
            &[
                ("Daffodil", "黄水仙"),
                ("Milk", "牛奶"),
                ("Apple", "苹果"),
                ("Coffee", "咖啡"),
            ],
            &[],
        ),
        npc(
            "Pierre",
            "皮埃尔",
            &[
                ("Fried Calamari", "炸鱿鱼"),
                ("Price Catalogue", "价格目录"),
            ],
            &[
                ("Daffodil", "黄水仙"),
                ("Dandelion", "蒲公英"),
                ("Egg", "蛋"),
                ("Milk", "牛奶"),
            ],
            &[],
        ),
        npc(
            "Robin",
            "罗宾",
            &[
                ("Goat Cheese", "山羊奶酪"),
                ("Peach", "桃子"),
                ("Spaghetti", "意大利面"),
                ("Woody's Secret", "伐木秘事"),
            ],
            &[
                ("Hardwood", "硬木"),
                ("Quartz", "石英"),
                ("Apple", "苹果"),
                ("Milk", "牛奶"),
                ("Coffee", "咖啡"),
            ],
            &[],
        ),
        npc(
            "Sandy",
            "桑迪",
            &[
                ("Crocus", "番红花"),
                ("Daffodil", "黄水仙"),
                ("Mango Sticky Rice", "芒果糯米饭"),
                ("Sweet Pea", "甜豌豆"),
            ],
            &[
                ("Goat Milk", "羊奶"),
                ("Large Goat Milk", "大瓶羊奶"),
                ("Quartz", "石英"),
                ("Wool", "动物毛"),
                ("Coconut", "椰子"),
            ],
            &[],
        ),
        npc(
            "Vincent",
            "文森特",
            &[
                ("Cranberry Candy", "蔓越莓糖果"),
                ("Frog Egg", "青蛙蛋"),
                ("Ginger Ale", "姜汁汽水"),
                ("Grape", "葡萄"),
                ("Pink Cake", "粉红蛋糕"),
                ("Snail", "蜗牛"),
            ],
            &[
                ("Coconut", "椰子"),
                ("Daffodil", "黄水仙"),
                ("Milk", "牛奶"),
                ("Honey", "蜂蜜"),
            ],
            &[],
        ),
        npc(
            "Willy",
            "威利",
            &[
                ("Catfish", "鲶鱼"),
                ("Diamond", "钻石"),
                ("Gold Bar", "金锭"),
                ("Iridium Bar", "铱锭"),
                ("Jewels Of The Sea", "海之宝石"),
                ("Mead", "蜜蜂酒"),
                ("Octopus", "章鱼"),
                ("Pumpkin", "南瓜"),
                ("Sea Cucumber", "海参"),
                ("Sturgeon", "鲟鱼"),
                ("The Art O' Crabbing", "捕蟹秘籍"),
            ],
            &[
                ("Quartz", "石英"),
                ("Lingcod", "蛇齿单线鱼"),
                ("Tiger Trout", "虎纹鳟鱼"),
                ("Bait And Bobber", "鱼饵和浮漂"),
                ("Seafoam Pudding", "海泡布丁"),
            ],
            &[],
        ),
        npc(
            "Wizard",
            "法师",
            &[
                ("Book of Mysteries", "谜之书"),
                ("Purple Mushroom", "紫蘑菇"),
                ("Solar Essence", "太阳精华"),
                ("Super Cucumber", "大海参"),
                ("Void Essence", "虚空精华"),
            ],
            &[
                ("Quartz", "石英"),
                ("Frozen Tear", "泪晶"),
                ("Fire Quartz", "火水晶"),
                ("Earth Crystal", "地晶"),
            ],
            &[],
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_covers_all_34_vanilla_villagers() {
        let cat = GiftCatalog::builtin();
        assert_eq!(cat.by_key.len(), 34);
        assert!(cat.lookup("Abigail", "阿比盖尔").is_some());
        assert!(cat.lookup("Wizard", "法师").is_some());
        assert!(cat.lookup("", "海莉").is_some());
    }

    #[test]
    fn ownership_and_universal_love_exceptions() {
        let cat = GiftCatalog::builtin();
        let owned = OwnedItemIndex::from_raw(&[
            RawOwnedItem {
                item_id: "74".into(),
                name: "Prismatic Shard".into(),
                display_name: "五彩碎片".into(),
                bag_count: 1,
                chest_count: 0,
            },
            RawOwnedItem {
                item_id: "88".into(),
                name: "Coconut".into(),
                display_name: "椰子".into(),
                bag_count: 0,
                chest_count: 3,
            },
        ]);

        // Haley hates Prismatic Shard, but owns Coconut in chest
        let haley = RawNpcInfo {
            name: "Haley".into(),
            display_name: "海莉".into(),
            ..Default::default()
        };
        let r_haley = cat.resolve_npc_gifts(&haley, &owned, true);
        assert!(!r_haley.has_loved_in_bag);
        assert!(r_haley.has_loved_in_chest);
        assert!(r_haley.loved.iter().all(|g| g.label != "五彩碎片"));
        assert_eq!(r_haley.loved[0].label, "椰子");
        assert_eq!(r_haley.loved[0].chest_count, 3);

        // Abigail loves Prismatic Shard (universal) in bag
        let abigail = RawNpcInfo {
            name: "Abigail".into(),
            display_name: "阿比盖尔".into(),
            ..Default::default()
        };
        let r_abi = cat.resolve_npc_gifts(&abigail, &owned, true);
        assert!(r_abi.has_loved_in_bag);
        assert_eq!(r_abi.loved[0].label, "五彩碎片");

        // Birthday recommendation prefers owned loved item
        let rec = cat
            .birthday_recommendation("Haley", "海莉", &owned, true)
            .unwrap();
        assert!(rec.contains("椰子[箱×3]"));
    }

    #[test]
    fn parses_zh_and_en_wiki_gift_tables() {
        let base = GiftCatalog::builtin();
        let zh_html = r#"
        <table class="wikitable">
          <tr><th>村民</th><th>生日</th><th>最爱</th><th>喜欢</th></tr>
          <tr>
            <td><a href="/%E6%B5%B7%E8%8E%89">海莉</a></td>
            <td>春季 14日</td>
            <td><a href="/%E6%A4%B0%E5%AD%90">椰子</a> <a href="/%E5%90%91%E6%97%A5%E8%91%B5">向日葵</a></td>
            <td><a href="/%E9%BB%84%E6%B0%B4%E4%BB%99">黄水仙</a></td>
          </tr>
        </table>
        "#;
        let parsed = parse_gift_list_html(zh_html, true, &base);
        let haley = parsed.get("haley").expect("mapped to canonical key");
        assert_eq!(haley.loved.len(), 2);
        assert_eq!(haley.loved[0].en, "Coconut");
        assert_eq!(haley.loved[0].zh, "椰子");
        assert_eq!(haley.liked[0].en, "Daffodil");
    }

    #[test]
    fn can_gift_today_respects_weekly_cap_and_birthday() {
        let mut npc = RawNpcInfo {
            gifts_today: 0,
            gifts_this_week: 2,
            is_birthday_today: false,
            status: "Friendly".into(),
            ..Default::default()
        };
        assert!(!can_gift_today(&npc));
        npc.is_birthday_today = true;
        assert!(can_gift_today(&npc));
        npc.gifts_today = 1;
        assert!(!can_gift_today(&npc));
    }
}
