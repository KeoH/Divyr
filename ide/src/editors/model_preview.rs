use std::path::{Path, PathBuf};

use egui::{
    Color32, ColorImage, ScrollArea, Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2,
};

use crate::editors::viewport_3d::{
    Viewport3D, ViewportCameraState, ViewportMarker, ViewportSceneData, ViewportTriangle,
};
use crate::theme;

#[derive(Debug, Clone)]
pub enum ModelPreviewAction {
    None,
    OpenExternal(PathBuf),
}

#[derive(Debug, Clone)]
pub enum TexturePreviewAction {
    None,
    OpenExternal(PathBuf),
    OpenInPixelArt(PathBuf),
}

#[derive(Debug, Clone)]
pub struct ModelMeshInfo {
    pub name: String,
    pub vertex_count: usize,
    pub triangle_count: usize,
    pub material_name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ModelMaterialInfo {
    pub name: String,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub has_base_color_tex: bool,
    pub has_normal_tex: bool,
}

#[derive(Debug, Clone)]
pub struct ModelAnimationInfo {
    pub name: String,
    pub channel_count: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelMarker {
    pub name: String,
    pub kind: String, // "spawn", "collider", "node"
    pub position: [f32; 3],
    pub rotation: [f32; 4],
    pub scale: [f32; 3],
    pub extras: Option<String>,
}

#[derive(Debug, Clone)]
pub struct PreviewTriangle {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub c: [f32; 3],
    pub normal: [f32; 3],
    pub color: [u8; 3],
}

#[derive(Debug, Clone)]
pub struct ModelSummary {
    pub format: String,
    pub file_size_bytes: u64,
    pub total_vertices: usize,
    pub total_triangles: usize,
    pub bbox_min: [f32; 3],
    pub bbox_max: [f32; 3],
    pub meshes: Vec<ModelMeshInfo>,
    pub materials: Vec<ModelMaterialInfo>,
    pub animations: Vec<ModelAnimationInfo>,
    pub markers: Vec<ModelMarker>,
    pub preview_tris: Vec<PreviewTriangle>,
}

impl ModelSummary {
    pub fn bbox_center(&self) -> [f32; 3] {
        [
            0.5 * (self.bbox_min[0] + self.bbox_max[0]),
            0.5 * (self.bbox_min[1] + self.bbox_max[1]),
            0.5 * (self.bbox_min[2] + self.bbox_max[2]),
        ]
    }

    pub fn bbox_extent(&self) -> [f32; 3] {
        [
            (self.bbox_max[0] - self.bbox_min[0]).max(0.0),
            (self.bbox_max[1] - self.bbox_min[1]).max(0.0),
            (self.bbox_max[2] - self.bbox_min[2]).max(0.0),
        ]
    }

