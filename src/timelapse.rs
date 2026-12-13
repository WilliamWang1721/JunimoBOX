use crate::config::AppConfig;
use image::{Rgb, RgbImage};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct FarmBuildingRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub kind: String,
}

#[derive(Debug, Clone, Default)]
pub struct FarmSnapshotData {
    pub year: i32,
    pub season: String,
    pub day: i32,
    pub buildings: Vec<FarmBuildingRect>,
    pub crops: Vec<(i32, i32)>,
    pub animals: Vec<(i32, i32)>,
}

fn legacy_timelapse_dir(save_folder: &str) -> PathBuf {
    AppConfig::data_root_dir()
        .join("timelapse")
        .join(crate::companion::sanitize_cache_filename(save_folder))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimelapseLibrary {
    pub output_dir: PathBuf,
    legacy_dir: Option<PathBuf>,
    save_tag: String,
}

impl TimelapseLibrary {
    pub fn new(saves_root: &Path, save_folder: &str, output_dir: PathBuf, include_legacy: bool) -> Self {
        let save_path = saves_root.join(save_folder);
        let identity = save_path.canonicalize().unwrap_or(save_path);
        let digest = ring::digest::digest(&ring::digest::SHA256, identity.as_os_str().as_encoded_bytes());
        let slug: String = crate::companion::sanitize_cache_filename(save_folder)
            .chars()
            .take(60)
            .collect();
        let hash: String = digest.as_ref()[..12]
            .iter().map(|byte| format!("{byte:02x}")).collect();
        Self {
            output_dir,
            legacy_dir: include_legacy.then(|| legacy_timelapse_dir(save_folder)),
            save_tag: format!("{slug}-{hash}"),
        }
    }

    pub fn legacy_dir(&self) -> Option<&Path> {
        self.legacy_dir.as_deref().filter(|dir| dir.is_dir())
    }

    fn frame_prefix(&self) -> String {
        format!("JunimoBox-Farm-{}-", self.save_tag)
    }

    pub fn capture(&self, saves_root: &Path, save_folder: &str) -> Result<PathBuf, String> {
        let snap = parse_farm_layout_from_xml(saves_root, save_folder)?;
        let season = match snap.season.as_str() {
            "spring" => "spring",
            "summer" => "summer",
            "fall" => "fall",
            "winter" => "winter",
            _ => return Err("无法识别存档中的农场季节，未保存快照".into()),
        };
        let out = self.output_dir.join(format!(
            "{}y{:02}_{season}_d{:02}.png", self.frame_prefix(), snap.year, snap.day,
        ));
        render_farm_snapshot_png(&snap, &out)
    }

    fn frames(&self) -> Vec<PathBuf> {
        let mut frames = BTreeMap::new();
        let prefix = self.frame_prefix();
        for (folder, prefix) in self.legacy_dir().into_iter().map(|dir| (dir, ""))
            .chain(std::iter::once((self.output_dir.as_path(), prefix.as_str())))
        {
            let Ok(entries) = fs::read_dir(folder) else { continue };
            for entry in entries.flatten() {
                let Some(name) = entry.file_name().into_string().ok() else { continue };
                let Some(date) = name.strip_prefix(prefix).and_then(frame_date) else { continue };
                if entry.file_type().is_ok_and(|kind| kind.is_file()) {
                    // Prefer a configured-folder shot from the same day. Never modify legacy files.
                    frames.insert(date, entry.path());
                }
            }
        }
        frames.into_values().collect()
    }

    pub fn frame_count(&self) -> usize {
        self.frames().len()
    }
}

fn frame_date(name: &str) -> Option<(i32, u8, i32)> {
    let suffix = name.strip_prefix('y')?.strip_suffix(".png")?;
    let (year, rest) = suffix.split_once('_')?;
    let (season, day) = rest.split_once("_d")?;
    let season = match season {
        "spring" => 0,
        "summer" => 1,
        "fall" => 2,
        "winter" => 3,
        _ => return None,
    };
    Some((year.parse().ok()?, season, day.parse().ok()?))
}

fn read_xml_val<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    crate::util::read_xml_tag(xml, tag)
}

