use crate::config::AppConfig;
use egui::ColorImage;
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::io::Read;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

fn thumb_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(6))
        .timeout_read(Duration::from_secs(12))
        .user_agent("JunimoBox/3.4")
        .build()
}

#[derive(Deserialize)]
struct NexusModMeta {
    picture_url: Option<String>,
}

pub struct ThumbFetched {
    pub nexus_id: u64,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl ThumbFetched {
    pub fn to_color_image(&self) -> ColorImage {
        ColorImage::from_rgba_unmultiplied([self.width, self.height], &self.rgba)
    }
}

pub struct ThumbManager {
    tx: Sender<(u64, String)>,
    pub rx: Receiver<ThumbFetched>,
    requested: HashSet<u64>,
}

impl ThumbManager {
    pub fn new() -> Self {
        let (req_tx, req_rx) = mpsc::channel::<(u64, String)>();
        let (res_tx, res_rx) = mpsc::channel::<ThumbFetched>();
        let cache_dir = AppConfig::data_root_dir().join("thumbs");
        let _ = fs::create_dir_all(&cache_dir);

        thread::spawn(move || {
            while let Ok((nexus_id, api_key)) = req_rx.recv() {
                if let Some(fetched) = fetch_or_load_thumb(nexus_id, &api_key, &cache_dir) {
                    let _ = res_tx.send(fetched);
                }
            }
        });

        Self {
            tx: req_tx,
            rx: res_rx,
            requested: HashSet::new(),
        }
    }

    pub fn request(&mut self, nexus_id: u64, api_key: &str) {
        if self.requested.insert(nexus_id) {
            let _ = self.tx.send((nexus_id, api_key.to_string()));
        }
    }
}

fn fetch_or_load_thumb(nexus_id: u64, api_key: &str, cache_dir: &PathBuf) -> Option<ThumbFetched> {
    let cache_path = cache_dir.join(format!("nexus_{nexus_id}.img"));
    let bytes = if let Ok(cached) = fs::read(&cache_path) {
        cached
    } else {
        let pic_url = fetch_nexus_picture_url(nexus_id, api_key)?;
        let resp = thumb_agent().get(&pic_url).call().ok()?;
        let mut buf = Vec::new();
        resp.into_reader().take(4 * 1024 * 1024).read_to_end(&mut buf).ok()?;
        let _ = fs::write(&cache_path, &buf);
        buf
    };

    let img = image::load_from_memory(&bytes).ok()?;
    let thumb = img.thumbnail(320, 180).to_rgba8();
    let (w, h) = thumb.dimensions();
    if w == 0 || h == 0 {
        return None;
    }
    Some(ThumbFetched {
        nexus_id,
        width: w as usize,
        height: h as usize,
        rgba: thumb.into_raw(),
    })
}

fn fetch_nexus_picture_url(nexus_id: u64, api_key: &str) -> Option<String> {
    // 1. Official API v1 if API key is configured
    if !api_key.trim().is_empty() {
        let api_url = format!("https://api.nexusmods.com/v1/games/stardewvalley/mods/{nexus_id}.json");
        if let Ok(resp) = thumb_agent()
            .get(&api_url)
            .set("apikey", api_key.trim())
            .call()
        {
            if let Ok(meta) = resp.into_json::<NexusModMeta>() {
                if let Some(u) = meta.picture_url {
                    if !u.is_empty() {
                        return Some(u);
                    }
                }
            }
        }
    }

    // 2. Fallback: parse og:image from public Nexus mod page
    let page_url = format!("https://www.nexusmods.com/stardewvalley/mods/{nexus_id}");
    let resp = thumb_agent().get(&page_url).call().ok()?;
    let mut html = String::new();
    resp.into_reader().take(256 * 1024).read_to_string(&mut html).ok()?;
    let marker = "property=\"og:image\" content=\"";
    let start = html.find(marker)? + marker.len();
    let end = html[start..].find('"')? + start;
    let url = html[start..end].trim();
    if url.starts_with("http") {
        Some(url.to_string())
    } else {
        None
    }
}