    pub fn bbox_radius(&self) -> f32 {
        let e = self.bbox_extent();
        (0.5 * (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt()).max(0.5)
    }

    pub fn python_spawn_snippet(&self, rel_path: &str) -> String {
        let mut prefixes: Vec<String> = Vec::new();
        for m in &self.markers {
            if m.kind == "spawn" || m.kind == "collider" {
                let prefix = marker_prefix(&m.name);
                if !prefixes.contains(&prefix) {
                    prefixes.push(prefix);
                }
            }
        }
        let mut out = String::new();
        out.push_str(&format!(
            "level_model = divyr.load_model(\"{rel_path}\")\n"
        ));
        if prefixes.is_empty() {
            out.push_str(&format!(
                "markers = divyr.parse_glb_markers(\"{rel_path}\")\n"
            ));
        } else {
            out.push_str(&format!(
                "spawned = divyr.spawn_from_glb(\n    \"{rel_path}\",\n    {{\n"
            ));
            for p in &prefixes {
                let cls = prefix_to_class_name(p);
                out.push_str(&format!("        \"{p}\": {cls},\n"));
            }
            out.push_str("    },\n)\n");
        }
        out
    }
}

fn marker_prefix(name: &str) -> String {
    let parts: Vec<&str> = name.split('_').collect();
    if parts.len() >= 2 {
        format!("{}_{}", parts[0], parts[1])
    } else {
        name.to_string()
    }
}

fn prefix_to_class_name(prefix: &str) -> String {
    prefix
        .split('_')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut c = p.chars();
            match c.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + c.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

pub struct ModelPreviewEditor {
    pub path: PathBuf,
    pub project_root: Option<PathBuf>,
    pub summary: Option<ModelSummary>,
    pub error: Option<String>,
    viewport: Viewport3D,
    pub cam: ViewportCameraState,
    pub copied_notice: bool,
}

impl ModelPreviewEditor {
    pub fn open(path: PathBuf, project_root: Option<PathBuf>, use_gl: bool) -> Self {
        match load_model_summary(&path) {
            Ok(summary) => Self {
                path,
                project_root,
                summary: Some(summary),
                error: None,
                viewport: Viewport3D::new(use_gl),
                cam: ViewportCameraState::default(),
                copied_notice: false,
            },
            Err(err) => Self {
                path,
                project_root,
                summary: None,
                error: Some(err),
                viewport: Viewport3D::new(use_gl),
                cam: ViewportCameraState::default(),
                copied_notice: false,
            },
        }
    }

    pub fn reload(&mut self) {
        match load_model_summary(&self.path) {
            Ok(summary) => {
                self.summary = Some(summary);
                self.error = None;
            }
            Err(err) => {
                self.error = Some(err);
            }
        }
    }

    fn rel_path_display(&self) -> String {
        if let Some(root) = &self.project_root {
            if let Ok(rel) = self.path.strip_prefix(root) {
                return rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
            }
        }
        self.path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "assets/models/model.glb".to_string())
    }

    pub fn ui(&mut self, ui: &mut Ui) -> ModelPreviewAction {
        let mut action = ModelPreviewAction::None;

        // Top toolbar
        egui::Frame::none()
            .fill(theme::BG_ELEVATED)
            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let filename = self
                        .path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("model");
                    ui.label(egui::RichText::new(filename).strong().color(theme::TEXT_PRIMARY));
                    if let Some(s) = &self.summary {
                        theme::badge(ui, &s.format, Color32::from_rgb(0x2D, 0xD4, 0xBF));
                        theme::badge(ui, &format!("{} verts", s.total_vertices), theme::INFO);
                        theme::badge(ui, &format!("{} tris", s.total_triangles), theme::PURPLE);
                    }
                    ui.separator();
                    ui.checkbox(&mut self.cam.ortho_25d, "2.5D Ortho");
                    ui.checkbox(&mut self.cam.solid, "Solid");
                    ui.checkbox(&mut self.cam.wireframe, "Wire");
                    ui.checkbox(&mut self.cam.show_grid, "Grid");
                    ui.checkbox(&mut self.cam.show_axes, "Axes");
                    ui.checkbox(&mut self.cam.show_markers, "Markers");

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::subtle_pill_button(ui, "Open External", theme::INFO).clicked() {
                            action = ModelPreviewAction::OpenExternal(self.path.clone());
                        }
                        if ui.small_button("Reset View").clicked() {
                            self.cam.reset();
                        }
                        if ui.small_button("↻ Reload").clicked() {
                            self.reload();
                        }
                    });
                });
            });

        if let Some(err) = &self.error {
            egui::Frame::none()
                .fill(theme::BG_BASE)
                .inner_margin(egui::Margin::same(16.0))
                .show(ui, |ui| {
                    ui.colored_label(theme::DANGER, format!("Failed to load 3D model: {err}"));
                });
            return action;
        }

        let Some(summary) = self.summary.clone() else {
            return action;
        };

        let rel_path = self.rel_path_display();

        // Main split: 3D software orbit viewport on left, inspector sidebar on right
        let total_rect = ui.available_rect_before_wrap();
        let right_w = (total_rect.width() * 0.34).clamp(260.0, 380.0);
        let left_w = (total_rect.width() - right_w - 6.0).max(200.0);

        ui.horizontal_top(|ui| {
            // Left: Interactive 3D orbit canvas
            ui.allocate_ui_with_layout(
                Vec2::new(left_w, total_rect.height().max(260.0)),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    self.render_viewport(ui, &summary);
                },
            );

            ui.add_space(4.0);

            // Right: Mesh / Material / Animation / Marker Inspector
            ui.allocate_ui_with_layout(
                Vec2::new(right_w, total_rect.height().max(260.0)),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    egui::Frame::none()
                        .fill(theme::BG_PANEL)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ScrollArea::vertical()
                                .id_salt(format!("model_insp_{}", self.path.display()))
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    // Summary Card
                                    theme::card_frame().show(ui, |ui| {
                                        ui.label(
                                            egui::RichText::new("Model Summary")
                                                .strong()
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                        ui.add_space(4.0);
                                        let ext = summary.bbox_extent();
                                        egui::Grid::new("model_sum_grid")
                                            .num_columns(2)
                                            .spacing([12.0, 3.0])
                                            .show(ui, |ui| {
                                                kv_row(ui, "File Size", &format!("{:.1} KB", summary.file_size_bytes as f32 / 1024.0));
                                                kv_row(ui, "Meshes", &summary.meshes.len().to_string());
                                                kv_row(ui, "Vertices", &summary.total_vertices.to_string());
                                                kv_row(ui, "Triangles", &summary.total_triangles.to_string());
                                                kv_row(ui, "Materials", &summary.materials.len().to_string());
                                                kv_row(ui, "Animations", &summary.animations.len().to_string());
                                                kv_row(
                                                    ui,
                                                    "Bounds (W×H×D)",
                                                    &format!("{:.2} × {:.2} × {:.2}", ext[0], ext[1], ext[2]),
                                                );
                                            });
                                    });

                                    ui.add_space(8.0);

                                    // Named Markers (spawn_*, collider_*, etc.) + Copy Snippet
                                    let special_count = summary
                                        .markers
                                        .iter()
                                        .filter(|m| m.kind == "spawn" || m.kind == "collider")
                                        .count();
                                    theme::card_frame().show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "Nodes & Markers ({} · {} special)",
                                                    summary.markers.len(),
                                                    special_count
                                                ))
                                                .strong()
                                                .color(theme::TEXT_PRIMARY),
                                            );
                                        });
                                        ui.add_space(4.0);
                                        if summary.markers.is_empty() {
                                            ui.label(
                                                egui::RichText::new("No named nodes/markers found.")
                                                    .italics()
                                                    .size(11.5)
                                                    .color(theme::TEXT_MUTED),
                                            );
                                        } else {
                                            for m in summary.markers.iter().take(40) {
                                                ui.horizontal_wrapped(|ui| {
                                                    let (tag, col) = match m.kind.as_str() {
                                                        "spawn" => ("SPAWN", theme::SUCCESS),
                                                        "collider" => ("COLL", theme::WARNING),
                                                        _ => ("NODE", theme::TEXT_MUTED),
                                                    };
                                                    theme::badge(ui, tag, col);
                                                    ui.label(
                                                        egui::RichText::new(&m.name)
                                                            .monospace()
                                                            .size(11.5)
                                                            .color(theme::TEXT_PRIMARY),
                                                    );
                                                });
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "  pos=({:.2}, {:.2}, {:.2})  scale=({:.2}, {:.2}, {:.2})",
                                                        m.position[0], m.position[1], m.position[2],
                                                        m.scale[0], m.scale[1], m.scale[2]
                                                    ))
                                                    .monospace()
                                                    .size(10.5)
                                                    .color(theme::TEXT_SECONDARY),
                                                );
                                                if let Some(ref ex) = m.extras {
                                                    ui.label(
                                                        egui::RichText::new(format!("  extras: {ex}"))
                                                            .monospace()
                                                            .size(10.0)
                                                            .color(theme::INFO),
                                                    );
                                                }
                                            }
                                        }

                                        ui.add_space(6.0);
                                        let snippet = summary.python_spawn_snippet(&rel_path);
                                        ui.horizontal(|ui| {
                                            if theme::subtle_pill_button(
                                                ui,
                                                "Copy spawn_from_glb Snippet",
                                                theme::ACCENT_HOVER,
                                            )
                                            .clicked()
                                            {
                                                ui.output_mut(|o| o.copied_text = snippet.clone());
                                                self.copied_notice = true;
                                            }
                                            if self.copied_notice {
                                                ui.label(
                                                    egui::RichText::new("Copied!")
                                                        .size(11.0)
                                                        .color(theme::SUCCESS),
                                                );
                                            }
                                        });
                                    });

                                    ui.add_space(8.0);

                                    // Meshes list
                                    if !summary.meshes.is_empty() {
                                        egui::CollapsingHeader::new(format!(
                                            "Meshes ({})",
                                            summary.meshes.len()
                                        ))
                                        .id_salt("model_meshes_hdr")
                                        .default_open(true)
                                        .show(ui, |ui| {
                                            for mesh in &summary.meshes {
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "{} — {} v, {} tri{}",
                                                        mesh.name,
                                                        mesh.vertex_count,
                                                        mesh.triangle_count,
                                                        mesh.material_name
                                                            .as_deref()
                                                            .map(|m| format!(" [{m}]"))
                                                            .unwrap_or_default()
                                                    ))
                                                    .monospace()
                                                    .size(11.0)
                                                    .color(theme::TEXT_SECONDARY),
                                                );
                                            }
                                        });
                                    }

                                    // Materials list
                                    if !summary.materials.is_empty() {
                                        egui::CollapsingHeader::new(format!(
                                            "Materials ({})",
                                            summary.materials.len()
                                        ))
                                        .id_salt("model_mats_hdr")
                                        .default_open(false)
                                        .show(ui, |ui| {
                                            for mat in &summary.materials {
                                                ui.horizontal(|ui| {
                                                    let swatch = Color32::from_rgb(
                                                        (mat.base_color[0].clamp(0.0, 1.0) * 255.0) as u8,
                                                        (mat.base_color[1].clamp(0.0, 1.0) * 255.0) as u8,
                                                        (mat.base_color[2].clamp(0.0, 1.0) * 255.0) as u8,
                                                    );
                                                    let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                                    ui.painter().rect_filled(r, 2.0, swatch);
                                                    ui.label(
                                                        egui::RichText::new(format!(
                                                            "{} (M:{:.1} R:{:.1}{}{})",
                                                            mat.name,
                                                            mat.metallic,
                                                            mat.roughness,
                                                            if mat.has_base_color_tex { " +albedo" } else { "" },
                                                            if mat.has_normal_tex { " +normal" } else { "" },
                                                        ))
                                                        .monospace()
                                                        .size(11.0)
                                                        .color(theme::TEXT_SECONDARY),
                                                    );
                                                });
                                            }
                                        });
                                    }

                                    // Animations list
                                    if !summary.animations.is_empty() {
                                        egui::CollapsingHeader::new(format!(
                                            "Animations ({})",
                                            summary.animations.len()
                                        ))
                                        .id_salt("model_anims_hdr")
                                        .default_open(false)
                                        .show(ui, |ui| {
                                            for anim in &summary.animations {
                                                ui.label(
                                                    egui::RichText::new(format!(
                                                        "{} ({} channels)",
                                                        anim.name, anim.channel_count
                                                    ))
                                                    .monospace()
                                                    .size(11.0)
                                                    .color(theme::TEXT_SECONDARY),
                                                );
                                            }
                                        });
                                    }
                                });
                        });
                },
            );
        });

        action
    }

    fn render_viewport(&mut self, ui: &mut Ui, summary: &ModelSummary) {
        let grid_y = if summary.bbox_min[1].abs() < 0.05 {
            0.0
        } else {
            summary.bbox_min[1]
        };
        let triangles: Vec<ViewportTriangle> = summary
            .preview_tris
            .iter()
            .map(|t| ViewportTriangle {
                a: t.a,
                b: t.b,
                c: t.c,
                normal: t.normal,
                color: [
                    t.color[0] as f32 / 255.0,
                    t.color[1] as f32 / 255.0,
                    t.color[2] as f32 / 255.0,
                ],
            })
            .collect();
        let markers: Vec<ViewportMarker> = summary
            .markers
            .iter()
            .map(|m| {
                let col = match m.kind.as_str() {
                    "spawn" => theme::SUCCESS,
                    "collider" => theme::WARNING,
                    _ => theme::ACCENT_HOVER,
                };
                ViewportMarker {
                    position: m.position,
                    label: m.name.clone(),
                    color: col,
                    radius: 4.5,
                    show_label: m.kind != "node" || summary.markers.len() <= 16,
                }
            })
            .collect();

        let scene_data = ViewportSceneData {
            triangles,
            lines: Vec::new(),
            markers,
            center: summary.bbox_center(),
            radius: summary.bbox_radius(),
            grid_y,
        };
        self.viewport.show(ui, &scene_data, &mut self.cam);
    }
}