/// Parses Farm buildings, crop tile coordinates, and farm animal coordinates directly from Stardew save XML.
pub fn parse_farm_layout_from_xml(saves_root: &Path, save_folder: &str) -> Result<FarmSnapshotData, String> {
    let xml_path = saves_root.join(save_folder).join(save_folder);
    let xml = fs::read_to_string(&xml_path)
        .map_err(|e| format!("无法读取存档主文件 {}: {e}", xml_path.display()))?;

    let year = read_xml_val(&xml, "year").and_then(|s| s.parse().ok()).unwrap_or(1);
    let day = read_xml_val(&xml, "dayOfMonth").and_then(|s| s.parse().ok()).unwrap_or(1);
    let season = read_xml_val(&xml, "currentSeason").unwrap_or("spring").to_string();

    // Narrow to the Farm GameLocation block if present (UTF-8 char-boundary safe)
    let farm_slice = if let Some(idx) = xml.find("<name>Farm</name>") {
        let start = xml[..idx].rfind("<GameLocation").unwrap_or(idx);
        let end = xml[idx..]
            .find("</GameLocation>")
            .map(|e| idx + e)
            .unwrap_or(xml.len());
        &xml[start..end]
    } else {
        &xml
    };

    let mut buildings = Vec::new();
    for chunk in farm_slice.split("<Building").skip(1) {
        let end = chunk.find("</Building>").unwrap_or(chunk.len());
        let b = &chunk[..end];
        let x = read_xml_val(b, "tileX").and_then(|v| v.parse().ok()).unwrap_or(-1);
        let y = read_xml_val(b, "tileY").and_then(|v| v.parse().ok()).unwrap_or(-1);
        let w = read_xml_val(b, "tilesWide").and_then(|v| v.parse().ok()).unwrap_or(4);
        let h = read_xml_val(b, "tilesHigh").and_then(|v| v.parse().ok()).unwrap_or(3);
        let kind = read_xml_val(b, "buildingType").unwrap_or("Building").to_string();
        if x >= 0 && y >= 0 {
            buildings.push(FarmBuildingRect { x, y, w, h, kind });
        }
    }

    let mut crops = Vec::new();
    if let Some(tf_start) = farm_slice.find("<terrainFeatures>") {
        let tf_end = farm_slice[tf_start..]
            .find("</terrainFeatures>")
            .map(|e| tf_start + e)
            .unwrap_or(farm_slice.len());
        for item in farm_slice[tf_start..tf_end].split("<item>").skip(1).take(3500) {
            if item.contains("HoeDirt") && item.contains("<crop>") {
                let x = read_xml_val(item, "X").and_then(|v| v.parse().ok()).unwrap_or(-1);
                let y = read_xml_val(item, "Y").and_then(|v| v.parse().ok()).unwrap_or(-1);
                if x >= 0 && y >= 0 {
                    crops.push((x, y));
                }
            }
        }
    }

    let mut animals = Vec::new();
    if let Some(an_start) = farm_slice.find("<animals>") {
        let an_end = farm_slice[an_start..]
            .find("</animals>")
            .map(|e| an_start + e)
            .unwrap_or(farm_slice.len());
        for item in farm_slice[an_start..an_end].split("<FarmAnimal>").skip(1).take(300) {
            let px = read_xml_val(item, "X").and_then(|v| v.parse::<f32>().ok()).unwrap_or(-64.0);
            let py = read_xml_val(item, "Y").and_then(|v| v.parse::<f32>().ok()).unwrap_or(-64.0);
            let tx = (px / 64.0).round() as i32;
            let ty = (py / 64.0).round() as i32;
            if tx >= 0 && ty >= 0 {
                animals.push((tx, ty));
            }
        }
    }

    Ok(FarmSnapshotData {
        year,
        season,
        day,
        buildings,
        crops,
        animals,
    })
}

fn fill_rect(img: &mut RgbImage, x0: i32, y0: i32, w: i32, h: i32, col: Rgb<u8>) {
    let iw = img.width() as i32;
    let ih = img.height() as i32;
    for y in y0.max(0)..(y0 + h).min(ih) {
        for x in x0.max(0)..(x0 + w).min(iw) {
            img.put_pixel(x as u32, y as u32, col);
        }
    }
}

