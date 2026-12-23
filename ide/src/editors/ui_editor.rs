use std::collections::HashMap;
use std::path::{Path, PathBuf};

use egui::{
    Align2, Color32, ColorImage, FontId, Pos2, Rect, Rounding, ScrollArea, Sense, Stroke,
    TextureHandle, TextureOptions, Ui, Vec2,
};
use taffy::prelude::{
    AlignItems, AlignSelf, AvailableSpace, Dimension, Display, FlexDirection, FlexWrap,
    JustifyContent, LengthPercentage, LengthPercentageAuto, NodeId, Position, Rect as TaffyRect,
    Size as TaffySize, Style as TaffyStyle, TaffyTree,
};

use crate::editors::code::{highlight_dcss, highlight_dui};
use crate::editors::fpg::FpgAtlas;
use crate::editors::ui_builder::{
    parse_dui, render_hierarchy_and_palette, render_property_inspector, scan_project_fpg_sprites,
    serialize_dui, DomNode, FpgSpriteOption, ParsedDocument, StyleTarget, UiDiagnostic,
};
use crate::editors::ui_css::{
    parse_image_source, Align, AlignSelf as CssAlignSelf, BgImage, ComputedStyle, CssDiagnostic,
    DisplayMode, ElementMatchInfo, FlexDir, FlexWrapMode, Justify, LengthVal, Overflow,
    PointerEvents, PositionMode, Stylesheet, TextAlign, Visibility,
};
use crate::theme;

#[derive(Debug, Clone)]
pub enum UiEditorAction {
    None,
    Saved(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorMode {
    VisualBuilder,
    SplitCode,
    Code,
}

impl EditorMode {
    fn label(self) -> &'static str {
        match self {
            Self::VisualBuilder => "Visual Builder",
            Self::SplitCode => "Split Code",
            Self::Code => "Code",
        }
    }

    const ALL: [Self; 3] = [Self::VisualBuilder, Self::SplitCode, Self::Code];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CanvasMode {
    Edit,
    Interact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActiveCodeTab {
    Dui,
    Dcss,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResolutionPreset {
    Project,
    R320x240,
    R640x360,
    R1280x720,
    R1920x1080,
}

impl ResolutionPreset {
    fn label(self, project_res: [u32; 2]) -> String {
        match self {
            Self::Project => format!("Project ({}x{})", project_res[0], project_res[1]),
            Self::R320x240 => "320x240".to_string(),
            Self::R640x360 => "640x360".to_string(),
            Self::R1280x720 => "1280x720".to_string(),
            Self::R1920x1080 => "1920x1080".to_string(),
        }
    }

    fn resolve(self, project_res: [u32; 2]) -> [u32; 2] {
        match self {
            Self::Project => [project_res[0].max(64), project_res[1].max(64)],
            Self::R320x240 => [320, 240],
            Self::R640x360 => [640, 360],
            Self::R1280x720 => [1280, 720],
            Self::R1920x1080 => [1920, 1080],
        }
    }

    const ALL: [Self; 5] = [
        Self::Project,
        Self::R320x240,
        Self::R640x360,
        Self::R1280x720,
        Self::R1920x1080,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ZoomPreset {
    Fit,
    X1,
    X2,
    X3,
}

impl ZoomPreset {
    fn label(self) -> &'static str {
        match self {
            Self::Fit => "Fit",
            Self::X1 => "1x",
            Self::X2 => "2x",
            Self::X3 => "3x",
        }
    }

    const ALL: [Self; 4] = [Self::Fit, Self::X1, Self::X2, Self::X3];
}

#[derive(Debug, Clone)]
struct LayoutNode {
    node_idx: usize,
    tag: String,
    id: Option<String>,
    classes: Vec<String>,
    text: String,
    attrs: HashMap<String, String>,
    style: ComputedStyle,
    fill_style: Option<ComputedStyle>,
    thumb_style: Option<ComputedStyle>,
    /// Absolute logical rect inside the UI canvas `(x, y, w, h)`.
    rect: [f32; 4],
    /// Absolute logical content rect `(x, y, w, h)` after border + padding.
    content_rect: [f32; 4],
    hovered: bool,
    active: bool,
    focused: bool,
    disabled: bool,
    children: Vec<LayoutNode>,
}

#[derive(Debug, Clone, Copy)]
struct IntrinsicSize {
    width: f32,
    height: f32,
}

struct LoadedFpgGraph {
    id: u32,
    alias: Option<String>,
    image: String,
    rect: Option<[u32; 4]>,
    nine_slice: Option<[u32; 4]>,
}

struct LoadedFpg {
    dir: PathBuf,
    graphs: Vec<LoadedFpgGraph>,
}

struct ResolvedTexture {
    id: egui::TextureId,
    tex_w: u32,
    tex_h: u32,
    src_rect: [u32; 4],
    nine_slice: Option<[u32; 4]>,
}

struct HitInfo {
    node_idx: usize,
    tag: String,
    selector_desc: String,
    rect: [f32; 4],
    content_rect: [f32; 4],
    hovered: bool,
    active: bool,
    focused: bool,
    disabled: bool,
}

pub struct UiEditor {
    dui_path: PathBuf,
    project_root: Option<PathBuf>,
    project_resolution: [u32; 2],

    dui_text: String,
    dui_dirty: bool,

    dcss_path: Option<PathBuf>,
    dcss_href: Option<String>,
    dcss_text: String,
    dcss_dirty: bool,

    mode: EditorMode,
    canvas_mode: CanvasMode,
    active_tab: ActiveCodeTab,
    res_preset: ResolutionPreset,
    zoom_preset: ZoomPreset,
    sim_hover: bool,
    sim_focus: bool,
    wireframe: bool,
    diagnostics_expanded: bool,
    split_ratio: f32,

    // Visual Builder state
    selected_node: Option<usize>,
    style_target: StyleTarget,
    fpg_sprites: Vec<FpgSpriteOption>,
    undo_stack: Vec<(String, String)>,

    status_msg: String,
    diagnostics: Vec<UiDiagnostic>,
    last_valid_doc: Option<ParsedDocument>,
    xml_has_error: bool,

    // Interactive preview state (keyed by DomNode::id_index)
    hovered_node: Option<usize>,
    active_node: Option<usize>,
    focused_node: Option<usize>,
    dragging_slider: Option<(usize, [f32; 4], f32, f32, f32)>,
    slider_overrides: HashMap<usize, f32>,
    scroll_offsets: HashMap<usize, f32>,

    // Texture & FPG caches
    png_cache: HashMap<PathBuf, Option<(TextureHandle, u32, u32)>>,
    fpg_cache: HashMap<String, Option<LoadedFpg>>,
}

impl UiEditor {
    pub fn open(
        path: PathBuf,
        project_root: Option<PathBuf>,
        resolution: [u32; 2],
    ) -> Result<Self, String> {
        let dui_text = std::fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        let fpg_sprites = scan_project_fpg_sprites(project_root.as_deref(), &path);
        let mut editor = Self {
            dui_path: path,
            project_root,
            project_resolution: [resolution[0].max(64), resolution[1].max(64)],
            dui_text,
            dui_dirty: false,
            dcss_path: None,
            dcss_href: None,
            dcss_text: String::new(),
            dcss_dirty: false,
            mode: EditorMode::VisualBuilder,
            canvas_mode: CanvasMode::Edit,
            active_tab: ActiveCodeTab::Dui,
            res_preset: ResolutionPreset::Project,
            zoom_preset: ZoomPreset::Fit,
            sim_hover: true,
            sim_focus: true,
            wireframe: false,
            diagnostics_expanded: true,
            split_ratio: 0.46,
            selected_node: Some(0),
            style_target: StyleTarget::Inline,
            fpg_sprites,
            undo_stack: Vec::new(),
            status_msg: String::new(),
            diagnostics: Vec::new(),
            last_valid_doc: None,
            xml_has_error: false,
            hovered_node: None,
            active_node: None,
            focused_node: None,
            dragging_slider: None,
            slider_overrides: HashMap::new(),
            scroll_offsets: HashMap::new(),
            png_cache: HashMap::new(),
            fpg_cache: HashMap::new(),
        };
        editor.sync_parsed_state(true);
        Ok(editor)
    }

    pub fn path(&self) -> &Path {
        &self.dui_path
    }

    pub fn active_file_path(&self) -> &Path {
        match self.active_tab {
            ActiveCodeTab::Dui => &self.dui_path,
            ActiveCodeTab::Dcss => self.dcss_path.as_deref().unwrap_or(&self.dui_path),
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dui_dirty || self.dcss_dirty
    }

    pub fn save(&mut self) -> Result<Vec<PathBuf>, String> {
        let mut saved = Vec::new();
        let save_both = !self.dui_dirty && !self.dcss_dirty;
        if self.dui_dirty || save_both {
            std::fs::write(&self.dui_path, &self.dui_text)
                .map_err(|e| format!("Failed to save {}: {e}", self.dui_path.display()))?;
            self.dui_dirty = false;
            saved.push(self.dui_path.clone());
        }
        if self.dcss_dirty {
            if let Some(dcss_path) = &self.dcss_path {
                if let Some(parent) = dcss_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::write(dcss_path, &self.dcss_text)
                    .map_err(|e| format!("Failed to save {}: {e}", dcss_path.display()))?;
                self.dcss_dirty = false;
                saved.push(dcss_path.clone());
            }
        }
        self.status_msg = match saved.len() {
            0 => "Saved".to_string(),
            1 => format!(
                "Saved {}",
                saved[0]
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("file")
            ),
            n => format!("Saved {n} files"),
        };
        Ok(saved)
    }

    pub fn set_resolution(&mut self, res: [u32; 2]) {
        self.project_resolution = [res[0].max(64), res[1].max(64)];
    }

    pub fn set_split_code_mode(&mut self) {
        self.mode = EditorMode::SplitCode;
    }

    pub fn reload_from_disk(&mut self) -> Result<(), String> {
        self.dui_text = std::fs::read_to_string(&self.dui_path)
            .map_err(|e| format!("Failed to read {}: {e}", self.dui_path.display()))?;
        self.dui_dirty = false;
        self.dcss_dirty = false;
        self.dcss_href = None;
        self.png_cache.clear();
        self.fpg_cache.clear();
        self.slider_overrides.clear();
        self.scroll_offsets.clear();
        self.fpg_sprites = scan_project_fpg_sprites(self.project_root.as_deref(), &self.dui_path);
        self.sync_parsed_state(true);
        self.status_msg = "Reloaded from disk".to_string();
        Ok(())
    }

    fn push_undo_snapshot(&mut self, prev_dui: String, prev_dcss: String) {
        if let Some((last_dui, last_dcss)) = self.undo_stack.last() {
            if *last_dui == prev_dui && *last_dcss == prev_dcss {
                return;
            }
        }
        if self.undo_stack.len() >= 50 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push((prev_dui, prev_dcss));
    }

    fn perform_undo(&mut self) {
        if let Some((prev_dui, prev_dcss)) = self.undo_stack.pop() {
            if self.dui_text != prev_dui {
                self.dui_text = prev_dui;
                self.dui_dirty = true;
            }
            if self.dcss_text != prev_dcss {
                self.dcss_text = prev_dcss;
                self.dcss_dirty = true;
            }
            self.sync_parsed_state(false);
            self.status_msg = "Undid edit".to_string();
        }
    }

    fn resolve_relative_asset(&self, rel: &str) -> PathBuf {
        let p = Path::new(rel);
        if p.is_absolute() {
            return p.to_path_buf();
        }
        if let Some(parent) = self.dui_path.parent() {
            let candidate = parent.join(p);
            if candidate.exists() {
                return candidate;
            }
        }
        if let Some(root) = &self.project_root {
            let candidate = root.join(p);
            if candidate.exists() {
                return candidate;
            }
        }
        self.dui_path
            .parent()
            .map(|parent| parent.join(p))
            .unwrap_or_else(|| p.to_path_buf())
    }

    fn sync_parsed_state(&mut self, force_load_css: bool) {
        self.diagnostics.clear();
        match parse_dui(&self.dui_text) {
            Ok(doc) => {
                self.xml_has_error = false;
                let linked_href = doc.linked_stylesheets.first().cloned();
                if linked_href != self.dcss_href || force_load_css {
                    if !self.dcss_dirty || force_load_css {
                        self.dcss_href = linked_href.clone();
                        if let Some(href) = linked_href {
                            let resolved = self.resolve_relative_asset(&href);
                            let content = std::fs::read_to_string(&resolved).unwrap_or_default();
                            self.dcss_path = Some(resolved);
                            self.dcss_text = content;
                            self.dcss_dirty = false;
                        } else {
                            self.dcss_path = None;
                            self.dcss_text.clear();
                            self.dcss_dirty = false;
                            if self.active_tab == ActiveCodeTab::Dcss {
                                self.active_tab = ActiveCodeTab::Dui;
                            }
                        }
                    }
                }
                self.last_valid_doc = Some(doc);
            }
            Err(diag) => {
                self.xml_has_error = true;
                self.diagnostics.push(diag);
            }
        }

        // Parse paired .dcss + inline <style> diagnostics
        let linked_sheet = Stylesheet::parse(&self.dcss_text);
        for d in linked_sheet.diagnostics {
            self.diagnostics.push(UiDiagnostic {
                source: "DCSS",
                line: d.line,
                col: d.col,
                message: d.message,
            });
        }
        if let Some(doc) = &self.last_valid_doc {
            if !doc.inline_css.trim().is_empty() {
                let inline_sheet = Stylesheet::parse(&doc.inline_css);
                for CssDiagnostic { line, col, message } in inline_sheet.diagnostics {
                    self.diagnostics.push(UiDiagnostic {
                        source: "<style>",
                        line,
                        col,
                        message,
                    });
                }
            }
        }
    }

    fn effective_stylesheet(&self) -> Stylesheet {
        let mut combined = String::new();
        if !self.dcss_text.is_empty() {
            combined.push_str(&self.dcss_text);
            combined.push('\n');
        }
        if let Some(doc) = &self.last_valid_doc {
            if !doc.inline_css.trim().is_empty() {
                combined.push_str(&doc.inline_css);
            }
        }
        Stylesheet::parse(&combined)
    }

    pub fn ui(&mut self, ui: &mut Ui) -> UiEditorAction {
        let mut action = UiEditorAction::None;

        // Shortcuts: Ctrl+S (save), Ctrl+Z (undo visual edits when not inside text input)
        let (ctrl, shift) =
            ui.input(|i| (i.modifiers.ctrl || i.modifiers.mac_cmd, i.modifiers.shift));
        if ctrl && !shift && ui.input(|i| i.key_pressed(egui::Key::S)) {
            match self.save() {
                Ok(paths) => {
                    if let Some(first) = paths.into_iter().next() {
                        action = UiEditorAction::Saved(first);
                    }
                }
                Err(e) => self.status_msg = e,
            }
        }
        if ctrl
            && !shift
            && !ui.ctx().wants_keyboard_input()
            && ui.input(|i| i.key_pressed(egui::Key::Z))
        {
            self.perform_undo();
        }

        // Top toolbar
        self.render_toolbar(ui, &mut action);

        match self.mode {
            EditorMode::VisualBuilder => self.render_visual_builder_mode(ui),
            EditorMode::SplitCode => self.render_split_code_mode(ui),
            EditorMode::Code => self.render_code_pane(ui),
        }

        action
    }

    fn render_visual_builder_mode(&mut self, ui: &mut Ui) {
        let available = ui.available_size();
        let total_w = available.x.max(600.0);
        let total_h = available.y.max(240.0);
        let left_w = (total_w * 0.22).clamp(200.0, 270.0);
        let right_w = (total_w * 0.27).clamp(240.0, 320.0);
        let center_w = (total_w - left_w - right_w).max(200.0);

        let stylesheet = self.effective_stylesheet();

        // Precompute selected node's computed style for the property inspector
        let selected_computed = self
            .last_valid_doc
            .as_ref()
            .and_then(|d| d.root.as_ref())
            .and_then(|root| {
                self.selected_node.and_then(|idx| {
                    resolve_node_style_by_index(root, idx, &stylesheet)
                })
            });

        let mut pending_dui_resync = false;
        let mut pending_dcss_resync = false;
        let prev_dui = self.dui_text.clone();
        let prev_dcss = self.dcss_text.clone();

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;

            // Left Pane: Hierarchy & Widget Palette
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, total_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    if let Some(mut doc) = self.last_valid_doc.clone() {
                        let edit_res = render_hierarchy_and_palette(
                            ui,
                            &mut doc,
                            &mut self.selected_node,
                            &self.dui_path,
                        );
                        if edit_res.dui_changed {
                            self.push_undo_snapshot(prev_dui.clone(), prev_dcss.clone());
                            self.dui_text = serialize_dui(&doc);
                            self.dui_dirty = true;
                            self.last_valid_doc = Some(doc);
                            pending_dui_resync = true;
                        }
                    } else {
                        egui::Frame::none()
                            .fill(theme::BG_PANEL)
                            .inner_margin(egui::Margin::same(10.0))
                            .show(ui, |ui| {
                                ui.label(
                                    egui::RichText::new("Fix XML syntax in Code mode to use Visual Builder")
                                        .color(theme::WARNING)
                                        .size(12.0),
                                );
                            });
                    }
                },
            );

            // Center Pane: Interactive / Editable Canvas
            ui.allocate_ui_with_layout(
                Vec2::new(center_w, total_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    self.render_preview_pane(ui, true);
                },
            );

            // Right Pane: Property & Style Inspector
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, total_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    if let Some(mut doc) = self.last_valid_doc.clone() {
                        let has_dcss = self.dcss_path.is_some();
                        let edit_res = render_property_inspector(
                            ui,
                            &mut doc,
                            &mut self.dcss_text,
                            has_dcss,
                            self.selected_node,
                            selected_computed.as_ref(),
                            &mut self.style_target,
                            &self.fpg_sprites,
                            &self.dui_path,
                        );
                        if edit_res.dui_changed || edit_res.dcss_changed {
                            self.push_undo_snapshot(prev_dui.clone(), prev_dcss.clone());
                            if edit_res.dui_changed {
                                self.dui_text = serialize_dui(&doc);
                                self.dui_dirty = true;
                                self.last_valid_doc = Some(doc);
                                pending_dui_resync = true;
                            }
                            if edit_res.dcss_changed {
                                self.dcss_dirty = true;
                                pending_dcss_resync = true;
                            }
                        }
                    }
                },
            );
        });

        if pending_dui_resync || pending_dcss_resync {
            self.sync_parsed_state(false);
        }
    }