/// Lightweight read-only viewer for non-PNG (`jpg`, `bmp`, `tga`) or large (>512px) textures.
pub struct TexturePreviewEditor {
    pub path: PathBuf,
    pub format: String,
    pub width: u32,
    pub height: u32,
    pub file_size_bytes: u64,
    pub zoom: f32,
    texture: Option<TextureHandle>,
    rgba_cache: Option<(u32, u32, Vec<u8>)>,
    pub error: Option<String>,
}

impl TexturePreviewEditor {
    pub fn open(path: PathBuf) -> Self {
        let format = path
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("IMG")
            .to_ascii_uppercase();
        let file_size_bytes = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        match image::open(&path) {
            Ok(img) => {
                let rgba = img.to_rgba8();
                let (width, height) = rgba.dimensions();
                Self {
                    path,
                    format,
                    width,
                    height,
                    file_size_bytes,
                    zoom: 1.0,
                    texture: None,
                    rgba_cache: Some((width, height, rgba.into_raw())),
                    error: None,
                }
            }
            Err(e) => Self {
                path,
                format,
                width: 0,
                height: 0,
                file_size_bytes,
                zoom: 1.0,
                texture: None,
                rgba_cache: None,
                error: Some(format!("Failed to decode texture: {e}")),
            },
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) -> TexturePreviewAction {
        let mut action = TexturePreviewAction::None;

        if self.texture.is_none() {
            if let Some((w, h, raw)) = self.rgba_cache.take() {
                let color_img = ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &raw);
                let tex = ui.ctx().load_texture(
                    format!("tex_preview_{}", self.path.display()),
                    color_img,
                    TextureOptions::LINEAR,
                );
                self.texture = Some(tex);
            }
        }

        let is_png = self
            .path
            .extension()
            .and_then(|s| s.to_str())
            .map(|e| e.eq_ignore_ascii_case("png"))
            .unwrap_or(false);

        egui::Frame::none()
            .fill(theme::BG_ELEVATED)
            .inner_margin(egui::Margin::symmetric(10.0, 6.0))
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let name = self
                        .path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("texture");
                    ui.label(egui::RichText::new(name).strong().color(theme::TEXT_PRIMARY));
                    theme::badge(ui, &self.format, theme::WARNING);
                    theme::badge(
                        ui,
                        &format!("{}×{}", self.width, self.height),
                        theme::INFO,
                    );
                    theme::badge(
                        ui,
                        &format!("{:.1} KB", self.file_size_bytes as f32 / 1024.0),
                        theme::TEXT_SECONDARY,
                    );
                    ui.separator();
                    ui.add(
                        egui::Slider::new(&mut self.zoom, 0.1..=4.0)
                            .text("Zoom")
                            .fixed_decimals(2),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::subtle_pill_button(ui, "Open External", theme::INFO).clicked() {
                            action = TexturePreviewAction::OpenExternal(self.path.clone());
                        }
                        if is_png
                            && theme::subtle_pill_button(ui, "Edit in Pixel Art", theme::WARNING)
                                .clicked()
                        {
                            action = TexturePreviewAction::OpenInPixelArt(self.path.clone());
                        }
                    });
                });
            });

        egui::Frame::none()
            .fill(theme::BG_BASE)
            .inner_margin(egui::Margin::same(12.0))
            .show(ui, |ui| {
                if let Some(err) = &self.error {
                    ui.colored_label(theme::DANGER, err);
                    return;
                }
                if let Some(tex) = &self.texture {
                    let avail = ui.available_size();
                    let base_scale = if self.width > 0 && self.height > 0 {
                        ((avail.x - 24.0) / self.width as f32)
                            .min((avail.y - 24.0) / self.height as f32)
                            .min(1.0)
                            .max(0.05)
                    } else {
                        1.0
                    };
                    let display_size = Vec2::new(
                        (self.width as f32 * base_scale * self.zoom).max(16.0),
                        (self.height as f32 * base_scale * self.zoom).max(16.0),
                    );
                    ScrollArea::both()
                        .id_salt(format!("tex_scroll_{}", self.path.display()))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.image((tex.id(), display_size));
                        });
                }
            });

        action
    }
}

