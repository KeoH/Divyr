use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use egui::{Color32, Context, Frame, Margin, Stroke, Ui};
use egui_dock::{DockArea, DockState, NodeIndex, Style, SurfaceIndex, TabViewer};
use serde::{Deserialize, Serialize};

use crate::dialogs::{DialogManager, DialogPurpose};
use crate::editors::audio::AudioPreviewer;
use crate::editors::code::{CodeEditor, CodeEditorAction};
use crate::editors::fpg::{FpgAtlas, FpgEditor, FpgEditorAction};
use crate::editors::model_preview::{
    ModelPreviewAction, ModelPreviewEditor, TexturePreviewAction, TexturePreviewEditor,
};
use crate::editors::pixel_art::{PixelArtAction, PixelArtEditor, PixelCanvas};
use crate::editors::scene_3d::{Scene3DData, Scene3DEditor};
use crate::editors::sfx_synth::{SfxSynthAction, SfxSynthEditor};
use crate::editors::tilemap::{TilemapData, TilemapEditor};
use crate::editors::ui_editor::{UiEditor, UiEditorAction};
use crate::export::{ExportAction, ExportWizard};
use crate::ipc::{IpcClient, IpcCommand, IpcEvent};
use crate::lsp::{LspClient, LspEvent};
use crate::panels::console::{ConsoleAction, ConsolePanel, LogLevel};
use crate::panels::explorer::{ExplorerAction, ExplorerPanel};
use crate::panels::inspector::{InspectorPanel, InspectorTab};
use crate::project::{
    classify_path, create_project_from_template, scan_directory, FileKind, FileNode,
    ProjectManifest, ProjectTemplate, Render3DConfig,
};
use crate::runner::{ProjectRunner, RunState, RunnerEvent};
use crate::theme;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LaunchOptions {
    pub open_project: Option<PathBuf>,
    pub open_file: Option<PathBuf>,
    pub open_sfx_synth: bool,
    pub open_export: bool,
    pub ui_split_mode: bool,
    pub hide_inspector: bool,
    pub hide_console: bool,
    pub inspector_ui_tab: bool,
    pub connect_debug_port: Option<u16>,
    pub screenshot_out: Option<PathBuf>,
    pub screenshot_delay_frames: u32,
}

impl LaunchOptions {
    pub fn from_args<I: IntoIterator<Item = String>>(args: I) -> Self {
        let mut opts = Self::default();
        let mut iter = args.into_iter();
        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--open-project" => {
                    if let Some(val) = iter.next() {
                        opts.open_project = Some(PathBuf::from(val));
                    }
                }
                "--open-file" => {
                    if let Some(val) = iter.next() {
                        opts.open_file = Some(PathBuf::from(val));
                    }
                }
                "--open-sfx-synth" => opts.open_sfx_synth = true,
                "--open-export" => opts.open_export = true,
                "--ui-split" => opts.ui_split_mode = true,
                "--hide-inspector" => opts.hide_inspector = true,
                "--hide-console" => opts.hide_console = true,
                "--inspector-ui-tab" => opts.inspector_ui_tab = true,
                "--connect-debug" => {
                    if let Some(val) = iter.next() {
                        if let Ok(port) = val.parse::<u16>() {
                            opts.connect_debug_port = Some(port);
                        }
                    }
                }
                "--screenshot" => {
                    if let Some(val) = iter.next() {
                        opts.screenshot_out = Some(PathBuf::from(val));
                    }
                }
                "--screenshot-frames" => {
                    if let Some(val) = iter.next() {
                        if let Ok(n) = val.parse::<u32>() {
                            opts.screenshot_delay_frames = n.max(1);
                        }
                    }
                }
                _ => {}
            }
        }
        opts
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct StudioState {
    #[serde(default)]
    pub last_project: Option<PathBuf>,
    #[serde(default)]
    pub recent_projects: Vec<PathBuf>,
}

impl StudioState {
    pub fn record_opened_project(&mut self, dir: &Path) {
        let canonical = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        self.last_project = Some(canonical.clone());
        self.recent_projects.retain(|p| p != &canonical);
        self.recent_projects.insert(0, canonical);
        if self.recent_projects.len() > 8 {
            self.recent_projects.truncate(8);
        }
    }

    pub fn clear_last_project(&mut self) {
        self.last_project = None;
    }

    pub fn load_from_path(path: &Path) -> Option<Self> {
        let raw = std::fs::read_to_string(path).ok()?;
        serde_json::from_str(&raw).ok()
    }

    pub fn save_to_path(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create config dir: {e}"))?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Failed to serialize studio state: {e}"))?;
        std::fs::write(path, json)
            .map_err(|e| format!("Failed to write {}: {e}", path.display()))
    }

    fn save_default(&self) {
        if let Some(p) = studio_state_path() {
            let _ = self.save_to_path(&p);
        }
    }
}