    fn render_split_code_mode(&mut self, ui: &mut Ui) {
        let available = ui.available_size();
        let total_w = available.x.max(320.0);
        let total_h = available.y.max(200.0);
        let divider_w = 6.0;
        let left_w = ((total_w - divider_w) * self.split_ratio)
            .clamp(220.0, (total_w - 220.0).max(220.0));
        let right_w = (total_w - divider_w - left_w).max(160.0);

        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;

            ui.allocate_ui_with_layout(
                Vec2::new(left_w, total_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    self.render_code_pane(ui);
                },
            );

            // Draggable vertical splitter
            let (sep_rect, sep_resp) =
                ui.allocate_exact_size(Vec2::new(divider_w, total_h), Sense::drag());
            let sep_color = if sep_resp.dragged() {
                theme::ACCENT
            } else if sep_resp.hovered() {
                theme::ACCENT_HOVER
            } else {
                theme::BORDER
            };
            ui.painter().rect_filled(sep_rect, 0.0, theme::BG_BASE);
            ui.painter().line_segment(
                [
                    Pos2::new(sep_rect.center().x, sep_rect.top()),
                    Pos2::new(sep_rect.center().x, sep_rect.bottom()),
                ],
                Stroke::new(1.5_f32, sep_color),
            );
            if sep_resp.hovered() || sep_resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if sep_resp.dragged() {
                let delta = sep_resp.drag_delta().x;
                self.split_ratio = (self.split_ratio + delta / total_w).clamp(0.25, 0.75);
            }

            ui.allocate_ui_with_layout(
                Vec2::new(right_w, total_h),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    self.render_preview_pane(ui, false);
                },
            );
        });
    }

    fn render_toolbar(&mut self, ui: &mut Ui, action: &mut UiEditorAction) {
        egui::Frame::none()
            .fill(theme::BG_ELEVATED)
            .inner_margin(egui::Margin::symmetric(10.0, 5.0))
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let filename = self
                        .dui_path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("layout.dui");
                    ui.label(
                        egui::RichText::new(filename)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    if self.is_dirty() {
                        theme::badge(ui, "Modified", theme::WARNING);
                    }

                    ui.separator();

                    // Mode switcher: [ Visual Builder | Split Code | Code ]
                    for m in EditorMode::ALL {
                        let active = self.mode == m;
                        let btn = egui::Button::new(
                            egui::RichText::new(m.label())
                                .size(11.5)
                                .strong()
                                .color(if active {
                                    Color32::WHITE
                                } else {
                                    theme::TEXT_SECONDARY
                                }),
                        )
                        .fill(if active {
                            theme::ACCENT
                        } else {
                            theme::BG_PANEL
                        })
                        .rounding(Rounding::same(12.0));
                        if ui.add(btn).clicked() {
                            self.mode = m;
                        }
                    }

                    // [.dui | .dcss] code tab toggle when code editor is visible
                    if self.mode != EditorMode::VisualBuilder {
                        ui.separator();

                        let dui_label = if self.dui_dirty { ".dui *" } else { ".dui" };
                        let dui_sel = self.active_tab == ActiveCodeTab::Dui;
                        let dui_btn = egui::Button::new(
                            egui::RichText::new(dui_label)
                                .size(11.5)
                                .strong()
                                .color(if dui_sel {
                                    Color32::WHITE
                                } else {
                                    theme::TEXT_SECONDARY
                                }),
                        )
                        .fill(if dui_sel {
                            theme::ACCENT
                        } else {
                            theme::BG_PANEL
                        })
                        .rounding(Rounding::same(12.0));
                        if ui.add(dui_btn).clicked() {
                            self.active_tab = ActiveCodeTab::Dui;
                        }

                        let has_dcss = self.dcss_path.is_some();
                        let dcss_name = self
                            .dcss_path
                            .as_ref()
                            .and_then(|p| p.file_name())
                            .and_then(|n| n.to_str())
                            .unwrap_or(".dcss");
                        let dcss_label = if has_dcss {
                            if self.dcss_dirty {
                                format!("{dcss_name} *")
                            } else {
                                dcss_name.to_string()
                            }
                        } else {
                            "No .dcss".to_string()
                        };
                        let dcss_sel = self.active_tab == ActiveCodeTab::Dcss;
                        let dcss_btn = egui::Button::new(
                            egui::RichText::new(dcss_label)
                                .size(11.5)
                                .strong()
                                .color(if !has_dcss {
                                    theme::TEXT_MUTED
                                } else if dcss_sel {
                                    Color32::WHITE
                                } else {
                                    theme::INFO
                                }),
                        )
                        .fill(if dcss_sel {
                            theme::INFO
                        } else {
                            theme::BG_PANEL
                        })
                        .rounding(Rounding::same(12.0));
                        if ui
                            .add_enabled(has_dcss, dcss_btn)
                            .on_hover_text(if has_dcss {
                                "Edit linked stylesheet (.dcss)"
                            } else {
                                "Add <link rel=\"stylesheet\" href=\"style.dcss\" /> to pair a stylesheet"
                            })
                            .clicked()
                        {
                            self.active_tab = ActiveCodeTab::Dcss;
                        }
                    }

                    if self.mode != EditorMode::Code {
                        ui.separator();

                        // Resolution preset dropdown
                        egui::ComboBox::from_id_salt(format!("ui_res_{}", self.dui_path.display()))
                            .selected_text(self.res_preset.label(self.project_resolution))
                            .width(132.0)
                            .show_ui(ui, |ui| {
                                for preset in ResolutionPreset::ALL {
                                    ui.selectable_value(
                                        &mut self.res_preset,
                                        preset,
                                        preset.label(self.project_resolution),
                                    );
                                }
                            });

                        // Zoom selector
                        for z in ZoomPreset::ALL {
                            let active = self.zoom_preset == z;
                            if ui
                                .selectable_label(
                                    active,
                                    egui::RichText::new(z.label()).size(11.5),
                                )
                                .clicked()
                            {
                                self.zoom_preset = z;
                            }
                        }

                        ui.separator();

                        let wf_btn = if self.wireframe {
                            theme::subtle_pill_button(ui, "Wireframe", theme::ACCENT_HOVER)
                        } else {
                            ui.small_button("Wireframe")
                        };
                        if wf_btn
                            .on_hover_text("Toggle Flexbox / box-model wireframe overlay")
                            .clicked()
                        {
                            self.wireframe = !self.wireframe;
                        }
                    }

                    ui.separator();

                    let can_undo = !self.undo_stack.is_empty();
                    if ui
                        .add_enabled(can_undo, egui::Button::new("Undo").small())
                        .on_hover_text("Undo last visual edit (Ctrl+Z)")
                        .clicked()
                    {
                        self.perform_undo();
                    }

                    if theme::pill_button(ui, "Save (Ctrl+S)", theme::ACCENT, Color32::WHITE)
                        .clicked()
                    {
                        match self.save() {
                            Ok(paths) => {
                                if let Some(first) = paths.into_iter().next() {
                                    *action = UiEditorAction::Saved(first);
                                }
                            }
                            Err(e) => self.status_msg = e,
                        }
                    }

                    if !self.status_msg.is_empty() {
                        ui.label(
                            egui::RichText::new(&self.status_msg)
                                .color(theme::TEXT_MUTED)
                                .size(11.0),
                        );
                    }
                });
            });
    }

    fn render_code_pane(&mut self, ui: &mut Ui) {
        let diag_count = self.diagnostics.len();
        let diag_height = if diag_count == 0 {
            0.0
        } else if self.diagnostics_expanded {
            (28.0 + (diag_count.min(5) as f32) * 19.0).min(130.0)
        } else {
            26.0
        };

        let code_h = (ui.available_height() - diag_height).max(80.0);

        let is_dui = self.active_tab == ActiveCodeTab::Dui;
        let current_source_tag = if is_dui { "DUI" } else { "DCSS" };
        let diag_lines: Vec<usize> = self
            .diagnostics
            .iter()
            .filter(|d| {
                if is_dui {
                    d.source == "DUI" || d.source == "<style>"
                } else {
                    d.source == "DCSS"
                }
            })
            .map(|d| d.line)
            .collect();

        let scroll_id = format!(
            "ui_code_scroll_{}_{}",
            self.dui_path.display(),
            current_source_tag
        );
        let edit_id = ui.make_persistent_id(format!(
            "ui_code_edit_{}_{}",
            self.dui_path.display(),
            current_source_tag
        ));

        let mut text_changed = false;

        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), code_h),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                egui::Frame::none().fill(theme::BG_BASE).show(ui, |ui| {
                    ScrollArea::both()
                        .id_salt(scroll_id)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let text_ref = if is_dui {
                                &mut self.dui_text
                            } else {
                                &mut self.dcss_text
                            };
                            let line_count = text_ref.lines().count().max(1);
                            let gutter_width =
                                ((line_count.to_string().len().max(3)) as f32 * 8.5) + 14.0;

                            ui.horizontal_top(|ui| {
                                // Line numbers gutter
                                egui::Frame::none()
                                    .fill(theme::BG_PANEL)
                                    .inner_margin(egui::Margin {
                                        left: 6.0,
                                        right: 8.0,
                                        top: 4.0,
                                        bottom: 4.0,
                                    })
                                    .show(ui, |ui| {
                                        ui.set_min_width(gutter_width);
                                        let mut gutter_job = egui::text::LayoutJob::default();
                                        let font = FontId::monospace(13.0);
                                        for ln in 1..=line_count {
                                            let has_err = diag_lines.contains(&ln);
                                            let color = if has_err {
                                                theme::DANGER
                                            } else {
                                                theme::TEXT_MUTED
                                            };
                                            let s = if ln < line_count {
                                                format!("{ln:>3}\n")
                                            } else {
                                                format!("{ln:>3}")
                                            };
                                            gutter_job.append(
                                                &s,
                                                0.0,
                                                egui::text::TextFormat {
                                                    font_id: font.clone(),
                                                    color,
                                                    ..Default::default()
                                                },
                                            );
                                        }
                                        ui.add(egui::Label::new(gutter_job).selectable(false));
                                    });

                                let mut layouter =
                                    |ui: &egui::Ui, string: &str, wrap_width: f32| {
                                        let mut job = if is_dui {
                                            highlight_dui(string, None)
                                        } else {
                                            highlight_dcss(string, None)
                                        };
                                        job.wrap.max_width = wrap_width;
                                        ui.fonts(|f| f.layout_job(job))
                                    };

                                let resp = egui::TextEdit::multiline(text_ref)
                                    .id(edit_id)
                                    .font(egui::TextStyle::Monospace)
                                    .code_editor()
                                    .desired_rows(28)
                                    .desired_width(f32::INFINITY)
                                    .lock_focus(true)
                                    .frame(false)
                                    .layouter(&mut layouter)
                                    .show(ui);

                                if resp.response.changed() {
                                    text_changed = true;
                                }
                            });
                        });
                });
            },
        );

        if text_changed {
            if is_dui {
                self.dui_dirty = true;
            } else {
                self.dcss_dirty = true;
            }
            self.sync_parsed_state(false);
        }

        // Collapsible diagnostics bar at bottom of left pane
        if diag_count > 0 {
            egui::Frame::none()
                .fill(theme::BG_PANEL)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let arrow = if self.diagnostics_expanded { "v" } else { ">" };
                        if ui
                            .small_button(format!("{arrow} Diagnostics ({diag_count})"))
                            .clicked()
                        {
                            self.diagnostics_expanded = !self.diagnostics_expanded;
                        }
                        if self.xml_has_error {
                            theme::badge(ui, "XML Error", theme::DANGER);
                        } else {
                            theme::badge(ui, "CSS Warning", theme::WARNING);
                        }
                    });
                    if self.diagnostics_expanded {
                        ScrollArea::vertical()
                            .id_salt(format!("ui_diag_scroll_{}", self.dui_path.display()))
                            .max_height(92.0)
                            .show(ui, |ui| {
                                for diag in self.diagnostics.iter().take(12) {
                                    ui.horizontal_wrapped(|ui| {
                                        let col = if diag.source == "DUI" {
                                            theme::DANGER
                                        } else {
                                            theme::WARNING
                                        };
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "[{}] L{}:{}",
                                                diag.source, diag.line, diag.col
                                            ))
                                            .color(col)
                                            .monospace()
                                            .size(11.5),
                                        );
                                        ui.label(
                                            egui::RichText::new(&diag.message)
                                                .color(theme::TEXT_SECONDARY)
                                                .size(11.5),
                                        );
                                    });
                                }
                            });
                    }
                });
        }
    }

    fn render_preview_pane(&mut self, ui: &mut Ui, show_canvas_mode_toggle: bool) {
        let logical_res = self.res_preset.resolve(self.project_resolution);
        let logical_w = logical_res[0] as f32;
        let logical_h = logical_res[1] as f32;

        let effective_canvas_mode = if show_canvas_mode_toggle {
            self.canvas_mode
        } else {
            CanvasMode::Interact
        };

        // Preview header bar
        egui::Frame::none()
            .fill(theme::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .inner_margin(egui::Margin::symmetric(10.0, 4.0))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Live Preview")
                            .strong()
                            .size(12.0)
                            .color(theme::TEXT_PRIMARY),
                    );
                    theme::badge(
                        ui,
                        &format!("{}x{}", logical_res[0], logical_res[1]),
                        theme::INFO,
                    );

                    if show_canvas_mode_toggle {
                        ui.separator();
                        for (cm, lbl) in [
                            (CanvasMode::Edit, "Edit"),
                            (CanvasMode::Interact, "Interact"),
                        ] {
                            let active = self.canvas_mode == cm;
                            let btn = egui::Button::new(
                                egui::RichText::new(lbl)
                                    .size(11.0)
                                    .strong()
                                    .color(if active {
                                        Color32::WHITE
                                    } else {
                                        theme::TEXT_SECONDARY
                                    }),
                            )
                            .fill(if active {
                                if cm == CanvasMode::Edit {
                                    theme::ACCENT
                                } else {
                                    theme::SUCCESS
                                }
                            } else {
                                theme::BG_ELEVATED
                            })
                            .rounding(Rounding::same(10.0));
                            if ui.add(btn).clicked() {
                                self.canvas_mode = cm;
                                if cm == CanvasMode::Edit {
                                    self.hovered_node = None;
                                    self.active_node = None;
                                    self.dragging_slider = None;
                                }
                            }
                        }
                    }

                    if effective_canvas_mode == CanvasMode::Interact {
                        ui.separator();
                        let hover_btn = if self.sim_hover {
                            theme::subtle_pill_button(ui, ":hover", theme::INFO)
                        } else {
                            ui.small_button(":hover")
                        };
                        if hover_btn.clicked() {
                            self.sim_hover = !self.sim_hover;
                            if !self.sim_hover {
                                self.hovered_node = None;
                                self.active_node = None;
                            }
                        }
                        let focus_btn = if self.sim_focus {
                            theme::subtle_pill_button(ui, ":focus", theme::PURPLE)
                        } else {
                            ui.small_button(":focus")
                        };
                        if focus_btn.clicked() {
                            self.sim_focus = !self.sim_focus;
                            if !self.sim_focus {
                                self.focused_node = None;
                            }
                        }
                    }

                    if self.xml_has_error {
                        theme::badge(ui, "Last valid preview", theme::WARNING);
                    }
                    if self.wireframe {
                        theme::badge(ui, "Wireframe", theme::ACCENT_HOVER);
                    }
                });
            });

        // Compute layout tree before drawing
        let stylesheet = self.effective_stylesheet();
        let doc_opt = self.last_valid_doc.clone();
        let mut layout_root = doc_opt.as_ref().and_then(|doc| {
            doc.root.as_ref().map(|root| {
                self.compute_layout_tree(ui, root, &stylesheet, [logical_w, logical_h])
            })
        });

        // Preview viewport backdrop
        egui::Frame::none().fill(theme::BG_BASE).show(ui, |ui| {
            let avail = ui.available_size();
            let pad = 20.0;
            let fit_scale = ((avail.x - pad * 2.0) / logical_w)
                .min((avail.y - pad * 2.0) / logical_h)
                .clamp(0.15, 8.0);
            let scale = match self.zoom_preset {
                ZoomPreset::Fit => fit_scale,
                ZoomPreset::X1 => 1.0,
                ZoomPreset::X2 => 2.0,
                ZoomPreset::X3 => 3.0,
            };

            let canvas_px = Vec2::new(logical_w * scale, logical_h * scale);

            ScrollArea::both()
                .id_salt(format!("ui_preview_scroll_{}", self.dui_path.display()))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let area_w = avail.x.max(canvas_px.x + pad * 2.0);
                    let area_h = avail.y.max(canvas_px.y + pad * 2.0);
                    let (outer_rect, _) =
                        ui.allocate_exact_size(Vec2::new(area_w, area_h), Sense::hover());

                    let canvas_origin = Pos2::new(
                        outer_rect.center().x - canvas_px.x * 0.5,
                        outer_rect.center().y - canvas_px.y * 0.5,
                    );
                    let canvas_rect = Rect::from_min_size(canvas_origin, canvas_px);

                    let canvas_resp = ui.interact(
                        canvas_rect,
                        ui.make_persistent_id(format!(
                            "ui_canvas_{}",
                            self.dui_path.display()
                        )),
                        Sense::click_and_drag(),
                    );

                    let bg_painter = ui.painter_at(outer_rect);
                    bg_painter.rect_filled(
                        canvas_rect.expand(1.0),
                        Rounding::same(2.0),
                        theme::BORDER_STRONG,
                    );
                    bg_painter.rect_filled(canvas_rect, 0.0, Color32::from_rgb(0x10, 0x14, 0x1E));
                    draw_subtle_grid(&bg_painter, canvas_rect, scale);

                    // Pointer hit-testing in logical coordinates
                    let pointer_logical = canvas_resp.hover_pos().and_then(|p| {
                        if canvas_rect.contains(p) {
                            Some((
                                (p.x - canvas_rect.left()) / scale,
                                (p.y - canvas_rect.top()) / scale,
                            ))
                        } else {
                            None
                        }
                    });

                    let ignore_pointer_events = effective_canvas_mode == CanvasMode::Edit;
                    let hit_info = layout_root.as_ref().and_then(|root| {
                        pointer_logical.and_then(|(lx, ly)| {
                            hit_test_node(root, lx, ly, ignore_pointer_events, &self.scroll_offsets)
                        })
                    });

                    let mut state_changed = false;

                    match effective_canvas_mode {
                        CanvasMode::Edit => {
                            if canvas_resp.clicked() {
                                if let Some(hit) = &hit_info {
                                    self.selected_node = Some(hit.node_idx);
                                }
                            }
                        }
                        CanvasMode::Interact => {
                            let primary_down = ui.input(|i| i.pointer.primary_down());

                            // Continue active slider scrub
                            if let Some((s_idx, c_rect, min_v, max_v, step_v)) =
                                self.dragging_slider
                            {
                                if primary_down {
                                    if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
                                        let lx = (p.x - canvas_rect.left()) / scale;
                                        let ratio = if c_rect[2] > 0.0 {
                                            ((lx - c_rect[0]) / c_rect[2]).clamp(0.0, 1.0)
                                        } else {
                                            0.0
                                        };
                                        let raw = min_v + ratio * (max_v - min_v);
                                        let snapped = if step_v > 0.0 {
                                            min_v + ((raw - min_v) / step_v).round() * step_v
                                        } else {
                                            raw
                                        };
                                        self.slider_overrides
                                            .insert(s_idx, snapped.clamp(min_v, max_v));
                                        ui.ctx().request_repaint();
                                    }
                                } else {
                                    self.dragging_slider = None;
                                }
                            }

                            // Mouse wheel scrolling on scrollable containers
                            if let Some((lx, ly)) = pointer_logical {
                                let wheel_y = ui.input(|i| i.smooth_scroll_delta.y);
                                if wheel_y.abs() > 0.1 {
                                    if let Some(root) = &layout_root {
                                        if let Some((scroll_idx, max_scroll)) =
                                            find_scrollable_at(root, lx, ly, &self.scroll_offsets)
                                        {
                                            let cur = self
                                                .scroll_offsets
                                                .get(&scroll_idx)
                                                .copied()
                                                .unwrap_or(0.0);
                                            let next = (cur - wheel_y / scale).clamp(0.0, max_scroll);
                                            self.scroll_offsets.insert(scroll_idx, next);
                                            ui.ctx().request_repaint();
                                        }
                                    }
                                }
                            }

                            if self.sim_hover {
                                let new_hover = hit_info
                                    .as_ref()
                                    .filter(|h| !h.disabled)
                                    .map(|h| h.node_idx);
                                if new_hover != self.hovered_node {
                                    self.hovered_node = new_hover;
                                    state_changed = true;
                                }
                                let new_active = if primary_down && canvas_resp.hovered() {
                                    new_hover
                                } else {
                                    None
                                };
                                if new_active != self.active_node {
                                    self.active_node = new_active;
                                    state_changed = true;
                                }
                            }

                            // Start slider scrub on primary press
                            let primary_pressed = ui.input(|i| i.pointer.primary_pressed());
                            if primary_pressed && canvas_resp.hovered() {
                                if let Some(hit) = &hit_info {
                                    if hit.tag.eq_ignore_ascii_case("slider") && !hit.disabled {
                                        if let Some(root) = &layout_root {
                                            if let Some(l_node) =
                                                find_layout_node(root, hit.node_idx)
                                            {
                                                let (min_v, max_v, step_v) =
                                                    parse_slider_bounds(&l_node.attrs);
                                                self.dragging_slider = Some((
                                                    hit.node_idx,
                                                    hit.content_rect,
                                                    min_v,
                                                    max_v,
                                                    step_v,
                                                ));
                                                if let Some((lx, _)) = pointer_logical {
                                                    let ratio = if hit.content_rect[2] > 0.0 {
                                                        ((lx - hit.content_rect[0])
                                                            / hit.content_rect[2])
                                                            .clamp(0.0, 1.0)
                                                    } else {
                                                        0.0
                                                    };
                                                    let raw = min_v + ratio * (max_v - min_v);
                                                    let snapped = if step_v > 0.0 {
                                                        min_v
                                                            + ((raw - min_v) / step_v).round()
                                                                * step_v
                                                    } else {
                                                        raw
                                                    };
                                                    self.slider_overrides.insert(
                                                        hit.node_idx,
                                                        snapped.clamp(min_v, max_v),
                                                    );
                                                }
                                            }
                                        }
                                    }
                                }
                            }

                            if self.sim_focus && canvas_resp.clicked() {
                                let new_focus = hit_info
                                    .as_ref()
                                    .filter(|h| !h.disabled)
                                    .map(|h| h.node_idx);
                                if new_focus != self.focused_node {
                                    self.focused_node = new_focus;
                                    state_changed = true;
                                }
                            }
                        }
                    }

                    // Recompute layout immediately if hover/active/focus state changed
                    if state_changed {
                        layout_root = doc_opt.as_ref().and_then(|doc| {
                            doc.root.as_ref().map(|root| {
                                self.compute_layout_tree(
                                    ui,
                                    root,
                                    &stylesheet,
                                    [logical_w, logical_h],
                                )
                            })
                        });
                        ui.ctx().request_repaint();
                    }

                    // Paint UI tree clipped to logical canvas
                    let painter = ui.painter_at(canvas_rect);
                    if let Some(root) = &layout_root {
                        self.paint_node(
                            ui.ctx(),
                            &painter,
                            root,
                            canvas_origin,
                            scale,
                            1.0,
                            0.0,
                        );
                        if self.wireframe {
                            paint_wireframe(&painter, root, canvas_origin, scale);
                        }

                        // Crisp `#6366F1` selection outline + corner handles + WxH badge in Edit mode
                        if effective_canvas_mode == CanvasMode::Edit {
                            if let Some(sel_idx) = self.selected_node {
                                if let Some(sel_node) = find_layout_node(root, sel_idx) {
                                    paint_selection_gizmo(
                                        &painter,
                                        sel_node,
                                        canvas_origin,
                                        scale,
                                    );
                                }
                            }
                        }
                    } else {
                        painter.text(
                            canvas_rect.center(),
                            Align2::CENTER_CENTER,
                            "No valid <ui> document to preview",
                            FontId::proportional(13.0),
                            theme::TEXT_MUTED,
                        );
                    }

                    // Subtle inspector highlight + tooltip on hovered node
                    if let (Some(pointer), Some(hit)) = (canvas_resp.hover_pos(), hit_info) {
                        let rect = hit.rect;
                        let screen_r = Rect::from_min_size(
                            Pos2::new(
                                canvas_origin.x + rect[0] * scale,
                                canvas_origin.y + rect[1] * scale,
                            ),
                            Vec2::new(rect[2] * scale, rect[3] * scale),
                        );
                        painter.rect_stroke(screen_r, 0.0, Stroke::new(1.0_f32, theme::INFO));

                        let mut states = Vec::new();
                        if hit.hovered {
                            states.push(":hover");
                        }
                        if hit.active {
                            states.push(":active");
                        }
                        if hit.focused {
                            states.push(":focus");
                        }
                        if hit.disabled {
                            states.push(":disabled");
                        }
                        let state_suffix = if states.is_empty() {
                            String::new()
                        } else {
                            format!("  {}", states.join(" "))
                        };
                        let tip_text = format!(
                            "{}  [{:.0}, {:.0}, {:.0}x{:.0}]{}",
                            hit.selector_desc, rect[0], rect[1], rect[2], rect[3], state_suffix
                        );
                        draw_floating_tooltip(&bg_painter, outer_rect, pointer, &tip_text);
                    }

                    // Resolution footer caption under canvas
                    bg_painter.text(
                        Pos2::new(canvas_rect.center().x, canvas_rect.bottom() + 10.0),
                        Align2::CENTER_CENTER,
                        format!(
                            "{}x{} @ {:.0}%",
                            logical_res[0],
                            logical_res[1],
                            scale * 100.0
                        ),
                        FontId::monospace(10.5),
                        theme::TEXT_MUTED,
                    );
                });
        });
    }

    fn compute_layout_tree(
        &mut self,
        ui: &Ui,
        root: &DomNode,
        stylesheet: &Stylesheet,
        viewport: [f32; 2],
    ) -> LayoutNode {
        let mut tree: TaffyTree<IntrinsicSize> = TaffyTree::new();
        let mut chain = Vec::new();
        let (taffy_root, mut staged) =
            self.build_taffy_subtree(ui, &mut tree, root, stylesheet, &mut chain, None, viewport);

        let avail = TaffySize {
            width: AvailableSpace::Definite(viewport[0]),
            height: AvailableSpace::Definite(viewport[1]),
        };
        let _ = tree.compute_layout_with_measure(
            taffy_root,
            avail,
            |known_dims, available, _node_id, ctx, _style| {
                let intrinsic = ctx.copied().unwrap_or(IntrinsicSize {
                    width: 0.0,
                    height: 0.0,
                });
                let w = known_dims.width.unwrap_or_else(|| match available.width {
                    AvailableSpace::Definite(max_w) => intrinsic.width.min(max_w.max(0.0)),
                    AvailableSpace::MinContent => intrinsic.width,
                    AvailableSpace::MaxContent => intrinsic.width,
                });
                let h = known_dims.height.unwrap_or(intrinsic.height);
                TaffySize {
                    width: w.max(0.0),
                    height: h.max(0.0),
                }
            },
        );

        populate_computed_rects(&tree, &mut staged, [0.0, 0.0]);
        staged.into_layout_node()
    }

    #[allow(clippy::too_many_arguments)]
    fn build_taffy_subtree(
        &mut self,
        ui: &Ui,
        tree: &mut TaffyTree<IntrinsicSize>,
        dom: &DomNode,
        stylesheet: &Stylesheet,
        chain: &mut Vec<OwnedMatchInfo>,
        parent_style: Option<&ComputedStyle>,
        viewport: [f32; 2],
    ) -> (NodeId, StagedNode) {
        let hovered = self.sim_hover && self.hovered_node == Some(dom.id_index);
        let active = self.sim_hover && self.active_node == Some(dom.id_index);
        let focused = self.sim_focus && self.focused_node == Some(dom.id_index);
        let is_root = chain.is_empty();

        chain.push(OwnedMatchInfo {
            tag: dom.tag.clone(),
            id: dom.id.clone(),
            classes: dom.classes.clone(),
            hovered,
            active,
            focused,
            disabled: dom.disabled,
            is_root,
        });

        let borrowed: Vec<ElementMatchInfo<'_>> = chain.iter().map(|c| c.as_info()).collect();
        let style = stylesheet.resolve_style(
            &borrowed,
            dom.inline_style.as_deref(),
            parent_style,
            None,
        );
        let tag_low = dom.tag.to_ascii_lowercase();
        let fill_style = if tag_low == "progress" || tag_low == "slider" {
            let mut fs = stylesheet.resolve_style(&borrowed, None, Some(&style), Some("fill"));
            if fs.background_color == Color32::TRANSPARENT && fs.background_image == BgImage::None {
                fs.background_color = theme::ACCENT;
            }
            Some(fs)
        } else {
            None
        };
        let thumb_style = if tag_low == "slider" {
            let mut ts = stylesheet.resolve_style(&borrowed, None, Some(&style), Some("thumb"));
            if ts.background_color == Color32::TRANSPARENT {
                ts.background_color = Color32::WHITE;
            }
            if ts.border_color == Color32::TRANSPARENT {
                ts.border_color = theme::ACCENT;
                ts.border_width = 1.5;
            }
            Some(ts)
        } else {
            None
        };

        let mut taffy_style = to_taffy_style(&style, viewport);
        if parent_style
            .map(|p| p.overflow == Overflow::Scroll)
            .unwrap_or(false)
        {
            taffy_style.flex_shrink = 0.0;
        }

        let mut child_taffy_ids = Vec::new();
        let mut staged_children = Vec::new();
        if style.display != DisplayMode::None {
            for child in &dom.children {
                let (cid, cstaged) = self.build_taffy_subtree(
                    ui,
                    tree,
                    child,
                    stylesheet,
                    chain,
                    Some(&style),
                    viewport,
                );
                child_taffy_ids.push(cid);
                staged_children.push(cstaged);
            }
        }

        chain.pop();

        let taffy_id = if child_taffy_ids.is_empty() {
            let intrinsic = self.measure_leaf_intrinsic(ui, dom, &style);
            tree.new_leaf_with_context(taffy_style, intrinsic)
                .expect("taffy leaf allocation")
        } else {
            tree.new_with_children(taffy_style, &child_taffy_ids)
                .expect("taffy container allocation")
        };

        let attrs_map: HashMap<String, String> = dom.attrs.iter().cloned().collect();

        let staged = StagedNode {
            taffy_id,
            node_idx: dom.id_index,
            tag: dom.tag.clone(),
            id: dom.id.clone(),
            classes: dom.classes.clone(),
            text: dom.text.clone(),
            attrs: attrs_map,
            style,
            fill_style,
            thumb_style,
            rect: [0.0; 4],
            content_rect: [0.0; 4],
            hovered,
            active,
            focused,
            disabled: dom.disabled,
            children: staged_children,
        };
        (taffy_id, staged)
    }

    fn measure_leaf_intrinsic(
        &mut self,
        ui: &Ui,
        dom: &DomNode,
        style: &ComputedStyle,
    ) -> IntrinsicSize {
        let tag = dom.tag.to_ascii_lowercase();
        match tag.as_str() {
            "label" | "button" | "input" => {
                let display_text = if tag == "input" {
                    dom.attr("value")
                        .filter(|v| !v.is_empty())
                        .or_else(|| dom.attr("placeholder"))
                        .unwrap_or("Input")
                } else {
                    dom.text.as_str()
                };
                if display_text.is_empty() {
                    return IntrinsicSize {
                        width: 0.0,
                        height: style.font_size * 1.2,
                    };
                }
                let sz = ui.fonts(|f| {
                    f.layout_no_wrap(
                        display_text.to_string(),
                        FontId::proportional(style.font_size),
                        Color32::WHITE,
                    )
                    .size()
                });
                IntrinsicSize {
                    width: sz.x.ceil(),
                    height: sz.y.ceil().max(style.font_size * 1.15),
                }
            }
            "image" => {
                if let Some(src) = dom.attr("src") {
                    let bg = parse_image_source(src);
                    if let Some(tex) = self.resolve_texture(ui.ctx(), &bg) {
                        return IntrinsicSize {
                            width: tex.src_rect[2] as f32,
                            height: tex.src_rect[3] as f32,
                        };
                    }
                }
                IntrinsicSize {
                    width: 24.0,
                    height: 24.0,
                }
            }
            "progress" => IntrinsicSize {
                width: 80.0,
                height: 10.0,
            },
            "slider" => IntrinsicSize {
                width: 100.0,
                height: 14.0,
            },
            "scroll" => IntrinsicSize {
                width: 120.0,
                height: 60.0,
            },
            _ => {
                if !dom.text.is_empty() {
                    let sz = ui.fonts(|f| {
                        f.layout_no_wrap(
                            dom.text.clone(),
                            FontId::proportional(style.font_size),
                            Color32::WHITE,
                        )
                        .size()
                    });
                    IntrinsicSize {
                        width: sz.x.ceil(),
                        height: sz.y.ceil(),
                    }
                } else {
                    IntrinsicSize {
                        width: 0.0,
                        height: 0.0,
                    }
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_node(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        node: &LayoutNode,
        canvas_origin: Pos2,
        scale: f32,
        parent_opacity: f32,
        scroll_y_shift: f32,
    ) {
        if node.style.display == DisplayMode::None {
            return;
        }
        let eff_opacity = (parent_opacity * node.style.opacity).clamp(0.0, 1.0);
        if eff_opacity <= 0.001 {
            return;
        }

        let screen_rect = Rect::from_min_size(
            Pos2::new(
                canvas_origin.x + node.rect[0] * scale,
                canvas_origin.y + (node.rect[1] - scroll_y_shift) * scale,
            ),
            Vec2::new(node.rect[2] * scale, node.rect[3] * scale),
        );
        let content_rect = Rect::from_min_size(
            Pos2::new(
                canvas_origin.x + node.content_rect[0] * scale,
                canvas_origin.y + (node.content_rect[1] - scroll_y_shift) * scale,
            ),
            Vec2::new(node.content_rect[2] * scale, node.content_rect[3] * scale),
        );

        let rounding = node.style.border_radius.to_egui_rounding(scale);
        let visible = node.style.visibility == Visibility::Visible;

        if visible && screen_rect.width() > 0.0 && screen_rect.height() > 0.0 {
            // 1. Background color
            if node.style.background_color != Color32::TRANSPARENT {
                let fill = apply_opacity(node.style.background_color, eff_opacity);
                painter.rect_filled(screen_rect, rounding, fill);
            }

            // 2. Background image (PNG or .dfpg, with optional 9-slice)
            if node.style.background_image != BgImage::None {
                let bg = node.style.background_image.clone();
                if let Some(tex) = self.resolve_texture(ctx, &bg) {
                    let slice = node.style.background_slice.or(tex.nine_slice);
                    let tint = apply_opacity(Color32::WHITE, eff_opacity);
                    draw_texture_or_9slice(painter, &tex, screen_rect, slice, scale, tint);
                }
            }

            // 3. Tag-specific content
            let tag_low = node.tag.to_ascii_lowercase();
            match tag_low.as_str() {
                "image" => {
                    let src_bg = node
                        .attrs
                        .get("src")
                        .map(|s| parse_image_source(s))
                        .unwrap_or(BgImage::None);
                    if let Some(tex) = self.resolve_texture(ctx, &src_bg) {
                        let slice = node.style.background_slice.or(tex.nine_slice);
                        let tint = apply_opacity(Color32::WHITE, eff_opacity);
                        draw_texture_or_9slice(painter, &tex, content_rect, slice, scale, tint);
                    } else {
                        let placeholder = apply_opacity(theme::BG_HOVER, eff_opacity);
                        painter.rect_filled(content_rect, Rounding::same(2.0), placeholder);
                        painter.rect_stroke(
                            content_rect,
                            Rounding::same(2.0),
                            Stroke::new(1.0_f32, apply_opacity(theme::WARNING, eff_opacity)),
                        );
                        painter.text(
                            content_rect.center(),
                            Align2::CENTER_CENTER,
                            "IMG",
                            FontId::monospace((9.0 * scale).clamp(7.0, 14.0)),
                            apply_opacity(theme::WARNING, eff_opacity),
                        );
                    }
                }
                "progress" => {
                    let ratio = compute_progress_ratio(&node.attrs);
                    if ratio > 0.0 {
                        let fill_w = (content_rect.width() * ratio).max(0.0);
                        let fill_rect = Rect::from_min_size(
                            content_rect.min,
                            Vec2::new(fill_w, content_rect.height()),
                        );
                        if let Some(fs) = &node.fill_style {
                            let fill_round = if fs.border_radius == Default::default() {
                                rounding
                            } else {
                                fs.border_radius.to_egui_rounding(scale)
                            };
                            if fs.background_color != Color32::TRANSPARENT {
                                painter.rect_filled(
                                    fill_rect,
                                    fill_round,
                                    apply_opacity(fs.background_color, eff_opacity * fs.opacity),
                                );
                            }
                            if fs.background_image != BgImage::None {
                                let bg = fs.background_image.clone();
                                if let Some(tex) = self.resolve_texture(ctx, &bg) {
                                    let slice = fs.background_slice.or(tex.nine_slice);
                                    let tint =
                                        apply_opacity(Color32::WHITE, eff_opacity * fs.opacity);
                                    draw_texture_or_9slice(
                                        painter, &tex, fill_rect, slice, scale, tint,
                                    );
                                }
                            }
                        }
                    }
                }
                "slider" => {
                    let ratio = compute_slider_ratio(
                        &node.attrs,
                        self.slider_overrides.get(&node.node_idx).copied(),
                    );
                    let track_h = (content_rect.height() * 0.42).clamp(3.0, content_rect.height());
                    let track_rect = Rect::from_center_size(
                        content_rect.center(),
                        Vec2::new(content_rect.width(), track_h),
                    );
                    let track_round = Rounding::same(track_h * 0.5);
                    painter.rect_filled(
                        track_rect,
                        track_round,
                        apply_opacity(Color32::from_rgb(0x33, 0x41, 0x55), eff_opacity),
                    );
                    // ::fill
                    let fill_w = (track_rect.width() * ratio).max(0.0);
                    let fill_rect = Rect::from_min_size(
                        track_rect.min,
                        Vec2::new(fill_w, track_rect.height()),
                    );
                    if let Some(fs) = &node.fill_style {
                        painter.rect_filled(
                            fill_rect,
                            track_round,
                            apply_opacity(fs.background_color, eff_opacity * fs.opacity),
                        );
                    }
                    // ::thumb
                    let thumb_x = track_rect.left() + fill_w;
                    let thumb_center = Pos2::new(thumb_x, track_rect.center().y);
                    let thumb_r = (content_rect.height() * 0.46).max(4.5 * scale.min(1.5));
                    if let Some(ts) = &node.thumb_style {
                        painter.circle_filled(
                            thumb_center,
                            thumb_r,
                            apply_opacity(ts.background_color, eff_opacity * ts.opacity),
                        );
                        painter.circle_stroke(
                            thumb_center,
                            thumb_r,
                            Stroke::new(
                                (ts.border_width.max(1.0) * scale).clamp(1.0, 3.0),
                                apply_opacity(ts.border_color, eff_opacity),
                            ),
                        );
                    }
                }
                "label" | "button" | "input" => {
                    let (text_str, is_placeholder) = if tag_low == "input" {
                        if let Some(v) = node.attrs.get("value").filter(|v| !v.is_empty()) {
                            (v.as_str(), false)
                        } else if let Some(ph) = node.attrs.get("placeholder") {
                            (ph.as_str(), true)
                        } else {
                            ("", false)
                        }
                    } else {
                        (node.text.as_str(), false)
                    };
                    let font = FontId::proportional((node.style.font_size * scale).max(5.0));
                    let text_painter = if node.style.overflow != Overflow::Visible {
                        painter.with_clip_rect(painter.clip_rect().intersect(screen_rect))
                    } else {
                        painter.clone()
                    };
                    let mut text_right_x = content_rect.left();
                    if !text_str.is_empty() && node.children.is_empty() {
                        let base_col = if is_placeholder {
                            theme::TEXT_MUTED
                        } else {
                            node.style.color
                        };
                        let col = apply_opacity(base_col, eff_opacity);
                        let (pos, anchor) = match node.style.text_align {
                            TextAlign::Left => (
                                Pos2::new(content_rect.left(), content_rect.center().y),
                                Align2::LEFT_CENTER,
                            ),
                            TextAlign::Center => (content_rect.center(), Align2::CENTER_CENTER),
                            TextAlign::Right => (
                                Pos2::new(content_rect.right(), content_rect.center().y),
                                Align2::RIGHT_CENTER,
                            ),
                        };
                        let text_rect = text_painter.text(pos, anchor, text_str, font, col);
                        text_right_x = if is_placeholder {
                            content_rect.left()
                        } else {
                            text_rect.right() + 1.5
                        };
                    }
                    // Blinking focus caret on focused <input>
                    if tag_low == "input" && node.focused {
                        let t = ctx.input(|i| i.time);
                        if (t % 1.0) < 0.55 {
                            let caret_x = text_right_x.clamp(content_rect.left(), content_rect.right());
                            let caret_h = (node.style.font_size * scale * 0.95)
                                .min(content_rect.height().max(4.0));
                            text_painter.line_segment(
                                [
                                    Pos2::new(caret_x, content_rect.center().y - caret_h * 0.5),
                                    Pos2::new(caret_x, content_rect.center().y + caret_h * 0.5),
                                ],
                                Stroke::new(1.5_f32, apply_opacity(theme::ACCENT_HOVER, eff_opacity)),
                            );
                        }
                        ctx.request_repaint_after(std::time::Duration::from_millis(250));
                    }
                }
                _ => {
                    if !node.text.is_empty() && node.children.is_empty() {
                        let col = apply_opacity(node.style.color, eff_opacity);
                        let font = FontId::proportional((node.style.font_size * scale).max(5.0));
                        painter.text(
                            Pos2::new(content_rect.left(), content_rect.center().y),
                            Align2::LEFT_CENTER,
                            &node.text,
                            font,
                            col,
                        );
                    }
                }
            }

            // 4. Border stroke
            if node.style.border_width > 0.0 && node.style.border_color != Color32::TRANSPARENT {
                let stroke = Stroke::new(
                    (node.style.border_width * scale).max(0.75),
                    apply_opacity(node.style.border_color, eff_opacity),
                );
                painter.rect_stroke(screen_rect, rounding, stroke);
            }
        }

        // 5. Paint children (sorted stably by z-index), clipped if overflow hidden/scroll
        let is_scrollable =
            node.style.overflow == Overflow::Scroll || node.tag.eq_ignore_ascii_case("scroll");
        let max_scroll = if is_scrollable {
            compute_max_scroll(node)
        } else {
            0.0
        };
        let local_scroll = if is_scrollable {
            self.scroll_offsets
                .get(&node.node_idx)
                .copied()
                .unwrap_or(0.0)
                .clamp(0.0, max_scroll)
        } else {
            0.0
        };

        let child_painter = if node.style.overflow != Overflow::Visible || is_scrollable {
            painter.with_clip_rect(painter.clip_rect().intersect(screen_rect))
        } else {
            painter.clone()
        };

        let mut order: Vec<usize> = (0..node.children.len()).collect();
        order.sort_by_key(|&i| node.children[i].style.z_index);
        for idx in order {
            let child = &node.children[idx];
            self.paint_node(
                ctx,
                &child_painter,
                child,
                canvas_origin,
                scale,
                eff_opacity,
                scroll_y_shift + local_scroll,
            );
        }

        // 6. Scrollbar indicator on scrollable containers when content overflows
        if visible && is_scrollable && max_scroll > 0.5 && screen_rect.height() > 8.0 {
            let bar_w = (4.0 * scale).clamp(3.0, 8.0);
            let track_r = Rect::from_min_max(
                Pos2::new(screen_rect.right() - bar_w - 2.0, screen_rect.top() + 2.0),
                Pos2::new(screen_rect.right() - 2.0, screen_rect.bottom() - 2.0),
            );
            painter.rect_filled(
                track_r,
                Rounding::same(bar_w * 0.5),
                apply_opacity(Color32::from_rgba_unmultiplied(255, 255, 255, 22), eff_opacity),
            );
            let total_content = node.content_rect[3] + max_scroll;
            let thumb_frac = (node.content_rect[3] / total_content.max(1.0)).clamp(0.15, 1.0);
            let thumb_h = (track_r.height() * thumb_frac).max(10.0);
            let scroll_frac = (local_scroll / max_scroll).clamp(0.0, 1.0);
            let thumb_top = track_r.top() + (track_r.height() - thumb_h) * scroll_frac;
            let thumb_r = Rect::from_min_size(
                Pos2::new(track_r.left(), thumb_top),
                Vec2::new(track_r.width(), thumb_h),
            );
            painter.rect_filled(
                thumb_r,
                Rounding::same(bar_w * 0.5),
                apply_opacity(theme::ACCENT_HOVER, eff_opacity * 0.8),
            );
        }
    }

    fn resolve_texture(
        &mut self,
        ctx: &egui::Context,
        source: &BgImage,
    ) -> Option<ResolvedTexture> {
        match source {
            BgImage::None => None,
            BgImage::Url(rel) => {
                let path = self.resolve_relative_asset(rel);
                let (tex, w, h) = self.load_png_texture(ctx, &path)?;
                Some(ResolvedTexture {
                    id: tex.id(),
                    tex_w: w,
                    tex_h: h,
                    src_rect: [0, 0, w, h],
                    nine_slice: None,
                })
            }
            BgImage::Fpg { atlas, key } => {
                self.ensure_fpg_loaded(atlas);
                let (img_path, rect_opt, nine_slice) = {
                    let loaded = self.fpg_cache.get(atlas).and_then(|o| o.as_ref())?;
                    let key_id = key.parse::<u32>().ok();
                    let g = loaded.graphs.iter().find(|g| {
                        g.alias.as_deref() == Some(key.as_str())
                            || key_id.map(|id| g.id == id).unwrap_or(false)
                    })?;
                    (loaded.dir.join(&g.image), g.rect, g.nine_slice)
                };
                let (tex, w, h) = self.load_png_texture(ctx, &img_path)?;
                let src_rect = rect_opt.unwrap_or([0, 0, w, h]);
                Some(ResolvedTexture {
                    id: tex.id(),
                    tex_w: w,
                    tex_h: h,
                    src_rect,
                    nine_slice,
                })
            }
        }
    }

    fn load_png_texture(
        &mut self,
        ctx: &egui::Context,
        path: &Path,
    ) -> Option<(TextureHandle, u32, u32)> {
        if !self.png_cache.contains_key(path) {
            let loaded = image::open(path).ok().map(|img| {
                let rgba = img.to_rgba8();
                let (w, h) = rgba.dimensions();
                let cimg =
                    ColorImage::from_rgba_unmultiplied([w as usize, h as usize], rgba.as_raw());
                let tex = ctx.load_texture(
                    format!("ui_tex_{}", path.display()),
                    cimg,
                    TextureOptions::NEAREST,
                );
                (tex, w, h)
            });
            self.png_cache.insert(path.to_path_buf(), loaded);
        }
        self.png_cache.get(path).and_then(|o| o.clone())
    }

    fn ensure_fpg_loaded(&mut self, atlas_name: &str) {
        if self.fpg_cache.contains_key(atlas_name) {
            return;
        }
        let dir = self.find_fpg_dir(atlas_name);
        let loaded = dir.and_then(|fpg_dir| {
            let atlas = FpgAtlas::load(&fpg_dir).ok()?;
            let raw_slices = read_fpg_nine_slices(&fpg_dir);
            let graphs = atlas
                .graphs
                .into_iter()
                .map(|g| {
                    let ns = raw_slices.get(&g.id).copied();
                    LoadedFpgGraph {
                        id: g.id,
                        alias: g.alias,
                        image: g.image,
                        rect: g.rect,
                        nine_slice: ns,
                    }
                })
                .collect();
            Some(LoadedFpg {
                dir: fpg_dir,
                graphs,
            })
        });
        self.fpg_cache.insert(atlas_name.to_string(), loaded);
    }

    fn find_fpg_dir(&self, name: &str) -> Option<PathBuf> {
        let mut candidates = Vec::new();
        if let Some(root) = &self.project_root {
            candidates.push(root.join("assets").join(format!("{name}.dfpg")));
            candidates.push(root.join("assets").join(name));
            candidates.push(root.join(format!("{name}.dfpg")));
            candidates.push(root.join(name));
        }
        if let Some(parent) = self.dui_path.parent() {
            candidates.push(parent.join(format!("{name}.dfpg")));
            candidates.push(parent.join(name));
        }
        for c in candidates {
            if c.is_dir() && c.join("atlas.json").is_file() {
                return Some(c);
            }
        }
        if let Some(root) = &self.project_root {
            let assets_dir = root.join("assets");
            if let Ok(entries) = std::fs::read_dir(&assets_dir) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if p.is_dir() && p.extension().and_then(|e| e.to_str()) == Some("dfpg") {
                        if let Ok(atlas) = FpgAtlas::load(&p) {
                            if atlas.name.as_deref() == Some(name)
                                || p.file_stem().and_then(|s| s.to_str()) == Some(name)
                            {
                                return Some(p);
                            }
                        }
                    }
                }
            }
        }
        None
    }
}

fn resolve_node_style_by_index(
    root: &DomNode,
    target_idx: usize,
    stylesheet: &Stylesheet,
) -> Option<ComputedStyle> {
    fn walk(
        dom: &DomNode,
        target_idx: usize,
        sheet: &Stylesheet,
        chain: &mut Vec<OwnedMatchInfo>,
        parent_style: Option<&ComputedStyle>,
    ) -> Option<ComputedStyle> {
        let is_root = chain.is_empty();
        chain.push(OwnedMatchInfo {
            tag: dom.tag.clone(),
            id: dom.id.clone(),
            classes: dom.classes.clone(),
            hovered: false,
            active: false,
            focused: false,
            disabled: dom.disabled,
            is_root,
        });
        let borrowed: Vec<ElementMatchInfo<'_>> = chain.iter().map(|c| c.as_info()).collect();
        let style = sheet.resolve_style(
            &borrowed,
            dom.inline_style.as_deref(),
            parent_style,
            None,
        );
        if dom.id_index == target_idx {
            chain.pop();
            return Some(style);
        }
        for c in &dom.children {
            if let Some(found) = walk(c, target_idx, sheet, chain, Some(&style)) {
                chain.pop();
                return Some(found);
            }
        }
        chain.pop();
        None
    }
    let mut chain = Vec::new();
    walk(root, target_idx, stylesheet, &mut chain, None)
}

fn read_fpg_nine_slices(fpg_dir: &Path) -> HashMap<u32, [u32; 4]> {
    let mut map = HashMap::new();
    let Ok(raw) = std::fs::read_to_string(fpg_dir.join("atlas.json")) else {
        return map;
    };
    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return map;
    };
    let Some(graphs) = val.get("graphs").and_then(|g| g.as_array()) else {
        return map;
    };
    for g in graphs {
        let Some(id) = g.get("id").and_then(|v| v.as_u64()).map(|v| v as u32) else {
            continue;
        };
        let Some(arr) = g.get("nine_slice").and_then(|v| v.as_array()) else {
            continue;
        };
        let nums: Vec<u32> = arr
            .iter()
            .filter_map(|v| v.as_u64().map(|n| n as u32))
            .collect();
        let slice = match nums.len() {
            1 => Some([nums[0], nums[0], nums[0], nums[0]]),
            2 => Some([nums[0], nums[1], nums[0], nums[1]]),
            4 => Some([nums[0], nums[1], nums[2], nums[3]]),
            _ => None,
        };
        if let Some(s) = slice {
            map.insert(id, s);
        }
    }
    map
}

