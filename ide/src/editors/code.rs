use std::collections::HashSet;
use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::text::{CCursor, CCursorRange, LayoutJob, LayoutSection, TextFormat};
use egui::{Color32, FontId, Key, Modifiers, ScrollArea, Stroke, Ui};

use crate::theme;

const PY_KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class",
    "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global",
    "if", "import", "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return",
    "try", "while", "with", "yield", "match", "case",
];

const PY_BUILTINS: &[&str] = &[
    "abs", "all", "any", "bool", "dict", "enumerate", "float", "int", "len", "list", "max",
    "min", "print", "range", "round", "set", "str", "sum", "super", "tuple", "type", "zip",
    "self", "cls", "isinstance", "hasattr", "getattr", "setattr", "sorted", "reversed",
];

const DIVYR_API: &[&str] = &[
    "Process", "Process3D", "frame", "signal", "run", "load_fpg", "collision", "get_point",
    "write", "delete_text", "key", "mouse", "Scroll", "Camera", "Camera3D", "Tilemap", "Signal",
    "UIProcess", "UIDocument", "UIElement", "UIEvent",
    "load_ui", "unload_ui", "ui_wants_mouse", "ui_wants_keyboard",
    "Light3D", "FogConfig", "Skybox", "Scene3D", "Model", "Mesh", "Shader",
    "Vec2", "Vec3", "AABB", "Ray", "BoxCollider", "SphereCollider", "CapsuleCollider",
    "CollisionSystem3D", "load_model", "load_shader", "reload_shaders",
    "set_camera_3d", "get_camera_3d", "add_light", "clear_lights", "set_fog",
    "raycast", "collision_3d", "ground_height_below", "spawn_from_glb", "parse_glb_markers",
    "create_cube_mesh", "create_plane_mesh", "create_sphere_mesh", "create_cylinder_mesh",
    "set_debug_draw_3d", "lock_cursor", "advance_3d",
    "ParticleEmitter", "PostProcessStack", "EASING_FUNCTIONS", "hit_stop", "camera_shake", "tween",
    "flash", "palette_swap", "Light2D", "Lighting2D", "add_light_2d", "clear_lights_2d",
    "set_ambient_2d", "add_effect", "remove_effect", "clear_effects", "get_effects",
    "enable_physics", "enable_physics_3d", "apply_impulse", "set_velocity",
    "apply_impulse_3d", "set_velocity_3d", "set_physics_gravity_2d", "set_physics_gravity_3d",
    "load_scene_3d", "LoadedScene3D",
    "S_KILL", "S_SLEEP", "S_FREEZE", "S_WAKEUP",
    "S_KILL_TREE", "S_SLEEP_TREE", "S_FREEZE_TREE", "S_WAKEUP_TREE",
    "FLAG_FLIP_H", "FLAG_FLIP_V",
];

const GLSL_KEYWORDS: &[&str] = &[
    "uniform", "in", "out", "inout", "attribute", "varying", "layout", "location", "const",
    "struct", "if", "else", "for", "while", "do", "switch", "case", "default", "break",
    "continue", "return", "discard", "void", "precision", "highp", "mediump", "lowp", "flat",
    "smooth", "noperspective", "true", "false",
];

const GLSL_TYPES: &[&str] = &[
    "float", "double", "int", "uint", "bool", "vec2", "vec3", "vec4", "ivec2", "ivec3", "ivec4",
    "uvec2", "uvec3", "uvec4", "bvec2", "bvec3", "bvec4", "mat2", "mat3", "mat4", "sampler2D",
    "sampler3D", "samplerCube", "sampler2DShadow",
];

const GLSL_BUILTINS: &[&str] = &[
    "gl_Position", "gl_FragCoord", "gl_FragColor", "gl_PointSize", "gl_VertexID", "gl_InstanceID",
    "texture", "texture2D", "textureCube", "mix", "clamp", "dot", "cross", "normalize", "length",
    "distance", "reflect", "refract", "pow", "exp", "log", "sqrt", "inversesqrt", "abs", "sign",
    "floor", "ceil", "fract", "mod", "min", "max", "step", "smoothstep", "sin", "cos", "tan",
    "asin", "acos", "atan", "dFdx", "dFdy", "fwidth",
];

const DUI_TAGS: &[&str] = &[
    "ui", "panel", "row", "column", "grid", "label", "button", "image", "progress", "input",
    "slider", "scroll", "checkbox", "spacer",
];

const DUI_ATTRS: &[&str] = &[
    "id", "class", "text", "src", "value", "min", "max", "step", "placeholder", "maxlength",
    "on-click", "on-change", "on-submit", "bind-text", "bind-value", "nav-up", "nav-down",
    "nav-left", "nav-right",
];

const DCSS_PROPS: &[&str] = &[
    "display", "flex-direction", "justify-content", "align-items", "gap", "width", "height",
    "min-width", "max-width", "min-height", "max-height", "padding", "margin", "background-color",
    "color", "font-size", "border", "border-radius", "opacity", "overflow", "transition",
    "position", "top", "left", "right", "bottom",
];

/// Curated Divyr API completion signatures for the autocomplete popup.
const DIVYR_COMPLETIONS: &[(&str, &str, &str)] = &[
    ("Process", "class", "2D coroutine entity"),
    ("Process3D", "class", "3D coroutine entity"),
    ("UIProcess", "class", "Reactive UI controller"),
    ("frame", "fn", "yield frame() -> next tick"),
    ("run", "fn", "run(main_process, ...)"),
    ("signal", "fn", "signal(target, S_KILL | S_SLEEP | ...)"),
    ("load_fpg", "fn", "load_fpg(path) -> fpg_id"),
    ("collision", "fn", "collision(target_cls) -> Process | None"),
    ("get_point", "fn", "get_point(n) -> (x, y)"),
    ("write", "fn", "write(font, x, y, align, text) -> id"),
    ("delete_text", "fn", "delete_text(text_id)"),
    ("key", "fn", "key(name) -> bool"),
    ("load_ui", "fn", "load_ui(dui_path, dcss_path=...)"),
    ("unload_ui", "fn", "unload_ui(doc)"),
    ("load_model", "fn", "load_model(path) -> Model"),
    ("load_shader", "fn", "load_shader(vs_path, fs_path) -> Shader"),
    ("load_scene_3d", "fn", "load_scene_3d(path) -> LoadedScene3D"),
    ("set_camera_3d", "fn", "set_camera_3d(camera)"),
    ("add_light", "fn", "add_light(Light3D(...))"),
    ("raycast", "fn", "raycast(origin, direction, max_dist)"),
    ("collision_3d", "fn", "collision_3d(target_cls) -> Process3D | None"),
    ("ParticleEmitter", "class", "2D GPU/sprite particle emitter"),
    ("PostProcessStack", "class", "Screen-space post-processing"),
    ("hit_stop", "fn", "hit_stop(frames)"),
    ("camera_shake", "fn", "camera_shake(intensity, duration)"),
    ("tween", "fn", "tween(obj, attr, target, duration, ease)"),
    ("enable_physics", "fn", "enable_physics(body_type='dynamic', ...)"),
    ("enable_physics_3d", "fn", "enable_physics_3d(body_type='dynamic', ...)"),
    ("S_KILL", "const", "Terminate process"),
    ("S_SLEEP", "const", "Pause process & hide"),
    ("S_FREEZE", "const", "Pause process & keep visible"),
    ("S_WAKEUP", "const", "Resume process"),
    ("S_KILL_TREE", "const", "Terminate process & descendants"),
];

const INDENT_WIDTH: usize = 4;
const DEFAULT_FONT_SIZE: f32 = 13.0;
const MIN_FONT_SIZE: f32 = 10.0;
const MAX_FONT_SIZE: f32 = 24.0;

#[derive(Debug, Clone)]
pub struct LintDiagnostic {
    pub line: usize,
    pub col: usize,
    pub code: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    pub label: String,
    pub kind: &'static str,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct HighlightCacheKey {
    text_rev: u64,
    highlight_line: Option<usize>,
    cursor_line: usize,
    bracket_pair: Option<(usize, usize)>,
    find_query: String,
    find_case_sensitive: bool,
    find_whole_word: bool,
    active_match_idx: Option<usize>,
    font_size_tenths: u32,
    diag_sig: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EditorLanguage {
    Python,
    Dui,
    Dcss,
    Glsl,
    Toml,
    Json,
    Plain,
}

pub struct CodeEditor {
    pub path: PathBuf,
    pub text: String,
    pub dirty: bool,
    pub cursor_line: usize,
    pub cursor_col: usize,
    pub highlight_line: Option<usize>,
    pub diagnostics: Vec<LintDiagnostic>,
    pub status_msg: String,

    // Menu-driven Edit support (Undo/Redo/Cut/Copy/Paste/Select All)
    undo_stack: Vec<String>,
    redo_stack: Vec<String>,
    last_snapshot: String,
    last_selection: Option<(usize, usize)>,
    edit_widget_id: Option<egui::Id>,

    // Editor v2 state: Find & Replace, Go to Line, Autocomplete, Preferences, Cache
    text_rev: u64,
    font_size: f32,
    word_wrap: bool,
    auto_close_brackets: bool,

    // Find & Replace
    find_open: bool,
    replace_open: bool,
    find_query: String,
    replace_query: String,
    find_case_sensitive: bool,
    find_whole_word: bool,
    find_matches: Vec<(usize, usize)>, // (start_char, end_char)
    active_match_idx: Option<usize>,
    focus_find_input: bool,

    // Go to Line
    goto_open: bool,
    goto_input: String,
    focus_goto_input: bool,

    // Autocomplete
    ac_open: bool,
    ac_items: Vec<CompletionItem>,
    ac_selected: usize,
    ac_prefix_start: usize, // char index where current identifier starts
    ac_caret_pos: Option<egui::Pos2>,

    // Cursor & Scroll synchronization
    pending_cursor_range: Option<(usize, usize)>,
    pending_scroll_to_line: Option<usize>,
    request_edit_focus: bool,

    // Highlight LayoutJob cache (avoids re-lexing unchanged text every frame)
    cached_key: Option<HighlightCacheKey>,
    cached_job: Option<LayoutJob>,

    // LSP integration state
    doc_version: i32,
    lsp_dirty_since: Option<Instant>,
    pub lsp_server_name: Option<String>,
    pub lsp_hover_text: Option<String>,
    lsp_hover_pos: Option<egui::Pos2>,
    pending_lsp_actions: Vec<CodeEditorAction>,
}

impl CodeEditor {
    pub fn open(path: PathBuf) -> Result<Self, String> {
        let text = std::fs::read_to_string(&path)
            .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
        Ok(Self::from_text(path, text))
    }

    fn from_text(path: PathBuf, text: String) -> Self {
        let last_snapshot = text.clone();
        Self {
            path,
            text,
            dirty: false,
            cursor_line: 1,
            cursor_col: 1,
            highlight_line: None,
            diagnostics: Vec::new(),
            status_msg: String::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            last_snapshot,
            last_selection: None,
            edit_widget_id: None,
            text_rev: 1,
            font_size: DEFAULT_FONT_SIZE,
            word_wrap: false,
            auto_close_brackets: true,
            find_open: false,
            replace_open: false,
            find_query: String::new(),
            replace_query: String::new(),
            find_case_sensitive: false,
            find_whole_word: false,
            find_matches: Vec::new(),
            active_match_idx: None,
            focus_find_input: false,
            goto_open: false,
            goto_input: String::new(),
            focus_goto_input: false,
            ac_open: false,
            ac_items: Vec::new(),
            ac_selected: 0,
            ac_prefix_start: 0,
            ac_caret_pos: None,
            pending_cursor_range: None,
            pending_scroll_to_line: None,
            request_edit_focus: false,
            cached_key: None,
            cached_job: None,
            doc_version: 1,
            lsp_dirty_since: None,
            lsp_server_name: None,
            lsp_hover_text: None,
            lsp_hover_pos: None,
            pending_lsp_actions: Vec::new(),
        }
    }

    fn mark_text_mutated(&mut self) {
        self.text_rev = self.text_rev.wrapping_add(1);
        self.doc_version += 1;
        self.dirty = true;
        if self.is_python() {
            self.lsp_dirty_since = Some(Instant::now());
        }
        if self.find_open && !self.find_query.is_empty() {
            self.recompute_find_matches();
        }
    }

    pub fn set_lsp_hover(&mut self, contents: String) {
        self.lsp_hover_text = Some(contents);
        self.lsp_hover_pos = self.ac_caret_pos;
    }

    pub fn merge_lsp_completions(&mut self, lsp_items: Vec<CompletionItem>) {
        if lsp_items.is_empty() {
            return;
        }
        let (a, b) = self.selection_or_caret();
        if a != b {
            return;
        }
        let caret_byte = char_to_byte_idx(&self.text, a);
        let prefix_start_byte = find_identifier_start(&self.text, caret_byte);
        let prefix = self.text[prefix_start_byte..caret_byte].to_ascii_lowercase();
        let prefix_start_char = self.text[..prefix_start_byte].chars().count();

        let mut merged: Vec<CompletionItem> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();

        for item in lsp_items {
            if !prefix.is_empty() && !item.label.to_ascii_lowercase().contains(&prefix) {
                continue;
            }
            if seen.insert(item.label.clone()) {
                merged.push(item);
            }
        }
        for item in compute_completions(&self.text, self.language(), &prefix) {
            if seen.insert(item.label.clone()) {
                merged.push(item);
            }
        }
        if !merged.is_empty() {
            self.ac_items = merged.into_iter().take(12).collect();
            self.ac_selected = 0;
            self.ac_prefix_start = prefix_start_char;
            self.ac_open = true;
        }
    }

