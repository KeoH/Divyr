use std::collections::HashMap;
use std::path::{Path, PathBuf};

use egui::{Color32, ScrollArea, Stroke, Ui};
use glam::{EulerRot, Mat4, Quat, Vec3};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::editors::model_preview::{load_model_summary, ModelSummary};
use crate::editors::viewport_3d::{
    push_solid_box, push_upright_quad, push_wire_box, push_wire_diamond, Viewport3D,
    ViewportCameraState, ViewportLine, ViewportMarker, ViewportSceneData, ViewportTriangle,
};
use crate::theme;

pub const POST_EFFECT_PRESETS: &[&str] = &[
    "bloom",
    "crt",
    "vignette",
    "chromatic_aberration",
    "cel_shading",
    "dof",
];

fn default_version() -> String {
    "1.0".to_string()
}

fn default_mode() -> String {
    "3d".to_string()
}

fn default_true() -> bool {
    true
}

fn default_fov() -> f32 {
    55.0
}

fn default_near() -> f32 {
    0.1
}

fn default_far() -> f32 {
    200.0
}

fn default_projection() -> String {
    "perspective".to_string()
}

fn default_cam_pos() -> [f32; 3] {
    [0.0, 4.0, 10.0]
}

fn default_cam_up() -> [f32; 3] {
    [0.0, 1.0, 0.0]
}

fn default_scale_one() -> [f32; 3] {
    [1.0, 1.0, 1.0]
}

fn default_rgba_white() -> [u8; 4] {
    [255, 255, 255, 255]
}

fn default_rgb_white() -> [u8; 3] {
    [255, 248, 235]
}

fn default_sky_top() -> [u8; 3] {
    [24, 34, 64]
}

fn default_sky_bottom() -> [u8; 3] {
    [92, 148, 212]
}

fn default_fog_color() -> [u8; 3] {
    [20, 24, 36]
}

fn default_fog_density() -> f32 {
    0.02
}

fn default_fog_start() -> f32 {
    15.0
}

fn default_fog_end() -> f32 {
    80.0
}

fn default_light_dir() -> [f32; 3] {
    [-0.4, -1.0, -0.3]
}

fn default_intensity() -> f32 {
    1.0
}

fn default_range() -> f32 {
    25.0
}

fn default_collider_kind() -> String {
    "box".to_string()
}