/// Draws a crisp pixel Junimo icon + 5x7 bitmap "JUNIMOBOX" brand footer on any image!
pub fn apply_junimobox_frame_to_image(src: &RgbImage, caption: &str) -> RgbImage {
    let border = 10u32;
    let footer_h = 36u32;
    let out_w = src.width() + border * 2;
    let out_h = src.height() + border * 2 + footer_h;
    let mut out = RgbImage::from_pixel(out_w, out_h, Rgb([78, 36, 20])); // Deep barn wood

    // Outer brass/wood bevel
    fill_rect(&mut out, 2, 2, out_w as i32 - 4, out_h as i32 - 4, Rgb([154, 82, 36]));
    fill_rect(&mut out, 5, 5, out_w as i32 - 10, out_h as i32 - 10, Rgb([214, 142, 74]));
    fill_rect(&mut out, 8, 8, out_w as i32 - 16, out_h as i32 - 16, Rgb([58, 22, 11]));

    // Copy inner image
    for y in 0..src.height() {
        for x in 0..src.width() {
            out.put_pixel(x + border, y + border, *src.get_pixel(x, y));
        }
    }

    // Parchment brand footer strip
    let fy = (border + src.height() + 4) as i32;
    fill_rect(&mut out, border as i32, fy, src.width() as i32, footer_h as i32 - 6, Rgb([252, 228, 178]));

    // Draw pixel Junimo logo icon on footer left
    let jx = (border + 10) as i32;
    let jy = fy + 6;
    let junimo_grid = [
        "..GG..",
        ".GHHG.",
        "GKGGKG",
        "GGGGGG",
        ".GGGG.",
        ".G..G.",
    ];
    for (ry, row) in junimo_grid.iter().enumerate() {
        for (rx, ch) in row.chars().enumerate() {
            let col = match ch {
                'G' => Rgb([76, 158, 52]),
                'H' => Rgb([132, 218, 112]),
                'K' => Rgb([43, 17, 7]),
                _ => continue,
            };
            fill_rect(&mut out, jx + (rx as i32) * 3, jy + (ry as i32) * 3, 3, 3, col);
        }
    }

    // Draw crisp pixel text: "JUNIMOBOX  <caption_ascii>"
    let label = format!("JUNIMOBOX  {}", caption.to_uppercase());
    draw_bitmap_text(&mut out, jx + 26, fy + 9, &label, 2, Rgb([43, 17, 7]));

    out
}

fn draw_bitmap_text(img: &mut RgbImage, mut x: i32, y: i32, text: &str, scale: i32, col: Rgb<u8>) {
    for ch in text.chars() {
        if let Some(glyph) = glyph_3x5(ch) {
            for (ry, row) in glyph.iter().enumerate() {
                for (rx, bit) in row.chars().enumerate() {
                    if bit == '#' {
                        fill_rect(img, x + (rx as i32) * scale, y + (ry as i32) * scale, scale, scale, col);
                    }
                }
            }
        }
        x += 4 * scale;
        if x + 4 * scale > img.width() as i32 - 14 {
            break;
        }
    }
}

fn glyph_3x5(c: char) -> Option<[&'static str; 5]> {
    Some(match c {
        'A' => [".#.", "#.#", "###", "#.#", "#.#"],
        'B' => ["##.", "#.#", "##.", "#.#", "##."],
        'C' => [".##", "#..", "#..", "#..", ".##"],
        'D' => ["##.", "#.#", "#.#", "#.#", "##."],
        'E' => ["###", "#..", "##.", "#..", "###"],
        'F' => ["###", "#..", "##.", "#..", "#.."],
        'G' => [".##", "#..", "#.#", "#.#", ".##"],
        'H' => ["#.#", "#.#", "###", "#.#", "#.#"],
        'I' => ["###", ".#.", ".#.", ".#.", "###"],
        'J' => ["..#", "..#", "..#", "#.#", ".#."],
        'K' => ["#.#", "#.#", "##.", "#.#", "#.#"],
        'L' => ["#..", "#..", "#..", "#..", "###"],
        'M' => ["#.#", "###", "###", "#.#", "#.#"],
        'N' => ["###", "#.#", "#.#", "#.#", "#.#"],
        'O' => [".#.", "#.#", "#.#", "#.#", ".#."],
        'P' => ["##.", "#.#", "##.", "#..", "#.."],
        'Q' => [".#.", "#.#", "#.#", ".##", "..#"],
        'R' => ["##.", "#.#", "##.", "#.#", "#.#"],
        'S' => [".##", "#..", ".#.", "..#", "##."],
        'T' => ["###", ".#.", ".#.", ".#.", ".#."],
        'U' => ["#.#", "#.#", "#.#", "#.#", "###"],
        'V' => ["#.#", "#.#", "#.#", "#.#", ".#."],
        'W' => ["#.#", "#.#", "###", "###", "#.#"],
        'X' => ["#.#", "#.#", ".#.", "#.#", "#.#"],
        'Y' => ["#.#", "#.#", ".#.", ".#.", ".#."],
        'Z' => ["###", "..#", ".#.", "#..", "###"],
        '0' => ["###", "#.#", "#.#", "#.#", "###"],
        '1' => [".#.", "##.", ".#.", ".#.", "###"],
        '2' => ["##.", "..#", ".#.", "#..", "###"],
        '3' => ["###", "..#", ".##", "..#", "###"],
        '4' => ["#.#", "#.#", "###", "..#", "..#"],
        '5' => ["###", "#..", "##.", "..#", "##."],
        '6' => [".##", "#..", "###", "#.#", "###"],
        '7' => ["###", "..#", ".#.", ".#.", ".#."],
        '8' => ["###", "#.#", "###", "#.#", "###"],
        '9' => ["###", "#.#", "###", "..#", "##."],
        '-' => ["...", "...", "###", "...", "..."],
        '.' => ["...", "...", "...", "...", ".#."],
        ' ' => ["...", "...", "...", "...", "..."],
        _ => return None,
    })
}

