use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use egui::{
    Color32, ColorImage, Pos2, Rect, Rounding, Sense, Stroke, TextureHandle, TextureOptions, Ui,
    Vec2,
};
use serde::{Deserialize, Serialize};

use crate::theme;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ControlPoint {
    pub id: u32,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FpgGraph {
    pub id: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alias: Option<String>,
    pub image: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rect: Option<[u32; 4]>,
    #[serde(default)]
    pub control_points: Vec<ControlPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FpgAtlas {
    #[serde(default = "default_fpg_version")]
    pub version: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default)]
    pub graphs: Vec<FpgGraph>,
}

fn default_fpg_version() -> String {
    "1.0".to_string()
}

#[derive(Debug, Clone, Default)]
pub struct FpgValidation {
    pub duplicate_ids: HashSet<u32>,
    pub duplicate_aliases: HashSet<String>,
    pub missing_images: HashSet<String>,
    pub out_of_bounds_rects: Vec<usize>,
}

impl FpgValidation {
    pub fn issue_count(&self) -> usize {
        self.duplicate_ids.len()
            + self.duplicate_aliases.len()
            + self.missing_images.len()
            + self.out_of_bounds_rects.len()
    }
}

impl FpgAtlas {
    pub fn new_empty(name: Option<String>) -> Self {
        Self {
            version: default_fpg_version(),
            name,
            graphs: Vec::new(),
        }
    }

    pub fn create_empty_on_disk(fpg_dir: &Path, name: Option<String>) -> Result<Self, String> {
        std::fs::create_dir_all(fpg_dir)
            .map_err(|e| format!("Failed to create {}: {e}", fpg_dir.display()))?;
        let atlas = Self::new_empty(name);
        atlas.save(fpg_dir)?;
        Ok(atlas)
    }

    pub fn from_json_str(s: &str) -> Result<Self, String> {
        serde_json::from_str(s).map_err(|e| format!("Invalid atlas.json: {e}"))
    }

