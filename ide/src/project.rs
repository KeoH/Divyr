use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectManifest {
    pub project: ProjectConfig,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub render3d: Option<Render3DConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Render3DConfig {
    #[serde(default = "default_fov")]
    pub fov: f32,
    #[serde(default = "default_near")]
    pub near: f32,
    #[serde(default = "default_far")]
    pub far: f32,
    #[serde(default = "default_msaa")]
    pub msaa: bool,
    #[serde(default = "default_vsync")]
    pub vsync: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ambient_color: Option<[u8; 3]>,
}

fn default_fov() -> f32 {
    60.0
}

fn default_near() -> f32 {
    0.1
}

fn default_far() -> f32 {
    1000.0
}

fn default_msaa() -> bool {
    true
}

fn default_vsync() -> bool {
    true
}

impl Default for Render3DConfig {
    fn default() -> Self {
        Self {
            fov: default_fov(),
            near: default_near(),
            far: default_far(),
            msaa: default_msaa(),
            vsync: default_vsync(),
            ambient_color: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectConfig {
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default = "default_divyr_version")]
    pub divyr_version: String,
    #[serde(default = "default_resolution")]
    pub resolution: [u32; 2],
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default = "default_entry_point")]
    pub entry_point: String,
    #[serde(default)]
    pub window_title: Option<String>,
    #[serde(default = "default_scale")]
    pub scale: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backend: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<String>,
}

impl ProjectConfig {
    pub fn effective_mode(&self) -> &str {
        self.mode.as_deref().unwrap_or("2d")
    }
}

fn default_version() -> String {
    "0.1.0".to_string()
}

fn default_divyr_version() -> String {
    ">=0.1.0".to_string()
}

fn default_resolution() -> [u32; 2] {
    [320, 240]
}

fn default_fps() -> u32 {
    60
}

fn default_entry_point() -> String {
    "main.py".to_string()
}

fn default_scale() -> u32 {
    2
}

impl ProjectManifest {
    pub fn new(name: impl Into<String>) -> Self {
        let name = name.into();
        Self {
            project: ProjectConfig {
                window_title: Some(name.clone()),
                name,
                version: default_version(),
                divyr_version: ">=0.5.0".to_string(),
                resolution: default_resolution(),
                fps: default_fps(),
                entry_point: default_entry_point(),
                scale: default_scale(),
                mode: None,
                backend: None,
                dependencies: Vec::new(),
            },
            render3d: None,
        }
    }

    pub fn from_toml_str(s: &str) -> Result<Self, String> {
        toml::from_str(s).map_err(|e| format!("Invalid divyr.toml: {e}"))
    }

    pub fn to_toml_string(&self) -> Result<String, String> {
        toml::to_string_pretty(self).map_err(|e| format!("Failed to serialize divyr.toml: {e}"))
    }

    pub fn load(project_dir: &Path) -> Result<Self, String> {
        let path = project_dir.join("divyr.toml");
        let raw = std::fs::read_to_string(&path)
            .map_err(|e| format!("Could not read {}: {e}", path.display()))?;
        Self::from_toml_str(&raw)
    }