fn studio_state_path() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME") {
        let p = PathBuf::from(xdg);
        if !p.as_os_str().is_empty() {
            return Some(p.join("divyr-studio").join("state.json"));
        }
    }
    std::env::var_os("HOME").map(|h| {
        PathBuf::from(h)
            .join(".config")
            .join("divyr-studio")
            .join("state.json")
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NewFileKind {
    Python,
    ShaderVert,
    ShaderFrag,
    Scene3D,
    UiLayout,
    UiStyle,
    Json,
    PlainText,
}

impl NewFileKind {
    fn label(self) -> &'static str {
        match self {
            NewFileKind::Python => "Python Script (.py)",
            NewFileKind::ShaderVert => "GLSL Vertex Shader (.vs)",
            NewFileKind::ShaderFrag => "GLSL Fragment Shader (.fs)",
            NewFileKind::Scene3D => "3D Scene (.scene.json)",
            NewFileKind::UiLayout => "UI Layout (.dui)",
            NewFileKind::UiStyle => "UI Stylesheet (.dcss)",
            NewFileKind::Json => "JSON File (.json)",
            NewFileKind::PlainText => "Text / Custom File",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DockTab {
    Explorer,
    Console,
    Inspector,
    Welcome,
    Editor(u64),
}

pub enum OpenEditor {
    Code(CodeEditor),
    Fpg(FpgEditor),
    PixelArt(PixelArtEditor),
    Texture(TexturePreviewEditor),
    Model3D(ModelPreviewEditor),
    Scene3D(Scene3DEditor),
    Tilemap(TilemapEditor),
    UiEditor(UiEditor),
    Audio(AudioPreviewer),
    SfxSynth(SfxSynthEditor),
}

impl OpenEditor {
    pub fn title(&self) -> String {
        match self {
            OpenEditor::Code(ed) => {
                let name = ed.path.file_name().and_then(|s| s.to_str()).unwrap_or("code");
                if ed.dirty {
                    format!("{name} •")
                } else {
                    name.to_string()
                }
            }
            OpenEditor::Fpg(ed) => {
                let name = ed.fpg_dir.file_name().and_then(|s| s.to_str()).unwrap_or("fpg");
                if ed.dirty {
                    format!("FPG: {name} •")
                } else {
                    format!("FPG: {name}")
                }
            }
            OpenEditor::PixelArt(ed) => {
                let name = ed
                    .path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .and_then(|s| s.to_str())
                    .unwrap_or("untitled.png");
                if ed.canvas.dirty {
                    format!("Pixel: {name} •")
                } else {
                    format!("Pixel: {name}")
                }
            }
            OpenEditor::Texture(ed) => {
                let name = ed.path.file_name().and_then(|s| s.to_str()).unwrap_or("texture");
                format!("Tex: {name}")
            }
            OpenEditor::Model3D(ed) => {
                let name = ed.path.file_name().and_then(|s| s.to_str()).unwrap_or("model");
                format!("3D: {name}")
            }
            OpenEditor::Scene3D(ed) => {
                let name = ed.path.file_name().and_then(|s| s.to_str()).unwrap_or("scene");
                if ed.dirty {
                    format!("Scene: {name} •")
                } else {
                    format!("Scene: {name}")
                }
            }
            OpenEditor::Tilemap(ed) => {
                let name = ed.path.file_name().and_then(|s| s.to_str()).unwrap_or("tilemap");
                if ed.dirty {
                    format!("Map: {name} •")
                } else {
                    format!("Map: {name}")
                }
            }
            OpenEditor::UiEditor(ed) => {
                let name = ed.path().file_name().and_then(|s| s.to_str()).unwrap_or("ui.dui");
                if ed.is_dirty() {
                    format!("UI: {name} •")
                } else {
                    format!("UI: {name}")
                }
            }
            OpenEditor::Audio(ed) => {
                let name = ed.path.file_name().and_then(|s| s.to_str()).unwrap_or("audio");
                format!("Audio: {name}")
            }
            OpenEditor::SfxSynth(_) => "🎵 SFX Synth".to_string(),
        }
    }

    pub fn path(&self) -> Option<&Path> {
        match self {
            OpenEditor::Code(ed) => Some(ed.path.as_path()),
            OpenEditor::Fpg(ed) => Some(ed.fpg_dir.as_path()),
            OpenEditor::PixelArt(ed) => ed.path.as_deref(),
            OpenEditor::Texture(ed) => Some(ed.path.as_path()),
            OpenEditor::Model3D(ed) => Some(ed.path.as_path()),
            OpenEditor::Scene3D(ed) => Some(ed.path.as_path()),
            OpenEditor::Tilemap(ed) => Some(ed.path.as_path()),
            OpenEditor::UiEditor(ed) => Some(ed.path()),
            OpenEditor::Audio(ed) => Some(ed.path.as_path()),
            OpenEditor::SfxSynth(_) => None,
        }
    }
}

pub struct DivyrStudioApp {
    dock_state: DockState<DockTab>,
    dock_style: Style,

    // Project state
    project_dir: Option<PathBuf>,
    manifest: Option<ProjectManifest>,
    file_tree: Vec<FileNode>,
    engine_dir: Option<PathBuf>,
    studio_state: StudioState,

    // Open editors keyed by tab ID
    editors: HashMap<u64, OpenEditor>,
    next_editor_id: u64,
    active_editor_id: Option<u64>,
    has_gl: bool,

    // Panels & subsystems
    console: ConsolePanel,
    inspector: InspectorPanel,
    runner: ProjectRunner,
    ipc: IpcClient,
    lsp: LspClient,
    export_wizard: ExportWizard,
    dialogs: DialogManager,

    // Modals
    show_new_project: bool,
    new_proj_name: String,
    new_proj_parent: String,
    new_proj_template: ProjectTemplate,
    new_proj_error: String,

    show_settings_modal: bool,
    settings_draft: Option<ProjectManifest>,
    settings_new_dep: String,
    settings_status: String,

    show_new_fpg_modal: bool,
    new_fpg_name: String,
    new_fpg_error: String,

    show_new_file_modal: bool,
    new_file_kind: NewFileKind,
    new_file_rel_path: String,
    new_file_use_template: bool,
    new_file_error: String,

    show_new_image_modal: bool,
    new_image_rel_path: String,
    new_image_w: usize,
    new_image_h: usize,
    new_image_error: String,

    show_new_tilemap_modal: bool,
    new_tilemap_rel_path: String,
    new_tilemap_w: usize,
    new_tilemap_h: usize,
    new_tilemap_tile_size: u32,
    new_tilemap_fpg: String,
    new_tilemap_error: String,

    show_shortcuts_modal: bool,
    show_about_modal: bool,
    show_close_project_confirm: bool,

    pending_delete_path: Option<PathBuf>,
    delete_error: String,

    // Internal clipboard fallback for menu-triggered Copy/Cut/Paste
    internal_clipboard: String,

    // Timers for IPC polling
    last_ipc_poll: Instant,
    last_ipc_connect_try: Instant,

    // Optional automated screenshot capture (via --screenshot CLI flag)
    screenshot_out: Option<PathBuf>,
    screenshot_delay_frames: u32,
    screenshot_frames: u32,
    screenshot_requested: bool,
    suppress_state_save: bool,
}

impl DivyrStudioApp {
    pub fn new_with_options(cc: &eframe::CreationContext<'_>, opts: LaunchOptions) -> Self {
        theme::apply_theme(&cc.egui_ctx);
        let dock_style = theme::dock_style(&cc.egui_ctx);

        // Build default IDE docking layout:
        // Left: Explorer (20%) | Center: Welcome/Editors + Bottom Console (28%) | Right: Inspector (26%)
        let dock_state = build_default_dock_state(vec![DockTab::Welcome]);

        let engine_dir = detect_engine_dir();
        let default_parent = detect_workspace_root()
            .map(|p| p.join("examples"))
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

        let persisted_state = studio_state_path().and_then(|p| StudioState::load_from_path(&p));
        let had_saved_state = persisted_state.is_some();
        let studio_state = persisted_state.unwrap_or_default();
        let suppress_state_save = opts.screenshot_out.is_some();
        let default_delay = if opts.connect_debug_port.is_some() {
            45
        } else {
            10
        };
        let screenshot_delay_frames = if opts.screenshot_delay_frames > 0 {
            opts.screenshot_delay_frames
        } else {
            default_delay
        };

        let mut app = Self {
            dock_state,
            dock_style,
            project_dir: None,
            manifest: None,
            file_tree: Vec::new(),
            engine_dir,
            studio_state,
            editors: HashMap::new(),
            next_editor_id: 1,
            active_editor_id: None,
            has_gl: cc.gl.is_some(),
            console: ConsolePanel::default(),
            inspector: InspectorPanel::default(),
            runner: ProjectRunner::new(),
            ipc: IpcClient::new(),
            lsp: LspClient::new(),
            export_wizard: ExportWizard::default(),
            dialogs: DialogManager::new(),
            show_new_project: false,
            new_proj_name: "my_divyr_game".to_string(),
            new_proj_parent: default_parent.display().to_string(),
            new_proj_template: ProjectTemplate::ShmupStarter,
            new_proj_error: String::new(),
            show_settings_modal: false,
            settings_draft: None,
            settings_new_dep: String::new(),
            settings_status: String::new(),
            show_new_fpg_modal: false,
            new_fpg_name: "sprites".to_string(),
            new_fpg_error: String::new(),
            show_new_file_modal: false,
            new_file_kind: NewFileKind::Python,
            new_file_rel_path: "actor.py".to_string(),
            new_file_use_template: true,
            new_file_error: String::new(),
            show_new_image_modal: false,
            new_image_rel_path: "assets/new_sprite.png".to_string(),
            new_image_w: 32,
            new_image_h: 32,
            new_image_error: String::new(),
            show_new_tilemap_modal: false,
            new_tilemap_rel_path: "maps/level_1.tilemap.json".to_string(),
            new_tilemap_w: 32,
            new_tilemap_h: 18,
            new_tilemap_tile_size: 16,
            new_tilemap_fpg: "assets/sprites.dfpg".to_string(),
            new_tilemap_error: String::new(),
            show_shortcuts_modal: false,
            show_about_modal: false,
            show_close_project_confirm: false,
            pending_delete_path: None,
            delete_error: String::new(),
            internal_clipboard: String::new(),
            last_ipc_poll: Instant::now(),
            last_ipc_connect_try: Instant::now(),
            screenshot_out: opts.screenshot_out.clone(),
            screenshot_delay_frames,
            screenshot_frames: 0,
            screenshot_requested: false,
            suppress_state_save,
        };

        // Open CLI-requested project first, else reopen last opened project or first example
        if let Some(proj) = opts.open_project {
            if let Err(e) = app.open_project(proj) {
                app.console.push(LogLevel::Stderr, e);
            }
        } else if had_saved_state {
            if let Some(last_dir) = app.studio_state.last_project.clone() {
                if last_dir.join("divyr.toml").is_file() {
                    let _ = app.open_project(last_dir);
                } else {
                    app.console.push(
                        LogLevel::System,
                        format!(
                            "Previous project folder not found: {}",
                            last_dir.display()
                        ),
                    );
                }
            }
        } else if let Some(root) = detect_workspace_root() {
            for candidate in ["examples/shmup_demo", "examples/platformer_demo"] {
                let p = root.join(candidate);
                if p.join("divyr.toml").is_file() {
                    let _ = app.open_project(p);
                    break;
                }
            }
        }

        if let Some(file_path) = opts.open_file {
            let resolved = if file_path.is_absolute() {
                file_path
            } else if let Some(root) = &app.project_dir {
                let candidate = root.join(&file_path);
                if candidate.exists() {
                    candidate
                } else {
                    file_path
                }
            } else {
                file_path
            };
            let canonical = std::fs::canonicalize(&resolved).unwrap_or(resolved);
            let kind = classify_path(&canonical);
            app.open_file(canonical, kind);
        }

        if opts.ui_split_mode {
            for ed in app.editors.values_mut() {
                if let OpenEditor::UiEditor(ui_ed) = ed {
                    ui_ed.set_split_code_mode();
                }
            }
        }

        if opts.open_sfx_synth {
            app.open_sfx_synth();
        }
        if opts.open_export {
            app.export_wizard.open = true;
            app.export_wizard.generate_deb = true;
        }
        if opts.hide_inspector {
            close_dock_tab(&mut app.dock_state, &DockTab::Inspector);
        }
        if opts.hide_console {
            close_dock_tab(&mut app.dock_state, &DockTab::Console);
        }
        if opts.inspector_ui_tab {
            app.inspector.active_tab = InspectorTab::UiTree;
        }
        if let Some(port) = opts.connect_debug_port {
            app.inspector.debug_port = port;
            app.ipc.connect(port);
        }

        app
    }

    fn open_project(&mut self, dir: PathBuf) -> Result<(), String> {
        let dir = std::fs::canonicalize(&dir).unwrap_or(dir);
        let manifest = ProjectManifest::load(&dir)?;
        if self.project_dir.is_some() {
            self.close_project_now(false);
        }
        let tree = scan_directory(&dir);
        let entry = dir.join(&manifest.project.entry_point);
        self.project_dir = Some(dir.clone());
        self.manifest = Some(manifest);
        self.file_tree = tree;
        if !self.suppress_state_save {
            self.studio_state.record_opened_project(&dir);
            self.studio_state.save_default();
        }
        self.console.push(
            LogLevel::System,
            format!("Opened project at {}", dir.display()),
        );
        self.lsp.start(&dir, self.engine_dir.as_deref());
        if let Some(name) = &self.lsp.server_name {
            self.console
                .push(LogLevel::System, format!("Starting Python LSP: {name}"));
        }
        if entry.is_file() {
            self.open_file(entry, FileKind::Python);
        }
        Ok(())
    }

    fn has_unsaved_editors(&self) -> bool {
        self.editors.values().any(|ed| match ed {
            OpenEditor::Code(c) => c.dirty,
            OpenEditor::Fpg(f) => f.dirty,
            OpenEditor::PixelArt(p) => p.canvas.dirty,
            OpenEditor::Tilemap(t) => t.dirty,
            OpenEditor::Scene3D(s) => s.dirty,
            OpenEditor::UiEditor(u) => u.is_dirty(),
            OpenEditor::Texture(_)
            | OpenEditor::Model3D(_)
            | OpenEditor::Audio(_)
            | OpenEditor::SfxSynth(_) => false,
        })
    }

    fn request_close_project(&mut self) {
        if self.project_dir.is_none() {
            return;
        }
        if self.has_unsaved_editors() {
            self.show_close_project_confirm = true;
        } else {
            self.close_project_now(true);
        }
    }

    fn close_project_now(&mut self, log_and_focus_welcome: bool) {
        let closed_name = self
            .manifest
            .as_ref()
            .map(|m| m.project.name.clone())
            .or_else(|| {
                self.project_dir
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().to_string())
            });

        // Stop any running game or live IPC debug session
        if self.runner.state != RunState::Stopped {
            self.runner.stop();
        }
        if self.ipc.connected {
            self.ipc.disconnect();
        }
        self.lsp.stop();
        self.inspector.clear_live_state();

        // Close all open editor tabs cleanly
        let editor_ids: Vec<u64> = self.editors.keys().copied().collect();
        for id in editor_ids {
            if let Some(loc) = self.dock_state.find_tab(&DockTab::Editor(id)) {
                self.dock_state.remove_tab(loc);
            }
        }
        self.editors.clear();
        self.active_editor_id = None;

        // Clear project state and close project-scoped modals
        self.project_dir = None;
        self.manifest = None;
        self.file_tree.clear();
        self.show_settings_modal = false;
        self.settings_draft = None;
        self.settings_new_dep.clear();
        self.show_new_fpg_modal = false;
        self.show_new_file_modal = false;
        self.show_new_image_modal = false;
        self.show_new_tilemap_modal = false;
        self.show_close_project_confirm = false;
        self.pending_delete_path = None;
        self.export_wizard.open = false;

        if log_and_focus_welcome {
            self.studio_state.clear_last_project();
            self.studio_state.save_default();
            self.focus_or_open_dock_tab(DockTab::Welcome);
            if let Some(name) = closed_name {
                self.console
                    .push(LogLevel::System, format!("Closed project '{name}'."));
            }
        }
    }

    fn refresh_tree(&mut self) {
        if let Some(dir) = &self.project_dir {
            self.file_tree = scan_directory(dir);
        }
    }

    fn close_editors_under_path(&mut self, target: &Path) {
        let to_close: Vec<u64> = self
            .editors
            .iter()
            .filter_map(|(&id, ed)| {
                let p = ed.path()?;
                if p == target || p.starts_with(target) {
                    Some(id)
                } else {
                    None
                }
            })
            .collect();
        for id in to_close {
            if let Some(loc) = self.dock_state.find_tab(&DockTab::Editor(id)) {
                self.dock_state.remove_tab(loc);
            }
            self.editors.remove(&id);
            if self.active_editor_id == Some(id) {
                self.active_editor_id = self.editors.keys().next().copied();
            }
        }
    }

    fn focus_or_insert_editor(&mut self, editor: OpenEditor) -> u64 {
        let id = self.next_editor_id;
        self.next_editor_id += 1;
        self.editors.insert(id, editor);
        self.active_editor_id = Some(id);

        let tab = DockTab::Editor(id);
        open_dock_tab(&mut self.dock_state, tab);
        id
    }

    fn open_sfx_synth(&mut self) {
        if let Some((&id, _)) = self
            .editors
            .iter()
            .find(|(_, ed)| matches!(ed, OpenEditor::SfxSynth(_)))
        {
            if let Some(loc) = self.dock_state.find_tab(&DockTab::Editor(id)) {
                self.dock_state.set_active_tab(loc);
            }
            self.active_editor_id = Some(id);
            return;
        }
        self.focus_or_insert_editor(OpenEditor::SfxSynth(SfxSynthEditor::new()));
    }

    fn open_file(&mut self, path: PathBuf, kind: FileKind) {
        // Normalize atlas.json to its parent .dfpg directory so both focus the same FPG tab
        let lookup_path = if kind == FileKind::FpgAtlas {
            path.parent().unwrap_or(&path).to_path_buf()
        } else {
            path.clone()
        };

        // Focus already open tab if matching path
        if let Some((&id, _)) = self
            .editors
            .iter()
            .find(|(_, ed)| ed.path() == Some(lookup_path.as_path()))
        {
            if let Some(loc) = self.dock_state.find_tab(&DockTab::Editor(id)) {
                self.dock_state.set_active_tab(loc);
            }
            self.active_editor_id = Some(id);
            return;
        }

        let resolution = self
            .manifest
            .as_ref()
            .map(|m| m.project.resolution)
            .unwrap_or([320, 240]);

        let opened = match kind {
            FileKind::FpgDir | FileKind::FpgAtlas => {
                FpgEditor::open(lookup_path).map(OpenEditor::Fpg)
            }
            FileKind::Model3D => Ok(OpenEditor::Model3D(ModelPreviewEditor::open(
                path.clone(),
                self.project_dir.clone(),
                self.has_gl,
            ))),
            FileKind::Scene3D => {
                Scene3DEditor::open(path.clone(), self.project_dir.clone(), self.has_gl)
                    .map(OpenEditor::Scene3D)
            }
            FileKind::BlenderSource => {
                self.open_path_external(&path);
                return;
            }
            FileKind::Image => {
                let is_png = path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|e| e.eq_ignore_ascii_case("png"))
                    .unwrap_or(false);
                let small_enough = image::image_dimensions(&path)
                    .map(|(w, h)| w <= 512 && h <= 512)
                    .unwrap_or(false);
                if is_png && small_enough {
                    PixelArtEditor::open_file(path.clone()).map(OpenEditor::PixelArt)
                } else {
                    Ok(OpenEditor::Texture(TexturePreviewEditor::open(path.clone())))
                }
            }
            FileKind::Tilemap => {
                TilemapEditor::open(path.clone(), self.project_dir.clone()).map(OpenEditor::Tilemap)
            }
            FileKind::UiLayout => {
                UiEditor::open(path.clone(), self.project_dir.clone(), resolution)
                    .map(OpenEditor::UiEditor)
            }
            FileKind::Audio => Ok(OpenEditor::Audio(AudioPreviewer::open(path.clone()))),
            _ => CodeEditor::open(path.clone()).map(OpenEditor::Code),
        };

        match opened {
            Ok(mut ed) => {
                if let OpenEditor::Code(code) = &mut ed {
                    if code.is_python() {
                        code.lsp_server_name = self.lsp.server_name.clone();
                        self.lsp.did_open(&code.path, &code.text);
                    }
                }
                self.focus_or_insert_editor(ed);
            }
            Err(err) => {
                self.console.push(LogLevel::Stderr, err);
            }
        }
    }

    fn jump_to_file_line(&mut self, path: PathBuf, line: usize) {
        self.jump_to_file_line_col(path, line, 1);
    }

    fn jump_to_file_line_col(&mut self, path: PathBuf, line: usize, col: usize) {
        let resolved = if path.is_absolute() {
            path
        } else if let Some(root) = &self.project_dir {
            root.join(path)
        } else {
            path
        };

        if !resolved.is_file() {
            self.console.push(
                LogLevel::Stderr,
                format!("Could not locate file {}", resolved.display()),
            );
            return;
        }

        self.open_file(resolved.clone(), classify_path(&resolved));
        let canon = std::fs::canonicalize(&resolved).unwrap_or_else(|_| resolved.clone());
        if let Some((&id, _)) = self.editors.iter().find(|(_, ed)| {
            ed.path()
                .map(|p| {
                    p == resolved.as_path()
                        || std::fs::canonicalize(p).ok().as_deref() == Some(canon.as_path())
                })
                .unwrap_or(false)
        }) {
            if let Some(OpenEditor::Code(code)) = self.editors.get_mut(&id) {
                code.jump_to_line_col(line, col);
            }
            if let Some(loc) = self.dock_state.find_tab(&DockTab::Editor(id)) {
                self.dock_state.set_active_tab(loc);
            }
        }
    }

    fn launch_project(&mut self, debug: bool) {
        let Some(dir) = self.project_dir.clone() else {
            self.console
                .push(LogLevel::Stderr, "No project open to run.");
            return;
        };
        // Reload divyr.toml if available so hand-edited dependencies/settings take effect immediately
        if let Ok(fresh) = ProjectManifest::load(&dir) {
            self.manifest = Some(fresh);
        }
        let dependencies: Vec<String> = self
            .manifest
            .as_ref()
            .map(|m| m.project.dependencies.clone())
            .unwrap_or_default();
        let port = self.inspector.debug_port;
        match self.runner.start(
            &dir,
            self.engine_dir.as_deref(),
            &dependencies,
            debug,
            port,
        ) {
            Ok(()) => {
                if debug {
                    self.last_ipc_connect_try = Instant::now();
                } else {
                    self.ipc.disconnect();
                }
            }
            Err(e) => {
                self.console.push(LogLevel::Stderr, e);
            }
        }
    }

    fn default_browse_dir(&self) -> Option<PathBuf> {
        if let Some(dir) = &self.project_dir {
            if let Some(parent) = dir.parent() {
                if parent.is_dir() {
                    return Some(parent.to_path_buf());
                }
            }
        }
        if let Some(root) = detect_workspace_root() {
            let ex = root.join("examples");
            if ex.is_dir() {
                return Some(ex);
            }
            return Some(root);
        }
        std::env::var_os("HOME").map(PathBuf::from)
    }

    fn trigger_open_project_dialog(&mut self, ctx: &Context) {
        let start = self.default_browse_dir();
        self.dialogs.pick_folder(
            DialogPurpose::OpenProject,
            "Open Divyr Project Folder",
            start,
            ctx.clone(),
        );
    }

    fn poll_background(&mut self) {
        // Poll native file/folder dialog results
        let mut need_tree_refresh = false;
        for res in self.dialogs.poll() {
            match res.purpose {
                DialogPurpose::OpenProject => {
                    if let Some(path) = res.path {
                        if let Err(e) = self.open_project(path) {
                            self.console.push(LogLevel::Stderr, e);
                        }
                    }
                }
                DialogPurpose::PickNewProjectParent => {
                    if let Some(path) = res.path {
                        self.new_proj_parent = path.display().to_string();
                    }
                }
                DialogPurpose::PickExportOutputDir => {
                    if let Some(path) = res.path {
                        self.export_wizard.output_dir = path.display().to_string();
                    }
                }
                DialogPurpose::PickExportIcon => {
                    if let Some(path) = res.path {
                        self.export_wizard.deb_icon_path = path.display().to_string();
                    }
                }
                DialogPurpose::ImportFpgImages { editor_id } => {
                    if !res.paths.is_empty() {
                        if let Some(OpenEditor::Fpg(fpg)) = self.editors.get_mut(&editor_id) {
                            if fpg.import_external_images(&res.paths) {
                                need_tree_refresh = true;
                            }
                        }
                    }
                }
                DialogPurpose::ImportFpgSpritesheet { editor_id } => {
                    if let Some(path) = res.path {
                        if let Some(OpenEditor::Fpg(fpg)) = self.editors.get_mut(&editor_id) {
                            if fpg.load_external_spritesheet(&path) {
                                need_tree_refresh = true;
                            }
                        }
                    }
                }
                DialogPurpose::ReplaceFpgGraphImage {
                    editor_id,
                    graph_idx,
                } => {
                    if let Some(path) = res.path {
                        if let Some(OpenEditor::Fpg(fpg)) = self.editors.get_mut(&editor_id) {
                            if fpg.replace_graph_image_from_external(graph_idx, &path) {
                                need_tree_refresh = true;
                            }
                        }
                    }
                }
                DialogPurpose::SavePixelArtAs { editor_id } => {
                    if let Some(path) = res.path {
                        if let Some(OpenEditor::PixelArt(pa)) = self.editors.get_mut(&editor_id) {
                            match pa.save_as(path) {
                                Ok(saved) => {
                                    self.console.push(
                                        LogLevel::System,
                                        format!("Saved image to {}", saved.display()),
                                    );
                                    need_tree_refresh = true;
                                }
                                Err(e) => {
                                    pa.status_msg = e.clone();
                                    self.console.push(LogLevel::Stderr, e);
                                }
                            }
                        }
                    }
                }
                DialogPurpose::ImportModel3D => {
                    if let Some(src_path) = res.path {
                        if let Some(proj_dir) = self.project_dir.clone() {
                            let models_dir = proj_dir.join("assets").join("models");
                            if let Err(e) = std::fs::create_dir_all(&models_dir) {
                                self.console.push(
                                    LogLevel::Stderr,
                                    format!("Failed to create assets/models: {e}"),
                                );
                            } else if let Some(fname) = src_path.file_name() {
                                let dst = models_dir.join(fname);
                                match std::fs::copy(&src_path, &dst) {
                                    Ok(_) => {
                                        self.console.push(
                                            LogLevel::System,
                                            format!("Imported 3D model to {}", dst.display()),
                                        );
                                        need_tree_refresh = true;
                                        self.open_file(dst, FileKind::Model3D);
                                    }
                                    Err(e) => {
                                        self.console.push(
                                            LogLevel::Stderr,
                                            format!("Failed to copy 3D model: {e}"),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
                DialogPurpose::PickShader => {
                    if let Some(path) = res.path {
                        let kind = classify_path(&path);
                        self.open_file(path, kind);
                    }
                }
            }
        }
        if need_tree_refresh {
            self.refresh_tree();
        }

        // Poll runner stdout/stderr/lint
        for evt in self.runner.poll() {
            match evt {
                RunnerEvent::Stdout(line) => self.console.push(LogLevel::Stdout, line),
                RunnerEvent::Stderr(line) => self.console.push(LogLevel::Stderr, line),
                RunnerEvent::System(msg) => self.console.push(LogLevel::System, msg),
                RunnerEvent::Exited(code) => {
                    self.console.push(
                        LogLevel::System,
                        format!("Engine exited with code {:?}.", code),
                    );
                    if self.ipc.connected {
                        self.ipc.disconnect();
                    }
                }
                RunnerEvent::ExportPhase(phase) => {
                    self.export_wizard.set_phase(phase);
                }
                RunnerEvent::ExportLog(line) => {
                    self.export_wizard.push_log(line);
                }
                RunnerEvent::ExportFinished {
                    success,
                    message,
                    output_path,
                } => {
                    self.export_wizard
                        .finish_build(success, message, output_path);
                }
                RunnerEvent::LintResult { path, diagnostics } => {
                    let count = diagnostics.len();
                    for ed in self.editors.values_mut() {
                        if let OpenEditor::Code(code) = ed {
                            if code.path == path {
                                code.diagnostics = diagnostics.clone();
                                code.status_msg = format!("ruff: {count} issue(s)");
                            }
                        }
                    }
                }
            }
        }

        // Poll Python LSP events (live diagnostics, completions, hover, go-to-definition)
        let lsp_events = self.lsp.poll();
        for evt in lsp_events {
            match evt {
                LspEvent::Ready { server_name } => {
                    self.console
                        .push(LogLevel::System, format!("LSP ready ({server_name})"));
                    let mut to_open: Vec<(PathBuf, String)> = Vec::new();
                    for ed in self.editors.values_mut() {
                        if let OpenEditor::Code(code) = ed {
                            if code.is_python() {
                                code.lsp_server_name = Some(server_name.clone());
                                to_open.push((code.path.clone(), code.text.clone()));
                            }
                        }
                    }
                    for (p, t) in to_open {
                        self.lsp.did_open(&p, &t);
                    }
                }
                LspEvent::Status(msg) => {
                    self.console.push(LogLevel::System, msg);
                }
                LspEvent::Diagnostics { path, diagnostics } => {
                    let target_canon = std::fs::canonicalize(&path).unwrap_or(path);
                    for ed in self.editors.values_mut() {
                        if let OpenEditor::Code(code) = ed {
                            let ed_canon =
                                std::fs::canonicalize(&code.path).unwrap_or_else(|_| code.path.clone());
                            if ed_canon == target_canon {
                                code.diagnostics = diagnostics.clone();
                            }
                        }
                    }
                }
                LspEvent::Completions { path, items } => {
                    let target_canon = std::fs::canonicalize(&path).unwrap_or(path);
                    for ed in self.editors.values_mut() {
                        if let OpenEditor::Code(code) = ed {
                            let ed_canon =
                                std::fs::canonicalize(&code.path).unwrap_or_else(|_| code.path.clone());
                            if ed_canon == target_canon {
                                code.merge_lsp_completions(items.clone());
                            }
                        }
                    }
                }
                LspEvent::Hover { path, contents } => {
                    let target_canon = std::fs::canonicalize(&path).unwrap_or(path);
                    for ed in self.editors.values_mut() {
                        if let OpenEditor::Code(code) = ed {
                            let ed_canon =
                                std::fs::canonicalize(&code.path).unwrap_or_else(|_| code.path.clone());
                            if ed_canon == target_canon {
                                code.set_lsp_hover(contents.clone());
                            }
                        }
                    }
                }
                LspEvent::Definition { path, line, col } => {
                    self.jump_to_file_line_col(path, line, col);
                }
            }
        }

        // Poll IPC events
        for evt in self.ipc.poll_events() {
            match evt {
                IpcEvent::Connected(ping) => {
                    self.inspector.last_error = None;
                    self.console.push(
                        LogLevel::Debug,
                        format!(
                            "IPC connected to Divyr v{} (PID {})",
                            ping.engine_version, ping.pid
                        ),
                    );
                }
                IpcEvent::Disconnected(reason) => {
                    self.inspector.clear_live_state();
                    if self.runner.state == RunState::Debugging {
                        self.inspector.last_error = Some(reason);
                    } else {
                        self.inspector.last_error = None;
                    }
                }
                IpcEvent::ProcessTree(tree) => {
                    self.inspector.paused = tree.paused;
                    self.inspector.frame_number = tree.frame_number;
                    self.inspector.processes = tree.processes;
                }
                IpcEvent::ProcessDetail(detail) => {
                    self.inspector.selected_detail = Some(detail);
                }
                IpcEvent::Telemetry(t) => {
                    self.inspector.push_telemetry(t);
                }
                IpcEvent::PausedState {
                    paused,
                    frame_number,
                } => {
                    self.inspector.paused = paused;
                    self.inspector.frame_number = frame_number;
                }
                IpcEvent::SignalAck {
                    process_id,
                    signal,
                    affected,
                } => {
                    self.console.push(
                        LogLevel::Debug,
                        format!(
                            "Signal {signal} sent to #{process_id} (affected: {:?})",
                            affected
                        ),
                    );
                }
                IpcEvent::UiTree(tree) => {
                    self.inspector.frame_number = tree.frame_number;
                    // Auto-select an interesting node during screenshot capture when none selected
                    if self.screenshot_out.is_some() && self.inspector.selected_ui_node.is_none() {
                        if let Some(doc) = tree.documents.first() {
                            if let Some(root) = &doc.root {
                                let pick = root
                                    .children
                                    .first()
                                    .map(|c| c.node_id.clone())
                                    .unwrap_or_else(|| root.node_id.clone());
                                self.inspector.selected_ui_node =
                                    Some((doc.doc_id.clone(), pick.clone()));
                                self.ipc.send(IpcCommand::GetUiNodeDetail {
                                    doc_id: doc.doc_id.clone(),
                                    node_id: pick,
                                });
                            }
                        }
                    }
                    self.inspector.ui_documents = tree.documents;
                }
                IpcEvent::UiNodeDetail(detail) => {
                    self.inspector.selected_ui_detail = Some(detail);
                }
                IpcEvent::UiReloaded(res) => {
                    if !res.reloaded.is_empty() {
                        self.console.push(
                            LogLevel::Debug,
                            format!("UI hot-reloaded: {}", res.reloaded.join(", ")),
                        );
                    }
                    for err in &res.errors {
                        let loc = match (err.line, err.col) {
                            (Some(l), Some(c)) => format!("{}:{l}:{c}", err.file),
                            (Some(l), None) => format!("{}:{l}", err.file),
                            _ => err.file.clone(),
                        };
                        self.console.push(
                            LogLevel::Stderr,
                            format!("UI reload error [{loc}]: {}", err.message),
                        );
                    }
                    if self.inspector.active_tab == InspectorTab::UiTree {
                        self.ipc.send(IpcCommand::GetUiTree { doc_id: None });
                    }
                }
                IpcEvent::UiStyleUpdated {
                    doc_id,
                    node_id,
                    rect,
                } => {
                    self.console.push(
                        LogLevel::Debug,
                        format!(
                            "UI style updated {doc_id}#{node_id} -> [{:.0}, {:.0}, {:.0}×{:.0}]",
                            rect[0], rect[1], rect[2], rect[3]
                        ),
                    );
                    if self.inspector.active_tab == InspectorTab::UiTree {
                        self.ipc.send(IpcCommand::GetUiTree { doc_id: None });
                    }
                }
                IpcEvent::Scene3D(scene) => {
                    self.inspector.debug_draw_3d = scene.debug_draw.clone();
                    self.inspector.post_effects = scene.post_effects.clone();
                    self.inspector.scene_3d = Some(scene);
                }
                IpcEvent::DebugDraw3DUpdated(dd) => {
                    self.inspector.debug_draw_3d = dd;
                }
                IpcEvent::ProcessTransformUpdated(proc_sum) => {
                    if let Some(slot) = self
                        .inspector
                        .processes
                        .iter_mut()
                        .find(|p| p.id == proc_sum.id)
                    {
                        *slot = proc_sum.clone();
                    }
                    if let Some(detail) = self.inspector.selected_detail.as_mut() {
                        if detail.summary.id == proc_sum.id {
                            detail.summary = proc_sum;
                        }
                    }
                }
                IpcEvent::PostEffectsUpdated(effects) => {
                    self.inspector.post_effects = effects.clone();
                    if let Some(scene) = self.inspector.scene_3d.as_mut() {
                        scene.post_effects = effects.clone();
                    }
                    self.console.push(
                        LogLevel::Debug,
                        format!(
                            "Post-processing effects updated: [{}]",
                            effects.join(", ")
                        ),
                    );
                }
                IpcEvent::ShaderReloaded(res) => {
                    if !res.reloaded.is_empty() {
                        self.console.push(
                            LogLevel::Debug,
                            format!("Shaders hot-reloaded: {}", res.reloaded.join(", ")),
                        );
                    }
                    for err in &res.errors {
                        self.console
                            .push(LogLevel::Stderr, format!("Shader reload error: {err}"));
                    }
                }
                IpcEvent::Error(err) => {
                    self.inspector.last_error = Some(err);
                }
            }
        }

        // Auto-connect IPC while debugging
        if self.runner.state == RunState::Debugging
            && !self.ipc.connected
            && self.last_ipc_connect_try.elapsed().as_millis() >= 600
        {
            self.last_ipc_connect_try = Instant::now();
            self.ipc.connect(self.inspector.debug_port);
        }

        // Periodic telemetry + active inspector tab poll when connected (~5 Hz)
        if self.ipc.connected && self.last_ipc_poll.elapsed().as_millis() >= 200 {
            self.last_ipc_poll = Instant::now();
            self.ipc.send(IpcCommand::GetTelemetry);
            match self.inspector.active_tab {
                InspectorTab::Processes => {
                    self.ipc.send(IpcCommand::GetProcessTree);
                    if let Some(pid) = self.inspector.selected_pid {
                        self.ipc.send(IpcCommand::GetProcessDetail(pid));
                    }
                }
                InspectorTab::UiTree => {
                    self.ipc.send(IpcCommand::GetUiTree { doc_id: None });
                    if let Some((ref doc_id, ref node_id)) = self.inspector.selected_ui_node {
                        self.ipc.send(IpcCommand::GetUiNodeDetail {
                            doc_id: doc_id.clone(),
                            node_id: node_id.clone(),
                        });
                    }
                }
                InspectorTab::Scene3D => {
                    self.ipc.send(IpcCommand::GetScene3D);
                }
            }
        }
    }

    fn list_project_fpgs(&self) -> Vec<String> {
        fn collect(root: &Path, nodes: &[FileNode], out: &mut Vec<String>) {
            for node in nodes {
                if node.kind == FileKind::FpgDir {
                    if let Ok(rel) = node.path.strip_prefix(root) {
                        let posix = rel
                            .components()
                            .map(|c| c.as_os_str().to_string_lossy())
                            .collect::<Vec<_>>()
                            .join("/");
                        out.push(posix);
                    }
                } else if node.kind == FileKind::Directory {
                    collect(root, &node.children, out);
                }
            }
        }
        let mut out = Vec::new();
        if let Some(root) = &self.project_dir {
            collect(root, &self.file_tree, &mut out);
        }
        out
    }

    fn open_new_file_modal(&mut self, kind: NewFileKind) {
        self.new_file_kind = kind;
        self.new_file_rel_path = match kind {
            NewFileKind::Python => "actor.py".to_string(),
            NewFileKind::ShaderVert => "assets/shaders/custom.vs".to_string(),
            NewFileKind::ShaderFrag => "assets/shaders/custom.fs".to_string(),
            NewFileKind::Scene3D => "scenes/level_1.scene.json".to_string(),
            NewFileKind::UiLayout => "assets/ui/hud.dui".to_string(),
            NewFileKind::UiStyle => "assets/ui/hud.dcss".to_string(),
            NewFileKind::Json => "data.json".to_string(),
            NewFileKind::PlainText => "notes.txt".to_string(),
        };
        self.new_file_use_template = matches!(
            kind,
            NewFileKind::Python
                | NewFileKind::ShaderVert
                | NewFileKind::ShaderFrag
                | NewFileKind::Scene3D
                | NewFileKind::UiLayout
                | NewFileKind::UiStyle
        );
        self.new_file_error.clear();
        self.show_new_file_modal = true;
    }

    fn open_path_external(&mut self, path: &Path) {
        match std::process::Command::new("xdg-open").arg(path).spawn() {
            Ok(_) => {
                self.console.push(
                    LogLevel::System,
                    format!("Opened {} in external application", path.display()),
                );
            }
            Err(e) => {
                self.console.push(
                    LogLevel::Stderr,
                    format!("Failed to launch external editor for {}: {e}", path.display()),
                );
            }
        }
    }

    fn trigger_shader_hot_reload(&self, saved_path: &Path) {
        if !self.ipc.connected {
            return;
        }
        let is_shd = saved_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                matches!(
                    e.to_ascii_lowercase().as_str(),
                    "glsl" | "vs" | "fs" | "vert" | "frag"
                )
            })
            .unwrap_or(false);
        if !is_shd {
            return;
        }
        let rel = self
            .project_dir
            .as_ref()
            .and_then(|root| saved_path.strip_prefix(root).ok())
            .map(|p| {
                p.components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .unwrap_or_else(|| saved_path.display().to_string());
        self.ipc.send(IpcCommand::ReloadShader { path: Some(rel) });
    }

    fn trigger_ui_hot_reload(&self, saved_path: &Path) {
        if !self.ipc.connected {
            return;
        }
        let is_ui = saved_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("dui") || e.eq_ignore_ascii_case("dcss"))
            .unwrap_or(false);
        if !is_ui {
            return;
        }
        let rel = self
            .project_dir
            .as_ref()
            .and_then(|root| saved_path.strip_prefix(root).ok())
            .map(|p| {
                p.components()
                    .map(|c| c.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .unwrap_or_else(|| saved_path.display().to_string());
        self.ipc.send(IpcCommand::ReloadUi { path: Some(rel) });
    }

    fn on_ui_asset_saved(&mut self, saved_path: &Path) {
        self.trigger_ui_hot_reload(saved_path);
        // If a standalone .dcss was saved, refresh non-dirty open UiEditor previews
        let is_dcss = saved_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("dcss"))
            .unwrap_or(false);
        if is_dcss {
            for ed in self.editors.values_mut() {
                if let OpenEditor::UiEditor(ui_ed) = ed {
                    if !ui_ed.is_dirty() {
                        let _ = ui_ed.reload_from_disk();
                    }
                }
            }
        }
    }

    fn open_new_image_modal(&mut self) {
        self.new_image_rel_path = "assets/new_sprite.png".to_string();
        self.new_image_w = 32;
        self.new_image_h = 32;
        self.new_image_error.clear();
        self.show_new_image_modal = true;
    }

    fn open_new_tilemap_modal(&mut self) {
        self.new_tilemap_rel_path = "maps/level_1.tilemap.json".to_string();
        self.new_tilemap_w = 32;
        self.new_tilemap_h = 18;
        self.new_tilemap_tile_size = 16;
        let fpgs = self.list_project_fpgs();
        self.new_tilemap_fpg = fpgs
            .first()
            .cloned()
            .unwrap_or_else(|| "assets/sprites.dfpg".to_string());
        self.new_tilemap_error.clear();
        self.show_new_tilemap_modal = true;
    }

    fn save_editor_by_id(&mut self, id: u64) -> Option<PathBuf> {
        let mut lint_target = None;
        let mut saved_label = None;
        let mut err_msg = None;
        let mut need_refresh = false;
        let mut reload_manifest = false;
        let mut ui_reload_paths: Vec<PathBuf> = Vec::new();
        let mut shader_reload_paths: Vec<PathBuf> = Vec::new();

        if let Some(ed) = self.editors.get_mut(&id) {
            match ed {
                OpenEditor::Code(code) => match code.save() {
                    Ok(()) => {
                        saved_label = Some(code.path.display().to_string());
                        if code.is_python() {
                            lint_target = Some(code.path.clone());
                        } else if code.is_ui_file() {
                            ui_reload_paths.push(code.path.clone());
                        } else if code.is_shader() {
                            shader_reload_paths.push(code.path.clone());
                        } else if code.path.file_name().and_then(|s| s.to_str()) == Some("divyr.toml")
                        {
                            reload_manifest = true;
                        }
                    }
                    Err(e) => err_msg = Some(e),
                },
                OpenEditor::Fpg(fpg) => match fpg.save() {
                    Ok(()) => saved_label = Some(fpg.fpg_dir.join("atlas.json").display().to_string()),
                    Err(e) => err_msg = Some(e),
                },
                OpenEditor::PixelArt(pa) => match pa.save() {
                    Ok(p) => {
                        saved_label = Some(p.display().to_string());
                        need_refresh = true;
                    }
                    Err(e) => err_msg = Some(e),
                },
                OpenEditor::Tilemap(tm) => match tm.save() {
                    Ok(()) => saved_label = Some(tm.path.display().to_string()),
                    Err(e) => err_msg = Some(e),
                },
                OpenEditor::Scene3D(sc) => match sc.save() {
                    Ok(()) => saved_label = Some(sc.path.display().to_string()),
                    Err(e) => err_msg = Some(e),
                },
                OpenEditor::UiEditor(ui_ed) => match ui_ed.save() {
                    Ok(paths) => {
                        if let Some(first) = paths.first() {
                            saved_label = Some(first.display().to_string());
                        }
                        ui_reload_paths.extend(paths);
                    }
                    Err(e) => err_msg = Some(e),
                },
                OpenEditor::Texture(_)
                | OpenEditor::Model3D(_)
                | OpenEditor::Audio(_)
                | OpenEditor::SfxSynth(_) => {}
            }
        }

        if let Some(lbl) = saved_label {
            self.console.push(LogLevel::System, format!("Saved {lbl}"));
        }
        if let Some(e) = err_msg {
            self.console.push(LogLevel::Stderr, e);
        }
        if need_refresh {
            self.refresh_tree();
        }
        if reload_manifest {
            if let Some(dir) = &self.project_dir {
                match ProjectManifest::load(dir) {
                    Ok(m) => {
                        let res = m.project.resolution;
                        self.manifest = Some(m);
                        for ed in self.editors.values_mut() {
                            if let OpenEditor::UiEditor(ui_ed) = ed {
                                ui_ed.set_resolution(res);
                            }
                        }
                    }
                    Err(e) => self.console.push(LogLevel::Stderr, e),
                }
            }
        }
        for p in ui_reload_paths {
            self.on_ui_asset_saved(&p);
        }
        for p in shader_reload_paths {
            self.trigger_shader_hot_reload(&p);
        }
        lint_target
    }

    fn save_active_editor(&mut self) {
        if let Some(id) = self.active_editor_id {
            if let Some(lint_path) = self.save_editor_by_id(id) {
                self.runner
                    .lint_file_async(lint_path, self.project_dir.as_deref(), false);
            }
        }
    }

    fn save_all_editors(&mut self) {
        let ids: Vec<u64> = self.editors.keys().copied().collect();
        let mut saved_count = 0usize;
        for id in ids {
            let is_dirty = match self.editors.get(&id) {
                Some(OpenEditor::Code(c)) => c.dirty,
                Some(OpenEditor::Fpg(f)) => f.dirty,
                Some(OpenEditor::PixelArt(p)) => p.canvas.dirty,
                Some(OpenEditor::Tilemap(t)) => t.dirty,
                Some(OpenEditor::Scene3D(s)) => s.dirty,
                Some(OpenEditor::UiEditor(u)) => u.is_dirty(),
                _ => false,
            };
            if is_dirty {
                saved_count += 1;
                if let Some(lint_path) = self.save_editor_by_id(id) {
                    self.runner
                        .lint_file_async(lint_path, self.project_dir.as_deref(), false);
                }
            }
        }
        if saved_count == 0 {
            self.console
                .push(LogLevel::System, "All open files are already saved.");
        }
    }

    fn close_active_editor(&mut self) {
        if let Some(id) = self.active_editor_id {
            if let Some(loc) = self.dock_state.find_tab(&DockTab::Editor(id)) {
                self.dock_state.remove_tab(loc);
            }
            self.editors.remove(&id);
            self.active_editor_id = self.editors.keys().next().copied();
        }
    }

    fn trigger_pixel_save_as(&mut self, ctx: &Context) {
        let Some(editor_id) = self.active_editor_id else {
            return;
        };
        let current_path = match self.editors.get(&editor_id) {
            Some(OpenEditor::PixelArt(pa)) => pa.path.clone(),
            _ => return,
        };
        let start_dir = current_path
            .as_deref()
            .and_then(|p| p.parent())
            .map(Path::to_path_buf)
            .or_else(|| self.project_dir.as_ref().map(|d| d.join("assets")))
            .or_else(|| self.project_dir.clone())
            .or_else(|| self.default_browse_dir());
        let default_name = current_path
            .as_deref()
            .and_then(|p| p.file_name())
            .and_then(|s| s.to_str())
            .map(str::to_string)
            .or_else(|| Some("sprite.png".to_string()));
        self.dialogs.save_file(
            DialogPurpose::SavePixelArtAs { editor_id },
            "Save PNG Image As",
            start_dir,
            default_name,
            "PNG Image",
            &["png"],
            ctx.clone(),
        );
    }

    fn edit_undo(&mut self) {
        if let Some(id) = self.active_editor_id {
            match self.editors.get_mut(&id) {
                Some(OpenEditor::Code(code)) => {
                    code.undo();
                }
                Some(OpenEditor::PixelArt(pa)) => {
                    pa.undo();
                }
                _ => {}
            }
        }
    }

    fn edit_redo(&mut self) {
        if let Some(id) = self.active_editor_id {
            match self.editors.get_mut(&id) {
                Some(OpenEditor::Code(code)) => {
                    code.redo();
                }
                Some(OpenEditor::PixelArt(pa)) => {
                    pa.redo();
                }
                _ => {}
            }
        }
    }

    fn edit_cut(&mut self, ctx: &Context) {
        if let Some(id) = self.active_editor_id {
            match self.editors.get_mut(&id) {
                Some(OpenEditor::Code(code)) => {
                    if let Some(cut) = code.cut_selection() {
                        self.internal_clipboard = cut.clone();
                        ctx.copy_text(cut);
                    }
                }
                Some(OpenEditor::PixelArt(pa)) => {
                    pa.cut_selection();
                }
                _ => {}
            }
        }
    }

    fn edit_copy(&mut self, ctx: &Context) {
        if let Some(id) = self.active_editor_id {
            match self.editors.get_mut(&id) {
                Some(OpenEditor::Code(code)) => {
                    if let Some(sel) = code.selected_text() {
                        self.internal_clipboard = sel.clone();
                        ctx.copy_text(sel);
                    }
                }
                Some(OpenEditor::PixelArt(pa)) => {
                    pa.copy_selection();
                }
                _ => {}
            }
        }
    }

    fn edit_paste(&mut self) {
        if let Some(id) = self.active_editor_id {
            match self.editors.get_mut(&id) {
                Some(OpenEditor::Code(code)) => {
                    let clip = read_system_clipboard_text(&self.internal_clipboard);
                    if !clip.is_empty() {
                        self.internal_clipboard = clip.clone();
                        code.paste_text(&clip);
                    }
                }
                Some(OpenEditor::PixelArt(pa)) => {
                    pa.paste_selection();
                }
                _ => {}
            }
        }
    }

    fn edit_select_all(&mut self, ctx: &Context) {
        if let Some(id) = self.active_editor_id {
            match self.editors.get_mut(&id) {
                Some(OpenEditor::Code(code)) => {
                    code.select_all(ctx);
                }
                Some(OpenEditor::PixelArt(pa)) => {
                    pa.select_all();
                }
                _ => {}
            }
        }
    }

    fn is_dock_tab_open(&self, tab: &DockTab) -> bool {
        is_dock_tab_open(&self.dock_state, tab)
    }

    fn toggle_dock_tab(&mut self, tab: DockTab) {
        toggle_dock_tab(&mut self.dock_state, tab);
    }

    fn focus_or_open_dock_tab(&mut self, tab: DockTab) {
        open_dock_tab(&mut self.dock_state, tab);
    }

    fn reset_default_layout(&mut self) {
        let mut center_tabs = vec![DockTab::Welcome];
        let mut editor_ids: Vec<u64> = self.editors.keys().copied().collect();
        editor_ids.sort_unstable();
        for id in editor_ids {
            center_tabs.push(DockTab::Editor(id));
        }

        self.dock_state = build_default_dock_state(center_tabs);
        if let Some(id) = self.active_editor_id {
            if let Some(loc) = self.dock_state.find_tab(&DockTab::Editor(id)) {
                self.dock_state.set_active_tab(loc);
            }
        }
    }

    fn lint_active_python(&mut self) {
        if let Some(id) = self.active_editor_id {
            if let Some(OpenEditor::Code(code)) = self.editors.get(&id) {
                if code.is_python() {
                    self.runner.lint_file_async(
                        code.path.clone(),
                        self.project_dir.as_deref(),
                        true,
                    );
                }
            }
        }
    }

    fn handle_global_shortcuts(&mut self, ctx: &Context) {
        let (ctrl, shift, f1, f5, f6, f7, f9, f10, key_n, key_o, key_s, key_w, key_e, key_q, key_r) =
            ctx.input(|i| {
                let ctrl = i.modifiers.ctrl || i.modifiers.mac_cmd;
                let shift = i.modifiers.shift;
                (
                    ctrl,
                    shift,
                    i.key_pressed(egui::Key::F1),
                    i.key_pressed(egui::Key::F5),
                    i.key_pressed(egui::Key::F6),
                    i.key_pressed(egui::Key::F7),
                    i.key_pressed(egui::Key::F9),
                    i.key_pressed(egui::Key::F10),
                    i.key_pressed(egui::Key::N),
                    i.key_pressed(egui::Key::O),
                    i.key_pressed(egui::Key::S),
                    i.key_pressed(egui::Key::W),
                    i.key_pressed(egui::Key::E),
                    i.key_pressed(egui::Key::Q),
                    i.key_pressed(egui::Key::R),
                )
            });

        // Function keys work anywhere in the studio
        if f1 {
            self.show_shortcuts_modal = !self.show_shortcuts_modal;
        }
        if f5 {
            if ctrl && shift {
                if self.runner.state != RunState::Stopped {
                    let was_debug = self.runner.state == RunState::Debugging;
                    self.launch_project(was_debug);
                }
            } else if shift {
                if self.runner.state != RunState::Stopped {
                    self.runner.stop();
                    self.ipc.disconnect();
                }
            } else if ctrl {
                self.launch_project(true);
            } else if self.ipc.connected && self.inspector.paused {
                self.ipc.send(IpcCommand::Resume);
            } else if self.runner.state == RunState::Stopped {
                self.launch_project(false);
            } else {
                let was_debug = self.runner.state == RunState::Debugging;
                self.launch_project(was_debug);
            }
        }
        if f6 {
            self.launch_project(true);
        }
        if f7 {
            self.lint_active_python();
        }
        if f9 && self.ipc.connected {
            if self.inspector.paused {
                self.ipc.send(IpcCommand::Resume);
            } else {
                self.ipc.send(IpcCommand::Pause);
            }
        }
        if f10 && self.ipc.connected {
            self.ipc.send(IpcCommand::StepFrame(1));
        }

        // Ctrl-based IDE shortcuts
        if ctrl {
            if key_o {
                self.trigger_open_project_dialog(ctx);
            } else if key_n && shift {
                self.show_new_project = true;
            } else if key_n && !shift && self.project_dir.is_some() {
                self.open_new_file_modal(NewFileKind::Python);
            } else if key_s && shift {
                self.save_all_editors();
            } else if key_w && shift {
                self.request_close_project();
            } else if key_w {
                self.close_active_editor();
            } else if key_e {
                self.export_wizard.open = true;
            } else if key_r && !shift {
                self.refresh_tree();
            } else if key_q {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
    }

    fn handle_frameless_resize(&self, ctx: &Context) {
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if is_maximized {
            return;
        }
        let screen = ctx.screen_rect();
        // Subtle 1px outer frame border for frameless window
        ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::new("frameless_window_border"),
        ))
        .rect_stroke(screen, 0.0, Stroke::new(1.0_f32, theme::BORDER_STRONG));

        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            return;
        };
        let margin = 5.0;
        let top_margin = 3.0;
        let left = pos.x <= screen.left() + margin;
        let right = pos.x >= screen.right() - margin;
        let top = pos.y <= screen.top() + top_margin;
        let bottom = pos.y >= screen.bottom() - margin;

        use egui::viewport::ResizeDirection;
        let dir = match (left, right, top, bottom) {
            (true, false, true, false) => Some((ResizeDirection::NorthWest, egui::CursorIcon::ResizeNwSe)),
            (false, true, true, false) => Some((ResizeDirection::NorthEast, egui::CursorIcon::ResizeNeSw)),
            (true, false, false, true) => Some((ResizeDirection::SouthWest, egui::CursorIcon::ResizeNeSw)),
            (false, true, false, true) => Some((ResizeDirection::SouthEast, egui::CursorIcon::ResizeNwSe)),
            (true, false, false, false) => Some((ResizeDirection::West, egui::CursorIcon::ResizeHorizontal)),
            (false, true, false, false) => Some((ResizeDirection::East, egui::CursorIcon::ResizeHorizontal)),
            (false, false, true, false) => Some((ResizeDirection::North, egui::CursorIcon::ResizeVertical)),
            (false, false, false, true) => Some((ResizeDirection::South, egui::CursorIcon::ResizeVertical)),
            _ => None,
        };

        if let Some((resize_dir, cursor)) = dir {
            ctx.set_cursor_icon(cursor);
            if ctx.input(|i| i.pointer.primary_pressed()) {
                ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(resize_dir));
            }
        }
    }

    fn top_menu_bar(&mut self, ctx: &Context) {
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        let has_project = self.project_dir.is_some();
        let active_is_pixel = self
            .active_editor_id
            .and_then(|id| self.editors.get(&id))
            .map(|ed| matches!(ed, OpenEditor::PixelArt(_)))
            .unwrap_or(false);
        let active_is_code = self
            .active_editor_id
            .and_then(|id| self.editors.get(&id))
            .map(|ed| matches!(ed, OpenEditor::Code(_)))
            .unwrap_or(false);
        let active_is_python = self
            .active_editor_id
            .and_then(|id| self.editors.get(&id))
            .map(|ed| matches!(ed, OpenEditor::Code(c) if c.is_python()))
            .unwrap_or(false);
        let active_saveable = self
            .active_editor_id
            .and_then(|id| self.editors.get(&id))
            .map(|ed| {
                matches!(
                    ed,
                    OpenEditor::Code(_)
                        | OpenEditor::Fpg(_)
                        | OpenEditor::PixelArt(_)
                        | OpenEditor::Tilemap(_)
                        | OpenEditor::Scene3D(_)
                        | OpenEditor::UiEditor(_)
                )
            })
            .unwrap_or(false);
        let active_path = self
            .active_editor_id
            .and_then(|id| self.editors.get(&id))
            .and_then(|ed| ed.path().map(Path::to_path_buf));
        let can_undo = self
            .active_editor_id
            .and_then(|id| self.editors.get(&id))
            .map(|ed| match ed {
                OpenEditor::Code(c) => c.can_undo(),
                OpenEditor::PixelArt(p) => p.canvas.can_undo(),
                _ => false,
            })
            .unwrap_or(false);
        let can_redo = self
            .active_editor_id
            .and_then(|id| self.editors.get(&id))
            .map(|ed| match ed {
                OpenEditor::Code(c) => c.can_redo(),
                OpenEditor::PixelArt(p) => p.canvas.can_redo(),
                _ => false,
            })
            .unwrap_or(false);
        let can_paste_pixel = self
            .active_editor_id
            .and_then(|id| self.editors.get(&id))
            .map(|ed| matches!(ed, OpenEditor::PixelArt(p) if p.has_clipboard()))
            .unwrap_or(false);

        egui::TopBottomPanel::top("top_menu_bar")
            .exact_height(36.0)
            .frame(
                Frame::none()
                    .fill(theme::BG_BASE)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .inner_margin(Margin::symmetric(10.0, 4.0)),
            )
            .show(ctx, |ui| {
                let bar_rect = ui.max_rect();
                let mut after_menus_x = bar_rect.left();

                // Left: Top-level dropdown menus (larger, clean typography)
                ui.horizontal_centered(|ui| {
                    ui.scope(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        ui.spacing_mut().button_padding = egui::vec2(8.0, 4.0);
                        let menu_label = |text: &str| {
                            egui::RichText::new(text)
                                .size(14.5)
                                .color(Color32::from_rgb(0xC9, 0xD1, 0xD9))
                        };

                        egui::menu::bar(ui, |ui| {
                            // FILE MENU
                            ui.menu_button(menu_label("File"), |ui| {
                                ui.set_min_width(235.0);
                                if ui
                                    .add(
                                        egui::Button::new("New Project…")
                                            .shortcut_text("Ctrl+Shift+N"),
                                    )
                                    .clicked()
                                {
                                    self.show_new_project = true;
                                    ui.close_menu();
                                }
                                if ui
                                    .add(
                                        egui::Button::new("Open Project…").shortcut_text("Ctrl+O"),
                                    )
                                    .clicked()
                                {
                                    self.trigger_open_project_dialog(ctx);
                                    ui.close_menu();
                                }

                                let valid_recents: Vec<PathBuf> = self
                                    .studio_state
                                    .recent_projects
                                    .iter()
                                    .filter(|p| p.join("divyr.toml").is_file())
                                    .cloned()
                                    .collect();
                                if !valid_recents.is_empty() {
                                    ui.menu_button("Open Recent", |ui| {
                                        ui.set_min_width(220.0);
                                        for path in valid_recents {
                                            let name = path
                                                .file_name()
                                                .map(|s| s.to_string_lossy().to_string())
                                                .unwrap_or_else(|| path.display().to_string());
                                            if ui
                                                .button(&name)
                                                .on_hover_text(path.display().to_string())
                                                .clicked()
                                            {
                                                let _ = self.open_project(path);
                                                ui.close_menu();
                                            }
                                        }
                                        ui.separator();
                                        if ui.button("Clear Recent").clicked() {
                                            self.studio_state.recent_projects.clear();
                                            self.studio_state.save_default();
                                            ui.close_menu();
                                        }
                                    });
                                }

                                if let Some(root) = detect_workspace_root() {
                                    let examples_dir = root.join("examples");
                                    if let Ok(rd) = std::fs::read_dir(&examples_dir) {
                                        let mut examples: Vec<(String, PathBuf)> = rd
                                            .flatten()
                                            .filter_map(|e| {
                                                let p = e.path();
                                                if p.join("divyr.toml").is_file() {
                                                    Some((
                                                        e.file_name()
                                                            .to_string_lossy()
                                                            .to_string(),
                                                        p,
                                                    ))
                                                } else {
                                                    None
                                                }
                                            })
                                            .collect();
                                        examples.sort_by(|a, b| a.0.cmp(&b.0));
                                        if !examples.is_empty() {
                                            ui.menu_button("Open Example", |ui| {
                                                for (name, path) in examples {
                                                    if ui.button(name).clicked() {
                                                        let _ = self.open_project(path);
                                                        ui.close_menu();
                                                    }
                                                }
                                            });
                                        }
                                    }
                                }

                                ui.separator();

                                ui.add_enabled_ui(has_project, |ui| {
                                    ui.menu_button("New File", |ui| {
                                        ui.set_min_width(220.0);
                                        if ui
                                            .add(
                                                egui::Button::new("Python Script (.py)…")
                                                    .shortcut_text("Ctrl+N"),
                                            )
                                            .clicked()
                                        {
                                            self.open_new_file_modal(NewFileKind::Python);
                                            ui.close_menu();
                                        }
                                        if ui.button("FPG Sprite Library (.dfpg)…").clicked() {
                                            self.new_fpg_name = "sprites".to_string();
                                            self.new_fpg_error.clear();
                                            self.show_new_fpg_modal = true;
                                            ui.close_menu();
                                        }
                                        if ui.button("Pixel Art Image (.png)…").clicked() {
                                            self.open_new_image_modal();
                                            ui.close_menu();
                                        }
                                        if ui.button("Tilemap (.tilemap.json)…").clicked() {
                                            self.open_new_tilemap_modal();
                                            ui.close_menu();
                                        }
                                        if ui.button("UI Layout (.dui)…").clicked() {
                                            self.open_new_file_modal(NewFileKind::UiLayout);
                                            ui.close_menu();
                                        }
                                        if ui.button("UI Stylesheet (.dcss)…").clicked() {
                                            self.open_new_file_modal(NewFileKind::UiStyle);
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui.button("GLSL Vertex Shader (.vs)…").clicked() {
                                            self.open_new_file_modal(NewFileKind::ShaderVert);
                                            ui.close_menu();
                                        }
                                        if ui.button("GLSL Fragment Shader (.fs)…").clicked() {
                                            self.open_new_file_modal(NewFileKind::ShaderFrag);
                                            ui.close_menu();
                                        }
                                        if ui.button("3D Scene (.scene.json)…").clicked() {
                                            self.open_new_file_modal(NewFileKind::Scene3D);
                                            ui.close_menu();
                                        }
                                        ui.separator();
                                        if ui.button("JSON Data File (.json)…").clicked() {
                                            self.open_new_file_modal(NewFileKind::Json);
                                            ui.close_menu();
                                        }
                                        if ui.button("Blank Text File…").clicked() {
                                            self.open_new_file_modal(NewFileKind::PlainText);
                                            ui.close_menu();
                                        }
                                    });
                                });

                                ui.separator();

                                if ui
                                    .add_enabled(
                                        active_saveable,
                                        egui::Button::new("Save").shortcut_text("Ctrl+S"),
                                    )
                                    .clicked()
                                {
                                    self.save_active_editor();
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        !self.editors.is_empty(),
                                        egui::Button::new("Save All")
                                            .shortcut_text("Ctrl+Shift+S"),
                                    )
                                    .clicked()
                                {
                                    self.save_all_editors();
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        active_is_pixel,
                                        egui::Button::new("Save Image As…"),
                                    )
                                    .clicked()
                                {
                                    self.trigger_pixel_save_as(ctx);
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        self.active_editor_id.is_some(),
                                        egui::Button::new("Close Tab").shortcut_text("Ctrl+W"),
                                    )
                                    .clicked()
                                {
                                    self.close_active_editor();
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        has_project,
                                        egui::Button::new("Close Project")
                                            .shortcut_text("Ctrl+Shift+W"),
                                    )
                                    .clicked()
                                {
                                    self.request_close_project();
                                    ui.close_menu();
                                }

                                ui.separator();

                                if ui
                                    .add_enabled(
                                        has_project,
                                        egui::Button::new("Project Settings (divyr.toml)…"),
                                    )
                                    .clicked()
                                {
                                    self.settings_draft = self.manifest.clone();
                                    self.settings_new_dep.clear();
                                    self.settings_status.clear();
                                    self.show_settings_modal = true;
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        has_project,
                                        egui::Button::new("Export Project…")
                                            .shortcut_text("Ctrl+E"),
                                    )
                                    .clicked()
                                {
                                    self.export_wizard.open = true;
                                    ui.close_menu();
                                }

                                ui.separator();

                                if ui
                                    .add(egui::Button::new("Quit").shortcut_text("Ctrl+Q"))
                                    .clicked()
                                {
                                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    ui.close_menu();
                                }
                            });

                            // EDIT MENU
                            ui.menu_button(menu_label("Edit"), |ui| {
                                ui.set_min_width(210.0);
                                if ui
                                    .add_enabled(
                                        can_undo,
                                        egui::Button::new("Undo").shortcut_text("Ctrl+Z"),
                                    )
                                    .clicked()
                                {
                                    self.edit_undo();
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        can_redo,
                                        egui::Button::new("Redo").shortcut_text("Ctrl+Y"),
                                    )
                                    .clicked()
                                {
                                    self.edit_redo();
                                    ui.close_menu();
                                }

                                ui.separator();

                                let can_clipboard = active_is_code || active_is_pixel;
                                if ui
                                    .add_enabled(
                                        can_clipboard,
                                        egui::Button::new("Cut").shortcut_text("Ctrl+X"),
                                    )
                                    .clicked()
                                {
                                    self.edit_cut(ctx);
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        can_clipboard,
                                        egui::Button::new("Copy").shortcut_text("Ctrl+C"),
                                    )
                                    .clicked()
                                {
                                    self.edit_copy(ctx);
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        active_is_code || can_paste_pixel,
                                        egui::Button::new("Paste").shortcut_text("Ctrl+V"),
                                    )
                                    .clicked()
                                {
                                    self.edit_paste();
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        can_clipboard,
                                        egui::Button::new("Select All").shortcut_text("Ctrl+A"),
                                    )
                                    .clicked()
                                {
                                    self.edit_select_all(ctx);
                                    ui.close_menu();
                                }

                                ui.separator();

                                if ui
                                    .add_enabled(
                                        active_path.is_some() && has_project,
                                        egui::Button::new(
                                            egui::RichText::new("Delete Active File…")
                                                .color(theme::DANGER),
                                        ),
                                    )
                                    .clicked()
                                {
                                    if let Some(p) = active_path.clone() {
                                        self.delete_error.clear();
                                        self.pending_delete_path = Some(p);
                                    }
                                    ui.close_menu();
                                }
                            });

                            // PROJECT / RUN MENU
                            ui.menu_button(menu_label("Project"), |ui| {
                                ui.set_min_width(235.0);
                                let running = self.runner.state != RunState::Stopped;
                                if ui
                                    .add_enabled(
                                        has_project,
                                        egui::Button::new("▶ Run Game").shortcut_text("F5"),
                                    )
                                    .clicked()
                                {
                                    self.launch_project(false);
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        has_project,
                                        egui::Button::new("🐞 Debug Game (IPC)")
                                            .shortcut_text("F6"),
                                    )
                                    .clicked()
                                {
                                    self.launch_project(true);
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        running,
                                        egui::Button::new("↻ Restart Game")
                                            .shortcut_text("Ctrl+Shift+F5"),
                                    )
                                    .clicked()
                                {
                                    let was_debug = self.runner.state == RunState::Debugging;
                                    self.launch_project(was_debug);
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        running,
                                        egui::Button::new("■ Stop Game")
                                            .shortcut_text("Shift+F5"),
                                    )
                                    .clicked()
                                {
                                    self.runner.stop();
                                    self.ipc.disconnect();
                                    ui.close_menu();
                                }

                                ui.separator();

                                let pause_lbl = if self.inspector.paused {
                                    "▶ Resume (IPC)"
                                } else {
                                    "⏸ Pause (IPC)"
                                };
                                if ui
                                    .add_enabled(
                                        self.ipc.connected,
                                        egui::Button::new(pause_lbl).shortcut_text("F9"),
                                    )
                                    .clicked()
                                {
                                    if self.inspector.paused {
                                        self.ipc.send(IpcCommand::Resume);
                                    } else {
                                        self.ipc.send(IpcCommand::Pause);
                                    }
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        self.ipc.connected,
                                        egui::Button::new("⏭ Step Frame").shortcut_text("F10"),
                                    )
                                    .clicked()
                                {
                                    self.ipc.send(IpcCommand::StepFrame(1));
                                    ui.close_menu();
                                }

                                ui.separator();

                                if ui
                                    .add_enabled(
                                        active_is_python,
                                        egui::Button::new("Lint Active Python File")
                                            .shortcut_text("F7"),
                                    )
                                    .clicked()
                                {
                                    self.lint_active_python();
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        has_project,
                                        egui::Button::new("Refresh File Explorer")
                                            .shortcut_text("Ctrl+R"),
                                    )
                                    .clicked()
                                {
                                    self.refresh_tree();
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        has_project,
                                        egui::Button::new("Project Settings…"),
                                    )
                                    .clicked()
                                {
                                    self.settings_draft = self.manifest.clone();
                                    self.settings_new_dep.clear();
                                    self.settings_status.clear();
                                    self.show_settings_modal = true;
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        has_project,
                                        egui::Button::new("Export Executable / .deb…")
                                            .shortcut_text("Ctrl+E"),
                                    )
                                    .clicked()
                                {
                                    self.export_wizard.open = true;
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui
                                    .add_enabled(
                                        has_project,
                                        egui::Button::new("Close Project")
                                            .shortcut_text("Ctrl+Shift+W"),
                                    )
                                    .clicked()
                                {
                                    self.request_close_project();
                                    ui.close_menu();
                                }
                            });

                            // TOOLS MENU
                            ui.menu_button(menu_label("Tools"), |ui| {
                                ui.set_min_width(220.0);
                                if ui.button("🎵 Retro SFX Synthesizer").clicked() {
                                    self.open_sfx_synth();
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui
                                    .add_enabled(
                                        has_project,
                                        egui::Button::new("New FPG Sprite Library…"),
                                    )
                                    .clicked()
                                {
                                    self.new_fpg_name = "sprites".to_string();
                                    self.new_fpg_error.clear();
                                    self.show_new_fpg_modal = true;
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        has_project,
                                        egui::Button::new("New Pixel Art Image…"),
                                    )
                                    .clicked()
                                {
                                    self.open_new_image_modal();
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(has_project, egui::Button::new("New Tilemap…"))
                                    .clicked()
                                {
                                    self.open_new_tilemap_modal();
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui
                                    .add_enabled(
                                        has_project,
                                        egui::Button::new("Import 3D Model (.glb/.gltf/.obj)…"),
                                    )
                                    .clicked()
                                {
                                    let start = self
                                        .project_dir
                                        .as_ref()
                                        .map(|d| d.join("assets/models"))
                                        .filter(|d| d.is_dir())
                                        .or_else(|| self.project_dir.clone())
                                        .or_else(|| self.default_browse_dir());
                                    self.dialogs.pick_file(
                                        DialogPurpose::ImportModel3D,
                                        "Import 3D Model into Project",
                                        start,
                                        "3D Models",
                                        &["glb", "gltf", "obj"],
                                        ctx.clone(),
                                    );
                                    ui.close_menu();
                                }
                                if ui
                                    .add_enabled(
                                        has_project,
                                        egui::Button::new("Open GLSL Shader…"),
                                    )
                                    .clicked()
                                {
                                    let start = self
                                        .project_dir
                                        .as_ref()
                                        .map(|d| d.join("assets/shaders"))
                                        .filter(|d| d.is_dir())
                                        .or_else(|| self.project_dir.clone())
                                        .or_else(|| self.default_browse_dir());
                                    self.dialogs.pick_file(
                                        DialogPurpose::PickShader,
                                        "Open GLSL Shader File",
                                        start,
                                        "GLSL Shaders",
                                        &["glsl", "vs", "fs", "vert", "frag"],
                                        ctx.clone(),
                                    );
                                    ui.close_menu();
                                }
                            });

                            // VIEW MENU
                            ui.menu_button(menu_label("View"), |ui| {
                                ui.set_min_width(215.0);
                                for (label, tab) in [
                                    ("Project Explorer", DockTab::Explorer),
                                    ("Console", DockTab::Console),
                                    ("Live Debugger", DockTab::Inspector),
                                    ("Welcome Screen", DockTab::Welcome),
                                ] {
                                    let open = self.is_dock_tab_open(&tab);
                                    if dock_panel_menu_item(ui, label, open).clicked() {
                                        self.toggle_dock_tab(tab);
                                        ui.close_menu();
                                    }
                                }
                                ui.separator();
                                if ui.button("Clear Console").clicked() {
                                    self.console.clear();
                                    ui.close_menu();
                                }
                                if ui.button("Reset Default Layout").clicked() {
                                    self.reset_default_layout();
                                    ui.close_menu();
                                }
                            });

                            // HELP MENU
                            ui.menu_button(menu_label("Help"), |ui| {
                                ui.set_min_width(210.0);
                                if ui
                                    .add(
                                        egui::Button::new("Keyboard Shortcuts…")
                                            .shortcut_text("F1"),
                                    )
                                    .clicked()
                                {
                                    self.show_shortcuts_modal = true;
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("About Divyr Studio…").clicked() {
                                    self.show_about_modal = true;
                                    ui.close_menu();
                                }
                            });

                            after_menus_x = ui.cursor().left() + 8.0;
                        });
                    });
                });

                // Exact right region for Minimize, Maximize/Restore, and Close buttons
                let controls_w = 24.0 * 3.0 + 8.0 * 2.0 + 4.0;
                let controls_x = (bar_rect.right() - controls_w).max(after_menus_x);

                // Middle draggable titlebar region (between menus and window controls)
                if controls_x > after_menus_x + 4.0 {
                    let drag_rect = egui::Rect::from_min_max(
                        egui::pos2(after_menus_x, bar_rect.top()),
                        egui::pos2(controls_x - 4.0, bar_rect.bottom()),
                    );
                    let drag_resp = ui.interact(
                        drag_rect,
                        ui.id().with("top_titlebar_drag"),
                        egui::Sense::click_and_drag(),
                    );
                    if drag_resp.drag_started_by(egui::PointerButton::Primary) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    if drag_resp.double_clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                    }
                }

                // Right: Antigravity-style circular Minimize, Maximize/Restore, Close buttons
                let controls_rect = egui::Rect::from_min_max(
                    egui::pos2(controls_x, bar_rect.top()),
                    bar_rect.max,
                );
                ui.allocate_new_ui(
                    egui::UiBuilder::new()
                        .max_rect(controls_rect)
                        .layout(egui::Layout::left_to_right(egui::Align::Center)),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;

                        if window_control_circle(ui, WindowControlKind::Minimize)
                            .on_hover_text("Minimize")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                        if window_control_circle(
                            ui,
                            if is_maximized {
                                WindowControlKind::Restore
                            } else {
                                WindowControlKind::Maximize
                            },
                        )
                        .on_hover_text(if is_maximized { "Restore" } else { "Maximize" })
                        .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                        }
                        if window_control_circle(ui, WindowControlKind::Close)
                            .on_hover_text("Close")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                    },
                );
            });
    }

    fn top_header_bar(&mut self, ctx: &Context) {
        egui::TopBottomPanel::top("top_header")
            .exact_height(42.0)
            .frame(
                Frame::none()
                    .fill(theme::BG_PANEL)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .inner_margin(Margin::symmetric(12.0, 5.0)),
            )
            .show(ctx, |ui| {
                let bar_rect = ui.max_rect();
                let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));

                // Left side: Brand + clean project breadcrumb (no demo dropdown)
                ui.horizontal_centered(|ui| {
                    Frame::none()
                        .fill(Color32::from_rgba_unmultiplied(0x63, 0x66, 0xF1, 36))
                        .stroke(Stroke::new(
                            1.0_f32,
                            Color32::from_rgba_unmultiplied(0x63, 0x66, 0xF1, 110),
                        ))
                        .rounding(6.0)
                        .inner_margin(Margin::symmetric(7.0, 2.5))
                        .show(ui, |ui| {
                            ui.label(
                                egui::RichText::new("DIVYR")
                                    .strong()
                                    .size(11.5)
                                    .color(theme::ACCENT_HOVER),
                            );
                        });
                    ui.label(
                        egui::RichText::new("STUDIO")
                            .strong()
                            .size(11.5)
                            .color(theme::TEXT_SECONDARY),
                    );

                    if let Some(m) = &self.manifest {
                        ui.label(
                            egui::RichText::new("/")
                                .size(13.0)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.label(
                            egui::RichText::new(&m.project.name)
                                .size(13.0)
                                .color(theme::TEXT_PRIMARY),
                        );
                        let mode_lbl = m.project.effective_mode().to_uppercase();
                        let mode_col = match m.project.effective_mode() {
                            "3d" => Color32::from_rgb(0x2D, 0xD4, 0xBF),
                            "2.5d" => theme::PURPLE,
                            _ => theme::INFO,
                        };
                        theme::badge(ui, &mode_lbl, mode_col);
                    }
                });

                // Exact horizontal center: Refined Run / Debug segmented toolbar
                let center_rect = egui::Rect::from_center_size(
                    bar_rect.center(),
                    egui::vec2((bar_rect.width() - 360.0).max(200.0), bar_rect.height()),
                );
                ui.allocate_new_ui(
                    egui::UiBuilder::new()
                        .max_rect(center_rect)
                        .layout(egui::Layout::centered_and_justified(
                            egui::Direction::LeftToRight,
                        )),
                    |ui| {
                        ui.horizontal_centered(|ui| {
                            // Measure & center inner segmented group
                            let est_w = if self.runner.state == RunState::Stopped {
                                178.0
                            } else if self.ipc.connected {
                                330.0
                            } else {
                                174.0
                            };
                            let left_pad = ((ui.available_width() - est_w) * 0.5).max(0.0);
                            ui.add_space(left_pad);

                            Frame::none()
                                .fill(Color32::from_rgb(0x0E, 0x12, 0x1B))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgb(0x25, 0x2D, 0x3F)))
                                .rounding(9.0)
                                .inner_margin(Margin::symmetric(4.0, 3.0))
                                .show(ui, |ui| {
                                    ui.spacing_mut().item_spacing.x = 4.0;
                                    ui.horizontal(|ui| {
                                        if self.runner.state == RunState::Stopped {
                                            ui.add_enabled_ui(self.project_dir.is_some(), |ui| {
                                                if modern_action_btn(
                                                    ui,
                                                    "▶",
                                                    "Play",
                                                    Color32::from_rgb(0x34, 0xD3, 0x99),
                                                    Color32::from_rgb(0x11, 0x27, 0x22),
                                                    Color32::from_rgb(0x1E, 0x52, 0x45),
                                                )
                                                .on_hover_text("Run Game (F5)")
                                                .clicked()
                                                {
                                                    self.launch_project(false);
                                                }
                                                if modern_action_btn(
                                                    ui,
                                                    "◈",
                                                    "Debug",
                                                    Color32::from_rgb(0x7D, 0xD3, 0xFC),
                                                    Color32::from_rgb(0x14, 0x22, 0x36),
                                                    Color32::from_rgb(0x24, 0x46, 0x6E),
                                                )
                                                .on_hover_text("Debug Game with Live IPC (F6)")
                                                .clicked()
                                                {
                                                    self.launch_project(true);
                                                }
                                            });
                                        } else {
                                            if modern_action_btn(
                                                ui,
                                                "↻",
                                                "Restart",
                                                Color32::from_rgb(0x93, 0xC5, 0xFD),
                                                Color32::from_rgb(0x16, 0x1E, 0x2E),
                                                Color32::from_rgb(0x2B, 0x3A, 0x55),
                                            )
                                            .on_hover_text("Restart Game (Ctrl+Shift+F5)")
                                            .clicked()
                                            {
                                                let was_debug =
                                                    self.runner.state == RunState::Debugging;
                                                self.launch_project(was_debug);
                                            }
                                            if self.ipc.connected {
                                                if self.inspector.paused {
                                                    if modern_action_btn(
                                                        ui,
                                                        "▶",
                                                        "Resume",
                                                        Color32::from_rgb(0x34, 0xD3, 0x99),
                                                        Color32::from_rgb(0x11, 0x27, 0x22),
                                                        Color32::from_rgb(0x1E, 0x52, 0x45),
                                                    )
                                                    .on_hover_text("Resume Game (F5 / F9)")
                                                    .clicked()
                                                    {
                                                        self.ipc.send(IpcCommand::Resume);
                                                    }
                                                } else if modern_action_btn(
                                                    ui,
                                                    "⏸",
                                                    "Pause",
                                                    Color32::from_rgb(0xFC, 0xD3, 0x4D),
                                                    Color32::from_rgb(0x28, 0x21, 0x13),
                                                    Color32::from_rgb(0x5B, 0x46, 0x1B),
                                                )
                                                .on_hover_text("Pause Game (F9)")
                                                .clicked()
                                                {
                                                    self.ipc.send(IpcCommand::Pause);
                                                }
                                                if modern_action_btn(
                                                    ui,
                                                    "⏭",
                                                    "Step",
                                                    Color32::from_rgb(0x67, 0xE8, 0xF9),
                                                    Color32::from_rgb(0x13, 0x24, 0x2D),
                                                    Color32::from_rgb(0x22, 0x4B, 0x5E),
                                                )
                                                .on_hover_text("Step 1 Frame (F10)")
                                                .clicked()
                                                {
                                                    self.ipc.send(IpcCommand::StepFrame(1));
                                                }
                                            }
                                            if modern_action_btn(
                                                ui,
                                                "■",
                                                "Stop",
                                                Color32::from_rgb(0xFC, 0xA5, 0xA5),
                                                Color32::from_rgb(0x2C, 0x16, 0x1B),
                                                Color32::from_rgb(0x6B, 0x26, 0x33),
                                            )
                                            .on_hover_text("Stop Game (Shift+F5)")
                                            .clicked()
                                            {
                                                self.runner.stop();
                                                self.ipc.disconnect();
                                            }
                                        }
                                    });
                                });
                        });
                    },
                );

                // Make the empty right side of the header bar draggable too (never overlapping Play/Debug)
                let right_drag_start = (bar_rect.center().x + 190.0).min(bar_rect.right());
                if bar_rect.right() - right_drag_start > 24.0 {
                    let right_drag_rect = egui::Rect::from_min_max(
                        egui::pos2(right_drag_start, bar_rect.top()),
                        bar_rect.max,
                    );
                    let rdrag = ui.interact(
                        right_drag_rect,
                        ui.id().with("top_header_right_drag"),
                        egui::Sense::click_and_drag(),
                    );
                    if rdrag.drag_started_by(egui::PointerButton::Primary) {
                        ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                    }
                    if rdrag.double_clicked() {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                    }
                }
            });
    }

    fn bottom_status_bar(&mut self, ctx: &Context) {
        egui::TopBottomPanel::bottom("bottom_status")
            .exact_height(26.0)
            .frame(
                Frame::none()
                    .fill(theme::BG_BASE)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .inner_margin(Margin::symmetric(12.0, 3.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal_centered(|ui| {
                    let (dot_col, state_text) = match self.runner.state {
                        RunState::Stopped => (theme::TEXT_MUTED, "Idle"),
                        RunState::Running => (theme::SUCCESS, "Running"),
                        RunState::Debugging => {
                            if self.ipc.connected {
                                (theme::ACCENT_HOVER, "Debugging (IPC)")
                            } else {
                                (theme::WARNING, "Debugging (connecting...)")
                            }
                        }
                    };
                    ui.label(egui::RichText::new("●").color(dot_col).size(11.0));
                    ui.label(egui::RichText::new(state_text).color(theme::TEXT_SECONDARY).size(11.5));

                    if let Some(tel) = &self.inspector.telemetry {
                        if self.ipc.connected {
                            ui.separator();
                            theme::badge(ui, &format!("{:.0} FPS", tel.fps), theme::SUCCESS);
                        }
                    }

                    if let Some(id) = self.active_editor_id {
                        if let Some(ed) = self.editors.get(&id) {
                            ui.separator();
                            let display_path = match ed {
                                OpenEditor::UiEditor(ui_ed) => Some(ui_ed.active_file_path()),
                                other => other.path(),
                            };
                            if let Some(p) = display_path {
                                ui.label(
                                    egui::RichText::new(p.display().to_string())
                                        .color(theme::TEXT_MUTED)
                                        .size(11.0),
                                );
                            }
                            if let OpenEditor::Code(code) = ed {
                                ui.separator();
                                ui.label(
                                    egui::RichText::new(format!(
                                        "Ln {}, Col {}",
                                        code.cursor_line, code.cursor_col
                                    ))
                                    .monospace()
                                    .color(theme::TEXT_SECONDARY)
                                    .size(11.0),
                                );
                            }
                        }
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let uv_col = if self.runner.uv_available {
                            theme::SUCCESS
                        } else {
                            theme::WARNING
                        };
                        ui.label(
                            egui::RichText::new(if self.runner.uv_available {
                                "uv: ready"
                            } else {
                                "uv: missing"
                            })
                            .color(uv_col)
                            .size(11.0),
                        );
                        ui.separator();
                        ui.label(
                            egui::RichText::new(if self.runner.ruff_available {
                                "ruff: ready"
                            } else {
                                "ruff: n/a"
                            })
                            .color(theme::TEXT_MUTED)
                            .size(11.0),
                        );
                    });
                });
            });
    }

    fn show_modals(&mut self, ctx: &Context) {
        // New Project Modal
        if self.show_new_project {
            let mut open = self.show_new_project;
            egui::Window::new("New Divyr Project")
                .open(&mut open)
                .collapsible(false)
                .default_width(420.0)
                .show(ctx, |ui| {
                    egui::Grid::new("new_proj_grid")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Project Name:");
                            ui.text_edit_singleline(&mut self.new_proj_name);
                            ui.end_row();

                            ui.label("Parent Folder:");
                            ui.horizontal(|ui| {
                                ui.text_edit_singleline(&mut self.new_proj_parent);
                                if ui.button("Browse…").clicked() {
                                    let start = PathBuf::from(self.new_proj_parent.trim());
                                    let start_opt = if start.is_dir() {
                                        Some(start)
                                    } else {
                                        self.default_browse_dir()
                                    };
                                    self.dialogs.pick_folder(
                                        DialogPurpose::PickNewProjectParent,
                                        "Select Parent Folder",
                                        start_opt,
                                        ctx.clone(),
                                    );
                                }
                            });
                            ui.end_row();

                            ui.label("Template:");
                            egui::ComboBox::from_id_salt("new_proj_tpl")
                                .selected_text(self.new_proj_template.label())
                                .show_ui(ui, |ui| {
                                    for tpl in [
                                        ProjectTemplate::Blank,
                                        ProjectTemplate::ShmupStarter,
                                        ProjectTemplate::PlatformerStarter,
                                        ProjectTemplate::Platformer25DStarter,
                                        ProjectTemplate::Starter3D,
                                    ] {
                                        ui.selectable_value(&mut self.new_proj_template, tpl, tpl.label());
                                    }
                                });
                            ui.end_row();
                        });

                    if !self.new_proj_error.is_empty() {
                        ui.colored_label(theme::DANGER, &self.new_proj_error);
                    }
                    ui.add_space(8.0);
                    if theme::pill_button(ui, "Create Project", theme::ACCENT, Color32::WHITE).clicked() {
                        let parent = PathBuf::from(self.new_proj_parent.trim());
                        match create_project_from_template(&parent, &self.new_proj_name, self.new_proj_template) {
                            Ok(dir) => {
                                let _ = self.open_project(dir);
                                self.new_proj_error.clear();
                                self.show_new_project = false;
                            }
                            Err(e) => self.new_proj_error = e,
                        }
                    }
                });
            if !open {
                self.show_new_project = false;
            }
        }

        // Visual divyr.toml Settings Modal
        if self.show_settings_modal {
            let mut open = self.show_settings_modal;
            egui::Window::new("Project Settings (divyr.toml)")
                .open(&mut open)
                .collapsible(false)
                .default_width(440.0)
                .show(ctx, |ui| {
                    if let Some(draft) = self.settings_draft.as_mut() {
                        egui::Grid::new("settings_grid")
                            .num_columns(2)
                            .spacing([12.0, 8.0])
                            .show(ui, |ui| {
                                ui.label("Name:");
                                ui.text_edit_singleline(&mut draft.project.name);
                                ui.end_row();

                                ui.label("Version:");
                                ui.text_edit_singleline(&mut draft.project.version);
                                ui.end_row();

                                ui.label("Window Title:");
                                let mut title = draft.project.window_title.clone().unwrap_or_default();
                                if ui.text_edit_singleline(&mut title).changed() {
                                    draft.project.window_title = if title.is_empty() { None } else { Some(title) };
                                }
                                ui.end_row();

                                ui.label("Resolution:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut draft.project.resolution[0]).range(64..=3840));
                                    ui.label("x");
                                    ui.add(egui::DragValue::new(&mut draft.project.resolution[1]).range(64..=2160));
                                });
                                ui.end_row();

                                ui.label("Target FPS:");
                                ui.add(egui::DragValue::new(&mut draft.project.fps).range(15..=240));
                                ui.end_row();

                                ui.label("Display Scale:");
                                ui.add(egui::DragValue::new(&mut draft.project.scale).range(1..=8));
                                ui.end_row();

                                ui.label("Entry Point:");
                                ui.text_edit_singleline(&mut draft.project.entry_point);
                                ui.end_row();

                                ui.label("Render Mode:");
                                let mut cur_mode = draft.project.effective_mode().to_string();
                                egui::ComboBox::from_id_salt("settings_mode_combo")
                                    .selected_text(cur_mode.to_uppercase())
                                    .show_ui(ui, |ui| {
                                        for m in ["2d", "2.5d", "3d"] {
                                            if ui
                                                .selectable_value(
                                                    &mut cur_mode,
                                                    m.to_string(),
                                                    m.to_uppercase(),
                                                )
                                                .changed()
                                            {
                                                draft.project.mode = if cur_mode == "2d" {
                                                    None
                                                } else {
                                                    Some(cur_mode.clone())
                                                };
                                                if cur_mode != "2d" && draft.render3d.is_none() {
                                                    draft.render3d =
                                                        Some(Render3DConfig::default());
                                                }
                                            }
                                        }
                                    });
                                ui.end_row();
                            });

                        if draft.project.effective_mode() != "2d" || draft.render3d.is_some() {
                            let r3d = draft
                                .render3d
                                .get_or_insert_with(Render3DConfig::default);
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new("3D / 2.5D Render Settings (Raylib)")
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.add_space(4.0);
                            egui::Grid::new("settings_render3d_grid")
                                .num_columns(2)
                                .spacing([12.0, 6.0])
                                .show(ui, |ui| {
                                    ui.label("Camera FOV:");
                                    ui.add(
                                        egui::DragValue::new(&mut r3d.fov)
                                            .range(20.0..=120.0)
                                            .speed(0.5)
                                            .suffix("°"),
                                    );
                                    ui.end_row();

                                    ui.label("Clip Near / Far:");
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::DragValue::new(&mut r3d.near)
                                                .range(0.01..=10.0)
                                                .speed(0.01),
                                        );
                                        ui.label("/");
                                        ui.add(
                                            egui::DragValue::new(&mut r3d.far)
                                                .range(10.0..=10000.0)
                                                .speed(5.0),
                                        );
                                    });
                                    ui.end_row();

                                    ui.label("MSAA 4x:");
                                    ui.checkbox(&mut r3d.msaa, "Enable 4x multisample anti-aliasing");
                                    ui.end_row();

                                    ui.label("V-Sync:");
                                    ui.checkbox(&mut r3d.vsync, "Enable vertical sync");
                                    ui.end_row();
                                });
                        }

                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Python Dependencies (PyPI / uv)")
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.label(
                            egui::RichText::new(
                                "Packages added here (e.g. sqlalchemy>=2.0, peewee, requests) are installed automatically via uv when running or exporting this game.",
                            )
                            .size(11.5)
                            .color(theme::TEXT_MUTED),
                        );
                        ui.add_space(4.0);

                        let mut remove_idx: Option<usize> = None;
                        if draft.project.dependencies.is_empty() {
                            ui.label(
                                egui::RichText::new("No external packages configured yet.")
                                    .italics()
                                    .size(11.5)
                                    .color(theme::TEXT_MUTED),
                            );
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("settings_deps_scroll")
                                .max_height(110.0)
                                .show(ui, |ui| {
                                    for (idx, dep) in draft.project.dependencies.iter().enumerate() {
                                        ui.horizontal(|ui| {
                                            theme::badge(ui, dep, theme::INFO);
                                            if ui
                                                .small_button("×")
                                                .on_hover_text("Remove dependency")
                                                .clicked()
                                            {
                                                remove_idx = Some(idx);
                                            }
                                        });
                                    }
                                });
                        }
                        if let Some(idx) = remove_idx {
                            draft.project.dependencies.remove(idx);
                        }

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let resp = ui.add(
                                egui::TextEdit::singleline(&mut self.settings_new_dep)
                                    .hint_text("sqlalchemy>=2.0, peewee, requests…")
                                    .desired_width(270.0),
                            );
                            let enter_pressed =
                                resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                            if ui.button("Add").clicked() || enter_pressed {
                                for piece in self.settings_new_dep.split(',') {
                                    let pkg = piece.trim();
                                    if !pkg.is_empty()
                                        && !draft.project.dependencies.iter().any(|d| d == pkg)
                                    {
                                        draft.project.dependencies.push(pkg.to_string());
                                    }
                                }
                                self.settings_new_dep.clear();
                            }
                        });

                        if let Some(dir) = &self.project_dir {
                            if crate::project::has_project_requirements_txt(dir) {
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(
                                        "Detected requirements.txt in project root (included automatically).",
                                    )
                                    .size(11.5)
                                    .color(theme::SUCCESS),
                                );
                            }
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if theme::pill_button(ui, "Save divyr.toml", theme::ACCENT, Color32::WHITE).clicked() {
                                if let Some(dir) = &self.project_dir {
                                    match draft.save(dir) {
                                        Ok(()) => {
                                            let res = draft.project.resolution;
                                            self.manifest = Some(draft.clone());
                                            self.settings_status = "Saved!".to_string();
                                            // Sync open divyr.toml code editor buffer if not modified & update UI previews
                                            let manifest_path = dir.join("divyr.toml");
                                            let fresh_text =
                                                std::fs::read_to_string(&manifest_path).ok();
                                            for ed in self.editors.values_mut() {
                                                match ed {
                                                    OpenEditor::Code(code) => {
                                                        if let Some(ref txt) = fresh_text {
                                                            if code.path == manifest_path
                                                                && !code.dirty
                                                            {
                                                                code.text = txt.clone();
                                                            }
                                                        }
                                                    }
                                                    OpenEditor::UiEditor(ui_ed) => {
                                                        ui_ed.set_resolution(res);
                                                    }
                                                    _ => {}
                                                }
                                            }
                                        }
                                        Err(e) => self.settings_status = e,
                                    }
                                }
                            }
                            if !self.settings_status.is_empty() {
                                ui.label(egui::RichText::new(&self.settings_status).color(theme::SUCCESS));
                            }
                        });
                    } else {
                        ui.label("Open a project first to edit divyr.toml.");
                    }
                });
            if !open {
                self.show_settings_modal = false;
            }
        }

        // New FPG Library Modal
        if self.show_new_fpg_modal {
            let mut open = self.show_new_fpg_modal;
            egui::Window::new("New FPG Sprite Library (.dfpg)")
                .open(&mut open)
                .collapsible(false)
                .default_width(380.0)
                .show(ctx, |ui| {
                    if let Some(proj_dir) = self.project_dir.clone() {
                        ui.label(
                            egui::RichText::new("Creates an assets/<name>.dfpg/ library with atlas.json.")
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label("Library Name:");
                            ui.text_edit_singleline(&mut self.new_fpg_name);
                            ui.label(egui::RichText::new(".dfpg").monospace().color(theme::PURPLE));
                        });
                        if !self.new_fpg_error.is_empty() {
                            ui.colored_label(theme::DANGER, &self.new_fpg_error);
                        }
                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if theme::pill_button(ui, "Create FPG Library", theme::PURPLE, Color32::WHITE)
                                .clicked()
                            {
                                let clean = self
                                    .new_fpg_name
                                    .trim()
                                    .trim_end_matches(".dfpg")
                                    .trim();
                                if clean.is_empty()
                                    || clean.contains('/')
                                    || clean.contains('\\')
                                    || clean.contains("..")
                                {
                                    self.new_fpg_error =
                                        "Enter a valid library name (e.g. enemies or ui_icons).".to_string();
                                } else {
                                    let fpg_dir = proj_dir.join("assets").join(format!("{clean}.dfpg"));
                                    if fpg_dir.exists() {
                                        self.new_fpg_error =
                                            format!("{} already exists.", fpg_dir.display());
                                    } else {
                                        match FpgAtlas::create_empty_on_disk(
                                            &fpg_dir,
                                            Some(clean.to_string()),
                                        ) {
                                            Ok(_) => {
                                                self.refresh_tree();
                                                self.open_file(fpg_dir, FileKind::FpgDir);
                                                self.new_fpg_error.clear();
                                                self.show_new_fpg_modal = false;
                                            }
                                            Err(e) => self.new_fpg_error = e,
                                        }
                                    }
                                }
                            }
                            if ui.button("Cancel").clicked() {
                                self.show_new_fpg_modal = false;
                            }
                        });
                    } else {
                        ui.label("Open or create a project first to create an FPG library.");
                    }
                });
            if !open {
                self.show_new_fpg_modal = false;
            }
        }

        // Delete File / Folder Confirmation Modal
        if let Some(target_path) = self.pending_delete_path.clone() {
            let mut open = true;
            let is_dir = target_path.is_dir();
            let rel_display = self
                .project_dir
                .as_ref()
                .and_then(|root| target_path.strip_prefix(root).ok())
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| target_path.display().to_string());
            let is_manifest = target_path
                .file_name()
                .and_then(|s| s.to_str())
                .map(|s| s.eq_ignore_ascii_case("divyr.toml"))
                .unwrap_or(false);

            egui::Window::new(if is_dir {
                "Delete Folder"
            } else {
                "Delete File"
            })
            .open(&mut open)
            .collapsible(false)
            .default_width(400.0)
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Are you sure you want to permanently delete \"{rel_display}\"?"
                    ))
                    .strong()
                    .color(theme::TEXT_PRIMARY),
                );
                ui.add_space(4.0);
                if is_dir {
                    ui.colored_label(
                        theme::WARNING,
                        "This will permanently delete the folder and all files inside it.",
                    );
                } else if is_manifest {
                    ui.colored_label(
                        theme::DANGER,
                        "Warning: divyr.toml is the project manifest required by Divyr.",
                    );
                } else {
                    ui.label(
                        egui::RichText::new("This action cannot be undone.")
                            .size(12.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                }

                if !self.delete_error.is_empty() {
                    ui.add_space(4.0);
                    ui.colored_label(theme::DANGER, &self.delete_error);
                }

                ui.add_space(10.0);
                let mut close_now = false;
                ui.horizontal(|ui| {
                    if theme::pill_button(ui, "Delete", theme::DANGER, Color32::WHITE).clicked() {
                        if let Some(proj_dir) = self.project_dir.clone() {
                            match delete_project_path(&proj_dir, &target_path) {
                                Ok(()) => {
                                    self.close_editors_under_path(&target_path);
                                    self.refresh_tree();
                                    self.console.push(
                                        LogLevel::System,
                                        format!("Deleted {rel_display}"),
                                    );
                                    self.delete_error.clear();
                                    close_now = true;
                                }
                                Err(e) => {
                                    self.delete_error = e;
                                }
                            }
                        }
                    }
                    if ui.button("Cancel").clicked() {
                        self.delete_error.clear();
                        close_now = true;
                    }
                });
                if close_now {
                    self.pending_delete_path = None;
                }
            });

            if !open {
                self.pending_delete_path = None;
                self.delete_error.clear();
            }
        }

        // New Code / Text / JSON File Modal
        if self.show_new_file_modal {
            let mut open = self.show_new_file_modal;
            egui::Window::new("New File")
                .open(&mut open)
                .collapsible(false)
                .default_width(400.0)
                .show(ctx, |ui| {
                    if let Some(proj_dir) = self.project_dir.clone() {
                        egui::Grid::new("new_file_grid")
                            .num_columns(2)
                            .spacing([10.0, 8.0])
                            .show(ui, |ui| {
                                ui.label("File Type:");
                                egui::ComboBox::from_id_salt("new_file_kind_combo")
                                    .selected_text(self.new_file_kind.label())
                                    .show_ui(ui, |ui| {
                                        for kind in [
                                            NewFileKind::Python,
                                            NewFileKind::ShaderVert,
                                            NewFileKind::ShaderFrag,
                                            NewFileKind::Scene3D,
                                            NewFileKind::UiLayout,
                                            NewFileKind::UiStyle,
                                            NewFileKind::Json,
                                            NewFileKind::PlainText,
                                        ] {
                                            if ui
                                                .selectable_value(
                                                    &mut self.new_file_kind,
                                                    kind,
                                                    kind.label(),
                                                )
                                                .changed()
                                            {
                                                self.new_file_rel_path = match kind {
                                                    NewFileKind::Python => "actor.py".to_string(),
                                                    NewFileKind::ShaderVert => {
                                                        "assets/shaders/custom.vs".to_string()
                                                    }
                                                    NewFileKind::ShaderFrag => {
                                                        "assets/shaders/custom.fs".to_string()
                                                    }
                                                    NewFileKind::Scene3D => {
                                                        "scenes/level_1.scene.json".to_string()
                                                    }
                                                    NewFileKind::UiLayout => {
                                                        "assets/ui/hud.dui".to_string()
                                                    }
                                                    NewFileKind::UiStyle => {
                                                        "assets/ui/hud.dcss".to_string()
                                                    }
                                                    NewFileKind::Json => "data.json".to_string(),
                                                    NewFileKind::PlainText => {
                                                        "notes.txt".to_string()
                                                    }
                                                };
                                                self.new_file_use_template = matches!(
                                                    kind,
                                                    NewFileKind::Python
                                                        | NewFileKind::ShaderVert
                                                        | NewFileKind::ShaderFrag
                                                        | NewFileKind::Scene3D
                                                        | NewFileKind::UiLayout
                                                        | NewFileKind::UiStyle
                                                );
                                            }
                                        }
                                    });
                                ui.end_row();

                                ui.label("Relative Path:");
                                ui.text_edit_singleline(&mut self.new_file_rel_path);
                                ui.end_row();
                            });

                        if matches!(
                            self.new_file_kind,
                            NewFileKind::Python
                                | NewFileKind::ShaderVert
                                | NewFileKind::ShaderFrag
                                | NewFileKind::Scene3D
                                | NewFileKind::UiLayout
                                | NewFileKind::UiStyle
                        ) {
                            ui.add_space(4.0);
                            let tpl_label = match self.new_file_kind {
                                NewFileKind::Python => "Include Divyr Process starter class",
                                NewFileKind::ShaderVert => "Include Raylib GLSL 330 vertex shader starter",
                                NewFileKind::ShaderFrag => "Include Raylib GLSL 330 fragment shader starter",
                                NewFileKind::Scene3D => "Include starter 3D scene JSON",
                                NewFileKind::UiLayout => "Include starter HUD layout (.dui)",
                                NewFileKind::UiStyle => "Include starter UI theme (.dcss)",
                                _ => "Include starter template",
                            };
                            ui.checkbox(&mut self.new_file_use_template, tpl_label);
                        }

                        if !self.new_file_error.is_empty() {
                            ui.colored_label(theme::DANGER, &self.new_file_error);
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if theme::pill_button(ui, "Create File", theme::ACCENT, Color32::WHITE)
                                .clicked()
                            {
                                let mut rel = self.new_file_rel_path.trim().to_string();
                                if self.new_file_kind == NewFileKind::Python
                                    && !rel.is_empty()
                                    && !rel.to_lowercase().ends_with(".py")
                                {
                                    rel.push_str(".py");
                                } else if self.new_file_kind == NewFileKind::ShaderVert
                                    && !rel.is_empty()
                                    && !matches!(
                                        Path::new(&rel)
                                            .extension()
                                            .and_then(|s| s.to_str())
                                            .map(|s| s.to_ascii_lowercase())
                                            .as_deref(),
                                        Some("vs" | "vert" | "glsl")
                                    )
                                {
                                    rel.push_str(".vs");
                                } else if self.new_file_kind == NewFileKind::ShaderFrag
                                    && !rel.is_empty()
                                    && !matches!(
                                        Path::new(&rel)
                                            .extension()
                                            .and_then(|s| s.to_str())
                                            .map(|s| s.to_ascii_lowercase())
                                            .as_deref(),
                                        Some("fs" | "frag" | "glsl")
                                    )
                                {
                                    rel.push_str(".fs");
                                } else if self.new_file_kind == NewFileKind::Scene3D
                                    && !rel.is_empty()
                                    && !rel.to_lowercase().ends_with(".scene.json")
                                {
                                    rel = rel.trim_end_matches(".json").to_string();
                                    rel.push_str(".scene.json");
                                } else if self.new_file_kind == NewFileKind::UiLayout
                                    && !rel.is_empty()
                                    && !rel.to_lowercase().ends_with(".dui")
                                {
                                    rel.push_str(".dui");
                                } else if self.new_file_kind == NewFileKind::UiStyle
                                    && !rel.is_empty()
                                    && !rel.to_lowercase().ends_with(".dcss")
                                {
                                    rel.push_str(".dcss");
                                } else if self.new_file_kind == NewFileKind::Json
                                    && !rel.is_empty()
                                    && !rel.to_lowercase().ends_with(".json")
                                {
                                    rel.push_str(".json");
                                }
                                let content = match self.new_file_kind {
                                    NewFileKind::Python if self.new_file_use_template => {
                                        let cls_name = Path::new(&rel)
                                            .file_stem()
                                            .and_then(|s| s.to_str())
                                            .map(to_pascal_case)
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or_else(|| "Actor".to_string());
                                        format!(
                                            "import divyr\n\n\nclass {cls_name}(divyr.Process):\n    def main(self):\n        while True:\n            yield divyr.frame()\n"
                                        )
                                    }
                                    NewFileKind::ShaderVert if self.new_file_use_template => {
                                        "#version 330\n\nin vec3 vertexPosition;\nin vec2 vertexTexCoord;\nin vec3 vertexNormal;\nin vec4 vertexColor;\n\nuniform mat4 mvp;\n\nout vec2 fragTexCoord;\nout vec4 fragColor;\n\nvoid main()\n{\n    fragTexCoord = vertexTexCoord;\n    fragColor = vertexColor;\n    gl_Position = mvp * vec4(vertexPosition, 1.0);\n}\n".to_string()
                                    }
                                    NewFileKind::ShaderFrag if self.new_file_use_template => {
                                        "#version 330\n\nin vec2 fragTexCoord;\nin vec4 fragColor;\n\nuniform sampler2D texture0;\nuniform vec4 colDiffuse;\n\nout vec4 finalColor;\n\nvoid main()\n{\n    vec4 texelColor = texture(texture0, fragTexCoord);\n    if (texelColor.a < 0.1) discard;\n    finalColor = texelColor * colDiffuse * fragColor;\n}\n".to_string()
                                    }
                                    NewFileKind::Scene3D if self.new_file_use_template => {
                                        Scene3DData::default()
                                            .to_json_string()
                                            .unwrap_or_else(|_| "{\n  \"version\": \"1.0\"\n}\n".to_string())
                                    }
                                    NewFileKind::UiLayout if self.new_file_use_template => {
                                        let stem = Path::new(&rel)
                                            .file_stem()
                                            .and_then(|s| s.to_str())
                                            .filter(|s| !s.is_empty())
                                            .unwrap_or("hud");
                                        format!(
                                            "<ui>\n  <link rel=\"stylesheet\" href=\"{stem}.dcss\" />\n  <div class=\"hud-bar\">\n    <label id=\"title\" text=\"SCORE: {{{{ score }}}}\" />\n    <button id=\"btn_action\" class=\"primary\" on-click=\"on_action\">PLAY</button>\n  </div>\n</ui>\n"
                                        )
                                    }
                                    NewFileKind::UiStyle if self.new_file_use_template => {
                                        ":root {\n  --bg: #0d1017cc;\n  --panel: #131722;\n  --border: #333d54;\n  --accent: #6366f1;\n  --accent-hover: #818cf8;\n  --text: #e6edf3;\n}\n\nui {\n  width: 100%;\n  height: 100%;\n  padding: 12px;\n}\n\n.hud-bar {\n  display: flex;\n  flex-direction: row;\n  justify-content: space-between;\n  align-items: center;\n  padding: 8px 12px;\n  background-color: var(--bg);\n  border: 1px solid var(--border);\n  border-radius: 6px;\n}\n\nlabel {\n  color: var(--text);\n  font-size: 14px;\n}\n\nbutton.primary {\n  padding: 6px 14px;\n  background-color: var(--accent);\n  color: #ffffff;\n  border-radius: 4px;\n  font-size: 13px;\n  transition: background-color 0.15s ease-out;\n}\n\nbutton.primary:hover {\n  background-color: var(--accent-hover);\n}\n"
                                            .to_string()
                                    }
                                    NewFileKind::Json => "{\n}\n".to_string(),
                                    _ => String::new(),
                                };
                                match create_project_file(&proj_dir, &rel, &content) {
                                    Ok(created) => {
                                        self.refresh_tree();
                                        let kind = classify_path(&created);
                                        self.open_file(created, kind);
                                        self.new_file_error.clear();
                                        self.show_new_file_modal = false;
                                    }
                                    Err(e) => self.new_file_error = e,
                                }
                            }
                            if ui.button("Cancel").clicked() {
                                self.show_new_file_modal = false;
                            }
                        });
                    } else {
                        ui.label("Open or create a project first.");
                    }
                });
            if !open {
                self.show_new_file_modal = false;
            }
        }

        // New Pixel Art Image Modal
        if self.show_new_image_modal {
            let mut open = self.show_new_image_modal;
            egui::Window::new("New Pixel Art Image (.png)")
                .open(&mut open)
                .collapsible(false)
                .default_width(390.0)
                .show(ctx, |ui| {
                    if let Some(proj_dir) = self.project_dir.clone() {
                        egui::Grid::new("new_img_grid")
                            .num_columns(2)
                            .spacing([10.0, 8.0])
                            .show(ui, |ui| {
                                ui.label("Relative Path:");
                                ui.text_edit_singleline(&mut self.new_image_rel_path);
                                ui.end_row();

                                ui.label("Presets:");
                                ui.horizontal_wrapped(|ui| {
                                    for sz in [16usize, 24, 32, 48, 64] {
                                        if ui.small_button(format!("{sz}×{sz}")).clicked() {
                                            self.new_image_w = sz;
                                            self.new_image_h = sz;
                                        }
                                    }
                                });
                                ui.end_row();

                                ui.label("Size (px):");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(&mut self.new_image_w).range(1..=512));
                                    ui.label("×");
                                    ui.add(egui::DragValue::new(&mut self.new_image_h).range(1..=512));
                                });
                                ui.end_row();
                            });

                        if !self.new_image_error.is_empty() {
                            ui.colored_label(theme::DANGER, &self.new_image_error);
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if theme::pill_button(ui, "Create Image", theme::WARNING, Color32::BLACK)
                                .clicked()
                            {
                                let mut rel = self.new_image_rel_path.trim().to_string();
                                if !rel.is_empty() && !rel.to_lowercase().ends_with(".png") {
                                    rel.push_str(".png");
                                }
                                match resolve_new_project_file(&proj_dir, &rel) {
                                    Ok(target) => {
                                        let mut canvas =
                                            PixelCanvas::new(self.new_image_w, self.new_image_h);
                                        match canvas.save_png(&target) {
                                            Ok(()) => {
                                                self.refresh_tree();
                                                self.open_file(target, FileKind::Image);
                                                self.new_image_error.clear();
                                                self.show_new_image_modal = false;
                                            }
                                            Err(e) => self.new_image_error = e,
                                        }
                                    }
                                    Err(e) => self.new_image_error = e,
                                }
                            }
                            if ui.button("Cancel").clicked() {
                                self.show_new_image_modal = false;
                            }
                        });
                    } else {
                        ui.label("Open or create a project first.");
                    }
                });
            if !open {
                self.show_new_image_modal = false;
            }
        }

        // New Tilemap Modal
        if self.show_new_tilemap_modal {
            let mut open = self.show_new_tilemap_modal;
            let project_fpgs = self.list_project_fpgs();
            egui::Window::new("New Tilemap (.tilemap.json)")
                .open(&mut open)
                .collapsible(false)
                .default_width(420.0)
                .show(ctx, |ui| {
                    if let Some(proj_dir) = self.project_dir.clone() {
                        egui::Grid::new("new_tm_grid")
                            .num_columns(2)
                            .spacing([10.0, 8.0])
                            .show(ui, |ui| {
                                ui.label("Relative Path:");
                                ui.text_edit_singleline(&mut self.new_tilemap_rel_path);
                                ui.end_row();

                                ui.label("Map Size (tiles):");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::DragValue::new(&mut self.new_tilemap_w)
                                            .range(4..=512)
                                            .prefix("W:"),
                                    );
                                    ui.add(
                                        egui::DragValue::new(&mut self.new_tilemap_h)
                                            .range(4..=512)
                                            .prefix("H:"),
                                    );
                                });
                                ui.end_row();

                                ui.label("Tile Size (px):");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::DragValue::new(&mut self.new_tilemap_tile_size)
                                            .range(4..=128)
                                            .suffix(" px"),
                                    );
                                    for sz in [8u32, 16, 32] {
                                        if ui.small_button(format!("{sz}")).clicked() {
                                            self.new_tilemap_tile_size = sz;
                                        }
                                    }
                                });
                                ui.end_row();

                                ui.label("FPG Library:");
                                if project_fpgs.is_empty() {
                                    ui.text_edit_singleline(&mut self.new_tilemap_fpg);
                                } else {
                                    egui::ComboBox::from_id_salt("new_tm_fpg_combo")
                                        .width(230.0)
                                        .selected_text(&self.new_tilemap_fpg)
                                        .show_ui(ui, |ui| {
                                            for fpg in &project_fpgs {
                                                ui.selectable_value(
                                                    &mut self.new_tilemap_fpg,
                                                    fpg.clone(),
                                                    fpg,
                                                );
                                            }
                                        });
                                }
                                ui.end_row();
                            });

                        if !self.new_tilemap_error.is_empty() {
                            ui.colored_label(theme::DANGER, &self.new_tilemap_error);
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            if theme::pill_button(ui, "Create Tilemap", theme::SUCCESS, Color32::BLACK)
                                .clicked()
                            {
                                let mut rel = self.new_tilemap_rel_path.trim().to_string();
                                if !rel.is_empty() && !rel.to_lowercase().ends_with(".tilemap.json")
                                {
                                    rel = rel.trim_end_matches(".json").to_string();
                                    rel.push_str(".tilemap.json");
                                }
                                match resolve_new_project_file(&proj_dir, &rel) {
                                    Ok(target) => {
                                        if let Some(parent) = target.parent() {
                                            let _ = std::fs::create_dir_all(parent);
                                        }
                                        let data = TilemapData::new_starter(
                                            self.new_tilemap_w,
                                            self.new_tilemap_h,
                                            self.new_tilemap_tile_size,
                                            self.new_tilemap_fpg.clone(),
                                        );
                                        match data.save(&target) {
                                            Ok(()) => {
                                                self.refresh_tree();
                                                self.open_file(target, FileKind::Tilemap);
                                                self.new_tilemap_error.clear();
                                                self.show_new_tilemap_modal = false;
                                            }
                                            Err(e) => self.new_tilemap_error = e,
                                        }
                                    }
                                    Err(e) => self.new_tilemap_error = e,
                                }
                            }
                            if ui.button("Cancel").clicked() {
                                self.show_new_tilemap_modal = false;
                            }
                        });
                    } else {
                        ui.label("Open or create a project first.");
                    }
                });
            if !open {
                self.show_new_tilemap_modal = false;
            }
        }

        // Keyboard Shortcuts Reference Modal
        if self.show_shortcuts_modal {
            let mut open = self.show_shortcuts_modal;
            egui::Window::new("Keyboard Shortcuts")
                .open(&mut open)
                .collapsible(false)
                .default_width(470.0)
                .show(ctx, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(420.0)
                        .show(ui, |ui| {
                            for (section, items) in [
                                (
                                    "File & Workspace",
                                    &[
                                        ("Ctrl+Shift+N", "New Project from Template"),
                                        ("Ctrl+O", "Open Project Folder"),
                                        ("Ctrl+N", "New Python Script"),
                                        ("Ctrl+S", "Save Active Editor"),
                                        ("Ctrl+Shift+S", "Save All Open Editors"),
                                        ("Ctrl+W", "Close Active Tab"),
                                        ("Ctrl+Shift+W", "Close Project"),
                                        ("Ctrl+E", "Open Export Wizard"),
                                        ("Ctrl+R", "Refresh File Explorer"),
                                        ("Ctrl+Q", "Quit Divyr Studio"),
                                    ][..],
                                ),
                                (
                                    "Run & Debug",
                                    &[
                                        ("F5", "Run Game / Resume if Paused"),
                                        ("F6 / Ctrl+F5", "Debug Game (Live IPC)"),
                                        ("Shift+F5", "Stop Game"),
                                        ("Ctrl+Shift+F5", "Restart Game"),
                                        ("F9", "Pause / Resume Debugger"),
                                        ("F10", "Step 1 Frame"),
                                        ("F7", "Lint Active Python File (ruff)"),
                                    ][..],
                                ),
                                (
                                    "Edit & Pixel Art Tools",
                                    &[
                                        ("Ctrl+Z / Ctrl+Y", "Undo / Redo"),
                                        ("Ctrl+X / C / V", "Cut / Copy / Paste"),
                                        ("Ctrl+A", "Select All"),
                                        ("B / E / G / C", "Pencil / Eraser / Fill / Color Replace"),
                                        ("L / R / O", "Line / Rect / Ellipse"),
                                        ("D / S / I / M", "Dither / Shade / Picker / Select"),
                                        ("X / [ / ]", "Swap Colors / Brush Size - / +"),
                                        ("F1", "Toggle This Shortcuts Window"),
                                    ][..],
                                ),
                            ] {
                                theme::card_frame().show(ui, |ui| {
                                    ui.label(
                                        egui::RichText::new(section)
                                            .strong()
                                            .color(theme::ACCENT_HOVER),
                                    );
                                    ui.add_space(4.0);
                                    egui::Grid::new(format!("sc_grid_{section}"))
                                        .num_columns(2)
                                        .spacing([18.0, 4.0])
                                        .show(ui, |ui| {
                                            for (keys, desc) in items {
                                                ui.label(
                                                    egui::RichText::new(*keys)
                                                        .monospace()
                                                        .strong()
                                                        .size(11.5)
                                                        .color(theme::INFO),
                                                );
                                                ui.label(
                                                    egui::RichText::new(*desc)
                                                        .size(12.0)
                                                        .color(theme::TEXT_PRIMARY),
                                                );
                                                ui.end_row();
                                            }
                                        });
                                });
                                ui.add_space(8.0);
                            }
                        });
                });
            if !open {
                self.show_shortcuts_modal = false;
            }
        }

        // About Modal
        if self.show_about_modal {
            let mut open = self.show_about_modal;
            egui::Window::new("About Divyr Studio")
                .open(&mut open)
                .collapsible(false)
                .default_width(380.0)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        theme::badge(ui, "DIVYR STUDIO", theme::ACCENT);
                        theme::badge(ui, concat!("v", env!("CARGO_PKG_VERSION")), theme::INFO);
                    });
                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new(
                            "2D/2.5D/3D game development studio inspired by DIV Games Studio — Python/Raylib coroutine runtime + native Rust IDE.",
                        )
                        .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(8.0);
                    if let Some(eng) = &self.engine_dir {
                        ui.label(
                            egui::RichText::new(format!("Engine path: {}", eng.display()))
                                .monospace()
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                    }
                    ui.add_space(8.0);
                    if ui.button("Close").clicked() {
                        self.show_about_modal = false;
                    }
                });
            if !open {
                self.show_about_modal = false;
            }
        }

        // Unsaved Changes Confirmation when Closing Project
        if self.show_close_project_confirm {
            let mut open = self.show_close_project_confirm;
            let proj_name = self
                .manifest
                .as_ref()
                .map(|m| m.project.name.clone())
                .unwrap_or_else(|| "current project".to_string());
            egui::Window::new("Close Project")
                .open(&mut open)
                .collapsible(false)
                .default_width(400.0)
                .show(ctx, |ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "You have unsaved changes in \"{proj_name}\"."
                        ))
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        egui::RichText::new("Do you want to save all open files before closing?")
                            .size(12.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if theme::pill_button(ui, "Save All & Close", theme::ACCENT, Color32::WHITE)
                            .clicked()
                        {
                            self.save_all_editors();
                            self.close_project_now(true);
                        }
                        if theme::subtle_pill_button(ui, "Discard & Close", theme::DANGER).clicked()
                        {
                            self.close_project_now(true);
                        }
                        if ui.button("Cancel").clicked() {
                            self.show_close_project_confirm = false;
                        }
                    });
                });
            if !open {
                self.show_close_project_confirm = false;
            }
        }

        // Export Wizard Modal
        let proj_name = self
            .manifest
            .as_ref()
            .map(|m| m.project.name.clone())
            .unwrap_or_else(|| "divyr_game".to_string());
        let proj_version = self
            .manifest
            .as_ref()
            .map(|m| m.project.version.clone())
            .unwrap_or_else(|| "0.1.0".to_string());
        let window_title = self
            .manifest
            .as_ref()
            .and_then(|m| m.project.window_title.clone());
        let entry_point = self
            .manifest
            .as_ref()
            .map(|m| m.project.entry_point.clone())
            .unwrap_or_else(|| "main.py".to_string());
        let proj_deps: Vec<String> = self
            .manifest
            .as_ref()
            .map(|m| m.project.dependencies.clone())
            .unwrap_or_default();
        match self.export_wizard.ui(
            ctx,
            self.project_dir.as_deref(),
            self.engine_dir.as_deref(),
            &proj_name,
            &proj_version,
            window_title.as_deref(),
            &entry_point,
            &proj_deps,
        ) {
            ExportAction::None => {}
            ExportAction::BrowseOutputDir => {
                let start = self.project_dir.clone().or_else(|| self.default_browse_dir());
                self.dialogs.pick_folder(
                    DialogPurpose::PickExportOutputDir,
                    "Select Export Output Directory",
                    start,
                    ctx.clone(),
                );
            }
            ExportAction::BrowseDebIcon => {
                let start = self.project_dir.clone().or_else(|| self.default_browse_dir());
                self.dialogs.pick_file(
                    DialogPurpose::PickExportIcon,
                    "Select Application Icon (.png or .svg)",
                    start,
                    "Icon Images",
                    &["png", "svg"],
                    ctx.clone(),
                );
            }
            ExportAction::RunCommand {
                program,
                args,
                deb_spec,
            } => {
                if let Some(dir) = self.project_dir.clone() {
                    let eng = self.engine_dir.clone();
                    let backend_name = match self.export_wizard.backend {
                        crate::export::ExportBackend::PyInstaller => "PyInstaller",
                        crate::export::ExportBackend::Nuitka => "Nuitka",
                    };
                    self.export_wizard
                        .begin_build(format!("Compiling with {backend_name}…"));
                    let out_dir = self.export_wizard.output_dir.clone();
                    if let Err(e) = self.runner.run_shell_command(
                        &dir,
                        &program,
                        &args,
                        eng.as_deref(),
                        &out_dir,
                        deb_spec,
                    ) {
                        self.export_wizard.finish_build(false, e.clone(), None);
                        self.console.push(LogLevel::Stderr, e);
                    }
                }
            }
        }
    }
}

