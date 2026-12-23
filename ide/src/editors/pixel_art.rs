use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};

use egui::{
    Color32, ColorImage, Pos2, Rect, Rounding, Sense, Stroke, TextureHandle, TextureOptions, Ui,
    Vec2,
};

use crate::theme;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PixelArtAction {
    Saved(PathBuf),
    RequestSaveAs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PixelTool {
    Pencil,
    Eraser,
    FloodFill,
    ColorReplace,
    Line,
    Rect,
    FilledRect,
    Ellipse,
    FilledEllipse,
    Dither,
    Shade,
    Eyedropper,
    Select,
    Zoom,
}

impl PixelTool {
    pub fn label(&self) -> &'static str {
        match self {
            PixelTool::Pencil => "Pencil",
            PixelTool::Eraser => "Eraser",
            PixelTool::FloodFill => "Fill",
            PixelTool::ColorReplace => "Replace",
            PixelTool::Line => "Line",
            PixelTool::Rect => "Rect",
            PixelTool::FilledRect => "Fill Rect",
            PixelTool::Ellipse => "Ellipse",
            PixelTool::FilledEllipse => "Fill Oval",
            PixelTool::Dither => "Dither",
            PixelTool::Shade => "Shade",
            PixelTool::Eyedropper => "Picker",
            PixelTool::Select => "Select",
            PixelTool::Zoom => "Zoom",
        }
    }

    pub fn shortcut(&self) -> &'static str {
        match self {
            PixelTool::Pencil => "B",
            PixelTool::Eraser => "E",
            PixelTool::FloodFill => "G",
            PixelTool::ColorReplace => "C",
            PixelTool::Line => "L",
            PixelTool::Rect => "R",
            PixelTool::FilledRect => "",
            PixelTool::Ellipse => "O",
            PixelTool::FilledEllipse => "",
            PixelTool::Dither => "D",
            PixelTool::Shade => "S",
            PixelTool::Eyedropper => "I",
            PixelTool::Select => "M",
            PixelTool::Zoom => "Z",
        }
    }

    pub fn tooltip(&self) -> &'static str {
        match self {
            PixelTool::Pencil => "Pencil (B) — L-click: Primary, R-click: Secondary",
            PixelTool::Eraser => "Eraser (E) — Erase pixels to transparent",
            PixelTool::FloodFill => "Bucket Fill (G) — Fill contiguous matching area",
            PixelTool::ColorReplace => "Color Replace (C) — Replace all pixels of clicked color",
            PixelTool::Line => "Line (L) — Crisp pixel-art line",
            PixelTool::Rect => "Rectangle Outline (R)",
            PixelTool::FilledRect => "Filled Rectangle",
            PixelTool::Ellipse => "Ellipse Outline (O)",
            PixelTool::FilledEllipse => "Filled Ellipse",
            PixelTool::Dither => "Dither Brush (D) — Checkerboard primary/secondary pattern",
            PixelTool::Shade => "Shade Brush (S) — L-click: Lighten, R-click: Darken",
            PixelTool::Eyedropper => "Color Picker (I) — L-click: Primary, R-click: Secondary (or Alt+Click)",
            PixelTool::Select => "Marquee Select (M) — Select, drag to move, flip, crop or delete",
            PixelTool::Zoom => "Zoom (Z) — L-click: Zoom In, R-click or Alt+Click: Zoom Out",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BrushShape {
    Square,
    Round,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PalettePreset {
    Divyr32,
    Endesga32,
    Pico8,
    Sweetie16,
    Nes32,
    Pastel24,
    GameBoy,
    CanvasColors,
}

impl PalettePreset {
    pub fn all() -> &'static [PalettePreset] {
        &[
            PalettePreset::Divyr32,
            PalettePreset::Endesga32,
            PalettePreset::Pico8,
            PalettePreset::Sweetie16,
            PalettePreset::Nes32,
            PalettePreset::Pastel24,
            PalettePreset::GameBoy,
            PalettePreset::CanvasColors,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            PalettePreset::Divyr32 => "Divyr 32",
            PalettePreset::Endesga32 => "Endesga 32",
            PalettePreset::Pico8 => "PICO-8 (16)",
            PalettePreset::Sweetie16 => "Sweetie 16",
            PalettePreset::Nes32 => "NES / 8-bit (32)",
            PalettePreset::Pastel24 => "Pastel 24",
            PalettePreset::GameBoy => "Game Boy (8)",
            PalettePreset::CanvasColors => "Canvas Colors",
        }
    }

    pub fn colors(&self) -> &'static [Color32] {
        match self {
            PalettePreset::Divyr32 => DIVYR_32_PALETTE,
            PalettePreset::Endesga32 => ENDESGA_32_PALETTE,
            PalettePreset::Pico8 => PICO8_PALETTE,
            PalettePreset::Sweetie16 => SWEETIE_16_PALETTE,
            PalettePreset::Nes32 => NES_32_PALETTE,
            PalettePreset::Pastel24 => PASTEL_24_PALETTE,
            PalettePreset::GameBoy => GAMEBOY_PALETTE,
            PalettePreset::CanvasColors => &[],
        }
    }
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb(
        ((hex >> 16) & 0xFF) as u8,
        ((hex >> 8) & 0xFF) as u8,
        (hex & 0xFF) as u8,
    )
}

pub const DIVYR_32_PALETTE: &[Color32] = &[
    // Grayscale / Obsidian ramp (8)
    rgb(0x0D1017), rgb(0x1E293B), rgb(0x334155), rgb(0x475569),
    rgb(0x64748B), rgb(0x94A3B8), rgb(0xCBD5E1), rgb(0xF8FAFC),
    // Reds, oranges, yellows (8)
    rgb(0x7F1D1D), rgb(0xDC2626), rgb(0xEF4444), rgb(0xFB7185),
    rgb(0xC2410C), rgb(0xF97316), rgb(0xF59E0B), rgb(0xFDE047),
    // Greens, teals, cyans (8)
    rgb(0x14532D), rgb(0x16A34A), rgb(0x22C55E), rgb(0x86EFAC),
    rgb(0x115E59), rgb(0x14B8A6), rgb(0x06B6D4), rgb(0x38BDF8),
    // Blues, purples, pinks, earth (8)
    rgb(0x1E3A8A), rgb(0x3B82F6), rgb(0x6366F1), rgb(0xA855F7),
    rgb(0xEC4899), rgb(0x78350F), rgb(0xB45309), rgb(0xFDBA74),
];

pub const ENDESGA_32_PALETTE: &[Color32] = &[
    rgb(0xBE4A2F), rgb(0xD77643), rgb(0xEAD4AA), rgb(0xE4A672),
    rgb(0xB86F50), rgb(0x733E39), rgb(0x3E2731), rgb(0xA22633),
    rgb(0xE43B44), rgb(0xF77622), rgb(0xFEAE34), rgb(0xFEE761),
    rgb(0x63C74D), rgb(0x3E8948), rgb(0x265C42), rgb(0x193C3E),
    rgb(0x124E89), rgb(0x0099DB), rgb(0x2CE8F5), rgb(0xFFFFFF),
    rgb(0xC0CBDC), rgb(0x8B9BB4), rgb(0x5A6988), rgb(0x3A4466),
    rgb(0x262B44), rgb(0x181425), rgb(0xFF0044), rgb(0x68386C),
    rgb(0xB55088), rgb(0xF6757A), rgb(0xE8B796), rgb(0xC28569),
];

pub const PICO8_PALETTE: &[Color32] = &[
    rgb(0x000000), rgb(0x1D2B53), rgb(0x7E2553), rgb(0x008751),
    rgb(0xAB5236), rgb(0x5F574F), rgb(0xC2C3C7), rgb(0xFFF1E8),
    rgb(0xFF004D), rgb(0xFFA300), rgb(0xFFEC27), rgb(0x00E436),
    rgb(0x29ADFF), rgb(0x83769C), rgb(0xFF77A8), rgb(0xFFCCAA),
];

pub const SWEETIE_16_PALETTE: &[Color32] = &[
    rgb(0x1A1C2C), rgb(0x5D275D), rgb(0xB13E53), rgb(0xEF7D57),
    rgb(0xFFCD75), rgb(0xA7F070), rgb(0x38B764), rgb(0x257179),
    rgb(0x29366F), rgb(0x3B5DC9), rgb(0x41A6F6), rgb(0x73EFF7),
    rgb(0xF4F4F4), rgb(0x94B0C2), rgb(0x566C86), rgb(0x333C57),
];

pub const NES_32_PALETTE: &[Color32] = &[
    rgb(0x000000), rgb(0x545454), rgb(0x989698), rgb(0xECEEEC),
    rgb(0x001E74), rgb(0x084CC4), rgb(0x4C99FF), rgb(0xA8CCFF),
    rgb(0x2000B0), rgb(0x402CE8), rgb(0x8870FF), rgb(0xC0B4FF),
    rgb(0x600088), rgb(0x9400B4), rgb(0xD878FF), rgb(0xF0B8FF),
    rgb(0x880028), rgb(0xC80848), rgb(0xFF6898), rgb(0xFFB8D0),
    rgb(0x7C0800), rgb(0xD82800), rgb(0xFF7440), rgb(0xFFC0A0),
    rgb(0x503000), rgb(0xAC7C00), rgb(0xF0BC3C), rgb(0xFFE888),
    rgb(0x005800), rgb(0x00A800), rgb(0x58D854), rgb(0xA8F0A8),
];

pub const PASTEL_24_PALETTE: &[Color32] = &[
    rgb(0x2D2A32), rgb(0x5C5766), rgb(0xA39DAC), rgb(0xF7F5FB),
    rgb(0xFFB3BA), rgb(0xFFDFBA), rgb(0xFFFFBA), rgb(0xBAFFC9),
    rgb(0xBAE1FF), rgb(0xD5BAFF), rgb(0xFFBAE8), rgb(0xF4A261),
    rgb(0xE76F51), rgb(0xE9C46A), rgb(0x2A9D8F), rgb(0x264653),
    rgb(0xF28482), rgb(0xF5CAC3), rgb(0xF7EDE2), rgb(0x84A59D),
    rgb(0xF6BD60), rgb(0xB8BEDD), rgb(0x9C89B8), rgb(0xF0A6CA),
];