    fn language(&self) -> EditorLanguage {
        let ext = self
            .path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .unwrap_or_default();
        match ext.as_str() {
            "py" => EditorLanguage::Python,
            "dui" => EditorLanguage::Dui,
            "dcss" => EditorLanguage::Dcss,
            "glsl" | "vs" | "fs" | "vert" | "frag" => EditorLanguage::Glsl,
            "toml" => EditorLanguage::Toml,
            "json" => EditorLanguage::Json,
            _ => EditorLanguage::Plain,
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    fn push_undo_snapshot(&mut self, prev: String) {
        if self.undo_stack.len() >= 150 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(prev);
        self.redo_stack.clear();
    }

    pub fn undo(&mut self) -> bool {
        if let Some(prev) = self.undo_stack.pop() {
            self.redo_stack.push(self.text.clone());
            self.text = prev;
            self.last_snapshot = self.text.clone();
            self.mark_text_mutated();
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if let Some(next) = self.redo_stack.pop() {
            self.undo_stack.push(self.text.clone());
            self.text = next;
            self.last_snapshot = self.text.clone();
            self.mark_text_mutated();
            true
        } else {
            false
        }
    }

    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.last_selection?;
        let (start, end) = if a <= b { (a, b) } else { (b, a) };
        if start == end {
            return None;
        }
        let s_byte = char_to_byte_idx(&self.text, start);
        let e_byte = char_to_byte_idx(&self.text, end);
        Some(self.text[s_byte..e_byte].to_string())
    }

    pub fn cut_selection(&mut self) -> Option<String> {
        let (a, b) = self.last_selection?;
        let (start, end) = if a <= b { (a, b) } else { (b, a) };
        if start == end {
            return None;
        }
        let prev = self.text.clone();
        let s_byte = char_to_byte_idx(&self.text, start);
        let e_byte = char_to_byte_idx(&self.text, end);
        let cut = self.text[s_byte..e_byte].to_string();
        self.push_undo_snapshot(prev);
        self.text.replace_range(s_byte..e_byte, "");
        self.last_snapshot = self.text.clone();
        self.last_selection = Some((start, start));
        self.pending_cursor_range = Some((start, start));
        self.mark_text_mutated();
        Some(cut)
    }

    pub fn paste_text(&mut self, clip: &str) {
        if clip.is_empty() {
            return;
        }
        let prev = self.text.clone();
        let (start, end) = match self.last_selection {
            Some((a, b)) => (a.min(b), a.max(b)),
            None => {
                let len = self.text.chars().count();
                (len, len)
            }
        };
        let s_byte = char_to_byte_idx(&self.text, start);
        let e_byte = char_to_byte_idx(&self.text, end);
        self.push_undo_snapshot(prev);
        self.text.replace_range(s_byte..e_byte, clip);
        self.last_snapshot = self.text.clone();
        let new_pos = start + clip.chars().count();
        self.last_selection = Some((new_pos, new_pos));
        self.pending_cursor_range = Some((new_pos, new_pos));
        self.mark_text_mutated();
    }

    pub fn select_all(&mut self, ctx: &egui::Context) {
        let end = self.text.chars().count();
        self.last_selection = Some((0, end));
        if let Some(id) = self.edit_widget_id {
            if let Some(mut state) = egui::TextEdit::load_state(ctx, id) {
                let range = CCursorRange::two(CCursor::new(0), CCursor::new(end));
                state.cursor.set_char_range(Some(range));
                state.store(ctx, id);
            }
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }

    pub fn save(&mut self) -> Result<(), String> {
        std::fs::write(&self.path, &self.text)
            .map_err(|e| format!("Failed to save {}: {e}", self.path.display()))?;
        self.dirty = false;
        self.status_msg = "Saved".to_string();
        Ok(())
    }

    #[allow(dead_code)]
    pub fn jump_to_line(&mut self, line: usize) {
        let total = self.text.lines().count().max(1);
        let target = line.clamp(1, total);
        self.highlight_line = Some(target);
        self.cursor_line = target;
        self.cursor_col = 1;
        let char_idx = line_col_to_char_idx(&self.text, target, 1);
        self.last_selection = Some((char_idx, char_idx));
        self.pending_cursor_range = Some((char_idx, char_idx));
        self.pending_scroll_to_line = Some(target);
        self.request_edit_focus = true;
    }

    pub fn jump_to_line_col(&mut self, line: usize, col: usize) {
        let total = self.text.lines().count().max(1);
        let target = line.clamp(1, total);
        self.highlight_line = Some(target);
        self.cursor_line = target;
        self.cursor_col = col.max(1);
        let char_idx = line_col_to_char_idx(&self.text, target, col.max(1));
        self.last_selection = Some((char_idx, char_idx));
        self.pending_cursor_range = Some((char_idx, char_idx));
        self.pending_scroll_to_line = Some(target);
        self.request_edit_focus = true;
    }

    pub fn is_python(&self) -> bool {
        self.language() == EditorLanguage::Python
    }

    pub fn is_dui(&self) -> bool {
        self.language() == EditorLanguage::Dui
    }

    pub fn is_dcss(&self) -> bool {
        self.language() == EditorLanguage::Dcss
    }

    pub fn is_ui_file(&self) -> bool {
        self.is_dui() || self.is_dcss()
    }

    pub fn is_shader(&self) -> bool {
        self.language() == EditorLanguage::Glsl
    }

    // -------------------------------------------------------------------------
    // Find & Replace
    // -------------------------------------------------------------------------

    pub fn recompute_find_matches(&mut self) {
        self.find_matches = find_all_matches(
            &self.text,
            &self.find_query,
            self.find_case_sensitive,
            self.find_whole_word,
        );
        if self.find_matches.is_empty() {
            self.active_match_idx = None;
        } else if let Some(idx) = self.active_match_idx {
            if idx >= self.find_matches.len() {
                self.active_match_idx = Some(0);
            }
        } else {
            self.active_match_idx = Some(0);
        }
    }

    pub fn find_next(&mut self, reverse: bool) {
        if self.find_query.is_empty() {
            return;
        }
        if self.find_matches.is_empty() {
            self.recompute_find_matches();
        }
        let count = self.find_matches.len();
        if count == 0 {
            return;
        }
        let next_idx = match self.active_match_idx {
            Some(i) => {
                if reverse {
                    if i == 0 { count - 1 } else { i - 1 }
                } else {
                    (i + 1) % count
                }
            }
            None => 0,
        };
        self.active_match_idx = Some(next_idx);
        let (start, end) = self.find_matches[next_idx];
        let (line, col) = index_to_line_col(&self.text, start);
        self.cursor_line = line;
        self.cursor_col = col;
        self.last_selection = Some((start, end));
        self.pending_cursor_range = Some((start, end));
        self.pending_scroll_to_line = Some(line);
    }

    pub fn replace_current(&mut self) -> bool {
        if self.find_query.is_empty() {
            return false;
        }
        if self.find_matches.is_empty() {
            self.recompute_find_matches();
        }
        let Some(idx) = self.active_match_idx else {
            return false;
        };
        let Some(&(start, end)) = self.find_matches.get(idx) else {
            return false;
        };
        let prev = self.text.clone();
        let s_byte = char_to_byte_idx(&self.text, start);
        let e_byte = char_to_byte_idx(&self.text, end);
        self.push_undo_snapshot(prev);
        self.text.replace_range(s_byte..e_byte, &self.replace_query);
        self.last_snapshot = self.text.clone();
        let new_end = start + self.replace_query.chars().count();
        self.last_selection = Some((new_end, new_end));
        self.pending_cursor_range = Some((new_end, new_end));
        self.mark_text_mutated();
        if !self.find_matches.is_empty() {
            let next = idx.min(self.find_matches.len() - 1);
            self.active_match_idx = Some(next);
            let (s, e) = self.find_matches[next];
            let (line, col) = index_to_line_col(&self.text, s);
            self.cursor_line = line;
            self.cursor_col = col;
            self.pending_cursor_range = Some((s, e));
            self.pending_scroll_to_line = Some(line);
        }
        true
    }

    pub fn replace_all(&mut self) -> usize {
        if self.find_query.is_empty() {
            return 0;
        }
        self.recompute_find_matches();
        if self.find_matches.is_empty() {
            return 0;
        }
        let count = self.find_matches.len();
        let prev = self.text.clone();
        self.push_undo_snapshot(prev);

        // Replace from back to front so byte/char indices stay valid.
        for &(start, end) in self.find_matches.iter().rev() {
            let s_byte = char_to_byte_idx(&self.text, start);
            let e_byte = char_to_byte_idx(&self.text, end);
            self.text.replace_range(s_byte..e_byte, &self.replace_query);
        }
        self.last_snapshot = self.text.clone();
        self.mark_text_mutated();
        self.status_msg = format!("Replaced {count} occurrence(s)");
        count
    }

    // -------------------------------------------------------------------------
    // Smart Editing Commands (VS Code ergonomics)
    // -------------------------------------------------------------------------

    fn selection_or_caret(&self) -> (usize, usize) {
        let total = self.text.chars().count();
        match self.last_selection {
            Some((a, b)) => (a.min(total), b.min(total)),
            None => (total, total),
        }
    }

    fn apply_text_edit_with_cursor(&mut self, new_text: String, new_sel: (usize, usize)) {
        if new_text == self.text {
            return;
        }
        let prev = std::mem::replace(&mut self.text, new_text);
        self.push_undo_snapshot(prev);
        self.last_snapshot = self.text.clone();
        self.last_selection = Some(new_sel);
        self.pending_cursor_range = Some(new_sel);
        let (l, c) = index_to_line_col(&self.text, new_sel.0);
        self.cursor_line = l;
        self.cursor_col = c;
        self.highlight_line = None;
        self.mark_text_mutated();
    }

    /// Smart Enter: preserves indentation and adds +4 spaces after `:` (Python) or `{` (GLSL/DCSS/JSON).
    pub fn handle_smart_enter(&mut self) {
        let (a, b) = self.selection_or_caret();
        let (start, end) = (a.min(b), a.max(b));
        let s_byte = char_to_byte_idx(&self.text, start);
        let e_byte = char_to_byte_idx(&self.text, end);

        let line_start_byte = self.text[..s_byte].rfind('\n').map(|i| i + 1).unwrap_or(0);
        let before_caret = &self.text[line_start_byte..s_byte];
        let base_indent: String = before_caret
            .chars()
            .take_while(|c| *c == ' ' || *c == '\t')
            .collect();

        let code_part = match self.language() {
            EditorLanguage::Python | EditorLanguage::Toml => {
                before_caret.split('#').next().unwrap_or("").trim_end()
            }
            EditorLanguage::Glsl | EditorLanguage::Dcss | EditorLanguage::Json => {
                before_caret.split("//").next().unwrap_or("").trim_end()
            }
            _ => before_caret.trim_end(),
        };

        let increase_indent = match self.language() {
            EditorLanguage::Python => code_part.ends_with(':'),
            EditorLanguage::Glsl | EditorLanguage::Dcss | EditorLanguage::Json => {
                code_part.ends_with('{') || code_part.ends_with('[')
            }
            EditorLanguage::Dui => {
                code_part.ends_with('>') && !code_part.ends_with("/>") && !code_part.contains("</")
            }
            _ => false,
        };

        let mut indent = base_indent;
        if increase_indent {
            indent.push_str(&" ".repeat(INDENT_WIDTH));
        }

        let insertion = format!("\n{indent}");
        let mut new_text = self.text.clone();
        new_text.replace_range(s_byte..e_byte, &insertion);
        let new_pos = start + insertion.chars().count();
        self.apply_text_edit_with_cursor(new_text, (new_pos, new_pos));
    }

    /// Indents or outdents the current line or all selected lines (`Tab` / `Shift+Tab`).
    pub fn indent_or_outdent(&mut self, outdent: bool) {
        let (a, b) = self.selection_or_caret();
        let (start, end) = (a.min(b), a.max(b));
        let s_byte = char_to_byte_idx(&self.text, start);
        let e_byte = char_to_byte_idx(&self.text, end);

        // Single-cursor Tab (not outdent): insert spaces to next tab stop
        if !outdent && start == end {
            let line_start_byte = self.text[..s_byte].rfind('\n').map(|i| i + 1).unwrap_or(0);
            let col_chars = self.text[line_start_byte..s_byte].chars().count();
            let spaces = INDENT_WIDTH - (col_chars % INDENT_WIDTH);
            let ins = " ".repeat(spaces);
            let mut new_text = self.text.clone();
            new_text.insert_str(s_byte, &ins);
            let new_pos = start + spaces;
            self.apply_text_edit_with_cursor(new_text, (new_pos, new_pos));
            return;
        }

        // Line-based indent/outdent covering [start..end]
        let (first_line, _) = index_to_line_col(&self.text, start);
        let effective_end = if end > start && self.text[..e_byte].ends_with('\n') {
            end - 1
        } else {
            end
        };
        let (last_line, _) = index_to_line_col(&self.text, effective_end);

        let lines: Vec<&str> = self.text.split('\n').collect();
        let mut out_lines: Vec<String> = Vec::with_capacity(lines.len());
        let mut first_line_delta: isize = 0;
        let mut total_delta: isize = 0;

        for (idx, line) in lines.iter().enumerate() {
            let ln = idx + 1;
            if ln >= first_line && ln <= last_line {
                if outdent {
                    let remove = if line.starts_with('\t') {
                        1
                    } else {
                        line.bytes().take(INDENT_WIDTH).take_while(|&b| b == b' ').count()
                    };
                    out_lines.push(line[remove..].to_string());
                    if ln == first_line {
                        first_line_delta = -(remove as isize);
                    }
                    total_delta -= remove as isize;
                } else {
                    let mut s = " ".repeat(INDENT_WIDTH);
                    s.push_str(line);
                    out_lines.push(s);
                    if ln == first_line {
                        first_line_delta = INDENT_WIDTH as isize;
                    }
                    total_delta += INDENT_WIDTH as isize;
                }
            } else {
                out_lines.push((*line).to_string());
            }
        }

        let new_text = out_lines.join("\n");
        let new_start = (start as isize + first_line_delta).max(0) as usize;
        let new_end = if start == end {
            new_start
        } else {
            (end as isize + total_delta).max(new_start as isize) as usize
        };
        self.apply_text_edit_with_cursor(new_text, (new_start, new_end));
    }

    /// Toggles line comments (`# ` / `// `) on the current line or selected lines (`Ctrl+/`).
    pub fn toggle_line_comment(&mut self) {
        let prefix = match self.language() {
            EditorLanguage::Python | EditorLanguage::Toml => "#",
            EditorLanguage::Glsl => "//",
            _ => "#",
        };
        let prefix_with_space = format!("{prefix} ");

        let (a, b) = self.selection_or_caret();
        let (start, end) = (a.min(b), a.max(b));
        let e_byte = char_to_byte_idx(&self.text, end);
        let (first_line, _) = index_to_line_col(&self.text, start);
        let effective_end = if end > start && self.text[..e_byte].ends_with('\n') {
            end - 1
        } else {
            end
        };
        let (last_line, _) = index_to_line_col(&self.text, effective_end);

        let lines: Vec<&str> = self.text.split('\n').collect();
        let all_commented = (first_line..=last_line).all(|ln| {
            let line = lines.get(ln - 1).copied().unwrap_or("");
            let trimmed = line.trim_start();
            trimmed.is_empty() || trimmed.starts_with(prefix)
        });

        let mut out_lines: Vec<String> = Vec::with_capacity(lines.len());
        let mut first_delta: isize = 0;
        let mut total_delta: isize = 0;

        for (idx, line) in lines.iter().enumerate() {
            let ln = idx + 1;
            if ln >= first_line && ln <= last_line {
                let indent_len = line.len() - line.trim_start().len();
                let indent = &line[..indent_len];
                let rest = &line[indent_len..];
                if all_commented {
                    if let Some(stripped) = rest.strip_prefix(&prefix_with_space) {
                        out_lines.push(format!("{indent}{stripped}"));
                        let d = -(prefix_with_space.chars().count() as isize);
                        if ln == first_line {
                            first_delta = d;
                        }
                        total_delta += d;
                    } else if let Some(stripped) = rest.strip_prefix(prefix) {
                        out_lines.push(format!("{indent}{stripped}"));
                        let d = -(prefix.chars().count() as isize);
                        if ln == first_line {
                            first_delta = d;
                        }
                        total_delta += d;
                    } else {
                        out_lines.push((*line).to_string());
                    }
                } else if rest.is_empty() {
                    out_lines.push((*line).to_string());
                } else {
                    out_lines.push(format!("{indent}{prefix_with_space}{rest}"));
                    let d = prefix_with_space.chars().count() as isize;
                    if ln == first_line {
                        first_delta = d;
                    }
                    total_delta += d;
                }
            } else {
                out_lines.push((*line).to_string());
            }
        }

        let new_text = out_lines.join("\n");
        let new_start = (start as isize + first_delta).max(0) as usize;
        let new_end = if start == end {
            new_start
        } else {
            (end as isize + total_delta).max(new_start as isize) as usize
        };
        self.apply_text_edit_with_cursor(new_text, (new_start, new_end));
    }

    /// Moves the current line (or selected lines) up or down (`Alt+Up` / `Alt+Down`).
    pub fn move_lines(&mut self, up: bool) {
        let (a, b) = self.selection_or_caret();
        let (start, end) = (a.min(b), a.max(b));
        let (first_line, first_col) = index_to_line_col(&self.text, start);
        let (last_line, last_col) = index_to_line_col(&self.text, end);

        let mut lines: Vec<String> = self.text.split('\n').map(|s| s.to_string()).collect();
        let total = lines.len();
        if up {
            if first_line <= 1 {
                return;
            }
            let swap_line = lines.remove(first_line - 2);
            lines.insert(last_line - 1, swap_line);
            let new_text = lines.join("\n");
            let new_start = line_col_to_char_idx(&new_text, first_line - 1, first_col);
            let new_end = line_col_to_char_idx(&new_text, last_line - 1, last_col);
            self.apply_text_edit_with_cursor(new_text, (new_start, new_end));
        } else {
            if last_line >= total {
                return;
            }
            let swap_line = lines.remove(last_line);
            lines.insert(first_line - 1, swap_line);
            let new_text = lines.join("\n");
            let new_start = line_col_to_char_idx(&new_text, first_line + 1, first_col);
            let new_end = line_col_to_char_idx(&new_text, last_line + 1, last_col);
            self.apply_text_edit_with_cursor(new_text, (new_start, new_end));
        }
    }

    /// Duplicates the current line (or selected text) (`Ctrl+D` / `Alt+Shift+Down`).
    pub fn duplicate_line_or_selection(&mut self) {
        let (a, b) = self.selection_or_caret();
        let (start, end) = (a.min(b), a.max(b));
        if start != end {
            let s_byte = char_to_byte_idx(&self.text, start);
            let e_byte = char_to_byte_idx(&self.text, end);
            let selected = self.text[s_byte..e_byte].to_string();
            let sel_chars = selected.chars().count();
            let mut new_text = self.text.clone();
            new_text.insert_str(e_byte, &selected);
            self.apply_text_edit_with_cursor(new_text, (end, end + sel_chars));
            return;
        }

        let (line_no, col) = index_to_line_col(&self.text, start);
        let mut lines: Vec<String> = self.text.split('\n').map(|s| s.to_string()).collect();
        if let Some(line_copy) = lines.get(line_no - 1).cloned() {
            lines.insert(line_no, line_copy);
            let new_text = lines.join("\n");
            let new_pos = line_col_to_char_idx(&new_text, line_no + 1, col);
            self.apply_text_edit_with_cursor(new_text, (new_pos, new_pos));
        }
    }

    /// Handles auto-closing brackets/quotes or wrapping selection, and overtyping closing chars.
    /// Returns `true` if the character was handled.
    pub fn handle_auto_close_char(&mut self, ch: char) -> bool {
        if !self.auto_close_brackets {
            return false;
        }
        let closing = match ch {
            '(' => Some(')'),
            '[' => Some(']'),
            '{' => Some('}'),
            '"' => Some('"'),
            '\'' => Some('\''),
            _ => None,
        };

        let (a, b) = self.selection_or_caret();
        let (start, end) = (a.min(b), a.max(b));
        let s_byte = char_to_byte_idx(&self.text, start);
        let e_byte = char_to_byte_idx(&self.text, end);

        // Overtype closing bracket/quote if cursor is right before it (and no selection)
        if start == end && matches!(ch, ')' | ']' | '}' | '"' | '\'') {
            if self.text[s_byte..].starts_with(ch) {
                let next_pos = start + 1;
                self.last_selection = Some((next_pos, next_pos));
                self.pending_cursor_range = Some((next_pos, next_pos));
                return true;
            }
        }

        let Some(close_ch) = closing else {
            return false;
        };

        if start != end {
            // Wrap selection with open + close
            let inner = self.text[s_byte..e_byte].to_string();
            let wrapped = format!("{ch}{inner}{close_ch}");
            let mut new_text = self.text.clone();
            new_text.replace_range(s_byte..e_byte, &wrapped);
            self.apply_text_edit_with_cursor(new_text, (start + 1, end + 1));
            return true;
        }

        // Only auto-close if next char is whitespace, EOF, or delimiter
        let next_char = self.text[s_byte..].chars().next();
        let can_close = match next_char {
            None => true,
            Some(nc) => nc.is_whitespace() || matches!(nc, ')' | ']' | '}' | ',' | ':' | ';'),
        };
        if !can_close {
            return false;
        }

        // For quotes, avoid auto-closing immediately after an alphanumeric identifier (e.g. `don't`)
        if matches!(ch, '"' | '\'') {
            if let Some(prev_ch) = self.text[..s_byte].chars().next_back() {
                if prev_ch.is_alphanumeric() && !matches!(prev_ch, 'f' | 'r' | 'b' | 'u' | 'F' | 'R' | 'B') {
                    return false;
                }
            }
        }

        let pair = format!("{ch}{close_ch}");
        let mut new_text = self.text.clone();
        new_text.insert_str(s_byte, &pair);
        self.apply_text_edit_with_cursor(new_text, (start + 1, start + 1));
        true
    }

    // -------------------------------------------------------------------------
    // Autocomplete
    // -------------------------------------------------------------------------

    pub fn update_autocomplete(&mut self, force: bool) {
        let (a, b) = self.selection_or_caret();
        if a != b {
            self.ac_open = false;
            return;
        }
        let caret_byte = char_to_byte_idx(&self.text, a);
        let prefix_start_byte = find_identifier_start(&self.text, caret_byte);
        let prefix = &self.text[prefix_start_byte..caret_byte];
        let prefix_start_char = self.text[..prefix_start_byte].chars().count();

        if !force && prefix.len() < 2 {
            self.ac_open = false;
            return;
        }

        let items = compute_completions(&self.text, self.language(), prefix);
        if items.is_empty() || (items.len() == 1 && items[0].label == prefix) {
            self.ac_open = false;
            return;
        }

        self.ac_items = items;
        self.ac_selected = self.ac_selected.min(self.ac_items.len().saturating_sub(1));
        self.ac_prefix_start = prefix_start_char;
        self.ac_open = true;
    }

    pub fn accept_autocomplete(&mut self) -> bool {
        if !self.ac_open {
            return false;
        }
        let Some(item) = self.ac_items.get(self.ac_selected).cloned() else {
            self.ac_open = false;
            return false;
        };
        let (caret, _) = self.selection_or_caret();
        let start = self.ac_prefix_start.min(caret);
        let s_byte = char_to_byte_idx(&self.text, start);
        let e_byte = char_to_byte_idx(&self.text, caret);
        let mut new_text = self.text.clone();
        new_text.replace_range(s_byte..e_byte, &item.label);
        let new_pos = start + item.label.chars().count();
        self.ac_open = false;
        self.apply_text_edit_with_cursor(new_text, (new_pos, new_pos));
        true
    }

    // -------------------------------------------------------------------------
    // Main UI
    // -------------------------------------------------------------------------

    pub fn ui(&mut self, ui: &mut Ui) -> Vec<CodeEditorAction> {
        let mut actions: Vec<CodeEditorAction> = Vec::new();
        let edit_id = ui.make_persistent_id(format!("code_edit_{}", self.path.display()));
        self.edit_widget_id = Some(edit_id);

        // Emit debounced LSP didChange after 250ms of typing pause
        if let Some(since) = self.lsp_dirty_since {
            if since.elapsed() >= Duration::from_millis(250) {
                self.lsp_dirty_since = None;
                actions.push(CodeEditorAction::LspDidChange {
                    path: self.path.clone(),
                    version: self.doc_version,
                    text: self.text.clone(),
                });
            } else {
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
        }

        let (ctrl, shift, alt) = ui.input(|i| {
            (
                i.modifiers.ctrl || i.modifiers.mac_cmd,
                i.modifiers.shift,
                i.modifiers.alt,
            )
        });

        // Global editor shortcuts
        if ctrl && !shift && ui.input(|i| i.key_pressed(Key::S)) {
            match self.save() {
                Ok(()) => actions.push(CodeEditorAction::Saved(self.path.clone())),
                Err(e) => self.status_msg = e,
            }
        }
        if self.is_python() && ui.input(|i| i.key_pressed(Key::F12)) {
            actions.push(CodeEditorAction::LspDefinition {
                path: self.path.clone(),
                line: self.cursor_line.saturating_sub(1) as u32,
                col: self.cursor_col.saturating_sub(1) as u32,
            });
        }
        if self.is_python() && ctrl && !shift && ui.input(|i| i.key_pressed(Key::K)) {
            actions.push(CodeEditorAction::LspHover {
                path: self.path.clone(),
                line: self.cursor_line.saturating_sub(1) as u32,
                col: self.cursor_col.saturating_sub(1) as u32,
            });
        }
        if ctrl && !shift && ui.input(|i| i.key_pressed(Key::F)) {
            self.find_open = true;
            self.focus_find_input = true;
            if let Some(sel) = self.selected_text() {
                if !sel.contains('\n') && sel.len() <= 80 {
                    self.find_query = sel;
                }
            }
            self.recompute_find_matches();
        }
        if ctrl && !shift && ui.input(|i| i.key_pressed(Key::H)) {
            self.find_open = true;
            self.replace_open = true;
            self.focus_find_input = true;
            if let Some(sel) = self.selected_text() {
                if !sel.contains('\n') && sel.len() <= 80 {
                    self.find_query = sel;
                }
            }
            self.recompute_find_matches();
        }
        if ctrl && !shift && ui.input(|i| i.key_pressed(Key::G)) {
            self.goto_open = true;
            self.goto_input = self.cursor_line.to_string();
            self.focus_goto_input = true;
        }
        // Font zoom (Ctrl+= / Ctrl+- / Ctrl+0)
        if ctrl && ui.input(|i| i.key_pressed(Key::Equals) || i.key_pressed(Key::Plus)) {
            self.font_size = (self.font_size + 1.0).min(MAX_FONT_SIZE);
        }
        if ctrl && ui.input(|i| i.key_pressed(Key::Minus)) {
            self.font_size = (self.font_size - 1.0).max(MIN_FONT_SIZE);
        }
        if ctrl && ui.input(|i| i.key_pressed(Key::Num0)) {
            self.font_size = DEFAULT_FONT_SIZE;
        }

        // Top editor sub-bar
        egui::Frame::none()
            .fill(theme::BG_ELEVATED)
            .inner_margin(egui::Margin::symmetric(10.0, 5.0))
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let filename = self
                        .path
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or("file");
                    ui.label(egui::RichText::new(filename).strong().color(theme::TEXT_PRIMARY));
                    if self.dirty {
                        theme::badge(ui, "Modified", theme::WARNING);
                    }
                    match self.language() {
                        EditorLanguage::Python => theme::badge(ui, "Python", theme::INFO),
                        EditorLanguage::Dui => theme::badge(ui, "DUI", theme::ACCENT_HOVER),
                        EditorLanguage::Dcss => theme::badge(ui, "DCSS", theme::INFO),
                        EditorLanguage::Glsl => {
                            theme::badge(ui, "GLSL", Color32::from_rgb(0xFB, 0x92, 0x3C))
                        }
                        EditorLanguage::Toml => theme::badge(ui, "TOML", theme::SUCCESS),
                        EditorLanguage::Json => theme::badge(ui, "JSON", theme::PURPLE),
                        EditorLanguage::Plain => {}
                    }
                    if !self.diagnostics.is_empty() {
                        theme::badge(
                            ui,
                            &format!("{} lint", self.diagnostics.len()),
                            theme::WARNING,
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Save").on_hover_text("Save (Ctrl+S)").clicked() {
                            match self.save() {
                                Ok(()) => actions.push(CodeEditorAction::Saved(self.path.clone())),
                                Err(e) => self.status_msg = e,
                            }
                        }
                        if self.is_python()
                            && ui.small_button("Lint").on_hover_text("Run ruff linter").clicked()
                        {
                            actions.push(CodeEditorAction::RequestLint(self.path.clone()));
                        }
                        if self.is_python() && self.lsp_server_name.is_some() {
                            if ui
                                .small_button("Def")
                                .on_hover_text("Go to Definition (F12)")
                                .clicked()
                            {
                                actions.push(CodeEditorAction::LspDefinition {
                                    path: self.path.clone(),
                                    line: self.cursor_line.saturating_sub(1) as u32,
                                    col: self.cursor_col.saturating_sub(1) as u32,
                                });
                            }
                            if ui
                                .small_button("Hover")
                                .on_hover_text("Show symbol docs (Ctrl+K)")
                                .clicked()
                            {
                                actions.push(CodeEditorAction::LspHover {
                                    path: self.path.clone(),
                                    line: self.cursor_line.saturating_sub(1) as u32,
                                    col: self.cursor_col.saturating_sub(1) as u32,
                                });
                            }
                        }
                        if ui
                            .selectable_label(self.find_open, "Find")
                            .on_hover_text("Find / Replace (Ctrl+F / Ctrl+H)")
                            .clicked()
                        {
                            self.find_open = !self.find_open;
                            if self.find_open {
                                self.focus_find_input = true;
                                self.recompute_find_matches();
                            }
                        }
                        if ui
                            .selectable_label(self.word_wrap, "Wrap")
                            .on_hover_text("Toggle word wrap")
                            .clicked()
                        {
                            self.word_wrap = !self.word_wrap;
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
            });

        // Optional Find & Replace bar
        if self.find_open {
            self.render_find_bar(ui);
        }

        // Optional Go to Line bar
        if self.goto_open {
            self.render_goto_bar(ui);
        }

        // Intercept smart editing keys BEFORE TextEdit processes them
        let edit_focused = ui.memory(|m| m.has_focus(edit_id));
        if edit_focused {
            self.intercept_editor_keys(ui, ctrl, shift, alt);
        }

        // Apply pending cursor range to TextEditState BEFORE showing TextEdit
        if let Some((a, b)) = self.pending_cursor_range.take() {
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), edit_id) {
                let range = CCursorRange::two(CCursor::new(a), CCursor::new(b));
                state.cursor.set_char_range(Some(range));
                state.store(ui.ctx(), edit_id);
            }
        }
        if self.request_edit_focus {
            self.request_edit_focus = false;
            ui.memory_mut(|m| m.request_focus(edit_id));
        }

        // Main scrollable code area with line-number gutter
        let lang = self.language();
        let line_count = self.text.split('\n').count().max(1);
        let highlight_line = self.highlight_line;
        let cursor_line = self.cursor_line;
        let font_size = self.font_size;
        let caret_char = self.selection_or_caret().0;
        let bracket_pair = find_matching_bracket(&self.text, caret_char);

        let diag_sig = self.diagnostics.len()
            ^ self.diagnostics.first().map(|d| d.line.wrapping_mul(31)).unwrap_or(0);
        let cache_key = HighlightCacheKey {
            text_rev: self.text_rev,
            highlight_line,
            cursor_line,
            bracket_pair,
            find_query: if self.find_open {
                self.find_query.clone()
            } else {
                String::new()
            },
            find_case_sensitive: self.find_case_sensitive,
            find_whole_word: self.find_whole_word,
            active_match_idx: if self.find_open {
                self.active_match_idx
            } else {
                None
            },
            font_size_tenths: (font_size * 10.0) as u32,
            diag_sig,
        };

        // Rebuild cached LayoutJob only when something visual actually changed
        let need_rebuild = self.cached_key.as_ref() != Some(&cache_key)
            || self
                .cached_job
                .as_ref()
                .map(|j| j.text.len() != self.text.len())
                .unwrap_or(true);

        if need_rebuild {
            let mut job = build_syntax_job(&self.text, lang, highlight_line, cursor_line, font_size);

            // Overlay matching brackets
            let mut overlays: Vec<(Range<usize>, Color32)> = Vec::new();
            if let Some((b1, b2)) = bracket_pair {
                let col = Color32::from_rgba_unmultiplied(0x63, 0x66, 0xF1, 0x55);
                let s1 = char_to_byte_idx(&self.text, b1);
                let e1 = char_to_byte_idx(&self.text, b1 + 1);
                let s2 = char_to_byte_idx(&self.text, b2);
                let e2 = char_to_byte_idx(&self.text, b2 + 1);
                overlays.push((s1..e1, col));
                overlays.push((s2..e2, col));
            }

            // Overlay find matches
            if self.find_open && !self.find_matches.is_empty() {
                for (idx, &(ms, me)) in self.find_matches.iter().enumerate() {
                    let s_byte = char_to_byte_idx(&self.text, ms);
                    let e_byte = char_to_byte_idx(&self.text, me);
                    let col = if self.active_match_idx == Some(idx) {
                        Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 0x70)
                    } else {
                        Color32::from_rgba_unmultiplied(0xF5, 0x9E, 0x0B, 0x30)
                    };
                    overlays.push((s_byte..e_byte, col));
                }
            }

            if !overlays.is_empty() {
                apply_bg_overlays(&mut job, &overlays);
            }

            // Underline diagnostic lines
            if !self.diagnostics.is_empty() {
                let diag_lines: Vec<usize> = self.diagnostics.iter().map(|d| d.line).collect();
                apply_diagnostic_underlines(&mut job, &diag_lines);
            }

            self.cached_key = Some(cache_key);
            self.cached_job = Some(job);
        }

        let cached_job_clone = self.cached_job.clone();
        let word_wrap = self.word_wrap;

        // Reserve space for diagnostics strip + status bar at bottom
        let bottom_reserve = if self.diagnostics.is_empty() {
            28.0
        } else {
            28.0 + (self.diagnostics.len().min(5) as f32 * 20.0) + 16.0
        };
        let avail_h = (ui.available_height() - bottom_reserve).max(120.0);

        let mut scroll = ScrollArea::both()
            .id_salt(format!("code_scroll_{}", self.path.display()))
            .auto_shrink([false, false])
            .max_height(avail_h);

        if let Some(target_line) = self.pending_scroll_to_line.take() {
            let line_h = font_size * 1.38;
            let target_y = ((target_line.saturating_sub(5)) as f32 * line_h).max(0.0);
            scroll = scroll.vertical_scroll_offset(target_y);
        }

        scroll.show(ui, |ui| {
            ui.horizontal_top(|ui| {
                // Line numbers gutter
                let digits = line_count.to_string().len().max(3);
                let gutter_width = (digits as f32 * (font_size * 0.65)) + 18.0;
                egui::Frame::none()
                    .fill(theme::BG_BASE)
                    .inner_margin(egui::Margin {
                        left: 6.0,
                        right: 8.0,
                        top: 4.0,
                        bottom: 4.0,
                    })
                    .show(ui, |ui| {
                        ui.set_min_width(gutter_width);
                        let mut gutter_job = LayoutJob::default();
                        let font = FontId::monospace(font_size);
                        for ln in 1..=line_count {
                            let has_diag = self.diagnostics.iter().any(|d| d.line == ln);
                            let color = if highlight_line == Some(ln) {
                                theme::ACCENT_HOVER
                            } else if has_diag {
                                theme::WARNING
                            } else if cursor_line == ln {
                                theme::TEXT_PRIMARY
                            } else {
                                theme::TEXT_MUTED
                            };
                            let marker = if has_diag { "!" } else { " " };
                            let line_str = if ln < line_count {
                                format!("{marker}{ln:>width$}\n", width = digits)
                            } else {
                                format!("{marker}{ln:>width$}", width = digits)
                            };
                            gutter_job.append(
                                &line_str,
                                0.0,
                                TextFormat {
                                    font_id: font.clone(),
                                    color,
                                    ..Default::default()
                                },
                            );
                        }
                        ui.add(egui::Label::new(gutter_job).selectable(false));
                    });

                // Syntax-highlighted TextEdit with cached LayoutJob
                let mut layouter = |ui: &egui::Ui, string: &str, wrap_width: f32| {
                    let mut job = if let Some(cached) = cached_job_clone.as_ref() {
                        if cached.text == string {
                            cached.clone()
                        } else {
                            build_syntax_job(string, lang, highlight_line, cursor_line, font_size)
                        }
                    } else {
                        build_syntax_job(string, lang, highlight_line, cursor_line, font_size)
                    };
                    job.wrap.max_width = if word_wrap { wrap_width } else { f32::INFINITY };
                    ui.fonts(|f| f.layout_job(job))
                };

                let output = egui::TextEdit::multiline(&mut self.text)
                    .id(edit_id)
                    .font(FontId::monospace(font_size))
                    .code_editor()
                    .desired_rows(32)
                    .desired_width(f32::INFINITY)
                    .lock_focus(true)
                    .frame(false)
                    .layouter(&mut layouter)
                    .show(ui);

                if output.response.changed() {
                    if self.text != self.last_snapshot {
                        let prev = std::mem::replace(&mut self.last_snapshot, self.text.clone());
                        self.push_undo_snapshot(prev);
                    }
                    self.highlight_line = None;
                    self.mark_text_mutated();
                    if let Some(cursor) = output.cursor_range {
                        let a = cursor.primary.ccursor.index;
                        let b = cursor.secondary.ccursor.index;
                        self.last_selection = Some((a, b));
                    }
                    self.update_autocomplete(false);
                }

                if let Some(cursor) = output.cursor_range {
                    let a = cursor.primary.ccursor.index;
                    let b = cursor.secondary.ccursor.index;
                    self.last_selection = Some((a, b));
                    let (l, c) = index_to_line_col(&self.text, a);
                    self.cursor_line = l;
                    self.cursor_col = c;

                    let caret_rect = output.galley.pos_from_cursor(&cursor.primary);
                    self.ac_caret_pos = Some(
                        output.galley_pos
                            + caret_rect.left_bottom().to_vec2()
                            + egui::vec2(0.0, 4.0),
                    );
                }

                if output.response.clicked() {
                    self.ac_open = false;
                    self.lsp_hover_text = None;
                }
            });
        });

        // Floating Autocomplete Popup
        if self.ac_open && !self.ac_items.is_empty() {
            self.render_autocomplete_popup(ui);
        }

        // Floating LSP Hover Card
        if self.lsp_hover_text.is_some() {
            self.render_hover_popup(ui);
        }

        // Optional diagnostics strip at bottom of editor (clickable to jump to line:col)
        if !self.diagnostics.is_empty() {
            let mut jump_target: Option<(usize, usize)> = None;
            egui::Frame::none()
                .fill(theme::BG_BASE)
                .stroke(Stroke::new(1.0_f32, theme::BORDER))
                .inner_margin(egui::Margin::symmetric(10.0, 5.0))
                .show(ui, |ui| {
                    for diag in self.diagnostics.iter().take(5) {
                        ui.horizontal(|ui| {
                            let loc = format!("L{}:{} [{}]", diag.line, diag.col, diag.code);
                            if ui
                                .add(
                                    egui::Label::new(
                                        egui::RichText::new(loc)
                                            .color(theme::WARNING)
                                            .monospace()
                                            .size(11.5),
                                    )
                                    .sense(egui::Sense::click()),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                jump_target = Some((diag.line, diag.col));
                            }
                            ui.label(
                                egui::RichText::new(&diag.message)
                                    .color(theme::TEXT_SECONDARY)
                                    .size(11.5),
                            );
                        });
                    }
                });
            if let Some((line, col)) = jump_target {
                self.jump_to_line_col(line, col);
            }
        }

        // Compact bottom status bar (VS Code style)
        egui::Frame::none()
            .fill(theme::BG_ELEVATED)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .inner_margin(egui::Margin::symmetric(10.0, 3.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "Ln {}, Col {}",
                            self.cursor_line, self.cursor_col
                        ))
                        .color(theme::TEXT_SECONDARY)
                        .monospace()
                        .size(11.0),
                    );
                    if let Some((a, b)) = self.last_selection {
                        let sel_len = a.abs_diff(b);
                        if sel_len > 0 {
                            ui.label(
                                egui::RichText::new(format!("({sel_len} selected)"))
                                    .color(theme::ACCENT_HOVER)
                                    .size(11.0),
                            );
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            egui::RichText::new(format!("{:.0}px", self.font_size))
                                .color(theme::TEXT_MUTED)
                                .size(11.0),
                        )
                        .on_hover_text("Zoom: Ctrl++ / Ctrl+- / Ctrl+0");
                        ui.separator();
                        ui.label(
                            egui::RichText::new(format!("Spaces: {INDENT_WIDTH}"))
                                .color(theme::TEXT_MUTED)
                                .size(11.0),
                        );
                        ui.separator();
                        ui.label(
                            egui::RichText::new("UTF-8")
                                .color(theme::TEXT_MUTED)
                                .size(11.0),
                        );
                        if ui
                            .selectable_label(self.auto_close_brackets, "() Auto")
                            .on_hover_text("Toggle auto-closing brackets & quotes")
                            .clicked()
                        {
                            self.auto_close_brackets = !self.auto_close_brackets;
                        }
                        if let Some(lsp_name) = &self.lsp_server_name {
                            ui.separator();
                            ui.label(
                                egui::RichText::new(format!("LSP: {lsp_name}"))
                                    .color(theme::SUCCESS)
                                    .size(11.0),
                            )
                            .on_hover_text("Language Server active (F12: Definition, Ctrl+K: Hover, Ctrl+Space: Complete)");
                        }
                    });
                });
            });

        actions.extend(self.pending_lsp_actions.drain(..));
        actions
    }

    fn intercept_editor_keys(&mut self, ui: &mut Ui, ctrl: bool, shift: bool, alt: bool) {
        // Autocomplete navigation when popup is open
        if self.ac_open {
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
                self.ac_open = false;
                return;
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                if !self.ac_items.is_empty() {
                    self.ac_selected = (self.ac_selected + 1) % self.ac_items.len();
                }
                return;
            }
            if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
                if !self.ac_items.is_empty() {
                    self.ac_selected = if self.ac_selected == 0 {
                        self.ac_items.len() - 1
                    } else {
                        self.ac_selected - 1
                    };
                }
                return;
            }
            if ui.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Tab)
                    || i.consume_key(Modifiers::NONE, Key::Enter)
            }) {
                self.accept_autocomplete();
                return;
            }
        }

        // Ctrl+Space -> trigger autocomplete manually (local + LSP)
        if ctrl && !shift && !alt && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Space))
        {
            self.update_autocomplete(true);
            if self.is_python() && self.lsp_server_name.is_some() {
                self.pending_lsp_actions.push(CodeEditorAction::LspCompletion {
                    path: self.path.clone(),
                    line: self.cursor_line.saturating_sub(1) as u32,
                    col: self.cursor_col.saturating_sub(1) as u32,
                });
            }
            return;
        }

        // Escape closes Find / GoTo / Hover popups when autocomplete isn't open
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            if self.find_open || self.goto_open || self.lsp_hover_text.is_some() {
                self.find_open = false;
                self.replace_open = false;
                self.goto_open = false;
                self.lsp_hover_text = None;
            }
        }

        // Ctrl+/ -> Toggle line comment
        if ctrl && !alt && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Slash)) {
            self.toggle_line_comment();
            return;
        }

        // Ctrl+D -> Duplicate line or selection
        if ctrl && !shift && !alt && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::D)) {
            self.duplicate_line_or_selection();
            return;
        }

        // Alt+Up / Alt+Down -> Move line(s)
        if alt && !ctrl && !shift && ui.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowUp)) {
            self.move_lines(true);
            return;
        }
        if alt && !ctrl && !shift && ui.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowDown))
        {
            self.move_lines(false);
            return;
        }

        // Alt+Shift+Down -> Duplicate line (VS Code shortcut)
        if alt
            && shift
            && !ctrl
            && ui.input_mut(|i| i.consume_key(Modifiers::ALT | Modifiers::SHIFT, Key::ArrowDown))
        {
            self.duplicate_line_or_selection();
            return;
        }

        // Tab / Shift+Tab -> Indent / Outdent
        if !ctrl && !alt {
            if shift && ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::Tab)) {
                self.indent_or_outdent(true);
                return;
            }
            if !shift && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Tab)) {
                self.indent_or_outdent(false);
                return;
            }
        }

        // Enter -> Smart auto-indent
        if !ctrl && !alt && !shift && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            self.handle_smart_enter();
            return;
        }

        // Auto-close brackets & quotes
        if self.auto_close_brackets && !ctrl && !alt {
            let mut single_char: Option<char> = None;
            ui.input(|i| {
                for ev in &i.events {
                    if let egui::Event::Text(t) = ev {
                        let mut chars = t.chars();
                        if let (Some(c), None) = (chars.next(), chars.next()) {
                            if matches!(c, '(' | '[' | '{' | ')' | ']' | '}' | '"' | '\'') {
                                single_char = Some(c);
                            }
                        }
                    }
                }
            });
            if let Some(ch) = single_char {
                if self.handle_auto_close_char(ch) {
                    ui.input_mut(|i| {
                        i.events.retain(|ev| {
                            !matches!(ev, egui::Event::Text(t) if t.len() == ch.len_utf8() && t.starts_with(ch))
                        });
                    });
                }
            }
        }
    }

    fn render_find_bar(&mut self, ui: &mut Ui) {
        egui::Frame::none()
            .fill(theme::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .inner_margin(egui::Margin::symmetric(10.0, 5.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let toggle_lbl = if self.replace_open { "v" } else { ">" };
                    if ui
                        .small_button(toggle_lbl)
                        .on_hover_text("Toggle Replace")
                        .clicked()
                    {
                        self.replace_open = !self.replace_open;
                    }

                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.find_query)
                            .desired_width(210.0)
                            .hint_text("Find..."),
                    );
                    if self.focus_find_input {
                        resp.request_focus();
                        self.focus_find_input = false;
                    }
                    if resp.changed() {
                        self.recompute_find_matches();
                    }
                    if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        let rev = ui.input(|i| i.modifiers.shift);
                        self.find_next(rev);
                    }
                    if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.find_open = false;
                        self.replace_open = false;
                        self.request_edit_focus = true;
                    }

                    if ui
                        .selectable_label(self.find_case_sensitive, "Aa")
                        .on_hover_text("Match Case")
                        .clicked()
                    {
                        self.find_case_sensitive = !self.find_case_sensitive;
                        self.recompute_find_matches();
                    }
                    if ui
                        .selectable_label(self.find_whole_word, "W")
                        .on_hover_text("Match Whole Word")
                        .clicked()
                    {
                        self.find_whole_word = !self.find_whole_word;
                        self.recompute_find_matches();
                    }

                    let match_text = if self.find_query.is_empty() {
                        String::new()
                    } else if self.find_matches.is_empty() {
                        "No results".to_string()
                    } else {
                        let cur = self.active_match_idx.map(|i| i + 1).unwrap_or(0);
                        format!("{cur} / {}", self.find_matches.len())
                    };
                    if !match_text.is_empty() {
                        ui.label(
                            egui::RichText::new(match_text)
                                .color(if self.find_matches.is_empty() {
                                    theme::WARNING
                                } else {
                                    theme::TEXT_SECONDARY
                                })
                                .size(11.5),
                        );
                    }

                    if ui.small_button("Prev").clicked() {
                        self.find_next(true);
                    }
                    if ui.small_button("Next").clicked() {
                        self.find_next(false);
                    }
                    if ui.small_button("x").clicked() {
                        self.find_open = false;
                        self.replace_open = false;
                        self.request_edit_focus = true;
                    }
                });

                if self.replace_open {
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.add_space(24.0);
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut self.replace_query)
                                .desired_width(210.0)
                                .hint_text("Replace with..."),
                        );
                        if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            self.replace_current();
                        }
                        if ui.small_button("Replace").clicked() {
                            self.replace_current();
                        }
                        if ui.small_button("Replace All").clicked() {
                            self.replace_all();
                        }
                    });
                }
            });
    }

    fn render_goto_bar(&mut self, ui: &mut Ui) {
        egui::Frame::none()
            .fill(theme::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .inner_margin(egui::Margin::symmetric(10.0, 5.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Go to Line:")
                            .color(theme::TEXT_SECONDARY)
                            .size(12.0),
                    );
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut self.goto_input)
                            .desired_width(90.0)
                            .hint_text("line[:col]"),
                    );
                    if self.focus_goto_input {
                        resp.request_focus();
                        self.focus_goto_input = false;
                    }
                    let enter = resp.has_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if enter || ui.small_button("Go").clicked() {
                        let parts: Vec<&str> = self.goto_input.trim().split(':').collect();
                        if let Some(line) = parts.first().and_then(|s| s.parse::<usize>().ok()) {
                            let col = parts
                                .get(1)
                                .and_then(|s| s.parse::<usize>().ok())
                                .unwrap_or(1);
                            self.jump_to_line_col(line, col);
                            self.goto_open = false;
                        }
                    }
                    if resp.has_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.goto_open = false;
                        self.request_edit_focus = true;
                    }
                    if ui.small_button("x").clicked() {
                        self.goto_open = false;
                        self.request_edit_focus = true;
                    }
                });
            });
    }

    fn render_autocomplete_popup(&mut self, ui: &mut Ui) {
        let Some(pos) = self.ac_caret_pos else {
            return;
        };
        let mut clicked_idx: Option<usize> = None;

        egui::Area::new(ui.make_persistent_id(format!("ac_popup_{}", self.path.display())))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::none()
                    .fill(theme::BG_ELEVATED)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_STRONG))
                    .rounding(egui::Rounding::same(6.0))
                    .inner_margin(egui::Margin::same(4.0))
                    .show(ui, |ui| {
                        ui.set_min_width(240.0);
                        ui.set_max_width(360.0);
                        for (idx, item) in self.ac_items.iter().take(8).enumerate() {
                            let selected = idx == self.ac_selected;
                            let bg = if selected {
                                theme::BG_ACTIVE
                            } else {
                                Color32::TRANSPARENT
                            };
                            let kind_color = match item.kind {
                                "class" => theme::SYN_DECORATOR,
                                "fn" => theme::SYN_FUNC,
                                "kw" => theme::SYN_KEYWORD,
                                "const" => theme::SYN_NUMBER,
                                "var" => theme::SYN_BUILTIN,
                                _ => theme::SYN_DIVYR,
                            };
                            let resp = egui::Frame::none()
                                .fill(bg)
                                .rounding(egui::Rounding::same(4.0))
                                .inner_margin(egui::Margin::symmetric(6.0, 3.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(format!("{:<5}", item.kind))
                                                .color(kind_color)
                                                .monospace()
                                                .size(10.5),
                                        );
                                        ui.label(
                                            egui::RichText::new(&item.label)
                                                .color(theme::TEXT_PRIMARY)
                                                .monospace()
                                                .strong()
                                                .size(12.0),
                                        );
                                        if !item.detail.is_empty() {
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    ui.label(
                                                        egui::RichText::new(&item.detail)
                                                            .color(theme::TEXT_MUTED)
                                                            .size(10.5),
                                                    );
                                                },
                                            );
                                        }
                                    });
                                })
                                .response
                                .interact(egui::Sense::click());
                            if resp.clicked() {
                                clicked_idx = Some(idx);
                            }
                        }
                    });
            });

        if let Some(idx) = clicked_idx {
            self.ac_selected = idx;
            self.accept_autocomplete();
            self.request_edit_focus = true;
        }
    }

    fn render_hover_popup(&mut self, ui: &mut Ui) {
        let Some(text) = self.lsp_hover_text.clone() else {
            return;
        };
        let pos = self
            .lsp_hover_pos
            .or(self.ac_caret_pos)
            .unwrap_or_else(|| ui.min_rect().left_top() + egui::vec2(48.0, 48.0));
        let mut close = false;

        egui::Area::new(ui.make_persistent_id(format!("lsp_hover_{}", self.path.display())))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::none()
                    .fill(theme::BG_ELEVATED)
                    .stroke(Stroke::new(1.0_f32, theme::ACCENT))
                    .rounding(egui::Rounding::same(6.0))
                    .inner_margin(egui::Margin::same(8.0))
                    .show(ui, |ui| {
                        ui.set_max_width(440.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Symbol Info")
                                    .color(theme::ACCENT_HOVER)
                                    .strong()
                                    .size(11.0),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("x").clicked() {
                                        close = true;
                                    }
                                },
                            );
                        });
                        ui.separator();
                        ScrollArea::vertical().max_height(200.0).show(ui, |ui| {
                            ui.label(
                                egui::RichText::new(&text)
                                    .color(theme::TEXT_PRIMARY)
                                    .monospace()
                                    .size(11.5),
                            );
                        });
                    });
            });

        if close {
            self.lsp_hover_text = None;
            self.request_edit_focus = true;
        }
    }
}

