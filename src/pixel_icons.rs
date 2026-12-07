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
}

pub fn draw_pixel_icon(ui: &mut Ui, icon: PixelIcon, px: f32) {
    let grid: &[&str] = match icon {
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
    };

    let side = px * 10.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let p = ui.painter();
    let purple = Color32::from_rgb(168, 84, 198);
    let sky = Color32::from_rgb(76, 152, 214);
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
                _ => continue,
            };
            let cell = Rect::from_min_size(
                Pos2::new(rect.left() + col as f32 * px, rect.top() + row as f32 * px),
                Vec2::splat(px),
            );
            p.rect_filled(cell, 0.0, color);
        }
    }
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