pub const GAMEBOY_PALETTE: &[Color32] = &[
    rgb(0x0F380F), rgb(0x306230), rgb(0x8BAC0F), rgb(0x9BBC0F),
    rgb(0x181818), rgb(0x585858), rgb(0xA8A8A8), rgb(0xE8E8E8),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelSelection {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}

impl PixelSelection {
    pub fn from_corners(x0: usize, y0: usize, x1: usize, y1: usize) -> Self {
        let min_x = x0.min(x1);
        let max_x = x0.max(x1);
        let min_y = y0.min(y1);
        let max_y = y0.max(y1);
        Self {
            x: min_x,
            y: min_y,
            w: max_x - min_x + 1,
            h: max_y - min_y + 1,
        }
    }

    pub fn contains(&self, px: usize, py: usize) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
}

#[derive(Debug, Clone)]
struct CanvasSnapshot {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

/// Pure data model for the pixel canvas (easily unit-testable without egui Context)
#[derive(Debug, Clone)]
pub struct PixelCanvas {
    pub width: usize,
    pub height: usize,
    /// RGBA8 tightly packed (width * height * 4)
    pub pixels: Vec<u8>,
    undo_stack: Vec<CanvasSnapshot>,
    redo_stack: Vec<CanvasSnapshot>,
    pub dirty: bool,
}

impl PixelCanvas {
    pub fn new(width: usize, height: usize) -> Self {
        let w = width.clamp(1, 512);
        let h = height.clamp(1, 512);
        Self {
            width: w,
            height: h,
            pixels: vec![0u8; w * h * 4],
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            dirty: false,
        }
    }

    pub fn from_png(path: &Path) -> Result<Self, String> {
        let img = image::open(path).map_err(|e| format!("Failed to open PNG: {e}"))?;
        let rgba = img.to_rgba8();
        let (w, h) = rgba.dimensions();
        Ok(Self {
            width: w as usize,
            height: h as usize,
            pixels: rgba.into_raw(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            dirty: false,
        })
    }

    pub fn save_png(&mut self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        image::save_buffer(
            path,
            &self.pixels,
            self.width as u32,
            self.height as u32,
            image::ColorType::Rgba8,
        )
        .map_err(|e| format!("Failed to save PNG: {e}"))?;
        self.dirty = false;
        Ok(())
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn push_undo(&mut self) {
        if self.undo_stack.len() >= 64 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(CanvasSnapshot {
            width: self.width,
            height: self.height,
            pixels: self.pixels.clone(),
        });
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(CanvasSnapshot {
                width: self.width,
                height: self.height,
                pixels: self.pixels.clone(),
            });
            self.width = prev.width;
            self.height = prev.height;
            self.pixels = prev.pixels;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(CanvasSnapshot {
                width: self.width,
                height: self.height,
                pixels: self.pixels.clone(),
            });
            self.width = next.width;
            self.height = next.height;
            self.pixels = next.pixels;
            self.dirty = true;
            true
        } else {
            false
        }
    }

    pub fn get_pixel(&self, x: usize, y: usize) -> [u8; 4] {
        if x >= self.width || y >= self.height {
            return [0, 0, 0, 0];
        }
        let idx = (y * self.width + x) * 4;
        [
            self.pixels[idx],
            self.pixels[idx + 1],
            self.pixels[idx + 2],
            self.pixels[idx + 3],
        ]
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, color: [u8; 4]) {
        if x >= self.width || y >= self.height {
            return;
        }
        let idx = (y * self.width + x) * 4;
        if self.pixels[idx..idx + 4] != color {
            self.pixels[idx..idx + 4].copy_from_slice(&color);
            self.dirty = true;
        }
    }

    pub fn plot_with_symmetry(
        &mut self,
        x: isize,
        y: isize,
        color: [u8; 4],
        mirror_x: bool,
        mirror_y: bool,
    ) {
        let w = self.width as isize;
        let h = self.height as isize;
        let mut pts = [(x, y); 4];
        let mut count = 1usize;
        if mirror_x {
            pts[count] = (w - 1 - x, y);
            count += 1;
        }
        if mirror_y {
            pts[count] = (x, h - 1 - y);
            count += 1;
        }
        if mirror_x && mirror_y {
            pts[count] = (w - 1 - x, h - 1 - y);
            count += 1;
        }
        for &(px, py) in &pts[..count] {
            if px >= 0 && py >= 0 && px < w && py < h {
                self.set_pixel(px as usize, py as usize, color);
            }
        }
    }

    pub fn paint_brush(
        &mut self,
        cx: isize,
        cy: isize,
        size: usize,
        shape: BrushShape,
        color: [u8; 4],
        mirror_x: bool,
        mirror_y: bool,
    ) {
        let size = size.clamp(1, 32) as isize;
        let start = -(size / 2);
        let end = start + size - 1;
        let center = (start + end) as f32 * 0.5;
        let rad = size as f32 * 0.5;

        for dy in start..=end {
            for dx in start..=end {
                if shape == BrushShape::Round && size >= 3 {
                    let dist_sq = (dx as f32 - center).powi(2) + (dy as f32 - center).powi(2);
                    if dist_sq > rad * rad {
                        continue;
                    }
                }
                self.plot_with_symmetry(cx + dx, cy + dy, color, mirror_x, mirror_y);
            }
        }
    }

    pub fn paint_dither_brush(
        &mut self,
        cx: isize,
        cy: isize,
        size: usize,
        shape: BrushShape,
        primary: [u8; 4],
        secondary: [u8; 4],
        mirror_x: bool,
        mirror_y: bool,
    ) {
        let size = size.clamp(1, 32) as isize;
        let start = -(size / 2);
        let end = start + size - 1;
        let center = (start + end) as f32 * 0.5;
        let rad = size as f32 * 0.5;

        for dy in start..=end {
            for dx in start..=end {
                if shape == BrushShape::Round && size >= 3 {
                    let dist_sq = (dx as f32 - center).powi(2) + (dy as f32 - center).powi(2);
                    if dist_sq > rad * rad {
                        continue;
                    }
                }
                let px = cx + dx;
                let py = cy + dy;
                let col = if (px + py).rem_euclid(2) == 0 {
                    primary
                } else {
                    secondary
                };
                self.plot_with_symmetry(px, py, col, mirror_x, mirror_y);
            }
        }
    }

    pub fn paint_shade_brush(
        &mut self,
        cx: isize,
        cy: isize,
        size: usize,
        shape: BrushShape,
        lighten: bool,
        visited: &mut HashSet<(usize, usize)>,
        mirror_x: bool,
        mirror_y: bool,
    ) {
        let size = size.clamp(1, 32) as isize;
        let start = -(size / 2);
        let end = start + size - 1;
        let center = (start + end) as f32 * 0.5;
        let rad = size as f32 * 0.5;
        let w = self.width as isize;
        let h = self.height as isize;

        for dy in start..=end {
            for dx in start..=end {
                if shape == BrushShape::Round && size >= 3 {
                    let dist_sq = (dx as f32 - center).powi(2) + (dy as f32 - center).powi(2);
                    if dist_sq > rad * rad {
                        continue;
                    }
                }
                let x = cx + dx;
                let y = cy + dy;
                let mut pts = [(x, y); 4];
                let mut count = 1usize;
                if mirror_x {
                    pts[count] = (w - 1 - x, y);
                    count += 1;
                }
                if mirror_y {
                    pts[count] = (x, h - 1 - y);
                    count += 1;
                }
                if mirror_x && mirror_y {
                    pts[count] = (w - 1 - x, h - 1 - y);
                    count += 1;
                }
                for &(px, py) in &pts[..count] {
                    if px >= 0 && py >= 0 && px < w && py < h {
                        let ux = px as usize;
                        let uy = py as usize;
                        if visited.insert((ux, uy)) {
                            let cur = self.get_pixel(ux, uy);
                            if cur[3] > 0 {
                                let shaded = adjust_brightness(cur, if lighten { 1.15 } else { 0.85 });
                                self.set_pixel(ux, uy, shaded);
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn draw_brush_line(
        &mut self,
        x0: isize,
        y0: isize,
        x1: isize,
        y1: isize,
        size: usize,
        shape: BrushShape,
        color: [u8; 4],
        mirror_x: bool,
        mirror_y: bool,
    ) {
        for (px, py) in bresenham_points(x0, y0, x1, y1) {
            self.paint_brush(px, py, size, shape, color, mirror_x, mirror_y);
        }
    }

    pub fn flood_fill(&mut self, start_x: usize, start_y: usize, fill: [u8; 4]) {
        if start_x >= self.width || start_y >= self.height {
            return;
        }
        let target = self.get_pixel(start_x, start_y);
        if target == fill {
            return;
        }
        let mut queue = VecDeque::new();
        queue.push_back((start_x, start_y));
        while let Some((x, y)) = queue.pop_front() {
            if self.get_pixel(x, y) != target {
                continue;
            }
            self.set_pixel(x, y, fill);
            if x > 0 {
                queue.push_back((x - 1, y));
            }
            if x + 1 < self.width {
                queue.push_back((x + 1, y));
            }
            if y > 0 {
                queue.push_back((x, y - 1));
            }
            if y + 1 < self.height {
                queue.push_back((x, y + 1));
            }
        }
    }

    pub fn replace_color(&mut self, target: [u8; 4], replacement: [u8; 4]) -> usize {
        if target == replacement {
            return 0;
        }
        let mut count = 0usize;
        for chunk in self.pixels.chunks_exact_mut(4) {
            if chunk == target {
                chunk.copy_from_slice(&replacement);
                count += 1;
            }
        }
        if count > 0 {
            self.dirty = true;
        }
        count
    }

    pub fn draw_rect_ex(
        &mut self,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        color: [u8; 4],
        filled: bool,
        mirror_x: bool,
        mirror_y: bool,
    ) {
        let min_x = x0.min(x1);
        let max_x = x0.max(x1);
        let min_y = y0.min(y1);
        let max_y = y0.max(y1);
        if filled {
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    self.plot_with_symmetry(x as isize, y as isize, color, mirror_x, mirror_y);
                }
            }
        } else {
            for x in min_x..=max_x {
                self.plot_with_symmetry(x as isize, min_y as isize, color, mirror_x, mirror_y);
                self.plot_with_symmetry(x as isize, max_y as isize, color, mirror_x, mirror_y);
            }
            for y in min_y..=max_y {
                self.plot_with_symmetry(min_x as isize, y as isize, color, mirror_x, mirror_y);
                self.plot_with_symmetry(max_x as isize, y as isize, color, mirror_x, mirror_y);
            }
        }
    }

    pub fn draw_ellipse(
        &mut self,
        x0: usize,
        y0: usize,
        x1: usize,
        y1: usize,
        color: [u8; 4],
        filled: bool,
        mirror_x: bool,
        mirror_y: bool,
    ) {
        let min_x = x0.min(x1);
        let max_x = x0.max(x1);
        let min_y = y0.min(y1);
        let max_y = y0.max(y1);
        let cx = (min_x + max_x) as f32 * 0.5;
        let cy = (min_y + max_y) as f32 * 0.5;
        let rx = ((max_x - min_x) as f32 * 0.5).max(0.5);
        let ry = ((max_y - min_y) as f32 * 0.5).max(0.5);

        if filled {
            for y in min_y..=max_y {
                for x in min_x..=max_x {
                    let nx = (x as f32 - cx) / rx;
                    let ny = (y as f32 - cy) / ry;
                    if nx * nx + ny * ny <= 1.05 {
                        self.plot_with_symmetry(x as isize, y as isize, color, mirror_x, mirror_y);
                    }
                }
            }
        } else {
            let steps = ((rx + ry) * 6.0).ceil().max(16.0) as usize;
            for i in 0..steps {
                let theta = (i as f32 / steps as f32) * std::f32::consts::TAU;
                let px = (cx + rx * theta.cos()).round() as isize;
                let py = (cy + ry * theta.sin()).round() as isize;
                self.plot_with_symmetry(px, py, color, mirror_x, mirror_y);
            }
        }
    }

    pub fn flip_horizontal(&mut self) {
        self.push_undo();
        for y in 0..self.height {
            for x in 0..(self.width / 2) {
                let opp = self.width - 1 - x;
                let a = self.get_pixel(x, y);
                let b = self.get_pixel(opp, y);
                self.set_pixel(x, y, b);
                self.set_pixel(opp, y, a);
            }
        }
        self.dirty = true;
    }

    pub fn flip_vertical(&mut self) {
        self.push_undo();
        for y in 0..(self.height / 2) {
            let opp = self.height - 1 - y;
            for x in 0..self.width {
                let a = self.get_pixel(x, y);
                let b = self.get_pixel(x, opp);
                self.set_pixel(x, y, b);
                self.set_pixel(x, opp, a);
            }
        }
        self.dirty = true;
    }

    pub fn rotate_90_cw(&mut self) {
        self.push_undo();
        let new_w = self.height;
        let new_h = self.width;
        let mut next = vec![0u8; new_w * new_h * 4];
        for y in 0..self.height {
            for x in 0..self.width {
                let nx = self.height - 1 - y;
                let ny = x;
                let src = (y * self.width + x) * 4;
                let dst = (ny * new_w + nx) * 4;
                next[dst..dst + 4].copy_from_slice(&self.pixels[src..src + 4]);
            }
        }
        self.width = new_w;
        self.height = new_h;
        self.pixels = next;
        self.dirty = true;
    }

    pub fn shift(&mut self, dx: isize, dy: isize, wrap: bool) {
        self.push_undo();
        let mut next = vec![0u8; self.width * self.height * 4];
        let w = self.width as isize;
        let h = self.height as isize;
        for y in 0..h {
            for x in 0..w {
                let sx = x - dx;
                let sy = y - dy;
                let (ux, uy) = if wrap {
                    (sx.rem_euclid(w) as usize, sy.rem_euclid(h) as usize)
                } else if sx >= 0 && sx < w && sy >= 0 && sy < h {
                    (sx as usize, sy as usize)
                } else {
                    continue;
                };
                let src = (uy * self.width + ux) * 4;
                let dst = (y as usize * self.width + x as usize) * 4;
                next[dst..dst + 4].copy_from_slice(&self.pixels[src..src + 4]);
            }
        }
        self.pixels = next;
        self.dirty = true;
    }

    pub fn clear(&mut self) {
        self.push_undo();
        self.pixels.fill(0);
        self.dirty = true;
    }

    pub fn clear_rect(&mut self, sel: PixelSelection) {
        self.push_undo();
        for y in sel.y..(sel.y + sel.h).min(self.height) {
            for x in sel.x..(sel.x + sel.w).min(self.width) {
                self.set_pixel(x, y, [0, 0, 0, 0]);
            }
        }
    }

    pub fn fill_rect_selection(&mut self, sel: PixelSelection, color: [u8; 4]) {
        self.push_undo();
        for y in sel.y..(sel.y + sel.h).min(self.height) {
            for x in sel.x..(sel.x + sel.w).min(self.width) {
                self.set_pixel(x, y, color);
            }
        }
    }

    pub fn flip_selection_h(&mut self, sel: PixelSelection) {
        self.push_undo();
        let max_y = (sel.y + sel.h).min(self.height);
        let max_x = (sel.x + sel.w).min(self.width);
        let w = max_x.saturating_sub(sel.x);
        for y in sel.y..max_y {
            for dx in 0..(w / 2) {
                let x0 = sel.x + dx;
                let x1 = sel.x + w - 1 - dx;
                let a = self.get_pixel(x0, y);
                let b = self.get_pixel(x1, y);
                self.set_pixel(x0, y, b);
                self.set_pixel(x1, y, a);
            }
        }
        self.dirty = true;
    }

    pub fn move_selection(&mut self, sel: PixelSelection, dx: isize, dy: isize) -> PixelSelection {
        self.push_undo();
        let mut buf = vec![[0u8; 4]; sel.w * sel.h];
        for row in 0..sel.h {
            for col in 0..sel.w {
                let sx = sel.x + col;
                let sy = sel.y + row;
                if sx < self.width && sy < self.height {
                    buf[row * sel.w + col] = self.get_pixel(sx, sy);
                    self.set_pixel(sx, sy, [0, 0, 0, 0]);
                }
            }
        }
        let new_x = (sel.x as isize + dx).clamp(0, self.width.saturating_sub(1) as isize) as usize;
        let new_y = (sel.y as isize + dy).clamp(0, self.height.saturating_sub(1) as isize) as usize;
        for row in 0..sel.h {
            for col in 0..sel.w {
                let tx = sel.x as isize + col as isize + dx;
                let ty = sel.y as isize + row as isize + dy;
                if tx >= 0 && ty >= 0 && (tx as usize) < self.width && (ty as usize) < self.height {
                    self.set_pixel(tx as usize, ty as usize, buf[row * sel.w + col]);
                }
            }
        }
        self.dirty = true;
        PixelSelection {
            x: new_x,
            y: new_y,
            w: sel.w.min(self.width.saturating_sub(new_x)).max(1),
            h: sel.h.min(self.height.saturating_sub(new_y)).max(1),
        }
    }

    pub fn crop_to_selection(&mut self, sel: PixelSelection) {
        let w = sel.w.min(self.width.saturating_sub(sel.x)).max(1);
        let h = sel.h.min(self.height.saturating_sub(sel.y)).max(1);
        self.push_undo();
        let mut next = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                let src = ((sel.y + y) * self.width + (sel.x + x)) * 4;
                let dst = (y * w + x) * 4;
                next[dst..dst + 4].copy_from_slice(&self.pixels[src..src + 4]);
            }
        }
        self.width = w;
        self.height = h;
        self.pixels = next;
        self.dirty = true;
    }

    pub fn resize(&mut self, new_w: usize, new_h: usize) {
        let new_w = new_w.clamp(1, 512);
        let new_h = new_h.clamp(1, 512);
        self.push_undo();
        let mut next = vec![0u8; new_w * new_h * 4];
        let copy_w = self.width.min(new_w);
        let copy_h = self.height.min(new_h);
        for y in 0..copy_h {
            for x in 0..copy_w {
                let src = (y * self.width + x) * 4;
                let dst = (y * new_w + x) * 4;
                next[dst..dst + 4].copy_from_slice(&self.pixels[src..src + 4]);
            }
        }
        self.width = new_w;
        self.height = new_h;
        self.pixels = next;
        self.dirty = true;
    }

    pub fn scale_nearest(&mut self, new_w: usize, new_h: usize) {
        let new_w = new_w.clamp(1, 512);
        let new_h = new_h.clamp(1, 512);
        self.push_undo();
        let mut next = vec![0u8; new_w * new_h * 4];
        for y in 0..new_h {
            let sy = (y * self.height) / new_h;
            for x in 0..new_w {
                let sx = (x * self.width) / new_w;
                let src = (sy * self.width + sx) * 4;
                let dst = (y * new_w + x) * 4;
                next[dst..dst + 4].copy_from_slice(&self.pixels[src..src + 4]);
            }
        }
        self.width = new_w;
        self.height = new_h;
        self.pixels = next;
        self.dirty = true;
    }

    pub fn extract_unique_colors(&self, max_colors: usize) -> Vec<Color32> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for chunk in self.pixels.chunks_exact(4) {
            if chunk[3] == 0 {
                continue;
            }
            let c = Color32::from_rgba_unmultiplied(chunk[0], chunk[1], chunk[2], chunk[3]);
            if seen.insert(c) {
                out.push(c);
                if out.len() >= max_colors {
                    break;
                }
            }
        }
        out
    }
}

pub struct PixelArtEditor {
    pub path: Option<PathBuf>,
    pub canvas: PixelCanvas,
    pub tool: PixelTool,
    pub color: Color32,
    pub secondary_color: Color32,
    pub brush_size: usize,
    pub brush_shape: BrushShape,
    pub mirror_x: bool,
    pub mirror_y: bool,
    pub wrap_shift: bool,
    pub zoom: f32,
    pub show_grid: bool,
    pub show_checker: bool,
    pub status_msg: String,

    // Palette & colors
    palette_preset: PalettePreset,
    custom_swatches: Vec<Color32>,
    recent_colors: Vec<Color32>,
    hex_buf: String,

    // Preview panel & layout widths
    left_panel_width: f32,
    right_panel_width: f32,
    preview_scale: f32,
    preview_tiled: bool,

    // Selection & pointer interaction
    selection: Option<PixelSelection>,
    clipboard: Option<(usize, usize, Vec<u8>)>,
    moving_selection: bool,
    move_anchor: Option<(usize, usize)>,
    move_delta: (isize, isize),

    texture: Option<TextureHandle>,
    texture_dirty: bool,
    drag_start: Option<(usize, usize)>,
    last_stroke_pos: Option<(isize, isize)>,
    stroke_started: bool,
    stroke_using_secondary: bool,
    shade_visited: HashSet<(usize, usize)>,
    pending_fit_zoom: bool,
    new_w: usize,
    new_h: usize,
}

impl PixelArtEditor {
    pub fn new_blank(width: usize, height: usize, path: Option<PathBuf>) -> Self {
        let color = theme::INFO;
        Self {
            path,
            canvas: PixelCanvas::new(width, height),
            tool: PixelTool::Pencil,
            color,
            secondary_color: Color32::TRANSPARENT,
            brush_size: 1,
            brush_shape: BrushShape::Square,
            mirror_x: false,
            mirror_y: false,
            wrap_shift: true,
            zoom: 12.0,
            show_grid: true,
            show_checker: true,
            status_msg: String::new(),
            palette_preset: PalettePreset::Divyr32,
            custom_swatches: Vec::new(),
            recent_colors: vec![color, Color32::WHITE, rgb(0x0D1017)],
            hex_buf: color_to_hex(color),
            left_panel_width: 204.0,
            right_panel_width: 248.0,
            preview_scale: 2.0,
            preview_tiled: false,
            selection: None,
            clipboard: None,
            moving_selection: false,
            move_anchor: None,
            move_delta: (0, 0),
            texture: None,
            texture_dirty: true,
            drag_start: None,
            last_stroke_pos: None,
            stroke_started: false,
            stroke_using_secondary: false,
            shade_visited: HashSet::new(),
            pending_fit_zoom: true,
            new_w: width,
            new_h: height,
        }
    }

    pub fn open_file(path: PathBuf) -> Result<Self, String> {
        let canvas = PixelCanvas::from_png(&path)?;
        let zoom = (384.0 / canvas.width.max(canvas.height) as f32).clamp(2.0, 20.0);
        let w = canvas.width;
        let h = canvas.height;
        let mut recent = canvas.extract_unique_colors(8);
        let color = recent.first().copied().unwrap_or(theme::INFO);
        if recent.is_empty() {
            recent.push(color);
        }
        Ok(Self {
            path: Some(path),
            canvas,
            tool: PixelTool::Pencil,
            color,
            secondary_color: Color32::TRANSPARENT,
            brush_size: 1,
            brush_shape: BrushShape::Square,
            mirror_x: false,
            mirror_y: false,
            wrap_shift: true,
            zoom,
            show_grid: true,
            show_checker: true,
            status_msg: String::new(),
            palette_preset: PalettePreset::Divyr32,
            custom_swatches: Vec::new(),
            recent_colors: recent,
            hex_buf: color_to_hex(color),
            left_panel_width: 204.0,
            right_panel_width: 248.0,
            preview_scale: if w.max(h) <= 32 { 3.0 } else { 1.0 },
            preview_tiled: false,
            selection: None,
            clipboard: None,
            moving_selection: false,
            move_anchor: None,
            move_delta: (0, 0),
            texture: None,
            texture_dirty: true,
            drag_start: None,
            last_stroke_pos: None,
            stroke_started: false,
            stroke_using_secondary: false,
            shade_visited: HashSet::new(),
            pending_fit_zoom: true,
            new_w: w,
            new_h: h,
        })
    }

    pub fn save(&mut self) -> Result<PathBuf, String> {
        let Some(path) = self.path.clone() else {
            return Err("No file path set for pixel art".into());
        };
        self.canvas.save_png(&path)?;
        self.status_msg = format!(
            "Saved {}",
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("PNG")
        );
        Ok(path)
    }

    pub fn save_as(&mut self, mut path: PathBuf) -> Result<PathBuf, String> {
        if path.extension().is_none() {
            path.set_extension("png");
        }
        self.canvas.save_png(&path)?;
        self.path = Some(path.clone());
        self.status_msg = format!(
            "Saved as {}",
            path.file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("PNG")
        );
        Ok(path)
    }

    pub fn undo(&mut self) -> bool {
        if self.canvas.undo() {
            self.new_w = self.canvas.width;
            self.new_h = self.canvas.height;
            self.texture_dirty = true;
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if self.canvas.redo() {
            self.new_w = self.canvas.width;
            self.new_h = self.canvas.height;
            self.texture_dirty = true;
            true
        } else {
            false
        }
    }

    pub fn select_all(&mut self) {
        self.tool = PixelTool::Select;
        self.selection = Some(PixelSelection {
            x: 0,
            y: 0,
            w: self.canvas.width,
            h: self.canvas.height,
        });
    }

    pub fn copy_selection(&mut self) -> bool {
        let sel = self.selection.unwrap_or(PixelSelection {
            x: 0,
            y: 0,
            w: self.canvas.width,
            h: self.canvas.height,
        });
        let w = sel.w.min(self.canvas.width.saturating_sub(sel.x));
        let h = sel.h.min(self.canvas.height.saturating_sub(sel.y));
        if w == 0 || h == 0 {
            return false;
        }
        let mut buf = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                buf.extend_from_slice(&self.canvas.get_pixel(sel.x + x, sel.y + y));
            }
        }
        self.clipboard = Some((w, h, buf));
        self.status_msg = format!("Copied {w}×{h} region");
        true
    }

    pub fn cut_selection(&mut self) -> bool {
        let sel = self.selection.unwrap_or(PixelSelection {
            x: 0,
            y: 0,
            w: self.canvas.width,
            h: self.canvas.height,
        });
        if !self.copy_selection() {
            return false;
        }
        self.canvas.clear_rect(sel);
        self.texture_dirty = true;
        self.status_msg = format!("Cut {}×{} region", sel.w, sel.h);
        true
    }

    pub fn paste_selection(&mut self) -> bool {
        let Some((cw, ch, buf)) = self.clipboard.clone() else {
            return false;
        };
        let (ox, oy) = self.selection.map(|s| (s.x, s.y)).unwrap_or((0, 0));
        self.canvas.push_undo();
        for y in 0..ch {
            for x in 0..cw {
                let tx = ox + x;
                let ty = oy + y;
                if tx < self.canvas.width && ty < self.canvas.height {
                    let idx = (y * cw + x) * 4;
                    let px = [buf[idx], buf[idx + 1], buf[idx + 2], buf[idx + 3]];
                    if px[3] > 0 {
                        self.canvas.set_pixel(tx, ty, px);
                    }
                }
            }
        }
        self.selection = Some(PixelSelection {
            x: ox,
            y: oy,
            w: cw.min(self.canvas.width.saturating_sub(ox)).max(1),
            h: ch.min(self.canvas.height.saturating_sub(oy)).max(1),
        });
        self.tool = PixelTool::Select;
        self.texture_dirty = true;
        self.status_msg = format!("Pasted {cw}×{ch} region");
        true
    }

    pub fn has_clipboard(&self) -> bool {
        self.clipboard.is_some()
    }

    fn set_primary(&mut self, c: Color32) {
        self.color = c;
        self.hex_buf = color_to_hex(c);
        self.record_recent(c);
    }

    fn record_recent(&mut self, c: Color32) {
        if c.a() == 0 {
            return;
        }
        self.recent_colors.retain(|&x| x != c);
        self.recent_colors.insert(0, c);
        if self.recent_colors.len() > 14 {
            self.recent_colors.truncate(14);
        }
    }

    fn ensure_texture(&mut self, ctx: &egui::Context) {
        if self.texture.is_none() || self.texture_dirty {
            let img = ColorImage::from_rgba_unmultiplied(
                [self.canvas.width, self.canvas.height],
                &self.canvas.pixels,
            );
            self.texture = Some(ctx.load_texture(
                format!("pixel_art_{:?}", self.path),
                img,
                TextureOptions::NEAREST,
            ));
            self.texture_dirty = false;
        }
    }

    fn handle_shortcuts(&mut self, ui: &Ui, actions: &mut Vec<PixelArtAction>) {
        let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.mac_cmd);
        let shift = ui.input(|i| i.modifiers.shift);
        if ctrl && ui.input(|i| i.key_pressed(egui::Key::Z)) {
            let changed = if shift {
                self.canvas.redo()
            } else {
                self.canvas.undo()
            };
            if changed {
                self.new_w = self.canvas.width;
                self.new_h = self.canvas.height;
                self.texture_dirty = true;
            }
            return;
        }
        if ctrl && ui.input(|i| i.key_pressed(egui::Key::Y)) {
            if self.canvas.redo() {
                self.new_w = self.canvas.width;
                self.new_h = self.canvas.height;
                self.texture_dirty = true;
            }
            return;
        }
        if ctrl && ui.input(|i| i.key_pressed(egui::Key::S)) {
            match self.save() {
                Ok(p) => actions.push(PixelArtAction::Saved(p)),
                Err(e) => self.status_msg = e,
            }
            return;
        }
        if ctrl && !ui.ctx().wants_keyboard_input() {
            if ui.input(|i| i.key_pressed(egui::Key::A)) {
                self.select_all();
                return;
            }
            if ui.input(|i| i.key_pressed(egui::Key::C)) {
                self.copy_selection();
                return;
            }
            if ui.input(|i| i.key_pressed(egui::Key::X)) {
                self.cut_selection();
                return;
            }
            if ui.input(|i| i.key_pressed(egui::Key::V)) {
                self.paste_selection();
                return;
            }
        }

        // Single-key tool shortcuts only when no text widget is focused
        if ui.ctx().wants_keyboard_input() || ctrl {
            return;
        }

        ui.input(|i| {
            if i.key_pressed(egui::Key::B) {
                self.tool = PixelTool::Pencil;
            } else if i.key_pressed(egui::Key::E) {
                self.tool = PixelTool::Eraser;
            } else if i.key_pressed(egui::Key::G) {
                self.tool = PixelTool::FloodFill;
            } else if i.key_pressed(egui::Key::C) {
                self.tool = PixelTool::ColorReplace;
            } else if i.key_pressed(egui::Key::L) {
                self.tool = PixelTool::Line;
            } else if i.key_pressed(egui::Key::R) {
                self.tool = PixelTool::Rect;
            } else if i.key_pressed(egui::Key::O) {
                self.tool = PixelTool::Ellipse;
            } else if i.key_pressed(egui::Key::D) {
                self.tool = PixelTool::Dither;
            } else if i.key_pressed(egui::Key::S) {
                self.tool = PixelTool::Shade;
            } else if i.key_pressed(egui::Key::I) {
                self.tool = PixelTool::Eyedropper;
            } else if i.key_pressed(egui::Key::M) {
                self.tool = PixelTool::Select;
            } else if i.key_pressed(egui::Key::Z) {
                self.tool = PixelTool::Zoom;
            } else if i.key_pressed(egui::Key::X) {
                std::mem::swap(&mut self.color, &mut self.secondary_color);
                self.hex_buf = color_to_hex(self.color);
            } else if i.key_pressed(egui::Key::OpenBracket) {
                self.brush_size = self.brush_size.saturating_sub(1).max(1);
            } else if i.key_pressed(egui::Key::CloseBracket) {
                self.brush_size = (self.brush_size + 1).min(32);
            } else if i.key_pressed(egui::Key::Escape) {
                self.selection = None;
            } else if i.key_pressed(egui::Key::Delete) {
                if let Some(sel) = self.selection {
                    self.canvas.clear_rect(sel);
                    self.texture_dirty = true;
                }
            }
        });
    }

    pub fn ui(&mut self, ui: &mut Ui) -> Vec<PixelArtAction> {
        let mut actions = Vec::new();
        self.handle_shortcuts(ui, &mut actions);
        self.ensure_texture(ui.ctx());

        // 1. Top Toolbar
        self.render_toolbar(ui, &mut actions);

        // 2. Resizable 3-pane studio layout
        let panel_key = self
            .path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "untitled".to_string());
        let panel_salt = format!("px_workspace_{panel_key}");
        let mut left_w = self.left_panel_width;
        let mut right_w = self.right_panel_width;

        theme::show_resizable_3pane(
            ui,
            &panel_salt,
            &mut left_w,
            165.0..=360.0,
            &mut right_w,
            205.0..=420.0,
            200.0,
            self,
            |ed, ui| ed.render_left_tools_panel(ui),
            |ed, ui| ed.render_center_canvas(ui),
            |ed, ui| ed.render_right_color_panel(ui),
        );
        self.left_panel_width = left_w;
        self.right_panel_width = right_w;

        actions
    }

    fn zoom_in_step(&mut self) {
        const STEPS: &[f32] = &[
            0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 24.0, 32.0, 36.0,
        ];
        for &s in STEPS {
            if s > self.zoom + 0.01 {
                self.zoom = s;
                return;
            }
        }
        self.zoom = 36.0;
    }

    fn zoom_out_step(&mut self) {
        const STEPS: &[f32] = &[
            0.25, 0.5, 1.0, 2.0, 3.0, 4.0, 6.0, 8.0, 10.0, 12.0, 16.0, 20.0, 24.0, 32.0, 36.0,
        ];
        for &s in STEPS.iter().rev() {
            if s < self.zoom - 0.01 {
                self.zoom = s;
                return;
            }
        }
        self.zoom = 0.25;
    }

    fn render_toolbar(&mut self, ui: &mut Ui, actions: &mut Vec<PixelArtAction>) {
        egui::Frame::none()
            .fill(theme::BG_ELEVATED)
            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    theme::badge(ui, "PNG", theme::WARNING);
                    theme::badge(
                        ui,
                        &format!("{}×{}", self.canvas.width, self.canvas.height),
                        theme::INFO,
                    );
                    if self.canvas.dirty {
                        theme::badge(ui, "Unsaved", theme::WARNING);
                    }

                    ui.separator();

                    if ui
                        .add_enabled(self.canvas.can_undo(), egui::Button::new("↶ Undo"))
                        .on_hover_text("Undo (Ctrl+Z)")
                        .clicked()
                    {
                        if self.canvas.undo() {
                            self.new_w = self.canvas.width;
                            self.new_h = self.canvas.height;
                            self.texture_dirty = true;
                        }
                    }
                    if ui
                        .add_enabled(self.canvas.can_redo(), egui::Button::new("↷ Redo"))
                        .on_hover_text("Redo (Ctrl+Y)")
                        .clicked()
                    {
                        if self.canvas.redo() {
                            self.new_w = self.canvas.width;
                            self.new_h = self.canvas.height;
                            self.texture_dirty = true;
                        }
                    }

                    ui.separator();

                    // Brush size (with up/down arrows) & shape (Flat/Square vs Round)
                    ui.label(
                        egui::RichText::new("Brush:")
                            .size(11.5)
                            .color(theme::TEXT_SECONDARY),
                    );
                    let brush_delta = theme::spinner_with_arrows(
                        ui,
                        self.brush_size < 32,
                        self.brush_size > 1,
                        "Increase brush size (])",
                        "Decrease brush size ([)",
                        |ui| {
                            ui.add(
                                egui::DragValue::new(&mut self.brush_size)
                                    .range(1..=32)
                                    .suffix(" px"),
                            );
                        },
                    );
                    if brush_delta > 0 {
                        self.brush_size = (self.brush_size + 1).min(32);
                    } else if brush_delta < 0 {
                        self.brush_size = self.brush_size.saturating_sub(1).max(1);
                    }
                    if draw_brush_shape_button(
                        ui,
                        BrushShape::Square,
                        self.brush_shape == BrushShape::Square,
                    )
                    .clicked()
                    {
                        self.brush_shape = BrushShape::Square;
                    }
                    if draw_brush_shape_button(
                        ui,
                        BrushShape::Round,
                        self.brush_shape == BrushShape::Round,
                    )
                    .clicked()
                    {
                        self.brush_shape = BrushShape::Round;
                    }

                    ui.separator();

                    if ui
                        .selectable_label(self.mirror_x, "Mirror X")
                        .on_hover_text("Horizontal symmetry painting")
                        .clicked()
                    {
                        self.mirror_x = !self.mirror_x;
                    }
                    if ui
                        .selectable_label(self.mirror_y, "Mirror Y")
                        .on_hover_text("Vertical symmetry painting")
                        .clicked()
                    {
                        self.mirror_y = !self.mirror_y;
                    }

                    ui.separator();

                    // Zoom tool shortcut button + percentage spinner with up/down arrows
                    let zoom_tool_active = self.tool == PixelTool::Zoom;
                    if draw_tool_icon_button(ui, PixelTool::Zoom, zoom_tool_active, Vec2::splat(24.0))
                        .clicked()
                    {
                        self.tool = PixelTool::Zoom;
                    }
                    let mut zoom_pct = (self.zoom * 100.0).round().clamp(25.0, 3600.0) as i32;
                    let prev_pct = zoom_pct;
                    let zoom_delta = theme::spinner_with_arrows(
                        ui,
                        self.zoom < 36.0 - 0.01,
                        self.zoom > 0.25 + 0.01,
                        "Zoom In",
                        "Zoom Out",
                        |ui| {
                            ui.add(
                                egui::DragValue::new(&mut zoom_pct)
                                    .range(25..=3600)
                                    .speed(25.0)
                                    .suffix("%"),
                            );
                        },
                    );
                    if zoom_delta > 0 {
                        self.zoom_in_step();
                    } else if zoom_delta < 0 {
                        self.zoom_out_step();
                    } else if zoom_pct != prev_pct {
                        self.zoom = (zoom_pct as f32 / 100.0).clamp(0.25, 36.0);
                    }
                    if ui
                        .small_button("Fit")
                        .on_hover_text("Fit canvas to viewport")
                        .clicked()
                    {
                        self.pending_fit_zoom = true;
                    }
                    ui.checkbox(&mut self.show_grid, "Grid");
                    ui.checkbox(&mut self.show_checker, "Checker");

                    ui.separator();

                    let save_resp = if self.canvas.dirty {
                        theme::pill_button(ui, "Save", theme::SUCCESS, Color32::BLACK)
                    } else {
                        theme::subtle_pill_button(ui, "Save", theme::TEXT_SECONDARY)
                    };
                    if save_resp.on_hover_text("Save PNG (Ctrl+S)").clicked() {
                        match self.save() {
                            Ok(p) => actions.push(PixelArtAction::Saved(p)),
                            Err(e) => self.status_msg = e,
                        }
                    }
                    if ui
                        .button("Save As…")
                        .on_hover_text("Save a copy to a chosen PNG path")
                        .clicked()
                    {
                        actions.push(PixelArtAction::RequestSaveAs);
                    }

                    if !self.status_msg.is_empty() {
                        ui.label(
                            egui::RichText::new(&self.status_msg)
                                .color(theme::TEXT_SECONDARY)
                                .size(11.5),
                        );
                    }
                });
            });
    }

    fn render_left_tools_panel(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("px_tools_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // 1. Drawing Tools Icon Grid (hover for name & shortcut)
                theme::card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Tools")
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let active_label = if self.tool.shortcut().is_empty() {
                                self.tool.label().to_string()
                            } else {
                                format!("{} ({})", self.tool.label(), self.tool.shortcut())
                            };
                            ui.label(
                                egui::RichText::new(active_label)
                                    .size(11.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                        });
                    });
                    ui.add_space(6.0);

                    let tools = [
                        PixelTool::Pencil,
                        PixelTool::Eraser,
                        PixelTool::FloodFill,
                        PixelTool::ColorReplace,
                        PixelTool::Line,
                        PixelTool::Rect,
                        PixelTool::FilledRect,
                        PixelTool::Ellipse,
                        PixelTool::FilledEllipse,
                        PixelTool::Dither,
                        PixelTool::Shade,
                        PixelTool::Eyedropper,
                        PixelTool::Select,
                        PixelTool::Zoom,
                    ];

                    let avail_w = ui.available_width().max(120.0);
                    let cols = ((avail_w + 5.0) / 39.0).floor().clamp(3.0, 5.0) as usize;
                    let btn_w = ((avail_w - (cols.saturating_sub(1) as f32 * 5.0)) / cols as f32)
                        .floor()
                        .clamp(30.0, 44.0);
                    let btn_size = Vec2::new(btn_w, 32.0);

                    egui::Grid::new("px_tools_icon_grid")
                        .num_columns(cols)
                        .spacing([5.0, 5.0])
                        .show(ui, |ui| {
                            for (i, &tool) in tools.iter().enumerate() {
                                let selected = self.tool == tool;
                                if draw_tool_icon_button(ui, tool, selected, btn_size).clicked() {
                                    self.tool = tool;
                                }
                                if (i + 1) % cols == 0 {
                                    ui.end_row();
                                }
                            }
                        });

                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);

                    // Brush Size (with up/down arrows) & Shape (Flat/Round)
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Brush")
                                .size(11.5)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        let delta = theme::spinner_with_arrows(
                            ui,
                            self.brush_size < 32,
                            self.brush_size > 1,
                            "Increase brush size (])",
                            "Decrease brush size ([)",
                            |ui| {
                                ui.add(
                                    egui::DragValue::new(&mut self.brush_size)
                                        .range(1..=32)
                                        .suffix(" px"),
                                );
                            },
                        );
                        if delta > 0 {
                            self.brush_size = (self.brush_size + 1).min(32);
                        } else if delta < 0 {
                            self.brush_size = self.brush_size.saturating_sub(1).max(1);
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Shape:")
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                        if ui
                            .selectable_label(self.brush_shape == BrushShape::Square, "Flat")
                            .on_hover_text("Flat / Square brush")
                            .clicked()
                        {
                            self.brush_shape = BrushShape::Square;
                        }
                        if ui
                            .selectable_label(self.brush_shape == BrushShape::Round, "Round")
                            .on_hover_text("Round brush")
                            .clicked()
                        {
                            self.brush_shape = BrushShape::Round;
                        }
                    });
                });

                // 2. Selection Contextual Card (when selection active)
                if let Some(sel) = self.selection {
                    ui.add_space(8.0);
                    theme::card_frame().show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Selection")
                                    .strong()
                                    .color(theme::INFO),
                            );
                            theme::badge(ui, &format!("{}×{}", sel.w, sel.h), theme::INFO);
                        });
                        ui.label(
                            egui::RichText::new("Drag inside box to move pixels")
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("Flip H").clicked() {
                                self.canvas.flip_selection_h(sel);
                                self.texture_dirty = true;
                            }
                            if ui.small_button("Fill").clicked() {
                                self.canvas.fill_rect_selection(sel, self.color.to_array());
                                self.texture_dirty = true;
                            }
                            if ui.small_button("Crop").clicked() {
                                self.canvas.crop_to_selection(sel);
                                self.new_w = self.canvas.width;
                                self.new_h = self.canvas.height;
                                self.selection = None;
                                self.pending_fit_zoom = true;
                                self.texture_dirty = true;
                            }
                            if ui
                                .small_button(egui::RichText::new("Delete").color(theme::DANGER))
                                .clicked()
                            {
                                self.canvas.clear_rect(sel);
                                self.texture_dirty = true;
                            }
                            if ui.small_button("Deselect").clicked() {
                                self.selection = None;
                            }
                        });
                    });
                }

                ui.add_space(8.0);

                // 3. Transform & Nudge Card
                theme::card_frame().show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("Transform")
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Flip H").clicked() {
                            self.canvas.flip_horizontal();
                            self.texture_dirty = true;
                        }
                        if ui.small_button("Flip V").clicked() {
                            self.canvas.flip_vertical();
                            self.texture_dirty = true;
                        }
                        if ui.small_button("Rot 90°").clicked() {
                            self.canvas.rotate_90_cw();
                            self.new_w = self.canvas.width;
                            self.new_h = self.canvas.height;
                            self.texture_dirty = true;
                        }
                        if ui
                            .small_button(egui::RichText::new("Clear").color(theme::DANGER))
                            .clicked()
                        {
                            self.canvas.clear();
                            self.texture_dirty = true;
                        }
                    });

                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new("Shift 1px:").size(11.5).color(theme::TEXT_SECONDARY));
                        if ui.small_button("←").clicked() {
                            self.canvas.shift(-1, 0, self.wrap_shift);
                            self.texture_dirty = true;
                        }
                        if ui.small_button("↑").clicked() {
                            self.canvas.shift(0, -1, self.wrap_shift);
                            self.texture_dirty = true;
                        }
                        if ui.small_button("↓").clicked() {
                            self.canvas.shift(0, 1, self.wrap_shift);
                            self.texture_dirty = true;
                        }
                        if ui.small_button("→").clicked() {
                            self.canvas.shift(1, 0, self.wrap_shift);
                            self.texture_dirty = true;
                        }
                    });
                    ui.checkbox(&mut self.wrap_shift, "Wrap edges (seamless tiles)");
                });

                ui.add_space(8.0);

                // 4. Canvas Size Card
                theme::card_frame().show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("Canvas Size")
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut self.new_w).range(1..=512).prefix("W:"));
                        ui.add(egui::DragValue::new(&mut self.new_h).range(1..=512).prefix("H:"));
                    });
                    ui.horizontal_wrapped(|ui| {
                        for sz in [16usize, 24, 32, 64] {
                            if ui.small_button(format!("{sz}")).clicked() {
                                self.new_w = sz;
                                self.new_h = sz;
                            }
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .small_button("Resize Canvas")
                            .on_hover_text("Expand or crop canvas keeping pixel size")
                            .clicked()
                        {
                            self.canvas.resize(self.new_w, self.new_h);
                            self.selection = None;
                            self.pending_fit_zoom = true;
                            self.texture_dirty = true;
                        }
                        if ui
                            .small_button("Scale Nearest")
                            .on_hover_text("Rescale artwork using nearest-neighbor")
                            .clicked()
                        {
                            self.canvas.scale_nearest(self.new_w, self.new_h);
                            self.selection = None;
                            self.pending_fit_zoom = true;
                            self.texture_dirty = true;
                        }
                    });
                });
            });
    }

    fn render_right_color_panel(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("px_colors_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // 1. Active Primary / Secondary Colors + Auto Shade Ramp
                theme::card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Color")
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button("⇄ Swap (X)")
                                .on_hover_text("Swap primary and secondary colors (X)")
                                .clicked()
                            {
                                std::mem::swap(&mut self.color, &mut self.secondary_color);
                                self.hex_buf = color_to_hex(self.color);
                            }
                        });
                    });
                    ui.add_space(4.0);

                    // Primary & Secondary pickers
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("L:").size(11.5).color(theme::TEXT_SECONDARY));
                        let prev = self.color;
                        ui.color_edit_button_srgba(&mut self.color);
                        if self.color != prev {
                            self.hex_buf = color_to_hex(self.color);
                            self.record_recent(self.color);
                        }

                        ui.label(egui::RichText::new("R:").size(11.5).color(theme::TEXT_SECONDARY));
                        ui.color_edit_button_srgba(&mut self.secondary_color);

                        if ui
                            .small_button("Transp")
                            .on_hover_text("Set secondary color to transparent")
                            .clicked()
                        {
                            self.secondary_color = Color32::TRANSPARENT;
                        }
                    });

                    // Hex input + Alpha slider
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Hex:").size(11.5).color(theme::TEXT_SECONDARY));
                        let resp = ui.add_sized(
                            [92.0, 20.0],
                            egui::TextEdit::singleline(&mut self.hex_buf).font(egui::TextStyle::Monospace),
                        );
                        if resp.changed() {
                            if let Some(parsed) = parse_hex_color(&self.hex_buf) {
                                self.color = parsed;
                                self.record_recent(parsed);
                            }
                        }
                        if ui
                            .small_button("+ Save")
                            .on_hover_text("Save primary color to Custom Swatches")
                            .clicked()
                        {
                            if !self.custom_swatches.contains(&self.color) {
                                self.custom_swatches.push(self.color);
                            }
                        }
                    });

                    let mut alpha = self.color.a();
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Alpha:").size(11.5).color(theme::TEXT_SECONDARY));
                        if ui.add(egui::Slider::new(&mut alpha, 0..=255)).changed() {
                            self.color = Color32::from_rgba_unmultiplied(
                                self.color.r(),
                                self.color.g(),
                                self.color.b(),
                                alpha,
                            );
                            self.hex_buf = color_to_hex(self.color);
                        }
                    });

                    // Dynamic 7-step Shade Ramp (dark -> primary -> light)
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("Shade Ramp (L: Primary, R: Secondary)")
                            .size(10.5)
                            .color(theme::TEXT_MUTED),
                    );
                    let ramp = generate_shade_ramp(self.color);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        let sw_w = ((ui.available_width() - 18.0) / 7.0).floor().max(18.0);
                        for (i, swatch) in ramp.into_iter().enumerate() {
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(sw_w, 18.0), Sense::click());
                            let stroke = if i == 3 {
                                Stroke::new(1.5_f32, Color32::WHITE)
                            } else {
                                Stroke::new(1.0_f32, theme::BORDER_STRONG)
                            };
                            ui.painter().rect(rect, 3.0, swatch, stroke);
                            if resp.clicked() {
                                self.set_primary(swatch);
                            } else if resp.secondary_clicked() {
                                self.secondary_color = swatch;
                            }
                        }
                    });
                });

                ui.add_space(8.0);

                // 2. Palettes Card
                theme::card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new("Palette")
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        egui::ComboBox::from_id_salt("px_palette_preset")
                            .width((ui.available_width() - 4.0).max(80.0))
                            .selected_text(self.palette_preset.label())
                            .show_ui(ui, |ui| {
                                for &preset in PalettePreset::all() {
                                    ui.selectable_value(
                                        &mut self.palette_preset,
                                        preset,
                                        preset.label(),
                                    );
                                }
                            });
                    });

                    ui.add_space(6.0);

                    let palette_colors: Vec<Color32> = match self.palette_preset {
                        PalettePreset::CanvasColors => self.canvas.extract_unique_colors(64),
                        other => other.colors().to_vec(),
                    };

                    if palette_colors.is_empty() {
                        ui.label(
                            egui::RichText::new("No opaque colors on canvas yet.")
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                    } else {
                        let cols = 8usize;
                        let sw = ((ui.available_width() - (cols as f32 - 1.0) * 3.0) / cols as f32)
                            .floor()
                            .clamp(18.0, 26.0);
                        for row in palette_colors.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 3.0;
                                for &swatch in row {
                                    let (rect, resp) =
                                        ui.allocate_exact_size(Vec2::splat(sw), Sense::click());
                                    let stroke = if self.color == swatch {
                                        Stroke::new(2.0_f32, Color32::WHITE)
                                    } else if self.secondary_color == swatch {
                                        Stroke::new(2.0_f32, theme::WARNING)
                                    } else {
                                        Stroke::new(1.0_f32, theme::BORDER_STRONG)
                                    };
                                    ui.painter().rect(rect, 3.0, swatch, stroke);
                                    if resp.clicked() {
                                        self.set_primary(swatch);
                                    } else if resp.secondary_clicked() {
                                        self.secondary_color = swatch;
                                    }
                                    resp.on_hover_text(color_to_hex(swatch));
                                }
                            });
                            ui.add_space(3.0);
                        }
                    }

                    // Custom swatches
                    if !self.custom_swatches.is_empty() {
                        ui.separator();
                        ui.label(
                            egui::RichText::new("Saved Swatches")
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                        let mut remove_custom = None;
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::splat(3.0);
                            let swatches = self.custom_swatches.clone();
                            for (i, swatch) in swatches.into_iter().enumerate() {
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::splat(20.0), Sense::click());
                                let stroke = if self.color == swatch {
                                    Stroke::new(2.0_f32, Color32::WHITE)
                                } else {
                                    Stroke::new(1.0_f32, theme::BORDER_STRONG)
                                };
                                ui.painter().rect(rect, 3.0, swatch, stroke);
                                if resp.clicked() {
                                    self.set_primary(swatch);
                                } else if resp.secondary_clicked() {
                                    self.secondary_color = swatch;
                                }
                                resp.context_menu(|ui| {
                                    if ui.button("Remove swatch").clicked() {
                                        remove_custom = Some(i);
                                        ui.close_menu();
                                    }
                                });
                            }
                        });
                        if let Some(i) = remove_custom {
                            self.custom_swatches.remove(i);
                        }
                    }

                    // Recent colors
                    if !self.recent_colors.is_empty() {
                        ui.separator();
                        ui.label(
                            egui::RichText::new("Recent Colors")
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                        let recents = self.recent_colors.clone();
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::splat(3.0);
                            for swatch in recents {
                                let (rect, resp) =
                                    ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
                                ui.painter().rect(
                                    rect,
                                    3.0,
                                    swatch,
                                    Stroke::new(1.0_f32, theme::BORDER_STRONG),
                                );
                                if resp.clicked() {
                                    self.set_primary(swatch);
                                } else if resp.secondary_clicked() {
                                    self.secondary_color = swatch;
                                }
                            }
                        });
                    }
                });

                ui.add_space(8.0);

                // 3. Live Sprite Preview Card
                theme::card_frame().show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new("Preview")
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.checkbox(&mut self.preview_tiled, "3×3 Tile");
                        for s in [4.0f32, 2.0, 1.0] {
                            if ui
                                .selectable_label((self.preview_scale - s).abs() < 0.1, format!("{:.0}×", s))
                                .clicked()
                            {
                                self.preview_scale = s;
                            }
                        }
                    });
                    ui.add_space(4.0);

                    let box_w = ui.available_width().max(120.0);
                    let box_h = 128.0;
                    let (rect, _) =
                        ui.allocate_exact_size(Vec2::new(box_w, box_h), Sense::hover());
                    let painter = ui.painter_at(rect);
                    theme::draw_checkerboard(ui.ctx(), &painter, rect, 6.0);
                    painter.rect_stroke(rect, 4.0, Stroke::new(1.0_f32, theme::BORDER_STRONG));

                    if let Some(tex) = &self.texture {
                        let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                        let sw = self.canvas.width as f32 * self.preview_scale;
                        let sh = self.canvas.height as f32 * self.preview_scale;
                        if self.preview_tiled {
                            let start_x = rect.center().x - sw * 1.5;
                            let start_y = rect.center().y - sh * 1.5;
                            for ry in 0..3 {
                                for rx in 0..3 {
                                    let r = Rect::from_min_size(
                                        Pos2::new(start_x + rx as f32 * sw, start_y + ry as f32 * sh),
                                        Vec2::new(sw, sh),
                                    );
                                    painter.image(tex.id(), r, uv, Color32::WHITE);
                                }
                            }
                        } else {
                            let fit_scale = (box_w / sw.max(1.0)).min(box_h / sh.max(1.0)).min(1.0);
                            let draw = Vec2::new(sw * fit_scale, sh * fit_scale);
                            let r = Rect::from_center_size(rect.center(), draw);
                            painter.image(tex.id(), r, uv, Color32::WHITE);
                        }
                    }
                });
            });
    }

    fn render_center_canvas(&mut self, ui: &mut Ui) {
        let avail = ui.available_size();
        let footer_h = 24.0;
        let viewport_h = (avail.y - footer_h - 6.0).max(120.0);

        if self.pending_fit_zoom {
            let max_w = (avail.x - 40.0).max(64.0);
            let max_h = (viewport_h - 40.0).max(64.0);
            let raw = (max_w / self.canvas.width.max(1) as f32)
                .min(max_h / self.canvas.height.max(1) as f32);
            self.zoom = if raw >= 1.0 {
                raw.floor().clamp(1.0, 28.0)
            } else {
                raw.clamp(0.25, 1.0)
            };
            self.pending_fit_zoom = false;
        }

        let mut hovered_cell: Option<(usize, usize)> = None;

        egui::Frame::none()
            .fill(theme::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .rounding(Rounding::same(6.0))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new(avail.x.max(100.0), viewport_h));
                egui::ScrollArea::both()
                    .id_salt("px_canvas_scroll")
                    .max_height(viewport_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let canvas_size = Vec2::new(
                            self.canvas.width as f32 * self.zoom,
                            self.canvas.height as f32 * self.zoom,
                        );
                        let pad_x = ((ui.available_width() - canvas_size.x) * 0.5).max(16.0);
                        let pad_y = ((viewport_h - canvas_size.y) * 0.5).max(16.0);

                        ui.add_space(pad_y);
                        ui.horizontal(|ui| {
                            ui.add_space(pad_x);
                            let (rect, response) =
                                ui.allocate_exact_size(canvas_size, Sense::click_and_drag());

                            // Mouse wheel zoom
                            if response.hovered() {
                                let (scroll_y, ctrl_held, alt_held_hover) = ui.input(|i| {
                                    (
                                        i.smooth_scroll_delta.y,
                                        i.modifiers.ctrl || i.modifiers.mac_cmd,
                                        i.modifiers.alt,
                                    )
                                });
                                if self.tool == PixelTool::Zoom {
                                    ui.ctx().set_cursor_icon(if alt_held_hover {
                                        egui::CursorIcon::ZoomOut
                                    } else {
                                        egui::CursorIcon::ZoomIn
                                    });
                                }
                                let fits = canvas_size.x <= avail.x && canvas_size.y <= viewport_h;
                                if (ctrl_held || fits) && scroll_y.abs() > 1.0 {
                                    if scroll_y > 0.0 {
                                        self.zoom_in_step();
                                    } else {
                                        self.zoom_out_step();
                                    }
                                }
                            }

                            let painter = ui.painter_at(rect);

                            // Background (O(1) GPU-tiled checkerboard)
                            if self.show_checker {
                                theme::draw_checkerboard(
                                    ui.ctx(),
                                    &painter,
                                    rect,
                                    (self.zoom * 0.5).max(6.0),
                                );
                            } else {
                                painter.rect_filled(rect, 0.0, theme::BG_BASE);
                            }

                            // Sprite texture
                            if let Some(tex) = &self.texture {
                                painter.image(
                                    tex.id(),
                                    rect,
                                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            }

                            // Pixel grid (strictly clipped to visible viewport for 60 FPS at high zoom)
                            if self.show_grid && self.zoom >= 5.0 {
                                let visible = rect.intersect(painter.clip_rect());
                                if visible.is_positive() {
                                    let grid_stroke = Stroke::new(
                                        1.0_f32,
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 18),
                                    );
                                    let x_start = ((visible.left() - rect.left()) / self.zoom)
                                        .floor()
                                        .max(0.0)
                                        as usize;
                                    let x_end = ((visible.right() - rect.left()) / self.zoom)
                                        .ceil()
                                        .min(self.canvas.width as f32)
                                        as usize;
                                    let y_start = ((visible.top() - rect.top()) / self.zoom)
                                        .floor()
                                        .max(0.0)
                                        as usize;
                                    let y_end = ((visible.bottom() - rect.top()) / self.zoom)
                                        .ceil()
                                        .min(self.canvas.height as f32)
                                        as usize;
                                    for x in x_start..=x_end {
                                        let px = rect.left() + x as f32 * self.zoom;
                                        painter.line_segment(
                                            [
                                                Pos2::new(px, visible.top()),
                                                Pos2::new(px, visible.bottom()),
                                            ],
                                            grid_stroke,
                                        );
                                    }
                                    for y in y_start..=y_end {
                                        let py = rect.top() + y as f32 * self.zoom;
                                        painter.line_segment(
                                            [
                                                Pos2::new(visible.left(), py),
                                                Pos2::new(visible.right(), py),
                                            ],
                                            grid_stroke,
                                        );
                                    }
                                }
                            }

                            // Symmetry guides
                            if self.mirror_x {
                                let mx = rect.center().x;
                                painter.line_segment(
                                    [Pos2::new(mx, rect.top()), Pos2::new(mx, rect.bottom())],
                                    Stroke::new(
                                        1.2_f32,
                                        Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 150),
                                    ),
                                );
                            }
                            if self.mirror_y {
                                let my = rect.center().y;
                                painter.line_segment(
                                    [Pos2::new(rect.left(), my), Pos2::new(rect.right(), my)],
                                    Stroke::new(
                                        1.2_f32,
                                        Color32::from_rgba_unmultiplied(0xA8, 0x55, 0xF7, 150),
                                    ),
                                );
                            }

                            painter.rect_stroke(
                                rect,
                                0.0,
                                Stroke::new(1.0_f32, theme::BORDER_STRONG),
                            );

                            // Selection outline
                            if let Some(sel) = self.selection {
                                let ox = if self.moving_selection {
                                    self.move_delta.0 as f32 * self.zoom
                                } else {
                                    0.0
                                };
                                let oy = if self.moving_selection {
                                    self.move_delta.1 as f32 * self.zoom
                                } else {
                                    0.0
                                };
                                let sel_rect = Rect::from_min_size(
                                    Pos2::new(
                                        rect.left() + sel.x as f32 * self.zoom + ox,
                                        rect.top() + sel.y as f32 * self.zoom + oy,
                                    ),
                                    Vec2::new(sel.w as f32 * self.zoom, sel.h as f32 * self.zoom),
                                );
                                painter.rect_filled(
                                    sel_rect,
                                    0.0,
                                    Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 28),
                                );
                                painter.rect_stroke(
                                    sel_rect,
                                    0.0,
                                    Stroke::new(1.5_f32, theme::INFO),
                                );
                            }

                            // Hover brush footprint preview
                            if let Some(pos) = response.hover_pos() {
                                if rect.contains(pos) {
                                    let rel = pos - rect.min;
                                    let hx = (rel.x / self.zoom).floor() as isize;
                                    let hy = (rel.y / self.zoom).floor() as isize;
                                    if hx >= 0
                                        && hy >= 0
                                        && (hx as usize) < self.canvas.width
                                        && (hy as usize) < self.canvas.height
                                    {
                                        hovered_cell = Some((hx as usize, hy as usize));
                                        if self.tool != PixelTool::Zoom {
                                            let is_brush_tool = matches!(
                                                self.tool,
                                                PixelTool::Pencil
                                                    | PixelTool::Eraser
                                                    | PixelTool::Dither
                                                    | PixelTool::Shade
                                            );
                                            let sz = if is_brush_tool { self.brush_size } else { 1 };
                                            let start = -(sz as isize / 2);
                                            let box_rect = Rect::from_min_size(
                                                Pos2::new(
                                                    rect.left() + (hx + start) as f32 * self.zoom,
                                                    rect.top() + (hy + start) as f32 * self.zoom,
                                                ),
                                                Vec2::splat(sz as f32 * self.zoom),
                                            );
                                            let preview_stroke = Stroke::new(
                                                1.0_f32,
                                                Color32::from_rgba_unmultiplied(255, 255, 255, 160),
                                            );
                                            if is_brush_tool
                                                && self.brush_shape == BrushShape::Round
                                                && sz >= 3
                                            {
                                                painter.circle_stroke(
                                                    box_rect.center(),
                                                    box_rect.width() * 0.5,
                                                    preview_stroke,
                                                );
                                            } else {
                                                painter.rect_stroke(box_rect, 0.0, preview_stroke);
                                            }
                                        }
                                    }
                                }
                            }

                            // Pointer coordinate helper
                            let pointer_cell = response.interact_pointer_pos().and_then(|pos| {
                                let rel = pos - rect.min;
                                let cx = (rel.x / self.zoom).floor() as isize;
                                let cy = (rel.y / self.zoom).floor() as isize;
                                if cx >= 0
                                    && cy >= 0
                                    && (cx as usize) < self.canvas.width
                                    && (cy as usize) < self.canvas.height
                                {
                                    Some((cx as usize, cy as usize))
                                } else {
                                    None
                                }
                            });

                            let alt_held = ui.input(|i| i.modifiers.alt);
                            let secondary_down = ui.input(|i| i.pointer.secondary_down())
                                || response.secondary_clicked();

                            let primary_rgba = self.color.to_array();
                            let secondary_rgba = self.secondary_color.to_array();

                            // Press / Click start
                            if response.drag_started()
                                || response.clicked()
                                || response.secondary_clicked()
                            {
                                self.stroke_using_secondary = secondary_down;
                                let active_rgba = if self.stroke_using_secondary {
                                    secondary_rgba
                                } else {
                                    primary_rgba
                                };

                                if self.tool == PixelTool::Zoom {
                                    if response.clicked() || response.secondary_clicked() {
                                        if secondary_down || alt_held {
                                            self.zoom_out_step();
                                        } else {
                                            self.zoom_in_step();
                                        }
                                    }
                                } else if let Some((cx, cy)) = pointer_cell {
                                    if alt_held || self.tool == PixelTool::Eyedropper {
                                        let p = self.canvas.get_pixel(cx, cy);
                                        let picked =
                                            Color32::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]);
                                        if secondary_down {
                                            self.secondary_color = picked;
                                        } else {
                                            self.set_primary(picked);
                                        }
                                    } else {
                                        match self.tool {
                                            PixelTool::Pencil => {
                                                self.canvas.push_undo();
                                                self.stroke_started = true;
                                                self.last_stroke_pos = Some((cx as isize, cy as isize));
                                                self.canvas.paint_brush(
                                                    cx as isize,
                                                    cy as isize,
                                                    self.brush_size,
                                                    self.brush_shape,
                                                    active_rgba,
                                                    self.mirror_x,
                                                    self.mirror_y,
                                                );
                                                if !self.stroke_using_secondary {
                                                    self.record_recent(self.color);
                                                }
                                                self.texture_dirty = true;
                                            }
                                            PixelTool::Eraser => {
                                                self.canvas.push_undo();
                                                self.stroke_started = true;
                                                self.last_stroke_pos = Some((cx as isize, cy as isize));
                                                self.canvas.paint_brush(
                                                    cx as isize,
                                                    cy as isize,
                                                    self.brush_size,
                                                    self.brush_shape,
                                                    [0, 0, 0, 0],
                                                    self.mirror_x,
                                                    self.mirror_y,
                                                );
                                                self.texture_dirty = true;
                                            }
                                            PixelTool::Dither => {
                                                self.canvas.push_undo();
                                                self.stroke_started = true;
                                                self.last_stroke_pos = Some((cx as isize, cy as isize));
                                                self.canvas.paint_dither_brush(
                                                    cx as isize,
                                                    cy as isize,
                                                    self.brush_size,
                                                    self.brush_shape,
                                                    primary_rgba,
                                                    secondary_rgba,
                                                    self.mirror_x,
                                                    self.mirror_y,
                                                );
                                                self.texture_dirty = true;
                                            }
                                            PixelTool::Shade => {
                                                self.canvas.push_undo();
                                                self.stroke_started = true;
                                                self.shade_visited.clear();
                                                self.last_stroke_pos = Some((cx as isize, cy as isize));
                                                self.canvas.paint_shade_brush(
                                                    cx as isize,
                                                    cy as isize,
                                                    self.brush_size,
                                                    self.brush_shape,
                                                    !self.stroke_using_secondary,
                                                    &mut self.shade_visited,
                                                    self.mirror_x,
                                                    self.mirror_y,
                                                );
                                                self.texture_dirty = true;
                                            }
                                            PixelTool::FloodFill => {
                                                self.canvas.push_undo();
                                                self.canvas.flood_fill(cx, cy, active_rgba);
                                                self.texture_dirty = true;
                                            }
                                            PixelTool::ColorReplace => {
                                                let target = self.canvas.get_pixel(cx, cy);
                                                if target != active_rgba {
                                                    self.canvas.push_undo();
                                                    let n = self.canvas.replace_color(target, active_rgba);
                                                    self.status_msg = format!("Replaced {n} pixel(s)");
                                                    self.texture_dirty = true;
                                                }
                                            }
                                            PixelTool::Line
                                            | PixelTool::Rect
                                            | PixelTool::FilledRect
                                            | PixelTool::Ellipse
                                            | PixelTool::FilledEllipse => {
                                                self.drag_start = Some((cx, cy));
                                            }
                                            PixelTool::Select => {
                                                if let Some(sel) = self.selection {
                                                    if sel.contains(cx, cy) {
                                                        self.moving_selection = true;
                                                        self.move_anchor = Some((cx, cy));
                                                        self.move_delta = (0, 0);
                                                    } else {
                                                        self.moving_selection = false;
                                                        self.drag_start = Some((cx, cy));
                                                        self.selection =
                                                            Some(PixelSelection::from_corners(
                                                                cx, cy, cx, cy,
                                                            ));
                                                    }
                                                } else {
                                                    self.drag_start = Some((cx, cy));
                                                    self.selection =
                                                        Some(PixelSelection::from_corners(
                                                            cx, cy, cx, cy,
                                                        ));
                                                }
                                            }
                                            PixelTool::Eyedropper | PixelTool::Zoom => {}
                                        }
                                    }
                                }
                            }

                            // Active drag
                            if response.dragged() && !alt_held {
                                let active_rgba = if self.stroke_using_secondary {
                                    secondary_rgba
                                } else {
                                    primary_rgba
                                };
                                let preview_col = if self.stroke_using_secondary {
                                    self.secondary_color
                                } else {
                                    self.color
                                };
                                if let Some((cx, cy)) = pointer_cell {
                                    match self.tool {
                                        PixelTool::Pencil => {
                                            if !self.stroke_started {
                                                self.canvas.push_undo();
                                                self.stroke_started = true;
                                            }
                                            let (px0, py0) = self
                                                .last_stroke_pos
                                                .unwrap_or((cx as isize, cy as isize));
                                            self.canvas.draw_brush_line(
                                                px0,
                                                py0,
                                                cx as isize,
                                                cy as isize,
                                                self.brush_size,
                                                self.brush_shape,
                                                active_rgba,
                                                self.mirror_x,
                                                self.mirror_y,
                                            );
                                            self.last_stroke_pos = Some((cx as isize, cy as isize));
                                            self.texture_dirty = true;
                                        }
                                        PixelTool::Eraser => {
                                            if !self.stroke_started {
                                                self.canvas.push_undo();
                                                self.stroke_started = true;
                                            }
                                            let (px0, py0) = self
                                                .last_stroke_pos
                                                .unwrap_or((cx as isize, cy as isize));
                                            self.canvas.draw_brush_line(
                                                px0,
                                                py0,
                                                cx as isize,
                                                cy as isize,
                                                self.brush_size,
                                                self.brush_shape,
                                                [0, 0, 0, 0],
                                                self.mirror_x,
                                                self.mirror_y,
                                            );
                                            self.last_stroke_pos = Some((cx as isize, cy as isize));
                                            self.texture_dirty = true;
                                        }
                                        PixelTool::Dither => {
                                            if !self.stroke_started {
                                                self.canvas.push_undo();
                                                self.stroke_started = true;
                                            }
                                            let (px0, py0) = self
                                                .last_stroke_pos
                                                .unwrap_or((cx as isize, cy as isize));
                                            for (x, y) in bresenham_points(
                                                px0,
                                                py0,
                                                cx as isize,
                                                cy as isize,
                                            ) {
                                                self.canvas.paint_dither_brush(
                                                    x,
                                                    y,
                                                    self.brush_size,
                                                    self.brush_shape,
                                                    primary_rgba,
                                                    secondary_rgba,
                                                    self.mirror_x,
                                                    self.mirror_y,
                                                );
                                            }
                                            self.last_stroke_pos = Some((cx as isize, cy as isize));
                                            self.texture_dirty = true;
                                        }
                                        PixelTool::Shade => {
                                            if !self.stroke_started {
                                                self.canvas.push_undo();
                                                self.stroke_started = true;
                                                self.shade_visited.clear();
                                            }
                                            let (px0, py0) = self
                                                .last_stroke_pos
                                                .unwrap_or((cx as isize, cy as isize));
                                            for (x, y) in bresenham_points(
                                                px0,
                                                py0,
                                                cx as isize,
                                                cy as isize,
                                            ) {
                                                self.canvas.paint_shade_brush(
                                                    x,
                                                    y,
                                                    self.brush_size,
                                                    self.brush_shape,
                                                    !self.stroke_using_secondary,
                                                    &mut self.shade_visited,
                                                    self.mirror_x,
                                                    self.mirror_y,
                                                );
                                            }
                                            self.last_stroke_pos = Some((cx as isize, cy as isize));
                                            self.texture_dirty = true;
                                        }
                                        PixelTool::Line
                                        | PixelTool::Rect
                                        | PixelTool::FilledRect
                                        | PixelTool::Ellipse
                                        | PixelTool::FilledEllipse => {
                                            if let Some((sx, sy)) = self.drag_start {
                                                let p0 = Pos2::new(
                                                    rect.left() + (sx as f32 + 0.5) * self.zoom,
                                                    rect.top() + (sy as f32 + 0.5) * self.zoom,
                                                );
                                                let p1 = Pos2::new(
                                                    rect.left() + (cx as f32 + 0.5) * self.zoom,
                                                    rect.top() + (cy as f32 + 0.5) * self.zoom,
                                                );
                                                let r = Rect::from_two_pos(p0, p1);
                                                match self.tool {
                                                    PixelTool::Line => {
                                                        painter.line_segment(
                                                            [p0, p1],
                                                            Stroke::new(2.0_f32, preview_col),
                                                        );
                                                    }
                                                    PixelTool::Rect | PixelTool::FilledRect => {
                                                        painter.rect_stroke(
                                                            r,
                                                            0.0,
                                                            Stroke::new(2.0_f32, preview_col),
                                                        );
                                                    }
                                                    PixelTool::Ellipse
                                                    | PixelTool::FilledEllipse => {
                                                        let rad = r.size().min_elem() * 0.5;
                                                        painter.rect_stroke(
                                                            r,
                                                            Rounding::same(rad),
                                                            Stroke::new(2.0_f32, preview_col),
                                                        );
                                                    }
                                                    _ => {}
                                                }
                                            }
                                        }
                                        PixelTool::Select => {
                                            if self.moving_selection {
                                                if let Some((ax, ay)) = self.move_anchor {
                                                    self.move_delta = (
                                                        cx as isize - ax as isize,
                                                        cy as isize - ay as isize,
                                                    );
                                                }
                                            } else if let Some((sx, sy)) = self.drag_start {
                                                self.selection = Some(
                                                    PixelSelection::from_corners(sx, sy, cx, cy),
                                                );
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                            }

                            // Release
                            if response.drag_stopped() {
                                self.stroke_started = false;
                                self.last_stroke_pos = None;
                                self.shade_visited.clear();

                                if self.moving_selection {
                                    self.moving_selection = false;
                                    self.move_anchor = None;
                                    let (dx, dy) = self.move_delta;
                                    self.move_delta = (0, 0);
                                    if (dx != 0 || dy != 0) && self.selection.is_some() {
                                        if let Some(sel) = self.selection {
                                            self.selection =
                                                Some(self.canvas.move_selection(sel, dx, dy));
                                            self.texture_dirty = true;
                                        }
                                    }
                                } else if let (Some((sx, sy)), Some((cx, cy))) =
                                    (self.drag_start.take(), pointer_cell)
                                {
                                    let active_rgba = if self.stroke_using_secondary {
                                        secondary_rgba
                                    } else {
                                        primary_rgba
                                    };
                                    match self.tool {
                                        PixelTool::Line => {
                                            self.canvas.push_undo();
                                            self.canvas.draw_brush_line(
                                                sx as isize,
                                                sy as isize,
                                                cx as isize,
                                                cy as isize,
                                                self.brush_size,
                                                self.brush_shape,
                                                active_rgba,
                                                self.mirror_x,
                                                self.mirror_y,
                                            );
                                            self.texture_dirty = true;
                                        }
                                        PixelTool::Rect => {
                                            self.canvas.push_undo();
                                            self.canvas.draw_rect_ex(
                                                sx,
                                                sy,
                                                cx,
                                                cy,
                                                active_rgba,
                                                false,
                                                self.mirror_x,
                                                self.mirror_y,
                                            );
                                            self.texture_dirty = true;
                                        }
                                        PixelTool::FilledRect => {
                                            self.canvas.push_undo();
                                            self.canvas.draw_rect_ex(
                                                sx,
                                                sy,
                                                cx,
                                                cy,
                                                active_rgba,
                                                true,
                                                self.mirror_x,
                                                self.mirror_y,
                                            );
                                            self.texture_dirty = true;
                                        }
                                        PixelTool::Ellipse => {
                                            self.canvas.push_undo();
                                            self.canvas.draw_ellipse(
                                                sx,
                                                sy,
                                                cx,
                                                cy,
                                                active_rgba,
                                                false,
                                                self.mirror_x,
                                                self.mirror_y,
                                            );
                                            self.texture_dirty = true;
                                        }
                                        PixelTool::FilledEllipse => {
                                            self.canvas.push_undo();
                                            self.canvas.draw_ellipse(
                                                sx,
                                                sy,
                                                cx,
                                                cy,
                                                active_rgba,
                                                true,
                                                self.mirror_x,
                                                self.mirror_y,
                                            );
                                            self.texture_dirty = true;
                                        }
                                        PixelTool::Select => {
                                            self.selection = Some(PixelSelection::from_corners(
                                                sx, sy, cx, cy,
                                            ));
                                        }
                                        _ => {}
                                    }
                                }
                            }

                            ui.add_space(pad_x);
                        });
                        ui.add_space(pad_y);
                    });
            });

        // Footer bar
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let cursor_info = match hovered_cell {
                Some((hx, hy)) => {
                    let px = self.canvas.get_pixel(hx, hy);
                    let c = Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]);
                    format!("({}, {})  {}", hx, hy, color_to_hex(c))
                }
                None => "Cursor: —".to_string(),
            };
            ui.label(
                egui::RichText::new(cursor_info)
                    .monospace()
                    .size(11.0)
                    .color(theme::TEXT_SECONDARY),
            );
            ui.separator();
            ui.label(
                egui::RichText::new(
                    "L-Click: Primary  •  R-Click: Secondary  •  Alt+Click: Picker  •  [ / ]: Brush Size",
                )
                .size(11.0)
                .color(theme::TEXT_MUTED),
            );
        });
    }
}