struct OwnedMatchInfo {
    tag: String,
    id: Option<String>,
    classes: Vec<String>,
    hovered: bool,
    active: bool,
    focused: bool,
    disabled: bool,
    is_root: bool,
}

impl OwnedMatchInfo {
    fn as_info(&self) -> ElementMatchInfo<'_> {
        ElementMatchInfo {
            tag: &self.tag,
            id: self.id.as_deref(),
            classes: &self.classes,
            hovered: self.hovered,
            active: self.active,
            focused: self.focused,
            disabled: self.disabled,
            is_root: self.is_root,
        }
    }
}

struct StagedNode {
    taffy_id: NodeId,
    node_idx: usize,
    tag: String,
    id: Option<String>,
    classes: Vec<String>,
    text: String,
    attrs: HashMap<String, String>,
    style: ComputedStyle,
    fill_style: Option<ComputedStyle>,
    thumb_style: Option<ComputedStyle>,
    rect: [f32; 4],
    content_rect: [f32; 4],
    hovered: bool,
    active: bool,
    focused: bool,
    disabled: bool,
    children: Vec<StagedNode>,
}

impl StagedNode {
    fn into_layout_node(self) -> LayoutNode {
        LayoutNode {
            node_idx: self.node_idx,
            tag: self.tag,
            id: self.id,
            classes: self.classes,
            text: self.text,
            attrs: self.attrs,
            style: self.style,
            fill_style: self.fill_style,
            thumb_style: self.thumb_style,
            rect: self.rect,
            content_rect: self.content_rect,
            hovered: self.hovered,
            active: self.active,
            focused: self.focused,
            disabled: self.disabled,
            children: self
                .children
                .into_iter()
                .map(StagedNode::into_layout_node)
                .collect(),
        }
    }
}

