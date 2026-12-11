use image::{ImageBuffer, Rgba};
use std::path::Path;

pub const PLANNER_W: usize = 42;
pub const PLANNER_H: usize = 26;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlannerTool {
    Eraser,
    Crop,
    IridiumSprinkler,
    QualitySprinkler,
    Scarecrow,
    JunimoHut,
    Barn,
    Coop,
    Silo,
    FishPond,
    PathTile,
}

impl PlannerTool {
    pub fn all() -> &'static [PlannerTool] {
        &[
            PlannerTool::Crop,
            PlannerTool::IridiumSprinkler,
            PlannerTool::QualitySprinkler,
            PlannerTool::Scarecrow,
            PlannerTool::JunimoHut,
            PlannerTool::Barn,
            PlannerTool::Coop,
            PlannerTool::Silo,
            PlannerTool::FishPond,
            PlannerTool::PathTile,
            PlannerTool::Eraser,
        ]
    }

    pub fn label_cn(self) -> &'static str {
        match self {
            PlannerTool::Eraser => "橡皮擦",
            PlannerTool::Crop => "农田作物",
            PlannerTool::IridiumSprinkler => "铱制洒水器(5×5)",
            PlannerTool::QualitySprinkler => "优质洒水器(3×3)",
            PlannerTool::Scarecrow => "稻草人(防乌鸦)",
            PlannerTool::JunimoHut => "祝尼魔屋(17×17)",
            PlannerTool::Barn => "畜棚",
            PlannerTool::Coop => "鸡舍",
            PlannerTool::Silo => "筒仓",
            PlannerTool::FishPond => "鱼塘",
            PlannerTool::PathTile => "石径铺路",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            PlannerTool::Eraser => "",
            PlannerTool::Crop => "田",
            PlannerTool::IridiumSprinkler => "铱",
            PlannerTool::QualitySprinkler => "洒",
            PlannerTool::Scarecrow => "稻",
            PlannerTool::JunimoHut => "祝",
            PlannerTool::Barn => "棚",
            PlannerTool::Coop => "鸡",
            PlannerTool::Silo => "仓",
            PlannerTool::FishPond => "鱼",
            PlannerTool::PathTile => "路",
        }
    }

    pub fn rgba(self) -> [u8; 4] {
        match self {
            PlannerTool::Eraser => [124, 178, 92, 255],
            PlannerTool::Crop => [164, 114, 68, 255],
            PlannerTool::IridiumSprinkler => [138, 78, 196, 255],
            PlannerTool::QualitySprinkler => [72, 152, 212, 255],
            PlannerTool::Scarecrow => [216, 156, 48, 255],
            PlannerTool::JunimoHut => [62, 168, 94, 255],
            PlannerTool::Barn => [176, 66, 56, 255],
            PlannerTool::Coop => [206, 128, 62, 255],
            PlannerTool::Silo => [128, 136, 150, 255],
            PlannerTool::FishPond => [54, 132, 198, 255],
            PlannerTool::PathTile => [186, 174, 152, 255],
        }
    }
}

#[derive(Debug, Clone)]
pub struct FarmPlannerGrid {
    pub cells: Vec<PlannerTool>,
    pub show_sprinkler_overlay: bool,
    pub show_scarecrow_overlay: bool,
    pub show_junimo_overlay: bool,
}

impl Default for FarmPlannerGrid {
    fn default() -> Self {
        Self {
            cells: vec![PlannerTool::Eraser; PLANNER_W * PLANNER_H],
            show_sprinkler_overlay: true,
            show_scarecrow_overlay: true,
            show_junimo_overlay: true,
        }
    }
}

impl FarmPlannerGrid {
    pub fn get(&self, x: usize, y: usize) -> PlannerTool {
        self.cells
            .get(y * PLANNER_W + x)
            .copied()
            .unwrap_or(PlannerTool::Eraser)
    }

    pub fn set(&mut self, x: usize, y: usize, tool: PlannerTool) {
        if x < PLANNER_W && y < PLANNER_H {
            self.cells[y * PLANNER_W + x] = tool;
        }
    }

    pub fn clear(&mut self) {
        for c in &mut self.cells {
            *c = PlannerTool::Eraser;
        }
    }

    /// Loads current save buildings & crops into the interactive planner grid.
    pub fn import_from_snapshot(&mut self, snap: &crate::timelapse::FarmSnapshotData) {
        self.clear();
        for b in &snap.buildings {
            let x = (b.x.max(0) as usize * PLANNER_W) / 80;
            let y = (b.y.max(0) as usize * PLANNER_H) / 65;
            let lower = b.kind.to_lowercase();
            let tool = if lower.contains("barn") {
                PlannerTool::Barn
            } else if lower.contains("coop") {
                PlannerTool::Coop
            } else if lower.contains("silo") {
                PlannerTool::Silo
            } else if lower.contains("pond") {
                PlannerTool::FishPond
            } else if lower.contains("junimo") {
                PlannerTool::JunimoHut
            } else {
                PlannerTool::PathTile
            };
            self.set(x.min(PLANNER_W - 1), y.min(PLANNER_H - 1), tool);
        }
        for c in &snap.crops {
            let x = (c.0.max(0) as usize * PLANNER_W) / 80;
            let y = (c.1.max(0) as usize * PLANNER_H) / 65;
            if self.get(x.min(PLANNER_W - 1), y.min(PLANNER_H - 1)) == PlannerTool::Eraser {
                self.set(x.min(PLANNER_W - 1), y.min(PLANNER_H - 1), PlannerTool::Crop);
            }
        }
    }