fn bresenham_points(mut x0: isize, mut y0: isize, x1: isize, y1: isize) -> Vec<(isize, isize)> {
    let mut pts = Vec::new();
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;

    loop {
        pts.push((x0, y0));
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
    }
    pts
}

fn adjust_brightness(rgba: [u8; 4], factor: f32) -> [u8; 4] {
    let adjust = |v: u8| -> u8 {
        if factor > 1.0 {
            let f = v as f32;
            let boost = f * factor + (factor - 1.0) * 32.0;
            boost.round().clamp(0.0, 255.0) as u8
        } else {
            (v as f32 * factor).round().clamp(0.0, 255.0) as u8
        }
    };
    [adjust(rgba[0]), adjust(rgba[1]), adjust(rgba[2]), rgba[3]]
}

pub fn generate_shade_ramp(base: Color32) -> [Color32; 7] {
    let rgba = base.to_array();
    let factors = [0.42f32, 0.62, 0.80, 1.0, 1.18, 1.38, 1.62];
    let mut out = [base; 7];
    for (i, f) in factors.into_iter().enumerate() {
        let c = if (f - 1.0).abs() < 0.01 {
            rgba
        } else {
            adjust_brightness(rgba, f)
        };
        out[i] = Color32::from_rgba_unmultiplied(c[0], c[1], c[2], rgba[3].max(1));
    }
    out
}