fn kv_row(ui: &mut Ui, key: &str, val: &str) {
    ui.label(egui::RichText::new(key).color(theme::TEXT_MUTED).size(11.5));
    ui.label(
        egui::RichText::new(val)
            .monospace()
            .color(theme::TEXT_PRIMARY)
            .size(11.5),
    );
    ui.end_row();
}

pub fn load_model_summary(path: &Path) -> Result<ModelSummary, String> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "glb" | "gltf" => load_gltf_summary(path),
        "obj" => load_obj_summary(path),
        other => Err(format!("Unsupported 3D model format '.{other}'")),
    }
}

fn classify_marker_kind(name: &str) -> String {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with("spawn_") || lower.starts_with("spawner_") {
        "spawn".to_string()
    } else if lower.starts_with("collider_") || lower.starts_with("colision_") || lower.starts_with("trigger_") {
        "collider".to_string()
    } else {
        "node".to_string()
    }
}

fn load_gltf_summary(path: &Path) -> Result<ModelSummary, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    let file_size_bytes = bytes.len() as u64;
    let gltf = gltf::Gltf::from_slice(&bytes)
        .map_err(|e| format!("Invalid glTF/GLB {}: {e}", path.display()))?;

    let base_dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut buffers: Vec<Vec<u8>> = Vec::new();
    for buf in gltf.buffers() {
        match buf.source() {
            gltf::buffer::Source::Bin => {
                buffers.push(gltf.blob.clone().unwrap_or_default());
            }
            gltf::buffer::Source::Uri(uri) => {
                if let Some(comma) = uri.find(',') {
                    if uri[..comma].contains(";base64") {
                        buffers.push(decode_base64(&uri[comma + 1..]).unwrap_or_default());
                    } else {
                        buffers.push(Vec::new());
                    }
                } else {
                    let full = base_dir.join(uri);
                    buffers.push(std::fs::read(full).unwrap_or_default());
                }
            }
        }
    }

    let mut materials = Vec::new();
    for (idx, mat) in gltf.materials().enumerate() {
        let pbr = mat.pbr_metallic_roughness();
        materials.push(ModelMaterialInfo {
            name: mat.name().map(str::to_string).unwrap_or_else(|| format!("Material_{idx}")),
            base_color: pbr.base_color_factor(),
            metallic: pbr.metallic_factor(),
            roughness: pbr.roughness_factor(),
            has_base_color_tex: pbr.base_color_texture().is_some(),
            has_normal_tex: mat.normal_texture().is_some(),
        });
    }

    let mut animations = Vec::new();
    for (idx, anim) in gltf.animations().enumerate() {
        animations.push(ModelAnimationInfo {
            name: anim.name().map(str::to_string).unwrap_or_else(|| format!("Animation_{idx}")),
            channel_count: anim.channels().count(),
        });
    }

    let mut meshes = Vec::new();
    let mut markers = Vec::new();
    let mut all_tris: Vec<PreviewTriangle> = Vec::new();
    let mut total_vertices = 0usize;
    let mut total_triangles = 0usize;
    let mut bbox_min = [f32::INFINITY; 3];
    let mut bbox_max = [f32::NEG_INFINITY; 3];

    for (mesh_idx, mesh) in gltf.meshes().enumerate() {
        let mut m_verts = 0usize;
        let mut m_tris = 0usize;
        let mut mat_name = None;
        for prim in mesh.primitives() {
            if mat_name.is_none() {
                mat_name = prim.material().name().map(str::to_string);
            }
            let pbr = prim.material().pbr_metallic_roughness().base_color_factor();
            let base_rgb = [
                (pbr[0].clamp(0.0, 1.0) * 210.0 + 35.0).min(255.0) as u8,
                (pbr[1].clamp(0.0, 1.0) * 210.0 + 35.0).min(255.0) as u8,
                (pbr[2].clamp(0.0, 1.0) * 210.0 + 35.0).min(255.0) as u8,
            ];
            let reader = prim.reader(|b| buffers.get(b.index()).map(|v| v.as_slice()));
            if let Some(pos_iter) = reader.read_positions() {
                let positions: Vec<[f32; 3]> = pos_iter.collect();
                m_verts += positions.len();
                for &p in &positions {
                    expand_bbox(&mut bbox_min, &mut bbox_max, p);
                }
                let indices: Vec<usize> = match reader.read_indices() {
                    Some(idx_read) => idx_read.into_u32().map(|i| i as usize).collect(),
                    None => (0..positions.len()).collect(),
                };
                for chunk in indices.chunks_exact(3) {
                    if let (Some(&a), Some(&b), Some(&c)) = (
                        positions.get(chunk[0]),
                        positions.get(chunk[1]),
                        positions.get(chunk[2]),
                    ) {
                        m_tris += 1;
                        let n = normalize3(cross3(sub3(b, a), sub3(c, a)));
                        all_tris.push(PreviewTriangle {
                            a,
                            b,
                            c,
                            normal: n,
                            color: base_rgb,
                        });
                    }
                }
            }
        }
        total_vertices += m_verts;
        total_triangles += m_tris;
        meshes.push(ModelMeshInfo {
            name: mesh
                .name()
                .map(str::to_string)
                .unwrap_or_else(|| format!("Mesh_{mesh_idx}")),
            vertex_count: m_verts,
            triangle_count: m_tris,
            material_name: mat_name,
        });
    }

    for node in gltf.nodes() {
        if let Some(name) = node.name() {
            let (t, r, s) = node.transform().decomposed();
            let extras = node.extras().as_ref().map(|raw| raw.get().to_string());
            let kind = classify_marker_kind(name);
            if node.mesh().is_none() || kind != "node" {
                expand_bbox(&mut bbox_min, &mut bbox_max, t);
            }
            markers.push(ModelMarker {
                name: name.to_string(),
                kind,
                position: t,
                rotation: r,
                scale: s,
                extras,
            });
        }
    }

    if !bbox_min[0].is_finite() {
        bbox_min = [-1.0, -1.0, -1.0];
        bbox_max = [1.0, 1.0, 1.0];
    }

    let preview_tris = decimate_preview_tris(all_tris, 4000);
    let format = if path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("glb"))
        .unwrap_or(false)
    {
        "GLB".to_string()
    } else {
        "glTF".to_string()
    };

    Ok(ModelSummary {
        format,
        file_size_bytes,
        total_vertices,
        total_triangles,
        bbox_min,
        bbox_max,
        meshes,
        materials,
        animations,
        markers,
        preview_tris,
    })
}