fn populate_computed_rects(
    tree: &TaffyTree<IntrinsicSize>,
    node: &mut StagedNode,
    parent_origin: [f32; 2],
) {
    if let Ok(layout) = tree.layout(node.taffy_id) {
        let x = parent_origin[0] + layout.location.x;
        let y = parent_origin[1] + layout.location.y;
        let w = layout.size.width;
        let h = layout.size.height;
        node.rect = [x, y, w, h];

        let left_inset = layout.border.left + layout.padding.left;
        let right_inset = layout.border.right + layout.padding.right;
        let top_inset = layout.border.top + layout.padding.top;
        let bottom_inset = layout.border.bottom + layout.padding.bottom;
        node.content_rect = [
            x + left_inset,
            y + top_inset,
            (w - left_inset - right_inset).max(0.0),
            (h - top_inset - bottom_inset).max(0.0),
        ];

        for child in &mut node.children {
            populate_computed_rects(tree, child, [x, y]);
        }
    }
}

fn to_taffy_dim(val: LengthVal, viewport: [f32; 2]) -> Dimension {
    match val {
        LengthVal::Auto => Dimension::Auto,
        LengthVal::Px(v) => Dimension::Length(v),
        LengthVal::Percent(p) => Dimension::Percent(p / 100.0),
        LengthVal::Vw(v) => Dimension::Length(viewport[0] * (v / 100.0)),
        LengthVal::Vh(v) => Dimension::Length(viewport[1] * (v / 100.0)),
    }
}