pub fn color_to_hex(c: Color32) -> String {
    if c.a() == 255 {
        format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b())
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", c.r(), c.g(), c.b(), c.a())
    }
}

pub fn parse_hex_color(raw: &str) -> Option<Color32> {
    let hex = raw.trim().trim_start_matches('#');
    match hex.len() {
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Color32::from_rgba_unmultiplied(r, g, b, 255))
        }
        8 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(Color32::from_rgba_unmultiplied(r, g, b, a))
        }
        _ => None,
    }
}

fn draw_tool_icon_button(
    ui: &mut Ui,
    tool: PixelTool,
    selected: bool,
    size: Vec2,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let bg = if selected {
        theme::ACCENT
    } else if resp.hovered() {
        theme::BG_HOVER
    } else {
        theme::BG_PANEL
    };
    let border = if selected {
        Stroke::new(1.2_f32, theme::ACCENT_HOVER)
    } else if resp.hovered() {
        Stroke::new(1.0_f32, theme::BORDER_STRONG)
    } else {
        Stroke::new(1.0_f32, theme::BORDER)
    };
    let fg = if selected {
        Color32::WHITE
    } else if resp.hovered() {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };
    let painter = ui.painter();
    painter.rect(rect, 5.0, bg, border);
    draw_tool_icon(painter, rect.center(), (size.x.min(size.y) * 0.56).min(18.0), tool, fg);
    resp.on_hover_text(tool.tooltip())
}