    pub fn to_json_string(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("Serialize atlas.json failed: {e}"))
    }

    pub fn load(fpg_dir: &Path) -> Result<Self, String> {
        let atlas_path = fpg_dir.join("atlas.json");
        let raw = std::fs::read_to_string(&atlas_path)
            .map_err(|e| format!("Failed to read {}: {e}", atlas_path.display()))?;
        Self::from_json_str(&raw)
    }

    pub fn save(&self, fpg_dir: &Path) -> Result<(), String> {
        let atlas_path = fpg_dir.join("atlas.json");
        let json = self.to_json_string()?;
        std::fs::write(&atlas_path, json)
            .map_err(|e| format!("Failed to write {}: {e}", atlas_path.display()))
    }

    pub fn next_id(&self) -> u32 {
        self.graphs.iter().map(|g| g.id).max().unwrap_or(0) + 1
    }

    pub fn unique_alias(&self, base: &str) -> String {
        let cleaned = sanitize_identifier(base);
        let base_str = if cleaned.is_empty() {
            "sprite".to_string()
        } else {
            cleaned
        };
        let existing: HashSet<&str> = self
            .graphs
            .iter()
            .filter_map(|g| g.alias.as_deref())
            .collect();
        if !existing.contains(base_str.as_str()) {
            return base_str;
        }
        let mut n = 2u32;
        loop {
            let candidate = format!("{base_str}_{n}");
            if !existing.contains(candidate.as_str()) {
                return candidate;
            }
            n += 1;
        }
    }

    pub fn sort_by_id(&mut self) {
        self.graphs.sort_by_key(|g| g.id);
    }

    pub fn renumber_ids(&mut self, start: u32, step: u32) {
        let start = start.max(1);
        let step = step.max(1);
        for (i, g) in self.graphs.iter_mut().enumerate() {
            g.id = start.saturating_add((i as u32).saturating_mul(step));
        }
    }

    pub fn fix_duplicate_ids(&mut self) -> usize {
        let mut seen = HashSet::new();
        let mut next = self.next_id();
        let mut fixed = 0usize;
        for g in &mut self.graphs {
            if g.id == 0 || !seen.insert(g.id) {
                while seen.contains(&next) {
                    next += 1;
                }
                g.id = next;
                seen.insert(next);
                next += 1;
                fixed += 1;
            }
        }
        fixed
    }

    pub fn validate(&self, fpg_dir: &Path, dims: &HashMap<String, (u32, u32)>) -> FpgValidation {
        let mut out = FpgValidation::default();
        let mut seen_ids = HashSet::new();
        let mut seen_aliases = HashSet::new();

        for (idx, g) in self.graphs.iter().enumerate() {
            if g.id == 0 || !seen_ids.insert(g.id) {
                out.duplicate_ids.insert(g.id);
            }
            if let Some(a) = g.alias.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                if !seen_aliases.insert(a.to_string()) {
                    out.duplicate_aliases.insert(a.to_string());
                }
            }
            let full = fpg_dir.join(&g.image);
            if !full.is_file() {
                out.missing_images.insert(g.image.clone());
            } else if let (Some([rx, ry, rw, rh]), Some(&(iw, ih))) = (g.rect, dims.get(&g.image)) {
                if rw == 0 || rh == 0 || rx.saturating_add(rw) > iw || ry.saturating_add(rh) > ih {
                    out.out_of_bounds_rects.push(idx);
                }
            }
        }

        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FpgEditorAction {
    PickImagesToImport,
    PickSpritesheet,
    PickReplaceImage(usize),
    OpenImageInPixelArt(PathBuf),
    FilesChanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrowserViewMode {
    Grid,
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InspectorTab {
    Sprite,
    Library,
    Animate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceMode {
    TileSize,
    GridCount,
    Manual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PivotPreset {
    Center,
    BottomCenter,
    TopLeft,
}

impl PivotPreset {
    fn label(self) -> &'static str {
        match self {
            PivotPreset::Center => "Center",
            PivotPreset::BottomCenter => "Bottom-Center",
            PivotPreset::TopLeft => "Top-Left (0, 0)",
        }
    }

    fn coords(self, w: u32, h: u32) -> (i32, i32) {
        match self {
            PivotPreset::Center => ((w / 2) as i32, (h / 2) as i32),
            PivotPreset::BottomCenter => ((w / 2) as i32, h.saturating_sub(1) as i32),
            PivotPreset::TopLeft => (0, 0),
        }
    }
}

#[derive(Debug, Clone)]
pub struct SliceParams {
    pub mode: SliceMode,
    pub tile_w: u32,
    pub tile_h: u32,
    pub cols: u32,
    pub rows: u32,
    pub margin_x: u32,
    pub margin_y: u32,
    pub spacing_x: u32,
    pub spacing_y: u32,
    pub skip_empty: bool,
    pub prefix: String,
    pub start_id: u32,
    pub pivot: PivotPreset,
}

impl Default for SliceParams {
    fn default() -> Self {
        Self {
            mode: SliceMode::TileSize,
            tile_w: 16,
            tile_h: 16,
            cols: 4,
            rows: 1,
            margin_x: 0,
            margin_y: 0,
            spacing_x: 0,
            spacing_y: 0,
            skip_empty: true,
            prefix: "sprite".to_string(),
            start_id: 1,
            pivot: PivotPreset::Center,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SliceCell {
    pub rect: [u32; 4],
    pub is_empty: bool,
}

pub fn compute_slice_cells(img: &image::RgbaImage, params: &SliceParams) -> Vec<SliceCell> {
    let (img_w, img_h) = img.dimensions();
    if img_w == 0 || img_h == 0 {
        return Vec::new();
    }

    let avail_w = img_w.saturating_sub(params.margin_x);
    let avail_h = img_h.saturating_sub(params.margin_y);
    if avail_w == 0 || avail_h == 0 {
        return Vec::new();
    }

    let (tw, th, cols, rows) = match params.mode {
        SliceMode::TileSize => {
            let tw = params.tile_w.max(1);
            let th = params.tile_h.max(1);
            let step_x = tw.saturating_add(params.spacing_x).max(1);
            let step_y = th.saturating_add(params.spacing_y).max(1);
            let cols = if avail_w >= tw {
                1 + (avail_w - tw) / step_x
            } else {
                0
            };
            let rows = if avail_h >= th {
                1 + (avail_h - th) / step_y
            } else {
                0
            };
            (tw, th, cols, rows)
        }
        SliceMode::GridCount => {
            let cols = params.cols.max(1);
            let rows = params.rows.max(1);
            let total_sx = params.spacing_x.saturating_mul(cols.saturating_sub(1));
            let total_sy = params.spacing_y.saturating_mul(rows.saturating_sub(1));
            let tw = avail_w.saturating_sub(total_sx) / cols;
            let th = avail_h.saturating_sub(total_sy) / rows;
            if tw == 0 || th == 0 {
                return Vec::new();
            }
            (tw, th, cols, rows)
        }
        SliceMode::Manual => return Vec::new(),
    };

    let mut cells = Vec::with_capacity((cols * rows) as usize);
    for r in 0..rows {
        for c in 0..cols {
            let x = params
                .margin_x
                .saturating_add(c.saturating_mul(tw.saturating_add(params.spacing_x)));
            let y = params
                .margin_y
                .saturating_add(r.saturating_mul(th.saturating_add(params.spacing_y)));
            if x + tw > img_w || y + th > img_h {
                continue;
            }
            let mut is_empty = true;
            'scan: for py in y..(y + th) {
                for px in x..(x + tw) {
                    if img.get_pixel(px, py).0[3] > 0 {
                        is_empty = false;
                        break 'scan;
                    }
                }
            }
            cells.push(SliceCell {
                rect: [x, y, tw, th],
                is_empty,
            });
        }
    }
    cells
}

/// Automatically detects tight bounding boxes `[x, y, w, h]` of non-transparent sprite islands
/// (8-connected components with `alpha > 0`), sorted in reading order (top-to-bottom, left-to-right).
pub fn auto_detect_sprite_rects(img: &image::RgbaImage) -> Vec<[u32; 4]> {
    let (w, h) = img.dimensions();
    if w == 0 || h == 0 {
        return Vec::new();
    }
    let total = (w as usize) * (h as usize);
    let mut visited = vec![false; total];
    let mut rects: Vec<[u32; 4]> = Vec::new();
    let mut queue: VecDeque<(u32, u32)> = VecDeque::new();

    for sy in 0..h {
        for sx in 0..w {
            let idx = (sy as usize) * (w as usize) + (sx as usize);
            if visited[idx] || img.get_pixel(sx, sy)[3] == 0 {
                continue;
            }
            visited[idx] = true;
            queue.push_back((sx, sy));
            let mut min_x = sx;
            let mut max_x = sx;
            let mut min_y = sy;
            let mut max_y = sy;

            while let Some((cx, cy)) = queue.pop_front() {
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);

                let x0 = cx.saturating_sub(1);
                let x1 = (cx + 1).min(w - 1);
                let y0 = cy.saturating_sub(1);
                let y1 = (cy + 1).min(h - 1);
                for ny in y0..=y1 {
                    for nx in x0..=x1 {
                        let nidx = (ny as usize) * (w as usize) + (nx as usize);
                        if !visited[nidx] && img.get_pixel(nx, ny)[3] > 0 {
                            visited[nidx] = true;
                            queue.push_back((nx, ny));
                        }
                    }
                }
            }
            rects.push([min_x, min_y, max_x - min_x + 1, max_y - min_y + 1]);
        }
    }

    // Group into reading-order rows using strict total orders (never panics on tall/overlapping sprites):
    // 1. Sort strictly by (top y, left x)
    rects.sort_by_key(|r| (r[1], r[0]));
    // 2. Partition into horizontal bands where sprites overlap vertically with the band
    let mut rows: Vec<Vec<[u32; 4]>> = Vec::new();
    let mut row_bottom: u32 = 0;
    for r in rects {
        if let Some(last_row) = rows.last_mut() {
            if r[1] < row_bottom {
                last_row.push(r);
                row_bottom = row_bottom.max(r[1].saturating_add(r[3]));
                continue;
            }
        }
        row_bottom = r[1].saturating_add(r[3]);
        rows.push(vec![r]);
    }
    // 3. Sort each row strictly left-to-right by (x, y) and flatten
    let mut sorted = Vec::new();
    for mut row in rows {
        row.sort_by_key(|r| (r[0], r[1]));
        sorted.extend(row);
    }
    sorted
}

/// Tightens a slice rectangle `[x, y, w, h]` to its non-transparent pixel bounds.
pub fn trim_rect_transparent(img: &image::RgbaImage, rect: [u32; 4]) -> Option<[u32; 4]> {
    let (iw, ih) = img.dimensions();
    let x0 = rect[0].min(iw);
    let y0 = rect[1].min(ih);
    let x1 = rect[0].saturating_add(rect[2]).min(iw);
    let y1 = rect[1].saturating_add(rect[3]).min(ih);
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    let mut min_x = x1;
    let mut max_x = x0;
    let mut min_y = y1;
    let mut max_y = y0;
    let mut found = false;
    for y in y0..y1 {
        for x in x0..x1 {
            if img.get_pixel(x, y)[3] > 0 {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
                found = true;
            }
        }
    }
    if found {
        Some([min_x, min_y, max_x - min_x + 1, max_y - min_y + 1])
    } else {
        None
    }
}

pub fn sanitize_identifier(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_underscore = false;
        } else if (ch == '_' || ch == '-' || ch == ' ') && !prev_underscore && !out.is_empty() {
            out.push('_');
            prev_underscore = true;
        }
    }
    out.trim_matches('_').to_string()
}

pub fn list_pngs_in_dir(fpg_dir: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let p = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if p.is_dir() {
                walk(base, &p, out);
            } else if p
                .extension()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("png"))
                .unwrap_or(false)
            {
                if let Ok(rel) = p.strip_prefix(base) {
                    let posix = rel
                        .components()
                        .map(|c| c.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/");
                    out.push(posix);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(fpg_dir, fpg_dir, &mut out);
    out.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()));
    out
}

/// Ensures `source_path` is located inside `fpg_dir`, copying it if external.
/// Returns `(relative_posix_path, was_copied)`.
pub fn copy_png_into_fpg_dir(fpg_dir: &Path, source_path: &Path) -> Result<(String, bool), String> {
    if !source_path.is_file() {
        return Err(format!("File not found: {}", source_path.display()));
    }
    // Verify readable PNG image
    image::open(source_path)
        .map_err(|e| format!("Could not load PNG {}: {e}", source_path.display()))?;

    // If source is already inside fpg_dir, reuse its relative path without copying
    if let (Ok(canon_dir), Ok(canon_src)) = (
        std::fs::canonicalize(fpg_dir),
        std::fs::canonicalize(source_path),
    ) {
        if let Ok(rel) = canon_src.strip_prefix(&canon_dir) {
            let posix = rel
                .components()
                .map(|c| c.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/");
            return Ok((posix, false));
        }
    }

    let orig_name = source_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("sprite.png");
    let stem = Path::new(orig_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("sprite");

    let mut target_name = format!("{stem}.png");
    let mut counter = 2u32;
    while fpg_dir.join(&target_name).exists() {
        target_name = format!("{stem}_{counter}.png");
        counter += 1;
    }

    let dest = fpg_dir.join(&target_name);
    std::fs::copy(source_path, &dest)
        .map_err(|e| format!("Failed to copy {} to {}: {e}", source_path.display(), dest.display()))?;
    Ok((target_name, true))
}

pub fn create_blank_png(
    fpg_dir: &Path,
    raw_name: &str,
    width: u32,
    height: u32,
) -> Result<String, String> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return Err("Filename cannot be empty".to_string());
    }
    let filename = if trimmed.to_lowercase().ends_with(".png") {
        trimmed.to_string()
    } else {
        format!("{trimmed}.png")
    };
    if filename.contains('/') || filename.contains('\\') || filename.contains("..") {
        return Err("Use a simple filename without path separators".to_string());
    }
    let full = fpg_dir.join(&filename);
    if full.exists() {
        return Err(format!("{filename} already exists in this FPG folder"));
    }
    let w = width.clamp(1, 512);
    let h = height.clamp(1, 512);
    let pixels = vec![0u8; (w * h * 4) as usize];
    image::save_buffer(&full, &pixels, w, h, image::ColorType::Rgba8)
        .map_err(|e| format!("Failed to create PNG: {e}"))?;
    Ok(filename)
}

struct CachedImage {
    texture: TextureHandle,
    width: u32,
    height: u32,
    rgba: image::RgbaImage,
    mtime: Option<SystemTime>,
}

pub struct FpgEditor {
    pub fpg_dir: PathBuf,
    pub atlas: FpgAtlas,
    pub selected_idx: Option<usize>,
    pub selected_indices: BTreeSet<usize>,
    selection_anchor: Option<usize>,
    pub active_cp_id: u32,
    pub zoom: f32,
    pub show_grid: bool,
    pub show_checker: bool,
    pub dirty: bool,
    pub status_msg: String,
    pub status_is_error: bool,

    // Layout & browser state
    left_panel_width: f32,
    right_panel_width: f32,
    view_mode: BrowserViewMode,
    inspector_tab: InspectorTab,
    search_query: String,
    folder_pngs: Vec<String>,
    last_folder_scan: Instant,
    pending_fit_zoom: bool,

    // Batch renumber config
    renumber_start: u32,
    renumber_step: u32,

    // Animation preview
    pub anim_playing: bool,
    pub anim_fps: f32,
    pub anim_start_idx: usize,
    pub anim_end_idx: usize,
    pub anim_current_idx: usize,
    anim_ping_pong: bool,
    anim_dir_forward: bool,
    anim_sync_selection: bool,
    anim_align_pivot: bool,
    anim_zoom: f32,
    anim_last_tick: Instant,

    // Visual Spritesheet Slicer modal
    show_slicer_modal: bool,
    slicer_png: String,
    slicer_params: SliceParams,
    manual_slices: Vec<[u32; 4]>,
    manual_selected: Option<usize>,
    manual_drag_start: Option<(u32, u32)>,
    manual_drag_current: Option<(u32, u32)>,
    slicer_zoom: f32,

    // New Blank Sprite modal
    show_new_sprite_modal: bool,
    new_sprite_name: String,
    new_sprite_alias: String,
    new_sprite_w: u32,
    new_sprite_h: u32,
    new_sprite_open_pixel: bool,
    new_sprite_error: String,

    // Texture cache + hot-reload tracker
    textures: HashMap<String, CachedImage>,
    last_reload_check: Instant,
}

impl FpgEditor {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let fpg_dir = if path.is_file() {
            path.parent().unwrap_or(&path).to_path_buf()
        } else {
            path
        };
        let atlas = FpgAtlas::load(&fpg_dir)?;
        let end = atlas.graphs.len().saturating_sub(1);
        let selected_idx = if atlas.graphs.is_empty() {
            None
        } else {
            Some(0)
        };
        let mut selected_indices = BTreeSet::new();
        if let Some(i) = selected_idx {
            selected_indices.insert(i);
        }
        let folder_pngs = list_pngs_in_dir(&fpg_dir);
        let slicer_png = folder_pngs.first().cloned().unwrap_or_default();
        let start_id = atlas.next_id();

        Ok(Self {
            fpg_dir,
            atlas,
            selected_idx,
            selected_indices,
            selection_anchor: selected_idx,
            active_cp_id: 0,
            zoom: 8.0,
            show_grid: true,
            show_checker: true,
            dirty: false,
            status_msg: String::new(),
            status_is_error: false,
            left_panel_width: 256.0,
            right_panel_width: 296.0,
            view_mode: BrowserViewMode::Grid,
            inspector_tab: InspectorTab::Sprite,
            search_query: String::new(),
            folder_pngs,
            last_folder_scan: Instant::now(),
            pending_fit_zoom: true,
            renumber_start: 1,
            renumber_step: 1,
            anim_playing: false,
            anim_fps: 8.0,
            anim_start_idx: 0,
            anim_end_idx: end,
            anim_current_idx: 0,
            anim_ping_pong: false,
            anim_dir_forward: true,
            anim_sync_selection: false,
            anim_align_pivot: true,
            anim_zoom: 4.0,
            anim_last_tick: Instant::now(),
            show_slicer_modal: false,
            slicer_png,
            slicer_params: SliceParams {
                start_id,
                ..SliceParams::default()
            },
            manual_slices: Vec::new(),
            manual_selected: None,
            manual_drag_start: None,
            manual_drag_current: None,
            slicer_zoom: 0.0,
            show_new_sprite_modal: false,
            new_sprite_name: "new_sprite.png".to_string(),
            new_sprite_alias: "new_sprite".to_string(),
            new_sprite_w: 16,
            new_sprite_h: 16,
            new_sprite_open_pixel: true,
            new_sprite_error: String::new(),
            textures: HashMap::new(),
            last_reload_check: Instant::now(),
        })
    }

    pub fn save(&mut self) -> Result<(), String> {
        self.atlas.save(&self.fpg_dir)?;
        self.dirty = false;
        self.set_status("Saved atlas.json", false);
        Ok(())
    }

    fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        self.status_msg = msg.into();
        self.status_is_error = is_error;
    }

    fn refresh_folder_pngs(&mut self) {
        self.folder_pngs = list_pngs_in_dir(&self.fpg_dir);
        self.last_folder_scan = Instant::now();
        if self.slicer_png.is_empty() {
            if let Some(first) = self.folder_pngs.first() {
                self.slicer_png = first.clone();
            }
        }
    }

    fn unregistered_pngs(&self) -> Vec<String> {
        let used: HashSet<&str> = self.atlas.graphs.iter().map(|g| g.image.as_str()).collect();
        self.folder_pngs
            .iter()
            .filter(|f| !used.contains(f.as_str()))
            .cloned()
            .collect()
    }

    /// Import one or more external or local PNGs into this FPG library.
    /// Returns `true` if new files were copied into the `.dfpg` directory.
    pub fn import_external_images(&mut self, paths: &[PathBuf]) -> bool {
        let mut added = 0usize;
        let mut copied_any = false;
        let mut first_new_idx = None;
        let mut errors = Vec::new();

        for path in paths {
            match copy_png_into_fpg_dir(&self.fpg_dir, path) {
                Ok((rel, copied)) => {
                    copied_any |= copied;
                    match self.add_graph_from_local_png(&rel) {
                        Ok(idx) => {
                            if first_new_idx.is_none() {
                                first_new_idx = Some(idx);
                            }
                            added += 1;
                        }
                        Err(e) => errors.push(e),
                    }
                }
                Err(e) => errors.push(e),
            }
        }

        if copied_any {
            self.refresh_folder_pngs();
        }
        if let Some(idx) = first_new_idx {
            self.selected_idx = Some(idx);
            self.search_query.clear();
            self.pending_fit_zoom = true;
            self.inspector_tab = InspectorTab::Sprite;
        }
        if added > 0 {
            self.dirty = true;
            self.anim_end_idx = self.atlas.graphs.len().saturating_sub(1);
            if errors.is_empty() {
                self.set_status(
                    format!(
                        "Imported {} sprite{}",
                        added,
                        if added == 1 { "" } else { "s" }
                    ),
                    false,
                );
            } else {
                self.set_status(
                    format!("Imported {added}, {} failed: {}", errors.len(), errors[0]),
                    true,
                );
            }
        } else if let Some(first_err) = errors.first() {
            self.set_status(first_err.clone(), true);
        }
        copied_any
    }

    /// Load a PNG (copying into `.dfpg/` if needed) into the visual Spritesheet Slicer modal.
    pub fn load_external_spritesheet(&mut self, path: &Path) -> bool {
        match copy_png_into_fpg_dir(&self.fpg_dir, path) {
            Ok((rel, copied)) => {
                if copied {
                    self.refresh_folder_pngs();
                }
                self.slicer_png = rel.clone();
                self.slicer_params.prefix = Path::new(&rel)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(sanitize_identifier)
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| "sprite".to_string());
                self.slicer_params.start_id = self.atlas.next_id();
                self.show_slicer_modal = true;
                self.set_status(format!("Loaded spritesheet {rel}"), false);
                copied
            }
            Err(e) => {
                self.set_status(e, true);
                false
            }
        }
    }

    /// Replace a graph's image with an external or local PNG.
    pub fn replace_graph_image_from_external(&mut self, graph_idx: usize, path: &Path) -> bool {
        let Ok((rel, copied)) = copy_png_into_fpg_dir(&self.fpg_dir, path) else {
            self.set_status(format!("Could not import {}", path.display()), true);
            return false;
        };
        if copied {
            self.refresh_folder_pngs();
        }
        if let Some(g) = self.atlas.graphs.get_mut(graph_idx) {
            let gid = g.id;
            g.image = rel.clone();
            g.rect = None;
            self.textures.remove(&rel);
            self.dirty = true;
            self.pending_fit_zoom = true;
            self.set_status(format!("Updated graph #{gid} image to {rel}"), false);
        }
        copied
    }

    fn add_graph_from_local_png(&mut self, rel: &str) -> Result<usize, String> {
        let full = self.fpg_dir.join(rel);
        let img = image::open(&full)
            .map_err(|e| format!("Could not open {rel}: {e}"))?;
        let id = self.atlas.next_id();
        let stem = Path::new(rel)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("sprite");
        let alias = self.atlas.unique_alias(stem);
        self.atlas.graphs.push(FpgGraph {
            id,
            alias: Some(alias),
            image: rel.to_string(),
            rect: None,
            control_points: vec![ControlPoint {
                id: 0,
                x: (img.width() / 2) as i32,
                y: (img.height() / 2) as i32,
            }],
        });
        Ok(self.atlas.graphs.len() - 1)
    }

    fn import_all_unregistered(&mut self) {
        let unregistered = self.unregistered_pngs();
        if unregistered.is_empty() {
            return;
        }
        let mut added = 0usize;
        let mut first_idx = None;
        for rel in unregistered {
            if let Ok(idx) = self.add_graph_from_local_png(&rel) {
                if first_idx.is_none() {
                    first_idx = Some(idx);
                }
                added += 1;
            }
        }
        if let Some(idx) = first_idx {
            self.selected_idx = Some(idx);
            self.pending_fit_zoom = true;
        }
        if added > 0 {
            self.dirty = true;
            self.anim_end_idx = self.atlas.graphs.len().saturating_sub(1);
            self.set_status(format!("Registered {added} PNG(s) from folder"), false);
        }
    }

    fn ensure_image(
        &mut self,
        ctx: &egui::Context,
        rel_image: &str,
    ) -> Option<(egui::TextureId, u32, u32)> {
        if let Some(cached) = self.textures.get(rel_image) {
            return Some((cached.texture.id(), cached.width, cached.height));
        }
        let full_path = self.fpg_dir.join(rel_image);
        let mtime = std::fs::metadata(&full_path)
            .ok()
            .and_then(|m| m.modified().ok());
        let rgba = image::open(&full_path).ok()?.to_rgba8();
        let (w, h) = rgba.dimensions();
        let color_img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
        let tex = ctx.load_texture(
            format!("fpg_{}_{}", self.fpg_dir.display(), rel_image),
            color_img,
            TextureOptions::NEAREST,
        );
        let id = tex.id();
        self.textures.insert(
            rel_image.to_string(),
            CachedImage {
                texture: tex,
                width: w,
                height: h,
                rgba,
                mtime,
            },
        );
        Some((id, w, h))
    }

    fn cached_dims_map(&self) -> HashMap<String, (u32, u32)> {
        self.textures
            .iter()
            .map(|(k, v)| (k.clone(), (v.width, v.height)))
            .collect()
    }

    fn check_hot_reload(&mut self) {
        if self.last_reload_check.elapsed().as_secs_f32() >= 1.0 {
            self.last_reload_check = Instant::now();
            let mut stale = Vec::new();
            for (rel, cached) in &self.textures {
                let full = self.fpg_dir.join(rel);
                let now_mtime = std::fs::metadata(&full)
                    .ok()
                    .and_then(|m| m.modified().ok());
                if now_mtime != cached.mtime {
                    stale.push(rel.clone());
                }
            }
            if !stale.is_empty() {
                for rel in &stale {
                    self.textures.remove(rel);
                }
                self.set_status(format!("Hot-reloaded {} PNG(s)", stale.len()), false);
            }
        }
        if self.last_folder_scan.elapsed().as_secs_f32() >= 2.0 {
            self.refresh_folder_pngs();
        }
    }

    fn graph_src_rect(graph: &FpgGraph, img_w: u32, img_h: u32) -> (u32, u32, u32, u32) {
        match graph.rect {
            Some([rx, ry, rw, rh]) => {
                let x = rx.min(img_w.saturating_sub(1));
                let y = ry.min(img_h.saturating_sub(1));
                let w = rw.max(1).min(img_w.saturating_sub(x).max(1));
                let h = rh.max(1).min(img_h.saturating_sub(y).max(1));
                (x, y, w, h)
            }
            None => (0, 0, img_w.max(1), img_h.max(1)),
        }
    }

    fn graph_uv(graph: &FpgGraph, img_w: u32, img_h: u32) -> (Rect, u32, u32) {
        let (sx, sy, sw, sh) = Self::graph_src_rect(graph, img_w, img_h);
        let iw = img_w.max(1) as f32;
        let ih = img_h.max(1) as f32;
        let uv = Rect::from_min_max(
            Pos2::new(sx as f32 / iw, sy as f32 / ih),
            Pos2::new((sx + sw) as f32 / iw, (sy + sh) as f32 / ih),
        );
        (uv, sw, sh)
    }

    fn set_graph_pivot(&mut self, idx: usize, preset: PivotPreset) {
        let Some(g) = self.atlas.graphs.get(idx).cloned() else {
            return;
        };
        let (sw, sh) = if let Some([_, _, rw, rh]) = g.rect {
            (rw.max(1), rh.max(1))
        } else if let Some(c) = self.textures.get(&g.image) {
            (c.width.max(1), c.height.max(1))
        } else if let Ok(img) = image::open(self.fpg_dir.join(&g.image)) {
            (img.width().max(1), img.height().max(1))
        } else {
            return;
        };
        let (px, py) = preset.coords(sw, sh);
        if let Some(g_mut) = self.atlas.graphs.get_mut(idx) {
            set_or_insert_cp(g_mut, 0, px, py);
            self.dirty = true;
        }
    }

    fn apply_pivot_all(&mut self, preset: PivotPreset) {
        let count = self.atlas.graphs.len();
        for idx in 0..count {
            self.set_graph_pivot(idx, preset);
        }
        self.set_status(
            format!("Applied {} pivot to {} graph(s)", preset.label(), count),
            false,
        );
    }

    pub fn select_single(&mut self, idx: usize) {
        self.selected_indices.clear();
        if idx < self.atlas.graphs.len() {
            self.selected_indices.insert(idx);
            self.selected_idx = Some(idx);
            self.selection_anchor = Some(idx);
        } else {
            self.selected_idx = None;
            self.selection_anchor = None;
        }
    }

    pub fn select_all_visible(&mut self, visible: &[usize]) {
        self.selected_indices.clear();
        for &i in visible {
            if i < self.atlas.graphs.len() {
                self.selected_indices.insert(i);
            }
        }
        if let Some(&first) = visible.first() {
            if self.selected_idx.is_none()
                || !self
                    .selected_idx
                    .is_some_and(|s| self.selected_indices.contains(&s))
            {
                self.selected_idx = Some(first);
            }
            self.selection_anchor = Some(first);
        }
    }

    pub fn handle_graph_click(&mut self, idx: usize, visible: &[usize], ctrl: bool, shift: bool) {
        if idx >= self.atlas.graphs.len() {
            return;
        }
        if shift {
            let anchor = self.selection_anchor.or(self.selected_idx).unwrap_or(idx);
            if !ctrl {
                self.selected_indices.clear();
            }
            let pos_a = visible.iter().position(|&v| v == anchor);
            let pos_b = visible.iter().position(|&v| v == idx);
            if let (Some(a), Some(b)) = (pos_a, pos_b) {
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                for &v in &visible[lo..=hi] {
                    self.selected_indices.insert(v);
                }
            } else {
                let (lo, hi) = if anchor <= idx {
                    (anchor, idx)
                } else {
                    (idx, anchor)
                };
                for v in lo..=hi {
                    self.selected_indices.insert(v);
                }
            }
            self.selected_idx = Some(idx);
            self.selection_anchor = Some(anchor);
            self.pending_fit_zoom = true;
        } else if ctrl {
            if self.selected_indices.contains(&idx) {
                self.selected_indices.remove(&idx);
                if self.selected_idx == Some(idx) {
                    self.selected_idx = self.selected_indices.iter().next_back().copied();
                }
            } else {
                self.selected_indices.insert(idx);
                self.selected_idx = Some(idx);
                self.selection_anchor = Some(idx);
                self.pending_fit_zoom = true;
            }
        } else {
            self.select_single(idx);
            self.pending_fit_zoom = true;
        }
    }

    fn apply_pivot_selected(&mut self, preset: PivotPreset) {
        let targets: Vec<usize> = if !self.selected_indices.is_empty() {
            self.selected_indices.iter().copied().collect()
        } else if let Some(idx) = self.selected_idx {
            vec![idx]
        } else {
            return;
        };
        let count = targets.len();
        for idx in targets {
            self.set_graph_pivot(idx, preset);
        }
        self.set_status(
            format!(
                "Applied {} pivot to {} selected graph(s)",
                preset.label(),
                count
            ),
            false,
        );
    }

    pub fn remove_selected_graphs(&mut self) {
        let mut to_remove: Vec<usize> = if !self.selected_indices.is_empty() {
            self.selected_indices
                .iter()
                .copied()
                .filter(|&i| i < self.atlas.graphs.len())
                .collect()
        } else if let Some(idx) = self.selected_idx {
            if idx < self.atlas.graphs.len() {
                vec![idx]
            } else {
                Vec::new()
            }
        } else {
            Vec::new()
        };
        if to_remove.is_empty() {
            return;
        }
        to_remove.sort_unstable();
        to_remove.dedup();
        let first_removed = to_remove[0];
        let count = to_remove.len();
        let single_id = if count == 1 {
            Some(self.atlas.graphs[first_removed].id)
        } else {
            None
        };
        for &idx in to_remove.iter().rev() {
            self.atlas.graphs.remove(idx);
        }
        self.selected_indices.clear();
        if self.atlas.graphs.is_empty() {
            self.selected_idx = None;
            self.selection_anchor = None;
        } else {
            let next = first_removed.min(self.atlas.graphs.len() - 1);
            self.selected_idx = Some(next);
            self.selected_indices.insert(next);
            self.selection_anchor = Some(next);
        }
        self.anim_start_idx = self
            .anim_start_idx
            .min(self.atlas.graphs.len().saturating_sub(1));
        self.anim_end_idx = self
            .anim_end_idx
            .min(self.atlas.graphs.len().saturating_sub(1));
        self.dirty = true;
        if let Some(id) = single_id {
            self.set_status(format!("Removed graph #{id}"), false);
        } else {
            self.set_status(format!("Removed {count} graphs"), false);
        }
    }

    fn duplicate_graph(&mut self, idx: usize) {
        let Some(mut cloned) = self.atlas.graphs.get(idx).cloned() else {
            return;
        };
        cloned.id = self.atlas.next_id();
        let base = cloned
            .alias
            .clone()
            .unwrap_or_else(|| format!("graph_{}", cloned.id));
        cloned.alias = Some(self.atlas.unique_alias(&base));
        let insert_at = (idx + 1).min(self.atlas.graphs.len());
        self.atlas.graphs.insert(insert_at, cloned);
        self.select_single(insert_at);
        self.dirty = true;
        self.set_status("Duplicated graph", false);
    }

    fn move_graph(&mut self, idx: usize, delta: isize) {
        let target = idx as isize + delta;
        if target < 0 || (target as usize) >= self.atlas.graphs.len() {
            return;
        }
        let t = target as usize;
        self.atlas.graphs.swap(idx, t);
        self.select_single(t);
        self.dirty = true;
    }

    fn remove_graph(&mut self, idx: usize) {
        if idx >= self.atlas.graphs.len() {
            return;
        }
        let removed_id = self.atlas.graphs[idx].id;
        self.atlas.graphs.remove(idx);
        self.selected_indices.clear();
        if self.atlas.graphs.is_empty() {
            self.selected_idx = None;
            self.selection_anchor = None;
        } else {
            let next = idx.min(self.atlas.graphs.len() - 1);
            self.selected_idx = Some(next);
            self.selected_indices.insert(next);
            self.selection_anchor = Some(next);
        }
        self.anim_start_idx = self
            .anim_start_idx
            .min(self.atlas.graphs.len().saturating_sub(1));
        self.anim_end_idx = self
            .anim_end_idx
            .min(self.atlas.graphs.len().saturating_sub(1));
        self.dirty = true;
        self.set_status(format!("Removed graph #{removed_id}"), false);
    }

    pub fn ui(&mut self, ui: &mut Ui) -> Vec<FpgEditorAction> {
        let mut actions = Vec::new();
        self.check_hot_reload();

        // Keyboard shortcuts: Ctrl+S to save, Del to remove selected, Escape to collapse multi-select
        let ctrl = ui.input(|i| i.modifiers.ctrl || i.modifiers.mac_cmd);
        if ctrl && ui.input(|i| i.key_pressed(egui::Key::S)) {
            if let Err(e) = self.save() {
                self.set_status(e, true);
            }
        }
        if !ui.ctx().wants_keyboard_input() && !self.show_slicer_modal && !self.show_new_sprite_modal
        {
            if ui.input(|i| i.key_pressed(egui::Key::Delete)) && !self.selected_indices.is_empty() {
                self.remove_selected_graphs();
            } else if ui.input(|i| i.key_pressed(egui::Key::Escape))
                && self.selected_indices.len() > 1
            {
                if let Some(primary) = self.selected_idx {
                    self.select_single(primary);
                } else {
                    self.selected_indices.clear();
                }
            }
        }

        // Drag & drop PNG files from OS directly onto the FPG editor
        let dropped: Vec<PathBuf> = ui.ctx().input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .filter(|p| {
                    p.extension()
                        .and_then(|s| s.to_str())
                        .map(|s| s.eq_ignore_ascii_case("png"))
                        .unwrap_or(false)
                })
                .collect()
        });
        if !dropped.is_empty() {
            if self.import_external_images(&dropped) {
                actions.push(FpgEditorAction::FilesChanged);
            }
        }

        // Advance animation preview
        if self.anim_playing && !self.atlas.graphs.is_empty() {
            let interval = 1.0 / self.anim_fps.max(1.0);
            if self.anim_last_tick.elapsed().as_secs_f32() >= interval {
                self.anim_last_tick = Instant::now();
                let max_idx = self.atlas.graphs.len() - 1;
                let start = self.anim_start_idx.min(max_idx);
                let end = self.anim_end_idx.min(max_idx).max(start);
                if start == end {
                    self.anim_current_idx = start;
                } else if self.anim_ping_pong {
                    if self.anim_current_idx < start || self.anim_current_idx > end {
                        self.anim_current_idx = start;
                        self.anim_dir_forward = true;
                    } else if self.anim_dir_forward {
                        if self.anim_current_idx >= end {
                            self.anim_dir_forward = false;
                            self.anim_current_idx = end.saturating_sub(1);
                        } else {
                            self.anim_current_idx += 1;
                        }
                    } else if self.anim_current_idx <= start {
                        self.anim_dir_forward = true;
                        self.anim_current_idx = start + 1;
                    } else {
                        self.anim_current_idx -= 1;
                    }
                } else if self.anim_current_idx < start || self.anim_current_idx >= end {
                    self.anim_current_idx = start;
                } else {
                    self.anim_current_idx += 1;
                }
                if self.anim_sync_selection {
                    self.selected_idx = Some(self.anim_current_idx);
                }
            }
            ui.ctx().request_repaint();
        }

        // Preload textures for referenced images so thumbnails and validation have dimensions
        let referenced_imgs: Vec<String> = self
            .atlas
            .graphs
            .iter()
            .map(|g| g.image.clone())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        for img_rel in &referenced_imgs {
            let _ = self.ensure_image(ui.ctx(), img_rel);
        }

        let dims_map = self.cached_dims_map();
        let validation = self.atlas.validate(&self.fpg_dir, &dims_map);
        let unregistered = self.unregistered_pngs();

        // 1. Top Toolbar
        self.render_toolbar(ui, &validation, &mut actions);

        // 2. Main 3-pane resizable workspace (Left Browser | Center Canvas | Right Inspector)
        let workspace_rect = ui.available_rect_before_wrap();
        let panel_salt = format!("fpg_workspace_{}", self.fpg_dir.display());
        let mut left_w = self.left_panel_width;
        let mut right_w = self.right_panel_width;

        let mut pane_ctx = (self, &mut actions);
        theme::show_resizable_3pane(
            ui,
            &panel_salt,
            &mut left_w,
            170.0..=520.0,
            &mut right_w,
            230.0..=520.0,
            220.0,
            &mut pane_ctx,
            |(ed, acts), ui| ed.render_left_browser(ui, &validation, &unregistered, acts),
            |(ed, acts), ui| ed.render_center_canvas(ui, acts),
            |(ed, acts), ui| ed.render_right_inspector(ui, &validation, &unregistered, acts),
        );
        pane_ctx.0.left_panel_width = left_w;
        pane_ctx.0.right_panel_width = right_w;
        let this = pane_ctx.0;

        // Visual Drop Overlay when dragging external files over window
        let hovering_files = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        if hovering_files {
            let painter = ui.ctx().layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("fpg_drop_overlay"),
            ));
            painter.rect_filled(
                workspace_rect,
                Rounding::same(8.0),
                Color32::from_rgba_unmultiplied(0x63, 0x66, 0xF1, 42),
            );
            painter.rect_stroke(
                workspace_rect.shrink(4.0),
                Rounding::same(8.0),
                Stroke::new(2.0_f32, theme::ACCENT_HOVER),
            );
            painter.text(
                workspace_rect.center(),
                egui::Align2::CENTER_CENTER,
                "Drop PNG file(s) here to import into FPG",
                egui::FontId::proportional(16.0),
                Color32::WHITE,
            );
        }

        // 3. Modals
        this.render_slicer_modal(ui.ctx(), &mut actions);
        this.render_new_sprite_modal(ui.ctx(), &mut actions);

        actions
    }

    fn render_toolbar(
        &mut self,
        ui: &mut Ui,
        validation: &FpgValidation,
        actions: &mut Vec<FpgEditorAction>,
    ) {
        egui::Frame::none()
            .fill(theme::BG_ELEVATED)
            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    theme::badge(ui, "FPG", theme::PURPLE);
                    let lib_name = self.atlas.name.clone().unwrap_or_else(|| {
                        self.fpg_dir
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string()
                    });
                    ui.label(
                        egui::RichText::new(lib_name)
                            .strong()
                            .size(13.5)
                            .color(theme::TEXT_PRIMARY),
                    );
                    theme::badge(
                        ui,
                        &format!("{} graphs", self.atlas.graphs.len()),
                        theme::INFO,
                    );
                    if self.dirty {
                        theme::badge(ui, "Unsaved", theme::WARNING);
                    }
                    let issues = validation.issue_count();
                    if issues > 0 {
                        let resp = theme::subtle_pill_button(
                            ui,
                            &format!("! {issues} issue{}", if issues == 1 { "" } else { "s" }),
                            theme::DANGER,
                        )
                        .on_hover_text("Click to view diagnostics in FPG File properties");
                        if resp.clicked() {
                            self.inspector_tab = InspectorTab::Library;
                        }
                    }

                    ui.separator();

                    if theme::pill_button(ui, "+ Import PNG…", theme::ACCENT, Color32::WHITE)
                        .on_hover_text(
                            "Pick one or more PNG images from disk (copied into this .dfpg folder)",
                        )
                        .clicked()
                    {
                        actions.push(FpgEditorAction::PickImagesToImport);
                    }

                    if theme::subtle_pill_button(ui, "+ New Sprite", theme::PURPLE)
                        .on_hover_text("Create a blank PNG sprite and edit it in Pixel Art")
                        .clicked()
                    {
                        let next_id = self.atlas.next_id();
                        let alias = self.atlas.unique_alias(&format!("sprite_{next_id}"));
                        self.new_sprite_name = format!("{alias}.png");
                        self.new_sprite_alias = alias;
                        self.new_sprite_error.clear();
                        self.show_new_sprite_modal = true;
                    }

                    if theme::subtle_pill_button(ui, "Slice Sheet", theme::INFO)
                        .on_hover_text("Slice a spritesheet into multiple graphs with live preview")
                        .clicked()
                    {
                        self.slicer_params.start_id = self.atlas.next_id();
                        if self.slicer_png.is_empty() {
                            if let Some(first) = self.folder_pngs.first() {
                                self.slicer_png = first.clone();
                            }
                        }
                        self.show_slicer_modal = true;
                    }

                    let props_active = self.inspector_tab == InspectorTab::Library;
                    if ui
                        .selectable_label(props_active, "FPG Properties")
                        .on_hover_text("Edit FPG name, version, folder files, and batch tools")
                        .clicked()
                    {
                        self.inspector_tab = if props_active {
                            InspectorTab::Sprite
                        } else {
                            InspectorTab::Library
                        };
                    }

                    ui.separator();

                    let save_resp = if self.dirty {
                        theme::pill_button(ui, "Save", theme::SUCCESS, Color32::BLACK)
                    } else {
                        theme::subtle_pill_button(ui, "Save", theme::TEXT_SECONDARY)
                    };
                    if save_resp
                        .on_hover_text("Save atlas.json (Ctrl+S)")
                        .clicked()
                    {
                        if let Err(e) = self.save() {
                            self.set_status(e, true);
                        }
                    }

                    if ui
                        .button("↻")
                        .on_hover_text("Reload PNG textures & rescan folder")
                        .clicked()
                    {
                        self.textures.clear();
                        self.refresh_folder_pngs();
                        self.set_status("Reloaded PNGs & rescanned folder", false);
                    }

                    if !self.status_msg.is_empty() {
                        let col = if self.status_is_error {
                            theme::DANGER
                        } else {
                            theme::TEXT_SECONDARY
                        };
                        ui.label(egui::RichText::new(&self.status_msg).color(col).size(11.5));
                    }
                });
            });
    }

    fn render_left_browser(
        &mut self,
        ui: &mut Ui,
        validation: &FpgValidation,
        unregistered: &[String],
        actions: &mut Vec<FpgEditorAction>,
    ) {
        // Search + Grid/List view toggle
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .selectable_label(self.view_mode == BrowserViewMode::List, "List")
                    .on_hover_text("Compact list view")
                    .clicked()
                {
                    self.view_mode = BrowserViewMode::List;
                }
                if ui
                    .selectable_label(self.view_mode == BrowserViewMode::Grid, "Grid")
                    .on_hover_text("Thumbnail grid view")
                    .clicked()
                {
                    self.view_mode = BrowserViewMode::Grid;
                }
                if !self.search_query.is_empty() && ui.small_button("×").clicked() {
                    self.search_query.clear();
                }
                let search_w = ui.available_width().max(40.0);
                ui.add_sized(
                    [search_w, 24.0],
                    egui::TextEdit::singleline(&mut self.search_query).hint_text("Filter #id, alias…"),
                );
            });
        });

        // Banner for unregistered PNGs detected inside .dfpg/
        if !unregistered.is_empty() {
            ui.add_space(6.0);
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 22))
                .stroke(Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(0x38, 0xBD, 0xF8, 85),
                ))
                .rounding(egui::Rounding::same(6.0))
                .inner_margin(egui::Margin::symmetric(8.0, 6.0))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!(
                                "{} unregistered PNG{} in folder",
                                unregistered.len(),
                                if unregistered.len() == 1 { "" } else { "s" }
                            ))
                            .color(theme::INFO)
                            .size(11.5)
                            .strong(),
                        );
                        if ui.small_button("+ Add All").clicked() {
                            self.import_all_unregistered();
                        }
                        if ui.small_button("Inspect").clicked() {
                            self.inspector_tab = InspectorTab::Library;
                        }
                    });
                });
        }

        ui.add_space(6.0);

        let query = self.search_query.trim().to_lowercase();
        let filtered_indices: Vec<usize> = self
            .atlas
            .graphs
            .iter()
            .enumerate()
            .filter(|(_, g)| {
                if query.is_empty() {
                    return true;
                }
                let id_str = format!("#{}", g.id);
                id_str.contains(&query)
                    || g.id.to_string().contains(&query)
                    || g.alias
                        .as_deref()
                        .unwrap_or("")
                        .to_lowercase()
                        .contains(&query)
                    || g.image.to_lowercase().contains(&query)
            })
            .map(|(i, _)| i)
            .collect();

        if self.atlas.graphs.is_empty() {
            ui.add_space(16.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    egui::RichText::new("No sprites yet")
                        .strong()
                        .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new("Import PNGs, create a blank sprite, or drop files here.")
                        .size(11.5)
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(8.0);
                if theme::pill_button(ui, "+ Import PNG…", theme::ACCENT, Color32::WHITE).clicked()
                {
                    actions.push(FpgEditorAction::PickImagesToImport);
                }
            });
            return;
        }

        if filtered_indices.is_empty() {
            ui.label(
                egui::RichText::new("No graphs match your filter.")
                    .color(theme::TEXT_MUTED)
                    .italics(),
            );
            return;
        }

        // Ctrl+A selects all currently filtered graphs
        if !ui.ctx().wants_keyboard_input()
            && !self.show_slicer_modal
            && !self.show_new_sprite_modal
            && ui.input(|i| (i.modifiers.ctrl || i.modifiers.mac_cmd) && i.key_pressed(egui::Key::A))
        {
            self.select_all_visible(&filtered_indices);
        }

        // Keep selected_indices pruned to valid bounds
        let total_graphs = self.atlas.graphs.len();
        self.selected_indices.retain(|&i| i < total_graphs);
        if self.selected_indices.is_empty() {
            if let Some(primary) = self.selected_idx.filter(|&i| i < total_graphs) {
                self.selected_indices.insert(primary);
            }
        }

        // Multi-selection bulk action bar
        let sel_count = self.selected_indices.len();
        if sel_count > 1 {
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(0x63, 0x66, 0xF1, 26))
                .stroke(Stroke::new(
                    1.0_f32,
                    Color32::from_rgba_unmultiplied(0x63, 0x66, 0xF1, 110),
                ))
                .rounding(egui::Rounding::same(6.0))
                .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        theme::badge(ui, &format!("{sel_count} selected"), theme::ACCENT);
                        if ui
                            .small_button("All")
                            .on_hover_text("Select all visible graphs (Ctrl+A)")
                            .clicked()
                        {
                            self.select_all_visible(&filtered_indices);
                        }
                        if ui
                            .small_button("Center Pivot")
                            .on_hover_text("Set pivot (#0) to center for all selected graphs")
                            .clicked()
                        {
                            self.apply_pivot_selected(PivotPreset::Center);
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new(format!("Delete ({sel_count})"))
                                        .color(Color32::WHITE)
                                        .size(11.5)
                                        .strong(),
                                )
                                .fill(theme::DANGER),
                            )
                            .on_hover_text("Remove all selected graphs (Del)")
                            .clicked()
                        {
                            self.remove_selected_graphs();
                        }
                    });
                });
            ui.add_space(5.0);
        } else {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Ctrl/Shift+Click: multi-select")
                        .size(10.5)
                        .color(theme::TEXT_MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("Select All")
                        .on_hover_text("Select all visible graphs (Ctrl+A)")
                        .clicked()
                    {
                        self.select_all_visible(&filtered_indices);
                    }
                });
            });
            ui.add_space(3.0);
        }

        let mut ctx_duplicate: Option<usize> = None;
        let mut ctx_remove: Option<usize> = None;
        let mut ctx_remove_selected = false;
        let mut ctx_center_pivot_selected = false;
        let mut ctx_move: Option<(usize, isize)> = None;
        let mut ctx_center_pivot: Option<usize> = None;
        let mut ctx_open_pixel: Option<PathBuf> = None;
        let mut clicked_graph: Option<(usize, bool, bool)> = None;

        let total_graphs = self.atlas.graphs.len();
        let (mod_ctrl, mod_shift) = ui.input(|i| {
            (
                i.modifiers.ctrl || i.modifiers.mac_cmd,
                i.modifiers.shift,
            )
        });
        let sel_count_now = self.selected_indices.len();
        egui::ScrollArea::vertical()
            .id_salt("fpg_gallery_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| match self.view_mode {
                BrowserViewMode::Grid => {
                    let avail_w = ui.available_width().max(80.0);
                    let cols = ((avail_w + 6.0) / 86.0).floor().max(1.0) as usize;
                    let card_w = ((avail_w - (cols.saturating_sub(1) as f32 * 6.0)) / cols as f32)
                        .floor()
                        .max(54.0);
                    let card_h = card_w + 22.0;

                    for row in filtered_indices.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            for &idx in row {
                                let Some(g) = self.atlas.graphs.get(idx) else {
                                    continue;
                                };
                                let selected = self.selected_indices.contains(&idx);
                                let is_primary = self.selected_idx == Some(idx);
                                let dup_id = validation.duplicate_ids.contains(&g.id);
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
                                let border = if is_primary {
                                    Stroke::new(1.8_f32, theme::ACCENT_HOVER)
                                } else if selected {
                                    Stroke::new(1.5_f32, theme::ACCENT)
                                } else if dup_id {
                                    Stroke::new(1.2_f32, theme::DANGER)
                                } else {
                                    Stroke::new(1.0_f32, theme::BORDER)
                                };
                                let painter = ui.painter();
                                painter.rect(rect, 6.0, bg, border);

                                // Thumbnail area
                                let thumb_rect = Rect::from_min_max(
                                    Pos2::new(rect.left() + 5.0, rect.top() + 5.0),
                                    Pos2::new(rect.right() - 5.0, rect.bottom() - 24.0),
                                );
                                theme::draw_checkerboard(ui.ctx(), painter, thumb_rect, 6.0);
                                if let Some(cached) = self.textures.get(&g.image) {
                                    let (uv, sw, sh) =
                                        Self::graph_uv(g, cached.width, cached.height);
                                    let fitted = fit_aspect_rect(
                                        thumb_rect.shrink(3.0),
                                        sw as f32,
                                        sh as f32,
                                    );
                                    painter.image(
                                        cached.texture.id(),
                                        fitted,
                                        uv,
                                        Color32::WHITE,
                                    );
                                } else {
                                    painter.text(
                                        thumb_rect.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "?",
                                        egui::FontId::proportional(16.0),
                                        theme::WARNING,
                                    );
                                }

                                // Top-left #ID pill
                                let id_text = format!("#{}", g.id);
                                let id_bg = if dup_id {
                                    theme::DANGER
                                } else if selected {
                                    theme::ACCENT
                                } else {
                                    Color32::from_rgba_unmultiplied(0x0D, 0x10, 0x17, 215)
                                };
                                let id_rect = Rect::from_min_size(
                                    Pos2::new(rect.left() + 4.0, rect.top() + 4.0),
                                    Vec2::new((id_text.len() as f32 * 6.5 + 8.0).min(card_w - 8.0), 15.0),
                                );
                                painter.rect_filled(id_rect, 4.0, id_bg);
                                painter.text(
                                    id_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    id_text,
                                    egui::FontId::monospace(10.0),
                                    Color32::WHITE,
                                );

                                // Bottom alias label
                                let caption = g
                                    .alias
                                    .as_deref()
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or(&g.image);
                                let clipped = truncate_str(caption, 11);
                                painter.text(
                                    Pos2::new(rect.center().x, rect.bottom() - 11.0),
                                    egui::Align2::CENTER_CENTER,
                                    clipped,
                                    egui::FontId::proportional(11.0),
                                    if selected {
                                        theme::TEXT_PRIMARY
                                    } else {
                                        theme::TEXT_SECONDARY
                                    },
                                );

                                if resp.clicked() {
                                    clicked_graph = Some((idx, mod_ctrl, mod_shift));
                                }
                                let hover_tip = format!(
                                    "#{}  {}\nImage: {}\nClick: Select • Ctrl+Click: Toggle • Shift+Click: Range",
                                    g.id,
                                    g.alias.as_deref().unwrap_or("(no alias)"),
                                    g.image
                                );
                                let img_full = self.fpg_dir.join(&g.image);
                                resp.on_hover_text(hover_tip).context_menu(|ui| {
                                    if selected && sel_count_now > 1 {
                                        if ui
                                            .button(format!(
                                                "Center Pivot (#0) on {sel_count_now} Selected"
                                            ))
                                            .clicked()
                                        {
                                            ctx_center_pivot_selected = true;
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui
                                            .button(
                                                egui::RichText::new(format!(
                                                    "Remove {sel_count_now} Selected Graphs"
                                                ))
                                                .color(theme::DANGER),
                                            )
                                            .clicked()
                                        {
                                            ctx_remove_selected = true;
                                            ui.close_menu();
                                        }
                                    } else {
                                        if ui.button("Edit PNG in Pixel Art").clicked() {
                                            ctx_open_pixel = Some(img_full.clone());
                                            ui.close_menu();
                                        }
                                        if ui.button("Center Pivot (#0)").clicked() {
                                            ctx_center_pivot = Some(idx);
                                            ui.close_menu();
                                        }
                                        if ui.button("Duplicate Graph").clicked() {
                                            ctx_duplicate = Some(idx);
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui
                                            .add_enabled(idx > 0, egui::Button::new("Move Up"))
                                            .clicked()
                                        {
                                            ctx_move = Some((idx, -1));
                                            ui.close_menu();
                                        }
                                        if ui
                                            .add_enabled(
                                                idx + 1 < total_graphs,
                                                egui::Button::new("Move Down"),
                                            )
                                            .clicked()
                                        {
                                            ctx_move = Some((idx, 1));
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui
                                            .button(
                                                egui::RichText::new("Remove Graph")
                                                    .color(theme::DANGER),
                                            )
                                            .clicked()
                                        {
                                            ctx_remove = Some(idx);
                                            ui.close_menu();
                                        }
                                    }
                                });
                            }
                        });
                        ui.add_space(6.0);
                    }
                }
                BrowserViewMode::List => {
                    for &idx in &filtered_indices {
                        let Some(g) = self.atlas.graphs.get(idx) else {
                            continue;
                        };
                        let selected = self.selected_indices.contains(&idx);
                        let is_primary = self.selected_idx == Some(idx);
                        let dup_id = validation.duplicate_ids.contains(&g.id);
                        let row_w = ui.available_width();
                        let (rect, resp) =
                            ui.allocate_exact_size(Vec2::new(row_w, 34.0), Sense::click());
                        let bg = if selected {
                            theme::BG_ACTIVE
                        } else if resp.hovered() {
                            theme::BG_HOVER
                        } else {
                            theme::BG_ELEVATED
                        };
                        let border = if is_primary {
                            Stroke::new(1.5_f32, theme::ACCENT_HOVER)
                        } else if selected {
                            Stroke::new(1.2_f32, theme::ACCENT)
                        } else {
                            Stroke::new(1.0_f32, theme::BORDER)
                        };
                        let painter = ui.painter();
                        painter.rect(rect, 5.0, bg, border);

                        // Mini 26x26 thumbnail
                        let thumb_rect = Rect::from_min_size(
                            Pos2::new(rect.left() + 4.0, rect.top() + 4.0),
                            Vec2::splat(26.0),
                        );
                        theme::draw_checkerboard(ui.ctx(), painter, thumb_rect, 5.0);
                        let mut size_str = String::new();
                        if let Some(cached) = self.textures.get(&g.image) {
                            let (uv, sw, sh) = Self::graph_uv(g, cached.width, cached.height);
                            size_str = format!("{sw}×{sh}");
                            let fitted =
                                fit_aspect_rect(thumb_rect.shrink(1.0), sw as f32, sh as f32);
                            painter.image(cached.texture.id(), fitted, uv, Color32::WHITE);
                        }

                        // #ID
                        let id_col = if dup_id { theme::DANGER } else { theme::INFO };
                        painter.text(
                            Pos2::new(thumb_rect.right() + 8.0, rect.top() + 9.0),
                            egui::Align2::LEFT_TOP,
                            format!("#{}", g.id),
                            egui::FontId::monospace(11.5),
                            id_col,
                        );

                        // Alias / filename
                        let title = g
                            .alias
                            .as_deref()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&g.image);
                        painter.text(
                            Pos2::new(thumb_rect.right() + 46.0, rect.top() + 9.0),
                            egui::Align2::LEFT_TOP,
                            truncate_str(title, 18),
                            egui::FontId::proportional(12.0),
                            theme::TEXT_PRIMARY,
                        );

                        // Right-aligned size
                        if !size_str.is_empty() {
                            painter.text(
                                Pos2::new(rect.right() - 8.0, rect.center().y),
                                egui::Align2::RIGHT_CENTER,
                                size_str,
                                egui::FontId::monospace(10.0),
                                theme::TEXT_MUTED,
                            );
                        }

                        if resp.clicked() {
                            clicked_graph = Some((idx, mod_ctrl, mod_shift));
                        }
                        let img_full = self.fpg_dir.join(&g.image);
                        resp.context_menu(|ui| {
                            if selected && sel_count_now > 1 {
                                if ui
                                    .button(format!(
                                        "Center Pivot (#0) on {sel_count_now} Selected"
                                    ))
                                    .clicked()
                                {
                                    ctx_center_pivot_selected = true;
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui
                                    .button(
                                        egui::RichText::new(format!(
                                            "Remove {sel_count_now} Selected Graphs"
                                        ))
                                        .color(theme::DANGER),
                                    )
                                    .clicked()
                                {
                                    ctx_remove_selected = true;
                                    ui.close_menu();
                                }
                            } else {
                                if ui.button("Edit PNG in Pixel Art").clicked() {
                                    ctx_open_pixel = Some(img_full.clone());
                                    ui.close_menu();
                                }
                                if ui.button("Center Pivot (#0)").clicked() {
                                    ctx_center_pivot = Some(idx);
                                    ui.close_menu();
                                }
                                if ui.button("Duplicate Graph").clicked() {
                                    ctx_duplicate = Some(idx);
                                    ui.close_menu();
                                }
                                if ui
                                    .button(egui::RichText::new("Remove Graph").color(theme::DANGER))
                                    .clicked()
                                {
                                    ctx_remove = Some(idx);
                                    ui.close_menu();
                                }
                            }
                        });
                        ui.add_space(4.0);
                    }
                }
            });

        if let Some((idx, ctrl, shift)) = clicked_graph {
            self.handle_graph_click(idx, &filtered_indices, ctrl, shift);
        }
        if let Some(p) = ctx_open_pixel {
            actions.push(FpgEditorAction::OpenImageInPixelArt(p));
        }
        if ctx_center_pivot_selected {
            self.apply_pivot_selected(PivotPreset::Center);
        }
        if let Some(idx) = ctx_center_pivot {
            self.set_graph_pivot(idx, PivotPreset::Center);
        }
        if let Some(idx) = ctx_duplicate {
            self.duplicate_graph(idx);
        }
        if let Some((idx, d)) = ctx_move {
            self.move_graph(idx, d);
        }
        if ctx_remove_selected {
            self.remove_selected_graphs();
        } else if let Some(idx) = ctx_remove {
            self.remove_graph(idx);
        }
    }

    fn render_center_canvas(&mut self, ui: &mut Ui, actions: &mut Vec<FpgEditorAction>) {
        if self.atlas.graphs.is_empty() {
            ui.centered_and_justified(|ui| {
                theme::card_frame().show(ui, |ui| {
                    ui.set_max_width(420.0);
                    ui.vertical_centered(|ui| {
                        ui.add_space(8.0);
                        theme::badge(ui, "EMPTY FPG LIBRARY", theme::PURPLE);
                        ui.add_space(8.0);
                        ui.label(
                            egui::RichText::new("Start adding sprites to this FPG")
                                .size(16.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(
                                "Import existing PNG files, slice a spritesheet visually, draw a new sprite in Pixel Art, or drag & drop PNGs directly onto this window.",
                            )
                            .size(12.0)
                            .color(theme::TEXT_SECONDARY),
                        );
                        ui.add_space(14.0);
                        ui.horizontal_wrapped(|ui| {
                            if theme::pill_button(
                                ui,
                                "+ Import PNG Images…",
                                theme::ACCENT,
                                Color32::WHITE,
                            )
                            .clicked()
                            {
                                actions.push(FpgEditorAction::PickImagesToImport);
                            }
                            if theme::subtle_pill_button(ui, "+ New Blank Sprite", theme::PURPLE)
                                .clicked()
                            {
                                self.new_sprite_name = "sprite_1.png".to_string();
                                self.new_sprite_alias = "sprite_1".to_string();
                                self.new_sprite_error.clear();
                                self.show_new_sprite_modal = true;
                            }
                            if theme::subtle_pill_button(ui, "Slice Spritesheet", theme::INFO)
                                .clicked()
                            {
                                self.show_slicer_modal = true;
                            }
                        });
                        ui.add_space(8.0);
                    });
                });
            });
            return;
        }

        let Some(idx) = self.selected_idx else {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new("Select a sprite from the gallery on the left.")
                        .color(theme::TEXT_MUTED),
                );
            });
            return;
        };

        let Some(graph) = self.atlas.graphs.get(idx).cloned() else {
            return;
        };

        let tex_info = self.ensure_image(ui.ctx(), &graph.image);

        // Canvas header bar
        egui::Frame::none()
            .fill(theme::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .rounding(egui::Rounding::same(6.0))
            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let alias_display = graph
                        .alias
                        .as_deref()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("(unnamed)");
                    ui.label(
                        egui::RichText::new(format!("#{}  {}", graph.id, alias_display))
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    if let Some((_, iw, ih)) = tex_info {
                        let (_, _, sw, sh) = Self::graph_src_rect(&graph, iw, ih);
                        theme::badge(ui, &format!("{sw}×{sh} px"), theme::TEXT_SECONDARY);
                    }
                    ui.separator();

                    if theme::subtle_pill_button(ui, "Edit Pixels", theme::WARNING)
                        .on_hover_text("Open this PNG in the integrated Pixel Art editor")
                        .clicked()
                    {
                        actions.push(FpgEditorAction::OpenImageInPixelArt(
                            self.fpg_dir.join(&graph.image),
                        ));
                    }

                    ui.separator();
                    if ui.small_button("−").clicked() {
                        self.zoom = (self.zoom - 2.0).clamp(1.0, 32.0);
                    }
                    ui.label(
                        egui::RichText::new(format!("{:.0}×", self.zoom))
                            .monospace()
                            .size(11.5)
                            .color(theme::TEXT_SECONDARY),
                    );
                    if ui.small_button("+").clicked() {
                        self.zoom = (self.zoom + 2.0).clamp(1.0, 32.0);
                    }
                    if ui
                        .small_button("Fit")
                        .on_hover_text("Auto-fit sprite to canvas")
                        .clicked()
                    {
                        self.pending_fit_zoom = true;
                    }
                    ui.checkbox(&mut self.show_grid, "Grid");
                    ui.checkbox(&mut self.show_checker, "Checker");
                });
            });

        ui.add_space(6.0);

        // Quick Control Point pill strip
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("Control Point:")
                    .size(11.5)
                    .color(theme::TEXT_SECONDARY),
            );
            let mut cp_ids: Vec<u32> = graph.control_points.iter().map(|c| c.id).collect();
            if !cp_ids.contains(&0) {
                cp_ids.insert(0, 0);
            }
            cp_ids.sort_unstable();
            cp_ids.dedup();

            for cp_id in cp_ids {
                let is_active = self.active_cp_id == cp_id;
                let col = if cp_id == 0 {
                    theme::SUCCESS
                } else {
                    theme::WARNING
                };
                let label = if cp_id == 0 {
                    "#0 Pivot".to_string()
                } else {
                    format!("#{cp_id}")
                };
                let resp = if is_active {
                    theme::pill_button(ui, &label, col, Color32::BLACK)
                } else {
                    theme::subtle_pill_button(ui, &label, col)
                };
                if resp.clicked() {
                    self.active_cp_id = cp_id;
                }
            }

            if ui
                .small_button("+ Point")
                .on_hover_text("Add a new custom control point (e.g. weapon muzzle, feet, hand)")
                .clicked()
            {
                let next_cp = next_free_cp_id(&graph.control_points);
                let (dw, dh) = tex_info
                    .map(|(_, iw, ih)| {
                        let (_, _, sw, sh) = Self::graph_src_rect(&graph, iw, ih);
                        (sw, sh)
                    })
                    .unwrap_or((16, 16));
                if let Some(g_mut) = self.atlas.graphs.get_mut(idx) {
                    set_or_insert_cp(g_mut, next_cp, (dw / 2) as i32, (dh / 2) as i32);
                    self.active_cp_id = next_cp;
                    self.dirty = true;
                }
            }
        });

        ui.add_space(6.0);

        // Main Interactive Canvas Viewport
        let Some((tex_id, img_w, img_h)) = tex_info else {
            theme::card_frame().show(ui, |ui| {
                ui.colored_label(
                    theme::DANGER,
                    format!("Image file not found: {}", graph.image),
                );
                ui.add_space(6.0);
                if theme::pill_button(ui, "Choose Replacement PNG…", theme::ACCENT, Color32::WHITE)
                    .clicked()
                {
                    actions.push(FpgEditorAction::PickReplaceImage(idx));
                }
            });
            return;
        };

        let (uv, src_w, src_h) = Self::graph_uv(&graph, img_w, img_h);

        let avail = ui.available_size();
        let footer_h = 24.0;
        let viewport_h = (avail.y - footer_h - 6.0).max(120.0);

        if self.pending_fit_zoom {
            let max_w = (avail.x - 40.0).max(64.0);
            let max_h = (viewport_h - 40.0).max(64.0);
            let fit = (max_w / src_w.max(1) as f32)
                .min(max_h / src_h.max(1) as f32)
                .floor()
                .clamp(1.0, 24.0);
            self.zoom = fit;
            self.pending_fit_zoom = false;
        }

        let mut hovered_pixel: Option<(i32, i32)> = None;

        egui::Frame::none()
            .fill(theme::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .rounding(egui::Rounding::same(6.0))
            .show(ui, |ui| {
                ui.set_min_size(Vec2::new(avail.x.max(100.0), viewport_h));
                egui::ScrollArea::both()
                    .id_salt("fpg_canvas_scroll")
                    .max_height(viewport_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let canvas_size =
                            Vec2::new(src_w as f32 * self.zoom, src_h as f32 * self.zoom);
                        let pad_x = ((ui.available_width() - canvas_size.x) * 0.5).max(16.0);
                        let pad_y = ((viewport_h - canvas_size.y) * 0.5).max(16.0);

                        ui.add_space(pad_y);
                        ui.horizontal(|ui| {
                            ui.add_space(pad_x);
                            let (rect, resp) =
                                ui.allocate_exact_size(canvas_size, Sense::click_and_drag());

                            // Mouse wheel zoom when hovering canvas (Ctrl+Wheel always, or plain wheel when sprite fits)
                            if resp.hovered() {
                                let (scroll_y, ctrl_held) = ui.input(|i| {
                                    (i.smooth_scroll_delta.y, i.modifiers.ctrl || i.modifiers.mac_cmd)
                                });
                                let fits_viewport =
                                    canvas_size.x <= avail.x && canvas_size.y <= viewport_h;
                                if (ctrl_held || fits_viewport) && scroll_y.abs() > 1.0 {
                                    let step = if scroll_y > 0.0 { 1.0 } else { -1.0 };
                                    self.zoom = (self.zoom + step).clamp(1.0, 32.0);
                                }
                            }

                            let painter = ui.painter_at(rect);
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

                            painter.image(tex_id, rect, uv, Color32::WHITE);

                            // Pixel grid overlay (viewport-clipped for 60 FPS)
                            if self.show_grid && self.zoom >= 5.0 {
                                let visible = rect.intersect(painter.clip_rect());
                                if visible.is_positive() {
                                    let grid_stroke = Stroke::new(
                                        1.0_f32,
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 20),
                                    );
                                    let x_start = ((visible.left() - rect.left()) / self.zoom)
                                        .floor()
                                        .max(0.0)
                                        as u32;
                                    let x_end = ((visible.right() - rect.left()) / self.zoom)
                                        .ceil()
                                        .min(src_w as f32)
                                        as u32;
                                    let y_start = ((visible.top() - rect.top()) / self.zoom)
                                        .floor()
                                        .max(0.0)
                                        as u32;
                                    let y_end = ((visible.bottom() - rect.top()) / self.zoom)
                                        .ceil()
                                        .min(src_h as f32)
                                        as u32;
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

                            painter.rect_stroke(
                                rect,
                                0.0,
                                Stroke::new(1.0_f32, theme::BORDER_STRONG),
                            );

                            // Hover pixel reticle
                            if let Some(pos) = resp.hover_pos() {
                                if rect.contains(pos) {
                                    let rel = pos - rect.min;
                                    let px = (rel.x / self.zoom)
                                        .floor()
                                        .clamp(0.0, (src_w - 1) as f32)
                                        as i32;
                                    let py = (rel.y / self.zoom)
                                        .floor()
                                        .clamp(0.0, (src_h - 1) as f32)
                                        as i32;
                                    hovered_pixel = Some((px, py));
                                    let cell = Rect::from_min_size(
                                        Pos2::new(
                                            rect.left() + px as f32 * self.zoom,
                                            rect.top() + py as f32 * self.zoom,
                                        ),
                                        Vec2::splat(self.zoom),
                                    );
                                    painter.rect_stroke(
                                        cell,
                                        0.0,
                                        Stroke::new(
                                            1.0_f32,
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 130),
                                        ),
                                    );
                                }
                            }

                            // Draw all control points
                            for cp in &graph.control_points {
                                let cx = rect.left() + (cp.x as f32 + 0.5) * self.zoom;
                                let cy = rect.top() + (cp.y as f32 + 0.5) * self.zoom;
                                let center = Pos2::new(cx, cy);
                                let is_active = cp.id == self.active_cp_id;
                                let base_col = if cp.id == 0 {
                                    theme::SUCCESS
                                } else {
                                    theme::WARNING
                                };
                                let color = if is_active {
                                    base_col
                                } else {
                                    base_col.gamma_multiply(0.65)
                                };
                                let arm = if is_active { 10.0 } else { 6.0 };
                                let width = if is_active { 2.0_f32 } else { 1.3_f32 };

                                if is_active {
                                    painter.circle_filled(
                                        center,
                                        7.5,
                                        Color32::from_rgba_unmultiplied(
                                            base_col.r(),
                                            base_col.g(),
                                            base_col.b(),
                                            40,
                                        ),
                                    );
                                }
                                painter.line_segment(
                                    [Pos2::new(cx - arm, cy), Pos2::new(cx + arm, cy)],
                                    Stroke::new(width, color),
                                );
                                painter.line_segment(
                                    [Pos2::new(cx, cy - arm), Pos2::new(cx, cy + arm)],
                                    Stroke::new(width, color),
                                );
                                painter.circle_stroke(center, 4.5, Stroke::new(width, color));

                                // Readable tag background
                                let tag = format!("#{}", cp.id);
                                let tag_pos = Pos2::new(cx + 7.0, cy - 13.0);
                                let tag_rect = Rect::from_min_size(
                                    tag_pos,
                                    Vec2::new(tag.len() as f32 * 6.5 + 6.0, 14.0),
                                );
                                painter.rect_filled(
                                    tag_rect,
                                    3.0,
                                    Color32::from_rgba_unmultiplied(0x0D, 0x10, 0x17, 210),
                                );
                                painter.text(
                                    tag_rect.center(),
                                    egui::Align2::CENTER_CENTER,
                                    tag,
                                    egui::FontId::monospace(10.0),
                                    color,
                                );
                            }

                            // Click/drag places active control point
                            if resp.clicked() || resp.dragged() {
                                if let Some(pos) = resp.interact_pointer_pos() {
                                    let rel = pos - rect.min;
                                    let px = (rel.x / self.zoom)
                                        .floor()
                                        .clamp(0.0, (src_w - 1) as f32)
                                        as i32;
                                    let py = (rel.y / self.zoom)
                                        .floor()
                                        .clamp(0.0, (src_h - 1) as f32)
                                        as i32;
                                    if let Some(g_mut) = self.atlas.graphs.get_mut(idx) {
                                        set_or_insert_cp(g_mut, self.active_cp_id, px, py);
                                        self.dirty = true;
                                    }
                                }
                            }

                            ui.add_space(pad_x);
                        });
                        ui.add_space(pad_y);
                    });
            });

        // Canvas Footer
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let cursor_str = match hovered_pixel {
                Some((px, py)) => format!("Cursor: ({px}, {py})"),
                None => "Cursor: —".to_string(),
            };
            ui.label(
                egui::RichText::new(cursor_str)
                    .monospace()
                    .size(11.0)
                    .color(theme::TEXT_SECONDARY),
            );
            ui.separator();
            let active_cp_coords = self
                .atlas
                .graphs
                .get(idx)
                .and_then(|g| g.control_points.iter().find(|c| c.id == self.active_cp_id))
                .map(|c| format!("({}, {})", c.x, c.y))
                .unwrap_or_else(|| "not set".to_string());
            ui.label(
                egui::RichText::new(format!(
                    "Active #{}: {}  •  Click or drag on canvas to place  •  Wheel to zoom",
                    self.active_cp_id, active_cp_coords
                ))
                .size(11.0)
                .color(theme::TEXT_MUTED),
            );
        });
    }

    fn render_right_inspector(
        &mut self,
        ui: &mut Ui,
        validation: &FpgValidation,
        unregistered: &[String],
        actions: &mut Vec<FpgEditorAction>,
    ) {
        // Segmented 3-tab header
        egui::Frame::none()
            .fill(theme::BG_BASE)
            .rounding(egui::Rounding::same(6.0))
            .inner_margin(egui::Margin::same(3.0))
            .show(ui, |ui| {
                ui.columns(3, |cols| {
                    for (col_idx, (tab, label)) in [
                        (InspectorTab::Sprite, "Sprite"),
                        (InspectorTab::Library, "FPG File"),
                        (InspectorTab::Animate, "Animate"),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let selected = self.inspector_tab == tab;
                        cols[col_idx].vertical_centered_justified(|ui| {
                            if ui
                                .selectable_label(
                                    selected,
                                    egui::RichText::new(label).strong().size(12.0),
                                )
                                .clicked()
                            {
                                self.inspector_tab = tab;
                            }
                        });
                    }
                });
            });

        ui.add_space(8.0);

        egui::ScrollArea::vertical()
            .id_salt("fpg_inspector_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| match self.inspector_tab {
                InspectorTab::Sprite => self.render_sprite_inspector(ui, validation, actions),
                InspectorTab::Library => {
                    self.render_library_inspector(ui, validation, unregistered, actions)
                }
                InspectorTab::Animate => self.render_animation_inspector(ui),
            });
    }

    fn render_sprite_inspector(
        &mut self,
        ui: &mut Ui,
        validation: &FpgValidation,
        actions: &mut Vec<FpgEditorAction>,
    ) {
        let Some(idx) = self.selected_idx else {
            ui.label(
                egui::RichText::new("Select a sprite to inspect or edit its properties.")
                    .color(theme::TEXT_MUTED)
                    .italics(),
            );
            return;
        };
        if idx >= self.atlas.graphs.len() {
            return;
        }

        let total = self.atlas.graphs.len();
        let next_free_id = self.atlas.next_id();
        let folder_pngs = self.folder_pngs.clone();

        let mut want_duplicate = false;
        let mut want_move: Option<isize> = None;
        let mut want_remove = false;
        let mut want_pivot: Option<(i32, i32)> = None;

        // Grab cached image dimensions before mutably borrowing graph
        let current_img_name = self.atlas.graphs[idx].image.clone();
        let img_dims = self
            .textures
            .get(&current_img_name)
            .map(|c| (c.width, c.height));

        // 1. Identity Card
        theme::card_frame().show(ui, |ui| {
            ui.label(
                egui::RichText::new("Identity")
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(4.0);

            let g = &mut self.atlas.graphs[idx];
            let dup_id = validation.duplicate_ids.contains(&g.id);
            let dup_alias = g
                .alias
                .as_deref()
                .map(|a| validation.duplicate_aliases.contains(a))
                .unwrap_or(false);

            egui::Grid::new("fpg_sprite_id_grid")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Graph ID:");
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::DragValue::new(&mut g.id).range(1..=99999))
                            .changed()
                        {
                            self.dirty = true;
                        }
                        if dup_id {
                            if theme::subtle_pill_button(ui, "Fix dup", theme::DANGER).clicked() {
                                g.id = next_free_id;
                                self.dirty = true;
                            }
                        }
                    });
                    ui.end_row();

                    ui.label("Alias:");
                    let mut alias_buf = g.alias.clone().unwrap_or_default();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut alias_buf)
                                .hint_text("e.g. player_idle")
                                .desired_width(f32::INFINITY),
                        )
                        .changed()
                    {
                        g.alias = if alias_buf.trim().is_empty() {
                            None
                        } else {
                            Some(alias_buf)
                        };
                        self.dirty = true;
                    }
                    ui.end_row();
                });

            if dup_id {
                ui.colored_label(
                    theme::DANGER,
                    "Duplicate ID — Divyr engine requires unique graph IDs.",
                );
            }
            if dup_alias {
                ui.colored_label(theme::WARNING, "Duplicate alias in this FPG.");
            }

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("Duplicate").clicked() {
                    want_duplicate = true;
                }
                if ui
                    .add_enabled(idx > 0, egui::Button::new("↑").small())
                    .on_hover_text("Move up")
                    .clicked()
                {
                    want_move = Some(-1);
                }
                if ui
                    .add_enabled(idx + 1 < total, egui::Button::new("↓").small())
                    .on_hover_text("Move down")
                    .clicked()
                {
                    want_move = Some(1);
                }
                if ui
                    .small_button(egui::RichText::new("Remove").color(theme::DANGER))
                    .clicked()
                {
                    want_remove = true;
                }
            });
        });

        ui.add_space(8.0);

        // 2. Source Image & Crop Rect Card
        theme::card_frame().show(ui, |ui| {
            ui.label(
                egui::RichText::new("Source Image & Crop")
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(4.0);

            let g = &mut self.atlas.graphs[idx];
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .button("Browse…")
                        .on_hover_text("Pick a PNG from disk to assign to this graph")
                        .clicked()
                    {
                        actions.push(FpgEditorAction::PickReplaceImage(idx));
                    }
                    egui::ComboBox::from_id_salt("fpg_graph_image_combo")
                        .width((ui.available_width() - 4.0).max(80.0))
                        .selected_text(&g.image)
                        .show_ui(ui, |ui| {
                            for png in &folder_pngs {
                                if ui.selectable_value(&mut g.image, png.clone(), png).changed() {
                                    g.rect = None;
                                    self.dirty = true;
                                    self.pending_fit_zoom = true;
                                }
                            }
                        });
                });
            });

            ui.horizontal(|ui| {
                if let Some((iw, ih)) = img_dims {
                    ui.label(
                        egui::RichText::new(format!("PNG size: {iw}×{ih} px"))
                            .size(11.5)
                            .color(theme::TEXT_SECONDARY),
                    );
                } else {
                    ui.colored_label(theme::DANGER, "Missing PNG file!");
                }
                if ui.small_button("Edit in Pixel Art").clicked() {
                    actions.push(FpgEditorAction::OpenImageInPixelArt(
                        self.fpg_dir.join(&g.image),
                    ));
                }
            });

            ui.separator();

            let mut use_rect = g.rect.is_some();
            if ui
                .checkbox(&mut use_rect, "Crop sub-region (spritesheet rect)")
                .changed()
            {
                if use_rect {
                    let (iw, ih) = img_dims.unwrap_or((16, 16));
                    g.rect = Some([0, 0, iw.max(1), ih.max(1)]);
                } else {
                    g.rect = None;
                }
                self.dirty = true;
                self.pending_fit_zoom = true;
            }

            if let Some(ref mut r) = g.rect {
                let (max_w, max_h) = img_dims.unwrap_or((4096, 4096));
                egui::Grid::new("fpg_rect_grid")
                    .num_columns(4)
                    .spacing([6.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("X:");
                        if ui
                            .add(egui::DragValue::new(&mut r[0]).range(0..=max_w.saturating_sub(1)))
                            .changed()
                        {
                            self.dirty = true;
                        }
                        ui.label("Y:");
                        if ui
                            .add(egui::DragValue::new(&mut r[1]).range(0..=max_h.saturating_sub(1)))
                            .changed()
                        {
                            self.dirty = true;
                        }
                        ui.end_row();

                        ui.label("W:");
                        if ui
                            .add(egui::DragValue::new(&mut r[2]).range(1..=max_w.max(1)))
                            .changed()
                        {
                            self.dirty = true;
                        }
                        ui.label("H:");
                        if ui
                            .add(egui::DragValue::new(&mut r[3]).range(1..=max_h.max(1)))
                            .changed()
                        {
                            self.dirty = true;
                        }
                        ui.end_row();
                    });
            }
        });

        ui.add_space(8.0);

        // 3. Control Points Card
        theme::card_frame().show(ui, |ui| {
            let (sw, sh) = {
                let g = &self.atlas.graphs[idx];
                match g.rect {
                    Some([_, _, rw, rh]) => (rw.max(1), rh.max(1)),
                    None => img_dims.unwrap_or((16, 16)),
                }
            };

            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Control Points")
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("+ Add").clicked() {
                        let g = &mut self.atlas.graphs[idx];
                        let next_cp = next_free_cp_id(&g.control_points);
                        set_or_insert_cp(g, next_cp, (sw / 2) as i32, (sh / 2) as i32);
                        self.active_cp_id = next_cp;
                        self.dirty = true;
                    }
                });
            });

            ui.add_space(4.0);
            ui.label(
                egui::RichText::new("Quick Pivot (#0) Alignment:")
                    .size(11.5)
                    .color(theme::TEXT_SECONDARY),
            );
            let x_vals = [0i32, (sw / 2) as i32, sw.saturating_sub(1) as i32];
            let y_vals = [0i32, (sh / 2) as i32, sh.saturating_sub(1) as i32];
            let labels = [
                ["↖", "↑", "↗"],
                ["←", "●", "→"],
                ["↙", "↓", "↘"],
            ];
            let tips = [
                ["Top-Left", "Top-Center", "Top-Right"],
                ["Middle-Left", "Center (Default)", "Middle-Right"],
                ["Bottom-Left", "Bottom-Center (Feet)", "Bottom-Right"],
            ];
            egui::Grid::new("fpg_pivot_align_grid")
                .spacing([4.0, 4.0])
                .show(ui, |ui| {
                    for ry in 0..3 {
                        for rx in 0..3 {
                            if ui
                                .add_sized([28.0, 22.0], egui::Button::new(labels[ry][rx]))
                                .on_hover_text(tips[ry][rx])
                                .clicked()
                            {
                                want_pivot = Some((x_vals[rx], y_vals[ry]));
                            }
                        }
                        ui.end_row();
                    }
                });

            ui.separator();

            let g = &mut self.atlas.graphs[idx];
            if g.control_points.is_empty() {
                ui.label(
                    egui::RichText::new(format!(
                        "Default center pivot ({}, {})",
                        sw / 2,
                        sh / 2
                    ))
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
                );
            } else {
                let mut del_cp = None;
                for (ci, cp) in g.control_points.iter_mut().enumerate() {
                    let is_active = self.active_cp_id == cp.id;
                    let col = if cp.id == 0 {
                        theme::SUCCESS
                    } else {
                        theme::WARNING
                    };
                    ui.horizontal(|ui| {
                        let tag = if cp.id == 0 {
                            "#0 Pivot".to_string()
                        } else {
                            format!("#{}", cp.id)
                        };
                        if ui
                            .selectable_label(is_active, egui::RichText::new(tag).color(col).strong())
                            .on_hover_text("Click to select for canvas placement")
                            .clicked()
                        {
                            self.active_cp_id = cp.id;
                        }
                        if ui.add(egui::DragValue::new(&mut cp.x).prefix("x:")).changed() {
                            self.dirty = true;
                        }
                        if ui.add(egui::DragValue::new(&mut cp.y).prefix("y:")).changed() {
                            self.dirty = true;
                        }
                        if ui.small_button("×").on_hover_text("Remove point").clicked() {
                            del_cp = Some(ci);
                        }
                    });
                }
                if let Some(ci) = del_cp {
                    g.control_points.remove(ci);
                    self.dirty = true;
                }
            }
        });

        if let Some((px, py)) = want_pivot {
            if let Some(g) = self.atlas.graphs.get_mut(idx) {
                set_or_insert_cp(g, 0, px, py);
                self.active_cp_id = 0;
                self.dirty = true;
            }
        }
        if want_duplicate {
            self.duplicate_graph(idx);
        }
        if let Some(d) = want_move {
            self.move_graph(idx, d);
        }
        if want_remove {
            self.remove_graph(idx);
        }
    }

    fn render_library_inspector(
        &mut self,
        ui: &mut Ui,
        validation: &FpgValidation,
        unregistered: &[String],
        actions: &mut Vec<FpgEditorAction>,
    ) {
        // 1. FPG Metadata (atlas.json properties)
        theme::card_frame().show(ui, |ui| {
            ui.label(
                egui::RichText::new("FPG Library Properties")
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(4.0);

            let dir_name = self
                .fpg_dir
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_string();

            egui::Grid::new("fpg_meta_grid")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("Name:");
                    let mut name_buf = self.atlas.name.clone().unwrap_or_default();
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut name_buf)
                                .hint_text(format!("{dir_name} (default)"))
                                .desired_width(f32::INFINITY),
                        )
                        .changed()
                    {
                        self.atlas.name = if name_buf.trim().is_empty() {
                            None
                        } else {
                            Some(name_buf)
                        };
                        self.dirty = true;
                    }
                    ui.end_row();

                    ui.label("Version:");
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.atlas.version)
                                .desired_width(f32::INFINITY),
                        )
                        .changed()
                    {
                        self.dirty = true;
                    }
                    ui.end_row();

                    ui.label("Folder:");
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(self.fpg_dir.display().to_string())
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        )
                        .wrap(),
                    );
                    ui.end_row();
                });

            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                theme::badge(
                    ui,
                    &format!("{} graphs", self.atlas.graphs.len()),
                    theme::PURPLE,
                );
                theme::badge(
                    ui,
                    &format!("{} PNG files", self.folder_pngs.len()),
                    theme::INFO,
                );
            });
        });

        ui.add_space(8.0);

        // 2. Health & Diagnostics
        theme::card_frame().show(ui, |ui| {
            ui.label(
                egui::RichText::new("Library Health")
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(4.0);

            let issues = validation.issue_count();
            if issues == 0 && unregistered.is_empty() {
                ui.colored_label(theme::SUCCESS, "✓ All graphs & PNGs are valid");
            } else {
                if !validation.duplicate_ids.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            theme::DANGER,
                            format!("{} duplicate ID(s)", validation.duplicate_ids.len()),
                        );
                        if ui.small_button("Auto-fix IDs").clicked() {
                            let fixed = self.atlas.fix_duplicate_ids();
                            self.dirty = true;
                            self.set_status(format!("Fixed {fixed} duplicate ID(s)"), false);
                        }
                    });
                }
                if !validation.duplicate_aliases.is_empty() {
                    ui.colored_label(
                        theme::WARNING,
                        format!("{} duplicate alias(es)", validation.duplicate_aliases.len()),
                    );
                }
                if !validation.missing_images.is_empty() {
                    ui.colored_label(
                        theme::DANGER,
                        format!("{} missing PNG file(s)", validation.missing_images.len()),
                    );
                }
                if !validation.out_of_bounds_rects.is_empty() {
                    ui.colored_label(
                        theme::WARNING,
                        format!(
                            "{} crop rect(s) exceed PNG bounds",
                            validation.out_of_bounds_rects.len()
                        ),
                    );
                }
                if !unregistered.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.colored_label(
                            theme::INFO,
                            format!("{} unregistered PNG(s) on disk", unregistered.len()),
                        );
                        if ui.small_button("+ Register All").clicked() {
                            self.import_all_unregistered();
                        }
                    });
                }
            }
        });

        ui.add_space(8.0);

        // 3. Batch Operations
        theme::card_frame().show(ui, |ui| {
            ui.label(
                egui::RichText::new("Batch Tools")
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(4.0);

            ui.horizontal_wrapped(|ui| {
                if ui
                    .button("Sort by ID")
                    .on_hover_text("Sort graphs in ascending ID order")
                    .clicked()
                {
                    let selected_id = self
                        .selected_idx
                        .and_then(|i| self.atlas.graphs.get(i))
                        .map(|g| g.id);
                    self.atlas.sort_by_id();
                    if let Some(sid) = selected_id {
                        self.selected_idx = self.atlas.graphs.iter().position(|g| g.id == sid);
                    }
                    self.dirty = true;
                    self.set_status("Sorted graphs by ID", false);
                }
                if ui.button("Center All Pivots").clicked() {
                    self.apply_pivot_all(PivotPreset::Center);
                }
                if ui.button("Bottom-Center All").clicked() {
                    self.apply_pivot_all(PivotPreset::BottomCenter);
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Renumber:");
                ui.add(
                    egui::DragValue::new(&mut self.renumber_start)
                        .range(1..=9999)
                        .prefix("start:"),
                );
                ui.add(
                    egui::DragValue::new(&mut self.renumber_step)
                        .range(1..=100)
                        .prefix("step:"),
                );
                if ui.button("Apply").clicked() {
                    self.atlas
                        .renumber_ids(self.renumber_start, self.renumber_step);
                    self.dirty = true;
                    self.set_status(
                        format!(
                            "Renumbered {} graphs from {} (step {})",
                            self.atlas.graphs.len(),
                            self.renumber_start,
                            self.renumber_step
                        ),
                        false,
                    );
                }
            });
        });

        ui.add_space(8.0);

        // 4. Files inside .dfpg folder
        theme::card_frame().show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("PNG Files in Folder")
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("+ Import…").clicked() {
                        actions.push(FpgEditorAction::PickImagesToImport);
                    }
                });
            });
            ui.add_space(4.0);

            if self.folder_pngs.is_empty() {
                ui.label(
                    egui::RichText::new("No PNG files inside this .dfpg folder yet.")
                        .size(11.5)
                        .color(theme::TEXT_MUTED),
                );
            } else {
                let mut usage_counts: HashMap<String, usize> = HashMap::new();
                for g in &self.atlas.graphs {
                    *usage_counts.entry(g.image.clone()).or_insert(0) += 1;
                }
                let pngs = self.folder_pngs.clone();
                let mut add_png: Option<String> = None;
                let mut slice_png: Option<String> = None;
                let mut delete_png: Option<String> = None;

                for png in pngs {
                    let count = usage_counts.get(&png).copied().unwrap_or(0);
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(truncate_str(&png, 18))
                                .monospace()
                                .size(11.5)
                                .color(theme::TEXT_PRIMARY),
                        )
                        .on_hover_text(&png);
                        if count > 0 {
                            theme::badge(ui, &format!("{count}×"), theme::SUCCESS);
                        } else {
                            theme::badge(ui, "unused", theme::TEXT_MUTED);
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if count == 0
                                && ui
                                    .small_button(egui::RichText::new("×").color(theme::DANGER))
                                    .on_hover_text("Delete unused PNG from disk")
                                    .clicked()
                            {
                                delete_png = Some(png.clone());
                            }
                            if ui
                                .small_button("Edit")
                                .on_hover_text("Open in Pixel Art editor")
                                .clicked()
                            {
                                actions.push(FpgEditorAction::OpenImageInPixelArt(
                                    self.fpg_dir.join(&png),
                                ));
                            }
                            if ui
                                .small_button("Slice")
                                .on_hover_text("Open in Spritesheet Slicer")
                                .clicked()
                            {
                                slice_png = Some(png.clone());
                            }
                            if ui
                                .small_button("+")
                                .on_hover_text("Add full PNG as a new graph")
                                .clicked()
                            {
                                add_png = Some(png.clone());
                            }
                        });
                    });
                }

                if let Some(rel) = add_png {
                    match self.add_graph_from_local_png(&rel) {
                        Ok(idx) => {
                            self.selected_idx = Some(idx);
                            self.dirty = true;
                            self.pending_fit_zoom = true;
                            self.set_status(format!("Added graph from {rel}"), false);
                        }
                        Err(e) => self.set_status(e, true),
                    }
                }
                if let Some(rel) = slice_png {
                    self.slicer_png = rel.clone();
                    self.slicer_params.prefix = Path::new(&rel)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .map(sanitize_identifier)
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "sprite".to_string());
                    self.slicer_params.start_id = self.atlas.next_id();
                    self.show_slicer_modal = true;
                }
                if let Some(rel) = delete_png {
                    let full = self.fpg_dir.join(&rel);
                    match std::fs::remove_file(&full) {
                        Ok(()) => {
                            self.textures.remove(&rel);
                            self.refresh_folder_pngs();
                            self.set_status(format!("Deleted unused PNG {rel}"), false);
                            actions.push(FpgEditorAction::FilesChanged);
                        }
                        Err(e) => self.set_status(format!("Failed to delete {rel}: {e}"), true),
                    }
                }
            }
        });

        ui.add_space(8.0);

        // 5. Raw atlas.json collapsible preview
        egui::CollapsingHeader::new("Preview atlas.json")
            .id_salt("fpg_raw_json_preview")
            .default_open(false)
            .show(ui, |ui| {
                if let Ok(json) = self.atlas.to_json_string() {
                    if ui.small_button("Copy JSON").clicked() {
                        ui.ctx().copy_text(json.clone());
                        self.set_status("Copied atlas.json to clipboard", false);
                    }
                    egui::ScrollArea::vertical()
                        .id_salt("fpg_raw_json_scroll")
                        .max_height(180.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut json.as_str())
                                    .font(egui::TextStyle::Monospace)
                                    .desired_width(f32::INFINITY),
                            );
                        });
                }
            });
    }

    fn render_animation_inspector(&mut self, ui: &mut Ui) {
        if self.atlas.graphs.is_empty() {
            ui.label(
                egui::RichText::new("Add sprites to preview animations.")
                    .color(theme::TEXT_MUTED)
                    .italics(),
            );
            return;
        }

        let max_idx = self.atlas.graphs.len() - 1;
        self.anim_start_idx = self.anim_start_idx.min(max_idx);
        self.anim_end_idx = self.anim_end_idx.min(max_idx).max(self.anim_start_idx);
        self.anim_current_idx = self
            .anim_current_idx
            .clamp(self.anim_start_idx, self.anim_end_idx);

        // Dedicated animation preview viewport
        theme::card_frame().show(ui, |ui| {
            let cur_graph = self.atlas.graphs[self.anim_current_idx].clone();
            let frame_num = self.anim_current_idx - self.anim_start_idx + 1;
            let frame_total = self.anim_end_idx - self.anim_start_idx + 1;

            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Preview")
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                theme::badge(ui, &format!("{frame_num}/{frame_total}"), theme::INFO);
                ui.label(
                    egui::RichText::new(graph_short_label(&cur_graph))
                        .size(11.5)
                        .color(theme::TEXT_SECONDARY),
                );
            });
            ui.add_space(6.0);

            let preview_w = ui.available_width().max(180.0);
            let preview_h = 170.0;
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(preview_w, preview_h), Sense::hover());
            let painter = ui.painter_at(rect);
            theme::draw_checkerboard(ui.ctx(), &painter, rect, 8.0);
            painter.rect_stroke(rect, 4.0, Stroke::new(1.0_f32, theme::BORDER_STRONG));

            let anchor = rect.center();
            if self.anim_align_pivot {
                painter.line_segment(
                    [Pos2::new(anchor.x - 10.0, anchor.y), Pos2::new(anchor.x + 10.0, anchor.y)],
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0x22, 0xC5, 0x5E, 100)),
                );
                painter.line_segment(
                    [Pos2::new(anchor.x, anchor.y - 10.0), Pos2::new(anchor.x, anchor.y + 10.0)],
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0x22, 0xC5, 0x5E, 100)),
                );
            }

            if let Some((tex_id, iw, ih)) = self.ensure_image(ui.ctx(), &cur_graph.image) {
                let (uv, sw, sh) = Self::graph_uv(&cur_graph, iw, ih);
                let draw_w = sw as f32 * self.anim_zoom;
                let draw_h = sh as f32 * self.anim_zoom;
                let sprite_rect = if self.anim_align_pivot {
                    let (px, py) = cur_graph
                        .control_points
                        .iter()
                        .find(|c| c.id == 0)
                        .map(|c| (c.x as f32, c.y as f32))
                        .unwrap_or((sw as f32 * 0.5, sh as f32 * 0.5));
                    Rect::from_min_size(
                        Pos2::new(
                            anchor.x - (px + 0.5) * self.anim_zoom,
                            anchor.y - (py + 0.5) * self.anim_zoom,
                        ),
                        Vec2::new(draw_w, draw_h),
                    )
                } else {
                    Rect::from_center_size(anchor, Vec2::new(draw_w, draw_h))
                };
                painter.image(tex_id, sprite_rect, uv, Color32::WHITE);
            }

            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("⏮").on_hover_text("Previous frame").clicked() {
                    self.anim_playing = false;
                    self.anim_current_idx = if self.anim_current_idx <= self.anim_start_idx {
                        self.anim_end_idx
                    } else {
                        self.anim_current_idx - 1
                    };
                }
                if self.anim_playing {
                    if theme::pill_button(ui, "Pause", theme::WARNING, Color32::BLACK).clicked() {
                        self.anim_playing = false;
                    }
                } else if theme::pill_button(ui, "▶ Play", theme::SUCCESS, Color32::BLACK).clicked()
                {
                    self.anim_playing = true;
                    self.anim_last_tick = Instant::now();
                }
                if ui.button("⏭").on_hover_text("Next frame").clicked() {
                    self.anim_playing = false;
                    self.anim_current_idx = if self.anim_current_idx >= self.anim_end_idx {
                        self.anim_start_idx
                    } else {
                        self.anim_current_idx + 1
                    };
                }
            });
        });

        ui.add_space(8.0);

        // Range & Playback Settings
        theme::card_frame().show(ui, |ui| {
            ui.label(
                egui::RichText::new("Animation Range & Options")
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.add_space(4.0);

            let labels: Vec<String> = self.atlas.graphs.iter().map(graph_short_label).collect();

            ui.horizontal(|ui| {
                ui.label("Start:");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(sel) = self.selected_idx {
                        if ui
                            .small_button("Cur")
                            .on_hover_text("Use currently selected sprite as Start")
                            .clicked()
                        {
                            self.anim_start_idx = sel;
                            if self.anim_end_idx < sel {
                                self.anim_end_idx = sel;
                            }
                        }
                    }
                    egui::ComboBox::from_id_salt("fpg_anim_start")
                        .width((ui.available_width() - 4.0).max(70.0))
                        .selected_text(&labels[self.anim_start_idx])
                        .show_ui(ui, |ui| {
                            for (i, lbl) in labels.iter().enumerate() {
                                ui.selectable_value(&mut self.anim_start_idx, i, lbl);
                            }
                        });
                });
            });

            ui.horizontal(|ui| {
                ui.label("End:  ");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if let Some(sel) = self.selected_idx {
                        if ui
                            .small_button("Cur")
                            .on_hover_text("Use currently selected sprite as End")
                            .clicked()
                        {
                            self.anim_end_idx = sel;
                            if self.anim_start_idx > sel {
                                self.anim_start_idx = sel;
                            }
                        }
                    }
                    egui::ComboBox::from_id_salt("fpg_anim_end")
                        .width((ui.available_width() - 4.0).max(70.0))
                        .selected_text(&labels[self.anim_end_idx])
                        .show_ui(ui, |ui| {
                            for (i, lbl) in labels.iter().enumerate() {
                                ui.selectable_value(&mut self.anim_end_idx, i, lbl);
                            }
                        });
                });
            });

            ui.add_space(4.0);
            ui.add(
                egui::Slider::new(&mut self.anim_fps, 1.0..=30.0)
                    .text("FPS")
                    .max_decimals(0),
            );
            ui.add(
                egui::Slider::new(&mut self.anim_zoom, 1.0..=12.0)
                    .text("Zoom")
                    .max_decimals(0),
            );
            ui.checkbox(&mut self.anim_align_pivot, "Align frames by Pivot (#0)");
            ui.checkbox(&mut self.anim_ping_pong, "Ping-pong loop");
            ui.checkbox(
                &mut self.anim_sync_selection,
                "Sync selection in main canvas",
            );
        });
    }

    fn render_slicer_modal(&mut self, ctx: &egui::Context, actions: &mut Vec<FpgEditorAction>) {
        if !self.show_slicer_modal {
            return;
        }
        let mut open = self.show_slicer_modal;
        let folder_pngs = self.folder_pngs.clone();

        egui::Window::new("Visual Spritesheet Slicer")
            .id(egui::Id::new(format!(
                "fpg_slicer_{}",
                self.fpg_dir.display()
            )))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(720.0)
            .default_height(580.0)
            .show(ctx, |ui| {
                // Source PNG selector
                ui.horizontal(|ui| {
                    ui.label("Spritesheet PNG:");
                    egui::ComboBox::from_id_salt("fpg_slicer_png_combo")
                        .width(260.0)
                        .selected_text(if self.slicer_png.is_empty() {
                            "(Choose a PNG…)"
                        } else {
                            &self.slicer_png
                        })
                        .show_ui(ui, |ui| {
                            for png in &folder_pngs {
                                if ui
                                    .selectable_value(&mut self.slicer_png, png.clone(), png)
                                    .changed()
                                {
                                    self.slicer_params.prefix = Path::new(png)
                                        .file_stem()
                                        .and_then(|s| s.to_str())
                                        .map(sanitize_identifier)
                                        .filter(|s| !s.is_empty())
                                        .unwrap_or_else(|| "sprite".to_string());
                                    self.manual_slices.clear();
                                    self.manual_selected = None;
                                    self.manual_drag_start = None;
                                    self.manual_drag_current = None;
                                    self.slicer_zoom = 0.0;
                                }
                            }
                        });
                    if theme::subtle_pill_button(ui, "Browse PNG…", theme::ACCENT).clicked() {
                        actions.push(FpgEditorAction::PickSpritesheet);
                    }
                });

                ui.add_space(6.0);

                // Mode selector
                ui.horizontal_wrapped(|ui| {
                    ui.label("Slice by:");
                    ui.selectable_value(
                        &mut self.slicer_params.mode,
                        SliceMode::TileSize,
                        "Tile Size (px)",
                    );
                    ui.selectable_value(
                        &mut self.slicer_params.mode,
                        SliceMode::GridCount,
                        "Grid (Cols × Rows)",
                    );
                    ui.selectable_value(
                        &mut self.slicer_params.mode,
                        SliceMode::Manual,
                        "Manual Cut",
                    );
                });

                egui::Grid::new("fpg_slicer_params_grid")
                    .num_columns(4)
                    .spacing([10.0, 6.0])
                    .show(ui, |ui| {
                        match self.slicer_params.mode {
                            SliceMode::TileSize => {
                                ui.label("Tile Width:");
                                ui.add(
                                    egui::DragValue::new(&mut self.slicer_params.tile_w)
                                        .range(1..=1024)
                                        .suffix(" px"),
                                );
                                ui.label("Tile Height:");
                                ui.add(
                                    egui::DragValue::new(&mut self.slicer_params.tile_h)
                                        .range(1..=1024)
                                        .suffix(" px"),
                                );
                                ui.end_row();

                                ui.label("Margin (X, Y):");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::DragValue::new(&mut self.slicer_params.margin_x)
                                            .range(0..=512),
                                    );
                                    ui.add(
                                        egui::DragValue::new(&mut self.slicer_params.margin_y)
                                            .range(0..=512),
                                    );
                                });
                                ui.label("Spacing (X, Y):");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::DragValue::new(&mut self.slicer_params.spacing_x)
                                            .range(0..=512),
                                    );
                                    ui.add(
                                        egui::DragValue::new(&mut self.slicer_params.spacing_y)
                                            .range(0..=512),
                                    );
                                });
                                ui.end_row();
                            }
                            SliceMode::GridCount => {
                                ui.label("Columns:");
                                ui.add(
                                    egui::DragValue::new(&mut self.slicer_params.cols)
                                        .range(1..=256),
                                );
                                ui.label("Rows:");
                                ui.add(
                                    egui::DragValue::new(&mut self.slicer_params.rows)
                                        .range(1..=256),
                                );
                                ui.end_row();

                                ui.label("Margin (X, Y):");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::DragValue::new(&mut self.slicer_params.margin_x)
                                            .range(0..=512),
                                    );
                                    ui.add(
                                        egui::DragValue::new(&mut self.slicer_params.margin_y)
                                            .range(0..=512),
                                    );
                                });
                                ui.label("Spacing (X, Y):");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::DragValue::new(&mut self.slicer_params.spacing_x)
                                            .range(0..=512),
                                    );
                                    ui.add(
                                        egui::DragValue::new(&mut self.slicer_params.spacing_y)
                                            .range(0..=512),
                                    );
                                });
                                ui.end_row();
                            }
                            SliceMode::Manual => {}
                        }

                        ui.label("Alias Prefix:");
                        ui.text_edit_singleline(&mut self.slicer_params.prefix);
                        ui.label("Start ID:");
                        ui.add(
                            egui::DragValue::new(&mut self.slicer_params.start_id)
                                .range(1..=99999),
                        );
                        ui.end_row();

                        ui.label("Pivot (#0):");
                        egui::ComboBox::from_id_salt("fpg_slicer_pivot")
                            .selected_text(self.slicer_params.pivot.label())
                            .show_ui(ui, |ui| {
                                for p in [
                                    PivotPreset::Center,
                                    PivotPreset::BottomCenter,
                                    PivotPreset::TopLeft,
                                ] {
                                    ui.selectable_value(&mut self.slicer_params.pivot, p, p.label());
                                }
                            });
                        if self.slicer_params.mode != SliceMode::Manual {
                            ui.checkbox(
                                &mut self.slicer_params.skip_empty,
                                "Skip transparent tiles",
                            );
                        } else {
                            ui.label(
                                egui::RichText::new("Drag to cut • Click to select • R-click to delete")
                                    .size(11.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                        }
                        ui.label("");
                        ui.end_row();
                    });

                ui.add_space(8.0);

                // Live visual preview of slice grid or interactive manual cuts
                let mut valid_cells: Vec<[u32; 4]> = Vec::new();
                let mut skipped_count = 0usize;
                let mut trigger_auto_detect = false;
                let mut trigger_convert_to_manual = false;
                let mut trigger_trim_selected = false;

                if !self.slicer_png.is_empty() {
                    let png_name = self.slicer_png.clone();
                    let _ = self.ensure_image(ctx, &png_name);
                    if let Some(cached) = self.textures.get(&png_name) {
                        let tex_id = cached.texture.id();
                        let img_w = cached.width;
                        let img_h = cached.height;

                        let grid_cells = if self.slicer_params.mode != SliceMode::Manual {
                            let cells = compute_slice_cells(&cached.rgba, &self.slicer_params);
                            for c in &cells {
                                if self.slicer_params.skip_empty && c.is_empty {
                                    skipped_count += 1;
                                } else {
                                    valid_cells.push(c.rect);
                                }
                            }
                            cells
                        } else {
                            valid_cells = self.manual_slices.clone();
                            Vec::new()
                        };

                        let avail_preview_w = (ui.available_width() - 16.0).max(320.0);
                        let preview_h = 280.0;
                        let fit_scale = (avail_preview_w / img_w.max(1) as f32)
                            .min((preview_h - 16.0) / img_h.max(1) as f32)
                            .clamp(0.25, 8.0);
                        let scale = if self.slicer_zoom <= 0.01 {
                            fit_scale
                        } else {
                            self.slicer_zoom.clamp(0.25, 16.0)
                        };
                        let draw_size = Vec2::new(
                            (img_w as f32 * scale).max(32.0),
                            (img_h as f32 * scale).max(32.0),
                        );

                        egui::Frame::none()
                            .fill(theme::BG_BASE)
                            .stroke(Stroke::new(1.0_f32, theme::BORDER))
                            .rounding(egui::Rounding::same(6.0))
                            .inner_margin(egui::Margin::same(6.0))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!("Sheet: {img_w}×{img_h} px"))
                                            .size(11.5)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    theme::badge(
                                        ui,
                                        &format!("{} sprites", valid_cells.len()),
                                        theme::SUCCESS,
                                    );
                                    if skipped_count > 0 {
                                        theme::badge(
                                            ui,
                                            &format!("{skipped_count} empty skipped"),
                                            theme::TEXT_MUTED,
                                        );
                                    }

                                    ui.separator();

                                    // Preview zoom controls
                                    let mut zoom_pct = (scale * 100.0).round() as i32;
                                    let prev_pct = zoom_pct;
                                    let z_delta = theme::spinner_with_arrows(
                                        ui,
                                        scale < 16.0,
                                        scale > 0.25,
                                        "Zoom In Preview",
                                        "Zoom Out Preview",
                                        |ui| {
                                            ui.add(
                                                egui::DragValue::new(&mut zoom_pct)
                                                    .range(25..=1600)
                                                    .speed(25.0)
                                                    .suffix("%"),
                                            );
                                        },
                                    );
                                    if z_delta > 0 {
                                        self.slicer_zoom = (scale * 1.5).clamp(0.25, 16.0);
                                    } else if z_delta < 0 {
                                        self.slicer_zoom = (scale / 1.5).clamp(0.25, 16.0);
                                    } else if zoom_pct != prev_pct {
                                        self.slicer_zoom = (zoom_pct as f32 / 100.0).clamp(0.25, 16.0);
                                    }
                                    if ui.small_button("Fit").clicked() {
                                        self.slicer_zoom = 0.0;
                                    }

                                    ui.separator();

                                    if self.slicer_params.mode == SliceMode::Manual {
                                        if theme::subtle_pill_button(
                                            ui,
                                            "Auto-Detect Sprites",
                                            theme::INFO,
                                        )
                                        .on_hover_text(
                                            "Automatically detect bounding boxes of non-transparent sprites",
                                        )
                                        .clicked()
                                        {
                                            trigger_auto_detect = true;
                                        }
                                        if ui
                                            .add_enabled(
                                                !self.manual_slices.is_empty(),
                                                egui::Button::new("Clear All"),
                                            )
                                            .clicked()
                                        {
                                            self.manual_slices.clear();
                                            self.manual_selected = None;
                                        }
                                    } else if !valid_cells.is_empty() {
                                        if theme::subtle_pill_button(
                                            ui,
                                            "Edit as Manual Cuts →",
                                            theme::PURPLE,
                                        )
                                        .on_hover_text(
                                            "Copy current grid cells into Manual Cut mode to adjust or remove individual boxes",
                                        )
                                        .clicked()
                                        {
                                            trigger_convert_to_manual = true;
                                        }
                                    }
                                });
                                ui.add_space(4.0);

                                egui::ScrollArea::both()
                                    .id_salt("fpg_slicer_preview_scroll")
                                    .max_height(preview_h)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        let sense = if self.slicer_params.mode == SliceMode::Manual
                                        {
                                            Sense::click_and_drag()
                                        } else {
                                            Sense::hover()
                                        };
                                        let (rect, resp) =
                                            ui.allocate_exact_size(draw_size, sense);
                                        let painter = ui.painter_at(rect);
                                        theme::draw_checkerboard(ui.ctx(), &painter, rect, 6.0);
                                        painter.image(
                                            tex_id,
                                            rect,
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );

                                        if self.slicer_params.mode != SliceMode::Manual {
                                            // Overlay grid slice cells
                                            for cell in &grid_cells {
                                                let [cx, cy, cw, ch] = cell.rect;
                                                let cell_rect = Rect::from_min_size(
                                                    Pos2::new(
                                                        rect.left() + cx as f32 * scale,
                                                        rect.top() + cy as f32 * scale,
                                                    ),
                                                    Vec2::new(cw as f32 * scale, ch as f32 * scale),
                                                );
                                                if self.slicer_params.skip_empty && cell.is_empty {
                                                    painter.rect_filled(
                                                        cell_rect,
                                                        0.0,
                                                        Color32::from_rgba_unmultiplied(
                                                            0xEF, 0x44, 0x44, 35,
                                                        ),
                                                    );
                                                    painter.rect_stroke(
                                                        cell_rect,
                                                        0.0,
                                                        Stroke::new(
                                                            1.0_f32,
                                                            Color32::from_rgba_unmultiplied(
                                                                0xEF, 0x44, 0x44, 120,
                                                            ),
                                                        ),
                                                    );
                                                } else {
                                                    painter.rect_stroke(
                                                        cell_rect,
                                                        0.0,
                                                        Stroke::new(
                                                            1.2_f32,
                                                            Color32::from_rgba_unmultiplied(
                                                                0x22, 0xC5, 0x5E, 210,
                                                            ),
                                                        ),
                                                    );
                                                }
                                            }
                                        } else {
                                            // Interactive Manual Cut canvas
                                            let to_px = |pos: Pos2| -> (u32, u32) {
                                                let rx = ((pos.x - rect.left()) / scale)
                                                    .floor()
                                                    .clamp(0.0, img_w.saturating_sub(1) as f32)
                                                    as u32;
                                                let ry = ((pos.y - rect.top()) / scale)
                                                    .floor()
                                                    .clamp(0.0, img_h.saturating_sub(1) as f32)
                                                    as u32;
                                                (rx, ry)
                                            };

                                            if resp.hovered() {
                                                ui.ctx()
                                                    .set_cursor_icon(egui::CursorIcon::Crosshair);
                                            }

                                            // Right-click deletes hovered slice
                                            if resp.secondary_clicked() {
                                                if let Some(pos) = resp.interact_pointer_pos() {
                                                    let (px, py) = to_px(pos);
                                                    if let Some(hit) = self
                                                        .manual_slices
                                                        .iter()
                                                        .rposition(|r| {
                                                            px >= r[0]
                                                                && px < r[0] + r[2]
                                                                && py >= r[1]
                                                                && py < r[1] + r[3]
                                                        })
                                                    {
                                                        self.manual_slices.remove(hit);
                                                        if self.manual_selected == Some(hit) {
                                                            self.manual_selected = None;
                                                        } else if let Some(sel) =
                                                            self.manual_selected
                                                        {
                                                            if sel > hit {
                                                                self.manual_selected =
                                                                    Some(sel - 1);
                                                            }
                                                        }
                                                    }
                                                }
                                            }

                                            // Left-click selects an existing slice
                                            if resp.clicked() {
                                                if let Some(pos) = resp.interact_pointer_pos() {
                                                    let (px, py) = to_px(pos);
                                                    self.manual_selected =
                                                        self.manual_slices.iter().rposition(|r| {
                                                            px >= r[0]
                                                                && px < r[0] + r[2]
                                                                && py >= r[1]
                                                                && py < r[1] + r[3]
                                                        });
                                                }
                                            }

                                            // Drag to draw a new slice box
                                            if resp.drag_started_by(egui::PointerButton::Primary) {
                                                if let Some(pos) = resp.interact_pointer_pos() {
                                                    let pt = to_px(pos);
                                                    self.manual_drag_start = Some(pt);
                                                    self.manual_drag_current = Some(pt);
                                                }
                                            }
                                            if resp.dragged_by(egui::PointerButton::Primary) {
                                                if let Some(pos) = resp.interact_pointer_pos() {
                                                    self.manual_drag_current = Some(to_px(pos));
                                                }
                                            }
                                            if resp.drag_stopped_by(egui::PointerButton::Primary) {
                                                if let (Some((x0, y0)), Some((x1, y1))) =
                                                    (self.manual_drag_start, self.manual_drag_current)
                                                {
                                                    let min_x = x0.min(x1);
                                                    let min_y = y0.min(y1);
                                                    let w = x0.abs_diff(x1) + 1;
                                                    let h = y0.abs_diff(y1) + 1;
                                                    if w >= 2 || h >= 2 {
                                                        self.manual_slices
                                                            .push([min_x, min_y, w, h]);
                                                        self.manual_selected =
                                                            Some(self.manual_slices.len() - 1);
                                                    }
                                                }
                                                self.manual_drag_start = None;
                                                self.manual_drag_current = None;
                                            }

                                            // Draw existing manual slices
                                            for (i, &[cx, cy, cw, ch]) in
                                                self.manual_slices.iter().enumerate()
                                            {
                                                let is_sel = self.manual_selected == Some(i);
                                                let cell_rect = Rect::from_min_size(
                                                    Pos2::new(
                                                        rect.left() + cx as f32 * scale,
                                                        rect.top() + cy as f32 * scale,
                                                    ),
                                                    Vec2::new(cw as f32 * scale, ch as f32 * scale),
                                                );
                                                let fill = if is_sel {
                                                    Color32::from_rgba_unmultiplied(
                                                        0x38, 0xBD, 0xF8, 45,
                                                    )
                                                } else {
                                                    Color32::from_rgba_unmultiplied(
                                                        0x22, 0xC5, 0x5E, 22,
                                                    )
                                                };
                                                let stroke = if is_sel {
                                                    Stroke::new(2.0_f32, theme::INFO)
                                                } else {
                                                    Stroke::new(1.3_f32, theme::SUCCESS)
                                                };
                                                painter.rect_filled(cell_rect, 0.0, fill);
                                                painter.rect_stroke(cell_rect, 0.0, stroke);

                                                // Small index badge
                                                let tag = format!("{}", i + 1);
                                                let tag_rect = Rect::from_min_size(
                                                    cell_rect.min,
                                                    Vec2::new(
                                                        (tag.len() as f32 * 6.0 + 6.0).max(14.0),
                                                        13.0,
                                                    ),
                                                );
                                                painter.rect_filled(
                                                    tag_rect,
                                                    2.0,
                                                    if is_sel {
                                                        theme::INFO
                                                    } else {
                                                        Color32::from_rgba_unmultiplied(
                                                            0x0D, 0x10, 0x17, 210,
                                                        )
                                                    },
                                                );
                                                painter.text(
                                                    tag_rect.center(),
                                                    egui::Align2::CENTER_CENTER,
                                                    tag,
                                                    egui::FontId::monospace(9.5),
                                                    if is_sel {
                                                        Color32::BLACK
                                                    } else {
                                                        Color32::WHITE
                                                    },
                                                );
                                            }

                                            // Draw active drag preview
                                            if let (Some((x0, y0)), Some((x1, y1))) =
                                                (self.manual_drag_start, self.manual_drag_current)
                                            {
                                                let min_x = x0.min(x1);
                                                let min_y = y0.min(y1);
                                                let w = x0.abs_diff(x1) + 1;
                                                let h = y0.abs_diff(y1) + 1;
                                                let drag_rect = Rect::from_min_size(
                                                    Pos2::new(
                                                        rect.left() + min_x as f32 * scale,
                                                        rect.top() + min_y as f32 * scale,
                                                    ),
                                                    Vec2::new(w as f32 * scale, h as f32 * scale),
                                                );
                                                painter.rect_filled(
                                                    drag_rect,
                                                    0.0,
                                                    Color32::from_rgba_unmultiplied(
                                                        0x38, 0xBD, 0xF8, 45,
                                                    ),
                                                );
                                                painter.rect_stroke(
                                                    drag_rect,
                                                    0.0,
                                                    Stroke::new(1.8_f32, theme::INFO),
                                                );
                                                painter.text(
                                                    Pos2::new(
                                                        drag_rect.center().x,
                                                        (drag_rect.top() - 8.0)
                                                            .max(rect.top() + 8.0),
                                                    ),
                                                    egui::Align2::CENTER_CENTER,
                                                    format!("{w}×{h}"),
                                                    egui::FontId::monospace(11.0),
                                                    theme::INFO,
                                                );
                                            }
                                        }
                                    });

                                // Fine-tune bar for selected manual slice
                                if self.slicer_params.mode == SliceMode::Manual {
                                    if let Some(sel_i) = self.manual_selected {
                                        if sel_i < self.manual_slices.len() {
                                            ui.add_space(4.0);
                                            ui.separator();
                                            ui.horizontal_wrapped(|ui| {
                                                let r = &mut self.manual_slices[sel_i];
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "Cut #{}:",
                                                        sel_i + 1
                                                    ))
                                                    .strong()
                                                    .color(theme::INFO),
                                                );
                                                ui.add(
                                                    egui::DragValue::new(&mut r[0])
                                                        .range(0..=img_w.saturating_sub(1))
                                                        .prefix("X:"),
                                                );
                                                ui.add(
                                                    egui::DragValue::new(&mut r[1])
                                                        .range(0..=img_h.saturating_sub(1))
                                                        .prefix("Y:"),
                                                );
                                                ui.add(
                                                    egui::DragValue::new(&mut r[2])
                                                        .range(1..=img_w.max(1))
                                                        .prefix("W:"),
                                                );
                                                ui.add(
                                                    egui::DragValue::new(&mut r[3])
                                                        .range(1..=img_h.max(1))
                                                        .prefix("H:"),
                                                );
                                                if ui
                                                    .small_button("Trim Transparent")
                                                    .on_hover_text(
                                                        "Tighten cut box to non-transparent pixels",
                                                    )
                                                    .clicked()
                                                {
                                                    trigger_trim_selected = true;
                                                }
                                                if ui
                                                    .small_button(
                                                        egui::RichText::new("Delete Cut")
                                                            .color(theme::DANGER),
                                                    )
                                                    .clicked()
                                                {
                                                    self.manual_slices.remove(sel_i);
                                                    self.manual_selected = None;
                                                }
                                            });
                                        }
                                    }
                                }
                            });
                    } else {
                        ui.colored_label(
                            theme::WARNING,
                            format!("Could not load {}", self.slicer_png),
                        );
                    }
                } else {
                    ui.label(
                        egui::RichText::new(
                            "Select a PNG from this FPG folder or click \"Browse PNG…\" to load a spritesheet.",
                        )
                        .color(theme::TEXT_SECONDARY),
                    );
                }

                // Deferred manual slicer actions (outside textures borrow)
                if trigger_convert_to_manual {
                    self.manual_slices = valid_cells.clone();
                    self.manual_selected = if self.manual_slices.is_empty() {
                        None
                    } else {
                        Some(0)
                    };
                    self.slicer_params.mode = SliceMode::Manual;
                }
                if trigger_auto_detect {
                    if let Some(cached) = self.textures.get(&self.slicer_png) {
                        self.manual_slices = auto_detect_sprite_rects(&cached.rgba);
                        self.manual_selected = if self.manual_slices.is_empty() {
                            None
                        } else {
                            Some(0)
                        };
                        valid_cells = self.manual_slices.clone();
                    }
                }
                if trigger_trim_selected {
                    if let (Some(sel_i), Some(cached)) =
                        (self.manual_selected, self.textures.get(&self.slicer_png))
                    {
                        if let Some(&r) = self.manual_slices.get(sel_i) {
                            if let Some(trimmed) = trim_rect_transparent(&cached.rgba, r) {
                                self.manual_slices[sel_i] = trimmed;
                            }
                        }
                    }
                }
                if self.slicer_params.mode == SliceMode::Manual {
                    valid_cells = self.manual_slices.clone();
                }

                ui.add_space(10.0);
                let mut close_now = false;
                ui.horizontal(|ui| {
                    let can_slice = !valid_cells.is_empty() && !self.slicer_png.is_empty();
                    ui.add_enabled_ui(can_slice, |ui| {
                        let btn_text = format!(
                            "Slice & Add {} Sprite{}",
                            valid_cells.len(),
                            if valid_cells.len() == 1 { "" } else { "s" }
                        );
                        if theme::pill_button(ui, &btn_text, theme::ACCENT, Color32::WHITE)
                            .clicked()
                        {
                            let first_new_idx = self.atlas.graphs.len();
                            let prefix = sanitize_identifier(&self.slicer_params.prefix);
                            let prefix = if prefix.is_empty() {
                                "sprite".to_string()
                            } else {
                                prefix
                            };
                            let mut next_id = self.slicer_params.start_id.max(1);
                            for (i, rect) in valid_cells.iter().enumerate() {
                                let (px, py) = self.slicer_params.pivot.coords(rect[2], rect[3]);
                                let alias = self
                                    .atlas
                                    .unique_alias(&format!("{}_{}", prefix, i + 1));
                                self.atlas.graphs.push(FpgGraph {
                                    id: next_id,
                                    alias: Some(alias),
                                    image: self.slicer_png.clone(),
                                    rect: Some(*rect),
                                    control_points: vec![ControlPoint {
                                        id: 0,
                                        x: px,
                                        y: py,
                                    }],
                                });
                                next_id += 1;
                            }
                            self.select_single(first_new_idx);
                            self.anim_start_idx = first_new_idx;
                            self.anim_end_idx = self.atlas.graphs.len().saturating_sub(1);
                            self.dirty = true;
                            self.pending_fit_zoom = true;
                            self.set_status(
                                format!(
                                    "Sliced {} sprites from {}",
                                    valid_cells.len(),
                                    self.slicer_png
                                ),
                                false,
                            );
                            close_now = true;
                        }
                    });
                    if ui.button("Cancel").clicked() {
                        close_now = true;
                    }
                });
                if close_now {
                    self.show_slicer_modal = false;
                }
            });

        if !open {
            self.show_slicer_modal = false;
        }
    }

    fn render_new_sprite_modal(
        &mut self,
        ctx: &egui::Context,
        actions: &mut Vec<FpgEditorAction>,
    ) {
        if !self.show_new_sprite_modal {
            return;
        }
        let mut open = self.show_new_sprite_modal;

        egui::Window::new("New Blank Sprite")
            .id(egui::Id::new(format!(
                "fpg_new_sprite_{}",
                self.fpg_dir.display()
            )))
            .open(&mut open)
            .collapsible(false)
            .default_width(380.0)
            .show(ctx, |ui| {
                egui::Grid::new("fpg_new_sprite_grid")
                    .num_columns(2)
                    .spacing([10.0, 8.0])
                    .show(ui, |ui| {
                        ui.label("PNG Filename:");
                        if ui.text_edit_singleline(&mut self.new_sprite_name).changed() {
                            let stem = Path::new(&self.new_sprite_name)
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("");
                            self.new_sprite_alias = sanitize_identifier(stem);
                        }
                        ui.end_row();

                        ui.label("Graph Alias:");
                        ui.text_edit_singleline(&mut self.new_sprite_alias);
                        ui.end_row();

                        ui.label("Presets:");
                        ui.horizontal_wrapped(|ui| {
                            for sz in [16u32, 24, 32, 48, 64] {
                                if ui.small_button(format!("{sz}×{sz}")).clicked() {
                                    self.new_sprite_w = sz;
                                    self.new_sprite_h = sz;
                                }
                            }
                        });
                        ui.end_row();

                        ui.label("Size (px):");
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut self.new_sprite_w).range(4..=512),
                            );
                            ui.label("×");
                            ui.add(
                                egui::DragValue::new(&mut self.new_sprite_h).range(4..=512),
                            );
                        });
                        ui.end_row();
                    });

                ui.add_space(4.0);
                ui.checkbox(
                    &mut self.new_sprite_open_pixel,
                    "Open immediately in Pixel Art Editor",
                );

                if !self.new_sprite_error.is_empty() {
                    ui.colored_label(theme::DANGER, &self.new_sprite_error);
                }

                ui.add_space(8.0);
                let mut close_now = false;
                ui.horizontal(|ui| {
                    if theme::pill_button(ui, "Create Sprite", theme::PURPLE, Color32::WHITE)
                        .clicked()
                    {
                        match create_blank_png(
                            &self.fpg_dir,
                            &self.new_sprite_name,
                            self.new_sprite_w,
                            self.new_sprite_h,
                        ) {
                            Ok(rel) => {
                                let id = self.atlas.next_id();
                                let alias_base = if self.new_sprite_alias.trim().is_empty() {
                                    Path::new(&rel)
                                        .file_stem()
                                        .and_then(|s| s.to_str())
                                        .unwrap_or("sprite")
                                        .to_string()
                                } else {
                                    self.new_sprite_alias.trim().to_string()
                                };
                                let alias = self.atlas.unique_alias(&alias_base);
                                self.atlas.graphs.push(FpgGraph {
                                    id,
                                    alias: Some(alias),
                                    image: rel.clone(),
                                    rect: None,
                                    control_points: vec![ControlPoint {
                                        id: 0,
                                        x: (self.new_sprite_w / 2) as i32,
                                        y: (self.new_sprite_h / 2) as i32,
                                    }],
                                });
                                self.selected_idx = Some(self.atlas.graphs.len() - 1);
                                self.dirty = true;
                                self.pending_fit_zoom = true;
                                self.refresh_folder_pngs();
                                self.set_status(format!("Created {rel} as graph #{id}"), false);
                                actions.push(FpgEditorAction::FilesChanged);
                                if self.new_sprite_open_pixel {
                                    actions.push(FpgEditorAction::OpenImageInPixelArt(
                                        self.fpg_dir.join(&rel),
                                    ));
                                }
                                close_now = true;
                            }
                            Err(e) => {
                                self.new_sprite_error = e;
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        close_now = true;
                    }
                });
                if close_now {
                    self.show_new_sprite_modal = false;
                }
            });

        if !open {
            self.show_new_sprite_modal = false;
        }
    }
}