#[derive(Debug, Clone)]
pub enum CodeEditorAction {
    Saved(PathBuf),
    RequestLint(PathBuf),
    LspDidChange {
        path: PathBuf,
        version: i32,
        text: String,
    },
    LspCompletion {
        path: PathBuf,
        line: u32,
        col: u32,
    },
    LspHover {
        path: PathBuf,
        line: u32,
        col: u32,
    },
    LspDefinition {
        path: PathBuf,
        line: u32,
        col: u32,
    },
}

// -----------------------------------------------------------------------------
// Search, Bracket Matching, Autocomplete & Index Helpers
// -----------------------------------------------------------------------------

fn find_all_matches(
    text: &str,
    query: &str,
    case_sensitive: bool,
    whole_word: bool,
) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let text_chars: Vec<char> = text.chars().collect();
    let query_chars: Vec<char> = if case_sensitive {
        query.chars().collect()
    } else {
        query.to_lowercase().chars().collect()
    };
    if query_chars.is_empty() || query_chars.len() > text_chars.len() {
        return Vec::new();
    }

    let cmp_chars: Vec<char> = if case_sensitive {
        text_chars.clone()
    } else {
        text_chars
            .iter()
            .map(|c| c.to_lowercase().next().unwrap_or(*c))
            .collect()
    };

    let mut matches = Vec::new();
    let qlen = query_chars.len();
    let mut i = 0;
    while i + qlen <= cmp_chars.len() {
        if cmp_chars[i..i + qlen] == query_chars[..] {
            let ok = if whole_word {
                let left_ok = i == 0 || !is_ident_char(text_chars[i - 1]);
                let right_ok =
                    i + qlen >= text_chars.len() || !is_ident_char(text_chars[i + qlen]);
                left_ok && right_ok
            } else {
                true
            };
            if ok {
                matches.push((i, i + qlen));
                i += qlen;
                continue;
            }
        }
        i += 1;
    }
    matches
}

