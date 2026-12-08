use crate::config::AppConfig;
use image::{Rgb, RgbImage};
use std::fs;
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
    pub save_folder: String,
    pub farm_name: String,
    pub year: i32,
    pub season: String,
    pub day: i32,
    pub buildings: Vec<FarmBuildingRect>,
    pub crops: Vec<(i32, i32)>,
    pub animals: Vec<(i32, i32)>,
}

pub fn timelapse_dir_for_save(save_folder: &str) -> PathBuf {
    let dir = AppConfig::data_root_dir()
        .join("timelapse")
        .join(crate::companion::sanitize_cache_filename(save_folder));
    let _ = fs::create_dir_all(&dir);
    dir
}

fn read_xml_val<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let a = xml.find(&open)? + open.len();
    let b = xml[a..].find(&close)? + a;
    Some(xml[a..b].trim())
}

/// Parses Farm buildings, crop tile coordinates, and farm animal coordinates directly from Stardew save XML.
pub fn parse_farm_layout_from_xml(saves_root: &Path, save_folder: &str) -> Result<FarmSnapshotData, String> {
    let xml_path = saves_root.join(save_folder).join(save_folder);
    let xml = fs::read_to_string(&xml_path)
        .map_err(|e| format!("无法读取存档主文件 {}: {e}", xml_path.display()))?;

    let year = read_xml_val(&xml, "year").and_then(|s| s.parse().ok()).unwrap_or(1);
    let day = read_xml_val(&xml, "dayOfMonth").and_then(|s| s.parse().ok()).unwrap_or(1);
    let season = read_xml_val(&xml, "currentSeason").unwrap_or("spring").to_string();
    let farm_name = read_xml_val(&xml, "farmName").unwrap_or(save_folder).to_string();

    // Narrow to the Farm GameLocation block if present
    let farm_slice = if let Some(idx) = xml.find("<name>Farm</name>") {
        let start = idx.saturating_sub(256);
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
        save_folder: save_folder.to_string(),
        farm_name,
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
pub fn render_farm_snapshot_png(data: &FarmSnapshotData, out_path: &Path) -> Result<PathBuf, String> {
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
    if let Some(parent) = out_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    framed
        .save(out_path)
        .map_err(|e| format!("保存农场全景图失败: {e}"))?;
    Ok(out_path.to_path_buf())
}

/// Applies the JunimoBox branded wooden frame + Junimo icon directly onto a raw in-game screenshot PNG!
pub fn frame_existing_screenshot(raw_path: &Path, caption: &str) -> Result<PathBuf, String> {
    frame_existing_screenshot_to(raw_path, caption, None)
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

pub fn list_timelapse_frames(save_folder: &str) -> Vec<PathBuf> {
    let dir = timelapse_dir_for_save(save_folder);
    let Ok(entries) = fs::read_dir(dir) else { return Vec::new() };
    let mut frames: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("png"))
        .collect();
    frames.sort();
    frames
}

/// Exports captured framed farm snapshots as GIF, MP4, or MOV using ffmpeg (auto-detected).
pub fn export_timelapse_media(save_folder: &str, format_ext: &str) -> Result<PathBuf, String> {
    export_timelapse_media_to(save_folder, format_ext, None)
}

pub fn export_timelapse_media_to(save_folder: &str, format_ext: &str, custom_out_dir: Option<&Path>) -> Result<PathBuf, String> {
    let frames = list_timelapse_frames(save_folder);
    if frames.is_empty() {
        return Err("尚无农场快照，请先点击「立即拍摄当前农场」或等待每周/换季自动记录".into());
    }
    let dir = timelapse_dir_for_save(save_folder);
    let list_file = dir.join("frames_list.txt");
    let mut list_txt = String::new();
    for f in &frames {
        list_txt.push_str(&format!("file '{}'\nduration 0.5\n", f.display()));
    }
    if let Some(last) = frames.last() {
        list_txt.push_str(&format!("file '{}'\n", last.display()));
    }
    fs::write(&list_file, list_txt).map_err(|e| format!("写入帧列表失败: {e}"))?;

    let ext = match format_ext.to_lowercase().as_str() {
        "mp4" => "mp4",
        "mov" => "mov",
        _ => "gif",
    };
    let out_dir = if let Some(cd) = custom_out_dir {
        let _ = fs::create_dir_all(cd);
        cd.to_path_buf()
    } else {
        crate::config::user_home_dir()
            .map(|h| h.join("Desktop"))
            .filter(|d| d.is_dir())
            .unwrap_or(dir)
    };
    let out_file = out_dir.join(format!(
        "JunimoBox-Timelapse-{}.{}",
        crate::companion::sanitize_cache_filename(save_folder),
        ext
    ));

    let mut cmd = Command::new("ffmpeg");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd.args(["-y", "-f", "concat", "-safe", "0", "-i", &list_file.to_string_lossy()]);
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
    cmd.arg(&out_file);
    let res = cmd.output().map_err(|_| {
        format!("本机未检测到 ffmpeg：已保存 {} 张带 JunimoBox 边框的高清 PNG 快照，安装 ffmpeg 后即可一键合成 .{ext}", frames.len())
    })?;
    if !res.status.success() {
        return Err(format!("ffmpeg 合成失败: {}", String::from_utf8_lossy(&res.stderr).trim()));
    }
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
}