fn set_or_insert_cp(graph: &mut FpgGraph, cp_id: u32, x: i32, y: i32) {
    if let Some(cp) = graph.control_points.iter_mut().find(|c| c.id == cp_id) {
        cp.x = x;
        cp.y = y;
    } else {
        graph.control_points.push(ControlPoint { id: cp_id, x, y });
        graph.control_points.sort_by_key(|c| c.id);
    }
}

fn next_free_cp_id(cps: &[ControlPoint]) -> u32 {
    let used: HashSet<u32> = cps.iter().map(|c| c.id).collect();
    let mut id = 1u32;
    while used.contains(&id) {
        id += 1;
    }
    id
}

fn graph_short_label(g: &FpgGraph) -> String {
    match g.alias.as_deref().filter(|s| !s.is_empty()) {
        Some(a) => format!("#{} {}", g.id, a),
        None => format!("#{} ({})", g.id, g.image),
    }
}

fn truncate_str(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

fn fit_aspect_rect(container: Rect, src_w: f32, src_h: f32) -> Rect {
    let sw = src_w.max(1.0);
    let sh = src_h.max(1.0);
    let scale = (container.width() / sw).min(container.height() / sh);
    let size = Vec2::new(sw * scale, sh * scale);
    Rect::from_center_size(container.center(), size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fpg_atlas_parse_and_roundtrip() {
        let json = r#"{
            "version": "1.0",
            "name": "shmup_sprites",
            "graphs": [
                {
                    "id": 1,
                    "alias": "player_ship",
                    "image": "player.png",
                    "control_points": [
                        { "id": 0, "x": 8, "y": 8 },
                        { "id": 1, "x": 8, "y": 0 }
                    ]
                },
                {
                    "id": 2,
                    "alias": "enemy_1",
                    "image": "enemies_sheet.png",
                    "rect": [0, 0, 16, 16]
                }
            ]
        }"#;
        let atlas = FpgAtlas::from_json_str(json).expect("parse atlas");
        assert_eq!(atlas.graphs.len(), 2);
        assert_eq!(atlas.graphs[0].control_points.len(), 2);
        assert_eq!(atlas.graphs[1].rect, Some([0, 0, 16, 16]));
        assert_eq!(atlas.next_id(), 3);

        let out = atlas.to_json_string().unwrap();
        let reparsed = FpgAtlas::from_json_str(&out).unwrap();
        assert_eq!(atlas, reparsed);
    }

    #[test]
    fn test_atlas_validation_renumber_and_unique_alias() {
        let mut atlas = FpgAtlas::new_empty(Some("demo".to_string()));
        atlas.graphs.push(FpgGraph {
            id: 5,
            alias: Some("hero".to_string()),
            image: "missing.png".to_string(),
            rect: None,
            control_points: vec![],
        });
        atlas.graphs.push(FpgGraph {
            id: 5,
            alias: Some("hero".to_string()),
            image: "missing.png".to_string(),
            rect: None,
            control_points: vec![],
        });

        let val = atlas.validate(Path::new("/nonexistent_divyr_test_dir"), &HashMap::new());
        assert!(val.duplicate_ids.contains(&5));
        assert!(val.duplicate_aliases.contains("hero"));
        assert!(val.missing_images.contains("missing.png"));

        assert_eq!(atlas.unique_alias("hero"), "hero_2");
        assert_eq!(atlas.unique_alias("Enemy Ship!"), "enemy_ship");

        let fixed = atlas.fix_duplicate_ids();
        assert_eq!(fixed, 1);
        assert_ne!(atlas.graphs[0].id, atlas.graphs[1].id);

        atlas.renumber_ids(10, 5);
        assert_eq!(atlas.graphs[0].id, 10);
        assert_eq!(atlas.graphs[1].id, 15);
    }

    #[test]
    fn test_compute_slice_cells_with_empty_skip_and_spacing() {
        // 34x16 sheet: two 16x16 tiles with 2px spacing. Left tile opaque, right tile empty.
        let mut img = image::RgbaImage::new(34, 16);
        img.put_pixel(4, 4, image::Rgba([255, 0, 0, 255]));

        let params = SliceParams {
            mode: SliceMode::TileSize,
            tile_w: 16,
            tile_h: 16,
            spacing_x: 2,
            skip_empty: true,
            ..SliceParams::default()
        };
        let cells = compute_slice_cells(&img, &params);
        assert_eq!(cells.len(), 2);
        assert_eq!(cells[0].rect, [0, 0, 16, 16]);
        assert!(!cells[0].is_empty);
        assert_eq!(cells[1].rect, [18, 0, 16, 16]);
        assert!(cells[1].is_empty);

        // GridCount mode: 2 cols x 1 row with 2px spacing -> 16x16 tiles
        let grid_params = SliceParams {
            mode: SliceMode::GridCount,
            cols: 2,
            rows: 1,
            spacing_x: 2,
            ..SliceParams::default()
        };
        let grid_cells = compute_slice_cells(&img, &grid_params);
        assert_eq!(grid_cells.len(), 2);
        assert_eq!(grid_cells[0].rect, [0, 0, 16, 16]);
        assert_eq!(grid_cells[1].rect, [18, 0, 16, 16]);
    }

    #[test]
    fn test_copy_and_create_blank_png_in_temp_fpg() {
        let base = std::env::temp_dir().join(format!(
            "divyr_fpg_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let fpg_dir = base.join("sprites.dfpg");
        let ext_dir = base.join("external");
        std::fs::create_dir_all(&ext_dir).unwrap();

        FpgAtlas::create_empty_on_disk(&fpg_dir, Some("test_lib".to_string())).unwrap();
        let created = create_blank_png(&fpg_dir, "hero", 16, 16).unwrap();
        assert_eq!(created, "hero.png");
        assert!(fpg_dir.join("hero.png").is_file());

        // Copy external PNG with same filename -> should auto-rename to hero_2.png
        let ext_png = ext_dir.join("hero.png");
        let pixels = vec![255u8; 8 * 8 * 4];
        image::save_buffer(&ext_png, &pixels, 8, 8, image::ColorType::Rgba8).unwrap();
        let (rel, copied) = copy_png_into_fpg_dir(&fpg_dir, &ext_png).unwrap();
        assert!(copied);
        assert_eq!(rel, "hero_2.png");

        // Re-importing already-inside file should NOT copy
        let (rel_same, copied_same) =
            copy_png_into_fpg_dir(&fpg_dir, &fpg_dir.join("hero.png")).unwrap();
        assert!(!copied_same);
        assert_eq!(rel_same, "hero.png");

        let pngs = list_pngs_in_dir(&fpg_dir);
        assert_eq!(pngs, vec!["hero.png".to_string(), "hero_2.png".to_string()]);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_fpg_side_panes_keep_resized_width_across_frames() {
        let base = std::env::temp_dir().join(format!(
            "divyr_fpg_resize_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let fpg_dir = base.join("sprites.dfpg");

        let mut atlas = FpgAtlas::new_empty(Some("resize_test".to_string()));
        std::fs::create_dir_all(&fpg_dir).unwrap();
        let px = vec![255u8; 16 * 16 * 4];
        image::save_buffer(fpg_dir.join("sp.png"), &px, 16, 16, image::ColorType::Rgba8).unwrap();
        for id in 1..=12u32 {
            atlas.graphs.push(FpgGraph {
                id,
                alias: Some(format!("sprite_{id}")),
                image: "sp.png".to_string(),
                rect: None,
                control_points: Vec::new(),
            });
        }
        atlas.save(&fpg_dir).unwrap();

        let mut editor = FpgEditor::open(fpg_dir).unwrap();
        let ctx = egui::Context::default();
        theme::apply_theme(&ctx);

        let run_frame = |ed: &mut FpgEditor, events: Vec<egui::Event>| {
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

        // Initial settle frames
        run_frame(&mut editor, vec![]);
        run_frame(&mut editor, vec![]);
        assert!((editor.left_panel_width - 256.0).abs() < 1.0);
        assert!((editor.right_panel_width - 296.0).abs() < 1.0);

        // Drag left splitter from x=258.5 -> x=195.0
        let left_start = Pos2::new(258.5, 350.0);
        let left_end = Pos2::new(195.0, 350.0);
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
        run_frame(
            &mut editor,
            vec![egui::Event::PointerMoved(left_end)],
        );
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

        // Drag right splitter from x=(1200-296-2.5)=901.5 -> x=960.0 (width 240.0)
        let right_start = Pos2::new(901.5, 350.0);
        let right_end = Pos2::new(960.0, 350.0);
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
        run_frame(
            &mut editor,
            vec![egui::Event::PointerMoved(right_end)],
        );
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

        // Run 25 idle frames; widths must NOT snap back to 256/296 or drift to max
        for _ in 0..25 {
            run_frame(&mut editor, vec![]);
        }

        assert!(
            (editor.left_panel_width - 195.0).abs() <= 1.0,
            "left_panel_width drifted to {}",
            editor.left_panel_width
        );
        assert!(
            (editor.right_panel_width - 240.0).abs() <= 1.0,
            "right_panel_width drifted to {}",
            editor.right_panel_width
        );

        // Verify the sprite gallery is visible right below the search bar (not pushed off-screen)
        assert_eq!(editor.selected_idx, Some(0));
        let card2 = Pos2::new(140.0, 130.0);
        run_frame(
            &mut editor,
            vec![
                egui::Event::PointerMoved(card2),
                egui::Event::PointerButton {
                    pos: card2,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        run_frame(
            &mut editor,
            vec![
                egui::Event::PointerMoved(card2),
                egui::Event::PointerButton {
                    pos: card2,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
        );
        assert_eq!(
            editor.selected_idx,
            Some(1),
            "second sprite card in FPG gallery should be visible and clickable"
        );

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_fpg_multi_select_shift_ctrl_and_bulk_delete() {
        let base = std::env::temp_dir().join(format!("divyr_fpg_msel_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let mut atlas = FpgAtlas::new_empty(None);
        for id in 1..=6u32 {
            atlas.graphs.push(FpgGraph {
                id,
                alias: Some(format!("s{id}")),
                image: "sheet.png".to_string(),
                rect: Some([0, 0, 8, 8]),
                control_points: vec![],
            });
        }
        atlas.save(&base).unwrap();

        let mut editor = FpgEditor::open(base.clone()).unwrap();
        let vis: Vec<usize> = (0..6).collect();
        assert_eq!(editor.selected_indices.len(), 1);
        assert!(editor.selected_indices.contains(&0));

        // Shift+Click on index 3 selects 0..=3
        editor.handle_graph_click(3, &vis, false, true);
        assert_eq!(
            editor.selected_indices.iter().copied().collect::<Vec<_>>(),
            vec![0, 1, 2, 3]
        );

        // Ctrl+Click on index 1 toggles it off
        editor.handle_graph_click(1, &vis, true, false);
        assert_eq!(
            editor.selected_indices.iter().copied().collect::<Vec<_>>(),
            vec![0, 2, 3]
        );

        // Ctrl+Click on index 5 adds it
        editor.handle_graph_click(5, &vis, true, false);
        assert_eq!(
            editor.selected_indices.iter().copied().collect::<Vec<_>>(),
            vec![0, 2, 3, 5]
        );

        // Bulk delete removes indices 0, 2, 3, 5 -> leaves IDs 2 and 5
        editor.remove_selected_graphs();
        let remaining_ids: Vec<u32> = editor.atlas.graphs.iter().map(|g| g.id).collect();
        assert_eq!(remaining_ids, vec![2, 5]);
        assert_eq!(editor.selected_indices.len(), 1);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_auto_detect_and_trim_sprite_rects() {
        let mut img = image::RgbaImage::from_pixel(32, 32, image::Rgba([0, 0, 0, 0]));
        // Island 1: (2,3)..(5,6) -> [2, 3, 4, 4]
        for y in 3..=6 {
            for x in 2..=5 {
                img.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            }
        }
        // Island 2: (14,4)..(16,8) -> [14, 4, 3, 5]
        for y in 4..=8 {
            for x in 14..=16 {
                img.put_pixel(x, y, image::Rgba([0, 255, 0, 255]));
            }
        }
        // Island 3: (4,20)..(9,23) -> [4, 20, 6, 4]
        for y in 20..=23 {
            for x in 4..=9 {
                img.put_pixel(x, y, image::Rgba([0, 0, 255, 255]));
            }
        }

        let rects = auto_detect_sprite_rects(&img);
        assert_eq!(rects, vec![[2, 3, 4, 4], [14, 4, 3, 5], [4, 20, 6, 4]]);

        let trimmed = trim_rect_transparent(&img, [0, 0, 10, 10]);
        assert_eq!(trimmed, Some([2, 3, 4, 4]));
        assert_eq!(trim_rect_transparent(&img, [25, 25, 5, 5]), None);

        // Regression test: tall sprite overlapping two vertically separated sprites
        // must not panic due to non-transitive comparator
        let mut tricky = image::RgbaImage::from_pixel(64, 64, image::Rgba([0, 0, 0, 0]));
        for y in 2..=50 {
            for x in 20..=24 {
                tricky.put_pixel(x, y, image::Rgba([255, 0, 0, 255]));
            }
        }
        for y in 2..=10 {
            for x in 35..=40 {
                tricky.put_pixel(x, y, image::Rgba([0, 255, 0, 255]));
            }
        }
        for y in 40..=50 {
            for x in 5..=10 {
                tricky.put_pixel(x, y, image::Rgba([0, 0, 255, 255]));
            }
        }
        let tricky_rects = auto_detect_sprite_rects(&tricky);
        assert_eq!(tricky_rects.len(), 3);
    }
}