/// Renders a top-down pixel-art Farm Panorama PNG with a branded JunimoBox wooden frame!
fn render_farm_snapshot_png(data: &FarmSnapshotData, out_path: &Path) -> Result<PathBuf, String> {
    let tile = 8i32;
    let map_w = 80 * tile;
    let map_h = 65 * tile;
    let bg = match data.season.as_str() {
        "summer" => Rgb([116, 178, 72]),
        "fall" => Rgb([214, 152, 68]),
        "winter" => Rgb([224, 236, 246]),
        _ => Rgb([124, 186, 86]),
    };
    let mut canvas = RgbImage::from_pixel(map_w as u32, map_h as u32, bg);

    // Subtle farmhouse landmark in top-right (standard farm position)
    fill_rect(&mut canvas, 58 * tile, 8 * tile, 10 * tile, 6 * tile, Rgb([186, 92, 54]));
    fill_rect(&mut canvas, 59 * tile, 11 * tile, 8 * tile, 3 * tile, Rgb([236, 198, 138]));

    // Draw crops
    for &(cx, cy) in &data.crops {
        if cx < 80 && cy < 65 {
            fill_rect(&mut canvas, cx * tile, cy * tile, tile, tile, Rgb([148, 104, 62]));
            fill_rect(&mut canvas, cx * tile + 2, cy * tile + 2, tile - 4, tile - 4, Rgb([72, 168, 56]));
        }
    }

    // Draw buildings
    for b in &data.buildings {
        let col = if b.kind.contains("Clock") {
            Rgb([242, 196, 52])
        } else if b.kind.contains("Obelisk") {
            Rgb([144, 96, 214])
        } else if b.kind.contains("Greenhouse") {
            Rgb([118, 206, 214])
        } else {
            Rgb([178, 88, 52])
        };
        fill_rect(&mut canvas, b.x * tile, b.y * tile, b.w * tile, b.h * tile, Rgb([58, 22, 11]));
        fill_rect(&mut canvas, b.x * tile + 2, b.y * tile + 2, (b.w * tile - 4).max(2), (b.h * tile - 4).max(2), col);
    }

    // Draw farm animals
    for &(ax, ay) in &data.animals {
        if ax < 80 && ay < 65 {
            fill_rect(&mut canvas, ax * tile + 1, ay * tile + 1, tile - 2, tile - 2, Rgb([255, 250, 238]));
        }
    }

    let caption = format!("Y{} {} D{}", data.year, data.season, data.day);
    let framed = apply_junimobox_frame_to_image(&canvas, &caption);
    let mut png = std::io::Cursor::new(Vec::new());
    framed
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| format!("编码农场全景图失败: {e}"))?;
    crate::config::atomic_write(out_path, png.into_inner())
        .map_err(|e| format!("保存农场全景图失败: {e}"))?;
    Ok(out_path.to_path_buf())
}


pub fn frame_existing_screenshot_to(
    raw_path: &Path,
    caption: &str,
    out_dir: Option<&Path>,
) -> Result<PathBuf, String> {
    let img = image::open(raw_path)
        .map_err(|e| format!("读取截图失败: {e}"))?
        .to_rgb8();
    let framed = apply_junimobox_frame_to_image(&img, caption);
    let fname = format!(
        "junimobox_framed_{}",
        raw_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("shot.png")
    );
    let out = if let Some(dir) = out_dir {
        let _ = fs::create_dir_all(dir);
        dir.join(&fname)
    } else {
        raw_path.with_file_name(&fname)
    };
    framed.save(&out).map_err(|e| format!("保存带边框截图失败: {e}"))?;
    Ok(out)
}