fn draw_brush_shape_button(ui: &mut Ui, shape: BrushShape, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let bg = if selected {
        theme::ACCENT
    } else if resp.hovered() {
        theme::BG_HOVER
    } else {
        theme::BG_PANEL
    };
    let border = if selected {
        Stroke::new(1.2_f32, theme::ACCENT_HOVER)
    } else {
        Stroke::new(1.0_f32, theme::BORDER)
    };
    let fg = if selected {
        Color32::WHITE
    } else {
        theme::TEXT_PRIMARY
    };
    let painter = ui.painter();
    painter.rect(rect, 4.0, bg, border);
    match shape {
        BrushShape::Square => {
            painter.rect_filled(Rect::from_center_size(rect.center(), Vec2::splat(10.0)), 1.0, fg);
        }
        BrushShape::Round => {
            painter.circle_filled(rect.center(), 5.5, fg);
        }
    }
    let tip = match shape {
        BrushShape::Square => "Flat / Square Brush",
        BrushShape::Round => "Round Brush",
    };
    resp.on_hover_text(tip)
}

fn draw_tool_icon(painter: &egui::Painter, c: Pos2, sz: f32, tool: PixelTool, col: Color32) {
    let r = sz * 0.5;
    let st = Stroke::new(1.6_f32, col);
    let thin = Stroke::new(1.2_f32, col);
    match tool {
        PixelTool::Pencil => {
            // Diagonal pencil body + tip
            let p_tip = Pos2::new(c.x - r * 0.85, c.y + r * 0.85);
            let p_b1 = Pos2::new(c.x - r * 0.35, c.y + r * 0.75);
            let p_b2 = Pos2::new(c.x - r * 0.75, c.y + r * 0.35);
            let p_t1 = Pos2::new(c.x + r * 0.80, c.y - r * 0.40);
            let p_t2 = Pos2::new(c.x + r * 0.40, c.y - r * 0.80);
            painter.add(egui::Shape::convex_polygon(
                vec![p_b2, p_t2, p_t1, p_b1],
                Color32::TRANSPARENT,
                st,
            ));
            painter.add(egui::Shape::convex_polygon(
                vec![p_tip, p_b1, p_b2],
                col,
                Stroke::NONE,
            ));
        }
        PixelTool::Eraser => {
            let p1 = Pos2::new(c.x - r * 0.80, c.y + r * 0.25);
            let p2 = Pos2::new(c.x + r * 0.15, c.y - r * 0.70);
            let p3 = Pos2::new(c.x + r * 0.85, c.y);
            let p4 = Pos2::new(c.x - r * 0.10, c.y + r * 0.80);
            painter.add(egui::Shape::convex_polygon(
                vec![p1, p2, p3, p4],
                Color32::TRANSPARENT,
                st,
            ));
            painter.line_segment(
                [Pos2::new(c.x - r * 0.35, c.y - r * 0.20), Pos2::new(c.x + r * 0.35, c.y + r * 0.40)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(c.x - r * 0.10, c.y + r * 0.80), Pos2::new(c.x + r * 0.85, c.y + r * 0.80)],
                thin,
            );
        }
        PixelTool::FloodFill => {
            // Tilted bucket + paint drop
            let b1 = Pos2::new(c.x - r * 0.80, c.y + r * 0.05);
            let b2 = Pos2::new(c.x - r * 0.10, c.y - r * 0.70);
            let b3 = Pos2::new(c.x + r * 0.55, c.y - r * 0.05);
            let b4 = Pos2::new(c.x - r * 0.15, c.y + r * 0.70);
            painter.add(egui::Shape::convex_polygon(
                vec![b1, b2, b3, b4],
                Color32::TRANSPARENT,
                st,
            ));
            painter.circle_filled(Pos2::new(c.x + r * 0.72, c.y + r * 0.52), r * 0.26, col);
        }
        PixelTool::ColorReplace => {
            let r1 = Rect::from_min_size(
                Pos2::new(c.x - r * 0.85, c.y - r * 0.85),
                Vec2::splat(r * 0.95),
            );
            let r2 = Rect::from_min_size(
                Pos2::new(c.x - r * 0.10, c.y - r * 0.10),
                Vec2::splat(r * 0.95),
            );
            painter.rect_stroke(r1, 1.5, thin);
            painter.rect_filled(r2, 1.5, col);
        }
        PixelTool::Line => {
            let a = Pos2::new(c.x - r * 0.75, c.y + r * 0.75);
            let b = Pos2::new(c.x + r * 0.75, c.y - r * 0.75);
            painter.line_segment([a, b], st);
            painter.circle_filled(a, 2.0, col);
            painter.circle_filled(b, 2.0, col);
        }
        PixelTool::Rect => {
            let box_r = Rect::from_center_size(c, Vec2::new(sz * 0.82, sz * 0.66));
            painter.rect_stroke(box_r, 1.0, st);
        }
        PixelTool::FilledRect => {
            let box_r = Rect::from_center_size(c, Vec2::new(sz * 0.82, sz * 0.66));
            painter.rect_filled(box_r, 1.5, col);
        }
        PixelTool::Ellipse => {
            painter.circle_stroke(c, r * 0.78, st);
        }
        PixelTool::FilledEllipse => {
            painter.circle_filled(c, r * 0.78, col);
        }
        PixelTool::Dither => {
            let cell = (sz * 0.28).max(3.0);
            let start_x = c.x - cell * 1.5;
            let start_y = c.y - cell * 1.5;
            for row in 0..3 {
                for col_i in 0..3 {
                    if (row + col_i) % 2 == 0 {
                        let sq = Rect::from_min_size(
                            Pos2::new(start_x + col_i as f32 * cell, start_y + row as f32 * cell),
                            Vec2::splat(cell),
                        );
                        painter.rect_filled(sq, 0.0, col);
                    }
                }
            }
        }
        PixelTool::Shade => {
            painter.circle_stroke(c, r * 0.78, st);
            // Right half filled to indicate light/dark contrast
            let mut pts = Vec::with_capacity(9);
            for i in 0..=8 {
                let ang = -std::f32::consts::FRAC_PI_2
                    + (i as f32 / 8.0) * std::f32::consts::PI;
                pts.push(Pos2::new(
                    c.x + ang.cos() * r * 0.74,
                    c.y + ang.sin() * r * 0.74,
                ));
            }
            painter.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
        }
        PixelTool::Eyedropper => {
            let tip = Pos2::new(c.x - r * 0.80, c.y + r * 0.80);
            let mid = Pos2::new(c.x + r * 0.25, c.y - r * 0.25);
            let bulb = Pos2::new(c.x + r * 0.60, c.y - r * 0.60);
            painter.line_segment([tip, mid], st);
            painter.circle_filled(bulb, r * 0.34, col);
            painter.line_segment(
                [Pos2::new(c.x - r * 0.05, c.y - r * 0.45), Pos2::new(c.x + r * 0.45, c.y + r * 0.05)],
                st,
            );
        }
        PixelTool::Select => {
            let box_r = Rect::from_center_size(c, Vec2::splat(sz * 0.78));
            let d = sz * 0.22;
            // Dashed corner brackets
            let corners = [
                (box_r.left_top(), Vec2::new(d, 0.0), Vec2::new(0.0, d)),
                (box_r.right_top(), Vec2::new(-d, 0.0), Vec2::new(0.0, d)),
                (box_r.left_bottom(), Vec2::new(d, 0.0), Vec2::new(0.0, -d)),
                (box_r.right_bottom(), Vec2::new(-d, 0.0), Vec2::new(0.0, -d)),
            ];
            for (pt, dx, dy) in corners {
                painter.line_segment([pt, pt + dx], st);
                painter.line_segment([pt, pt + dy], st);
            }
        }
        PixelTool::Zoom => {
            let lens = Pos2::new(c.x - r * 0.18, c.y - r * 0.18);
            let lr = r * 0.56;
            painter.circle_stroke(lens, lr, st);
            let h_start = Pos2::new(lens.x + lr * 0.72, lens.y + lr * 0.72);
            let h_end = Pos2::new(c.x + r * 0.85, c.y + r * 0.85);
            painter.line_segment([h_start, h_end], Stroke::new(2.2_f32, col));
            // Small '+' inside lens
            let p = lr * 0.45;
            painter.line_segment([Pos2::new(lens.x - p, lens.y), Pos2::new(lens.x + p, lens.y)], thin);
            painter.line_segment([Pos2::new(lens.x, lens.y - p), Pos2::new(lens.x, lens.y + p)], thin);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pixel_flood_fill_and_undo_redo() {
        let mut canvas = PixelCanvas::new(8, 8);
        let red = [255, 0, 0, 255];
        let blue = [0, 0, 255, 255];

        // Draw a 4x4 box border from (1,1) to (4,4)
        canvas.push_undo();
        canvas.draw_rect_ex(1, 1, 4, 4, red, false, false, false);
        assert_eq!(canvas.get_pixel(1, 1), red);
        assert_eq!(canvas.get_pixel(2, 2), [0, 0, 0, 0]);

        // Flood fill interior at (2, 2)
        canvas.push_undo();
        canvas.flood_fill(2, 2, blue);
        assert_eq!(canvas.get_pixel(2, 2), blue);
        assert_eq!(canvas.get_pixel(3, 3), blue);
        // Outside remains transparent
        assert_eq!(canvas.get_pixel(0, 0), [0, 0, 0, 0]);

        // Undo flood fill
        assert!(canvas.undo());
        assert_eq!(canvas.get_pixel(2, 2), [0, 0, 0, 0]);
        assert_eq!(canvas.get_pixel(1, 1), red);

        // Redo flood fill
        assert!(canvas.redo());
        assert_eq!(canvas.get_pixel(2, 2), blue);
    }

    #[test]
    fn test_symmetry_replace_flip_rotate_and_shift() {
        let mut canvas = PixelCanvas::new(8, 8);
        let green = [0, 255, 0, 255];
        let yellow = [255, 255, 0, 255];

        // Plot with horizontal symmetry
        canvas.plot_with_symmetry(1, 2, green, true, false);
        assert_eq!(canvas.get_pixel(1, 2), green);
        assert_eq!(canvas.get_pixel(6, 2), green);

        // Global color replace
        let replaced = canvas.replace_color(green, yellow);
        assert_eq!(replaced, 2);
        assert_eq!(canvas.get_pixel(1, 2), yellow);
        assert_eq!(canvas.get_pixel(6, 2), yellow);

        // Shift right by 1 with wrap
        canvas.shift(1, 0, true);
        assert_eq!(canvas.get_pixel(2, 2), yellow);
        assert_eq!(canvas.get_pixel(7, 2), yellow);

        // Rotate 90 CW and undo restores dimensions/pixels
        canvas.rotate_90_cw();
        assert_eq!(canvas.get_pixel(5, 2), yellow);
        assert!(canvas.undo());
        assert_eq!(canvas.get_pixel(2, 2), yellow);
    }

    #[test]
    fn test_selection_move_crop_and_hex_parsing() {
        let mut canvas = PixelCanvas::new(8, 8);
        let cyan = [0, 200, 255, 255];
        canvas.set_pixel(1, 1, cyan);
        let sel = PixelSelection::from_corners(1, 1, 2, 2);
        let moved = canvas.move_selection(sel, 2, 1);
        assert_eq!(moved.x, 3);
        assert_eq!(moved.y, 2);
        assert_eq!(canvas.get_pixel(1, 1), [0, 0, 0, 0]);
        assert_eq!(canvas.get_pixel(3, 2), cyan);

        canvas.crop_to_selection(moved);
        assert_eq!((canvas.width, canvas.height), (2, 2));
        assert_eq!(canvas.get_pixel(0, 0), cyan);

        assert_eq!(
            parse_hex_color("#6366F1"),
            Some(Color32::from_rgba_unmultiplied(0x63, 0x66, 0xF1, 255))
        );
        assert_eq!(color_to_hex(Color32::from_rgba_unmultiplied(0x63, 0x66, 0xF1, 255)), "#6366F1");
        assert!(PalettePreset::Divyr32.colors().len() == 32);
        assert!(PalettePreset::Endesga32.colors().len() == 32);
    }

    #[test]
    fn test_pixel_art_side_panes_keep_resized_width_across_frames() {
        let mut editor = PixelArtEditor::new_blank(16, 16, None);
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        let run_frame = |ed: &mut PixelArtEditor, events: Vec<egui::Event>| {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1200.0, 700.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, |ui| {
                        let _ = ed.ui(ui);
                    });
            });
        };

        run_frame(&mut editor, vec![]);
        run_frame(&mut editor, vec![]);
        assert!((editor.left_panel_width - 204.0).abs() < 1.0);
        assert!((editor.right_panel_width - 248.0).abs() < 1.0);

        // Drag left splitter from x=206.5 -> x=180.0
        let left_start = Pos2::new(206.5, 350.0);
        let left_end = Pos2::new(180.0, 350.0);
        run_frame(
            &mut editor,
            vec![
                egui::Event::PointerMoved(left_start),
                egui::Event::PointerButton {
                    pos: left_start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        run_frame(&mut editor, vec![egui::Event::PointerMoved(left_end)]);
        run_frame(
            &mut editor,
            vec![
                egui::Event::PointerMoved(left_end),
                egui::Event::PointerButton {
                    pos: left_end,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );

        // Drag right splitter from x=(1200-248-2.5)=949.5 -> x=980.0 (width 220.0)
        let right_start = Pos2::new(949.5, 350.0);
        let right_end = Pos2::new(980.0, 350.0);
        run_frame(
            &mut editor,
            vec![
                egui::Event::PointerMoved(right_start),
                egui::Event::PointerButton {
                    pos: right_start,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        run_frame(&mut editor, vec![egui::Event::PointerMoved(right_end)]);
        run_frame(
            &mut editor,
            vec![
                egui::Event::PointerMoved(right_end),
                egui::Event::PointerButton {
                    pos: right_end,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );

        for _ in 0..25 {
            run_frame(&mut editor, vec![]);
        }

        assert!(
            (editor.left_panel_width - 180.0).abs() <= 1.0,
            "left_panel_width drifted to {}",
            editor.left_panel_width
        );
        assert!(
            (editor.right_panel_width - 220.0).abs() <= 1.0,
            "right_panel_width drifted to {}",
            editor.right_panel_width
        );
    }

    #[test]
    fn test_zoom_steps_and_round_vs_square_brush() {
        let mut ed = PixelArtEditor::new_blank(16, 16, None);
        ed.zoom = 1.0;
        ed.zoom_in_step();
        assert_eq!(ed.zoom, 2.0);
        ed.zoom_out_step();
        assert_eq!(ed.zoom, 1.0);
        ed.zoom_out_step();
        assert_eq!(ed.zoom, 0.5);

        // Round vs Square 5x5 brush differs at corners
        let mut sq = PixelCanvas::new(11, 11);
        sq.paint_brush(5, 5, 5, BrushShape::Square, [255, 0, 0, 255], false, false);
        assert_eq!(sq.get_pixel(3, 3), [255, 0, 0, 255]);

        let mut rd = PixelCanvas::new(11, 11);
        rd.paint_brush(5, 5, 5, BrushShape::Round, [255, 0, 0, 255], false, false);
        assert_eq!(rd.get_pixel(5, 5), [255, 0, 0, 255]);
        assert_eq!(rd.get_pixel(3, 3), [0, 0, 0, 0]);
    }
}