impl eframe::App for DivyrStudioApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        self.poll_background();

        if self.runner.state != RunState::Stopped
            || self.runner.has_active_jobs()
            || self.ipc.connected
        {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }

        self.handle_frameless_resize(ctx);
        self.handle_global_shortcuts(ctx);
        self.top_menu_bar(ctx);
        self.top_header_bar(ctx);
        self.bottom_status_bar(ctx);

        // Deferred actions collected from dock tabs
        let mut pending_explorer = ExplorerAction::None;
        let mut pending_console = ConsoleAction::None;
        let mut pending_ipc_cmds: Vec<IpcCommand> = Vec::new();
        let mut pending_lint: Option<(PathBuf, bool)> = None;
        let mut pending_lsp_actions: Vec<CodeEditorAction> = Vec::new();
        let mut pending_manifest_reload = false;
        let mut pending_ui_reloads: Vec<PathBuf> = Vec::new();
        let mut pending_shader_reloads: Vec<PathBuf> = Vec::new();
        let mut pending_sfx_saved: Option<PathBuf> = None;
        let mut pending_fpg_actions: Vec<(u64, FpgEditorAction)> = Vec::new();
        let mut pending_pixel_actions: Vec<(u64, PixelArtAction)> = Vec::new();
        let mut pending_model_actions: Vec<ModelPreviewAction> = Vec::new();
        let mut pending_texture_actions: Vec<TexturePreviewAction> = Vec::new();
        let mut closed_editors: Vec<u64> = Vec::new();

        let active_file_path = self
            .active_editor_id
            .and_then(|id| self.editors.get(&id))
            .and_then(|ed| ed.path().map(Path::to_path_buf));
        let project_name = self.manifest.as_ref().map(|m| m.project.name.clone());
        let project_dir_clone = self.project_dir.clone();

        {
            let mut viewer = StudioTabViewer {
                project_name: project_name.as_deref(),
                project_dir: project_dir_clone.as_deref(),
                file_tree: &self.file_tree,
                active_file: active_file_path.as_ref(),
                editors: &mut self.editors,
                active_editor_id: &mut self.active_editor_id,
                console: &mut self.console,
                inspector: &mut self.inspector,
                ipc_connected: self.ipc.connected,
                ipc_engine_version: self.ipc.engine_version.as_deref(),
                ipc_engine_mode: self.ipc.engine_mode.as_deref(),
                ipc_engine_backend: self.ipc.engine_backend.as_deref(),
                pending_explorer: &mut pending_explorer,
                pending_console: &mut pending_console,
                pending_ipc_cmds: &mut pending_ipc_cmds,
                pending_lint: &mut pending_lint,
                pending_lsp_actions: &mut pending_lsp_actions,
                pending_manifest_reload: &mut pending_manifest_reload,
                pending_ui_reloads: &mut pending_ui_reloads,
                pending_shader_reloads: &mut pending_shader_reloads,
                pending_sfx_saved: &mut pending_sfx_saved,
                pending_fpg_actions: &mut pending_fpg_actions,
                pending_pixel_actions: &mut pending_pixel_actions,
                pending_model_actions: &mut pending_model_actions,
                pending_texture_actions: &mut pending_texture_actions,
                closed_editors: &mut closed_editors,
            };

            egui::CentralPanel::default()
                .frame(Frame::none().fill(theme::BG_BASE))
                .show(ctx, |ui| {
                    DockArea::new(&mut self.dock_state)
                        .style(self.dock_style.clone())
                        .show_close_buttons(true)
                        .show_window_close_buttons(true)
                        .show_inside(ui, &mut viewer);
                });
        }

        // Apply deferred actions (and prune editors whose detached floating window was closed)
        for id in closed_editors {
            if let Some(OpenEditor::Code(code)) = self.editors.remove(&id) {
                if code.is_python() {
                    self.lsp.did_close(&code.path);
                }
            }
            if self.active_editor_id == Some(id) {
                self.active_editor_id = self.editors.keys().next().copied();
            }
        }
        let orphaned_editors: Vec<u64> = self
            .editors
            .keys()
            .copied()
            .filter(|&id| !is_dock_tab_open(&self.dock_state, &DockTab::Editor(id)))
            .collect();
        for id in orphaned_editors {
            self.editors.remove(&id);
            if self.active_editor_id == Some(id) {
                self.active_editor_id = self.editors.keys().next().copied();
            }
        }

        match pending_explorer {
            ExplorerAction::None => {}
            ExplorerAction::OpenFile(path, kind) => self.open_file(path, kind),
            ExplorerAction::OpenExternal(path) => self.open_path_external(&path),
            ExplorerAction::DeletePath(path) => {
                self.delete_error.clear();
                self.pending_delete_path = Some(path);
            }
            ExplorerAction::OpenNewProjectModal => self.show_new_project = true,
            ExplorerAction::OpenProjectModal => self.trigger_open_project_dialog(ctx),
            ExplorerAction::NewFile => self.open_new_file_modal(NewFileKind::Python),
            ExplorerAction::NewFpg => {
                self.new_fpg_name = "sprites".to_string();
                self.new_fpg_error.clear();
                self.show_new_fpg_modal = true;
            }
            ExplorerAction::NewPixelArt => {
                if self.project_dir.is_some() {
                    self.open_new_image_modal();
                } else {
                    let ed = PixelArtEditor::new_blank(32, 32, None);
                    self.focus_or_insert_editor(OpenEditor::PixelArt(ed));
                }
            }
            ExplorerAction::OpenSfxSynth => self.open_sfx_synth(),
            ExplorerAction::Refresh => self.refresh_tree(),
        }

        if let Some(wav_path) = pending_sfx_saved {
            self.console.push(
                LogLevel::System,
                format!("Saved synthesized SFX to {}", wav_path.display()),
            );
            self.refresh_tree();
        }

        for (editor_id, fpg_action) in pending_fpg_actions {
            let fpg_dir = self.editors.get(&editor_id).and_then(|ed| match ed {
                OpenEditor::Fpg(f) => Some(f.fpg_dir.clone()),
                _ => None,
            });
            let start_dir = fpg_dir
                .or_else(|| self.project_dir.clone())
                .or_else(|| self.default_browse_dir());
            match fpg_action {
                FpgEditorAction::PickImagesToImport => {
                    self.dialogs.pick_files(
                        DialogPurpose::ImportFpgImages { editor_id },
                        "Import PNG Images into FPG",
                        start_dir,
                        "PNG Images",
                        &["png"],
                        ctx.clone(),
                    );
                }
                FpgEditorAction::PickSpritesheet => {
                    self.dialogs.pick_file(
                        DialogPurpose::ImportFpgSpritesheet { editor_id },
                        "Select Spritesheet PNG",
                        start_dir,
                        "PNG Images",
                        &["png"],
                        ctx.clone(),
                    );
                }
                FpgEditorAction::PickReplaceImage(graph_idx) => {
                    self.dialogs.pick_file(
                        DialogPurpose::ReplaceFpgGraphImage {
                            editor_id,
                            graph_idx,
                        },
                        "Select Replacement PNG Image",
                        start_dir,
                        "PNG Images",
                        &["png"],
                        ctx.clone(),
                    );
                }
                FpgEditorAction::OpenImageInPixelArt(img_path) => {
                    self.open_file(img_path, FileKind::Image);
                }
                FpgEditorAction::FilesChanged => {
                    self.refresh_tree();
                }
            }
        }

        for (editor_id, pa_action) in pending_pixel_actions {
            match pa_action {
                PixelArtAction::Saved(saved_path) => {
                    self.console.push(
                        LogLevel::System,
                        format!("Saved image to {}", saved_path.display()),
                    );
                    self.refresh_tree();
                }
                PixelArtAction::RequestSaveAs => {
                    let current_path = self.editors.get(&editor_id).and_then(|ed| match ed {
                        OpenEditor::PixelArt(pa) => pa.path.clone(),
                        _ => None,
                    });
                    let start_dir = current_path
                        .as_deref()
                        .and_then(|p| p.parent())
                        .map(Path::to_path_buf)
                        .or_else(|| self.project_dir.as_ref().map(|d| d.join("assets")))
                        .or_else(|| self.project_dir.clone())
                        .or_else(|| self.default_browse_dir());
                    let default_name = current_path
                        .as_deref()
                        .and_then(|p| p.file_name())
                        .and_then(|s| s.to_str())
                        .map(str::to_string)
                        .or_else(|| Some("sprite.png".to_string()));
                    self.dialogs.save_file(
                        DialogPurpose::SavePixelArtAs { editor_id },
                        "Save PNG Image As",
                        start_dir,
                        default_name,
                        "PNG Image",
                        &["png"],
                        ctx.clone(),
                    );
                }
            }
        }

        if let ConsoleAction::JumpToLocation(path, line) = pending_console {
            self.jump_to_file_line(path, line);
        }

        for cmd in pending_ipc_cmds {
            self.ipc.send(cmd);
        }

        if let Some((lint_path, explicit)) = pending_lint {
            self.runner
                .lint_file_async(lint_path, self.project_dir.as_deref(), explicit);
        }
        for lsp_act in pending_lsp_actions {
            match lsp_act {
                CodeEditorAction::LspDidChange { path, version, text } => {
                    self.lsp.did_change(&path, version, &text);
                }
                CodeEditorAction::LspCompletion { path, line, col } => {
                    self.lsp.request_completion(&path, line, col);
                }
                CodeEditorAction::LspHover { path, line, col } => {
                    self.lsp.request_hover(&path, line, col);
                }
                CodeEditorAction::LspDefinition { path, line, col } => {
                    self.lsp.request_definition(&path, line, col);
                }
                CodeEditorAction::Saved(path) => {
                    if let Some(OpenEditor::Code(code)) = self
                        .editors
                        .values()
                        .find(|ed| ed.path() == Some(path.as_path()))
                    {
                        self.lsp.did_save(&path, &code.text);
                    }
                }
                CodeEditorAction::RequestLint(_) => {}
            }
        }
        if pending_manifest_reload {
            if let Some(dir) = &self.project_dir {
                match ProjectManifest::load(dir) {
                    Ok(m) => {
                        let res = m.project.resolution;
                        self.manifest = Some(m);
                        for ed in self.editors.values_mut() {
                            if let OpenEditor::UiEditor(ui_ed) = ed {
                                ui_ed.set_resolution(res);
                            }
                        }
                    }
                    Err(e) => self.console.push(LogLevel::Stderr, e),
                }
            }
        }
        for ui_path in pending_ui_reloads {
            self.on_ui_asset_saved(&ui_path);
        }
        for shd_path in pending_shader_reloads {
            self.trigger_shader_hot_reload(&shd_path);
        }
        for ma in pending_model_actions {
            match ma {
                ModelPreviewAction::None => {}
                ModelPreviewAction::OpenExternal(p) => self.open_path_external(&p),
            }
        }
        for ta in pending_texture_actions {
            match ta {
                TexturePreviewAction::None => {}
                TexturePreviewAction::OpenExternal(p) => self.open_path_external(&p),
                TexturePreviewAction::OpenInPixelArt(p) => {
                    match PixelArtEditor::open_file(p) {
                        Ok(ed) => {
                            self.focus_or_insert_editor(OpenEditor::PixelArt(ed));
                        }
                        Err(e) => self.console.push(LogLevel::Stderr, e),
                    }
                }
            }
        }

        self.show_modals(ctx);

        // Automated screenshot capture when launched with `--screenshot <path>`
        if let Some(out_path) = self.screenshot_out.clone() {
            let captured = ctx.input(|i| {
                i.events.iter().find_map(|ev| match ev {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = captured {
                if let Some(parent) = out_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = image::save_buffer(
                    &out_path,
                    img.as_raw(),
                    img.size[0] as u32,
                    img.size[1] as u32,
                    image::ColorType::Rgba8,
                );
                self.screenshot_out = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.screenshot_frames = self.screenshot_frames.saturating_add(1);
                if self.screenshot_frames >= self.screenshot_delay_frames
                    && !self.screenshot_requested
                {
                    self.screenshot_requested = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(40));
            }
        }
    }
}

struct StudioTabViewer<'a> {
    project_name: Option<&'a str>,
    project_dir: Option<&'a Path>,
    file_tree: &'a [FileNode],
    active_file: Option<&'a PathBuf>,
    editors: &'a mut HashMap<u64, OpenEditor>,
    active_editor_id: &'a mut Option<u64>,
    console: &'a mut ConsolePanel,
    inspector: &'a mut InspectorPanel,
    ipc_connected: bool,
    ipc_engine_version: Option<&'a str>,
    ipc_engine_mode: Option<&'a str>,
    ipc_engine_backend: Option<&'a str>,
    pending_explorer: &'a mut ExplorerAction,
    pending_console: &'a mut ConsoleAction,
    pending_ipc_cmds: &'a mut Vec<IpcCommand>,
    pending_lint: &'a mut Option<(PathBuf, bool)>,
    pending_lsp_actions: &'a mut Vec<CodeEditorAction>,
    pending_manifest_reload: &'a mut bool,
    pending_ui_reloads: &'a mut Vec<PathBuf>,
    pending_shader_reloads: &'a mut Vec<PathBuf>,
    pending_sfx_saved: &'a mut Option<PathBuf>,
    pending_fpg_actions: &'a mut Vec<(u64, FpgEditorAction)>,
    pending_pixel_actions: &'a mut Vec<(u64, PixelArtAction)>,
    pending_model_actions: &'a mut Vec<ModelPreviewAction>,
    pending_texture_actions: &'a mut Vec<TexturePreviewAction>,
    closed_editors: &'a mut Vec<u64>,
}

impl<'a> TabViewer for StudioTabViewer<'a> {
    type Tab = DockTab;

    fn id(&mut self, tab: &mut Self::Tab) -> egui::Id {
        egui::Id::new(("divyr_dock_tab", &*tab))
    }

    fn title(&mut self, tab: &mut Self::Tab) -> egui::WidgetText {
        match tab {
            DockTab::Explorer => "Project".into(),
            DockTab::Console => "Console".into(),
            DockTab::Inspector => "Debugger".into(),
            DockTab::Welcome => "Welcome".into(),
            DockTab::Editor(id) => self
                .editors
                .get(id)
                .map(|e| e.title())
                .unwrap_or_else(|| "Editor".to_string())
                .into(),
        }
    }

    fn closeable(&mut self, _tab: &mut Self::Tab) -> bool {
        true
    }

    fn on_close(&mut self, tab: &mut Self::Tab) -> bool {
        if let DockTab::Editor(id) = *tab {
            self.closed_editors.push(id);
        }
        true
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut Self::Tab) {
        match tab {
            DockTab::Explorer => {
                let act = ExplorerPanel::ui(ui, self.project_name, self.file_tree, self.active_file);
                if !matches!(act, ExplorerAction::None) {
                    *self.pending_explorer = act;
                }
            }
            DockTab::Console => {
                let act = self.console.ui(ui);
                if !matches!(act, ConsoleAction::None) {
                    *self.pending_console = act;
                }
            }
            DockTab::Inspector => {
                let cmds = self.inspector.ui(
                    ui,
                    self.ipc_connected,
                    self.ipc_engine_version,
                    self.ipc_engine_mode,
                    self.ipc_engine_backend,
                );
                self.pending_ipc_cmds.extend(cmds);
            }
            DockTab::Welcome => {
                render_welcome(ui, self.pending_explorer);
            }
            DockTab::Editor(id) => {
                *self.active_editor_id = Some(*id);
                if let Some(editor) = self.editors.get_mut(id) {
                    match editor {
                        OpenEditor::Code(code) => {
                            for act in code.ui(ui) {
                                match act {
                                    CodeEditorAction::RequestLint(p) => {
                                        if p.extension().and_then(|s| s.to_str()) == Some("py") {
                                            *self.pending_lint = Some((p, true));
                                        }
                                    }
                                    CodeEditorAction::Saved(p) => {
                                        let ext = p
                                            .extension()
                                            .and_then(|s| s.to_str())
                                            .unwrap_or("")
                                            .to_ascii_lowercase();
                                        if ext == "py" {
                                            *self.pending_lint = Some((p.clone(), false));
                                            self.pending_lsp_actions
                                                .push(CodeEditorAction::Saved(p));
                                        } else if ext == "dui" || ext == "dcss" {
                                            self.pending_ui_reloads.push(p);
                                        } else if matches!(
                                            ext.as_str(),
                                            "glsl" | "vs" | "fs" | "vert" | "frag"
                                        ) {
                                            self.pending_shader_reloads.push(p);
                                        } else if p.file_name().and_then(|s| s.to_str())
                                            == Some("divyr.toml")
                                        {
                                            *self.pending_manifest_reload = true;
                                        }
                                    }
                                    other => {
                                        self.pending_lsp_actions.push(other);
                                    }
                                }
                            }
                        }
                        OpenEditor::Fpg(fpg) => {
                            for act in fpg.ui(ui) {
                                self.pending_fpg_actions.push((*id, act));
                            }
                        }
                        OpenEditor::PixelArt(pa) => {
                            for act in pa.ui(ui) {
                                self.pending_pixel_actions.push((*id, act));
                            }
                        }
                        OpenEditor::Texture(tex) => {
                            let act = tex.ui(ui);
                            if !matches!(act, TexturePreviewAction::None) {
                                self.pending_texture_actions.push(act);
                            }
                        }
                        OpenEditor::Model3D(m3d) => {
                            let act = m3d.ui(ui);
                            if !matches!(act, ModelPreviewAction::None) {
                                self.pending_model_actions.push(act);
                            }
                        }
                        OpenEditor::Scene3D(sc) => sc.ui(ui),
                        OpenEditor::Tilemap(tm) => tm.ui(ui),
                        OpenEditor::UiEditor(ui_ed) => match ui_ed.ui(ui) {
                            UiEditorAction::Saved(p) => {
                                self.pending_ui_reloads.push(p);
                            }
                            UiEditorAction::None => {}
                        },
                        OpenEditor::Audio(aud) => aud.ui(ui),
                        OpenEditor::SfxSynth(synth) => {
                            if let SfxSynthAction::Saved(p) = synth.ui(ui, self.project_dir) {
                                *self.pending_sfx_saved = Some(p);
                            }
                        }
                    }
                }
            }
        }
    }
}

fn dock_panel_menu_item(ui: &mut Ui, label: &str, is_open: bool) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    let check_glyph = if is_open { "✓ " } else { "  " };
    let check_color = if is_open {
        theme::SUCCESS
    } else {
        theme::TEXT_MUTED
    };
    job.append(
        check_glyph,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::monospace(12.5),
            color: check_color,
            ..Default::default()
        },
    );
    job.append(
        label,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(13.0),
            color: if is_open {
                theme::TEXT_PRIMARY
            } else {
                theme::TEXT_SECONDARY
            },
            ..Default::default()
        },
    );
    ui.add(egui::Button::new(job))
}

