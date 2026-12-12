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
    Tag,
    Palette,
    Update,
    Trash,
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
        PixelIcon::Tag => &[
            "....BBBB..",
            "...BYYYYB.",
            "..BYYWWYYB",
            ".BYYYYWWYB",
            "BYYYYYYYYB",
            "BYYYYYYYB.",
            ".BYYYYYB..",
            "..BYYYB...",
            "...BBB....",
            "..........",
        ],
        PixelIcon::Palette => &[
            "..BBBBBB..",
            ".BWWWWWWB.",
            "BWRWYYWWWB",
            "BWWWWCCWWB",
            "BWGWWWWWWB",
            "BWWWWBBWWB",
            ".BWWB..BB.",
            "..BB......",
            "..........",
            "..........",
        ],
        PixelIcon::Update => &[
            "....BB....",
            "...BWWB...",
            "..BWWWWB..",
            ".BWWWWWWB.",
            "BBBWBBWBBB",
            "...BWWB...",
            "...BWWB...",
            "...BWWB...",
            "...BBBB...",
            "..........",
        ],
        PixelIcon::Trash => &[
            "...BBBB...",
            ".BBBBBBBB.",
            "BWWWWWWWWB",
            ".BWWWWWWB.",
            ".BWBWWBWB.",
            ".BWBWWBWB.",
            ".BWBWWBWB.",
            ".BWWWWWWB.",
            "..BBBBBB..",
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
pub(crate) fn pixel_palette_color(ch: char) -> Option<Color32> {
    Some(match ch {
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
        'P' => Color32::from_rgb(168, 84, 198),
        'C' => Color32::from_rgb(76, 152, 214),
        'r' => BERRY_HI,
        'h' => GOLD_HI,
        'O' => Color32::from_rgb(232, 124, 40),
        'o' => Color32::from_rgb(168, 74, 22),
        'k' => Color32::from_rgb(246, 140, 176),
        'I' => Color32::from_rgb(172, 214, 244),
        'c' => Color32::from_rgb(250, 230, 168),
        _ => return None,
    })
}

pub fn paint_pixel_grid(p: &egui::Painter, origin: Pos2, px: f32, grid: &[&str]) {
    let mut shapes = Vec::with_capacity(64);
    for (row, line) in grid.iter().enumerate() {
        for (col, ch) in line.chars().enumerate() {
            let Some(color) = pixel_palette_color(ch) else {
                continue;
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

/// 12 hand-crafted 10x10 Stardew pixel-art preset icons that users can assign to Mods.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ModBadgeIcon {
    Sword,
    Sprout,
    Palette,
    Wand,
    Crown,
    Wrench,
    Music,
    Fish,
    Gem,
    House,
    Cat,
    Star,
}

impl ModBadgeIcon {
    pub const ALL: &'static [ModBadgeIcon] = &[
        Self::Sword,
        Self::Sprout,
        Self::Palette,
        Self::Wand,
        Self::Crown,
        Self::Wrench,
        Self::Music,
        Self::Fish,
        Self::Gem,
        Self::House,
        Self::Cat,
        Self::Star,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Sword => "战斗冒险",
            Self::Sprout => "农场作物",
            Self::Palette => "美化贴图",
            Self::Wand => "魔法功能",
            Self::Crown => "大型扩展",
            Self::Wrench => "实用工具",
            Self::Music => "音效音乐",
            Self::Fish => "钓鱼水产",
            Self::Gem => "矿石宝石",
            Self::House => "建筑内饰",
            Self::Cat => "动物宠物",
            Self::Star => "精选收藏",
        }
    }
}

pub fn draw_mod_badge_icon(ui: &mut Ui, icon: ModBadgeIcon, px: f32) {
    let side = px * 10.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    paint_pixel_grid(ui.painter(), rect.min, px, mod_badge_grid(icon));
}

fn mod_badge_grid(icon: ModBadgeIcon) -> &'static [&'static str] {
    match icon {
        ModBadgeIcon::Sword => &[
            ".......BB.",
            "......BCCB",
            ".....BWCWB",
            "....BWCWB.",
            "...BWCWB..",
            ".BBWCWB...",
            "..BYYB....",
            ".BYYB.....",
            "BMYB......",
            "BBB.......",
        ],
        ModBadgeIcon::Sprout => &[
            "....BB....",
            "..BBGGBB..",
            ".BGHGGHGB.",
            ".BGGBBGGB.",
            "..BBGGBB..",
            "....BG....",
            "...BMMB...",
            "..BMMMMB..",
            ".BMMMMMMB.",
            "..BBBBBB..",
        ],
        ModBadgeIcon::Palette => &[
            "..BBBBBB..",
            ".BWWWWWWB.",
            "BWWRWWGWWB",
            "BWWWWWWWWB",
            "BWWPWWCWWB",
            "BWWWWWWYWB",
            "BWWWBBWWWB",
            ".BWWBWWWB.",
            "..BBBBBB..",
            "..........",
        ],
        ModBadgeIcon::Wand => &[
            "......BB..",
            ".....BYYB.",
            "....BYWWYB",
            "....BYYPPB",
            "...BPPB...",
            "..BMMB....",
            ".BMMB.....",
            "BMMB......",
            "BBB.......",
            "..........",
        ],
        ModBadgeIcon::Crown => &[
            "..........",
            ".B..BB..B.",
            "BYBBYYBBYB",
            "BYYYYYYYYB",
            "BYRYYYYRYB",
            "BYYYYYYYYB",
            ".BYYYYYYB.",
            ".BMMMMMMB.",
            "..BBBBBB..",
            "..........",
        ],
        ModBadgeIcon::Wrench => &[
            ".....BBBB.",
            "....BCCCBB",
            "....BCWWB.",
            "...BCCCB..",
            "..BCCCB...",
            ".BCCCB....",
            "BWWCB.....",
            "BCCB......",
            ".BB.......",
            "..........",
        ],
        ModBadgeIcon::Music => &[
            "....BBBBBB",
            "....BPPPPB",
            "....BP..BP",
            "....BP..BP",
            "....BP..BP",
            "..BBBP..BP",
            ".BPPPB.BBP",
            ".BPPPB.BPP",
            "..BBB...BB",
            "..........",
        ],
        ModBadgeIcon::Fish => &[
            "..........",
            "...BBBB...",
            "..BCCCCB..",
            "BBCCKCCCB.",
            "BCCCCCCCCB",
            "BCCCWCCCCB",
            "BBCCCCCCB.",
            "..BCCCCB..",
            "...BBBB...",
            "..........",
        ],
        ModBadgeIcon::Gem => &[
            "...BBBB...",
            "..BCCCCB..",
            ".BCWWWWCB.",
            "BCPWCCWPCB",
            "BPPCCCCPPB",
            ".BPPCCPPB.",
            "..BPPPPB..",
            "...BPPB...",
            "....BB....",
            "..........",
        ],
        ModBadgeIcon::House => &[
            "....BB....",
            "...BRRB...",
            "..BRRRRB..",
            ".BRRRRRRB.",
            "BRRRRRRRRB",
            ".BWWWWWWB.",
            ".BWCCWMMB.",
            ".BWCCWMMB.",
            ".BBBBBBBB.",
            "..........",
        ],
        ModBadgeIcon::Cat => &[
            ".BB....BB.",
            "BYYB..BYYB",
            "BYYYBBYYYB",
            "BYYYYYYYYB",
            "BYKYYYYKYB",
            "BYYYRRYYYB",
            ".BYYYYYYB.",
            "..BYYYYB..",
            "...BBBB...",
            "..........",
        ],
        ModBadgeIcon::Star => &[
            "....BB....",
            "...BYYB...",
            "...BYYB...",
            "BBBBYYBBBB",
            "BYYYYYYYYB",
            ".BYYWWYYB.",
            "..BYYYYB..",
            ".BYYBBYYB.",
            ".BB....BB.",
            "..........",
        ],
    }
}