fn to_taffy_lpa(val: LengthVal, viewport: [f32; 2]) -> LengthPercentageAuto {
    match val {
        LengthVal::Auto => LengthPercentageAuto::Auto,
        LengthVal::Px(v) => LengthPercentageAuto::Length(v),
        LengthVal::Percent(p) => LengthPercentageAuto::Percent(p / 100.0),
        LengthVal::Vw(v) => LengthPercentageAuto::Length(viewport[0] * (v / 100.0)),
        LengthVal::Vh(v) => LengthPercentageAuto::Length(viewport[1] * (v / 100.0)),
    }
}

fn to_taffy_lp(val: LengthVal, viewport: [f32; 2]) -> LengthPercentage {
    match val {
        LengthVal::Auto => LengthPercentage::Length(0.0),
        LengthVal::Px(v) => LengthPercentage::Length(v),
        LengthVal::Percent(p) => LengthPercentage::Percent(p / 100.0),
        LengthVal::Vw(v) => LengthPercentage::Length(viewport[0] * (v / 100.0)),
        LengthVal::Vh(v) => LengthPercentage::Length(viewport[1] * (v / 100.0)),
    }
}

fn to_taffy_style(s: &ComputedStyle, viewport: [f32; 2]) -> TaffyStyle {
    let mut ts = TaffyStyle::default();
    ts.display = match s.display {
        DisplayMode::Flex => Display::Flex,
        DisplayMode::None => Display::None,
    };
    ts.position = match s.position {
        PositionMode::Relative => Position::Relative,
        PositionMode::Absolute => Position::Absolute,
    };
    ts.inset = TaffyRect {
        top: to_taffy_lpa(s.top, viewport),
        right: to_taffy_lpa(s.right, viewport),
        bottom: to_taffy_lpa(s.bottom, viewport),
        left: to_taffy_lpa(s.left, viewport),
    };
    ts.size = TaffySize {
        width: to_taffy_dim(s.width, viewport),
        height: to_taffy_dim(s.height, viewport),
    };
    ts.min_size = TaffySize {
        width: to_taffy_dim(s.min_width, viewport),
        height: to_taffy_dim(s.min_height, viewport),
    };
    ts.max_size = TaffySize {
        width: to_taffy_dim(s.max_width, viewport),
        height: to_taffy_dim(s.max_height, viewport),
    };
    ts.flex_direction = match s.flex_direction {
        FlexDir::Row => FlexDirection::Row,
        FlexDir::RowReverse => FlexDirection::RowReverse,
        FlexDir::Column => FlexDirection::Column,
        FlexDir::ColumnReverse => FlexDirection::ColumnReverse,
    };
    ts.justify_content = Some(match s.justify_content {
        Justify::FlexStart => JustifyContent::FlexStart,
        Justify::Center => JustifyContent::Center,
        Justify::FlexEnd => JustifyContent::FlexEnd,
        Justify::SpaceBetween => JustifyContent::SpaceBetween,
        Justify::SpaceAround => JustifyContent::SpaceAround,
        Justify::SpaceEvenly => JustifyContent::SpaceEvenly,
    });
    ts.align_items = Some(match s.align_items {
        Align::Stretch => AlignItems::Stretch,
        Align::FlexStart => AlignItems::FlexStart,
        Align::Center => AlignItems::Center,
        Align::FlexEnd => AlignItems::FlexEnd,
    });
    ts.align_self = match s.align_self {
        CssAlignSelf::Auto => None,
        CssAlignSelf::Stretch => Some(AlignSelf::Stretch),
        CssAlignSelf::FlexStart => Some(AlignSelf::FlexStart),
        CssAlignSelf::Center => Some(AlignSelf::Center),
        CssAlignSelf::FlexEnd => Some(AlignSelf::FlexEnd),
    };
    ts.flex_grow = s.flex_grow;
    ts.flex_shrink = s.flex_shrink;
    ts.flex_basis = to_taffy_dim(s.flex_basis, viewport);
    ts.flex_wrap = match s.flex_wrap {
        FlexWrapMode::NoWrap => FlexWrap::NoWrap,
        FlexWrapMode::Wrap => FlexWrap::Wrap,
        FlexWrapMode::WrapReverse => FlexWrap::WrapReverse,
    };
    ts.gap = TaffySize {
        width: to_taffy_lp(s.column_gap, viewport),
        height: to_taffy_lp(s.row_gap, viewport),
    };
    ts.margin = TaffyRect {
        top: to_taffy_lpa(s.margin.top, viewport),
        right: to_taffy_lpa(s.margin.right, viewport),
        bottom: to_taffy_lpa(s.margin.bottom, viewport),
        left: to_taffy_lpa(s.margin.left, viewport),
    };
    ts.padding = TaffyRect {
        top: to_taffy_lp(s.padding.top, viewport),
        right: to_taffy_lp(s.padding.right, viewport),
        bottom: to_taffy_lp(s.padding.bottom, viewport),
        left: to_taffy_lp(s.padding.left, viewport),
    };
    ts.border = TaffyRect {
        top: LengthPercentage::Length(s.border_width),
        right: LengthPercentage::Length(s.border_width),
        bottom: LengthPercentage::Length(s.border_width),
        left: LengthPercentage::Length(s.border_width),
    };
    match s.overflow {
        Overflow::Visible => {}
        Overflow::Hidden => {
            ts.overflow = taffy::Point {
                x: taffy::Overflow::Hidden,
                y: taffy::Overflow::Hidden,
            };
        }
        Overflow::Scroll => {
            ts.overflow = taffy::Point {
                x: taffy::Overflow::Hidden,
                y: taffy::Overflow::Scroll,
            };
        }
    }
    ts
}

