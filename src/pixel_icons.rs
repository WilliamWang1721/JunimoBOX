use crate::theme::{
    BERRY_HI, BERRY_WARN, GOLD_COIN, GOLD_HI, INK_PRIMARY, JUNIMO_GREEN, JUNIMO_HI, JUNIMO_LO,
    PARCHMENT_HI, WOOD_LIGHT, WOOD_MID, WOOD_OUTLINE,
};
use egui::{Color32, Pos2, Rect, Sense, Ui, Vec2};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PixelIcon {
    Junimo,
    Home,
    Search,
    Chest,
    Stardrop,
    Coop,
    Scroll,
    SaveBox,
    Coin,
    Gear,
    Sparkle,
    Calendar,
    Heart,
    Book,
    Camera,
    Keyboard,
    Alert,
    Parsnip,
    Pumpkin,
    Blossom,
}

pub fn draw_pixel_icon(ui: &mut Ui, icon: PixelIcon, px: f32) {
    let side = px * 10.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    paint_pixel_grid(ui.painter(), rect.min, px, icon_grid(icon));
}

/// Paints a sprite at `origin` without allocating layout space (for decorative scenes).
pub fn paint_pixel_icon_at(painter: &egui::Painter, icon: PixelIcon, origin: Pos2, px: f32) {
    paint_pixel_grid(painter, origin, px, icon_grid(icon));
}