fn is_ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn find_identifier_start(text: &str, caret_byte: usize) -> usize {
    let prefix = &text[..caret_byte.min(text.len())];
    let mut start = prefix.len();
    for (idx, ch) in prefix.char_indices().rev() {
        if is_ident_char(ch) || ch == '-' {
            start = idx;
        } else {
            break;
        }
    }
    start
}

/// Finds the matching bracket `(pos_a, pos_b)` in char indices for a bracket at or right before `caret`.
pub fn find_matching_bracket(text: &str, caret: usize) -> Option<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let check_indices = [
        if caret < chars.len() { Some(caret) } else { None },
        if caret > 0 && caret - 1 < chars.len() {
            Some(caret - 1)
        } else {
            None
        },
    ];

    for idx_opt in check_indices {
        let Some(pos) = idx_opt else { continue };
        let ch = chars[pos];
        let (target, forward) = match ch {
            '(' => (')', true),
            '[' => (']', true),
            '{' => ('}', true),
            ')' => ('(', false),
            ']' => ('[', false),
            '}' => ('{', false),
            _ => continue,
        };
        let mut depth = 0usize;
        if forward {
            for (i, &c) in chars.iter().enumerate().skip(pos) {
                if c == ch {
                    depth += 1;
                } else if c == target {
                    depth -= 1;
                    if depth == 0 {
                        return Some((pos, i));
                    }
                }
            }
        } else {
            for i in (0..=pos).rev() {
                let c = chars[i];
                if c == ch {
                    depth += 1;
                } else if c == target {
                    depth -= 1;
                    if depth == 0 {
                        return Some((i, pos));
                    }
                }
            }
        }
    }
    None
}