fn compute_progress_ratio(attrs: &HashMap<String, String>) -> f32 {
    let raw_val = attrs.get("value").map(|s| s.trim()).unwrap_or("");
    if raw_val.contains("{{") {
        return 0.68;
    }
    let val = raw_val.parse::<f32>().unwrap_or(0.0);
    let max = attrs
        .get("max")
        .and_then(|s| s.trim().parse::<f32>().ok())
        .unwrap_or(100.0);
    if max <= 0.0 {
        0.0
    } else {
        (val / max).clamp(0.0, 1.0)
    }
}

fn parse_slider_bounds(attrs: &HashMap<String, String>) -> (f32, f32, f32) {
    let min_v = attrs
        .get("min")
        .and_then(|s| s.trim().parse::<f32>().ok())
        .unwrap_or(0.0);
    let max_v = attrs
        .get("max")
        .and_then(|s| s.trim().parse::<f32>().ok())
        .unwrap_or(100.0);
    let step_v = attrs
        .get("step")
        .and_then(|s| s.trim().parse::<f32>().ok())
        .unwrap_or(1.0);
    (min_v, max_v.max(min_v + 0.001), step_v.max(0.0))
}

fn compute_slider_ratio(attrs: &HashMap<String, String>, override_val: Option<f32>) -> f32 {
    let (min_v, max_v, _) = parse_slider_bounds(attrs);
    if let Some(v) = override_val {
        return ((v - min_v) / (max_v - min_v)).clamp(0.0, 1.0);
    }
    let raw_val = attrs.get("value").map(|s| s.trim()).unwrap_or("");
    if raw_val.contains("{{") {
        return 0.55;
    }
    let val = raw_val.parse::<f32>().unwrap_or((min_v + max_v) * 0.5);
    ((val - min_v) / (max_v - min_v)).clamp(0.0, 1.0)
}

