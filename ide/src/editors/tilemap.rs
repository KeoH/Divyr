use std::collections::HashMap;
use std::path::{Path, PathBuf};

use egui::{Color32, ColorImage, Pos2, Rect, Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2};
use serde::{Deserialize, Serialize};

use crate::editors::fpg::FpgAtlas;
use crate::theme;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TilemapLayer {
    pub name: String,
    #[serde(default = "default_parallax")]
    pub parallax_x: f32,
    #[serde(default = "default_parallax")]
    pub parallax_y: f32,
    #[serde(default)]
    pub solid: bool,
    pub tiles: Vec<Vec<u32>>,
}

fn default_parallax() -> f32 {
    1.0
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TilemapData {
    #[serde(default = "default_version")]
    pub version: String,
    pub width: usize,
    pub height: usize,
    pub tile_size: u32,
    pub fpg: String,
    pub layers: Vec<TilemapLayer>,
}

fn default_version() -> String {
    "1.0".to_string()
}

impl TilemapData {
    pub fn new_starter(width: usize, height: usize, tile_size: u32, fpg: String) -> Self {
        let w = width.clamp(1, 512);
        let h = height.clamp(1, 512);
        let ts = tile_size.clamp(4, 256);
        let mut data = Self {
            version: default_version(),
            width: w,
            height: h,
            tile_size: ts,
            fpg,
            layers: Vec::new(),
        };
        data.add_layer("background", false);
        data.add_layer("terrain", true);
        data
    }

    pub fn from_json_str(s: &str) -> Result<Self, String> {
        serde_json::from_str(s).map_err(|e| format!("Invalid tilemap JSON: {e}"))
    }

    pub fn to_json_string(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("Failed to serialize tilemap: {e}"))
    }

    pub fn load(path: &Path) -> Result<Self, String> {
        let raw = std::fs::read_to_string(path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Self::from_json_str(&raw)
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let json = self.to_json_string()?;
        std::fs::write(path, json)
            .map_err(|e| format!("Failed to write {}: {e}", path.display()))
    }

    pub fn add_layer(&mut self, name: impl Into<String>, solid: bool) {
        self.layers.push(TilemapLayer {
            name: name.into(),
            parallax_x: 1.0,
            parallax_y: 1.0,
            solid,
            tiles: vec![vec![0u32; self.width]; self.height],
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PaletteViewMode {
    Grid,
    List,
}

struct PaletteTile {
    id: u32,
    label: String,
    image: String,
    rect: Option<[u32; 4]>,
}

pub struct TilemapEditor {
    pub path: PathBuf,
    pub project_root: Option<PathBuf>,
    pub data: TilemapData,
    pub active_layer: usize,
    pub selected_tile: u32,
    pub zoom: f32,
    pub dirty: bool,
    pub status_msg: String,
    pub new_layer_name: String,

    palette_view: PaletteViewMode,
    sidebar_width: f32,
    hovered_cell: Option<(usize, usize)>,
    palette_tiles: Vec<PaletteTile>,
    fpg_textures: HashMap<String, (TextureHandle, u32, u32)>,
    palette_loaded: bool,
}

impl TilemapEditor {
    pub fn open(path: PathBuf, project_root: Option<PathBuf>) -> Result<Self, String> {
        let data = TilemapData::load(&path)?;
        Ok(Self {
            path,
            project_root,
            data,
            active_layer: 0,
            selected_tile: 1,
            zoom: 2.0,
            dirty: false,
            status_msg: String::new(),
            new_layer_name: "layer".to_string(),
            palette_view: PaletteViewMode::Grid,
            sidebar_width: 248.0,
            hovered_cell: None,
            palette_tiles: Vec::new(),
            fpg_textures: HashMap::new(),
            palette_loaded: false,
        })
    }

    pub fn save(&mut self) -> Result<(), String> {
        self.data.save(&self.path)?;
        self.dirty = false;
        self.status_msg = format!("Saved {}", self.path.display());
        Ok(())
    }

    fn resolve_fpg_dir(&self) -> Option<PathBuf> {
        if let Some(root) = &self.project_root {
            let p = root.join(&self.data.fpg);
            if p.is_dir() {
                return Some(p);
            }
        }
        if let Some(parent) = self.path.parent() {
            let p = parent.join(&self.data.fpg);
            if p.is_dir() {
                return Some(p);
            }
        }
        None
    }

    fn ensure_palette_loaded(&mut self, ctx: &egui::Context) {
        if self.palette_loaded {
            return;
        }
        self.palette_loaded = true;
        let Some(fpg_dir) = self.resolve_fpg_dir() else {
            return;
        };
        let Ok(atlas) = FpgAtlas::load(&fpg_dir) else {
            return;
        };
        for g in atlas.graphs {
            if !self.fpg_textures.contains_key(&g.image) {
                let full = fpg_dir.join(&g.image);
                if let Ok(img) = image::open(&full) {
                    let rgba = img.to_rgba8();
                    let (w, h) = rgba.dimensions();
                    let cimg = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
                    let tex = ctx.load_texture(
                        format!("tm_fpg_{}_{}", self.path.display(), g.image),
                        cimg,
                        TextureOptions::NEAREST,
                    );
                    self.fpg_textures.insert(g.image.clone(), (tex, w, h));
                }
            }
            self.palette_tiles.push(PaletteTile {
                id: g.id,
                label: g.alias.unwrap_or_else(|| format!("#{}", g.id)),
                image: g.image,
                rect: g.rect,
            });
        }
    }

    fn tile_color(id: u32) -> Color32 {
        match id % 8 {
            0 => Color32::TRANSPARENT,
            1 => theme::ACCENT,
            2 => theme::SUCCESS,
            3 => theme::INFO,
            4 => theme::WARNING,
            5 => theme::PURPLE,
            6 => theme::DANGER,
            _ => Color32::from_rgb(0x14, 0xB8, 0xA6),
        }
    }

    fn tile_uv(pt: &PaletteTile, iw: u32, ih: u32) -> (Rect, f32, f32) {
        let w = iw.max(1) as f32;
        let h = ih.max(1) as f32;
        match pt.rect {
            Some([rx, ry, rw, rh]) => {
                let uv = Rect::from_min_max(
                    Pos2::new(rx as f32 / w, ry as f32 / h),
                    Pos2::new((rx + rw) as f32 / w, (ry + rh) as f32 / h),
                );
                (uv, rw.max(1) as f32, rh.max(1) as f32)
            }
            None => (Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), w, h),
        }
    }

    fn fit_aspect_rect(bounds: Rect, w: f32, h: f32) -> Rect {
        let sw = w.max(1.0);
        let sh = h.max(1.0);
        let scale = (bounds.width() / sw).min(bounds.height() / sh);
        Rect::from_center_size(bounds.center(), Vec2::new(sw * scale, sh * scale))
    }

    fn draw_checkerboard(painter: &egui::Painter, rect: Rect, cell: f32) {
        let c1 = Color32::from_rgb(0x1A, 0x20, 0x30);
        let c2 = Color32::from_rgb(0x23, 0x2A, 0x3B);
        painter.rect_filled(rect, 3.0, c1);
        let cols = (rect.width() / cell).ceil() as i32;
        let rows = (rect.height() / cell).ceil() as i32;
        for ry in 0..rows {
            for rx in 0..cols {
                if (rx + ry) % 2 == 1 {
                    let min = Pos2::new(rect.left() + rx as f32 * cell, rect.top() + ry as f32 * cell);
                    let max = Pos2::new(
                        (min.x + cell).min(rect.right()),
                        (min.y + cell).min(rect.bottom()),
                    );
                    if max.x > min.x && max.y > min.y {
                        painter.rect_filled(Rect::from_min_max(min, max), 0.0, c2);
                    }
                }
            }
        }
    }

    fn draw_tile_in_rect(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        tile_id: u32,
        alpha: u8,
        fit_aspect: bool,
    ) {
        if tile_id == 0 {
            return;
        }
        if let Some(pt) = self.palette_tiles.iter().find(|t| t.id == tile_id) {
            if let Some((tex, iw, ih)) = self.fpg_textures.get(&pt.image) {
                let (uv, sw, sh) = Self::tile_uv(pt, *iw, *ih);
                let target = if fit_aspect {
                    Self::fit_aspect_rect(rect, sw, sh)
                } else {
                    rect
                };
                painter.image(
                    tex.id(),
                    target,
                    uv,
                    Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
                );
                return;
            }
        }
        let c = Self::tile_color(tile_id);
        painter.rect_filled(
            rect.shrink(1.0),
            2.0,
            Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha),
        );
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{tile_id}"),
            egui::FontId::monospace((rect.height() * 0.42).clamp(8.0, 12.0)),
            Color32::from_rgba_unmultiplied(255, 255, 255, alpha),
        );
    }

    fn render_sidebar(&mut self, ui: &mut Ui) {
        egui::ScrollArea::vertical()
            .id_salt("tilemap_sidebar_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("Layers")
                        .strong()
                        .color(theme::TEXT_SECONDARY),
                );
                for (i, layer) in self.data.layers.iter().enumerate() {
                    let selected = self.active_layer == i;
                    let tag = if layer.solid { " [SOLID]" } else { "" };
                    if ui
                        .selectable_label(selected, format!("{}{tag}", layer.name))
                        .clicked()
                    {
                        self.active_layer = i;
                    }
                }
                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("+ Layer").clicked() {
                            let name = self.new_layer_name.trim().to_string();
                            let name = if name.is_empty() {
                                format!("layer_{}", self.data.layers.len())
                            } else {
                                name
                            };
                            self.data.add_layer(name, false);
                            self.active_layer = self.data.layers.len() - 1;
                            self.dirty = true;
                        }
                        let w = ui.available_width().max(60.0);
                        ui.add_sized(
                            [w, 22.0],
                            egui::TextEdit::singleline(&mut self.new_layer_name),
                        );
                    });
                });

                if let Some(layer) = self.data.layers.get_mut(self.active_layer) {
                    ui.add_space(6.0);
                    theme::card_frame().show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("Active Layer Settings")
                                .strong()
                                .size(12.0),
                        );
                        if ui.checkbox(&mut layer.solid, "Solid collision").changed() {
                            self.dirty = true;
                        }
                        ui.horizontal(|ui| {
                            ui.label("Parallax X:");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut layer.parallax_x)
                                        .speed(0.05)
                                        .range(0.0..=2.0),
                                )
                                .changed()
                            {
                                self.dirty = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Parallax Y:");
                            if ui
                                .add(
                                    egui::DragValue::new(&mut layer.parallax_y)
                                        .speed(0.05)
                                        .range(0.0..=2.0),
                                )
                                .changed()
                            {
                                self.dirty = true;
                            }
                        });
                    });
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Tile Palette")
                            .strong()
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .selectable_label(self.palette_view == PaletteViewMode::List, "List")
                            .on_hover_text("List with sprite thumbnails")
                            .clicked()
                        {
                            self.palette_view = PaletteViewMode::List;
                        }
                        if ui
                            .selectable_label(self.palette_view == PaletteViewMode::Grid, "Grid")
                            .on_hover_text("Visual sprite grid")
                            .clicked()
                        {
                            self.palette_view = PaletteViewMode::Grid;
                        }
                    });
                });
                ui.add_space(4.0);

                // Active Brush Summary Card
                theme::card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let (thumb_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                        let painter = ui.painter();
                        Self::draw_checkerboard(painter, thumb_rect, 6.0);
                        if self.selected_tile == 0 {
                            painter.rect_stroke(
                                thumb_rect,
                                3.0,
                                Stroke::new(1.2_f32, theme::DANGER),
                            );
                            let inset = thumb_rect.shrink(7.0);
                            painter.line_segment(
                                [inset.left_top(), inset.right_bottom()],
                                Stroke::new(1.8_f32, theme::DANGER),
                            );
                            painter.line_segment(
                                [inset.right_top(), inset.left_bottom()],
                                Stroke::new(1.8_f32, theme::DANGER),
                            );
                        } else {
                            painter.rect_stroke(
                                thumb_rect,
                                3.0,
                                Stroke::new(1.2_f32, theme::ACCENT),
                            );
                            self.draw_tile_in_rect(
                                painter,
                                thumb_rect.shrink(2.0),
                                self.selected_tile,
                                255,
                                true,
                            );
                        }

                        ui.vertical(|ui| {
                            if self.selected_tile == 0 {
                                ui.label(
                                    egui::RichText::new("Eraser (Empty)")
                                        .strong()
                                        .size(12.0)
                                        .color(theme::DANGER),
                                );
                                ui.label(
                                    egui::RichText::new("Paints empty tile (0)")
                                        .size(10.5)
                                        .color(theme::TEXT_MUTED),
                                );
                            } else {
                                let name = self
                                    .palette_tiles
                                    .iter()
                                    .find(|t| t.id == self.selected_tile)
                                    .map(|t| t.label.as_str())
                                    .unwrap_or("Tile");
                                ui.label(
                                    egui::RichText::new(format!("#{} {}", self.selected_tile, name))
                                        .strong()
                                        .size(12.0)
                                        .color(theme::TEXT_PRIMARY),
                                );
                                if ui.small_button("Eraser (0)").clicked() {
                                    self.selected_tile = 0;
                                }
                            }
                        });
                    });
                });

                ui.add_space(6.0);

                // Eraser quick row
                let eraser_selected = self.selected_tile == 0;
                if ui
                    .selectable_label(eraser_selected, "×  0 - Eraser (Empty)")
                    .clicked()
                {
                    self.selected_tile = 0;
                }
                ui.add_space(4.0);

                // Build entries from FPG or fallback 1..=8
                let entries: Vec<(u32, String)> = if self.palette_tiles.is_empty() {
                    (1..=8u32).map(|id| (id, format!("Tile #{id}"))).collect()
                } else {
                    self.palette_tiles
                        .iter()
                        .map(|pt| (pt.id, pt.label.clone()))
                        .collect()
                };

                match self.palette_view {
                    PaletteViewMode::Grid => {
                        let avail_w = ui.available_width().max(96.0);
                        let cols = ((avail_w + 5.0) / 56.0).floor().max(2.0) as usize;
                        let card_w =
                            ((avail_w - (cols.saturating_sub(1) as f32 * 5.0)) / cols as f32)
                                .floor()
                                .max(44.0);
                        let card_h = card_w + 16.0;

                        for row in entries.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                for (id, label) in row {
                                    let selected = self.selected_tile == *id;
                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(card_w, card_h),
                                        Sense::click(),
                                    );
                                    let bg = if selected {
                                        theme::BG_ACTIVE
                                    } else if resp.hovered() {
                                        theme::BG_HOVER
                                    } else {
                                        theme::BG_ELEVATED
                                    };
                                    let border = if selected {
                                        Stroke::new(1.5_f32, theme::ACCENT)
                                    } else {
                                        Stroke::new(1.0_f32, theme::BORDER)
                                    };
                                    let painter = ui.painter();
                                    painter.rect(rect, 5.0, bg, border);

                                    let thumb_rect = Rect::from_min_max(
                                        Pos2::new(rect.left() + 4.0, rect.top() + 4.0),
                                        Pos2::new(rect.right() - 4.0, rect.bottom() - 16.0),
                                    );
                                    Self::draw_checkerboard(painter, thumb_rect, 5.0);
                                    self.draw_tile_in_rect(
                                        painter,
                                        thumb_rect.shrink(2.0),
                                        *id,
                                        255,
                                        true,
                                    );

                                    painter.text(
                                        Pos2::new(rect.center().x, rect.bottom() - 8.0),
                                        egui::Align2::CENTER_CENTER,
                                        format!("#{id}"),
                                        egui::FontId::monospace(10.0),
                                        if selected {
                                            theme::ACCENT_HOVER
                                        } else {
                                            theme::TEXT_SECONDARY
                                        },
                                    );

                                    if resp.clicked() {
                                        self.selected_tile = *id;
                                    }
                                    resp.on_hover_text(format!("#{id} — {label}"));
                                }
                            });
                            ui.add_space(5.0);
                        }
                    }
                    PaletteViewMode::List => {
                        let row_w = ui.available_width().max(120.0);
                        for (id, label) in entries {
                            let selected = self.selected_tile == id;
                            let (rect, resp) =
                                ui.allocate_exact_size(Vec2::new(row_w, 30.0), Sense::click());
                            let bg = if selected {
                                theme::BG_ACTIVE
                            } else if resp.hovered() {
                                theme::BG_HOVER
                            } else {
                                theme::BG_ELEVATED
                            };
                            let border = if selected {
                                Stroke::new(1.2_f32, theme::ACCENT)
                            } else {
                                Stroke::new(1.0_f32, theme::BORDER)
                            };
                            let painter = ui.painter();
                            painter.rect(rect, 5.0, bg, border);

                            let thumb_rect =
                                Rect::from_min_size(Pos2::new(rect.left() + 4.0, rect.top() + 3.0), Vec2::splat(24.0));
                            Self::draw_checkerboard(painter, thumb_rect, 4.0);
                            self.draw_tile_in_rect(
                                painter,
                                thumb_rect.shrink(1.0),
                                id,
                                255,
                                true,
                            );

                            painter.text(
                                Pos2::new(thumb_rect.right() + 8.0, rect.center().y),
                                egui::Align2::LEFT_CENTER,
                                format!("#{id} {label}"),
                                egui::FontId::proportional(12.0),
                                if selected {
                                    theme::TEXT_PRIMARY
                                } else {
                                    theme::TEXT_SECONDARY
                                },
                            );

                            if resp.clicked() {
                                self.selected_tile = id;
                            }
                            ui.add_space(3.0);
                        }
                    }
                }
            });
    }

    fn render_canvas(&mut self, ui: &mut Ui) {
        self.hovered_cell = None;
        egui::ScrollArea::both()
            .id_salt("tilemap_canvas_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let cell_px = self.data.tile_size as f32 * self.zoom;
                let total_size = Vec2::new(
                    self.data.width as f32 * cell_px,
                    self.data.height as f32 * cell_px,
                );
                let (rect, resp) = ui.allocate_exact_size(total_size, Sense::click_and_drag());
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 0.0, theme::BG_BASE);

                // Draw layers back to front
                for (layer_idx, layer) in self.data.layers.iter().enumerate() {
                    let alpha = if layer_idx == self.active_layer { 255 } else { 150 };
                    for (row, row_tiles) in layer.tiles.iter().enumerate() {
                        for (col, &tile_id) in row_tiles.iter().enumerate() {
                            if tile_id == 0 {
                                continue;
                            }
                            let cell_rect = Rect::from_min_size(
                                Pos2::new(
                                    rect.left() + col as f32 * cell_px,
                                    rect.top() + row as f32 * cell_px,
                                ),
                                Vec2::splat(cell_px),
                            );
                            self.draw_tile_in_rect(&painter, cell_rect, tile_id, alpha, false);
                        }
                    }
                }

                // Grid lines
                let grid_stroke =
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 22));
                for c in 0..=self.data.width {
                    let x = rect.left() + c as f32 * cell_px;
                    painter.line_segment(
                        [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                        grid_stroke,
                    );
                }
                for r in 0..=self.data.height {
                    let y = rect.top() + r as f32 * cell_px;
                    painter.line_segment(
                        [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
                        grid_stroke,
                    );
                }

                // Hover ghost brush preview
                if let Some(pos) = resp.hover_pos() {
                    let rel = pos - rect.min;
                    let col = (rel.x / cell_px).floor() as isize;
                    let row = (rel.y / cell_px).floor() as isize;
                    if col >= 0
                        && row >= 0
                        && (col as usize) < self.data.width
                        && (row as usize) < self.data.height
                    {
                        let (uc, ur) = (col as usize, row as usize);
                        self.hovered_cell = Some((uc, ur));
                        let hover_rect = Rect::from_min_size(
                            Pos2::new(
                                rect.left() + uc as f32 * cell_px,
                                rect.top() + ur as f32 * cell_px,
                            ),
                            Vec2::splat(cell_px),
                        );
                        if self.selected_tile > 0 {
                            self.draw_tile_in_rect(
                                &painter,
                                hover_rect,
                                self.selected_tile,
                                165,
                                false,
                            );
                            painter.rect_stroke(
                                hover_rect,
                                0.0,
                                Stroke::new(1.5_f32, theme::ACCENT_HOVER),
                            );
                        } else {
                            painter.rect_filled(
                                hover_rect,
                                0.0,
                                Color32::from_rgba_unmultiplied(0xEF, 0x44, 0x44, 45),
                            );
                            painter.rect_stroke(
                                hover_rect,
                                0.0,
                                Stroke::new(1.5_f32, theme::DANGER),
                            );
                            let inset = hover_rect.shrink((cell_px * 0.22).max(2.0));
                            painter.line_segment(
                                [inset.left_top(), inset.right_bottom()],
                                Stroke::new(1.4_f32, theme::DANGER),
                            );
                            painter.line_segment(
                                [inset.right_top(), inset.left_bottom()],
                                Stroke::new(1.4_f32, theme::DANGER),
                            );
                        }
                    }
                }

                // Paint / Erase interaction
                let paint_primary =
                    resp.clicked() || resp.dragged_by(egui::PointerButton::Primary);
                let erase_secondary =
                    resp.secondary_clicked() || resp.dragged_by(egui::PointerButton::Secondary);
                if paint_primary || erase_secondary {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let rel = pos - rect.min;
                        let col = (rel.x / cell_px).floor() as isize;
                        let row = (rel.y / cell_px).floor() as isize;
                        if col >= 0
                            && row >= 0
                            && (col as usize) < self.data.width
                            && (row as usize) < self.data.height
                        {
                            if let Some(layer) = self.data.layers.get_mut(self.active_layer) {
                                let val = if erase_secondary { 0 } else { self.selected_tile };
                                if layer.tiles[row as usize][col as usize] != val {
                                    layer.tiles[row as usize][col as usize] = val;
                                    self.dirty = true;
                                }
                            }
                        }
                    }
                }
            });
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        self.ensure_palette_loaded(ui.ctx());

        let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.mac_cmd);
        if ctrl && ui.input(|i| i.key_pressed(egui::Key::S)) {
            if let Err(e) = self.save() {
                self.status_msg = e;
            }
        }

        // Top bar
        egui::Frame::none()
            .fill(theme::BG_ELEVATED)
            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{}x{} ({}px tiles)",
                            self.data.width, self.data.height, self.data.tile_size
                        ))
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                    );
                    if self.dirty {
                        theme::badge(ui, "Modified", theme::WARNING);
                    }
                    ui.separator();
                    ui.label("Zoom:");
                    ui.add(egui::Slider::new(&mut self.zoom, 0.75..=4.0).max_decimals(1));
                    ui.separator();
                    if theme::pill_button(ui, "Save Tilemap", theme::ACCENT, Color32::WHITE).clicked() {
                        if let Err(e) = self.save() {
                            self.status_msg = e;
                        }
                    }
                    ui.label(
                        egui::RichText::new("L-Click: Paint | R-Click: Erase")
                            .color(theme::TEXT_MUTED)
                            .size(11.5),
                    );
                    if let Some((col, row)) = self.hovered_cell {
                        theme::badge(ui, &format!("Cell ({col}, {row})"), theme::INFO);
                    }
                    if !self.status_msg.is_empty() {
                        ui.label(egui::RichText::new(&self.status_msg).color(theme::INFO).size(11.5));
                    }
                });
            });

        // Strictly user-controlled resizable 2-pane workspace (Left Sidebar | Splitter | Main Canvas)
        let full_rect = ui.available_rect_before_wrap();
        if full_rect.width() <= 1.0 || full_rect.height() <= 1.0 {
            return;
        }

        const DIVIDER_W: f32 = 5.0;
        let min_side: f32 = 190.0;
        let max_side: f32 = 440.0;
        let min_center: f32 = 180.0;
        let split_id = ui
            .id()
            .with("tilemap_split")
            .with(self.path.display().to_string());

        if let Some(resp) = ui.ctx().read_response(split_id) {
            if resp.dragged() {
                if let Some(pointer) = resp.interact_pointer_pos() {
                    let max_allowed =
                        max_side.min((full_rect.width() - DIVIDER_W - min_center).max(min_side));
                    self.sidebar_width =
                        (pointer.x - full_rect.min.x).clamp(min_side, max_allowed);
                }
            }
        }

        let side_w = self
            .sidebar_width
            .clamp(min_side, max_side)
            .min((full_rect.width() - DIVIDER_W - min_center).max(min_side));

        let side_rect = Rect::from_min_max(
            full_rect.min,
            Pos2::new(full_rect.min.x + side_w, full_rect.max.y),
        );
        let sep_rect = Rect::from_min_max(
            Pos2::new(side_rect.max.x, full_rect.min.y),
            Pos2::new(side_rect.max.x + DIVIDER_W, full_rect.max.y),
        );
        let canvas_rect = Rect::from_min_max(
            Pos2::new(sep_rect.max.x, full_rect.min.y),
            full_rect.max,
        );

        let outer_clip = ui.clip_rect();

        if side_rect.width() > 2.0 {
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(split_id.with("__side"))
                    .max_rect(side_rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            child.set_clip_rect(side_rect.intersect(outer_clip));
            egui::Frame::none()
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .inner_margin(8.0)
                .show(&mut child, |ui| {
                    let iw = (side_rect.width() - 16.0).max(0.0);
                    let ih = (side_rect.height() - 16.0).max(0.0);
                    ui.set_min_size(Vec2::new(iw, ih));
                    ui.set_max_width(iw);
                    self.render_sidebar(ui);
                });
        }

        if canvas_rect.width() > 2.0 {
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .id_salt(split_id.with("__canvas"))
                    .max_rect(canvas_rect)
                    .layout(egui::Layout::top_down(egui::Align::Min)),
            );
            child.set_clip_rect(canvas_rect.intersect(outer_clip));
            egui::Frame::none()
                .fill(theme::BG_BASE)
                .inner_margin(4.0)
                .show(&mut child, |ui| {
                    let iw = (canvas_rect.width() - 8.0).max(0.0);
                    let ih = (canvas_rect.height() - 8.0).max(0.0);
                    ui.set_min_size(Vec2::new(iw, ih));
                    self.render_canvas(ui);
                });
        }

        let grab = sep_rect.expand2(Vec2::new(2.0, 0.0));
        let sep_resp = ui.interact(grab, split_id, Sense::drag());
        if sep_resp.dragged() {
            if let Some(pointer) = sep_resp.interact_pointer_pos() {
                let max_allowed =
                    max_side.min((full_rect.width() - DIVIDER_W - min_center).max(min_side));
                self.sidebar_width =
                    (pointer.x - full_rect.min.x).clamp(min_side, max_allowed);
            }
        }
        let active = sep_resp.dragged();
        let hovered = sep_resp.hovered();
        if active || hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        let line_color = if active {
            theme::ACCENT_HOVER
        } else if hovered {
            theme::ACCENT
        } else {
            theme::BORDER
        };
        let line_w = if active || hovered { 2.0_f32 } else { 1.0_f32 };
        let cx = ui.painter().round_to_pixel_center(sep_rect.center().x);
        ui.painter()
            .vline(cx, sep_rect.y_range(), Stroke::new(line_w, line_color));

        ui.advance_cursor_after_rect(full_rect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tilemap_json_parse_and_roundtrip() {
        let raw = r#"{
            "version": "1.0",
            "width": 4,
            "height": 2,
            "tile_size": 16,
            "fpg": "assets/tiles.dfpg",
            "layers": [
                {
                    "name": "ground",
                    "parallax_x": 1.0,
                    "parallax_y": 1.0,
                    "solid": true,
                    "tiles": [
                        [0, 0, 0, 0],
                        [1, 1, 1, 1]
                    ]
                }
            ]
        }"#;
        let tm = TilemapData::from_json_str(raw).expect("valid tilemap");
        assert_eq!(tm.width, 4);
        assert_eq!(tm.height, 2);
        assert_eq!(tm.tile_size, 16);
        assert!(tm.layers[0].solid);
        assert_eq!(tm.layers[0].tiles[1], vec![1, 1, 1, 1]);

        let out = tm.to_json_string().unwrap();
        let reparsed = TilemapData::from_json_str(&out).unwrap();
        assert_eq!(tm, reparsed);
    }

    #[test]
    fn test_tilemap_palette_thumbnails_and_canvas_painting() {
        use crate::editors::fpg::{FpgAtlas, FpgGraph};

        let base = std::env::temp_dir().join(format!(
            "divyr_tilemap_palette_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let fpg_dir = base.join("assets").join("tiles.dfpg");
        std::fs::create_dir_all(&fpg_dir).unwrap();

        let px16 = vec![200u8; 16 * 16 * 4];
        let px32 = vec![120u8; 32 * 16 * 4];
        image::save_buffer(fpg_dir.join("grass.png"), &px16, 16, 16, image::ColorType::Rgba8)
            .unwrap();
        image::save_buffer(fpg_dir.join("sheet.png"), &px32, 32, 16, image::ColorType::Rgba8)
            .unwrap();

        let mut atlas = FpgAtlas::new_empty(Some("tiles".to_string()));
        atlas.graphs.push(FpgGraph {
            id: 10,
            alias: Some("grass".to_string()),
            image: "grass.png".to_string(),
            rect: None,
            control_points: Vec::new(),
        });
        atlas.graphs.push(FpgGraph {
            id: 11,
            alias: Some("brick".to_string()),
            image: "sheet.png".to_string(),
            rect: Some([0, 0, 16, 16]),
            control_points: Vec::new(),
        });
        atlas.graphs.push(FpgGraph {
            id: 12,
            alias: Some("coin".to_string()),
            image: "sheet.png".to_string(),
            rect: Some([16, 0, 16, 16]),
            control_points: Vec::new(),
        });
        atlas.save(&fpg_dir).unwrap();

        let map_path = base.join("assets").join("level.tilemap.json");
        let tm = TilemapData::new_starter(4, 3, 16, "assets/tiles.dfpg".to_string());
        tm.save(&map_path).unwrap();

        let mut editor = TilemapEditor::open(map_path, Some(base.clone())).unwrap();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        let run_frame = |ed: &mut TilemapEditor, events: Vec<egui::Event>| {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 650.0))),
                events,
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                egui::CentralPanel::default()
                    .frame(egui::Frame::none())
                    .show(ctx, |ui| ed.ui(ui));
            });
        };

        // Run in Grid mode and List mode
        run_frame(&mut editor, vec![]);
        assert_eq!(editor.palette_tiles.len(), 3);
        assert_eq!(editor.fpg_textures.len(), 2);

        let (full_uv, fw, fh) = TilemapEditor::tile_uv(&editor.palette_tiles[0], 16, 16);
        assert_eq!((fw, fh), (16.0, 16.0));
        assert_eq!(full_uv.min, Pos2::ZERO);
        assert_eq!(full_uv.max, Pos2::new(1.0, 1.0));

        let (crop_uv, cw, ch) = TilemapEditor::tile_uv(&editor.palette_tiles[2], 32, 16);
        assert_eq!((cw, ch), (16.0, 16.0));
        assert!((crop_uv.min.x - 0.5).abs() < 1e-4);
        assert!((crop_uv.max.x - 1.0).abs() < 1e-4);

        editor.palette_view = PaletteViewMode::List;
        run_frame(&mut editor, vec![]);
        editor.palette_view = PaletteViewMode::Grid;

        // Hover and click cell (1, 1) on the canvas (sidebar=248, divider=5, margin=4 -> x=257)
        editor.selected_tile = 11;
        let cell_pos = Pos2::new(257.0 + 1.5 * 32.0, 44.0 + 1.5 * 32.0);
        run_frame(&mut editor, vec![egui::Event::PointerMoved(cell_pos)]);
        assert_eq!(editor.hovered_cell, Some((1, 1)));

        run_frame(
            &mut editor,
            vec![
                egui::Event::PointerMoved(cell_pos),
                egui::Event::PointerButton {
                    pos: cell_pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        run_frame(
            &mut editor,
            vec![
                egui::Event::PointerMoved(cell_pos),
                egui::Event::PointerButton {
                    pos: cell_pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert_eq!(editor.data.layers[0].tiles[1][1], 11);
        assert!(editor.dirty);

        let _ = std::fs::remove_dir_all(&base);
    }
}