pub fn build_default_dock_state(center_tabs: Vec<DockTab>) -> DockState<DockTab> {
    let mut dock_state = DockState::new(center_tabs);
    let surface = dock_state.main_surface_mut();
    let [_center, _left] = surface.split_left(NodeIndex::root(), 0.20, vec![DockTab::Explorer]);
    let [center_top, _right] =
        surface.split_right(NodeIndex::root(), 0.74, vec![DockTab::Inspector]);
    let [_editors, _bottom] = surface.split_below(center_top, 0.72, vec![DockTab::Console]);
    dock_state
}

/// Returns `true` if `tab` is currently open anywhere in `dock_state`
/// (main surface OR any detached floating window surface).
pub fn is_dock_tab_open(dock_state: &DockState<DockTab>, tab: &DockTab) -> bool {
    dock_state.find_tab(tab).is_some()
}

/// Removes `tab` from whichever surface (main or detached window) holds it.
/// Returns `true` if the tab was found and removed.
pub fn close_dock_tab(dock_state: &mut DockState<DockTab>, tab: &DockTab) -> bool {
    if let Some(loc) = dock_state.find_tab(tab) {
        dock_state.remove_tab(loc);
        true
    } else {
        false
    }
}

fn find_center_leaf_on_main(dock_state: &DockState<DockTab>) -> Option<NodeIndex> {
    for (idx, node) in dock_state.main_surface().iter().enumerate() {
        if let Some(tabs) = node.tabs() {
            if tabs
                .iter()
                .any(|t| matches!(t, DockTab::Welcome | DockTab::Editor(_)))
            {
                return Some(NodeIndex(idx));
            }
        }
    }
    None
}

