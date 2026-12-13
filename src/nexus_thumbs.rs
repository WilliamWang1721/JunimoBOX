use crate::config::AppConfig;
use egui::ColorImage;
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

fn thumb_agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .redirects(0)
        .timeout_connect(Duration::from_secs(6))
        .timeout_read(Duration::from_secs(12))
        .user_agent("JunimoBox/3.4")
        .build()
}

#[derive(Deserialize)]
struct NexusModMeta {
    mod_id: u64,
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
    rx: Receiver<(u64, Option<ThumbFetched>)>,
    requested: HashSet<u64>,
    failed: HashMap<u64, Instant>,
}

impl ThumbManager {
    pub fn new() -> Self {
        let (req_tx, req_rx) = mpsc::channel::<(u64, String)>();
        let (res_tx, res_rx) = mpsc::channel();
        let cache_dir = AppConfig::data_root_dir().join("thumbs");
        let _ = fs::create_dir_all(&cache_dir);

        thread::spawn(move || {
            while let Ok((nexus_id, api_key)) = req_rx.recv() {
                let fetched = fetch_or_load_thumb(nexus_id, &api_key, &cache_dir);
                if res_tx.send((nexus_id, fetched)).is_err() {
                    break;
                }
            }
        });

        Self {
            tx: req_tx,
            rx: res_rx,
            requested: HashSet::new(),
            failed: HashMap::new(),
        }
    }

    pub fn request(&mut self, nexus_id: u64, api_key: &str) {
        if nexus_id == 0 || self.requested.len() >= 8 {
            return;
        }
        if self
            .failed
            .get(&nexus_id)
            .is_some_and(|t| t.elapsed() < Duration::from_secs(30))
        {
            return;
        }
        self.failed.remove(&nexus_id);
        if self.requested.insert(nexus_id) && self.tx.send((nexus_id, api_key.to_string())).is_err()
        {
            self.requested.remove(&nexus_id);
        }
    }

    pub fn try_recv(&mut self) -> Option<ThumbFetched> {
        while let Ok((id, result)) = self.rx.try_recv() {
            self.requested.remove(&id);
            if let Some(result) = result {
                return Some(result);
            }
            let now = Instant::now();
            self.failed
                .retain(|_, t| now.duration_since(*t) < Duration::from_secs(30));
            self.failed.insert(id, now);
        }
        None
    }
}

fn fetch_or_load_thumb(
    nexus_id: u64,
    api_key: &str,
    cache_dir: &std::path::Path,
) -> Option<ThumbFetched> {
    let cache_path = cache_dir.join(format!("nexus_{nexus_id}.img"));
    if let Some(bytes) = fs::File::open(&cache_path).ok().and_then(read_cover) {
        if let Some(image) = decode_thumb(nexus_id, &bytes) {
            return Some(image);
        }
    }
    let url = fetch_nexus_picture_url(nexus_id, api_key)?;
    let response = thumb_agent().get(&url).call().ok()?;
    if response.status() != 200 {
        return None;
    }
    let bytes = read_cover(response.into_reader())?;
    let image = decode_thumb(nexus_id, bytes.as_slice())?;
    let _ = fs::write(cache_path, bytes);
    Some(image)
}

fn read_cover(reader: impl Read) -> Option<Vec<u8>> {
    const MAX: u64 = 4 * 1024 * 1024;
    let mut bytes = Vec::new();
    reader.take(MAX + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= MAX).then_some(bytes)
}

fn decode_thumb(nexus_id: u64, bytes: &[u8]) -> Option<ThumbFetched> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let thumb = reader.decode().ok()?.thumbnail(320, 180).to_rgba8();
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

fn official_cover(meta: NexusModMeta, nexus_id: u64) -> Option<String> {
    if meta.mod_id != nexus_id {
        return None;
    }
    let url = meta.picture_url?;
    let tail = url.strip_prefix("https://staticdelivery.nexusmods.com/mods/1303/images/")?;
    if tail.is_empty()
        || tail
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        || !tail
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._-".contains(&b))
    {
        return None;
    }
    Some(url)
}

fn fetch_nexus_picture_url(nexus_id: u64, api_key: &str) -> Option<String> {
    let key = api_key.trim();
    if key.is_empty() || nexus_id == 0 {
        return None;
    }
    let url = format!("https://api.nexusmods.com/v1/games/stardewvalley/mods/{nexus_id}.json");
    let response = thumb_agent().get(&url).set("apikey", key).call().ok()?;
    if response.status() != 200 {
        return None;
    }
    let meta = serde_json::from_reader(response.into_reader().take(512 * 1024)).ok()?;
    official_cover(meta, nexus_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn official_cover_requires_exact_id_host_scheme_and_game() {
        let url = "https://staticdelivery.nexusmods.com/mods/1303/images/headers/19_123.jpg";
        let meta = |url: &str| NexusModMeta {
            mod_id: 19,
            picture_url: Some(url.into()),
        };
        assert_eq!(official_cover(meta(url), 19).as_deref(), Some(url));
        assert!(official_cover(meta(url), 99).is_none());
        for invalid in [
            url.replace("https:", "http:"),
            url.replace("1303", "9999"),
            url.replace(".com/", ".com.example.org/"),
            url.replace("headers", ".."),
            format!("{url}?query"),
            url.replace("headers", "%2e%2e"),
        ] {
            assert!(official_cover(meta(&invalid), 19).is_none());
        }
        assert!(fetch_nexus_picture_url(19, "  ").is_none());
    }

    #[test]
    fn missing_and_oversized_images_stay_placeholders() {
        assert!(decode_thumb(1, &b"bad"[..]).is_none());
        assert!(read_cover(std::io::repeat(0)).is_none());
        let mut data = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(800, 400)
            .write_to(&mut data, image::ImageFormat::Png)
            .unwrap();
        let decoded = decode_thumb(19, data.into_inner().as_slice()).unwrap();
        assert_eq!((decoded.width, decoded.height), (320, 160));
    }
}