fn default_entity_kind() -> String {
    "model".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SceneCamera {
    #[serde(default = "default_cam_pos")]
    pub position: [f32; 3],
    #[serde(default)]
    pub target: [f32; 3],
    #[serde(default = "default_cam_up")]
    pub up: [f32; 3],
    #[serde(default = "default_fov")]
    pub fov: f32,
    #[serde(default = "default_projection")]
    pub projection: String,
    #[serde(default = "default_near")]
    pub near: f32,
    #[serde(default = "default_far")]
    pub far: f32,
}

impl Default for SceneCamera {
    fn default() -> Self {
        Self {
            position: default_cam_pos(),
            target: [0.0, 0.0, 0.0],
            up: default_cam_up(),
            fov: default_fov(),
            projection: default_projection(),
            near: default_near(),
            far: default_far(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SceneSkybox {
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default = "default_sky_top")]
    pub top_color: [u8; 3],
    #[serde(default = "default_sky_bottom")]
    pub bottom_color: [u8; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub texture_path: Option<String>,
}

impl Default for SceneSkybox {
    fn default() -> Self {
        Self {
            enabled: true,
            top_color: default_sky_top(),
            bottom_color: default_sky_bottom(),
            texture_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SceneFog {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_fog_color")]
    pub color: [u8; 3],
    #[serde(default = "default_fog_density")]
    pub density: f32,
    #[serde(default = "default_fog_start")]
    pub start: f32,
    #[serde(default = "default_fog_end")]
    pub end: f32,
}

impl Default for SceneFog {
    fn default() -> Self {
        Self {
            enabled: false,
            color: default_fog_color(),
            density: default_fog_density(),
            start: default_fog_start(),
            end: default_fog_end(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SceneLight {
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_light_kind")]
    pub kind: String,
    #[serde(default = "default_cam_pos")]
    pub position: [f32; 3],
    #[serde(default = "default_light_dir")]
    pub direction: [f32; 3],
    #[serde(default = "default_rgb_white")]
    pub color: [u8; 3],
    #[serde(default = "default_intensity")]
    pub intensity: f32,
    #[serde(default = "default_range")]
    pub range: f32,
    #[serde(default = "default_true")]
    pub enabled: bool,
    #[serde(default)]
    pub cast_shadows: bool,
    #[serde(default = "default_shadow_bias")]
    pub shadow_bias: f32,
}

fn default_light_kind() -> String {
    "directional".to_string()
}

fn default_shadow_bias() -> f32 {
    0.005
}

impl Default for SceneLight {
    fn default() -> Self {
        Self {
            name: "sun".to_string(),
            kind: default_light_kind(),
            position: [6.0, 10.0, 6.0],
            direction: default_light_dir(),
            color: default_rgb_white(),
            intensity: 1.1,
            range: default_range(),
            enabled: true,
            cast_shadows: false,
            shadow_bias: default_shadow_bias(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SceneCollider {
    #[serde(default = "default_collider_kind")]
    pub kind: String, // "box" | "sphere" | "capsule"
    #[serde(default = "default_scale_one")]
    pub size: [f32; 3],
    #[serde(default = "default_radius")]
    pub radius: f32,
    #[serde(default = "default_height")]
    pub height: f32,
}

fn default_radius() -> f32 {
    0.5
}

fn default_height() -> f32 {
    1.6
}

impl Default for SceneCollider {
    fn default() -> Self {
        Self {
            kind: default_collider_kind(),
            size: default_scale_one(),
            radius: default_radius(),
            height: default_height(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SceneEntity {
    pub name: String,
    #[serde(default = "default_entity_kind")]
    pub kind: String, // "model" | "billboard" | "collider" | "spawn"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process_class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fpg: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sprite_mode: Option<String>,
    #[serde(default)]
    pub blob_shadow: bool,
    #[serde(default)]
    pub position: [f32; 3],
    #[serde(default)]
    pub rotation: [f32; 3],
    #[serde(default = "default_scale_one")]
    pub scale: [f32; 3],
    #[serde(default = "default_rgba_white")]
    pub color: [u8; 4],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub collider: Option<SceneCollider>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extras: Option<Value>,
}

impl SceneEntity {
    pub fn new_model(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: "model".to_string(),
            process_class: None,
            model: Some("assets/models/level.glb".to_string()),
            fpg: None,
            graph: None,
            sprite_mode: None,
            blob_shadow: false,
            position: [0.0, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            color: [140, 170, 220, 255],
            collider: None,
            extras: None,
        }
    }

    pub fn new_billboard(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: "billboard".to_string(),
            process_class: Some("Hero25D".to_string()),
            model: None,
            fpg: Some("assets/sprites.dfpg".to_string()),
            graph: Some("hero_idle".to_string()),
            sprite_mode: Some("quad_upright".to_string()),
            blob_shadow: true,
            position: [0.0, 1.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.4, 1.0],
            color: [255, 255, 255, 255],
            collider: Some(SceneCollider {
                kind: "box".to_string(),
                size: [0.8, 1.4, 0.8],
                radius: 0.4,
                height: 1.4,
            }),
            extras: None,
        }
    }

    pub fn new_collider(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: "collider".to_string(),
            process_class: None,
            model: None,
            fpg: None,
            graph: None,
            sprite_mode: None,
            blob_shadow: false,
            position: [0.0, -0.5, 0.0],
            rotation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            color: [245, 158, 11, 255],
            collider: Some(SceneCollider {
                kind: "box".to_string(),
                size: [8.0, 1.0, 3.0],
                radius: 0.5,
                height: 1.0,
            }),
            extras: None,
        }
    }

    pub fn new_spawn(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: "spawn".to_string(),
            process_class: Some("Player3D".to_string()),
            model: None,
            fpg: None,
            graph: None,
            sprite_mode: None,
            blob_shadow: false,
            position: [0.0, 1.0, 0.0],
            rotation: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            color: [34, 197, 94, 255],
            collider: None,
            extras: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Scene3DData {
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub camera: SceneCamera,
    #[serde(default)]
    pub skybox: SceneSkybox,
    #[serde(default)]
    pub fog: SceneFog,
    #[serde(default)]
    pub post_effects: Vec<String>,
    #[serde(default)]
    pub lights: Vec<SceneLight>,
    #[serde(default)]
    pub entities: Vec<SceneEntity>,
}

impl Default for Scene3DData {
    fn default() -> Self {
        Self {
            version: default_version(),
            mode: default_mode(),
            camera: SceneCamera::default(),
            skybox: SceneSkybox::default(),
            fog: SceneFog::default(),
            post_effects: vec!["vignette".to_string()],
            lights: vec![SceneLight::default()],
            entities: vec![
                SceneEntity::new_collider("floor_ground"),
                SceneEntity::new_spawn("spawn_player"),
            ],
        }
    }
}

impl Scene3DData {
    pub fn from_json_str(s: &str) -> Result<Self, String> {
        serde_json::from_str(s).map_err(|e| format!("Invalid *.scene.json: {e}"))
    }

    pub fn to_json_string(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("Serialize scene JSON failed: {e}"))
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SceneSelection {
    SceneSettings,
    Light(usize),
    Entity(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SceneViewMode {
    Visual,
    SplitJson,
    Json,
}

impl SceneViewMode {
    fn label(self) -> &'static str {
        match self {
            Self::Visual => "Visual 3D",
            Self::SplitJson => "Split JSON",
            Self::Json => "JSON",
        }
    }
}

pub struct Scene3DEditor {
    pub path: PathBuf,
    pub project_root: Option<PathBuf>,
    pub data: Scene3DData,
    pub dirty: bool,
    pub status_msg: String,

    selection: SceneSelection,
    view_mode: SceneViewMode,
    left_width: f32,
    right_width: f32,
    viewport: Viewport3D,
    cam_state: ViewportCameraState,
    show_colliders: bool,
    show_lights: bool,
    model_cache: HashMap<String, Option<ModelSummary>>,
    json_buf: String,
    json_error: String,
    extras_draft: String,
    extras_draft_entity: Option<usize>,
}

impl Scene3DEditor {
    pub fn open(path: PathBuf, project_root: Option<PathBuf>, use_gl: bool) -> Result<Self, String> {
        let data = Scene3DData::load(&path)?;
        let json_buf = data.to_json_string().unwrap_or_default();
        let is_25d = data.mode.eq_ignore_ascii_case("2.5d");
        let mut cam_state = ViewportCameraState::default();
        cam_state.ortho_25d = is_25d;
        let selection = if !data.entities.is_empty() {
            SceneSelection::Entity(0)
        } else {
            SceneSelection::SceneSettings
        };
        Ok(Self {
            path,
            project_root,
            data,
            dirty: false,
            status_msg: String::new(),
            selection,
            view_mode: SceneViewMode::Visual,
            left_width: 235.0,
            right_width: 285.0,
            viewport: Viewport3D::new(use_gl),
            cam_state,
            show_colliders: true,
            show_lights: true,
            model_cache: HashMap::new(),
            json_buf,
            json_error: String::new(),
            extras_draft: String::new(),
            extras_draft_entity: None,
        })
    }

    pub fn save(&mut self) -> Result<(), String> {
        if matches!(self.view_mode, SceneViewMode::Json | SceneViewMode::SplitJson) {
            if let Ok(parsed) = Scene3DData::from_json_str(&self.json_buf) {
                self.data = parsed;
                self.json_error.clear();
            }
        }
        self.data.save(&self.path)?;
        self.json_buf = self.data.to_json_string().unwrap_or_default();
        self.dirty = false;
        self.status_msg = format!("Saved {}", self.path.display());
        Ok(())
    }

    fn sync_json_from_data(&mut self) {
        if let Ok(s) = self.data.to_json_string() {
            self.json_buf = s;
            self.json_error.clear();
        }
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
        self.sync_json_from_data();
    }

    fn ensure_model_loaded(&mut self, rel: &str) {
        if self.model_cache.contains_key(rel) {
            return;
        }
        let candidate = if let Some(root) = &self.project_root {
            let p = root.join(rel);
            if p.is_file() {
                p
            } else {
                PathBuf::from(rel)
            }
        } else {
            PathBuf::from(rel)
        };
        let loaded = if candidate.is_file() {
            load_model_summary(&candidate).ok()
        } else {
            None
        };
        self.model_cache.insert(rel.to_string(), loaded);
    }

    fn build_viewport_scene(&mut self) -> ViewportSceneData {
        // Preload referenced model files
        let model_paths: Vec<String> = self
            .data
            .entities
            .iter()
            .filter_map(|e| e.model.clone())
            .filter(|s| !s.trim().is_empty())
            .collect();
        for p in model_paths {
            self.ensure_model_loaded(&p);
        }

        let mut triangles: Vec<ViewportTriangle> = Vec::new();
        let mut lines: Vec<ViewportLine> = Vec::new();
        let mut markers: Vec<ViewportMarker> = Vec::new();
        let mut min_p = Vec3::splat(f32::INFINITY);
        let mut max_p = Vec3::splat(f32::NEG_INFINITY);

        let mut expand = |v: [f32; 3]| {
            let p = Vec3::from_array(v);
            min_p = min_p.min(p);
            max_p = max_p.max(p);
        };

        for (idx, ent) in self.data.entities.iter().enumerate() {
            let is_sel = self.selection == SceneSelection::Entity(idx);
            let pos = Vec3::from_array(ent.position);
            let rot = Quat::from_euler(
                EulerRot::YXZ,
                ent.rotation[1].to_radians(),
                ent.rotation[0].to_radians(),
                ent.rotation[2].to_radians(),
            );
            let scale = Vec3::new(
                if ent.scale[0].abs() < 1e-4 { 1.0 } else { ent.scale[0] },
                if ent.scale[1].abs() < 1e-4 { 1.0 } else { ent.scale[1] },
                if ent.scale[2].abs() < 1e-4 { 1.0 } else { ent.scale[2] },
            );
            let mat = Mat4::from_scale_rotation_translation(scale, rot, pos);
            let tint = [
                ent.color[0] as f32 / 255.0,
                ent.color[1] as f32 / 255.0,
                ent.color[2] as f32 / 255.0,
            ];

            expand(ent.position);

            match ent.kind.as_str() {
                "model" => {
                    let loaded_tris = ent
                        .model
                        .as_deref()
                        .and_then(|m| self.model_cache.get(m))
                        .and_then(|opt| opt.as_ref());
                    if let Some(summary) = loaded_tris {
                        for t in &summary.preview_tris {
                            let a = mat.transform_point3(Vec3::from_array(t.a)).to_array();
                            let b = mat.transform_point3(Vec3::from_array(t.b)).to_array();
                            let c = mat.transform_point3(Vec3::from_array(t.c)).to_array();
                            let n = mat
                                .transform_vector3(Vec3::from_array(t.normal))
                                .normalize_or_zero()
                                .to_array();
                            expand(a);
                            expand(b);
                            expand(c);
                            triangles.push(ViewportTriangle {
                                a,
                                b,
                                c,
                                normal: n,
                                color: [
                                    (t.color[0] as f32 / 255.0) * tint[0],
                                    (t.color[1] as f32 / 255.0) * tint[1],
                                    (t.color[2] as f32 / 255.0) * tint[2],
                                ],
                            });
                        }
                        let ext = summary.bbox_extent();
                        if is_sel {
                            let c_world = mat
                                .transform_point3(Vec3::from_array(summary.bbox_center()))
                                .to_array();
                            push_wire_box(
                                &mut lines,
                                c_world,
                                [ext[0] * scale.x, ext[1] * scale.y, ext[2] * scale.z],
                                [0.22, 0.74, 0.97],
                            );
                        }
                    } else {
                        push_solid_box(&mut triangles, mat, [1.2, 1.2, 1.2], tint);
                        if is_sel {
                            push_wire_box(
                                &mut lines,
                                ent.position,
                                [1.3 * scale.x, 1.3 * scale.y, 1.3 * scale.z],
                                [0.22, 0.74, 0.97],
                            );
                        }
                    }
                    markers.push(ViewportMarker {
                        position: ent.position,
                        label: ent.name.clone(),
                        color: if is_sel { theme::INFO } else { Color32::from_rgb(0x2D, 0xD4, 0xBF) },
                        radius: if is_sel { 5.5 } else { 3.5 },
                        show_label: is_sel || self.data.entities.len() <= 14,
                    });
                }
                "billboard" => {
                    push_upright_quad(&mut triangles, ent.position, scale.x.max(0.8), scale.y.max(1.0), tint);
                    if is_sel {
                        push_wire_box(
                            &mut lines,
                            ent.position,
                            [scale.x.max(0.8), scale.y.max(1.0), 0.25],
                            [0.66, 0.33, 0.97],
                        );
                    }
                    markers.push(ViewportMarker {
                        position: [ent.position[0], ent.position[1] + scale.y * 0.55, ent.position[2]],
                        label: ent.name.clone(),
                        color: if is_sel { theme::INFO } else { theme::PURPLE },
                        radius: if is_sel { 5.5 } else { 4.0 },
                        show_label: true,
                    });
                }
                "collider" => {
                    let size = ent
                        .collider
                        .as_ref()
                        .map(|c| c.size)
                        .unwrap_or([scale.x, scale.y, scale.z]);
                    let col = if is_sel { [0.22, 0.74, 0.97] } else { [0.96, 0.62, 0.04] };
                    if self.show_colliders || is_sel {
                        push_wire_box(&mut lines, ent.position, size, col);
                    }
                    expand([
                        ent.position[0] + size[0] * 0.5,
                        ent.position[1] + size[1] * 0.5,
                        ent.position[2] + size[2] * 0.5,
                    ]);
                    expand([
                        ent.position[0] - size[0] * 0.5,
                        ent.position[1] - size[1] * 0.5,
                        ent.position[2] - size[2] * 0.5,
                    ]);
                    markers.push(ViewportMarker {
                        position: ent.position,
                        label: ent.name.clone(),
                        color: if is_sel { theme::INFO } else { theme::WARNING },
                        radius: if is_sel { 5.0 } else { 3.5 },
                        show_label: is_sel || self.data.entities.len() <= 14,
                    });
                }
                _ => {
                    // "spawn" or custom
                    let col = if is_sel { [0.22, 0.74, 0.97] } else { [0.13, 0.77, 0.37] };
                    push_wire_diamond(&mut lines, ent.position, 0.45, col);
                    markers.push(ViewportMarker {
                        position: ent.position,
                        label: ent.name.clone(),
                        color: if is_sel { theme::INFO } else { theme::SUCCESS },
                        radius: if is_sel { 5.5 } else { 4.5 },
                        show_label: true,
                    });
                }
            }

            if self.show_colliders && ent.kind != "collider" {
                if let Some(c) = &ent.collider {
                    let box_sz = match c.kind.as_str() {
                        "sphere" => [c.radius * 2.0, c.radius * 2.0, c.radius * 2.0],
                        "capsule" => [c.radius * 2.0, c.height, c.radius * 2.0],
                        _ => c.size,
                    };
                    push_wire_box(&mut lines, ent.position, box_sz, [0.96, 0.62, 0.04]);
                }
            }
        }

        // Light gizmos
        if self.show_lights {
            for (idx, light) in self.data.lights.iter().enumerate() {
                if !light.enabled {
                    continue;
                }
                let is_sel = self.selection == SceneSelection::Light(idx);
                let lcol = if is_sel {
                    [0.22, 0.74, 0.97]
                } else {
                    [
                        light.color[0] as f32 / 255.0,
                        light.color[1] as f32 / 255.0,
                        light.color[2] as f32 / 255.0,
                    ]
                };
                push_wire_diamond(&mut lines, light.position, 0.55, lcol);
                expand(light.position);
                markers.push(ViewportMarker {
                    position: light.position,
                    label: if light.name.is_empty() {
                        format!("light_{idx}")
                    } else {
                        light.name.clone()
                    },
                    color: Color32::from_rgb(light.color[0], light.color[1], light.color[2]),
                    radius: if is_sel { 5.5 } else { 4.0 },
                    show_label: is_sel || self.data.lights.len() <= 6,
                });
            }
        }

        if !min_p.x.is_finite() {
            min_p = Vec3::new(-4.0, 0.0, -4.0);
            max_p = Vec3::new(4.0, 4.0, 4.0);
        }
        let center = (min_p + max_p) * 0.5;
        let radius = ((max_p - min_p).length() * 0.5).max(3.0);

        ViewportSceneData {
            triangles,
            lines,
            markers,
            center: center.to_array(),
            radius,
            grid_y: min_p.y.min(0.0),
        }
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        // Ctrl+S save shortcut
        let (ctrl, shift) = ui.input(|i| (i.modifiers.ctrl || i.modifiers.mac_cmd, i.modifiers.shift));
        if ctrl && !shift && ui.input(|i| i.key_pressed(egui::Key::S)) {
            if let Err(e) = self.save() {
                self.status_msg = e;
            }
        }

        // Top sub-bar
        egui::Frame::none()
            .fill(theme::BG_ELEVATED)
            .inner_margin(egui::Margin::symmetric(10.0, 5.0))
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let fname = self
                        .path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("scene.json");
                    ui.label(egui::RichText::new(fname).strong().color(theme::TEXT_PRIMARY));
                    theme::badge(
                        ui,
                        &self.data.mode.to_uppercase(),
                        if self.data.mode == "2.5d" {
                            theme::PURPLE
                        } else {
                            Color32::from_rgb(0x2D, 0xD4, 0xBF)
                        },
                    );
                    if self.dirty {
                        theme::badge(ui, "Modified", theme::WARNING);
                    }
                    ui.separator();
                    for mode in [SceneViewMode::Visual, SceneViewMode::SplitJson, SceneViewMode::Json] {
                        if ui
                            .selectable_value(&mut self.view_mode, mode, mode.label())
                            .changed()
                            && mode != SceneViewMode::Visual
                        {
                            self.sync_json_from_data();
                        }
                    }
                    ui.separator();
                    ui.checkbox(&mut self.cam_state.ortho_25d, "2.5D Ortho");
                    ui.checkbox(&mut self.cam_state.solid, "Solid");
                    ui.checkbox(&mut self.cam_state.wireframe, "Wire");
                    ui.checkbox(&mut self.cam_state.show_grid, "Grid");
                    ui.checkbox(&mut self.show_colliders, "Colliders");
                    ui.checkbox(&mut self.show_lights, "Lights");

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if theme::subtle_pill_button(ui, "Save (Ctrl+S)", theme::ACCENT_HOVER)
                            .clicked()
                        {
                            if let Err(e) = self.save() {
                                self.status_msg = e;
                            }
                        }
                        if ui.small_button("Reset View").clicked() {
                            self.cam_state.reset();
                        }
                        if !self.status_msg.is_empty() {
                            ui.label(
                                egui::RichText::new(&self.status_msg)
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                            );
                        }
                    });
                });
            });

        let mut lw = self.left_width;
        let mut rw = self.right_width;

        theme::show_resizable_3pane(
            ui,
            "scene3d_composer",
            &mut lw,
            180.0..=360.0,
            &mut rw,
            230.0..=440.0,
            260.0,
            self,
            |ed, ui| ed.render_left_hierarchy(ui),
            |ed, ui| ed.render_center_canvas(ui),
            |ed, ui| ed.render_right_inspector(ui),
        );

        self.left_width = lw;
        self.right_width = rw;
    }

    fn render_left_hierarchy(&mut self, ui: &mut Ui) {
        ui.label(
            egui::RichText::new("SCENE GRAPH")
                .strong()
                .size(11.5)
                .color(theme::TEXT_SECONDARY),
        );
        ui.add_space(4.0);

        // Add buttons toolbar
        ui.horizontal_wrapped(|ui| {
            if ui.small_button("+ Model").clicked() {
                let n = format!("model_{}", self.data.entities.len());
                self.data.entities.push(SceneEntity::new_model(n));
                self.selection = SceneSelection::Entity(self.data.entities.len() - 1);
                self.mark_dirty();
            }
            if ui.small_button("+ Billboard").clicked() {
                let n = format!("sprite_{}", self.data.entities.len());
                self.data.entities.push(SceneEntity::new_billboard(n));
                self.selection = SceneSelection::Entity(self.data.entities.len() - 1);
                self.mark_dirty();
            }
            if ui.small_button("+ Collider").clicked() {
                let n = format!("collider_{}", self.data.entities.len());
                self.data.entities.push(SceneEntity::new_collider(n));
                self.selection = SceneSelection::Entity(self.data.entities.len() - 1);
                self.mark_dirty();
            }
            if ui.small_button("+ Spawn").clicked() {
                let n = format!("spawn_{}", self.data.entities.len());
                self.data.entities.push(SceneEntity::new_spawn(n));
                self.selection = SceneSelection::Entity(self.data.entities.len() - 1);
                self.mark_dirty();
            }
            if ui.small_button("+ Light").clicked() {
                let mut l = SceneLight::default();
                l.name = format!("light_{}", self.data.lights.len());
                l.kind = "point".to_string();
                self.data.lights.push(l);
                self.selection = SceneSelection::Light(self.data.lights.len() - 1);
                self.mark_dirty();
            }
        });

        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let can_dup_del = matches!(
                self.selection,
                SceneSelection::Entity(_) | SceneSelection::Light(_)
            );
            ui.add_enabled_ui(can_dup_del, |ui| {
                if ui.small_button("Duplicate").clicked() {
                    match self.selection {
                        SceneSelection::Entity(i) if i < self.data.entities.len() => {
                            let mut clone = self.data.entities[i].clone();
                            clone.name.push_str("_copy");
                            clone.position[0] += 1.0;
                            self.data.entities.push(clone);
                            self.selection = SceneSelection::Entity(self.data.entities.len() - 1);
                            self.mark_dirty();
                        }
                        SceneSelection::Light(i) if i < self.data.lights.len() => {
                            let mut clone = self.data.lights[i].clone();
                            clone.name.push_str("_copy");
                            clone.position[0] += 2.0;
                            self.data.lights.push(clone);
                            self.selection = SceneSelection::Light(self.data.lights.len() - 1);
                            self.mark_dirty();
                        }
                        _ => {}
                    }
                }
                if ui
                    .small_button(egui::RichText::new("Delete").color(theme::DANGER))
                    .clicked()
                {
                    match self.selection {
                        SceneSelection::Entity(i) if i < self.data.entities.len() => {
                            self.data.entities.remove(i);
                            self.selection = if self.data.entities.is_empty() {
                                SceneSelection::SceneSettings
                            } else {
                                SceneSelection::Entity(i.min(self.data.entities.len() - 1))
                            };
                            self.extras_draft_entity = None;
                            self.mark_dirty();
                        }
                        SceneSelection::Light(i) if i < self.data.lights.len() => {
                            self.data.lights.remove(i);
                            self.selection = SceneSelection::SceneSettings;
                            self.mark_dirty();
                        }
                        _ => {}
                    }
                }
            });
        });

        ui.separator();

        ScrollArea::vertical()
            .id_salt(format!("scene3d_tree_{}", self.path.display()))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Scene Settings root
                let is_scene = self.selection == SceneSelection::SceneSettings;
                if ui
                    .selectable_label(
                        is_scene,
                        egui::RichText::new("Scene · Camera · Skybox · Fog · FX")
                            .strong()
                            .size(12.0)
                            .color(theme::ACCENT_HOVER),
                    )
                    .clicked()
                {
                    self.selection = SceneSelection::SceneSettings;
                }

                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("Lights ({})", self.data.lights.len()))
                        .size(11.0)
                        .color(theme::TEXT_MUTED),
                );
                for i in 0..self.data.lights.len() {
                    let is_sel = self.selection == SceneSelection::Light(i);
                    let l = &self.data.lights[i];
                    let label = format!(
                        "[LGT] {} ({})",
                        if l.name.is_empty() { "light" } else { &l.name },
                        l.kind
                    );
                    if ui
                        .selectable_label(
                            is_sel,
                            egui::RichText::new(label)
                                .monospace()
                                .size(11.5)
                                .color(if l.enabled { theme::WARNING } else { theme::TEXT_MUTED }),
                        )
                        .clicked()
                    {
                        self.selection = SceneSelection::Light(i);
                    }
                }

                ui.add_space(6.0);
                ui.label(
                    egui::RichText::new(format!("Entities ({})", self.data.entities.len()))
                        .size(11.0)
                        .color(theme::TEXT_MUTED),
                );
                for i in 0..self.data.entities.len() {
                    let is_sel = self.selection == SceneSelection::Entity(i);
                    let e = &self.data.entities[i];
                    let (tag, col) = match e.kind.as_str() {
                        "model" => ("MOD", Color32::from_rgb(0x2D, 0xD4, 0xBF)),
                        "billboard" => ("BB ", theme::PURPLE),
                        "collider" => ("COL", theme::WARNING),
                        "spawn" => ("SPN", theme::SUCCESS),
                        _ => ("ENT", theme::TEXT_SECONDARY),
                    };
                    if ui
                        .selectable_label(
                            is_sel,
                            egui::RichText::new(format!("[{tag}] {}", e.name))
                                .monospace()
                                .size(11.5)
                                .color(if is_sel { theme::TEXT_PRIMARY } else { col }),
                        )
                        .clicked()
                    {
                        self.selection = SceneSelection::Entity(i);
                        self.extras_draft_entity = None;
                    }
                }
            });
    }

    fn render_center_canvas(&mut self, ui: &mut Ui) {
        match self.view_mode {
            SceneViewMode::Visual => {
                let scene_data = self.build_viewport_scene();
                self.viewport.show(ui, &scene_data, &mut self.cam_state);
            }
            SceneViewMode::Json => {
                self.render_json_editor(ui);
            }
            SceneViewMode::SplitJson => {
                let avail_h = ui.available_height().max(260.0);
                let top_h = (avail_h * 0.56).max(160.0);
                ui.allocate_ui(egui::vec2(ui.available_width(), top_h), |ui| {
                    let scene_data = self.build_viewport_scene();
                    self.viewport.show(ui, &scene_data, &mut self.cam_state);
                });
                ui.add_space(6.0);
                self.render_json_editor(ui);
            }
        }
    }

    fn render_json_editor(&mut self, ui: &mut Ui) {
        if !self.json_error.is_empty() {
            ui.colored_label(theme::DANGER, &self.json_error);
        }
        ScrollArea::both()
            .id_salt(format!("scene3d_json_{}", self.path.display()))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let resp = ui.add(
                    egui::TextEdit::multiline(&mut self.json_buf)
                        .font(egui::TextStyle::Monospace)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(16),
                );
                if resp.changed() {
                    self.dirty = true;
                    match Scene3DData::from_json_str(&self.json_buf) {
                        Ok(parsed) => {
                            self.data = parsed;
                            self.json_error.clear();
                        }
                        Err(err) => {
                            self.json_error = err;
                        }
                    }
                }
            });
    }

    fn render_right_inspector(&mut self, ui: &mut Ui) {
        ui.label(
            egui::RichText::new("INSPECTOR")
                .strong()
                .size(11.5)
                .color(theme::TEXT_SECONDARY),
        );
        ui.separator();

        ScrollArea::vertical()
            .id_salt(format!("scene3d_insp_{}", self.path.display()))
            .auto_shrink([false, false])
            .show(ui, |ui| match self.selection {
                SceneSelection::SceneSettings => self.render_scene_settings_inspector(ui),
                SceneSelection::Light(idx) => self.render_light_inspector(ui, idx),
                SceneSelection::Entity(idx) => self.render_entity_inspector(ui, idx),
            });
    }

    fn render_scene_settings_inspector(&mut self, ui: &mut Ui) {
        let mut changed = false;

        theme::card_frame().show(ui, |ui| {
            ui.label(egui::RichText::new("Mode & Camera3D").strong().color(theme::TEXT_PRIMARY));
            ui.add_space(4.0);
            egui::Grid::new("scn_cam_grid")
                .num_columns(2)
                .spacing([8.0, 5.0])
                .show(ui, |ui| {
                    ui.label("Mode:");
                    egui::ComboBox::from_id_salt("scn_mode_cb")
                        .selected_text(&self.data.mode)
                        .show_ui(ui, |ui| {
                            for m in ["2.5d", "3d"] {
                                if ui
                                    .selectable_value(&mut self.data.mode, m.to_string(), m)
                                    .changed()
                                {
                                    self.cam_state.ortho_25d = m == "2.5d";
                                    changed = true;
                                }
                            }
                        });
                    ui.end_row();

                    ui.label("Projection:");
                    egui::ComboBox::from_id_salt("scn_proj_cb")
                        .selected_text(&self.data.camera.projection)
                        .show_ui(ui, |ui| {
                            for p in ["perspective", "orthographic"] {
                                changed |= ui
                                    .selectable_value(
                                        &mut self.data.camera.projection,
                                        p.to_string(),
                                        p,
                                    )
                                    .changed();
                            }
                        });
                    ui.end_row();

                    ui.label("FOV:");
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut self.data.camera.fov)
                                .range(15.0..=120.0)
                                .speed(0.5)
                                .suffix("°"),
                        )
                        .changed();
                    ui.end_row();

                    ui.label("Position:");
                    changed |= vec3_drag(ui, &mut self.data.camera.position, 0.1);
                    ui.end_row();

                    ui.label("Target:");
                    changed |= vec3_drag(ui, &mut self.data.camera.target, 0.1);
                    ui.end_row();

                    ui.label("Near / Far:");
                    ui.horizontal(|ui| {
                        changed |= ui
                            .add(egui::DragValue::new(&mut self.data.camera.near).range(0.01..=10.0).speed(0.01))
                            .changed();
                        changed |= ui
                            .add(egui::DragValue::new(&mut self.data.camera.far).range(10.0..=5000.0).speed(2.0))
                            .changed();
                    });
                    ui.end_row();
                });
        });

        ui.add_space(6.0);

        // Skybox & Fog
        theme::card_frame().show(ui, |ui| {
            ui.label(egui::RichText::new("Skybox & Fog").strong().color(theme::TEXT_PRIMARY));
            ui.add_space(4.0);
            changed |= ui.checkbox(&mut self.data.skybox.enabled, "Enable Skybox").changed();
            if self.data.skybox.enabled {
                ui.horizontal(|ui| {
                    ui.label("Top:");
                    changed |= ui.color_edit_button_srgb(&mut self.data.skybox.top_color).changed();
                    ui.label("Bottom:");
                    changed |= ui.color_edit_button_srgb(&mut self.data.skybox.bottom_color).changed();
                });
            }
            ui.separator();
            changed |= ui.checkbox(&mut self.data.fog.enabled, "Enable Fog").changed();
            if self.data.fog.enabled {
                ui.horizontal(|ui| {
                    ui.label("Color:");
                    changed |= ui.color_edit_button_srgb(&mut self.data.fog.color).changed();
                    ui.label("Density:");
                    changed |= ui
                        .add(egui::DragValue::new(&mut self.data.fog.density).range(0.0..=1.0).speed(0.002))
                        .changed();
                });
            }
        });

        ui.add_space(6.0);

        // Post-FX Presets
        theme::card_frame().show(ui, |ui| {
            ui.label(egui::RichText::new("Post-Processing Presets").strong().color(theme::TEXT_PRIMARY));
            ui.add_space(4.0);
            for &preset in POST_EFFECT_PRESETS {
                let mut active = self.data.post_effects.iter().any(|e| e == preset);
                if ui.checkbox(&mut active, preset).changed() {
                    if active {
                        self.data.post_effects.push(preset.to_string());
                    } else {
                        self.data.post_effects.retain(|e| e != preset);
                    }
                    changed = true;
                }
            }
        });

        if changed {
            self.mark_dirty();
        }
    }

    fn render_light_inspector(&mut self, ui: &mut Ui, idx: usize) {
        if idx >= self.data.lights.len() {
            return;
        }
        let mut changed = false;
        theme::card_frame().show(ui, |ui| {
            let light = &mut self.data.lights[idx];
            ui.label(egui::RichText::new("Light3D Properties").strong().color(theme::TEXT_PRIMARY));
            ui.add_space(4.0);
            egui::Grid::new("scn_light_grid")
                .num_columns(2)
                .spacing([8.0, 5.0])
                .show(ui, |ui| {
                    ui.label("Name:");
                    changed |= ui.text_edit_singleline(&mut light.name).changed();
                    ui.end_row();

                    ui.label("Kind:");
                    egui::ComboBox::from_id_salt("scn_lgt_kind")
                        .selected_text(&light.kind)
                        .show_ui(ui, |ui| {
                            for k in ["directional", "point", "ambient", "spot"] {
                                changed |= ui
                                    .selectable_value(&mut light.kind, k.to_string(), k)
                                    .changed();
                            }
                        });
                    ui.end_row();

                    ui.label("Enabled:");
                    changed |= ui.checkbox(&mut light.enabled, "").changed();
                    ui.end_row();

                    ui.label("Position:");
                    changed |= vec3_drag(ui, &mut light.position, 0.1);
                    ui.end_row();

                    ui.label("Direction:");
                    changed |= vec3_drag(ui, &mut light.direction, 0.05);
                    ui.end_row();

                    ui.label("Color:");
                    changed |= ui.color_edit_button_srgb(&mut light.color).changed();
                    ui.end_row();

                    ui.label("Intensity:");
                    changed |= ui
                        .add(egui::DragValue::new(&mut light.intensity).range(0.0..=10.0).speed(0.05))
                        .changed();
                    ui.end_row();

                    ui.label("Range:");
                    changed |= ui
                        .add(egui::DragValue::new(&mut light.range).range(0.5..=500.0).speed(0.5))
                        .changed();
                    ui.end_row();

                    ui.label("Cast Shadows:");
                    changed |= ui.checkbox(&mut light.cast_shadows, "").changed();
                    ui.end_row();

                    if light.cast_shadows {
                        ui.label("Shadow Bias:");
                        changed |= ui
                            .add(
                                egui::DragValue::new(&mut light.shadow_bias)
                                    .range(0.0001..=0.05)
                                    .speed(0.0005),
                            )
                            .changed();
                        ui.end_row();
                    }
                });
        });

        if changed {
            self.mark_dirty();
        }
    }

    fn render_entity_inspector(&mut self, ui: &mut Ui, idx: usize) {
        if idx >= self.data.entities.len() {
            return;
        }
        let mut changed = false;

        if self.extras_draft_entity != Some(idx) {
            self.extras_draft_entity = Some(idx);
            self.extras_draft = self.data.entities[idx]
                .extras
                .as_ref()
                .and_then(|v| serde_json::to_string(v).ok())
                .unwrap_or_default();
        }

        theme::card_frame().show(ui, |ui| {
            let ent = &mut self.data.entities[idx];
            ui.label(egui::RichText::new("Entity Properties").strong().color(theme::TEXT_PRIMARY));
            ui.add_space(4.0);

            egui::Grid::new("scn_ent_grid")
                .num_columns(2)
                .spacing([8.0, 5.0])
                .show(ui, |ui| {
                    ui.label("Name:");
                    changed |= ui.text_edit_singleline(&mut ent.name).changed();
                    ui.end_row();

                    ui.label("Kind:");
                    egui::ComboBox::from_id_salt("scn_ent_kind")
                        .selected_text(&ent.kind)
                        .show_ui(ui, |ui| {
                            for k in ["model", "billboard", "collider", "spawn"] {
                                changed |= ui
                                    .selectable_value(&mut ent.kind, k.to_string(), k)
                                    .changed();
                            }
                        });
                    ui.end_row();

                    ui.label("Process Class:");
                    let mut cls = ent.process_class.clone().unwrap_or_default();
                    if ui.text_edit_singleline(&mut cls).changed() {
                        ent.process_class = if cls.trim().is_empty() { None } else { Some(cls) };
                        changed = true;
                    }
                    ui.end_row();

                    ui.label("Position:");
                    changed |= vec3_drag(ui, &mut ent.position, 0.1);
                    ui.end_row();

                    ui.label("Rotation:");
                    changed |= vec3_drag(ui, &mut ent.rotation, 1.0);
                    ui.end_row();

                    ui.label("Scale:");
                    changed |= vec3_drag(ui, &mut ent.scale, 0.05);
                    ui.end_row();

                    ui.label("Color:");
                    changed |= ui
                        .color_edit_button_srgba_unmultiplied(&mut ent.color)
                        .changed();
                    ui.end_row();
                });

            if ent.kind == "model" || ent.model.is_some() {
                ui.separator();
                ui.label(egui::RichText::new("3D Model").strong().size(11.5).color(theme::TEXT_SECONDARY));
                let mut m = ent.model.clone().unwrap_or_default();
                if ui.text_edit_singleline(&mut m).changed() {
                    ent.model = if m.trim().is_empty() { None } else { Some(m) };
                    changed = true;
                }
            }

            if ent.kind == "billboard" || ent.sprite_mode.is_some() {
                ui.separator();
                ui.label(egui::RichText::new("2.5D Sprite Billboard").strong().size(11.5).color(theme::TEXT_SECONDARY));
                egui::Grid::new("scn_bb_grid")
                    .num_columns(2)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("FPG:");
                        let mut fpg = ent.fpg.clone().unwrap_or_default();
                        if ui.text_edit_singleline(&mut fpg).changed() {
                            ent.fpg = if fpg.trim().is_empty() { None } else { Some(fpg) };
                            changed = true;
                        }
                        ui.end_row();

                        ui.label("Graph:");
                        let mut g = ent.graph.clone().unwrap_or_default();
                        if ui.text_edit_singleline(&mut g).changed() {
                            ent.graph = if g.trim().is_empty() { None } else { Some(g) };
                            changed = true;
                        }
                        ui.end_row();

                        ui.label("Sprite Mode:");
                        let mut sm = ent
                            .sprite_mode
                            .clone()
                            .unwrap_or_else(|| "quad_upright".to_string());
                        egui::ComboBox::from_id_salt("scn_sm_cb")
                            .selected_text(&sm)
                            .show_ui(ui, |ui| {
                                for m in ["quad_upright", "billboard", "cylindrical"] {
                                    if ui.selectable_value(&mut sm, m.to_string(), m).changed() {
                                        ent.sprite_mode = Some(sm.clone());
                                        changed = true;
                                    }
                                }
                            });
                        ui.end_row();

                        ui.label("Blob Shadow:");
                        changed |= ui.checkbox(&mut ent.blob_shadow, "Cast ground shadow").changed();
                        ui.end_row();
                    });
            }

            // Collider section
            ui.separator();
            let mut has_coll = ent.collider.is_some();
            if ui.checkbox(&mut has_coll, "Collider3D").changed() {
                ent.collider = if has_coll {
                    Some(SceneCollider::default())
                } else {
                    None
                };
                changed = true;
            }
            if let Some(coll) = ent.collider.as_mut() {
                egui::Grid::new("scn_coll_grid")
                    .num_columns(2)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("Shape:");
                        egui::ComboBox::from_id_salt("scn_coll_kind")
                            .selected_text(&coll.kind)
                            .show_ui(ui, |ui| {
                                for k in ["box", "sphere", "capsule"] {
                                    changed |= ui
                                        .selectable_value(&mut coll.kind, k.to_string(), k)
                                        .changed();
                                }
                            });
                        ui.end_row();

                        if coll.kind == "box" {
                            ui.label("Size:");
                            changed |= vec3_drag(ui, &mut coll.size, 0.1);
                            ui.end_row();
                        } else {
                            ui.label("Radius:");
                            changed |= ui
                                .add(egui::DragValue::new(&mut coll.radius).range(0.05..=50.0).speed(0.05))
                                .changed();
                            ui.end_row();
                            if coll.kind == "capsule" {
                                ui.label("Height:");
                                changed |= ui
                                    .add(egui::DragValue::new(&mut coll.height).range(0.1..=50.0).speed(0.05))
                                    .changed();
                                ui.end_row();
                            }
                        }
                    });
            }

            // Extras JSON
            ui.separator();
            ui.label(egui::RichText::new("Extras (JSON)").size(11.0).color(theme::TEXT_MUTED));
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.extras_draft)
                        .hint_text("{\"hp\": 100}")
                        .desired_width(f32::INFINITY),
                )
                .changed()
            {
                let trimmed = self.extras_draft.trim();
                if trimmed.is_empty() {
                    ent.extras = None;
                    changed = true;
                } else if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
                    ent.extras = Some(v);
                    changed = true;
                }
            }
        });

        if changed {
            self.mark_dirty();
        }
    }
}