/// Extracts `def`, `class`, and variable symbols from a Python document for autocomplete.
pub fn extract_python_symbols(code: &str) -> Vec<(String, &'static str)> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for line in code.lines() {
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix("def ") {
            let name: String = rest.chars().take_while(|c| is_ident_char(*c)).collect();
            if !name.is_empty() && seen.insert(name.clone()) {
                out.push((name, "fn"));
            }
        } else if let Some(rest) = trimmed.strip_prefix("class ") {
            let name: String = rest.chars().take_while(|c| is_ident_char(*c)).collect();
            if !name.is_empty() && seen.insert(name.clone()) {
                out.push((name, "class"));
            }
        } else if let Some((lhs, _)) = trimmed.split_once('=') {
            let lhs = lhs.trim();
            if !lhs.is_empty()
                && !lhs.contains(' ')
                && !lhs.ends_with('!')
                && !lhs.ends_with('<')
                && !lhs.ends_with('>')
            {
                let ident = lhs.strip_prefix("self.").unwrap_or(lhs);
                if !ident.is_empty()
                    && ident.chars().all(is_ident_char)
                    && !ident.chars().next().unwrap().is_ascii_digit()
                    && seen.insert(ident.to_string())
                {
                    out.push((ident.to_string(), "var"));
                }
            }
        }
    }
    out
}