fn load_obj_summary(path: &Path) -> Result<ModelSummary, String> {
    let raw = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed to read OBJ {}: {e}", path.display()))?;
    let file_size_bytes = raw.len() as u64;

    let mut positions: Vec<[f32; 3]> = Vec::new();
    let mut all_tris: Vec<PreviewTriangle> = Vec::new();
    let mut bbox_min = [f32::INFINITY; 3];
    let mut bbox_max = [f32::NEG_INFINITY; 3];
    let mut meshes: Vec<ModelMeshInfo> = Vec::new();
    let mut current_name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Object")
        .to_string();
    let mut current_mat: Option<String> = None;
    let mut current_tris = 0usize;
    let mut material_names: Vec<String> = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(tag) = parts.next() else { continue };
        match tag {
            "v" => {
                let x = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let y = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let z = parts.next().and_then(|s| s.parse::<f32>().ok()).unwrap_or(0.0);
                let p = [x, y, z];
                expand_bbox(&mut bbox_min, &mut bbox_max, p);
                positions.push(p);
            }
            "o" | "g" => {
                if current_tris > 0 {
                    meshes.push(ModelMeshInfo {
                        name: current_name.clone(),
                        vertex_count: positions.len(),
                        triangle_count: current_tris,
                        material_name: current_mat.clone(),
                    });
                    current_tris = 0;
                }
                if let Some(n) = parts.next() {
                    current_name = n.to_string();
                }
            }
            "usemtl" => {
                if let Some(m) = parts.next() {
                    current_mat = Some(m.to_string());
                    if !material_names.iter().any(|x| x == m) {
                        material_names.push(m.to_string());
                    }
                }
            }
            "f" => {
                let mut face_idx: Vec<usize> = Vec::new();
                for token in parts {
                    let v_str = token.split('/').next().unwrap_or("");
                    if let Ok(raw_i) = v_str.parse::<isize>() {
                        let resolved = if raw_i > 0 {
                            (raw_i - 1) as usize
                        } else if raw_i < 0 {
                            positions.len().saturating_sub((-raw_i) as usize)
                        } else {
                            continue;
                        };
                        if resolved < positions.len() {
                            face_idx.push(resolved);
                        }
                    }
                }
                // Fan triangulate polygon face
                for k in 1..face_idx.len().saturating_sub(1) {
                    let a = positions[face_idx[0]];
                    let b = positions[face_idx[k]];
                    let c = positions[face_idx[k + 1]];
                    let n = normalize3(cross3(sub3(b, a), sub3(c, a)));
                    all_tris.push(PreviewTriangle {
                        a,
                        b,
                        c,
                        normal: n,
                        color: [145, 175, 220],
                    });
                    current_tris += 1;
                }
            }
            _ => {}
        }
    }

    if current_tris > 0 || meshes.is_empty() {
        meshes.push(ModelMeshInfo {
            name: current_name,
            vertex_count: positions.len(),
            triangle_count: current_tris,
            material_name: current_mat,
        });
    }

    let total_triangles = all_tris.len();
    if !bbox_min[0].is_finite() {
        bbox_min = [-1.0, -1.0, -1.0];
        bbox_max = [1.0, 1.0, 1.0];
    }

    let materials = material_names
        .into_iter()
        .map(|name| ModelMaterialInfo {
            name,
            base_color: [0.65, 0.72, 0.85, 1.0],
            metallic: 0.0,
            roughness: 0.8,
            has_base_color_tex: false,
            has_normal_tex: false,
        })
        .collect();

    Ok(ModelSummary {
        format: "OBJ".to_string(),
        file_size_bytes,
        total_vertices: positions.len(),
        total_triangles,
        bbox_min,
        bbox_max,
        meshes,
        materials,
        animations: Vec::new(),
        markers: Vec::new(),
        preview_tris: decimate_preview_tris(all_tris, 4000),
    })
}