fn compute_max_scroll(node: &LayoutNode) -> f32 {
    let content_top = node.content_rect[1];
    let mut max_bottom = content_top;
    for child in &node.children {
        if child.style.display == DisplayMode::None {
            continue;
        }
        let b = child.rect[1] + child.rect[3];
        if b > max_bottom {
            max_bottom = b;
        }
    }
    ((max_bottom - content_top) - node.content_rect[3]).max(0.0)
}

fn find_layout_node(root: &LayoutNode, target_idx: usize) -> Option<&LayoutNode> {
    if root.node_idx == target_idx {
        return Some(root);
    }
    for c in &root.children {
        if let Some(found) = find_layout_node(c, target_idx) {
            return Some(found);
        }
    }
    None
}

fn find_scrollable_at(
    node: &LayoutNode,
    lx: f32,
    ly: f32,
    scroll_offsets: &HashMap<usize, f32>,
) -> Option<(usize, f32)> {
    if node.style.display == DisplayMode::None || node.style.visibility == Visibility::Hidden {
        return None;
    }
    let [x, y, w, h] = node.rect;
    let inside = lx >= x && lx <= x + w && ly >= y && ly <= y + h;
    if !inside {
        return None;
    }
    let is_scrollable =
        node.style.overflow == Overflow::Scroll || node.tag.eq_ignore_ascii_case("scroll");
    let local_scroll = if is_scrollable {
        scroll_offsets.get(&node.node_idx).copied().unwrap_or(0.0)
    } else {
        0.0
    };
    for c in node.children.iter().rev() {
        if let Some(found) = find_scrollable_at(c, lx, ly + local_scroll, scroll_offsets) {
            return Some(found);
        }
    }
    if is_scrollable {
        let max_s = compute_max_scroll(node);
        if max_s > 0.5 {
            return Some((node.node_idx, max_s));
        }
    }
    None
}

fn apply_opacity(color: Color32, opacity: f32) -> Color32 {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    let new_a = ((a as f32) * opacity.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgba_unmultiplied(r, g, b, new_a)
}

fn draw_texture_or_9slice(
    painter: &egui::Painter,
    tex: &ResolvedTexture,
    dst: Rect,
    slice: Option<[u32; 4]>,
    scale: f32,
    tint: Color32,
) {
    if dst.width() <= 0.0 || dst.height() <= 0.0 || tex.tex_w == 0 || tex.tex_h == 0 {
        return;
    }
    let tw = tex.tex_w as f32;
    let th = tex.tex_h as f32;
    let [sx, sy, sw, sh] = tex.src_rect;
    if sw == 0 || sh == 0 {
        return;
    }

    let Some([st, sr, sb, sl]) = slice else {
        let uv = Rect::from_min_max(
            Pos2::new(sx as f32 / tw, sy as f32 / th),
            Pos2::new((sx + sw) as f32 / tw, (sy + sh) as f32 / th),
        );
        painter.image(tex.id, dst, uv, tint);
        return;
    };

    let sl = sl.min(sw);
    let sr = sr.min(sw.saturating_sub(sl));
    let st = st.min(sh);
    let sb = sb.min(sh.saturating_sub(st));

    let dl = (sl as f32 * scale).min(dst.width() * 0.5);
    let dr = (sr as f32 * scale).min((dst.width() - dl).max(0.0));
    let dt = (st as f32 * scale).min(dst.height() * 0.5);
    let db = (sb as f32 * scale).min((dst.height() - dt).max(0.0));

    let xs = [dst.left(), dst.left() + dl, dst.right() - dr, dst.right()];
    let ys = [dst.top(), dst.top() + dt, dst.bottom() - db, dst.bottom()];

    let us = [
        sx as f32 / tw,
        (sx + sl) as f32 / tw,
        (sx + sw - sr) as f32 / tw,
        (sx + sw) as f32 / tw,
    ];
    let vs = [
        sy as f32 / th,
        (sy + st) as f32 / th,
        (sy + sh - sb) as f32 / th,
        (sy + sh) as f32 / th,
    ];

    for row in 0..3 {
        if ys[row + 1] <= ys[row] || vs[row + 1] <= vs[row] {
            continue;
        }
        for col in 0..3 {
            if xs[col + 1] <= xs[col] || us[col + 1] <= us[col] {
                continue;
            }
            let cell_dst = Rect::from_min_max(
                Pos2::new(xs[col], ys[row]),
                Pos2::new(xs[col + 1], ys[row + 1]),
            );
            let cell_uv = Rect::from_min_max(
                Pos2::new(us[col], vs[row]),
                Pos2::new(us[col + 1], vs[row + 1]),
            );
            painter.image(tex.id, cell_dst, cell_uv, tint);
        }
    }
}

fn hit_test_node(
    node: &LayoutNode,
    lx: f32,
    ly: f32,
    ignore_pointer_events: bool,
    scroll_offsets: &HashMap<usize, f32>,
) -> Option<HitInfo> {
    if node.style.display == DisplayMode::None || node.style.visibility == Visibility::Hidden {
        return None;
    }
    let [x, y, w, h] = node.rect;
    let inside = lx >= x && lx <= x + w && ly >= y && ly <= y + h;
    let is_scrollable =
        node.style.overflow == Overflow::Scroll || node.tag.eq_ignore_ascii_case("scroll");
    if (node.style.overflow != Overflow::Visible || is_scrollable) && !inside {
        return None;
    }

    let local_scroll = if is_scrollable {
        scroll_offsets.get(&node.node_idx).copied().unwrap_or(0.0)
    } else {
        0.0
    };

    // Check children in reverse paint order (highest z-index / latest sibling first)
    let mut order: Vec<usize> = (0..node.children.len()).collect();
    order.sort_by_key(|&i| node.children[i].style.z_index);
    for idx in order.into_iter().rev() {
        if let Some(hit) = hit_test_node(
            &node.children[idx],
            lx,
            ly + local_scroll,
            ignore_pointer_events,
            scroll_offsets,
        ) {
            return Some(hit);
        }
    }

    if inside && (ignore_pointer_events || node.style.pointer_events != PointerEvents::None) {
        let mut desc = node.tag.clone();
        if let Some(id) = &node.id {
            desc.push('#');
            desc.push_str(id);
        }
        for c in &node.classes {
            desc.push('.');
            desc.push_str(c);
        }
        return Some(HitInfo {
            node_idx: node.node_idx,
            tag: node.tag.clone(),
            selector_desc: desc,
            rect: node.rect,
            content_rect: node.content_rect,
            hovered: node.hovered,
            active: node.active,
            focused: node.focused,
            disabled: node.disabled,
        });
    }
    None
}

fn paint_selection_gizmo(painter: &egui::Painter, node: &LayoutNode, origin: Pos2, scale: f32) {
    if node.style.display == DisplayMode::None {
        return;
    }
    let r = Rect::from_min_size(
        Pos2::new(origin.x + node.rect[0] * scale, origin.y + node.rect[1] * scale),
        Vec2::new(node.rect[2] * scale, node.rect[3] * scale),
    );
    // Crisp `#6366F1` selection outline
    painter.rect_stroke(r, 0.0, Stroke::new(2.0_f32, theme::ACCENT));

    // Corner handles
    let hs = Vec2::splat(6.0);
    for corner in [r.left_top(), r.right_top(), r.left_bottom(), r.right_bottom()] {
        let h_rect = Rect::from_center_size(corner, hs);
        painter.rect_filled(h_rect, Rounding::same(1.0), Color32::WHITE);
        painter.rect_stroke(h_rect, Rounding::same(1.0), Stroke::new(1.5_f32, theme::ACCENT));
    }

    // Floating `WxH` size badge
    let badge_text = format!("{:.0}x{:.0}", node.rect[2], node.rect[3]);
    let galley = painter.layout_no_wrap(badge_text, FontId::monospace(10.0), Color32::WHITE);
    let pad = Vec2::new(5.0, 2.0);
    let badge_sz = galley.size() + pad * 2.0;
    let badge_y = if r.top() - badge_sz.y - 3.0 >= painter.clip_rect().top() {
        r.top() - badge_sz.y - 3.0
    } else {
        r.top() + 3.0
    };
    let badge_x = (r.right() - badge_sz.x).max(r.left());
    let badge_rect = Rect::from_min_size(Pos2::new(badge_x, badge_y), badge_sz);
    painter.rect_filled(badge_rect, Rounding::same(3.0), theme::ACCENT);
    painter.galley(badge_rect.min + pad, galley, Color32::WHITE);
}

fn paint_wireframe(painter: &egui::Painter, node: &LayoutNode, origin: Pos2, scale: f32) {
    if node.style.display == DisplayMode::None {
        return;
    }
    let outer = Rect::from_min_size(
        Pos2::new(origin.x + node.rect[0] * scale, origin.y + node.rect[1] * scale),
        Vec2::new(node.rect[2] * scale, node.rect[3] * scale),
    );
    let inner = Rect::from_min_size(
        Pos2::new(
            origin.x + node.content_rect[0] * scale,
            origin.y + node.content_rect[1] * scale,
        ),
        Vec2::new(node.content_rect[2] * scale, node.content_rect[3] * scale),
    );
    let outer_col = Color32::from_rgba_unmultiplied(
        theme::ACCENT_HOVER.r(),
        theme::ACCENT_HOVER.g(),
        theme::ACCENT_HOVER.b(),
        180,
    );
    let inner_col =
        Color32::from_rgba_unmultiplied(theme::INFO.r(), theme::INFO.g(), theme::INFO.b(), 110);
    painter.rect_stroke(outer, 0.0, Stroke::new(1.0_f32, outer_col));
    if (inner.left() - outer.left()).abs() > 0.5 || (inner.top() - outer.top()).abs() > 0.5 {
        painter.rect_stroke(inner, 0.0, Stroke::new(0.75_f32, inner_col));
    }
    for child in &node.children {
        paint_wireframe(painter, child, origin, scale);
    }
}

fn draw_subtle_grid(painter: &egui::Painter, rect: Rect, scale: f32) {
    let step = (16.0 * scale).clamp(12.0, 48.0);
    let line_col = Color32::from_rgba_unmultiplied(255, 255, 255, 10);
    let mut x = rect.left() + step;
    while x < rect.right() {
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(1.0_f32, line_col),
        );
        x += step;
    }
    let mut y = rect.top() + step;
    while y < rect.bottom() {
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.0_f32, line_col),
        );
        y += step;
    }
}