fn vec3_drag(ui: &mut Ui, v: &mut [f32; 3], speed: f32) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 3.0;
        changed |= ui.add(egui::DragValue::new(&mut v[0]).speed(speed).prefix("X:")).changed();
        changed |= ui.add(egui::DragValue::new(&mut v[1]).speed(speed).prefix("Y:")).changed();
        changed |= ui.add(egui::DragValue::new(&mut v[2]).speed(speed).prefix("Z:")).changed();
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_scene_3d_json_roundtrip_full_schema() {
        let raw = r#"{
            "version": "1.0",
            "mode": "2.5d",
            "camera": {
                "position": [0.0, 3.5, 11.0],
                "target": [0.0, 1.0, 0.0],
                "up": [0.0, 1.0, 0.0],
                "fov": 52.0,
                "projection": "perspective",
                "near": 0.1,
                "far": 150.0
            },
            "skybox": {
                "enabled": true,
                "top_color": [24, 34, 64],
                "bottom_color": [92, 148, 212]
            },
            "fog": {
                "enabled": true,
                "color": [20, 24, 36],
                "density": 0.015,
                "start": 15.0,
                "end": 90.0
            },
            "post_effects": ["bloom", "vignette"],
            "lights": [
                {
                    "name": "sun",
                    "kind": "directional",
                    "position": [6.0, 12.0, 8.0],
                    "direction": [-0.3, -1.0, -0.4],
                    "color": [255, 248, 235],
                    "intensity": 1.2,
                    "range": 40.0,
                    "enabled": true
                }
            ],
            "entities": [
                {
                    "name": "level_mesh",
                    "kind": "model",
                    "model": "assets/models/level1.glb",
                    "position": [0.0, 0.0, 0.0],
                    "rotation": [0.0, 0.0, 0.0],
                    "scale": [1.0, 1.0, 1.0],
                    "color": [255, 255, 255, 255]
                },
                {
                    "name": "hero",
                    "kind": "billboard",
                    "process_class": "Hero25D",
                    "fpg": "assets/sprites.dfpg",
                    "graph": "hero_idle",
                    "sprite_mode": "quad_upright",
                    "blob_shadow": true,
                    "position": [1.0, 1.2, 0.0],
                    "rotation": [0.0, 0.0, 0.0],
                    "scale": [1.0, 1.5, 1.0],
                    "color": [255, 255, 255, 255],
                    "collider": { "kind": "box", "size": [0.8, 1.4, 0.8], "radius": 0.4, "height": 1.4 },
                    "extras": { "lives": 3 }
                }
            ]
        }"#;

        let parsed = Scene3DData::from_json_str(raw).expect("valid *.scene.json");
        assert_eq!(parsed.mode, "2.5d");
        assert_eq!(parsed.post_effects, vec!["bloom", "vignette"]);
        assert_eq!(parsed.lights.len(), 1);
        assert_eq!(parsed.entities.len(), 2);
        assert_eq!(parsed.entities[1].sprite_mode.as_deref(), Some("quad_upright"));
        assert!(parsed.entities[1].blob_shadow);
        assert_eq!(parsed.entities[1].collider.as_ref().unwrap().kind, "box");

        let ser = parsed.to_json_string().expect("serialize");
        let reparsed = Scene3DData::from_json_str(&ser).expect("reparse");
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn test_scene_3d_editor_open_and_save_disk_roundtrip() {
        let tmp = std::env::temp_dir().join(format!("divyr_scn3d_test_{}.scene.json", std::process::id()));
        let starter = Scene3DData::default();
        starter.save(&tmp).unwrap();

        let mut ed = Scene3DEditor::open(tmp.clone(), None, false).expect("open scene");
        assert_eq!(ed.data.entities.len(), 2);
        ed.data.entities.push(SceneEntity::new_billboard("npc_1"));
        ed.mark_dirty();
        assert!(ed.dirty);
        ed.save().expect("save scene");
        assert!(!ed.dirty);

        let reloaded = Scene3DData::load(&tmp).expect("reload scene");
        assert_eq!(reloaded.entities.len(), 3);
        assert_eq!(reloaded.entities[2].name, "npc_1");

        let _ = std::fs::remove_file(&tmp);
    }
}