fn find_tab_leaf_on_main(dock_state: &DockState<DockTab>, needle: &DockTab) -> Option<NodeIndex> {
    dock_state
        .main_surface()
        .find_tab(needle)
        .map(|(node_idx, _)| node_idx)
}

/// Opens `tab` in its expected default dock region (or focuses it if already open).
/// Safe even when all tabs have been closed or detached into floating windows.
pub fn open_dock_tab(dock_state: &mut DockState<DockTab>, tab: DockTab) {
    if let Some(loc) = dock_state.find_tab(&tab) {
        dock_state.set_active_tab(loc);
        dock_state.set_focused_node_and_surface((loc.0, loc.1));
        return;
    }

    let main_has_tabs = dock_state.main_surface().num_tabs() > 0
        && dock_state
            .main_surface()
            .root_node()
            .is_some_and(|n| !n.is_empty());

    if !main_has_tabs {
        dock_state.push_to_first_leaf(tab.clone());
    } else {
        match tab {
            DockTab::Explorer => {
                dock_state
                    .main_surface_mut()
                    .split_left(NodeIndex::root(), 0.20, vec![DockTab::Explorer]);
            }
            DockTab::Inspector => {
                dock_state.main_surface_mut().split_right(
                    NodeIndex::root(),
                    0.78,
                    vec![DockTab::Inspector],
                );
            }
            DockTab::Console => {
                let target = find_center_leaf_on_main(dock_state).unwrap_or(NodeIndex::root());
                dock_state
                    .main_surface_mut()
                    .split_below(target, 0.72, vec![DockTab::Console]);
            }
            DockTab::Welcome | DockTab::Editor(_) => {
                if let Some(center_node) = find_center_leaf_on_main(dock_state) {
                    dock_state[SurfaceIndex::main()][center_node].append_tab(tab.clone());
                } else if let Some(exp_node) = find_tab_leaf_on_main(dock_state, &DockTab::Explorer)
                {
                    dock_state
                        .main_surface_mut()
                        .split_right(exp_node, 0.22, vec![tab.clone()]);
                } else if let Some(ins_node) =
                    find_tab_leaf_on_main(dock_state, &DockTab::Inspector)
                {
                    dock_state
                        .main_surface_mut()
                        .split_left(ins_node, 0.74, vec![tab.clone()]);
                } else if let Some(con_node) = find_tab_leaf_on_main(dock_state, &DockTab::Console)
                {
                    dock_state
                        .main_surface_mut()
                        .split_above(con_node, 0.28, vec![tab.clone()]);
                } else {
                    dock_state.push_to_first_leaf(tab.clone());
                }
            }
        }
    }

    if let Some(loc) = dock_state.find_tab(&tab) {
        dock_state.set_active_tab(loc);
        dock_state.set_focused_node_and_surface((loc.0, loc.1));
    }
}