    pub fn is_watered(&self, x: usize, y: usize) -> bool {
        let xi = x as isize;
        let yi = y as isize;
        for dy in -2..=2 {
            for dx in -2..=2 {
                let nx = xi + dx;
                let ny = yi + dy;
                if nx < 0 || ny < 0 || nx >= PLANNER_W as isize || ny >= PLANNER_H as isize {
                    continue;
                }
                match self.get(nx as usize, ny as usize) {
                    PlannerTool::IridiumSprinkler => return true,
                    PlannerTool::QualitySprinkler if dx.abs() <= 1 && dy.abs() <= 1 => return true,
                    _ => {}
                }
            }
        }
        false
    }

    pub fn is_protected_by_scarecrow(&self, x: usize, y: usize) -> bool {
        let xi = x as isize;
        let yi = y as isize;
        let y0 = (yi - 8).max(0);
        let y1 = (yi + 8).min(PLANNER_H as isize - 1);
        let x0 = (xi - 8).max(0);
        let x1 = (xi + 8).min(PLANNER_W as isize - 1);
        for sy in y0..=y1 {
            for sx in x0..=x1 {
                if self.get(sx as usize, sy as usize) == PlannerTool::Scarecrow {
                    let dx = sx - xi;
                    let dy = sy - yi;
                    if dx * dx + dy * dy <= 64 {
                        return true;
                    }
                }
            }
        }
        false
    }

    pub fn is_in_junimo_range(&self, x: usize, y: usize) -> bool {
        let xi = x as isize;
        let yi = y as isize;
        let y0 = (yi - 8).max(0);
        let y1 = (yi + 8).min(PLANNER_H as isize - 1);
        let x0 = (xi - 8).max(0);
        let x1 = (xi + 8).min(PLANNER_W as isize - 1);
        for sy in y0..=y1 {
            for sx in x0..=x1 {
                if self.get(sx as usize, sy as usize) == PlannerTool::JunimoHut {
                    return true;
                }
            }
        }
        false
    }

    pub fn stats(&self) -> (usize, usize, usize, usize) {
        let mut crops = 0usize;
        let mut watered_crops = 0usize;
        let mut sprinklers = 0usize;
        let mut buildings = 0usize;
        for y in 0..PLANNER_H {
            for x in 0..PLANNER_W {
                match self.get(x, y) {
                    PlannerTool::Crop => {
                        crops += 1;
                        if self.is_watered(x, y) {
                            watered_crops += 1;
                        }
                    }
                    PlannerTool::IridiumSprinkler | PlannerTool::QualitySprinkler => {
                        sprinklers += 1;
                    }
                    PlannerTool::Barn
                    | PlannerTool::Coop
                    | PlannerTool::Silo
                    | PlannerTool::FishPond
                    | PlannerTool::JunimoHut => buildings += 1,
                    _ => {}
                }
            }
        }
        (crops, watered_crops, sprinklers, buildings)
    }

    /// Renders the planned farm layout to a crisp PNG blueprint file.
    pub fn export_blueprint_png(&self, out_path: &Path) -> Result<(), String> {
        let tile = 20u32;
        let w = PLANNER_W as u32 * tile;
        let h = PLANNER_H as u32 * tile;
        let mut img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::new(w, h);

        for y in 0..PLANNER_H {
            for x in 0..PLANNER_W {
                let mut col = self.get(x, y).rgba();
                if self.get(x, y) == PlannerTool::Eraser {
                    if self.show_sprinkler_overlay && self.is_watered(x, y) {
                        col = [104, 178, 188, 255];
                    } else if self.show_junimo_overlay && self.is_in_junimo_range(x, y) {
                        col = [110, 192, 118, 255];
                    } else if self.show_scarecrow_overlay && self.is_protected_by_scarecrow(x, y) {
                        col = [152, 188, 102, 255];
                    }
                }
                for py in 0..tile {
                    for px in 0..tile {
                        let is_border = px == 0 || py == 0;
                        let px_col = if is_border {
                            Rgba([
                                col[0].saturating_sub(18),
                                col[1].saturating_sub(18),
                                col[2].saturating_sub(18),
                                255,
                            ])
                        } else {
                            Rgba(col)
                        };
                        img.put_pixel(x as u32 * tile + px, y as u32 * tile + py, px_col);
                    }
                }
            }
        }

        if let Some(p) = out_path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        img.save(out_path)
            .map_err(|e| format!("导出农场布局蓝图 PNG 失败: {e}"))
    }
}