/// Stage readable names next to the output. The concat reader sees only paths
/// generated by us, even if saves/downloads paths contain newlines or quotes.
fn stage_timelapse_frames(
    frames: &[PathBuf],
    out_dir: &Path,
) -> Result<crate::util::TempPathGuard, std::io::Error> {
    let name = crate::util::unique_temp_path(".junimobox_timelapse", "");
    let path = out_dir.join(name.file_name().expect("generated staging basename"));
    fs::create_dir_all(out_dir)?;
    fs::create_dir(&path)?;
    let stage = crate::util::TempPathGuard::new(path);
    let mut list = fs::File::create(stage.path().join("frames.ffconcat"))?;
    for (i, frame) in frames.iter().enumerate() {
        let basename = format!("frame_{i:06}.png");
        let dest = stage.path().join(&basename);
        if fs::hard_link(frame, &dest).is_err() {
            fs::copy(frame, &dest)?;
        }
        writeln!(list, "file '{basename}'\nduration 0.5")?;
    }
    if let Some(last) = frames.len().checked_sub(1) {
        writeln!(list, "file 'frame_{last:06}.png'")?;
    }
    Ok(stage)
}

pub fn export_timelapse_media_to(library: &TimelapseLibrary, ext: &'static str) -> Result<PathBuf, String> {
    let frames = library.frames();
    if frames.is_empty() {
        return Err("尚无农场快照，请先点击「立即解析并拍摄当前农场」".into());
    }
    if !matches!(ext, "mp4" | "mov" | "gif") {
        return Err("不支持的延迟摄影导出格式".into());
    }
    let ffmpeg = crate::live_photo::ffmpeg_executable().ok_or_else(|| {
        "未找到可用的 FFmpeg，农场快照仍已保存".to_string()
    })?;
    let out_dir = &library.output_dir;
    let stage = stage_timelapse_frames(&frames, out_dir)
        .map_err(|e| format!("准备延迟摄影帧失败: {e}"))?;
    let out_file = out_dir.join(format!(
        "JunimoBox-Timelapse-{}-{}-{}-{}.{ext}",
        library.save_tag,
        crate::util::now_unix_secs(),
        std::process::id(),
        crate::util::next_unique_seq(),
    ));
    let staged_out = stage.path().join(format!("out.{ext}"));

    let mut cmd = Command::new(ffmpeg);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.args(["-nostdin", "-y", "-f", "concat", "-safe", "1", "-i"])
        .arg(stage.path().join("frames.ffconcat"));
    match ext {
        "mp4" => {
            cmd.args(["-c:v", "libx264", "-pix_fmt", "yuv420p", "-movflags", "+faststart"]);
        }
        "mov" => {
            cmd.args(["-c:v", "libx264", "-pix_fmt", "yuv420p"]);
        }
        _ => {
            cmd.args(["-vf", "fps=4,scale=640:-1:flags=neighbor"]);
        }
    }
    cmd.arg(&staged_out);
    let res = cmd.output().map_err(|e| format!("无法启动 FFmpeg: {e}"))?;
    if !res.status.success() {
        return Err(format!("ffmpeg 合成失败: {}", String::from_utf8_lossy(&res.stderr).trim()));
    }
    fs::rename(&staged_out, &out_file).map_err(|e| format!("保存延迟摄影失败: {e}"))?;
    Ok(out_file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_farm_xml_and_renders_framed_junimobox_png() {
        let base = std::env::temp_dir().join(format!("junimobox_tl_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let saves = base.join("Saves");
        fs::create_dir_all(saves.join("TL_1")).unwrap();
        let xml = r#"<SaveGame><year>2</year><currentSeason>fall</currentSeason><dayOfMonth>8</dayOfMonth>
            <player><farmName>Pelican</farmName></player>
            <GameLocation><name>Farm</name>
                <Building><tileX>20</tileX><tileY>15</tileY><tilesWide>7</tilesWide><tilesHigh>4</tilesHigh><buildingType>Barn</buildingType></Building>
                <terrainFeatures><item><key><Vector2><X>25</X><Y>25</Y></Vector2></key><value><TerrainFeature xsi:type="HoeDirt"><crop></crop></TerrainFeature></value></item></terrainFeatures>
            </GameLocation></SaveGame>"#;
        fs::write(saves.join("TL_1/TL_1"), xml).unwrap();

        let snap = parse_farm_layout_from_xml(&saves, "TL_1").unwrap();
        assert_eq!(snap.buildings.len(), 1);
        assert_eq!(snap.crops.len(), 1);

        let png = base.join("frame.png");
        render_farm_snapshot_png(&snap, &png).unwrap();
        assert!(png.is_file());
        assert!(fs::metadata(&png).unwrap().len() > 1000);
        let _ = fs::remove_dir_all(&base);
    }
    fn make_farm(root: &Path, folder: &str, season: &str, day: u8) {
        let path = root.join(folder);
        fs::create_dir_all(&path).unwrap();
        fs::write(
            path.join(folder),
            format!("<SaveGame><year>2</year><currentSeason>{season}</currentSeason><dayOfMonth>{day}</dayOfMonth><GameLocation><name>Farm</name></GameLocation></SaveGame>"),
        ).unwrap();
    }

    #[test]
    fn configured_folder_preserves_legacy_and_separates_same_named_saves() {
        let path = crate::util::unique_temp_path("junimo_timelapse_settings_test", "");
        fs::create_dir(&path).unwrap();
        let temp = crate::util::TempPathGuard::new(path);
        let root = temp.path().join("first root");
        let other_root = temp.path().join("other root");
        let custom = temp.path().join("downloads 'with quotes' 中文");
        let old = temp.path().join("legacy");
        fs::create_dir(&old).unwrap();
        let folder = "岚_1721";
        make_farm(&root, folder, "fall", 8);
        make_farm(&other_root, folder, "summer", 5);

        let resolved = crate::live_photo::resolve_output_dir(Some(&custom));
        assert_eq!(resolved, custom);
        let mut library = TimelapseLibrary::new(&root, folder, resolved.clone(), false);
        library.legacy_dir = Some(old.clone());
        let old_summer = old.join("y02_summer_d01.png");
        let old_spring = old.join("y02_spring_d28.png");
        let legacy_duplicate = old.join("y02_fall_d08.png");
        for path in [&old_summer, &old_spring, &legacy_duplicate] {
            fs::write(path, b"legacy file must remain unchanged").unwrap();
        }

        let captured = library.capture(&root, folder).unwrap();
        assert_eq!(captured.parent(), Some(custom.as_path()));
        assert!(image::open(&captured).is_ok());

        let second = TimelapseLibrary::new(&other_root, folder, resolved, false);
        let other_path = second.capture(&other_root, folder).unwrap();
        let unrelated = custom.join("LivePhoto.png");
        fs::write(&unrelated, b"not a timelapse frame").unwrap();
        assert_ne!(other_path, captured);
        assert_eq!(second.frames(), vec![other_path]);
        assert_eq!(library.frames(), vec![old_spring, old_summer, captured]);
        assert_eq!(fs::read(&legacy_duplicate).unwrap(), b"legacy file must remain unchanged");
        assert_eq!(fs::read(&unrelated).unwrap(), b"not a timelapse frame");
    }

    #[test]
    #[ignore = "requires a packaged or full FFmpeg executable"]
    fn exports_gif_mov_mp4_to_the_configured_folder() {
        let path = crate::util::unique_temp_path("junimo_timelapse_export_test", "");
        fs::create_dir(&path).unwrap();
        let temp = crate::util::TempPathGuard::new(path);
        let root = temp.path().join("Saves");
        let folder = "farm_1";
        let custom = temp.path().join("downloads 'with quotes' 中文");
        make_farm(&root, folder, "summer", 7);
        let library = TimelapseLibrary::new(&root, folder, custom.clone(), false);
        library.capture(&root, folder).unwrap();
        make_farm(&root, folder, "summer", 14);
        library.capture(&root, folder).unwrap();
        for (ext, marker) in [("gif", b"GIF".as_slice()), ("mov", b"ftyp"), ("mp4", b"ftyp")] {
            let output = export_timelapse_media_to(&library, ext).unwrap();
            assert_eq!(output.parent(), Some(custom.as_path()));
            assert_eq!(output.extension().unwrap(), ext);
            let bytes = fs::read(output).unwrap();
            assert!(bytes.len() > 100);
            assert!(bytes[..16].windows(marker.len()).any(|w| w == marker));
        }
        assert_eq!(fs::read_dir(&custom).unwrap().count(), 5);
    }

}