/// Toggles `tab`: closes it if currently open (main or floating surface),
/// or opens & focuses it in its default region if closed.
/// Returns the new open state (`true` = open, `false` = closed).
pub fn toggle_dock_tab(dock_state: &mut DockState<DockTab>, tab: DockTab) -> bool {
    if close_dock_tab(dock_state, &tab) {
        false
    } else {
        open_dock_tab(dock_state, tab);
        true
    }
}

#[derive(Clone, Copy)]
enum WindowControlKind {
    Minimize,
    Maximize,
    Restore,
    Close,
}

fn window_control_circle(ui: &mut Ui, kind: WindowControlKind) -> egui::Response {
    let size = egui::vec2(24.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let painter = ui.painter();
    let center = rect.center();
    let radius = 11.0;

    let is_close = matches!(kind, WindowControlKind::Close);
    let fill = if resp.is_pointer_button_down_on() {
        if is_close {
            Color32::from_rgb(0xC8, 0x32, 0x38)
        } else {
            Color32::from_rgb(0x33, 0x3B, 0x4E)
        }
    } else if resp.hovered() {
        if is_close {
            Color32::from_rgb(0xE5, 0x48, 0x4D)
        } else {
            Color32::from_rgb(0x28, 0x30, 0x42)
        }
    } else {
        Color32::from_rgb(0x1B, 0x20, 0x2D)
    };

    let fg = if resp.hovered() && is_close {
        Color32::WHITE
    } else if resp.hovered() {
        theme::TEXT_PRIMARY
    } else {
        Color32::from_rgb(0xA6, 0xB0, 0xC0)
    };

    painter.circle_filled(center, radius, fill);
    let stroke = Stroke::new(1.3_f32, fg);
    match kind {
        WindowControlKind::Minimize => {
            painter.line_segment(
                [
                    egui::pos2(center.x - 4.0, center.y + 1.0),
                    egui::pos2(center.x + 4.0, center.y + 1.0),
                ],
                stroke,
            );
        }
        WindowControlKind::Maximize => {
            let r = egui::Rect::from_center_size(center, egui::vec2(8.0, 8.0));
            painter.rect_stroke(r, 1.5, stroke);
        }
        WindowControlKind::Restore => {
            let back = egui::Rect::from_center_size(
                egui::pos2(center.x + 1.2, center.y - 1.2),
                egui::vec2(6.5, 6.5),
            );
            let front = egui::Rect::from_center_size(
                egui::pos2(center.x - 1.2, center.y + 1.2),
                egui::vec2(6.5, 6.5),
            );
            painter.rect_stroke(back, 1.0, stroke);
            painter.rect_filled(front, 1.0, fill);
            painter.rect_stroke(front, 1.0, stroke);
        }
        WindowControlKind::Close => {
            let d = 3.6;
            painter.line_segment(
                [
                    egui::pos2(center.x - d, center.y - d),
                    egui::pos2(center.x + d, center.y + d),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(center.x + d, center.y - d),
                    egui::pos2(center.x - d, center.y + d),
                ],
                stroke,
            );
        }
    }

    resp
}

fn modern_action_btn(
    ui: &mut Ui,
    icon: &str,
    label: &str,
    icon_color: Color32,
    bg: Color32,
    border: Color32,
) -> egui::Response {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        icon,
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(11.5),
            color: icon_color,
            ..Default::default()
        },
    );
    job.append(
        &format!("  {label}"),
        0.0,
        egui::TextFormat {
            font_id: egui::FontId::proportional(12.5),
            color: theme::TEXT_PRIMARY,
            ..Default::default()
        },
    );
    let btn = egui::Button::new(job)
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(egui::Rounding::same(6.0))
        .min_size(egui::vec2(78.0, 26.0));
    ui.add(btn)
}