fn icon_grid(icon: PixelIcon) -> &'static [&'static str] {
    match icon {
        PixelIcon::Home => &[
            "....BB....",
            "...BBRB...",
            "..BBRRBB..",
            ".BBRRRRBB.",
            "BBRRRRRRBB",
            ".BWWWWWWB.",
            ".BWBBWWWB.",
            ".BWBBWWWB.",
            ".BBBBBBBB.",
            "..........",
        ],
        PixelIcon::Search => &[
            "..BBBB....",
            ".BWWWWB...",
            "BWWCCWWB..",
            "BWCWWCWB..",
            "BWWCCWWB..",
            ".BWWWWBB..",
            "..BBBBYBB.",
            ".......YBB",
            "........BB",
            "..........",
        ],
        PixelIcon::Junimo => &[
            "....BBGG..",
            "....B.....",
            "..GGGGGG..",
            ".GHHGGGGG.",
            "AGGGGGGGGA",
            "GGKGGGGKGG",
            "GGRGGGGRGG",
            ".GGGGGGGG.",
            "..G....G..",
            "..G....G..",
        ],
        PixelIcon::Chest => &[
            ".BBBBBBBB.",
            "BWWWWWWWWB",
            "BWLLYYLLWB",
            "BBBBYYBBBB",
            "BWWBYYBWWB",
            "BWWBBBBWWB",
            "BWWWWWWWWB",
            "BMMMMMMMMB",
            ".BBBBBBBB.",
            "..........",
        ],
        PixelIcon::Stardrop => &[
            "....GG....",
            "...GGGG...",
            "....PP....",
            "..PPPPPP..",
            ".PPPPPWWP.",
            "PPPPPPWWPP",
            ".PPPPPPPP.",
            "..PPPPPP..",
            "...PPPP...",
            "....PP....",
        ],
        PixelIcon::Coop => &[
            "...BBBB...",
            "..BCCCBB..",
            ".BCCCCCCB.",
            "BCCGCCCGCB",
            "BCCGGCGCCB",
            "BCCGCCCCCB",
            ".BCCCCCCB.",
            "..BCCCCB..",
            "...BBBB...",
            "..........",
        ],
        PixelIcon::Scroll => &[
            ".BBBBBBBB.",
            "BYYYYYYYYB",
            "BYBBBBBBYB",
            "BYYYYYYYYB",
            "BYBBBBBBYB",
            "BYYYYYYYYB",
            "BYBBBBYYYY",
            "BYYYYYYYYB",
            ".BBBBBBBB.",
            "..........",
        ],
        PixelIcon::SaveBox => &[
            ".BBBBBBBB.",
            "BCCCCCCCCB",
            "BCWWWWWWCB",
            "BCWBBBBWCB",
            "BCWWWWWWCB",
            "BCCCCCCCCB",
            "BCYYYYYYCB",
            "BCYBBBBYCB",
            ".BBBBBBBB.",
            "..........",
        ],
        PixelIcon::Coin => &[
            "...BBBB...",
            "..BYYYYB..",
            ".BYWWWWYB.",
            "BYWWYYWWYB",
            "BYWYBBYWYB",
            "BYWYBBYWYB",
            "BYWWYYWWYB",
            ".BYYYYYYB.",
            "..BYYYYB..",
            "...BBBB...",
        ],
        PixelIcon::Gear => &[
            "....BB....",
            ".B.BMMB.B.",
            ".BBMMMMBB.",
            "..BMWWMB..",
            "BBMWBBWMBB",
            "BBMWBBWMBB",
            "..BMWWMB..",
            ".BBMMMMBB.",
            ".B.BMMB.B.",
            "....BB....",
        ],
        PixelIcon::Sparkle => &[
            "....Y.....",
            "....Y.....",
            "...YYY....",
            "..YWWWY...",
            "YYYWWWYYY.",
            "..YWWWY...",
            "...YYY....",
            "....Y.....",
            "....Y.....",
            "..........",
        ],
        PixelIcon::Calendar => &[
            "BBBBBBBBBB",
            "BRRRRRRRRB",
            "BRBRRRRBRB",
            "BBBBBBBBBB",
            "BWLWLWLWWB",
            "BWWWWWWWWB",
            "BWLWLWGGWB",
            "BWWWWWGGWB",
            "BMMMMMMMMB",
            ".BBBBBBBB.",
        ],
        PixelIcon::Heart => &[
            "..........",
            ".BBB.BBB..",
            "BWrRBRRRB.",
            "BrRRRRRRB.",
            "BRRRRRRRB.",
            ".BRRRRRB..",
            "..BRRRB...",
            "...BRB....",
            "....B.....",
            "..........",
        ],
        PixelIcon::Book => &[
            ".BBBBBBBB.",
            "BMRRRRRRRB",
            "BMRYYYYRRB",
            "BMRRRRRRRB",
            "BMRYYYRRRB",
            "BMRRRRRRRB",
            "BMRRRRRRrB",
            "BMWWWWWWWB",
            "BMBBBBBBBB",
            "..........",
        ],
        PixelIcon::Camera => &[
            "..........",
            "...BBB....",
            ".BBBMBBBB.",
            "BMMMMMMhMB",
            "BMMBBBBMMB",
            "BMBCCWBMMB",
            "BMBCCCBMMB",
            "BMMBBBBMMB",
            ".BBBBBBBB.",
            "..........",
        ],
        PixelIcon::Keyboard => &[
            "..........",
            "BBBBBBBBBB",
            "BWBWBWBWBB",
            "BBBBBBBBBB",
            "BBWBWBWBWB",
            "BBBBBBBBBB",
            "BBWWWWWWBB",
            "BBBBBBBBBB",
            "..........",
            "..........",
        ],
        PixelIcon::Alert => &[
            "....BB....",
            "...BRRB...",
            "...BRRB...",
            "..BRWWRB..",
            "..BRWWRB..",
            ".BRRWWRRB.",
            ".BRRRRRRB.",
            "BRRRWWRRRB",
            "BRRRRRRRRB",
            ".BBBBBBBB.",
        ],
        PixelIcon::Parsnip => &[
            "..G..G....",
            "...GGH.G..",
            "....GGG...",
            "...BccB...",
            "..BcWccB..",
            "..BccccB..",
            "...BccB...",
            "...BcB....",
            "....B.....",
            "..........",
        ],
        PixelIcon::Pumpkin => &[
            "....A.....",
            "...BAB....",
            ".BBOOOBB..",
            "BOOoOoOOB.",
            "BOhoOoOOB.",
            "BOOoOoOOB.",
            "BOOoOoOOB.",
            ".BBOOOBB..",
            "..........",
            "..........",
        ],
        PixelIcon::Blossom => &[
            "..........",
            "...kk.....",
            ".kkkkkk...",
            ".kkhhkk...",
            "kkkhhkkk..",
            ".kk..kk...",
            "....G.....",
            "...GG.....",
            "....G.....",
            "..........",
        ],
    }
}

