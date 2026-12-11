use egui::ColorImage;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SkinPreviewItem {
    pub label: String,
    pub target: String,
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl SkinPreviewItem {
    pub fn to_color_image(&self) -> ColorImage {
        ColorImage::from_rgba_unmultiplied([self.width, self.height], &self.rgba)
    }
}

/// Scans a Mod directory for Content Patcher `content.json` image targets, PNG assets, and clean-room parsed `.xnb` Texture2D assets (up to 24 crisp previews).
pub fn load_cp_skin_previews(mod_dir: &Path) -> Vec<SkinPreviewItem> {
    let mut target_by_file: HashMap<String, String> = HashMap::new();

    let cp_json = mod_dir.join("content.json");
    if let Ok(raw) = fs::read_to_string(&cp_json) {
        let trimmed = raw.trim_start_matches('\u{feff}');
        if let Ok(val) = json5::from_str::<serde_json::Value>(trimmed) {
            if let Some(changes) = val.get("Changes").and_then(|c| c.as_array()) {
                for ch in changes {
                    let target = ch
                        .get("Target")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    let from_file = ch
                        .get("FromFile")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim();
                    let lower = from_file.to_lowercase();
                    if !from_file.is_empty() && (lower.ends_with(".png") || lower.ends_with(".xnb")) {
                        let norm = from_file.replace('\\', "/").to_lowercase();
                        target_by_file.insert(norm, target.to_string());
                    }
                }
            }
        }
    }

    let mut asset_files = Vec::new();
    collect_preview_assets(mod_dir, mod_dir, 0, &mut asset_files);
    asset_files.sort();

    let mut previews = Vec::new();
    for (rel, abs) in asset_files.into_iter().take(24) {
        let ext = abs
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        if ext == "xnb" {
            if let Ok(info) = crate::xnb::inspect_xnb_file(&abs) {
                if let Some((w, h, rgba)) = info.texture_rgba {
                    let target = target_by_file
                        .get(&rel.to_lowercase())
                        .cloned()
                        .unwrap_or_else(|| format!("XNB ({})", info.primary_type));
                    previews.push(SkinPreviewItem {
                        label: rel,
                        target,
                        width: w,
                        height: h,
                        rgba,
                    });
                }
            }
            continue;
        }

        let Ok(bytes) = fs::read(&abs) else {
            continue;
        };
        let Ok(img) = image::load_from_memory_with_format(&bytes, image::ImageFormat::Png) else {
            continue;
        };
        let rgba_img = img.to_rgba8();
        let (w, h) = rgba_img.dimensions();
        if w == 0 || h == 0 {
            continue;
        }
        let target = target_by_file
            .get(&rel.to_lowercase())
            .cloned()
            .unwrap_or_default();
        previews.push(SkinPreviewItem {
            label: rel,
            target,
            width: w as usize,
            height: h as usize,
            rgba: rgba_img.into_raw(),
        });
    }
    previews
}

pub fn mod_has_previewable_skins(mod_dir: &Path) -> bool {
    has_preview_asset(mod_dir, 0)
}

fn has_preview_asset(dir: &Path, depth: usize) -> bool {
    if depth > 4 {
        return false;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if has_preview_asset(&p, depth + 1) {
                return true;
            }
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("png") || e.eq_ignore_ascii_case("xnb"))
            .unwrap_or(false)
        {
            return true;
        }
    }
    false
}

fn collect_preview_assets(root: &Path, dir: &Path, depth: usize, out: &mut Vec<(String, PathBuf)>) {
    if depth > 4 || out.len() >= 32 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            let name = entry.file_name();
            if name.to_string_lossy().starts_with('.') {
                continue;
            }
            collect_preview_assets(root, &p, depth + 1, out);
        } else if p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("png") || e.eq_ignore_ascii_case("xnb"))
            .unwrap_or(false)
        {
            let rel = p
                .strip_prefix(root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, p));
            if out.len() >= 32 {
                return;
            }
        }
    }
}