fn render_welcome(ui: &mut Ui, pending_explorer: &mut ExplorerAction) {
    Frame::none()
        .fill(theme::BG_PANEL)
        .inner_margin(Margin::same(32.0))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.heading(
                    egui::RichText::new("Welcome to Divyr Studio")
                        .size(24.0)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.add_space(4.0);
                ui.label(
                    egui::RichText::new(
                        "Modern 2D/2.5D/3D game studio inspired by DIV Games Studio — Python/Raylib coroutine runtime + native Rust IDE.",
                    )
                    .color(theme::TEXT_SECONDARY),
                );
                ui.add_space(18.0);

                ui.horizontal(|ui| {
                    if theme::pill_button(ui, "+ New Project", theme::ACCENT, Color32::WHITE).clicked() {
                        *pending_explorer = ExplorerAction::OpenNewProjectModal;
                    }
                    if theme::subtle_pill_button(ui, "Open Project", theme::INFO).clicked() {
                        *pending_explorer = ExplorerAction::OpenProjectModal;
                    }
                    if theme::subtle_pill_button(ui, "+ New FPG Library", theme::PURPLE).clicked() {
                        *pending_explorer = ExplorerAction::NewFpg;
                    }
                    if theme::subtle_pill_button(ui, "New Pixel Art Sprite", theme::WARNING).clicked() {
                        *pending_explorer = ExplorerAction::NewPixelArt;
                    }
                    if theme::subtle_pill_button(ui, "🎵 Open SFX Synth", theme::SUCCESS).clicked() {
                        *pending_explorer = ExplorerAction::OpenSfxSynth;
                    }
                });

                ui.add_space(20.0);
                theme::card_frame().show(ui, |ui| {
                    ui.label(egui::RichText::new("Integrated Tools").strong().color(theme::TEXT_PRIMARY));
                    ui.add_space(6.0);
                    for (badge_txt, col, desc) in [
                        ("PY", theme::INFO, "Python & GLSL shader code editor with Divyr 2D/3D API highlighting, ruff linting & shader hot-reload"),
                        ("3D", Color32::from_rgb(0x2D, 0xD4, 0xBF), "Hardware-accelerated OpenGL 3D model orbit previewer & marker inspector (spawn_from_glb)"),
                        ("SCN", Color32::from_rgb(0x2D, 0xD4, 0xBF), "Visual 3D & 2.5D Scene Composer (*.scene.json) with camera, lights, colliders, post-FX & ortho side-view"),
                        ("FPG", theme::PURPLE, "Sprite library manager with control points editor, animation preview & 2.5D upright billboards"),
                        ("PNG", theme::WARNING, "Integrated pixel art editor + read-only high-res texture previewer (PNG/JPG/BMP/TGA)"),
                        ("MAP", theme::SUCCESS, "Multi-layer parallax tilemap & level editor compatible with Divyr Scroll"),
                        ("UI", theme::ACCENT_HOVER, "Declarative .dui / .dcss UI editor with live Flexbox preview & IPC hot-reload"),
                        ("IPC", theme::ACCENT_HOVER, "Live JSON-RPC v1.3 debugger with process transform editing, post-FX toggles, UI inspector & 3D scene"),
                    ] {
                        ui.horizontal(|ui| {
                            theme::badge(ui, badge_txt, col);
                            ui.label(egui::RichText::new(desc).color(theme::TEXT_SECONDARY).size(12.5));
                        });
                    }
                });
            });
        });
}