fn draw_floating_tooltip(painter: &egui::Painter, bounds: Rect, pointer: Pos2, text: &str) {
    let font = FontId::monospace(11.0);
    let galley = painter.layout_no_wrap(text.to_string(), font, theme::TEXT_PRIMARY);
    let pad = Vec2::new(8.0, 4.0);
    let tip_size = galley.size() + pad * 2.0;
    let mut pos = Pos2::new(pointer.x + 12.0, pointer.y - tip_size.y - 8.0);
    if pos.x + tip_size.x > bounds.right() - 6.0 {
        pos.x = (bounds.right() - tip_size.x - 6.0).max(bounds.left() + 6.0);
    }
    if pos.y < bounds.top() + 6.0 {
        pos.y = (pointer.y + 16.0).min(bounds.bottom() - tip_size.y - 6.0);
    }
    let bg_rect = Rect::from_min_size(pos, tip_size);
    painter.rect_filled(
        bg_rect,
        Rounding::same(4.0),
        Color32::from_rgba_unmultiplied(0x0D, 0x10, 0x17, 235),
    );
    painter.rect_stroke(
        bg_rect,
        Rounding::same(4.0),
        Stroke::new(1.0_f32, theme::ACCENT),
    );
    painter.galley(pos + pad, galley, theme::TEXT_PRIMARY);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compute_headless_layout(xml: &str, css: &str, viewport: [f32; 2]) -> LayoutNode {
        let doc = parse_dui(xml).expect("valid xml");
        let sheet = Stylesheet::parse(css);
        assert!(sheet.diagnostics.is_empty(), "css diags: {:?}", sheet.diagnostics);

        let mut tree: TaffyTree<IntrinsicSize> = TaffyTree::new();
        let mut chain = Vec::new();
        let root_dom = doc.root.as_ref().expect("root element");

        fn stage_headless(
            tree: &mut TaffyTree<IntrinsicSize>,
            dom: &DomNode,
            sheet: &Stylesheet,
            chain: &mut Vec<OwnedMatchInfo>,
            parent_style: Option<&ComputedStyle>,
            viewport: [f32; 2],
        ) -> (NodeId, StagedNode) {
            let is_root = chain.is_empty();
            chain.push(OwnedMatchInfo {
                tag: dom.tag.clone(),
                id: dom.id.clone(),
                classes: dom.classes.clone(),
                hovered: false,
                active: false,
                focused: false,
                disabled: dom.disabled,
                is_root,
            });
            let borrowed: Vec<ElementMatchInfo<'_>> = chain.iter().map(|c| c.as_info()).collect();
            let style =
                sheet.resolve_style(&borrowed, dom.inline_style.as_deref(), parent_style, None);
            let mut ts = to_taffy_style(&style, viewport);
            if parent_style
                .map(|p| p.overflow == Overflow::Scroll)
                .unwrap_or(false)
            {
                ts.flex_shrink = 0.0;
            }
            let mut cids = Vec::new();
            let mut cnodes = Vec::new();
            if style.display != DisplayMode::None {
                for ch in &dom.children {
                    let (cid, cn) = stage_headless(tree, ch, sheet, chain, Some(&style), viewport);
                    cids.push(cid);
                    cnodes.push(cn);
                }
            }
            chain.pop();
            let tid = if cids.is_empty() {
                let est_w = (dom.text.len() as f32) * (style.font_size * 0.55);
                let est_h = style.font_size * 1.2;
                tree.new_leaf_with_context(
                    ts,
                    IntrinsicSize {
                        width: est_w,
                        height: est_h,
                    },
                )
                .unwrap()
            } else {
                tree.new_with_children(ts, &cids).unwrap()
            };
            let attrs_map: HashMap<String, String> = dom.attrs.iter().cloned().collect();
            (
                tid,
                StagedNode {
                    taffy_id: tid,
                    node_idx: dom.id_index,
                    tag: dom.tag.clone(),
                    id: dom.id.clone(),
                    classes: dom.classes.clone(),
                    text: dom.text.clone(),
                    attrs: attrs_map,
                    style,
                    fill_style: None,
                    thumb_style: None,
                    rect: [0.0; 4],
                    content_rect: [0.0; 4],
                    hovered: false,
                    active: false,
                    focused: false,
                    disabled: dom.disabled,
                    children: cnodes,
                },
            )
        }

        let (taffy_root, mut staged) =
            stage_headless(&mut tree, root_dom, &sheet, &mut chain, None, viewport);
        tree.compute_layout_with_measure(
            taffy_root,
            TaffySize {
                width: AvailableSpace::Definite(viewport[0]),
                height: AvailableSpace::Definite(viewport[1]),
            },
            |known, _avail, _id, ctx, _style| {
                let intr = ctx.copied().unwrap_or(IntrinsicSize {
                    width: 0.0,
                    height: 0.0,
                });
                TaffySize {
                    width: known.width.unwrap_or(intr.width),
                    height: known.height.unwrap_or(intr.height),
                }
            },
        )
        .unwrap();
        populate_computed_rects(&tree, &mut staged, [0.0, 0.0]);
        staged.into_layout_node()
    }

    #[test]
    fn test_parse_dui_discovers_linked_dcss_and_inline_style() {
        let xml = r#"
            <ui>
              <link rel="stylesheet" href="hud.dcss" />
              <style>.extra { color: #ff0000; }</style>
              <box id="bar"><label>Hello</label></box>
            </ui>
        "#;
        let doc = parse_dui(xml).expect("parse ok");
        assert_eq!(doc.linked_stylesheets, vec!["hud.dcss".to_string()]);
        assert!(doc.inline_css.contains(".extra"));
        let root = doc.root.unwrap();
        assert_eq!(root.children.len(), 1);
        assert_eq!(root.children[0].id.as_deref(), Some("bar"));
    }

    #[test]
    fn test_malformed_dui_reports_line_col_error() {
        let xml = "<ui>\n  <box>\n</ui>";
        let err = parse_dui(xml).unwrap_err();
        assert_eq!(err.source, "DUI");
        assert!(err.line >= 1);
    }

    #[test]
    fn test_taffy_layout_works_at_320x240_and_1280x720() {
        let xml = r#"
            <ui>
              <box id="hud-bar">
                <box id="left" style="width: 40px; height: 20px;" />
                <box id="right" style="width: 60px; height: 20px;" />
              </box>
              <box id="hidden-modal" class="hidden"><label>Hidden</label></box>
            </ui>
        "#;
        let css = r#"
            #hud-bar {
                position: absolute;
                top: 8px;
                left: 10px;
                right: 10px;
                height: 24px;
                flex-direction: row;
                justify-content: space-between;
                align-items: center;
            }
            .hidden { display: none; }
        "#;

        let tree_low = compute_headless_layout(xml, css, [320.0, 240.0]);
        assert_eq!(tree_low.rect, [0.0, 0.0, 320.0, 240.0]);
        let bar_low = &tree_low.children[0];
        assert_eq!(bar_low.rect, [10.0, 8.0, 300.0, 24.0]);
        assert_eq!(bar_low.children[0].rect[0], 10.0);
        assert_eq!(bar_low.children[1].rect[0], 250.0);

        let tree_hd = compute_headless_layout(xml, css, [1280.0, 720.0]);
        assert_eq!(tree_hd.rect, [0.0, 0.0, 1280.0, 720.0]);
        let bar_hd = &tree_hd.children[0];
        assert_eq!(bar_hd.rect, [10.0, 8.0, 1260.0, 24.0]);
        assert_eq!(bar_hd.children[1].rect[0], 1210.0);

        let hidden = &tree_hd.children[1];
        assert_eq!(hidden.style.display, DisplayMode::None);
        assert!(hidden.children.is_empty());
    }

    #[test]
    fn test_slider_ratio_and_scroll_bounds() {
        let mut attrs = HashMap::new();
        attrs.insert("min".to_string(), "20".to_string());
        attrs.insert("max".to_string(), "220".to_string());
        attrs.insert("value".to_string(), "120".to_string());
        assert!((compute_slider_ratio(&attrs, None) - 0.5).abs() < 1e-4);
        assert!((compute_slider_ratio(&attrs, Some(220.0)) - 1.0).abs() < 1e-4);

        let xml = r#"
            <ui>
              <scroll id="log" style="width: 200px; height: 60px;">
                <box style="height: 40px;" />
                <box style="height: 40px;" />
                <box style="height: 40px;" />
              </scroll>
            </ui>
        "#;
        let tree = compute_headless_layout(xml, "", [320.0, 240.0]);
        let scroll = &tree.children[0];
        assert!(compute_max_scroll(scroll) >= 59.0);
    }
}