    pub fn save(&self, project_dir: &Path) -> Result<(), String> {
        let path = project_dir.join("divyr.toml");
        let content = self.to_toml_string()?;
        std::fs::write(&path, content)
            .map_err(|e| format!("Could not write {}: {e}", path.display()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProjectTemplate {
    Blank,
    ShmupStarter,
    PlatformerStarter,
    Platformer25DStarter,
    Starter3D,
}

impl ProjectTemplate {
    pub fn label(&self) -> &'static str {
        match self {
            ProjectTemplate::Blank => "Blank Project (2D)",
            ProjectTemplate::ShmupStarter => "Vertical Shoot'em Up (2D)",
            ProjectTemplate::PlatformerStarter => "2D Platformer",
            ProjectTemplate::Platformer25DStarter => "2.5D Platformer (3D Level + 2D Sprites)",
            ProjectTemplate::Starter3D => "3D Action / Scene Starter",
        }
    }
}

pub fn create_project_from_template(
    parent_dir: &Path,
    name: &str,
    template: ProjectTemplate,
) -> Result<PathBuf, String> {
    let sanitized = name.trim();
    if sanitized.is_empty() {
        return Err("Project name cannot be empty".into());
    }
    let project_dir = parent_dir.join(sanitized);
    std::fs::create_dir_all(project_dir.join("assets"))
        .map_err(|e| format!("Failed to create project directory: {e}"))?;

    let mut manifest = ProjectManifest::new(sanitized);
    match template {
        ProjectTemplate::Blank => {}
        ProjectTemplate::ShmupStarter => {
            manifest.project.resolution = [320, 240];
            manifest.project.scale = 3;
        }
        ProjectTemplate::PlatformerStarter => {
            manifest.project.resolution = [320, 180];
            manifest.project.scale = 3;
        }
        ProjectTemplate::Platformer25DStarter => {
            manifest.project.resolution = [1280, 720];
            manifest.project.scale = 1;
            manifest.project.mode = Some("2.5d".to_string());
            manifest.render3d = Some(Render3DConfig::default());
            for sub in ["assets/models", "assets/shaders", "scenes"] {
                std::fs::create_dir_all(project_dir.join(sub))
                    .map_err(|e| format!("Failed to create {sub}: {e}"))?;
            }
        }
        ProjectTemplate::Starter3D => {
            manifest.project.resolution = [1280, 720];
            manifest.project.scale = 1;
            manifest.project.mode = Some("3d".to_string());
            manifest.render3d = Some(Render3DConfig::default());
            for sub in ["assets/models", "assets/shaders", "scenes"] {
                std::fs::create_dir_all(project_dir.join(sub))
                    .map_err(|e| format!("Failed to create {sub}: {e}"))?;
            }
        }
    }
    manifest.save(&project_dir)?;

    let main_py = match template {
        ProjectTemplate::Blank => format!(
            "import divyr\n\n\nclass Main(divyr.Process):\n    def main(self):\n        divyr.write(160, 120, \"Hello from {sanitized}!\", align=\"center\")\n        while True:\n            yield divyr.frame()\n\n\nif __name__ == \"__main__\":\n    divyr.run(Main)\n"
        ),
        ProjectTemplate::ShmupStarter => {
            "import divyr\n\n\nclass Player(divyr.Process):\n    def main(self):\n        self.x = 160\n        self.y = 200\n        while True:\n            if divyr.key(\"left\"):\n                self.x -= 3\n            if divyr.key(\"right\"):\n                self.x += 3\n            yield divyr.frame()\n\n\nif __name__ == \"__main__\":\n    divyr.run(Player)\n".to_string()
        }
        ProjectTemplate::PlatformerStarter => {
            "import divyr\n\n\nclass Hero(divyr.Process):\n    def main(self):\n        self.x = 64\n        self.y = 120\n        self.vy = 0.0\n        while True:\n            if divyr.key(\"left\"):\n                self.x -= 2\n            if divyr.key(\"right\"):\n                self.x += 2\n            yield divyr.frame()\n\n\nif __name__ == \"__main__\":\n    divyr.run(Hero)\n".to_string()
        }
        ProjectTemplate::Platformer25DStarter => format!(
            "import divyr\n\n\nclass FloorBlock(divyr.Process3D):\n    def __init__(self, x=0.0, y=-0.5, z=0.0):\n        super().__init__()\n        self.x, self.y, self.z = x, y, z\n        self.mesh = divyr.create_cube_mesh(12.0, 1.0, 3.0)\n        self.color = (72, 92, 128, 255)\n        self.collider = divyr.BoxCollider((12.0, 1.0, 3.0))\n\n    def main(self):\n        while True:\n            yield divyr.frame()\n\n\nclass Hero25D(divyr.Process3D):\n    def main(self):\n        self.x, self.y, self.z = 0.0, 1.0, 0.0\n        self.vy = 0.0\n        self.mesh = divyr.create_cube_mesh(0.8, 1.2, 0.8)\n        self.color = (99, 102, 241, 255)\n        self.blob_shadow = True\n        self.collider = divyr.BoxCollider((0.8, 1.2, 0.8))\n\n        cam = divyr.Camera3D(position=(0.0, 3.0, 10.0), target=(0.0, 1.0, 0.0), fov=50.0)\n        divyr.set_camera_3d(cam)\n        divyr.add_light(divyr.Light3D(kind=\"directional\", position=(4.0, 8.0, 6.0), intensity=1.1))\n        FloorBlock()\n        divyr.write(20, 20, \"{sanitized} — 2.5D Platformer (A/D move, Space jump)\")\n\n        while True:\n            if divyr.key(\"left\") or divyr.key(\"a\"):\n                self.x -= 0.12\n            if divyr.key(\"right\") or divyr.key(\"d\"):\n                self.x += 0.12\n            if divyr.key(\"space\") and self.y <= 0.65:\n                self.vy = 0.25\n            self.vy -= 0.015\n            self.y = max(0.6, self.y + self.vy)\n            if self.y <= 0.6:\n                self.vy = 0.0\n            cam.follow(self, offset=(0.0, 2.5, 10.0), smoothing=0.12)\n            yield divyr.frame()\n\n\nif __name__ == \"__main__\":\n    divyr.run(Hero25D)\n"
        ),
        ProjectTemplate::Starter3D => format!(
            "import divyr\n\n\nclass Ground(divyr.Process3D):\n    def main(self):\n        self.mesh = divyr.create_plane_mesh(24.0, 24.0)\n        self.color = (42, 49, 66, 255)\n        while True:\n            yield divyr.frame()\n\n\nclass Player3D(divyr.Process3D):\n    def main(self):\n        self.x, self.y, self.z = 0.0, 0.75, 0.0\n        self.mesh = divyr.create_cube_mesh(1.0, 1.5, 1.0)\n        self.color = (56, 189, 248, 255)\n        self.collider = divyr.BoxCollider((1.0, 1.5, 1.0))\n\n        cam = divyr.Camera3D(position=(0.0, 6.0, 9.0), target=(0.0, 0.75, 0.0), fov=60.0)\n        divyr.set_camera_3d(cam)\n        divyr.add_light(divyr.Light3D(kind=\"directional\", position=(6.0, 10.0, 6.0), intensity=1.2))\n        divyr.set_fog(divyr.FogConfig(enabled=True, color=(13, 16, 23), density=0.02))\n        Ground()\n        divyr.write(20, 20, \"{sanitized} — 3D Starter (WASD / Arrows to move)\")\n\n        while True:\n            if divyr.key(\"left\") or divyr.key(\"a\"):\n                self.x -= 0.12\n            if divyr.key(\"right\") or divyr.key(\"d\"):\n                self.x += 0.12\n            if divyr.key(\"up\") or divyr.key(\"w\"):\n                self.z -= 0.12\n            if divyr.key(\"down\") or divyr.key(\"s\"):\n                self.z += 0.12\n            self.ry += 0.8\n            cam.follow(self, offset=(0.0, 5.5, 8.5), smoothing=0.1)\n            yield divyr.frame()\n\n\nif __name__ == \"__main__\":\n    divyr.run(Player3D)\n"
        ),
    };
    std::fs::write(project_dir.join("main.py"), main_py)
        .map_err(|e| format!("Failed to create main.py: {e}"))?;

    // Create a starter empty .dfpg directory
    let fpg_dir = project_dir.join("assets").join("sprites.dfpg");
    std::fs::create_dir_all(&fpg_dir)
        .map_err(|e| format!("Failed to create sprites.dfpg: {e}"))?;
    let atlas = serde_json::json!({
        "version": "1.0",
        "name": format!("{sanitized}_sprites"),
        "graphs": []
    });
    std::fs::write(
        fpg_dir.join("atlas.json"),
        serde_json::to_string_pretty(&atlas).unwrap_or_default(),
    )
    .map_err(|e| format!("Failed to create atlas.json: {e}"))?;

    Ok(project_dir)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Directory,
    FpgDir,
    Python,
    Manifest,
    FpgAtlas,
    Tilemap,
    Scene3D,
    Model3D,
    Material,
    Shader,
    BlenderSource,
    UiLayout,
    UiStyle,
    Image,
    Audio,
    Json,
    Other,
}

#[derive(Debug, Clone)]
pub struct FileNode {
    pub name: String,
    pub path: PathBuf,
    pub kind: FileKind,
    pub children: Vec<FileNode>,
}

pub fn classify_path(path: &Path) -> FileKind {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_lowercase();

    if path.is_dir() {
        if name.ends_with(".dfpg") || path.join("atlas.json").is_file() {
            return FileKind::FpgDir;
        }
        return FileKind::Directory;
    }

    if name == "divyr.toml" {
        return FileKind::Manifest;
    }
    if name == "atlas.json" {
        return FileKind::FpgAtlas;
    }
    if name.ends_with(".tilemap.json") {
        return FileKind::Tilemap;
    }
    if name.ends_with(".scene.json") {
        return FileKind::Scene3D;
    }

    match path.extension().and_then(|s| s.to_str()).unwrap_or("").to_lowercase().as_str() {
        "py" => FileKind::Python,
        "glb" | "gltf" | "obj" => FileKind::Model3D,
        "mtl" => FileKind::Material,
        "glsl" | "vs" | "fs" | "vert" | "frag" => FileKind::Shader,
        "blend" => FileKind::BlenderSource,
        "dui" => FileKind::UiLayout,
        "dcss" => FileKind::UiStyle,
        "png" | "jpg" | "jpeg" | "bmp" | "tga" => FileKind::Image,
        "wav" | "ogg" | "mp3" => FileKind::Audio,
        "json" => FileKind::Json,
        _ => FileKind::Other,
    }
}

pub fn scan_directory(root: &Path) -> Vec<FileNode> {
    let mut entries = Vec::new();
    let Ok(read_dir) = std::fs::read_dir(root) else {
        return entries;
    };

    for entry in read_dir.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "__pycache__" || name == "target" || name == "dist" || name == "build" {
            continue;
        }
        let kind = classify_path(&path);
        let children = if path.is_dir() {
            scan_directory(&path)
        } else {
            Vec::new()
        };
        entries.push(FileNode {
            name,
            path,
            kind,
            children,
        });
    }

    entries.sort_by(|a, b| {
        let a_dir = matches!(a.kind, FileKind::Directory | FileKind::FpgDir);
        let b_dir = matches!(b.kind, FileKind::Directory | FileKind::FpgDir);
        b_dir.cmp(&a_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    entries
}

/// Returns `true` if the project directory contains a `requirements.txt` file.
pub fn has_project_requirements_txt(project_dir: &Path) -> bool {
    project_dir.join("requirements.txt").is_file()
}

/// Builds `uv run` dependency arguments (`--with <pkg>`, `--with-requirements requirements.txt`)
/// from a project's `divyr.toml` `dependencies` list and optional `requirements.txt`.
pub fn uv_dependency_args(project_dir: Option<&Path>, dependencies: &[String]) -> Vec<String> {
    let mut args = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for raw in dependencies {
        let dep = raw.trim();
        if dep.is_empty() {
            continue;
        }
        if !seen.iter().any(|s| s == dep) {
            seen.push(dep.to_string());
            args.push("--with".to_string());
            args.push(dep.to_string());
        }
    }
    if let Some(dir) = project_dir {
        if has_project_requirements_txt(dir) {
            args.push("--with-requirements".to_string());
            args.push("requirements.txt".to_string());
        }
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_divyr_toml_parse_and_roundtrip() {
        let raw = r#"
[project]
name = "shmup_demo"
version = "0.2.0"
divyr_version = ">=0.1.0"
resolution = [320, 240]
fps = 60
entry_point = "main.py"
window_title = "Divyr Shmup Demo"
scale = 3
dependencies = ["sqlalchemy>=2.0", "requests"]
"#;
        let parsed = ProjectManifest::from_toml_str(raw).expect("valid divyr.toml");
        assert_eq!(parsed.project.name, "shmup_demo");
        assert_eq!(parsed.project.resolution, [320, 240]);
        assert_eq!(parsed.project.fps, 60);
        assert_eq!(parsed.project.scale, 3);
        assert_eq!(parsed.project.window_title.as_deref(), Some("Divyr Shmup Demo"));
        assert_eq!(
            parsed.project.dependencies,
            vec!["sqlalchemy>=2.0".to_string(), "requests".to_string()]
        );

        let serialized = parsed.to_toml_string().expect("serialize");
        let reparsed = ProjectManifest::from_toml_str(&serialized).expect("reparse");
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn test_divyr_toml_defaults() {
        let raw = r#"
[project]
name = "minimal"
"#;
        let parsed = ProjectManifest::from_toml_str(raw).expect("valid minimal divyr.toml");
        assert_eq!(parsed.project.version, "0.1.0");
        assert_eq!(parsed.project.resolution, [320, 240]);
        assert_eq!(parsed.project.fps, 60);
        assert_eq!(parsed.project.entry_point, "main.py");
        assert_eq!(parsed.project.scale, 2);
        assert!(parsed.project.dependencies.is_empty());

        // Empty dependencies should be omitted from serialized TOML
        let serialized = parsed.to_toml_string().expect("serialize");
        assert!(!serialized.contains("dependencies"));
    }

    #[test]
    fn test_uv_dependency_args_dedups_and_detects_requirements_txt() {
        let tmp = std::env::temp_dir().join(format!("divyr_deps_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let deps = vec![
            " sqlalchemy>=2.0 ".to_string(),
            "".to_string(),
            "requests".to_string(),
            "sqlalchemy>=2.0".to_string(),
        ];

        let without_req = uv_dependency_args(Some(&tmp), &deps);
        assert_eq!(
            without_req,
            vec!["--with", "sqlalchemy>=2.0", "--with", "requests"]
        );

        std::fs::write(tmp.join("requirements.txt"), "peewee>=3.17\n").unwrap();
        let with_req = uv_dependency_args(Some(&tmp), &deps);
        assert_eq!(
            with_req,
            vec![
                "--with",
                "sqlalchemy>=2.0",
                "--with",
                "requests",
                "--with-requirements",
                "requirements.txt",
            ]
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_classify_dui_and_dcss_paths() {
        assert_eq!(
            classify_path(Path::new("assets/ui/hud.dui")),
            FileKind::UiLayout
        );
        assert_eq!(
            classify_path(Path::new("assets/ui/theme.DCSS")),
            FileKind::UiStyle
        );
    }

    #[test]
    fn test_classify_3d_paths_and_render3d_manifest_roundtrip() {
        assert_eq!(classify_path(Path::new("assets/models/hero.glb")), FileKind::Model3D);
        assert_eq!(classify_path(Path::new("assets/models/level.GLTF")), FileKind::Model3D);
        assert_eq!(classify_path(Path::new("assets/models/crate.obj")), FileKind::Model3D);
        assert_eq!(classify_path(Path::new("assets/models/crate.mtl")), FileKind::Material);
        assert_eq!(classify_path(Path::new("assets/shaders/lit.vs")), FileKind::Shader);
        assert_eq!(classify_path(Path::new("assets/shaders/lit.fs")), FileKind::Shader);
        assert_eq!(classify_path(Path::new("assets/shaders/post.glsl")), FileKind::Shader);
        assert_eq!(classify_path(Path::new("scenes/level1.scene.json")), FileKind::Scene3D);
        assert_eq!(classify_path(Path::new("art/level.blend")), FileKind::BlenderSource);
        assert_eq!(classify_path(Path::new("assets/textures/albedo.tga")), FileKind::Image);

        let raw = r#"
[project]
name = "dungeon_3d"
version = "0.5.0"
resolution = [1280, 720]
fps = 60
scale = 1
mode = "3d"
backend = "auto"

[render3d]
fov = 65.0
near = 0.2
far = 500.0
ambient_color = [36, 40, 62]
msaa = true
vsync = false
"#;
        let parsed = ProjectManifest::from_toml_str(raw).expect("valid 3d divyr.toml");
        assert_eq!(parsed.project.effective_mode(), "3d");
        assert_eq!(parsed.project.backend.as_deref(), Some("auto"));
        let r3d = parsed.render3d.as_ref().expect("render3d present");
        assert!((r3d.fov - 65.0).abs() < 0.01);
        assert!(r3d.msaa);
        assert!(!r3d.vsync);
        assert_eq!(r3d.ambient_color, Some([36, 40, 62]));

        let ser = parsed.to_toml_string().expect("serialize");
        let reparsed = ProjectManifest::from_toml_str(&ser).expect("reparse");
        assert_eq!(parsed, reparsed);
    }

    #[test]
    fn test_create_25d_and_3d_templates() {
        let base = std::env::temp_dir().join(format!("divyr_tpl_3d_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let p25 = create_project_from_template(&base, "demo25", ProjectTemplate::Platformer25DStarter)
            .expect("2.5D template");
        let m25 = ProjectManifest::load(&p25).expect("load 2.5D manifest");
        assert_eq!(m25.project.effective_mode(), "2.5d");
        assert!(m25.render3d.is_some());
        assert!(p25.join("assets/models").is_dir());
        assert!(p25.join("assets/shaders").is_dir());
        assert!(p25.join("scenes").is_dir());
        assert!(std::fs::read_to_string(p25.join("main.py"))
            .unwrap()
            .contains("Process3D"));

        let p3d = create_project_from_template(&base, "demo3d", ProjectTemplate::Starter3D)
            .expect("3D template");
        let m3d = ProjectManifest::load(&p3d).expect("load 3D manifest");
        assert_eq!(m3d.project.effective_mode(), "3d");
        assert!(m3d.render3d.is_some());

        let _ = std::fs::remove_dir_all(&base);
    }
}