/// Paints a palette-letter sprite grid. Unknown letters are transparent.
pub fn paint_pixel_grid(p: &egui::Painter, origin: Pos2, px: f32, grid: &[&str]) {
    let purple = Color32::from_rgb(168, 84, 198);
    let sky = Color32::from_rgb(76, 152, 214);
    let orange = Color32::from_rgb(232, 124, 40);
    let orange_lo = Color32::from_rgb(168, 74, 22);
    let pink = Color32::from_rgb(246, 140, 176);
    let ice = Color32::from_rgb(172, 214, 244);
    let cream = Color32::from_rgb(250, 230, 168);
    let mut shapes = Vec::with_capacity(64);
    for (row, line) in grid.iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            let color = match ch {
                'G' => JUNIMO_GREEN,
                'H' => JUNIMO_HI,
                'A' => JUNIMO_LO,
                'B' => WOOD_OUTLINE,
                'K' => INK_PRIMARY,
                'R' => BERRY_WARN,
                'Y' => GOLD_COIN,
                'W' => PARCHMENT_HI,
                'L' => WOOD_LIGHT,
                'M' => WOOD_MID,
                'P' => purple,
                'C' => sky,
                'r' => BERRY_HI,
                'h' => GOLD_HI,
                'O' => orange,
                'o' => orange_lo,
                'k' => pink,
                'I' => ice,
                'c' => cream,
                _ => continue,
            };
            let cell = Rect::from_min_size(
                Pos2::new(origin.x + col as f32 * px, origin.y + row as f32 * px),
                Vec2::splat(px),
            );
            shapes.push(egui::Shape::rect_filled(cell, 0.0, color));
        }
    }
    p.add(egui::Shape::Vec(shapes));
}

/// Draws a Stardew-style 12x12 pixel farmer sprite tinted with the save's hair & outfit colors!
pub fn draw_pixel_farmer(ui: &mut Ui, px: f32, hair_rgb: [u8; 3], shirt_rgb: [u8; 3]) {
    let grid: [&str; 12] = [
        "...BBBBBB...",
        "..BHHHHHHB..",
        ".BHHHHHHHHB.",
        ".BHSSSSSSHB.",
        ".BSKSSSSKSB.",
        ".BSSSSSSSSB.",
        "..BSSSSSSB..",
        "..BCCCCCCB..",
        ".BCCCCCCCCB.",
        ".BSCCCCCCSB.",
        "..BBPPPPBB..",
        "..BB....BB..",
    ];
    let side = px * 12.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    let hair = Color32::from_rgb(hair_rgb[0], hair_rgb[1], hair_rgb[2]);
    let shirt = Color32::from_rgb(shirt_rgb[0], shirt_rgb[1], shirt_rgb[2]);
    let skin = Color32::from_rgb(248, 206, 166);
    let pants = Color32::from_rgb(56, 86, 138);
    for (row, line) in grid.iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            let color = match ch {
                'B' => WOOD_OUTLINE,
                'H' => hair,
                'S' => skin,
                'K' => INK_PRIMARY,
                'C' => shirt,
                'P' => pants,
                _ => continue,
            };
            p.rect_filled(
                Rect::from_min_size(
                    Pos2::new(rect.left() + col as f32 * px, rect.top() + row as f32 * px),
                    Vec2::splat(px),
                ),
                0.0,
                color,
            );
        }
    }
}