fn compute_completions(text: &str, lang: EditorLanguage, prefix: &str) -> Vec<CompletionItem> {
    let lower_prefix = prefix.to_ascii_lowercase();
    let mut candidates: Vec<CompletionItem> = Vec::new();
    let mut seen = HashSet::new();

    let mut push_unique = |label: &str, kind: &'static str, detail: &str| {
        if seen.insert(label.to_string()) {
            candidates.push(CompletionItem {
                label: label.to_string(),
                kind,
                detail: detail.to_string(),
            });
        }
    };

    match lang {
        EditorLanguage::Python => {
            for (sym, kind) in extract_python_symbols(text) {
                push_unique(&sym, kind, "local");
            }
            for &(label, kind, detail) in DIVYR_COMPLETIONS {
                push_unique(label, kind, detail);
            }
            for &sym in DIVYR_API {
                push_unique(sym, "api", "divyr");
            }
            for &kw in PY_KEYWORDS {
                push_unique(kw, "kw", "keyword");
            }
            for &bi in PY_BUILTINS {
                push_unique(bi, "fn", "builtin");
            }
        }
        EditorLanguage::Glsl => {
            for &ty in GLSL_TYPES {
                push_unique(ty, "class", "GLSL type");
            }
            for &bi in GLSL_BUILTINS {
                push_unique(bi, "fn", "GLSL builtin");
            }
            for &kw in GLSL_KEYWORDS {
                push_unique(kw, "kw", "GLSL keyword");
            }
        }
        EditorLanguage::Dui => {
            for &tag in DUI_TAGS {
                push_unique(tag, "class", "DUI tag");
            }
            for &attr in DUI_ATTRS {
                push_unique(attr, "var", "DUI attr");
            }
        }
        EditorLanguage::Dcss => {
            for &prop in DCSS_PROPS {
                push_unique(prop, "var", "DCSS prop");
            }
        }
        _ => {}
    }

    let mut scored: Vec<(u8, CompletionItem)> = candidates
        .into_iter()
        .filter_map(|item| {
            if lower_prefix.is_empty() {
                return Some((1, item));
            }
            let lower = item.label.to_ascii_lowercase();
            if lower.starts_with(&lower_prefix) {
                Some((0, item))
            } else if lower.contains(&lower_prefix) {
                Some((1, item))
            } else {
                None
            }
        })
        .collect();

    scored.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.label.cmp(&b.1.label)));
    scored.into_iter().take(12).map(|(_, it)| it).collect()
}