fn decimate_preview_tris(tris: Vec<PreviewTriangle>, max_tris: usize) -> Vec<PreviewTriangle> {
    if tris.len() <= max_tris {
        return tris;
    }
    let step = (tris.len() / max_tris).max(1);
    tris.into_iter().step_by(step).take(max_tris).collect()
}

fn expand_bbox(min: &mut [f32; 3], max: &mut [f32; 3], p: [f32; 3]) {
    for i in 0..3 {
        if p[i] < min[i] {
            min[i] = p[i];
        }
        if p[i] > max[i] {
            max[i] = p[i];
        }
    }
}

fn sub3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross3(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len > 1e-6 {
        [v[0] / len, v[1] / len, v[2] / len]
    } else {
        [0.0, 1.0, 0.0]
    }
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    fn val(b: u8) -> Option<u8> {
        match b {
            b'A'..=b'Z' => Some(b - b'A'),
            b'a'..=b'z' => Some(b - b'a' + 26),
            b'0'..=b'9' => Some(b - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        }
    }
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    let mut out = Vec::with_capacity((clean.len() * 3) / 4);
    for chunk in clean.chunks(4) {
        if chunk.len() < 2 {
            break;
        }
        let a = val(chunk[0])?;
        let b = val(chunk[1])?;
        out.push((a << 2) | (b >> 4));
        if chunk.len() > 2 && chunk[2] != b'=' {
            let c = val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if chunk.len() > 3 && chunk[3] != b'=' {
                let d = val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_obj_summary() {
        let tmp = std::env::temp_dir().join(format!("divyr_obj_test_{}.obj", std::process::id()));
        let obj = "\
# Simple quad split into 2 tris
o TestQuad
usemtl Stone
v 0.0 0.0 0.0
v 2.0 0.0 0.0
v 2.0 3.0 0.0
v 0.0 3.0 0.0
f 1 2 3 4
";
        std::fs::write(&tmp, obj).unwrap();
        let sum = load_model_summary(&tmp).expect("OBJ should parse");
        assert_eq!(sum.format, "OBJ");
        assert_eq!(sum.total_vertices, 4);
        assert_eq!(sum.total_triangles, 2);
        assert_eq!(sum.meshes.len(), 1);
        assert_eq!(sum.meshes[0].name, "TestQuad");
        assert_eq!(sum.materials.len(), 1);
        assert_eq!(sum.materials[0].name, "Stone");
        assert!((sum.bbox_max[0] - 2.0).abs() < 1e-5);
        assert!((sum.bbox_max[1] - 3.0).abs() < 1e-5);
        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn test_parse_glb_summary_and_markers() {
        let tmp = std::env::temp_dir().join(format!("divyr_glb_test_{}.glb", std::process::id()));

        // Minimal binary buffer: 3 float32 vertices (36 bytes)
        let mut bin = Vec::new();
        for f in [
            0.0_f32, 0.0, 0.0,
            1.0_f32, 0.0, 0.0,
            0.0_f32, 2.0, 0.0,
        ] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        while bin.len() % 4 != 0 {
            bin.push(0);
        }

        let json_val = serde_json::json!({
            "asset": { "version": "2.0" },
            "buffers": [{ "byteLength": bin.len() }],
            "bufferViews": [{ "buffer": 0, "byteOffset": 0, "byteLength": bin.len() }],
            "accessors": [{
                "bufferView": 0,
                "componentType": 5126,
                "count": 3,
                "type": "VEC3",
                "min": [0.0, 0.0, 0.0],
                "max": [1.0, 2.0, 0.0]
            }],
            "meshes": [{
                "name": "FloorMesh",
                "primitives": [{ "attributes": { "POSITION": 0 } }]
            }],
            "nodes": [
                { "name": "FloorNode", "mesh": 0 },
                { "name": "spawn_player", "translation": [1.0, 0.5, -2.0], "extras": { "hp": 100 } },
                { "name": "collider_floor_0", "translation": [0.0, -0.5, 0.0], "scale": [10.0, 1.0, 4.0] }
            ]
        });
        let mut json_bytes = serde_json::to_vec(&json_val).unwrap();
        while json_bytes.len() % 4 != 0 {
            json_bytes.push(b' ');
        }

        let total_len = 12 + 8 + json_bytes.len() + 8 + bin.len();
        let mut glb = Vec::with_capacity(total_len);
        glb.extend_from_slice(b"glTF");
        glb.extend_from_slice(&2u32.to_le_bytes());
        glb.extend_from_slice(&(total_len as u32).to_le_bytes());
        // JSON chunk
        glb.extend_from_slice(&(json_bytes.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x4E4F534Au32.to_le_bytes());
        glb.extend_from_slice(&json_bytes);
        // BIN chunk
        glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
        glb.extend_from_slice(&0x004E4942u32.to_le_bytes());
        glb.extend_from_slice(&bin);

        std::fs::write(&tmp, &glb).unwrap();

        let sum = load_model_summary(&tmp).expect("GLB should parse");
        assert_eq!(sum.format, "GLB");
        assert_eq!(sum.total_vertices, 3);
        assert_eq!(sum.total_triangles, 1);
        assert_eq!(sum.meshes.len(), 1);
        assert_eq!(sum.meshes[0].name, "FloorMesh");
        assert_eq!(sum.markers.len(), 3);
        let spawn = sum.markers.iter().find(|m| m.name == "spawn_player").unwrap();
        assert_eq!(spawn.kind, "spawn");
        assert!((spawn.position[2] - (-2.0)).abs() < 1e-5);
        assert!(spawn.extras.as_deref().unwrap().contains("100"));

        let snippet = sum.python_spawn_snippet("assets/models/level.glb");
        assert!(snippet.contains("spawn_from_glb"));
        assert!(snippet.contains("\"spawn_player\""));
        assert!(snippet.contains("\"collider_floor\""));

        let _ = std::fs::remove_file(&tmp);
    }

    #[test]
    fn test_parse_example_demo_glbs_when_present() {
        let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
        let root = manifest_dir.parent().unwrap();
        for (rel, min_markers) in [
            ("examples/platformer_25d_demo/assets/models/level1.glb", 10usize),
            ("examples/dungeon_3d_demo/assets/models/dungeon.glb", 10usize),
        ] {
            let p = root.join(rel);
            if p.is_file() {
                let sum = load_model_summary(&p).expect("example GLB should parse");
                assert_eq!(sum.format, "GLB");
                assert!(sum.total_vertices > 0);
                assert!(sum.total_triangles > 0);
                assert!(
                    sum.markers.len() >= min_markers,
                    "{rel} expected >= {min_markers} markers, got {}",
                    sum.markers.len()
                );
            }
        }
    }
}