fn detect_workspace_root() -> Option<PathBuf> {
    if let Ok(cwd) = std::env::current_dir() {
        for ancestor in cwd.ancestors() {
            if ancestor.join("engine").is_dir() && ancestor.join("ide").is_dir() {
                return Some(ancestor.to_path_buf());
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        for ancestor in exe.ancestors() {
            if ancestor.join("engine").is_dir() && ancestor.join("ide").is_dir() {
                return Some(ancestor.to_path_buf());
            }
        }
    }
    None
}

const SYSTEM_ENGINE_DIR: &str = "/usr/share/divyr-studio/engine";

fn detect_engine_dir_from(
    env_override: Option<&Path>,
    workspace_root: Option<&Path>,
    exe_path: Option<&Path>,
    system_dir: &Path,
) -> Option<PathBuf> {
    if let Some(dir) = env_override {
        if dir.join("pyproject.toml").is_file() {
            return Some(dir.to_path_buf());
        }
    }
    if let Some(root) = workspace_root {
        let eng = root.join("engine");
        if eng.join("pyproject.toml").is_file() {
            return Some(eng);
        }
    }
    if let Some(exe) = exe_path {
        if let Some(prefix) = exe.parent().and_then(|bin_dir| bin_dir.parent()) {
            let bundled = prefix.join("share/divyr-studio/engine");
            if bundled.join("pyproject.toml").is_file() {
                return Some(bundled);
            }
        }
    }
    if system_dir.join("pyproject.toml").is_file() {
        return Some(system_dir.to_path_buf());
    }
    None
}

fn detect_engine_dir() -> Option<PathBuf> {
    let env_override = std::env::var_os("DIVYR_ENGINE_DIR").map(PathBuf::from);
    let workspace_root = detect_workspace_root();
    let exe_path = std::env::current_exe().ok();
    detect_engine_dir_from(
        env_override.as_deref(),
        workspace_root.as_deref(),
        exe_path.as_deref(),
        Path::new(SYSTEM_ENGINE_DIR),
    )
}

pub fn resolve_new_project_file(project_dir: &Path, rel_path: &str) -> Result<PathBuf, String> {
    let trimmed = rel_path.trim().trim_start_matches('/');
    if trimmed.is_empty() {
        return Err("Filename cannot be empty.".to_string());
    }
    let rel = Path::new(trimmed);
    for comp in rel.components() {
        if matches!(
            comp,
            std::path::Component::ParentDir
                | std::path::Component::RootDir
                | std::path::Component::Prefix(_)
        ) {
            return Err("Path must stay inside the project folder (no '..').".to_string());
        }
    }
    let target = project_dir.join(rel);
    if target.exists() {
        return Err(format!("{trimmed} already exists."));
    }
    Ok(target)
}

pub fn create_project_file(
    project_dir: &Path,
    rel_path: &str,
    content: &str,
) -> Result<PathBuf, String> {
    let target = resolve_new_project_file(project_dir, rel_path)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create parent folder: {e}"))?;
    }
    std::fs::write(&target, content).map_err(|e| format!("Failed to create file: {e}"))?;
    Ok(target)
}

fn to_pascal_case(s: &str) -> String {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

fn read_system_clipboard_text(fallback: &str) -> String {
    let cmds: &[(&str, &[&str])] = &[
        ("wl-paste", &["--no-newline"]),
        ("xclip", &["-o", "-selection", "clipboard"]),
        ("xsel", &["--clipboard", "--output"]),
    ];
    for (prog, args) in cmds {
        if let Ok(out) = std::process::Command::new(prog).args(*args).output() {
            if out.status.success() {
                if let Ok(text) = String::from_utf8(out.stdout) {
                    if !text.is_empty() {
                        return text;
                    }
                }
            }
        }
    }
    fallback.to_string()
}

pub fn delete_project_path(project_dir: &Path, target: &Path) -> Result<(), String> {
    let canon_root = std::fs::canonicalize(project_dir)
        .map_err(|e| format!("Invalid project directory: {e}"))?;
    let canon_target = std::fs::canonicalize(target)
        .map_err(|e| format!("Target path not found: {e}"))?;

    if canon_target == canon_root || !canon_target.starts_with(&canon_root) {
        return Err("Refusing to delete path outside the active project directory.".to_string());
    }

    if canon_target.is_dir() {
        std::fs::remove_dir_all(&canon_target)
            .map_err(|e| format!("Failed to delete folder: {e}"))
    } else {
        std::fs::remove_file(&canon_target).map_err(|e| format!("Failed to delete file: {e}"))
    }
}

#[allow(dead_code)]
fn _path_unused_guard(_: &Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_delete_project_path_safety() {
        let base = std::env::temp_dir().join(format!("divyr_del_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let proj = base.join("proj");
        let outside = base.join("outside.txt");
        let inside_file = proj.join("assets").join("old.png");
        let inside_dir = proj.join("assets").join("old.dfpg");

        std::fs::create_dir_all(&inside_dir).unwrap();
        std::fs::write(&outside, b"keep").unwrap();
        std::fs::write(&inside_file, b"delete").unwrap();
        std::fs::write(inside_dir.join("atlas.json"), b"{}").unwrap();

        // Must refuse deleting outside project or project root itself
        assert!(delete_project_path(&proj, &outside).is_err());
        assert!(outside.is_file());
        assert!(delete_project_path(&proj, &proj).is_err());
        assert!(proj.is_dir());

        // Must allow deleting file and directory inside project
        delete_project_path(&proj, &inside_file).unwrap();
        assert!(!inside_file.exists());
        delete_project_path(&proj, &inside_dir).unwrap();
        assert!(!inside_dir.exists());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_create_project_file_and_traversal_guard() {
        let base = std::env::temp_dir().join(format!("divyr_newfile_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        assert!(create_project_file(&base, "../escape.py", "").is_err());
        assert!(create_project_file(&base, "   ", "").is_err());

        let created = create_project_file(&base, "scripts/enemy.py", "pass\n").unwrap();
        assert!(created.is_file());
        assert_eq!(std::fs::read_to_string(&created).unwrap(), "pass\n");
        assert!(create_project_file(&base, "scripts/enemy.py", "dup").is_err());

        assert_eq!(to_pascal_case("enemy_boss_1"), "EnemyBoss1");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_studio_state_persistence_and_recent_projects() {
        let base = std::env::temp_dir().join(format!("divyr_state_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let p1 = base.join("proj_a");
        let p2 = base.join("proj_b");
        std::fs::create_dir_all(&p1).unwrap();
        std::fs::create_dir_all(&p2).unwrap();

        let state_file = base.join("state.json");
        let mut state = StudioState::default();
        state.record_opened_project(&p1);
        state.record_opened_project(&p2);
        state.record_opened_project(&p1);
        assert_eq!(state.recent_projects.len(), 2);
        assert_eq!(
            state.last_project,
            Some(std::fs::canonicalize(&p1).unwrap())
        );

        state.save_to_path(&state_file).unwrap();
        let loaded = StudioState::load_from_path(&state_file).unwrap();
        assert_eq!(loaded, state);

        state.clear_last_project();
        assert_eq!(state.last_project, None);
        assert_eq!(state.recent_projects.len(), 2);

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_tab_viewer_id_stable_across_dirty_transitions() {
        let base = std::env::temp_dir().join(format!("divyr_tab_id_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dir_a = base.join("a");
        let dir_b = base.join("b");
        std::fs::create_dir_all(&dir_a).unwrap();
        std::fs::create_dir_all(&dir_b).unwrap();
        let file_a = dir_a.join("main.py");
        let file_b = dir_b.join("main.py");
        std::fs::write(&file_a, "x = 1\n").unwrap();
        std::fs::write(&file_b, "x = 2\n").unwrap();

        let mut editors = HashMap::new();
        editors.insert(1, OpenEditor::Code(CodeEditor::open(file_a).unwrap()));
        editors.insert(2, OpenEditor::Code(CodeEditor::open(file_b).unwrap()));

        let mut active_editor_id = Some(1);
        let mut console = ConsolePanel::default();
        let mut inspector = InspectorPanel::default();
        let mut pending_explorer = ExplorerAction::None;
        let mut pending_console = ConsoleAction::None;
        let mut pending_ipc_cmds = Vec::new();
        let mut pending_lint = None;
        let mut pending_lsp_actions = Vec::new();
        let mut pending_manifest_reload = false;
        let mut pending_ui_reloads = Vec::new();
        let mut pending_shader_reloads = Vec::new();
        let mut pending_sfx_saved = None;
        let mut pending_fpg_actions = Vec::new();
        let mut pending_pixel_actions = Vec::new();
        let mut pending_model_actions = Vec::new();
        let mut pending_texture_actions = Vec::new();
        let mut closed_editors = Vec::new();

        let mut viewer = StudioTabViewer {
            project_name: None,
            project_dir: None,
            file_tree: &[],
            active_file: None,
            editors: &mut editors,
            active_editor_id: &mut active_editor_id,
            console: &mut console,
            inspector: &mut inspector,
            ipc_connected: false,
            ipc_engine_version: None,
            ipc_engine_mode: None,
            ipc_engine_backend: None,
            pending_explorer: &mut pending_explorer,
            pending_console: &mut pending_console,
            pending_ipc_cmds: &mut pending_ipc_cmds,
            pending_lint: &mut pending_lint,
            pending_lsp_actions: &mut pending_lsp_actions,
            pending_manifest_reload: &mut pending_manifest_reload,
            pending_ui_reloads: &mut pending_ui_reloads,
            pending_shader_reloads: &mut pending_shader_reloads,
            pending_sfx_saved: &mut pending_sfx_saved,
            pending_fpg_actions: &mut pending_fpg_actions,
            pending_pixel_actions: &mut pending_pixel_actions,
            pending_model_actions: &mut pending_model_actions,
            pending_texture_actions: &mut pending_texture_actions,
            closed_editors: &mut closed_editors,
        };

        let mut tab1 = DockTab::Editor(1);
        let mut tab2 = DockTab::Editor(2);

        let clean_title = viewer.title(&mut tab1).text().to_string();
        let clean_id = viewer.id(&mut tab1);
        let other_id = viewer.id(&mut tab2);
        assert_ne!(clean_id, other_id, "tabs with same filename must have distinct IDs");

        if let Some(OpenEditor::Code(ed)) = viewer.editors.get_mut(&1) {
            ed.dirty = true;
        }
        let dirty_title = viewer.title(&mut tab1).text().to_string();
        let dirty_id = viewer.id(&mut tab1);

        assert_ne!(clean_title, dirty_title);
        assert_eq!(clean_id, dirty_id, "tab ID must remain stable when dirty state changes");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_all_dock_tabs_are_closeable() {
        let mut editors = HashMap::new();
        let mut active_editor_id = None;
        let mut console = ConsolePanel::default();
        let mut inspector = InspectorPanel::default();
        let mut pending_explorer = ExplorerAction::None;
        let mut pending_console = ConsoleAction::None;
        let mut pending_ipc_cmds = Vec::new();
        let mut pending_lint = None;
        let mut pending_lsp_actions = Vec::new();
        let mut pending_manifest_reload = false;
        let mut pending_ui_reloads = Vec::new();
        let mut pending_shader_reloads = Vec::new();
        let mut pending_sfx_saved = None;
        let mut pending_fpg_actions = Vec::new();
        let mut pending_pixel_actions = Vec::new();
        let mut pending_model_actions = Vec::new();
        let mut pending_texture_actions = Vec::new();
        let mut closed_editors = Vec::new();

        let mut viewer = StudioTabViewer {
            project_name: None,
            project_dir: None,
            file_tree: &[],
            active_file: None,
            editors: &mut editors,
            active_editor_id: &mut active_editor_id,
            console: &mut console,
            inspector: &mut inspector,
            ipc_connected: false,
            ipc_engine_version: None,
            ipc_engine_mode: None,
            ipc_engine_backend: None,
            pending_explorer: &mut pending_explorer,
            pending_console: &mut pending_console,
            pending_ipc_cmds: &mut pending_ipc_cmds,
            pending_lint: &mut pending_lint,
            pending_lsp_actions: &mut pending_lsp_actions,
            pending_manifest_reload: &mut pending_manifest_reload,
            pending_ui_reloads: &mut pending_ui_reloads,
            pending_shader_reloads: &mut pending_shader_reloads,
            pending_sfx_saved: &mut pending_sfx_saved,
            pending_fpg_actions: &mut pending_fpg_actions,
            pending_pixel_actions: &mut pending_pixel_actions,
            pending_model_actions: &mut pending_model_actions,
            pending_texture_actions: &mut pending_texture_actions,
            closed_editors: &mut closed_editors,
        };

        for mut tab in [
            DockTab::Explorer,
            DockTab::Console,
            DockTab::Inspector,
            DockTab::Welcome,
            DockTab::Editor(1),
        ] {
            assert!(
                viewer.closeable(&mut tab),
                "DockTab::{tab:?} must be closeable"
            );
        }
    }

    #[test]
    fn test_toggle_close_and_reopen_all_builtin_dock_tabs() {
        let mut dock = build_default_dock_state(vec![DockTab::Welcome]);
        let all_tabs = [
            DockTab::Explorer,
            DockTab::Console,
            DockTab::Inspector,
            DockTab::Welcome,
        ];

        // Initially all 4 built-in panels are open
        for tab in &all_tabs {
            assert!(is_dock_tab_open(&dock, tab), "{tab:?} should start open");
        }

        // Toggle every built-in panel closed (including emptying the entire main surface)
        for tab in &all_tabs {
            let now_open = toggle_dock_tab(&mut dock, tab.clone());
            assert!(!now_open, "toggling open {tab:?} should close it");
            assert!(
                !is_dock_tab_open(&dock, tab),
                "{tab:?} should report closed"
            );
        }
        assert_eq!(dock.main_surface().num_tabs(), 0);

        // Reopen all 4 in reverse order (starting from an empty dock)
        for tab in all_tabs.iter().rev() {
            let now_open = toggle_dock_tab(&mut dock, tab.clone());
            assert!(now_open, "toggling closed {tab:?} should reopen it");
            assert!(
                is_dock_tab_open(&dock, tab),
                "{tab:?} should report open after reopen"
            );
        }

        // Close all again and reopen in another order (Console -> Inspector -> Explorer -> Welcome)
        for tab in &all_tabs {
            assert!(!toggle_dock_tab(&mut dock, tab.clone()));
        }
        for tab in [
            DockTab::Console,
            DockTab::Inspector,
            DockTab::Explorer,
            DockTab::Welcome,
        ] {
            assert!(toggle_dock_tab(&mut dock, tab.clone()));
            assert!(is_dock_tab_open(&dock, &tab));
        }
        assert_eq!(dock.main_surface().num_tabs(), 4);
    }

    #[test]
    fn test_detached_floating_dock_tab_detection_close_and_reopen() {
        let mut dock = build_default_dock_state(vec![DockTab::Welcome]);

        // Detach Inspector and Console into separate floating windows
        let ins_loc = dock.find_tab(&DockTab::Inspector).expect("inspector open");
        dock.detach_tab(
            ins_loc,
            egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(300.0, 400.0)),
        );
        let con_loc = dock.find_tab(&DockTab::Console).expect("console open");
        dock.detach_tab(
            con_loc,
            egui::Rect::from_min_size(egui::pos2(200.0, 200.0), egui::vec2(400.0, 200.0)),
        );

        // Both detached tabs must be detected as open and live on non-main surfaces
        assert!(is_dock_tab_open(&dock, &DockTab::Inspector));
        assert!(is_dock_tab_open(&dock, &DockTab::Console));
        assert!(!dock.find_tab(&DockTab::Inspector).unwrap().0.is_main());
        assert!(!dock.find_tab(&DockTab::Console).unwrap().0.is_main());

        // Toggling a detached tab closes it cleanly (and cleans up its floating window)
        assert!(!toggle_dock_tab(&mut dock, DockTab::Inspector));
        assert!(!is_dock_tab_open(&dock, &DockTab::Inspector));

        assert!(!toggle_dock_tab(&mut dock, DockTab::Console));
        assert!(!is_dock_tab_open(&dock, &DockTab::Console));

        // Toggling them again reopens them cleanly on the main surface
        assert!(toggle_dock_tab(&mut dock, DockTab::Inspector));
        assert!(is_dock_tab_open(&dock, &DockTab::Inspector));
        assert!(dock.find_tab(&DockTab::Inspector).unwrap().0.is_main());

        assert!(toggle_dock_tab(&mut dock, DockTab::Console));
        assert!(is_dock_tab_open(&dock, &DockTab::Console));
        assert!(dock.find_tab(&DockTab::Console).unwrap().0.is_main());
    }

    #[test]
    fn test_launch_options_cli_parsing() {
        let opts = LaunchOptions::from_args(
            [
                "--open-project",
                "examples/ui_demo",
                "--open-file",
                "assets/ui/hud.dui",
                "--ui-split",
                "--hide-inspector",
                "--connect-debug",
                "19890",
                "--screenshot",
                "out.png",
                "--screenshot-frames",
                "20",
            ]
            .into_iter()
            .map(String::from),
        );
        assert_eq!(opts.open_project, Some(PathBuf::from("examples/ui_demo")));
        assert_eq!(opts.open_file, Some(PathBuf::from("assets/ui/hud.dui")));
        assert!(opts.ui_split_mode);
        assert!(opts.hide_inspector);
        assert_eq!(opts.connect_debug_port, Some(19890));
        assert_eq!(opts.screenshot_out, Some(PathBuf::from("out.png")));
        assert_eq!(opts.screenshot_delay_frames, 20);
    }

    #[test]
    fn test_detect_engine_dir_from_env_and_appimage_layout() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let tmp = std::env::temp_dir().join(format!("divyr_engine_detect_{nonce}"));

        let env_dir = tmp.join("env_engine");
        let appdir_bin = tmp.join("AppDir/usr/bin");
        let appdir_eng = tmp.join("AppDir/usr/share/divyr-studio/engine");
        let sys_dir = tmp.join("sys_engine");

        std::fs::create_dir_all(&env_dir).unwrap();
        std::fs::create_dir_all(&appdir_bin).unwrap();
        std::fs::create_dir_all(&appdir_eng).unwrap();
        std::fs::create_dir_all(&sys_dir).unwrap();

        std::fs::write(env_dir.join("pyproject.toml"), "[project]\nname='divyr'\n").unwrap();
        std::fs::write(appdir_eng.join("pyproject.toml"), "[project]\nname='divyr'\n").unwrap();
        std::fs::write(sys_dir.join("pyproject.toml"), "[project]\nname='divyr'\n").unwrap();

        let exe_path = appdir_bin.join("divyr-studio");

        assert_eq!(
            detect_engine_dir_from(Some(&env_dir), None, Some(&exe_path), &sys_dir),
            Some(env_dir.clone())
        );
        assert_eq!(
            detect_engine_dir_from(None, None, Some(&exe_path), &sys_dir),
            Some(appdir_eng.clone())
        );
        assert_eq!(
            detect_engine_dir_from(None, None, None, &sys_dir),
            Some(sys_dir.clone())
        );

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