fn index_to_line_col(text: &str, char_idx: usize) -> (usize, usize) {
    let mut line = 1usize;
    let mut col = 1usize;
    for (i, ch) in text.chars().enumerate() {
        if i >= char_idx {
            break;
        }
        if ch == '\n' {
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    (line, col)
}

fn line_col_to_char_idx(text: &str, target_line: usize, target_col: usize) -> usize {
    let mut line = 1usize;
    let mut col = 1usize;
    for (i, ch) in text.chars().enumerate() {
        if line == target_line && col >= target_col {
            return i;
        }
        if ch == '\n' {
            if line == target_line {
                return i;
            }
            line += 1;
            col = 1;
        } else {
            col += 1;
        }
    }
    text.chars().count()
}

fn char_to_byte_idx(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map(|(b, _)| b)
        .unwrap_or(text.len())
}

// -----------------------------------------------------------------------------
// LayoutJob Post-Processing (Overlays & Diagnostic Underlines)
// -----------------------------------------------------------------------------

fn apply_bg_overlays(job: &mut LayoutJob, overlays: &[(Range<usize>, Color32)]) {
    if overlays.is_empty() || job.sections.is_empty() {
        return;
    }
    for (ov_range, ov_color) in overlays {
        if ov_range.start >= ov_range.end {
            continue;
        }
        let mut next_sections: Vec<LayoutSection> = Vec::with_capacity(job.sections.len() + 2);
        for sec in job.sections.drain(..) {
            let r = &sec.byte_range;
            if r.end <= ov_range.start || r.start >= ov_range.end {
                next_sections.push(sec);
                continue;
            }
            if r.start < ov_range.start {
                next_sections.push(LayoutSection {
                    leading_space: sec.leading_space,
                    byte_range: r.start..ov_range.start,
                    format: sec.format.clone(),
                });
            }
            let mid_start = r.start.max(ov_range.start);
            let mid_end = r.end.min(ov_range.end);
            let mut mid_fmt = sec.format.clone();
            mid_fmt.background = *ov_color;
            next_sections.push(LayoutSection {
                leading_space: 0.0,
                byte_range: mid_start..mid_end,
                format: mid_fmt,
            });
            if r.end > ov_range.end {
                next_sections.push(LayoutSection {
                    leading_space: 0.0,
                    byte_range: ov_range.end..r.end,
                    format: sec.format,
                });
            }
        }
        job.sections = next_sections;
    }
}

fn apply_diagnostic_underlines(job: &mut LayoutJob, diag_lines: &[usize]) {
    if diag_lines.is_empty() {
        return;
    }
    let diag_set: HashSet<usize> = diag_lines.iter().copied().collect();
    let mut line_ranges: Vec<Range<usize>> = Vec::new();
    let mut offset = 0usize;
    for (idx, line) in job.text.split('\n').enumerate() {
        let ln = idx + 1;
        let line_len = line.len();
        if diag_set.contains(&ln) {
            let trimmed_start = line.len() - line.trim_start().len();
            let trimmed_end = line.trim_end().len();
            if trimmed_start < trimmed_end {
                line_ranges.push((offset + trimmed_start)..(offset + trimmed_end));
            }
        }
        offset += line_len + 1;
    }
    if line_ranges.is_empty() {
        return;
    }
    for range in line_ranges {
        for sec in &mut job.sections {
            if sec.byte_range.start < range.end && sec.byte_range.end > range.start {
                sec.format.underline = Stroke::new(1.5_f32, theme::WARNING);
            }
        }
    }
}

// -----------------------------------------------------------------------------
// Syntax Highlighters
// -----------------------------------------------------------------------------

fn line_bg(line_no: usize, highlight_line: Option<usize>, cursor_line: usize) -> Color32 {
    if highlight_line == Some(line_no) {
        Color32::from_rgba_unmultiplied(0x63, 0x66, 0xF1, 0x35)
    } else if cursor_line == line_no {
        Color32::from_rgba_unmultiplied(0x24, 0x2C, 0x3D, 0x55)
    } else {
        Color32::TRANSPARENT
    }
}

fn build_syntax_job(
    code: &str,
    lang: EditorLanguage,
    highlight_line: Option<usize>,
    cursor_line: usize,
    font_size: f32,
) -> LayoutJob {
    match lang {
        EditorLanguage::Python => {
            highlight_python_opts(code, highlight_line, cursor_line, font_size)
        }
        EditorLanguage::Dui => highlight_dui_opts(code, highlight_line, cursor_line, font_size),
        EditorLanguage::Dcss => highlight_dcss_opts(code, highlight_line, cursor_line, font_size),
        EditorLanguage::Glsl => highlight_glsl_opts(code, highlight_line, cursor_line, font_size),
        EditorLanguage::Toml => highlight_toml_opts(code, highlight_line, cursor_line, font_size),
        EditorLanguage::Json => highlight_json_opts(code, highlight_line, cursor_line, font_size),
        EditorLanguage::Plain => plain_monospace_opts(code, highlight_line, cursor_line, font_size),
    }
}

fn plain_monospace_opts(
    text: &str,
    highlight_line: Option<usize>,
    cursor_line: usize,
    font_size: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(font_size);
    let total_lines = text.split('\n').count();
    for (idx, line) in text.split('\n').enumerate() {
        let bg = line_bg(idx + 1, highlight_line, cursor_line);
        append_fmt(&mut job, line, &font, theme::TEXT_PRIMARY, bg);
        if idx + 1 < total_lines {
            append_fmt(&mut job, "\n", &font, theme::TEXT_PRIMARY, bg);
        }
    }
    job
}

#[allow(dead_code)]
pub fn highlight_python(code: &str, highlight_line: Option<usize>) -> LayoutJob {
    highlight_python_opts(code, highlight_line, 0, DEFAULT_FONT_SIZE)
}

fn highlight_python_opts(
    code: &str,
    highlight_line: Option<usize>,
    cursor_line: usize,
    font_size: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(font_size);

    let mut triple_quote: Option<&'static str> = None;
    let total_lines = code.split('\n').count();

    for (line_idx, line) in code.split('\n').enumerate() {
        let line_no = line_idx + 1;
        let bg = line_bg(line_no, highlight_line, cursor_line);

        let bytes = line.as_bytes();
        let mut i = 0;
        let len = bytes.len();
        let mut prev_keyword_def_or_class = false;

        while i < len {
            // Inside multi-line triple-quoted string
            if let Some(delim) = triple_quote {
                if let Some(end_rel) = line[i..].find(delim) {
                    let end = i + end_rel + 3;
                    append_fmt(&mut job, &line[i..end], &font, theme::SYN_STRING, bg);
                    i = end;
                    triple_quote = None;
                } else {
                    append_fmt(&mut job, &line[i..], &font, theme::SYN_STRING, bg);
                    i = len;
                }
                continue;
            }

            let b = bytes[i];

            // Comment
            if b == b'#' {
                append_fmt(&mut job, &line[i..], &font, theme::SYN_COMMENT, bg);
                break;
            }

            // Decorator
            if b == b'@' && line[..i].trim().is_empty() {
                let start = i;
                i += 1;
                while i < len
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
                {
                    i += 1;
                }
                append_fmt(&mut job, &line[start..i], &font, theme::SYN_DECORATOR, bg);
                continue;
            }

            // Optional string prefix (f, r, b, u, fr, rf, rb, br) followed by quote
            if matches!(b, b'f' | b'r' | b'b' | b'u' | b'F' | b'R' | b'B' | b'U') {
                let mut q_idx = i + 1;
                if q_idx < len
                    && matches!(
                        bytes[q_idx],
                        b'f' | b'r' | b'b' | b'u' | b'F' | b'R' | b'B' | b'U'
                    )
                {
                    q_idx += 1;
                }
                if q_idx < len && (bytes[q_idx] == b'"' || bytes[q_idx] == b'\'') {
                    append_fmt(&mut job, &line[i..q_idx], &font, theme::SYN_STRING, bg);
                    i = q_idx;
                    continue;
                }
            }

            // Triple-quoted strings (`"""` or `'''`)
            if line[i..].starts_with("\"\"\"") || line[i..].starts_with("'''") {
                let delim = if line[i..].starts_with("\"\"\"") {
                    "\"\"\""
                } else {
                    "'''"
                };
                if let Some(end_rel) = line[i + 3..].find(delim) {
                    let end = i + 3 + end_rel + 3;
                    append_fmt(&mut job, &line[i..end], &font, theme::SYN_STRING, bg);
                    i = end;
                } else {
                    append_fmt(&mut job, &line[i..], &font, theme::SYN_STRING, bg);
                    i = len;
                    triple_quote = Some(delim);
                }
                continue;
            }

            // Single/double quoted string literal
            if b == b'"' || b == b'\'' {
                let quote = b;
                let start = i;
                i += 1;
                while i < len {
                    if bytes[i] == b'\\' && i + 1 < len {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == quote {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                append_fmt(&mut job, &line[start..i], &font, theme::SYN_STRING, bg);
                continue;
            }

            // Numbers
            if b.is_ascii_digit() {
                let start = i;
                i += 1;
                while i < len
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
                {
                    i += 1;
                }
                append_fmt(&mut job, &line[start..i], &font, theme::SYN_NUMBER, bg);
                continue;
            }

            // Identifiers / Keywords / Builtins / Divyr API / def & class names
            if b.is_ascii_alphabetic() || b == b'_' {
                let start = i;
                i += 1;
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let word = &line[start..i];
                let color = if prev_keyword_def_or_class {
                    prev_keyword_def_or_class = false;
                    theme::SYN_FUNC
                } else if PY_KEYWORDS.contains(&word) {
                    if word == "def" || word == "class" {
                        prev_keyword_def_or_class = true;
                    }
                    theme::SYN_KEYWORD
                } else if DIVYR_API.contains(&word) {
                    theme::SYN_DIVYR
                } else if PY_BUILTINS.contains(&word) {
                    theme::SYN_BUILTIN
                } else if i < len && bytes[i] == b'(' {
                    theme::SYN_FUNC
                } else {
                    theme::TEXT_PRIMARY
                };
                append_fmt(&mut job, word, &font, color, bg);
                continue;
            }

            // Whitespace doesn't clear `prev_keyword_def_or_class`
            if !b.is_ascii_whitespace() {
                prev_keyword_def_or_class = false;
            }

            let ch = line[i..].chars().next().unwrap();
            let next_i = i + ch.len_utf8();
            append_fmt(&mut job, &line[i..next_i], &font, theme::TEXT_PRIMARY, bg);
            i = next_i;
        }

        if line_idx + 1 < total_lines {
            append_fmt(&mut job, "\n", &font, theme::TEXT_PRIMARY, bg);
        }
    }

    job
}

/// Hand-rolled syntax highlighter for `.dui` XML markup (tags, attributes, strings, comments, `{{ expr }}`).
pub fn highlight_dui(code: &str, highlight_line: Option<usize>) -> LayoutJob {
    highlight_dui_opts(code, highlight_line, 0, DEFAULT_FONT_SIZE)
}

fn highlight_dui_opts(
    code: &str,
    highlight_line: Option<usize>,
    cursor_line: usize,
    font_size: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(font_size);

    let mut in_comment = false;
    let total_lines = code.split('\n').count();
    for (line_idx, line) in code.split('\n').enumerate() {
        let line_no = line_idx + 1;
        let bg = line_bg(line_no, highlight_line, cursor_line);

        let bytes = line.as_bytes();
        let len = bytes.len();
        let mut i = 0;

        while i < len {
            if in_comment {
                if let Some(end_rel) = line[i..].find("-->") {
                    let end = i + end_rel + 3;
                    append_fmt(&mut job, &line[i..end], &font, theme::SYN_COMMENT, bg);
                    i = end;
                    in_comment = false;
                } else {
                    append_fmt(&mut job, &line[i..], &font, theme::SYN_COMMENT, bg);
                    i = len;
                }
                continue;
            }

            if line[i..].starts_with("<!--") {
                if let Some(end_rel) = line[i + 4..].find("-->") {
                    let end = i + 4 + end_rel + 3;
                    append_fmt(&mut job, &line[i..end], &font, theme::SYN_COMMENT, bg);
                    i = end;
                } else {
                    append_fmt(&mut job, &line[i..], &font, theme::SYN_COMMENT, bg);
                    i = len;
                    in_comment = true;
                }
                continue;
            }

            if line[i..].starts_with("{{") {
                if let Some(end_rel) = line[i + 2..].find("}}") {
                    let end = i + 2 + end_rel + 2;
                    append_fmt(&mut job, &line[i..end], &font, theme::SYN_DIVYR, bg);
                    i = end;
                    continue;
                }
            }

            if bytes[i] == b'<' {
                let mut j = i + 1;
                if j < len && (bytes[j] == b'/' || bytes[j] == b'?' || bytes[j] == b'!') {
                    j += 1;
                }
                append_fmt(&mut job, &line[i..j], &font, theme::TEXT_SECONDARY, bg);
                i = j;

                let tag_start = i;
                while i < len
                    && (bytes[i].is_ascii_alphanumeric()
                        || bytes[i] == b'-'
                        || bytes[i] == b'_'
                        || bytes[i] == b':')
                {
                    i += 1;
                }
                if i > tag_start {
                    append_fmt(&mut job, &line[tag_start..i], &font, theme::SYN_KEYWORD, bg);
                }

                while i < len {
                    let b = bytes[i];
                    if b == b'>' {
                        append_fmt(&mut job, ">", &font, theme::TEXT_SECONDARY, bg);
                        i += 1;
                        break;
                    }
                    if b == b'/' && i + 1 < len && bytes[i + 1] == b'>' {
                        append_fmt(&mut job, "/>", &font, theme::TEXT_SECONDARY, bg);
                        i += 2;
                        break;
                    }
                    if b == b'?' && i + 1 < len && bytes[i + 1] == b'>' {
                        append_fmt(&mut job, "?>", &font, theme::TEXT_SECONDARY, bg);
                        i += 2;
                        break;
                    }
                    if b.is_ascii_whitespace() {
                        let start = i;
                        while i < len && bytes[i].is_ascii_whitespace() {
                            i += 1;
                        }
                        append_fmt(&mut job, &line[start..i], &font, theme::TEXT_PRIMARY, bg);
                        continue;
                    }
                    if b == b'"' || b == b'\'' {
                        let quote = b;
                        let start = i;
                        i += 1;
                        while i < len && bytes[i] != quote {
                            if bytes[i] == b'\\' && i + 1 < len {
                                i += 2;
                                continue;
                            }
                            i += 1;
                        }
                        if i < len && bytes[i] == quote {
                            i += 1;
                        }
                        let raw = &line[start..i];
                        append_dui_string_with_bindings(&mut job, raw, &font, bg);
                        continue;
                    }
                    if b == b'=' {
                        append_fmt(&mut job, "=", &font, theme::TEXT_SECONDARY, bg);
                        i += 1;
                        continue;
                    }
                    if b.is_ascii_alphabetic() || b == b'_' || b == b':' || b == b'-' {
                        let start = i;
                        while i < len
                            && (bytes[i].is_ascii_alphanumeric()
                                || bytes[i] == b'-'
                                || bytes[i] == b'_'
                                || bytes[i] == b':')
                        {
                            i += 1;
                        }
                        let attr = &line[start..i];
                        let col = if attr.starts_with("on-")
                            || attr.starts_with("bind-")
                            || attr.starts_with("nav-")
                        {
                            theme::SYN_BUILTIN
                        } else {
                            theme::SYN_DECORATOR
                        };
                        append_fmt(&mut job, attr, &font, col, bg);
                        continue;
                    }
                    let ch = line[i..].chars().next().unwrap();
                    let next_i = i + ch.len_utf8();
                    append_fmt(&mut job, &line[i..next_i], &font, theme::TEXT_PRIMARY, bg);
                    i = next_i;
                }
                continue;
            }

            let start = i;
            let ch = line[i..].chars().next().unwrap();
            i += ch.len_utf8();
            while i < len && bytes[i] != b'<' && !line[i..].starts_with("{{") {
                let c = line[i..].chars().next().unwrap();
                i += c.len_utf8();
            }
            append_fmt(&mut job, &line[start..i], &font, theme::TEXT_PRIMARY, bg);
        }

        if line_idx + 1 < total_lines {
            append_fmt(&mut job, "\n", &font, theme::TEXT_PRIMARY, bg);
        }
    }

    job
}

fn append_dui_string_with_bindings(
    job: &mut LayoutJob,
    raw: &str,
    font: &FontId,
    bg: Color32,
) {
    let mut pos = 0;
    while pos < raw.len() {
        if let Some(open_rel) = raw[pos..].find("{{") {
            let open = pos + open_rel;
            if open > pos {
                append_fmt(job, &raw[pos..open], font, theme::SYN_STRING, bg);
            }
            if let Some(close_rel) = raw[open + 2..].find("}}") {
                let close = open + 2 + close_rel + 2;
                append_fmt(job, &raw[open..close], font, theme::SYN_DIVYR, bg);
                pos = close;
            } else {
                append_fmt(job, &raw[open..], font, theme::SYN_STRING, bg);
                pos = raw.len();
            }
        } else {
            append_fmt(job, &raw[pos..], font, theme::SYN_STRING, bg);
            break;
        }
    }
}

/// Hand-rolled syntax highlighter for `.dcss` stylesheets (selectors, properties, `--vars`, colors, comments).
pub fn highlight_dcss(code: &str, highlight_line: Option<usize>) -> LayoutJob {
    highlight_dcss_opts(code, highlight_line, 0, DEFAULT_FONT_SIZE)
}

fn highlight_dcss_opts(
    code: &str,
    highlight_line: Option<usize>,
    cursor_line: usize,
    font_size: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(font_size);

    let mut in_block_comment = false;
    let mut brace_depth: usize = 0;

    let total_lines = code.split('\n').count();
    for (line_idx, line) in code.split('\n').enumerate() {
        let line_no = line_idx + 1;
        let bg = line_bg(line_no, highlight_line, cursor_line);

        let bytes = line.as_bytes();
        let len = bytes.len();
        let mut i = 0;
        let mut expecting_value = false;

        while i < len {
            if in_block_comment {
                if let Some(end_rel) = line[i..].find("*/") {
                    let end = i + end_rel + 2;
                    append_fmt(&mut job, &line[i..end], &font, theme::SYN_COMMENT, bg);
                    i = end;
                    in_block_comment = false;
                } else {
                    append_fmt(&mut job, &line[i..], &font, theme::SYN_COMMENT, bg);
                    i = len;
                }
                continue;
            }

            if line[i..].starts_with("/*") {
                if let Some(end_rel) = line[i + 2..].find("*/") {
                    let end = i + 2 + end_rel + 2;
                    append_fmt(&mut job, &line[i..end], &font, theme::SYN_COMMENT, bg);
                    i = end;
                } else {
                    append_fmt(&mut job, &line[i..], &font, theme::SYN_COMMENT, bg);
                    i = len;
                    in_block_comment = true;
                }
                continue;
            }

            let b = bytes[i];

            if b == b'{' {
                brace_depth += 1;
                expecting_value = false;
                append_fmt(&mut job, "{", &font, theme::TEXT_SECONDARY, bg);
                i += 1;
                continue;
            }
            if b == b'}' {
                brace_depth = brace_depth.saturating_sub(1);
                expecting_value = false;
                append_fmt(&mut job, "}", &font, theme::TEXT_SECONDARY, bg);
                i += 1;
                continue;
            }
            if b == b';' {
                expecting_value = false;
                append_fmt(&mut job, ";", &font, theme::TEXT_SECONDARY, bg);
                i += 1;
                continue;
            }
            if b == b'"' || b == b'\'' {
                let quote = b;
                let start = i;
                i += 1;
                while i < len {
                    if bytes[i] == b'\\' && i + 1 < len {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == quote {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                append_fmt(&mut job, &line[start..i], &font, theme::SYN_STRING, bg);
                continue;
            }

            if line[i..].starts_with("--") {
                let start = i;
                i += 2;
                while i < len
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
                {
                    i += 1;
                }
                append_fmt(&mut job, &line[start..i], &font, theme::SYN_DIVYR, bg);
                continue;
            }

            if brace_depth == 0 {
                if b == b'.' {
                    let start = i;
                    i += 1;
                    while i < len
                        && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
                    {
                        i += 1;
                    }
                    append_fmt(&mut job, &line[start..i], &font, theme::SYN_DECORATOR, bg);
                    continue;
                }
                if b == b'#' {
                    let start = i;
                    i += 1;
                    while i < len
                        && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
                    {
                        i += 1;
                    }
                    append_fmt(&mut job, &line[start..i], &font, theme::SYN_DIVYR, bg);
                    continue;
                }
                if b == b':' {
                    let start = i;
                    i += 1;
                    if i < len && bytes[i] == b':' {
                        i += 1;
                    }
                    while i < len
                        && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
                    {
                        i += 1;
                    }
                    append_fmt(&mut job, &line[start..i], &font, theme::SYN_KEYWORD, bg);
                    continue;
                }
                if b.is_ascii_alphabetic() || b == b'*' {
                    let start = i;
                    i += 1;
                    while i < len
                        && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
                    {
                        i += 1;
                    }
                    append_fmt(&mut job, &line[start..i], &font, theme::SYN_FUNC, bg);
                    continue;
                }
            } else {
                if b == b':' && !expecting_value {
                    expecting_value = true;
                    append_fmt(&mut job, ":", &font, theme::TEXT_SECONDARY, bg);
                    i += 1;
                    continue;
                }
                if !expecting_value && (b.is_ascii_alphabetic() || b == b'-') {
                    let start = i;
                    while i < len
                        && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
                    {
                        i += 1;
                    }
                    append_fmt(&mut job, &line[start..i], &font, theme::SYN_BUILTIN, bg);
                    continue;
                }
                if expecting_value {
                    if b == b'#' {
                        let start = i;
                        i += 1;
                        while i < len && bytes[i].is_ascii_hexdigit() {
                            i += 1;
                        }
                        append_fmt(&mut job, &line[start..i], &font, theme::SYN_NUMBER, bg);
                        continue;
                    }
                    if b.is_ascii_digit()
                        || (b == b'-' && i + 1 < len && bytes[i + 1].is_ascii_digit())
                    {
                        let start = i;
                        i += 1;
                        while i < len
                            && (bytes[i].is_ascii_alphanumeric()
                                || bytes[i] == b'.'
                                || bytes[i] == b'%')
                        {
                            i += 1;
                        }
                        append_fmt(&mut job, &line[start..i], &font, theme::SYN_NUMBER, bg);
                        continue;
                    }
                    if b.is_ascii_alphabetic() || b == b'_' {
                        let start = i;
                        while i < len
                            && (bytes[i].is_ascii_alphanumeric()
                                || bytes[i] == b'-'
                                || bytes[i] == b'_')
                        {
                            i += 1;
                        }
                        let word = &line[start..i];
                        let col = if i < len && bytes[i] == b'(' {
                            theme::SYN_FUNC
                        } else {
                            theme::SYN_DECORATOR
                        };
                        append_fmt(&mut job, word, &font, col, bg);
                        continue;
                    }
                }
            }

            let ch = line[i..].chars().next().unwrap();
            let next_i = i + ch.len_utf8();
            append_fmt(&mut job, &line[i..next_i], &font, theme::TEXT_PRIMARY, bg);
            i = next_i;
        }

        if line_idx + 1 < total_lines {
            append_fmt(&mut job, "\n", &font, theme::TEXT_PRIMARY, bg);
        }
    }

    job
}

/// Hand-rolled syntax highlighter for GLSL shaders (`.glsl`, `.vs`, `.fs`, `.vert`, `.frag`).
#[allow(dead_code)]
pub fn highlight_glsl(code: &str, highlight_line: Option<usize>) -> LayoutJob {
    highlight_glsl_opts(code, highlight_line, 0, DEFAULT_FONT_SIZE)
}

fn highlight_glsl_opts(
    code: &str,
    highlight_line: Option<usize>,
    cursor_line: usize,
    font_size: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(font_size);
    let mut in_block_comment = false;

    let total_lines = code.split('\n').count();
    for (line_idx, line) in code.split('\n').enumerate() {
        let line_no = line_idx + 1;
        let bg = line_bg(line_no, highlight_line, cursor_line);

        let bytes = line.as_bytes();
        let len = bytes.len();
        let mut i = 0;

        let trimmed_start = line.trim_start();
        if !in_block_comment && trimmed_start.starts_with('#') {
            append_fmt(&mut job, line, &font, theme::SYN_DECORATOR, bg);
            if line_idx + 1 < total_lines {
                append_fmt(&mut job, "\n", &font, theme::TEXT_PRIMARY, bg);
            }
            continue;
        }

        while i < len {
            if in_block_comment {
                if let Some(end_rel) = line[i..].find("*/") {
                    let end = i + end_rel + 2;
                    append_fmt(&mut job, &line[i..end], &font, theme::SYN_COMMENT, bg);
                    i = end;
                    in_block_comment = false;
                } else {
                    append_fmt(&mut job, &line[i..], &font, theme::SYN_COMMENT, bg);
                    i = len;
                }
                continue;
            }

            if line[i..].starts_with("//") {
                append_fmt(&mut job, &line[i..], &font, theme::SYN_COMMENT, bg);
                break;
            }

            if line[i..].starts_with("/*") {
                if let Some(end_rel) = line[i + 2..].find("*/") {
                    let end = i + 2 + end_rel + 2;
                    append_fmt(&mut job, &line[i..end], &font, theme::SYN_COMMENT, bg);
                    i = end;
                } else {
                    append_fmt(&mut job, &line[i..], &font, theme::SYN_COMMENT, bg);
                    i = len;
                    in_block_comment = true;
                }
                continue;
            }

            let b = bytes[i];
            if b.is_ascii_digit()
                || (b == b'.' && i + 1 < len && bytes[i + 1].is_ascii_digit())
            {
                let start = i;
                i += 1;
                while i < len
                    && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
                {
                    i += 1;
                }
                append_fmt(&mut job, &line[start..i], &font, theme::SYN_NUMBER, bg);
                continue;
            }

            if b.is_ascii_alphabetic() || b == b'_' {
                let start = i;
                i += 1;
                while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let word = &line[start..i];
                let col = if GLSL_KEYWORDS.contains(&word) {
                    theme::SYN_KEYWORD
                } else if GLSL_TYPES.contains(&word) {
                    theme::SYN_DIVYR
                } else if GLSL_BUILTINS.contains(&word) {
                    theme::SYN_BUILTIN
                } else if i < len && bytes[i] == b'(' {
                    theme::SYN_FUNC
                } else {
                    theme::TEXT_PRIMARY
                };
                append_fmt(&mut job, word, &font, col, bg);
                continue;
            }

            let ch = line[i..].chars().next().unwrap();
            let next_i = i + ch.len_utf8();
            append_fmt(&mut job, &line[i..next_i], &font, theme::TEXT_PRIMARY, bg);
            i = next_i;
        }

        if line_idx + 1 < total_lines {
            append_fmt(&mut job, "\n", &font, theme::TEXT_PRIMARY, bg);
        }
    }

    job
}

/// Syntax highlighter for TOML files (e.g. `divyr.toml`).
fn highlight_toml_opts(
    code: &str,
    highlight_line: Option<usize>,
    cursor_line: usize,
    font_size: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(font_size);
    let total_lines = code.split('\n').count();

    for (line_idx, line) in code.split('\n').enumerate() {
        let bg = line_bg(line_idx + 1, highlight_line, cursor_line);
        let trimmed = line.trim_start();
        if trimmed.starts_with('[') {
            append_fmt(&mut job, line, &font, theme::SYN_KEYWORD, bg);
        } else if trimmed.starts_with('#') {
            append_fmt(&mut job, line, &font, theme::SYN_COMMENT, bg);
        } else {
            let bytes = line.as_bytes();
            let len = bytes.len();
            let mut i = 0;
            let mut seen_eq = false;
            while i < len {
                let b = bytes[i];
                if b == b'#' {
                    append_fmt(&mut job, &line[i..], &font, theme::SYN_COMMENT, bg);
                    break;
                }
                if b == b'"' || b == b'\'' {
                    let q = b;
                    let start = i;
                    i += 1;
                    while i < len {
                        if bytes[i] == b'\\' && i + 1 < len {
                            i += 2;
                            continue;
                        }
                        if bytes[i] == q {
                            i += 1;
                            break;
                        }
                        i += 1;
                    }
                    append_fmt(&mut job, &line[start..i], &font, theme::SYN_STRING, bg);
                    continue;
                }
                if b == b'=' && !seen_eq {
                    seen_eq = true;
                    append_fmt(&mut job, "=", &font, theme::TEXT_SECONDARY, bg);
                    i += 1;
                    continue;
                }
                if !seen_eq && (b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
                    let start = i;
                    while i < len
                        && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
                    {
                        i += 1;
                    }
                    append_fmt(&mut job, &line[start..i], &font, theme::SYN_BUILTIN, bg);
                    continue;
                }
                if seen_eq && (b.is_ascii_digit() || b == b'-') {
                    let start = i;
                    i += 1;
                    while i < len
                        && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
                    {
                        i += 1;
                    }
                    append_fmt(&mut job, &line[start..i], &font, theme::SYN_NUMBER, bg);
                    continue;
                }
                if seen_eq && b.is_ascii_alphabetic() {
                    let start = i;
                    while i < len && bytes[i].is_ascii_alphabetic() {
                        i += 1;
                    }
                    let word = &line[start..i];
                    let col = if word == "true" || word == "false" {
                        theme::SYN_KEYWORD
                    } else {
                        theme::TEXT_PRIMARY
                    };
                    append_fmt(&mut job, word, &font, col, bg);
                    continue;
                }
                let ch = line[i..].chars().next().unwrap();
                let next_i = i + ch.len_utf8();
                append_fmt(&mut job, &line[i..next_i], &font, theme::TEXT_PRIMARY, bg);
                i = next_i;
            }
        }
        if line_idx + 1 < total_lines {
            append_fmt(&mut job, "\n", &font, theme::TEXT_PRIMARY, bg);
        }
    }
    job
}

/// Syntax highlighter for JSON files (e.g. `*.tilemap.json`, `atlas.json`).
fn highlight_json_opts(
    code: &str,
    highlight_line: Option<usize>,
    cursor_line: usize,
    font_size: f32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(font_size);
    let total_lines = code.split('\n').count();

    for (line_idx, line) in code.split('\n').enumerate() {
        let bg = line_bg(line_idx + 1, highlight_line, cursor_line);
        let bytes = line.as_bytes();
        let len = bytes.len();
        let mut i = 0;

        while i < len {
            let b = bytes[i];
            if b == b'"' {
                let start = i;
                i += 1;
                while i < len {
                    if bytes[i] == b'\\' && i + 1 < len {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                // Key if followed by optional whitespace and `:`
                let rest = line[i..].trim_start();
                let col = if rest.starts_with(':') {
                    theme::SYN_BUILTIN
                } else {
                    theme::SYN_STRING
                };
                append_fmt(&mut job, &line[start..i], &font, col, bg);
                continue;
            }
            if b.is_ascii_digit() || (b == b'-' && i + 1 < len && bytes[i + 1].is_ascii_digit()) {
                let start = i;
                i += 1;
                while i < len
                    && (bytes[i].is_ascii_alphanumeric()
                        || bytes[i] == b'.'
                        || bytes[i] == b'+'
                        || bytes[i] == b'-')
                {
                    i += 1;
                }
                append_fmt(&mut job, &line[start..i], &font, theme::SYN_NUMBER, bg);
                continue;
            }
            if b.is_ascii_alphabetic() {
                let start = i;
                while i < len && bytes[i].is_ascii_alphabetic() {
                    i += 1;
                }
                let word = &line[start..i];
                let col = if matches!(word, "true" | "false" | "null") {
                    theme::SYN_KEYWORD
                } else {
                    theme::TEXT_PRIMARY
                };
                append_fmt(&mut job, word, &font, col, bg);
                continue;
            }
            let ch = line[i..].chars().next().unwrap();
            let next_i = i + ch.len_utf8();
            append_fmt(&mut job, &line[i..next_i], &font, theme::TEXT_PRIMARY, bg);
            i = next_i;
        }

        if line_idx + 1 < total_lines {
            append_fmt(&mut job, "\n", &font, theme::TEXT_PRIMARY, bg);
        }
    }
    job
}

fn append_fmt(job: &mut LayoutJob, text: &str, font: &FontId, color: Color32, background: Color32) {
    job.append(
        text,
        0.0,
        TextFormat {
            font_id: font.clone(),
            color,
            background,
            ..Default::default()
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_editor(name: &str, text: &str) -> CodeEditor {
        CodeEditor::from_text(PathBuf::from(name), text.to_string())
    }

    #[test]
    fn test_code_editor_edit_clipboard_and_undo_redo() {
        let mut ed = test_editor("test.py", "hello world");
        ed.last_selection = Some((6, 11));

        assert_eq!(ed.selected_text().as_deref(), Some("world"));
        assert_eq!(ed.cut_selection().as_deref(), Some("world"));
        assert_eq!(ed.text, "hello ");

        ed.paste_text("divyr");
        assert_eq!(ed.text, "hello divyr");

        assert!(ed.undo());
        assert_eq!(ed.text, "hello ");
        assert!(ed.undo());
        assert_eq!(ed.text, "hello world");
        assert!(ed.redo());
        assert_eq!(ed.text, "hello ");
    }

    #[test]
    fn test_smart_enter_python_and_glsl() {
        let mut ed = test_editor("main.py", "    if hp > 0:  # alive");
        let end = ed.text.chars().count();
        ed.last_selection = Some((end, end));
        ed.handle_smart_enter();
        assert_eq!(ed.text, "    if hp > 0:  # alive\n        ");

        let mut sh = test_editor("fx.fs", "void main() {");
        let end_sh = sh.text.chars().count();
        sh.last_selection = Some((end_sh, end_sh));
        sh.handle_smart_enter();
        assert_eq!(sh.text, "void main() {\n    ");
    }

    #[test]
    fn test_indent_outdent_and_toggle_comment() {
        let mut ed = test_editor("main.py", "x = 1\ny = 2\nz = 3");
        ed.last_selection = Some((0, 11)); // covers lines 1 and 2
        ed.indent_or_outdent(false);
        assert_eq!(ed.text, "    x = 1\n    y = 2\nz = 3");

        ed.toggle_line_comment();
        assert_eq!(ed.text, "    # x = 1\n    # y = 2\nz = 3");

        ed.toggle_line_comment();
        assert_eq!(ed.text, "    x = 1\n    y = 2\nz = 3");

        ed.indent_or_outdent(true);
        assert_eq!(ed.text, "x = 1\ny = 2\nz = 3");
    }

    #[test]
    fn test_move_lines_and_duplicate() {
        let mut ed = test_editor("main.py", "a = 1\nb = 2\nc = 3");
        ed.last_selection = Some((6, 6)); // line 2 (`b = 2`)
        ed.move_lines(true);
        assert_eq!(ed.text, "b = 2\na = 1\nc = 3");

        ed.move_lines(false);
        assert_eq!(ed.text, "a = 1\nb = 2\nc = 3");

        ed.duplicate_line_or_selection();
        assert_eq!(ed.text, "a = 1\nb = 2\nb = 2\nc = 3");
    }

    #[test]
    fn test_auto_close_brackets_and_wrap() {
        let mut ed = test_editor("main.py", "print");
        ed.last_selection = Some((5, 5));
        assert!(ed.handle_auto_close_char('('));
        assert_eq!(ed.text, "print()");
        assert_eq!(ed.last_selection, Some((6, 6)));

        // Overtype closing ')'
        assert!(ed.handle_auto_close_char(')'));
        assert_eq!(ed.text, "print()");
        assert_eq!(ed.last_selection, Some((7, 7)));

        // Wrap selection with quotes
        let mut ed2 = test_editor("main.py", "hello");
        ed2.last_selection = Some((0, 5));
        assert!(ed2.handle_auto_close_char('"'));
        assert_eq!(ed2.text, "\"hello\"");
        assert_eq!(ed2.last_selection, Some((1, 6)));
    }

    #[test]
    fn test_find_and_replace() {
        let mut ed = test_editor("main.py", "foo = Foo + foo_bar + foo");
        ed.find_query = "foo".to_string();
        ed.find_case_sensitive = false;
        ed.find_whole_word = false;
        ed.recompute_find_matches();
        assert_eq!(ed.find_matches.len(), 4);

        ed.find_case_sensitive = true;
        ed.find_whole_word = true;
        ed.recompute_find_matches();
        assert_eq!(ed.find_matches.len(), 2);

        ed.replace_query = "baz".to_string();
        assert_eq!(ed.replace_all(), 2);
        assert_eq!(ed.text, "baz = Foo + foo_bar + baz");
    }

    #[test]
    fn test_matching_bracket_and_autocomplete() {
        let code = "def fire(x, y):\n    return (x + (y * 2))";
        assert_eq!(find_matching_bracket(code, 8), Some((8, 13)));
        assert_eq!(find_matching_bracket(code, 27), Some((27, 39)));

        let syms = extract_python_symbols("class Ship:\n    hp = 10\n    def shoot(self):\n        pass");
        assert!(syms.iter().any(|(s, k)| s == "Ship" && *k == "class"));
        assert!(syms.iter().any(|(s, k)| s == "shoot" && *k == "fn"));
        assert!(syms.iter().any(|(s, k)| s == "hp" && *k == "var"));

        let mut ed = test_editor("main.py", "class Ship:\n    pass\nPro");
        let len = ed.text.chars().count();
        ed.last_selection = Some((len, len));
        ed.update_autocomplete(false);
        assert!(ed.ac_open);
        assert!(ed.ac_items.iter().any(|it| it.label == "Process"));
        assert!(ed.accept_autocomplete());
        assert!(ed.text.ends_with("Process") || ed.text.ends_with("Process3D"));
    }

    #[test]
    fn test_highlight_python_triple_quotes_and_overlays() {
        let py = "def greet():\n    \"\"\"Multi\n    line doc\"\"\"\n    return f\"hi\"\n";
        let mut job = highlight_python(py, Some(1));
        assert_eq!(job.text, py);
        assert!(job.sections.iter().any(|s| s.format.color == theme::SYN_STRING));

        let ov_color = Color32::from_rgb(0xFF, 0x00, 0x00);
        apply_bg_overlays(&mut job, &[(4..9, ov_color)]);
        assert!(job.sections.iter().any(|s| s.format.background == ov_color));

        apply_diagnostic_underlines(&mut job, &[4]);
        assert!(job.sections.iter().any(|s| s.format.underline.width > 0.0));
    }

    #[test]
    fn test_highlight_toml_and_json() {
        let toml = "[project]\nname = \"demo\"\nfps = 60\n# comment\n";
        let tj = highlight_toml_opts(toml, None, 0, DEFAULT_FONT_SIZE);
        assert_eq!(tj.text, toml);
        assert!(tj.sections.iter().any(|s| s.format.color == theme::SYN_KEYWORD));
        assert!(tj.sections.iter().any(|s| s.format.color == theme::SYN_NUMBER));

        let json = "{\n  \"width\": 640,\n  \"active\": true\n}";
        let jj = highlight_json_opts(json, None, 0, DEFAULT_FONT_SIZE);
        assert_eq!(jj.text, json);
        assert!(jj.sections.iter().any(|s| s.format.color == theme::SYN_BUILTIN));
        assert!(jj.sections.iter().any(|s| s.format.color == theme::SYN_KEYWORD));
    }

    #[test]
    fn test_highlight_dui_and_dcss_preserve_text() {
        let dui = "<!-- HUD -->\n<ui>\n  <label id=\"hp\" text=\"HP: {{ player.hp }}\" on-click=\"heal\" />\n</ui>";
        let dui_job = highlight_dui(dui, Some(3));
        assert_eq!(dui_job.text, dui);
        assert!(dui_job.sections.len() > 5);

        let dcss = "/* Theme */\n:root { --accent: #6366f1; }\nbutton.primary:hover {\n  background-color: var(--accent);\n  padding: 6px 12px;\n}";
        let dcss_job = highlight_dcss(dcss, None);
        assert_eq!(dcss_job.text, dcss);
        assert!(dcss_job.sections.len() > 8);
    }

    #[test]
    fn test_highlight_phase3_dui_and_dcss_tokens() {
        let dui = "<ui>\n  <input id=\"name\" placeholder=\"Pilot\" maxlength=\"16\" nav-down=\"speed\" />\n  <slider id=\"speed\" min=\"20\" max=\"200\" step=\"10\" nav-up=\"name\" nav-left=\"prev\" nav-right=\"next\" />\n  <scroll id=\"log\"><label text=\"Ready\" /></scroll>\n</ui>";
        let dui_job = highlight_dui(dui, None);
        assert_eq!(dui_job.text, dui);
        assert!(dui_job
            .sections
            .iter()
            .any(|s| s.format.color == theme::SYN_BUILTIN));

        let dcss = "scroll#log { overflow: scroll; }\nslider::thumb { transition: background-color 0.15s ease-out; background-color: #6366f1; }";
        let dcss_job = highlight_dcss(dcss, None);
        assert_eq!(dcss_job.text, dcss);
        assert!(dcss_job
            .sections
            .iter()
            .any(|s| s.format.color == theme::SYN_KEYWORD));
    }

    #[test]
    fn test_highlight_glsl_preserves_text() {
        let glsl = "#version 330\n// alpha cutout\nin vec2 fragTexCoord;\nuniform sampler2D texture0;\nout vec4 finalColor;\nvoid main() {\n    vec4 c = texture(texture0, fragTexCoord);\n    if (c.a < 0.1) discard;\n    finalColor = c;\n}";
        let job = highlight_glsl(glsl, Some(7));
        assert_eq!(job.text, glsl);
        assert!(job.sections.iter().any(|s| s.format.color == theme::SYN_DECORATOR));
        assert!(job.sections.iter().any(|s| s.format.color == theme::SYN_DIVYR));
        assert!(job.sections.iter().any(|s| s.format.color == theme::SYN_KEYWORD));
        assert!(job.sections.iter().any(|s| s.format.color == theme::SYN_BUILTIN));
    }
}
