use crate::config::AppConfig;
use image::{Rgb, RgbImage, Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Cursor, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// Determines whether recording starts or stops when the countdown hits zero.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LivePhotoTriggerMode {
    #[default]
    StartAfterCountdown,
    StopAtCountdown,
}

impl LivePhotoTriggerMode {
    pub fn as_wire(self) -> &'static str {
        match self {
            Self::StartAfterCountdown => "start_after_countdown",
            Self::StopAtCountdown => "stop_at_countdown",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::StartAfterCountdown => "倒计时结束 → 开始录制",
            Self::StopAtCountdown => "倒计时结束 → 停止录制",
        }
    }
}

/// Default export preset configured in System Settings.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LivePhotoDefaultFormat {
    #[default]
    AllPlatforms,
    IosLivePhoto,
    AndroidMotionPhoto,
    DesktopMp4,
}

impl LivePhotoDefaultFormat {
    pub fn label(self) -> &'static str {
        match self {
            Self::AllPlatforms => "全平台打包 (iOS + Android + MP4)",
            Self::IosLivePhoto => "iOS / macOS Live Photo (JPG+MOV)",
            Self::AndroidMotionPhoto => "Android 实况照片 (单文件 JPG)",
            Self::DesktopMp4 => "电脑版标准 MP4",
        }
    }

    pub fn to_flags(self) -> (bool, bool, bool) {
        match self {
            Self::AllPlatforms => (true, true, true),
            Self::IosLivePhoto => (true, false, false),
            Self::AndroidMotionPhoto => (false, true, false),
            Self::DesktopMp4 => (false, false, true),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LivePhotoExportTargets {
    pub ios: bool,
    pub android: bool,
    pub mp4: bool,
    pub add_frame: bool,
    pub caption: String,
    pub custom_frame_path: Option<PathBuf>,
}

impl LivePhotoExportTargets {
    pub fn from_default(
        fmt: LivePhotoDefaultFormat,
        add_frame: bool,
        caption: String,
        custom_frame_path: Option<PathBuf>,
    ) -> Self {
        let (ios, android, mp4) = fmt.to_flags();
        Self {
            ios,
            android,
            mp4,
            add_frame,
            caption,
            custom_frame_path,
        }
    }

    pub fn any_selected(&self) -> bool {
        self.ios || self.android || self.mp4
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePhotoCaptureRequest {
    pub countdown_sec: f32,
    pub duration_sec: f32,
    pub fps: u8,
    pub mode: String,
    pub hide_hud: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePhotoCompanionConfig {
    pub enabled: bool,
    pub hotkey: String,
    pub countdown_sec: f32,
    pub duration_sec: f32,
    pub fps: u8,
    pub mode: String,
    pub hide_hud: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePhotoReadyJob {
    pub job_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completion_token: Option<String>,
    pub temp_dir: String,
    pub width: u32,
    pub height: u32,
    pub fps: u8,
    pub frame_count: u32,
    pub key_frame_index: u32,
    pub game_date: String,
    pub mode: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePhotoStatus {
    pub phase: String,
    #[serde(default)]
    pub countdown_remaining_ms: u32,
    #[serde(default)]
    pub countdown_total_ms: u32,
    #[serde(default)]
    pub recording_elapsed_ms: u32,
    #[serde(default)]
    pub recording_total_ms: u32,
    #[serde(default)]
    pub captured_frames: u32,
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub hotkey: String,
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub ready_job: Option<LivePhotoReadyJob>,
    #[serde(default)]
    pub error: Option<String>,
}

impl LivePhotoStatus {
    pub fn is_busy(&self) -> bool {
        matches!(self.phase.as_str(), "countdown" | "recording" | "saving")
    }
}

#[derive(Debug, Clone)]
pub struct LivePhotoOutputFile {
    pub platform: &'static str,
    pub label: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct LivePhotoExportResult {
    pub job: LivePhotoReadyJob,
    pub preview_path: PathBuf,
    pub outputs: Vec<LivePhotoOutputFile>,
    pub warning: Option<String>,
}

static UUID_SEQ: AtomicU64 = AtomicU64::new(1);

/// Generates a standards-compliant uppercase UUIDv4 string for Apple Live Photo pairing.
pub fn generate_asset_uuid() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = UUID_SEQ.fetch_add(1, Ordering::Relaxed) as u128;
    let pid = std::process::id() as u128;

    let mut lo = (nanos as u64)
        .wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ ((seq as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9));
    let mut hi = ((nanos >> 64) as u64)
        ^ ((pid as u64).wrapping_mul(0x94D0_49BB_1331_11EB))
        ^ lo.rotate_left(29);
    lo = (lo ^ (lo >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    hi = (hi ^ (hi >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);

    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&hi.to_be_bytes());
    b[8..].copy_from_slice(&lo.to_be_bytes());
    b[6] = (b[6] & 0x0F) | 0x40; // version 4
    b[8] = (b[8] & 0x3F) | 0x80; // RFC 4122 variant

    format!(
        "{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]
    )
}

/// Injects an EXIF APP1 segment containing Apple MakerNote tag 0x0011 (ContentIdentifier)
/// so iOS / macOS Photos pairs the JPEG with its sibling QuickTime MOV as a native Live Photo.
pub fn inject_apple_live_photo_exif(jpeg: &[u8], asset_id: &str) -> Vec<u8> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return jpeg.to_vec();
    }

    // Build Apple MakerNote (header "Apple iOS\0\0\x01MM" + big-endian IFD with tag 0x0011)
    let mut id_bytes = asset_id.as_bytes().to_vec();
    id_bytes.push(0); // NUL terminator
    let mut maker = Vec::with_capacity(64 + id_bytes.len());
    maker.extend_from_slice(b"Apple iOS\0");
    maker.extend_from_slice(&[0x00, 0x01]);
    maker.extend_from_slice(b"MM"); // Big-endian IFD inside Apple MakerNote
    maker.extend_from_slice(&1u16.to_be_bytes()); // 1 entry
    // Tag 0x0011 = ContentIdentifier, Type 2 = ASCII
    maker.extend_from_slice(&0x0011u16.to_be_bytes());
    maker.extend_from_slice(&2u16.to_be_bytes());
    maker.extend_from_slice(&(id_bytes.len() as u32).to_be_bytes());
    // Offset relative to start of MakerNote payload ("Apple iOS\0...")
    let id_offset: u32 = 14 + 2 + 12 + 4; // header(14) + count(2) + entry(12) + next_ifd(4)
    maker.extend_from_slice(&id_offset.to_be_bytes());
    maker.extend_from_slice(&0u32.to_be_bytes()); // next IFD = 0
    maker.extend_from_slice(&id_bytes);

    // Build little-endian TIFF container:
    // [0..8]   TIFF Header ("II", 42, IFD0 offset = 8)
    // [8..26]  IFD0: 1 entry (0x8769 ExifIFD -> offset 26) + next_ifd(0)
    // [26..44] ExifIFD: 1 entry (0x927C MakerNote -> offset 44) + next_ifd(0)
    // [44..]   MakerNote bytes
    let mut tiff = Vec::with_capacity(44 + maker.len());
    tiff.extend_from_slice(b"II");
    tiff.extend_from_slice(&42u16.to_le_bytes());
    tiff.extend_from_slice(&8u32.to_le_bytes());

    // IFD0 at offset 8
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x8769u16.to_le_bytes()); // ExifIFDPointer
    tiff.extend_from_slice(&4u16.to_le_bytes()); // LONG
    tiff.extend_from_slice(&1u32.to_le_bytes());
    tiff.extend_from_slice(&26u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());

    // ExifIFD at offset 26
    tiff.extend_from_slice(&1u16.to_le_bytes());
    tiff.extend_from_slice(&0x927Cu16.to_le_bytes()); // MakerNote
    tiff.extend_from_slice(&7u16.to_le_bytes()); // UNDEFINED
    tiff.extend_from_slice(&(maker.len() as u32).to_le_bytes());
    tiff.extend_from_slice(&44u32.to_le_bytes());
    tiff.extend_from_slice(&0u32.to_le_bytes());

    // MakerNote payload at offset 44
    tiff.extend_from_slice(&maker);

    let mut payload = Vec::with_capacity(6 + tiff.len());
    payload.extend_from_slice(b"Exif\0\0");
    payload.extend_from_slice(&tiff);

    insert_app1_after_soi(jpeg, &payload)
}

/// Builds a single-file Android / Google Motion Photo JPEG by injecting a standard
/// GCamera + Container:Directory XMP APP1 segment and appending the MP4 bytes after EOI.
pub fn build_android_motion_photo(jpeg: &[u8], mp4: &[u8], presentation_ts_us: i64) -> Vec<u8> {
    if jpeg.len() < 4 || jpeg[0] != 0xFF || jpeg[1] != 0xD8 {
        return jpeg.to_vec();
    }
    let xmp = format!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/" x:xmptk="JunimoBOX"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:GCamera="http://ns.google.com/photos/1.0/camera/" xmlns:Container="http://ns.google.com/photos/1.0/container/" xmlns:Item="http://ns.google.com/photos/1.0/container/item/" GCamera:MotionPhoto="1" GCamera:MotionPhotoVersion="1" GCamera:MotionPhotoPresentationTimestampUs="{presentation_ts_us}"><Container:Directory><rdf:Seq><rdf:li rdf:parseType="Resource"><Container:Item Item:Mime="image/jpeg" Item:Semantic="Primary" Item:Length="0" Item:Padding="0"/></rdf:li><rdf:li rdf:parseType="Resource"><Container:Item Item:Mime="video/mp4" Item:Semantic="MotionPhoto" Item:Length="{mp4_len}" Item:Padding="0"/></rdf:li></rdf:Seq></Container:Directory></rdf:Description></rdf:RDF></x:xmpmeta>"#,
        presentation_ts_us = presentation_ts_us,
        mp4_len = mp4.len()
    );
    let mut payload = Vec::with_capacity(29 + xmp.len());
    payload.extend_from_slice(b"http://ns.adobe.com/xap/1.0/\0");
    payload.extend_from_slice(xmp.as_bytes());

    let mut out = insert_app1_after_soi(jpeg, &payload);
    out.extend_from_slice(mp4);
    out
}

fn insert_app1_after_soi(jpeg: &[u8], payload: &[u8]) -> Vec<u8> {
    let seg_len = (payload.len() + 2) as u16;
    let mut out = Vec::with_capacity(jpeg.len() + payload.len() + 4);
    out.extend_from_slice(&jpeg[..2]); // SOI: FF D8
    out.push(0xFF);
    out.push(0xE1); // APP1
    out.extend_from_slice(&seg_len.to_be_bytes());
    out.extend_from_slice(payload);
    out.extend_from_slice(&jpeg[2..]);
    out
}

/// Computes proportional frame dimensions so the pixel wooden border looks bold and balanced
/// on both 640x360 and 1280x720+ captures.
pub fn live_frame_metrics(inner_w: u32, inner_h: u32) -> (u32, u32, u32, u32, u32) {
    let u = (inner_w / 320).clamp(2, 4);
    let border = 10 * u;
    let footer_h = 34 * u;
    let out_w = inner_w + border * 2;
    let out_h = inner_h + border * 2 + footer_h;
    (u, border, footer_h, out_w, out_h)
}

fn fill_rgba_rect(img: &mut RgbaImage, x0: i32, y0: i32, w: i32, h: i32, col: Rgba<u8>) {
    let iw = img.width() as i32;
    let ih = img.height() as i32;
    for y in y0.max(0)..(y0 + h).min(ih) {
        for x in x0.max(0)..(x0 + w).min(iw) {
            img.put_pixel(x as u32, y as u32, col);
        }
    }
}

fn draw_pixel_grid(
    img: &mut RgbaImage,
    x0: i32,
    y0: i32,
    scale: i32,
    grid: &[&str],
    palette: impl Fn(char) -> Option<Rgba<u8>>,
) {
    for (ry, row) in grid.iter().enumerate() {
        for (rx, ch) in row.chars().enumerate() {
            if let Some(col) = palette(ch) {
                fill_rgba_rect(
                    img,
                    x0 + (rx as i32) * scale,
                    y0 + (ry as i32) * scale,
                    scale,
                    scale,
                    col,
                );
            }
        }
    }
}

/// Generates a rich handcrafted Stardew-style wooden Polaroid frame PNG (transparent inner viewport)
/// with layered oak bevels, wood grain, brass corner brackets & studs, a top golden star ornament,
/// a recessed parchment plaque, a 12x12 multi-tone pixel Junimo medallion, crisp 5x7 typography,
/// and a right-aligned golden `LIVE` pill badge.
pub fn generate_transparent_frame_overlay(inner_w: u32, inner_h: u32, caption: &str) -> RgbaImage {
    let (u_u32, border_u32, footer_h_u32, out_w, out_h) = live_frame_metrics(inner_w, inner_h);
    let u = u_u32 as i32;
    let border = border_u32 as i32;
    let footer_h = footer_h_u32 as i32;
    let ow = out_w as i32;
    let oh = out_h as i32;
    let iw = inner_w as i32;
    let ih = inner_h as i32;

    // Palette
    let outline = Rgba([52, 22, 10, 255]);
    let wood_dark = Rgba([94, 45, 22, 255]);
    let wood_mid = Rgba([164, 92, 42, 255]);
    let wood_grain = Rgba([142, 76, 33, 255]);
    let wood_hi = Rgba([226, 158, 86, 255]);
    let wood_plank = Rgba([186, 112, 54, 255]);
    let brass_hi = Rgba([255, 226, 128, 255]);
    let brass_mid = Rgba([226, 168, 56, 255]);
    let brass_dark = Rgba([130, 78, 22, 255]);
    let parch_bg = Rgba([251, 232, 190, 255]);
    let parch_edge = Rgba([234, 206, 152, 255]);
    let parch_line = Rgba([196, 146, 82, 255]);
    let ink_dark = Rgba([54, 24, 11, 255]);
    let ink_sub = Rgba([136, 76, 36, 255]);
    let ink_shadow = Rgba([228, 198, 144, 255]);

    // 1. Base outer frame + layered 3D wood bevel
    let mut out = RgbaImage::from_pixel(out_w, out_h, outline);
    fill_rgba_rect(&mut out, u, u, ow - 2 * u, oh - 2 * u, wood_dark);
    fill_rgba_rect(&mut out, 2 * u, 2 * u, ow - 4 * u, oh - 4 * u, wood_mid);

    // Top & left sunlit bevel highlights; bottom & right shadow bevels
    fill_rgba_rect(&mut out, 2 * u, 2 * u, ow - 4 * u, u, wood_hi);
    fill_rgba_rect(&mut out, 2 * u, 2 * u, u, oh - 4 * u, wood_hi);
    fill_rgba_rect(&mut out, 2 * u, oh - 3 * u, ow - 4 * u, u, wood_dark);
    fill_rgba_rect(&mut out, ow - 3 * u, 2 * u, u, oh - 4 * u, wood_dark);

    // Procedural horizontal/vertical pixel wood grain texture
    let mut gx = 4 * u;
    while gx < ow - 4 * u {
        let len = (10 + ((gx * 7) % 14)) * u;
        let gy_top = 4 * u + ((gx / u) % 3) * u;
        fill_rgba_rect(&mut out, gx, gy_top, len.min(ow - 4 * u - gx), u, wood_grain);
        let gy_bot = oh - 6 * u - ((gx / u) % 2) * u;
        fill_rgba_rect(&mut out, gx, gy_bot, len.min(ow - 4 * u - gx), u, wood_plank);
        gx += len + 5 * u;
    }
    let mut gy = 4 * u;
    while gy < oh - 4 * u {
        let len = (9 + ((gy * 5) % 12)) * u;
        let gx_l = 4 * u + ((gy / u) % 3) * u;
        fill_rgba_rect(&mut out, gx_l, gy, u, len.min(oh - 4 * u - gy), wood_grain);
        let gx_r = ow - 5 * u - ((gy / u) % 3) * u;
        fill_rgba_rect(&mut out, gx_r, gy, u, len.min(oh - 4 * u - gy), wood_plank);
        gy += len + 6 * u;
    }

    // 2. Inner recessed shadow lip + thin golden brass trim around the photo viewport
    fill_rgba_rect(
        &mut out,
        border - 2 * u,
        border - 2 * u,
        iw + 4 * u,
        ih + 4 * u,
        brass_mid,
    );
    fill_rgba_rect(
        &mut out,
        border - u,
        border - u,
        iw + 2 * u,
        ih + 2 * u,
        outline,
    );
    // Punch transparent inner photo viewport
    fill_rgba_rect(&mut out, border, border, iw, ih, Rgba([0, 0, 0, 0]));

    // 3. Top-center golden pixel star ornament on the top wooden beam
    let star_grid = [
        "..H..",
        "..G..",
        "HGGGD",
        "..G..",
        "..D..",
    ];
    draw_pixel_grid(
        &mut out,
        (ow / 2) - (5 * u) / 2,
        3 * u,
        u,
        &star_grid,
        |c| match c {
            'H' => Some(brass_hi),
            'G' => Some(brass_mid),
            'D' => Some(brass_dark),
            _ => None,
        },
    );

    // 4. Four brass corner L-brackets with specular rivets
    let rivet_tl = [
        "DDDDDD",
        "DHHHHG",
        "DHGGGD",
        "DHGDD.",
        "DHGD..",
        "DGD...",
    ];
    let rivet_tr = [
        "DDDDDD",
        "GHHHHD",
        "DGGGHD",
        ".DDGHD",
        "..DGHD",
        "...DGD",
    ];
    let rivet_bl = [
        "DGD...",
        "DHGD..",
        "DHGDD.",
        "DHGGGD",
        "DGGGGD",
        "DDDDDD",
    ];
    let rivet_br = [
        "...DGD",
        "..DGHD",
        ".DDGHD",
        "DGGGHD",
        "DGGGGD",
        "DDDDDD",
    ];
    let brass_pal = |c: char| match c {
        'H' => Some(brass_hi),
        'G' => Some(brass_mid),
        'D' => Some(brass_dark),
        _ => None,
    };
    draw_pixel_grid(&mut out, u, u, u, &rivet_tl, brass_pal);
    draw_pixel_grid(&mut out, ow - 7 * u, u, u, &rivet_tr, brass_pal);
    draw_pixel_grid(&mut out, u, oh - 7 * u, u, &rivet_bl, brass_pal);
    draw_pixel_grid(&mut out, ow - 7 * u, oh - 7 * u, u, &rivet_br, brass_pal);

    // Subtle Stardew notched outer corners (1u x 1u dark wood trim)
    for (cx, cy) in [(0, 0), (ow - u, 0), (0, oh - u), (ow - u, oh - u)] {
        fill_rgba_rect(&mut out, cx, cy, u, u, outline);
    }

    // 5. Recessed Polaroid Parchment Plaque Footer
    let fx = border - u;
    let fy = border + ih + 3 * u;
    let fw = iw + 2 * u;
    let fh = footer_h - 5 * u;

    // Plaque outer dark recess & brass rim
    fill_rgba_rect(&mut out, fx - u, fy - u, fw + 2 * u, fh + 2 * u, outline);
    fill_rgba_rect(&mut out, fx, fy, fw, fh, parch_edge);
    fill_rgba_rect(&mut out, fx + u, fy + u, fw - 2 * u, fh - 2 * u, parch_bg);
    // Vintage inner pinstripe rectangle
    fill_rgba_rect(&mut out, fx + 2 * u, fy + 2 * u, fw - 4 * u, u, parch_line);
    fill_rgba_rect(&mut out, fx + 2 * u, fy + fh - 3 * u, fw - 4 * u, u, parch_line);
    fill_rgba_rect(&mut out, fx + 2 * u, fy + 2 * u, u, fh - 4 * u, parch_line);
    fill_rgba_rect(&mut out, fx + fw - 3 * u, fy + 2 * u, u, fh - 4 * u, parch_line);

    // 6. Left: Handcrafted 12x12 Multi-Tone Pixel Junimo Medallion
    let med_size = 18 * u;
    let mx = fx + 5 * u;
    let my = fy + (fh - med_size) / 2;
    fill_rgba_rect(&mut out, mx, my, med_size, med_size, outline);
    fill_rgba_rect(&mut out, mx + u, my + u, med_size - 2 * u, med_size - 2 * u, brass_mid);
    fill_rgba_rect(&mut out, mx + 2 * u, my + 2 * u, med_size - 4 * u, med_size - 4 * u, Rgba([236, 248, 224, 255]));

    let junimo_12 = [
        ".....LL.....",
        "....LGG.....",
        "...KKKKKK...",
        "..KHHGGGGK..",
        ".KHHGGGGGGK.",
        "KGGGGGGGGGGK",
        "KGKGGGGGKGKK",
        "KGRGGGGGGGRK",
        ".KGGGGGGGGK.",
        "..KGGDDGGK..",
        "...KK..KK...",
        "....SSSS....",
    ];
    draw_pixel_grid(
        &mut out,
        mx + 3 * u,
        my + 3 * u,
        u,
        &junimo_12,
        |c| match c {
            'L' => Some(Rgba([144, 224, 96, 255])),
            'H' => Some(Rgba([158, 234, 124, 255])),
            'G' => Some(Rgba([82, 174, 58, 255])),
            'D' => Some(Rgba([54, 132, 42, 255])),
            'R' => Some(Rgba([244, 142, 136, 255])),
            'K' => Some(Rgba([46, 22, 12, 255])),
            'S' => Some(Rgba([188, 210, 174, 255])),
            _ => None,
        },
    );

    // 7. Center-Left: Bold 5x7 Pixel Title ("JUNIMOBOX") + Clean Date/Caption Subtitle
    let text_x = mx + med_size + 6 * u;
    let title_y = fy + 5 * u;
    let sub_y = fy + 16 * u;

    // Reserve space on the right for the LIVE pill badge
    let pill_w = 45 * u;
    let pill_h = 15 * u;
    let pill_x = fx + fw - pill_w - 6 * u;
    let pill_y = fy + (fh - pill_h) / 2;
    let max_text_x = pill_x - 5 * u;

    // Draw "JUNIMOBOX" with warm drop shadow (5x7 glyphs at scale = u)
    draw_text_5x7(&mut out, text_x + u / 2, title_y + u / 2, "JUNIMOBOX", u, ink_shadow, max_text_x);
    draw_text_5x7(&mut out, text_x, title_y, "JUNIMOBOX", u, ink_dark, max_text_x);

    // Draw subtitle caption (e.g. "Y2 FALL D08  -  STARDEW VALLEY")
    let sub_clean = caption.trim().to_uppercase();
    let sub_line = if sub_clean.is_empty() {
        "STARDEW VALLEY".to_string()
    } else if sub_clean.len() <= 16 {
        format!("{sub_clean}  -  STARDEW VALLEY")
    } else {
        sub_clean
    };
    let sub_scale = (u - 1).max(1);
    draw_text_5x7(&mut out, text_x, sub_y, &sub_line, sub_scale, ink_sub, max_text_x);

    // 8. Right: Handcrafted Golden `◎ LIVE` Pill Badge
    if pill_x > text_x + 20 * u {
        fill_rgba_rect(&mut out, pill_x + u, pill_y, pill_w - 2 * u, pill_h, outline);
        fill_rgba_rect(&mut out, pill_x, pill_y + u, pill_w, pill_h - 2 * u, outline);
        fill_rgba_rect(&mut out, pill_x + u, pill_y + u, pill_w - 2 * u, pill_h - 2 * u, brass_mid);
        fill_rgba_rect(
            &mut out,
            pill_x + 2 * u,
            pill_y + 2 * u,
            pill_w - 4 * u,
            pill_h - 4 * u,
            Rgba([58, 26, 14, 255]),
        );

        // Concentric Apple-style Live Photo pixel icon (9x9)
        let live_icon = [
            "..G.G.G..",
            ".G.....G.",
            "G..HHH..G",
            "..H...H..",
            "G.H.W.H.G",
            "..H...H..",
            "G..HHH..G",
            ".G.....G.",
            "..G.G.G..",
        ];
        draw_pixel_grid(
            &mut out,
            pill_x + 5 * u,
            pill_y + 3 * u,
            u,
            &live_icon,
            |c| match c {
                'W' => Some(Rgba([255, 250, 220, 255])),
                'H' => Some(brass_hi),
                'G' => Some(brass_mid),
                _ => None,
            },
        );

        // Crisp "LIVE" text inside pill
        draw_text_5x7(
            &mut out,
            pill_x + 18 * u,
            pill_y + 4 * u,
            "LIVE",
            u,
            brass_hi,
            pill_x + pill_w - 3 * u,
        );
    }

    out
}

/// Loads a user-imported transparent PNG border and resizes it cleanly to match the viewport.
pub fn load_custom_frame_overlay(frame_path: &Path, target_w: u32, target_h: u32) -> Result<RgbaImage, String> {
    let img = image::open(frame_path)
        .map_err(|e| format!("读取自定义边框图片失败: {e}"))?
        .to_rgba8();
    if img.width() == target_w && img.height() == target_h {
        return Ok(img);
    }
    Ok(image::imageops::resize(
        &img,
        target_w,
        target_h,
        image::imageops::FilterType::Lanczos3,
    ))
}

/// Alpha-composites an RGBA overlay of identical dimensions onto an RGB image.
pub fn composite_custom_overlay_on_rgb(src: &RgbImage, overlay: &RgbaImage) -> RgbImage {
    let mut out = src.clone();
    let w = out.width().min(overlay.width());
    let h = out.height().min(overlay.height());
    for y in 0..h {
        for x in 0..w {
            let fg = overlay.get_pixel(x, y);
            let a = fg[3] as u32;
            if a == 0 {
                continue;
            }
            if a == 255 {
                out.put_pixel(x, y, Rgb([fg[0], fg[1], fg[2]]));
            } else {
                let bg = out.get_pixel(x, y);
                let inv = 255 - a;
                let r = ((fg[0] as u32 * a + bg[0] as u32 * inv + 127) / 255) as u8;
                let g = ((fg[1] as u32 * a + bg[1] as u32 * inv + 127) / 255) as u8;
                let b = ((fg[2] as u32 * a + bg[2] as u32 * inv + 127) / 255) as u8;
                out.put_pixel(x, y, Rgb([r, g, b]));
            }
        }
    }
    out
}

/// Composites a pre-generated JunimoBOX wooden Polaroid overlay onto an RGB image
/// so static keyframes and video overlays match 100% pixel-for-pixel without rendering twice.
pub fn composite_live_frame_with_overlay(src: &RgbImage, overlay: &RgbaImage) -> RgbImage {
    let (_, border, _, out_w, out_h) = live_frame_metrics(src.width(), src.height());
    let mut out = RgbImage::from_pixel(out_w, out_h, Rgb([52, 22, 10]));
    for y in 0..src.height() {
        for x in 0..src.width() {
            out.put_pixel(x + border, y + border, *src.get_pixel(x, y));
        }
    }
    for y in 0..out_h.min(overlay.height()) {
        for x in 0..out_w.min(overlay.width()) {
            let px = *overlay.get_pixel(x, y);
            if px[3] > 0 {
                out.put_pixel(x, y, Rgb([px[0], px[1], px[2]]));
            }
        }
    }
    out
}

fn draw_text_5x7(
    img: &mut RgbaImage,
    mut x: i32,
    y: i32,
    text: &str,
    scale: i32,
    col: Rgba<u8>,
    max_x: i32,
) {
    for ch in text.chars() {
        if x + 5 * scale > max_x {
            break;
        }
        if let Some(glyph) = glyph_5x7(ch) {
            for (ry, row) in glyph.iter().enumerate() {
                for (rx, bit) in row.chars().enumerate() {
                    if bit == '#' {
                        fill_rgba_rect(
                            img,
                            x + (rx as i32) * scale,
                            y + (ry as i32) * scale,
                            scale,
                            scale,
                            col,
                        );
                    }
                }
            }
        }
        x += 6 * scale;
    }
}

fn glyph_5x7(c: char) -> Option<[&'static str; 7]> {
    Some(match c {
        'A' => [".###.", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
        'B' => ["####.", "#...#", "#...#", "####.", "#...#", "#...#", "####."],
        'C' => [".####", "#....", "#....", "#....", "#....", "#....", ".####"],
        'D' => ["####.", "#...#", "#...#", "#...#", "#...#", "#...#", "####."],
        'E' => ["#####", "#....", "#....", "####.", "#....", "#....", "#####"],
        'F' => ["#####", "#....", "#....", "####.", "#....", "#....", "#...."],
        'G' => [".####", "#....", "#....", "#..##", "#...#", "#...#", ".###."],
        'H' => ["#...#", "#...#", "#...#", "#####", "#...#", "#...#", "#...#"],
        'I' => [".###.", "..#..", "..#..", "..#..", "..#..", "..#..", ".###."],
        'J' => ["..###", "...#.", "...#.", "...#.", "#..#.", "#..#.", ".##.."],
        'K' => ["#...#", "#..#.", "#.#..", "##...", "#.#..", "#..#.", "#...#"],
        'L' => ["#....", "#....", "#....", "#....", "#....", "#....", "#####"],
        'M' => ["#...#", "##.##", "#.#.#", "#...#", "#...#", "#...#", "#...#"],
        'N' => ["#...#", "##..#", "#.#.#", "#..##", "#...#", "#...#", "#...#"],
        'O' => [".###.", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        'P' => ["####.", "#...#", "#...#", "####.", "#....", "#....", "#...."],
        'Q' => [".###.", "#...#", "#...#", "#...#", "#.#.#", "#..#.", ".##.#"],
        'R' => ["####.", "#...#", "#...#", "####.", "#.#..", "#..#.", "#...#"],
        'S' => [".####", "#....", "#....", ".###.", "....#", "....#", "####."],
        'T' => ["#####", "..#..", "..#..", "..#..", "..#..", "..#..", "..#.."],
        'U' => ["#...#", "#...#", "#...#", "#...#", "#...#", "#...#", ".###."],
        'V' => ["#...#", "#...#", "#...#", "#...#", "#...#", ".#.#.", "..#.."],
        'W' => ["#...#", "#...#", "#...#", "#...#", "#.#.#", "##.##", "#...#"],
        'X' => ["#...#", "#...#", ".#.#.", "..#..", ".#.#.", "#...#", "#...#"],
        'Y' => ["#...#", "#...#", ".#.#.", "..#..", "..#..", "..#..", "..#.."],
        'Z' => ["#####", "....#", "...#.", "..#..", ".#...", "#....", "#####"],
        '0' => [".###.", "#..##", "#.#.#", "#.#.#", "##..#", "#...#", ".###."],
        '1' => ["..#..", ".##..", "..#..", "..#..", "..#..", "..#..", ".###."],
        '2' => [".###.", "#...#", "....#", "..##.", ".#...", "#....", "#####"],
        '3' => ["####.", "....#", "....#", ".###.", "....#", "....#", "####."],
        '4' => ["#...#", "#...#", "#...#", "#####", "....#", "....#", "....#"],
        '5' => ["#####", "#....", "####.", "....#", "....#", "#...#", ".###."],
        '6' => [".###.", "#....", "####.", "#...#", "#...#", "#...#", ".###."],
        '7' => ["#####", "....#", "...#.", "..#..", ".#...", ".#...", ".#..."],
        '8' => [".###.", "#...#", "#...#", ".###.", "#...#", "#...#", ".###."],
        '9' => [".###.", "#...#", "#...#", ".####", "....#", "...#.", ".##.."],
        '-' => [".....", ".....", ".....", "#####", ".....", ".....", "....."],
        '.' => [".....", ".....", ".....", ".....", ".....", ".##..", ".##.."],
        ':' => [".....", "..#..", "..#..", ".....", "..#..", "..#..", "....."],
        '/' => ["....#", "...#.", "...#.", "..#..", ".#...", ".#...", "#...."],
        ' ' => [".....", ".....", ".....", ".....", ".....", ".....", "....."],
        _ => return None,
    })
}

pub(crate) fn resolve_output_dir(custom_out_dir: Option<&Path>) -> PathBuf {
    let dir = if let Some(cd) = custom_out_dir {
        cd.to_path_buf()
    } else {
        crate::config::user_home_dir()
            .map(|h| h.join("Desktop"))
            .filter(|d| d.is_dir())
            .unwrap_or_else(|| AppConfig::data_root_dir().join("live_photos"))
    };
    let _ = fs::create_dir_all(&dir);
    dir
}

fn extract_keyframe_rgb(job: &LivePhotoReadyJob) -> Result<RgbImage, String> {
    let raw_path = Path::new(&job.temp_dir).join("frames.rgba");
    let frame_bytes = (job.width as u64)
        .saturating_mul(job.height as u64)
        .saturating_mul(4);
    const MAX_FRAME_BYTES: u64 = 128 * 1024 * 1024;
    if frame_bytes == 0 || frame_bytes > MAX_FRAME_BYTES {
        return Err("实况帧尺寸无效或超出安全上限".into());
    }
    let mut file = fs::File::open(&raw_path).map_err(|e| format!("读取实况帧数据失败: {e}"))?;
    let file_len = file
        .metadata()
        .map_err(|e| format!("读取实况帧元信息失败: {e}"))?
        .len();
    let total_frames = file_len / frame_bytes;
    if total_frames == 0 {
        return Err("实况帧数据为空".into());
    }
    let idx = (job.key_frame_index as u64).min(total_frames - 1);
    file.seek(SeekFrom::Start(idx * frame_bytes))
        .map_err(|e| format!("定位关键帧偏移失败: {e}"))?;
    let mut slice = vec![0u8; frame_bytes as usize];
    file.read_exact(&mut slice)
        .map_err(|e| format!("读取关键帧像素失败: {e}"))?;
    let mut rgb = RgbImage::new(job.width, job.height);
    for (p, chunk) in rgb.pixels_mut().zip(slice.chunks_exact(4)) {
        *p = Rgb([chunk[0], chunk[1], chunk[2]]);
    }
    Ok(rgb)
}

fn encode_jpeg_bytes(img: &RgbImage) -> Result<Vec<u8>, String> {
    let mut buf = Cursor::new(Vec::new());
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 92);
    enc.encode(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgb8)
        .map_err(|e| format!("编码 JPEG 失败: {e}"))?;
    Ok(buf.into_inner())
}

struct FfmpegEncodeParams<'a> {
    raw_path: &'a Path,
    width: u32,
    height: u32,
    fps: u8,
    overlay_path: Option<(&'a Path, u32, u32)>,
    overlay_uses_pad: bool,
    extra_args: &'a [&'a str],
    out_path: &'a Path,
}

const FFMPEG_BASENAME: &str = if cfg!(target_os = "windows") {
    "ffmpeg.exe"
} else {
    "ffmpeg"
};
const MISSING_BUNDLED_FFMPEG: &str =
    "未找到随程序提供的 FFmpeg。已保存高清关键帧；请重新安装完整的 JunimoBOX 软件包以导出实况视频。";

fn executable_file(path: &Path) -> bool {
    let Ok(metadata) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o111 == 0 {
            return false;
        }
    }
    metadata.is_file()
}

fn select_ffmpeg(
    app_exe: Option<&Path>,
    macos_bundle: bool,
    system_dirs: impl IntoIterator<Item = PathBuf>,
    usable: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let package_dirs = app_exe
        .and_then(Path::parent)
        .filter(|dir| dir.is_absolute())
        .into_iter()
        .flat_map(|dir| {
            let resources = if macos_bundle && dir.ends_with("Contents/MacOS") {
                dir.parent().map(|contents| contents.join("Resources"))
            } else {
                None
            };
            resources
                .into_iter()
                .chain(std::iter::once(dir.to_path_buf()))
        })
        .map(|dir| dir.join("FFmpeg"));
    package_dirs
        .chain(system_dirs.into_iter().filter(|dir| dir.is_absolute()))
        .map(|dir| dir.join(FFMPEG_BASENAME))
        .find(|candidate| usable(candidate))
}

pub(crate) fn ffmpeg_executable() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok();
    let path = std::env::var_os("PATH").unwrap_or_default();
    select_ffmpeg(
        exe.as_deref(),
        cfg!(target_os = "macos"),
        std::env::split_paths(&path),
        executable_file,
    )
}

fn run_ffmpeg_encode(p: &FfmpegEncodeParams<'_>) -> Result<(), String> {
    let ffmpeg = ffmpeg_executable().ok_or_else(|| "NO_FFMPEG".to_string())?;
    let mut cmd = Command::new(ffmpeg);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let size = format!("{}x{}", p.width, p.height);
    let fps_s = p.fps.max(1).to_string();
    cmd.args([
        "-nostdin",
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgba",
        "-s",
        &size,
        "-r",
        &fps_s,
        "-i",
    ])
    .arg(p.raw_path);

    if let Some((ov, ow, oh)) = p.overlay_path {
        let filter = if p.overlay_uses_pad {
            let (_, border, _, out_w, out_h) = live_frame_metrics(p.width, p.height);
            format!(
                "[0:v]pad={out_w}:{out_h}:{border}:{border}:color=#34160a[bg];[bg][1:v]overlay=0:0,scale=trunc(iw/2)*2:trunc(ih/2)*2"
            )
        } else {
            "[0:v][1:v]overlay=0:0,scale=trunc(iw/2)*2:trunc(ih/2)*2".to_string()
        };
        // Rust already decoded the optional PNG to RGBA; pass one raw frame
        // rather than encoding/decoding another PNG in the helper.
        let overlay_size = format!("{ow}x{oh}");
        cmd.args(["-f", "rawvideo", "-pix_fmt", "rgba", "-s", &overlay_size, "-i"])
            .arg(ov)
            .args(["-filter_complex", &filter]);
    } else {
        cmd.args(["-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2"]);
    }

    cmd.args(["-c:v", "libx264", "-preset", "fast", "-crf", "20", "-pix_fmt", "yuv420p"]);
    for a in p.extra_args {
        cmd.arg(a);
    }
    cmd.arg(p.out_path);

    let res = cmd.output().map_err(|e| format!("无法启动 FFmpeg: {e}"))?;
    if !res.status.success() {
        return Err(format!(
            "ffmpeg 编码失败: {}",
            String::from_utf8_lossy(&res.stderr).trim()
        ));
    }
    Ok(())
}

/// Exports a captured Live Photo raw frame job into iOS Live Photo, Android Motion Photo,
/// and/or standard desktop MP4, optionally compositing a JunimoBOX pixel wooden frame.
pub fn export_live_photo_job(
    job: &LivePhotoReadyJob,
    targets: &LivePhotoExportTargets,
    custom_out_dir: Option<&Path>,
) -> Result<LivePhotoExportResult, String> {
    if !targets.any_selected() {
        return Err("请至少选择一种导出格式（iOS / Android / 电脑版 MP4）".into());
    }
    let raw_path = Path::new(&job.temp_dir).join("frames.rgba");
    if !raw_path.is_file() {
        return Err("未找到实况原始帧文件，请重新拍摄".into());
    }

    let caption = if targets.caption.trim().is_empty() {
        if job.game_date.trim().is_empty() {
            "STARDEW LIVE".to_string()
        } else {
            job.game_date.replace('_', " ")
        }
    } else {
        targets.caption.trim().to_string()
    };

    // 1. Extract keyframe & prepare optional frame overlay (user-imported PNG or built-in default)
    let key_raw = extract_keyframe_rgb(job)?;
    let (key_final, overlay_path, overlay_uses_pad) = if targets.add_frame {
        let ov_path = Path::new(&job.temp_dir).join("frame_overlay.rgba");
        if let Some(custom_p) = targets.custom_frame_path.as_deref().filter(|p| p.is_file()) {
            let custom_ov = load_custom_frame_overlay(custom_p, job.width, job.height)?;
            fs::write(&ov_path, custom_ov.as_raw())
                .map_err(|e| format!("保存自定义边框遮罩失败: {e}"))?;
            let framed = composite_custom_overlay_on_rgb(&key_raw, &custom_ov);
            (framed, Some((ov_path, custom_ov.width(), custom_ov.height())), false)
        } else {
            let ov = generate_transparent_frame_overlay(job.width, job.height, &caption);
            fs::write(&ov_path, ov.as_raw())
                .map_err(|e| format!("生成视频边框遮罩失败: {e}"))?;
            let framed = composite_live_frame_with_overlay(&key_raw, &ov);
            (framed, Some((ov_path, ov.width(), ov.height())), true)
        }
    } else {
        (key_raw, None, false)
    };

    let preview_path = Path::new(&job.temp_dir).join("preview.png");
    let _ = key_final.save(&preview_path);
    let base_jpeg = encode_jpeg_bytes(&key_final)?;

    let out_dir = resolve_output_dir(custom_out_dir);
    let stem = format!(
        "JunimoBox-LivePhoto-{}",
        crate::companion::sanitize_cache_filename(&job.job_id)
    );
    let mut outputs = Vec::new();
    let mut warning = None;

    // 3. iOS / macOS Live Photo (paired JPG + MOV with shared Apple Content Identifier UUID)
    if targets.ios {
        let uuid = generate_asset_uuid();
        let ios_jpg = out_dir.join(format!("{stem}_iOS.jpg"));
        let ios_mov = out_dir.join(format!("{stem}_iOS.mov"));
        let tagged_jpg = inject_apple_live_photo_exif(&base_jpeg, &uuid);

        let meta_id = format!("com.apple.quicktime.content.identifier={uuid}");
        let mov_res = run_ffmpeg_encode(&FfmpegEncodeParams {
            raw_path: &raw_path,
            width: job.width,
            height: job.height,
            fps: job.fps,
            overlay_path: overlay_path
                .as_ref()
                .map(|(path, w, h)| (path.as_path(), *w, *h)),
            overlay_uses_pad,
            extra_args: &[
                "-movflags",
                "+faststart+use_metadata_tags",
                "-metadata:g",
                &meta_id,
                "-metadata:g",
                "com.apple.quicktime.still-image-time=0",
            ],
            out_path: &ios_mov,
        });
        match mov_res {
            Ok(()) => {
                fs::write(&ios_jpg, &tagged_jpg)
                    .map_err(|e| format!("保存 iOS Live Photo 静态图失败: {e}"))?;
                outputs.push(LivePhotoOutputFile {
                    platform: "iOS",
                    label: "iOS Live Photo 静态图 (.jpg)".into(),
                    path: ios_jpg,
                });
                outputs.push(LivePhotoOutputFile {
                    platform: "iOS",
                    label: "iOS Live Photo 实况视频 (.mov)".into(),
                    path: ios_mov,
                });
            }
            Err(e) if e == "NO_FFMPEG" => {
                warning = Some(MISSING_BUNDLED_FFMPEG.into());
            }
            Err(e) => return Err(e),
        }
    }

    // 4. Desktop MP4 & Android Motion Photo (share one H.264 +faststart MP4 encode!)
    if (targets.mp4 || targets.android) && warning.is_none() {
        let is_temp_mp4 = !targets.mp4;
        let mp4_path = if targets.mp4 {
            out_dir.join(format!("{stem}_PC.mp4"))
        } else {
            Path::new(&job.temp_dir).join("motion_tmp.mp4")
        };
        let _temp_mp4_guard = if is_temp_mp4 {
            Some(crate::util::TempPathGuard::new(mp4_path.clone()))
        } else {
            None
        };

        match run_ffmpeg_encode(&FfmpegEncodeParams {
            raw_path: &raw_path,
            width: job.width,
            height: job.height,
            fps: job.fps,
            overlay_path: overlay_path
                .as_ref()
                .map(|(path, w, h)| (path.as_path(), *w, *h)),
            overlay_uses_pad,
            extra_args: &["-movflags", "+faststart"],
            out_path: &mp4_path,
        }) {
            Ok(()) => {
                if targets.mp4 {
                    outputs.push(LivePhotoOutputFile {
                        platform: "PC",
                        label: "电脑版标准视频 (.mp4)".into(),
                        path: mp4_path.clone(),
                    });
                }
                if targets.android {
                    let mp4_bytes = fs::read(&mp4_path)
                        .map_err(|e| format!("读取 MP4 用于合成 Android 实况失败: {e}"))?;
                    let fps_f = job.fps.max(1) as f64;
                    let ts_us = ((job.key_frame_index as f64 / fps_f) * 1_000_000.0).round() as i64;
                    let motion_bytes = build_android_motion_photo(&base_jpeg, &mp4_bytes, ts_us);
                    let android_jpg = out_dir.join(format!("{stem}_Android_Motion.jpg"));
                    fs::write(&android_jpg, &motion_bytes)
                        .map_err(|e| format!("保存 Android 实况照片失败: {e}"))?;
                    outputs.push(LivePhotoOutputFile {
                        platform: "Android",
                        label: "Android 实况照片 (单文件 .jpg)".into(),
                        path: android_jpg,
                    });
                }
            }
            Err(e) if e == "NO_FFMPEG" => {
                warning = Some(MISSING_BUNDLED_FFMPEG.into());
            }
            Err(e) => return Err(e),
        }
    }

    // Fallback: if ffmpeg was missing, at least save the crisp framed keyframe PNG
    if outputs.is_empty() {
        let fallback_png = out_dir.join(format!("{stem}_KeyFrame.png"));
        key_final
            .save(&fallback_png)
            .map_err(|e| format!("保存关键帧静态图失败: {e}"))?;
        outputs.push(LivePhotoOutputFile {
            platform: "PNG",
            label: "高清关键帧静态图 (.png)".into(),
            path: fallback_png,
        });
    }

    Ok(LivePhotoExportResult {
        job: job.clone(),
        preview_path,
        outputs,
        warning,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn injects_apple_content_identifier_exif_and_builds_android_motion_photo() {
        let img = RgbImage::from_pixel(64, 48, Rgb([124, 186, 86]));
        let jpeg = encode_jpeg_bytes(&img).unwrap();
        let uuid = generate_asset_uuid();
        assert_eq!(uuid.len(), 36);

        let ios = inject_apple_live_photo_exif(&jpeg, &uuid);
        assert_eq!(&ios[..4], &[0xFF, 0xD8, 0xFF, 0xE1]);
        assert!(ios.windows(9).any(|w| w == b"Apple iOS"));
        assert!(ios.windows(uuid.len()).any(|w| w == uuid.as_bytes()));

        let fake_mp4 = b"\x00\x00\x00\x18ftypmp42\x00\x00\x00\x00mp42isom";
        let android = build_android_motion_photo(&jpeg, fake_mp4, 500_000);
        assert_eq!(&android[..4], &[0xFF, 0xD8, 0xFF, 0xE1]);
        assert!(android.ends_with(fake_mp4));
        let marker = format!("Item:Length=\"{}\"", fake_mp4.len());
        assert!(android.windows(marker.len()).any(|w| w == marker.as_bytes()));
    }

    #[test]
    fn generates_transparent_center_frame_overlay() {
        let (_, border, _, out_w, out_h) = live_frame_metrics(640, 360);
        let ov = generate_transparent_frame_overlay(640, 360, "Y2 FALL D08");
        assert_eq!(ov.width(), out_w);
        assert_eq!(ov.height(), out_h);
        assert_eq!(ov.get_pixel(border + 40, border + 40)[3], 0); // transparent center
        assert_eq!(ov.get_pixel(2, 2)[3], 255); // solid wood border
    }

    #[test]
    fn exports_all_three_platforms_with_junimobox_frame() {
        let base = std::env::temp_dir().join(format!("junimobox_lp_e2e_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let raw_dir = base.join("raw");
        let out_dir = base.join("out");
        fs::create_dir_all(&raw_dir).unwrap();

        let (w, h, frames) = (160u32, 90u32, 6u32);
        let mut raw = Vec::with_capacity((w * h * 4 * frames) as usize);
        for f in 0..frames {
            for _ in 0..(w * h) {
                raw.extend_from_slice(&[(80 + f * 20) as u8, 160, 72, 255]);
            }
        }
        fs::write(raw_dir.join("frames.rgba"), &raw).unwrap();

        let job = LivePhotoReadyJob {
            job_id: "test_20261210".into(),
            completion_token: None,
            temp_dir: raw_dir.to_string_lossy().into_owned(),
            width: w,
            height: h,
            fps: 15,
            frame_count: frames,
            key_frame_index: 0,
            game_date: "Y2_fall_D08".into(),
            mode: "start_after_countdown".into(),
        };
        let targets = LivePhotoExportTargets::from_default(
            LivePhotoDefaultFormat::AllPlatforms,
            true,
            String::new(),
            None,
        );
        let res = export_live_photo_job(&job, &targets, Some(&out_dir)).unwrap();
        assert!(res.preview_path.is_file());
        assert_eq!(res.warning.is_none(), ffmpeg_executable().is_some());
        if res.warning.is_none() {
            assert_eq!(res.outputs.len(), 4); // iOS jpg + mov, PC mp4, Android motion jpg
            for o in &res.outputs {
                assert!(o.path.is_file(), "missing output {}", o.path.display());
                assert!(fs::metadata(&o.path).unwrap().len() > 1000);
            }
        }
        let _ = fs::remove_dir_all(&base);
    }

}

#[cfg(test)]
mod ffmpeg_selection_tests {
    use super::*;

    #[test]
    fn bundled_encoder_wins_over_path_and_macos_supports_resources() {
        let root = std::env::temp_dir();
        let bin = root.join("JunimoBOX.app/Contents/MacOS/junimobox");
        let resources = root.join("JunimoBOX.app/Contents/Resources/FFmpeg").join(FFMPEG_BASENAME);
        let adjacent = root.join("JunimoBOX.app/Contents/MacOS/FFmpeg").join(FFMPEG_BASENAME);
        let system = root.join("system");
        assert_eq!(select_ffmpeg(Some(&bin), true, [system.clone()], |_| true), Some(resources));
        assert_eq!(select_ffmpeg(Some(&bin), false, [system], |_| true), Some(adjacent));
    }

    #[test]
    fn ffmpeg_ignores_current_directory_and_unusable_bundles() {
        let root = std::env::temp_dir();
        let app = root.join("JunimoBOX");
        let system = root.join("system");
        let expected = system.join(FFMPEG_BASENAME);
        assert_eq!(
            select_ffmpeg(
                Some(&app), false, [PathBuf::new(), PathBuf::from("."), system],
                |path| path == expected || !path.is_absolute(),
            ),
            Some(expected)
        );
        assert_eq!(select_ffmpeg(None, false, [PathBuf::from(".")], |_| true), None);
    }
}
