use std::path::Path;

use egui::{Color32, Rounding, ScrollArea, Stroke, Ui};

use crate::editors::fpg::FpgAtlas;
use crate::editors::ui_css::{
    color_to_hex, get_id_rule_property, parse_inline_style_map, set_inline_style_property,
    upsert_dcss_id_rule, Align, ComputedStyle, DisplayMode, FlexDir, FlexWrapMode, Justify,
    Overflow, PositionMode, TextAlign,
};
use crate::theme;

#[derive(Debug, Clone)]
pub struct UiDiagnostic {
    pub source: &'static str,
    pub line: usize,
    pub col: usize,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DomNode {
    pub id_index: usize,
    pub tag: String,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub inline_style: Option<String>,
    pub text: String,
    /// Ordered attributes for deterministic round-trip XML serialization.
    pub attrs: Vec<(String, String)>,
    pub disabled: bool,
    pub children: Vec<DomNode>,
}

impl DomNode {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v.as_str())
    }

    pub fn set_attr(&mut self, key: &str, value: Option<&str>) {
        let val_clean = value.map(|v| v.to_string());
        if key.eq_ignore_ascii_case("id") {
            self.id = val_clean.clone().filter(|s| !s.trim().is_empty());
        } else if key.eq_ignore_ascii_case("class") {
            self.classes = val_clean
                .as_deref()
                .map(|s| s.split_whitespace().map(|c| c.to_string()).collect())
                .unwrap_or_default();
        } else if key.eq_ignore_ascii_case("style") {
            self.inline_style = val_clean.clone().filter(|s| !s.trim().is_empty());
        } else if key.eq_ignore_ascii_case("disabled") {
            self.disabled = val_clean
                .as_deref()
                .map(|v| !v.eq_ignore_ascii_case("false") && v != "0")
                .unwrap_or(false);
        }

        if let Some(v) = val_clean.filter(|s| !s.is_empty()) {
            if let Some(entry) = self
                .attrs
                .iter_mut()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
            {
                entry.1 = v;
            } else {
                self.attrs.push((key.to_string(), v));
            }
        } else {
            self.attrs.retain(|(k, _)| !k.eq_ignore_ascii_case(key));
        }
    }

    pub fn is_container(&self) -> bool {
        matches!(
            self.tag.to_ascii_lowercase().as_str(),
            "ui" | "box" | "div" | "panel" | "scroll" | "overlay"
        )
    }
}

#[derive(Debug, Clone)]
pub struct ParsedDocument {
    pub root: Option<DomNode>,
    pub linked_stylesheets: Vec<String>,
    pub inline_css: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WidgetTemplate {
    Box,
    Label,
    Button,
    Image,
    Progress,
    Input,
    Slider,
    Scroll,
}

impl WidgetTemplate {
    pub const ALL: [Self; 8] = [
        Self::Box,
        Self::Label,
        Self::Button,
        Self::Image,
        Self::Progress,
        Self::Input,
        Self::Slider,
        Self::Scroll,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Box => "<box>",
            Self::Label => "<label>",
            Self::Button => "<button>",
            Self::Image => "<image>",
            Self::Progress => "<progress>",
            Self::Input => "<input>",
            Self::Slider => "<slider>",
            Self::Scroll => "<scroll>",
        }
    }

    pub fn to_dom_node(self) -> DomNode {
        match self {
            Self::Box => DomNode {
                id_index: 0,
                tag: "box".to_string(),
                id: None,
                classes: Vec::new(),
                inline_style: Some("padding: 8px; gap: 6px;".to_string()),
                text: String::new(),
                attrs: vec![("style".to_string(), "padding: 8px; gap: 6px;".to_string())],
                disabled: false,
                children: Vec::new(),
            },
            Self::Label => DomNode {
                id_index: 0,
                tag: "label".to_string(),
                id: None,
                classes: Vec::new(),
                inline_style: None,
                text: "Label".to_string(),
                attrs: Vec::new(),
                disabled: false,
                children: Vec::new(),
            },
            Self::Button => DomNode {
                id_index: 0,
                tag: "button".to_string(),
                id: None,
                classes: Vec::new(),
                inline_style: None,
                text: "Button".to_string(),
                attrs: vec![("tabindex".to_string(), "0".to_string())],
                disabled: false,
                children: Vec::new(),
            },
            Self::Image => DomNode {
                id_index: 0,
                tag: "image".to_string(),
                id: None,
                classes: Vec::new(),
                inline_style: Some("width: 24px; height: 24px;".to_string()),
                text: String::new(),
                attrs: vec![
                    ("src".to_string(), "".to_string()),
                    ("style".to_string(), "width: 24px; height: 24px;".to_string()),
                ],
                disabled: false,
                children: Vec::new(),
            },
            Self::Progress => DomNode {
                id_index: 0,
                tag: "progress".to_string(),
                id: None,
                classes: Vec::new(),
                inline_style: Some("width: 120px; height: 10px;".to_string()),
                text: String::new(),
                attrs: vec![
                    ("value".to_string(), "65".to_string()),
                    ("max".to_string(), "100".to_string()),
                    (
                        "style".to_string(),
                        "width: 120px; height: 10px;".to_string(),
                    ),
                ],
                disabled: false,
                children: Vec::new(),
            },
            Self::Input => DomNode {
                id_index: 0,
                tag: "input".to_string(),
                id: None,
                classes: Vec::new(),
                inline_style: Some("width: 140px;".to_string()),
                text: String::new(),
                attrs: vec![
                    ("type".to_string(), "text".to_string()),
                    ("placeholder".to_string(), "Type here...".to_string()),
                    ("tabindex".to_string(), "0".to_string()),
                    ("style".to_string(), "width: 140px;".to_string()),
                ],
                disabled: false,
                children: Vec::new(),
            },
            Self::Slider => DomNode {
                id_index: 0,
                tag: "slider".to_string(),
                id: None,
                classes: Vec::new(),
                inline_style: Some("width: 120px;".to_string()),
                text: String::new(),
                attrs: vec![
                    ("min".to_string(), "0".to_string()),
                    ("max".to_string(), "100".to_string()),
                    ("step".to_string(), "5".to_string()),
                    ("value".to_string(), "50".to_string()),
                    ("tabindex".to_string(), "0".to_string()),
                    ("style".to_string(), "width: 120px;".to_string()),
                ],
                disabled: false,
                children: Vec::new(),
            },
            Self::Scroll => DomNode {
                id_index: 0,
                tag: "scroll".to_string(),
                id: None,
                classes: Vec::new(),
                inline_style: Some(
                    "height: 80px; padding: 6px; gap: 4px; background-color: #131722;".to_string(),
                ),
                text: String::new(),
                attrs: vec![(
                    "style".to_string(),
                    "height: 80px; padding: 6px; gap: 4px; background-color: #131722;".to_string(),
                )],
                disabled: false,
                children: Vec::new(),
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleTarget {
    Inline,
    DcssIdRule,
}

#[derive(Debug, Clone)]
pub struct FpgSpriteOption {
    pub atlas_name: String,
    pub key: String,
    pub label: String,
}

#[derive(Debug, Clone, Default)]
pub struct BuilderEditResult {
    pub dui_changed: bool,
    pub dcss_changed: bool,
    pub new_selection: Option<usize>,
}

pub fn parse_dui(xml: &str) -> Result<ParsedDocument, UiDiagnostic> {
    let doc = roxmltree::Document::parse(xml).map_err(|e| {
        let pos = e.pos();
        UiDiagnostic {
            source: "DUI",
            line: pos.row as usize,
            col: pos.col as usize,
            message: e.to_string(),
        }
    })?;

    let mut linked_stylesheets = Vec::new();
    let mut inline_css = String::new();
    let mut next_idx = 0usize;

    let root_el = doc.root_element();
    let root = build_dom_node(
        root_el,
        &mut next_idx,
        &mut linked_stylesheets,
        &mut inline_css,
    );

    Ok(ParsedDocument {
        root: Some(root),
        linked_stylesheets,
        inline_css,
    })
}

fn build_dom_node(
    el: roxmltree::Node<'_, '_>,
    next_idx: &mut usize,
    linked_stylesheets: &mut Vec<String>,
    inline_css: &mut String,
) -> DomNode {
    let id_index = *next_idx;
    *next_idx += 1;

    let tag = el.tag_name().name().to_string();
    let id = el.attribute("id").map(|s| s.to_string());
    let classes: Vec<String> = el
        .attribute("class")
        .map(|s| s.split_whitespace().map(|c| c.to_string()).collect())
        .unwrap_or_default();
    let inline_style = el.attribute("style").map(|s| s.to_string());
    let disabled = el
        .attribute("disabled")
        .map(|v| !v.eq_ignore_ascii_case("false") && v != "0")
        .unwrap_or(false);

    let mut attrs = Vec::new();
    for attr in el.attributes() {
        attrs.push((attr.name().to_string(), attr.value().to_string()));
    }

    let mut text_parts = Vec::new();
    let mut children = Vec::new();

    for child in el.children() {
        if child.is_text() {
            if let Some(t) = child.text() {
                let trimmed = t.trim();
                if !trimmed.is_empty() {
                    text_parts.push(trimmed.to_string());
                }
            }
        } else if child.is_element() {
            let child_tag = child.tag_name().name();
            if child_tag.eq_ignore_ascii_case("link") {
                let is_css = child
                    .attribute("rel")
                    .map(|r| r.eq_ignore_ascii_case("stylesheet"))
                    .unwrap_or(true);
                if is_css {
                    if let Some(href) = child.attribute("href") {
                        linked_stylesheets.push(href.to_string());
                    }
                }
                continue;
            }
            if child_tag.eq_ignore_ascii_case("style") {
                if let Some(css_text) = child.text() {
                    inline_css.push_str(css_text);
                    inline_css.push('\n');
                }
                continue;
            }
            children.push(build_dom_node(
                child,
                next_idx,
                linked_stylesheets,
                inline_css,
            ));
        }
    }

    DomNode {
        id_index,
        tag,
        id,
        classes,
        inline_style,
        text: text_parts.join(" "),
        attrs,
        disabled,
        children,
    }
}

/// Deterministically serializes a `ParsedDocument` back into cleanly indented `.dui` XML.
pub fn serialize_dui(doc: &ParsedDocument) -> String {
    let Some(root) = &doc.root else {
        return String::new();
    };
    let mut out = String::new();
    write_node_xml(
        &mut out,
        root,
        0,
        &doc.linked_stylesheets,
        doc.inline_css.trim(),
    );
    out
}

fn write_node_xml(
    out: &mut String,
    node: &DomNode,
    depth: usize,
    root_links: &[String],
    root_inline_css: &str,
) {
    let indent = "  ".repeat(depth);
    out.push_str(&indent);
    out.push('<');
    out.push_str(&node.tag);
    for (k, v) in &node.attrs {
        if v.is_empty() && k != "src" {
            continue;
        }
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        out.push_str(&escape_xml_attr(v));
        out.push('"');
    }

    let has_root_extras = depth == 0 && (!root_links.is_empty() || !root_inline_css.is_empty());
    let has_children = !node.children.is_empty() || has_root_extras;
    let has_text = !node.text.is_empty();

    if !has_children && !has_text {
        out.push_str(" />\n");
        return;
    }

    if !has_children && has_text {
        out.push('>');
        out.push_str(&escape_xml_text(&node.text));
        out.push_str("</");
        out.push_str(&node.tag);
        out.push_str(">\n");
        return;
    }

    out.push_str(">\n");
    let child_indent = "  ".repeat(depth + 1);

    if depth == 0 {
        for href in root_links {
            out.push_str(&child_indent);
            out.push_str("<link rel=\"stylesheet\" href=\"");
            out.push_str(&escape_xml_attr(href));
            out.push_str("\" />\n");
        }
        if !root_inline_css.is_empty() {
            out.push_str(&child_indent);
            out.push_str("<style>\n");
            for line in root_inline_css.lines() {
                out.push_str(&child_indent);
                out.push_str("  ");
                out.push_str(line);
                out.push('\n');
            }
            out.push_str(&child_indent);
            out.push_str("</style>\n");
        }
    }

    if has_text {
        out.push_str(&child_indent);
        out.push_str(&escape_xml_text(&node.text));
        out.push('\n');
    }

    for child in &node.children {
        write_node_xml(out, child, depth + 1, &[], "");
    }

    out.push_str(&indent);
    out.push_str("</");
    out.push_str(&node.tag);
    out.push_str(">\n");
}

fn escape_xml_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_xml_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

pub fn find_node(root: &DomNode, idx: usize) -> Option<&DomNode> {
    if root.id_index == idx {
        return Some(root);
    }
    for c in &root.children {
        if let Some(found) = find_node(c, idx) {
            return Some(found);
        }
    }
    None
}

pub fn find_node_mut(root: &mut DomNode, idx: usize) -> Option<&mut DomNode> {
    if root.id_index == idx {
        return Some(root);
    }
    for c in &mut root.children {
        if let Some(found) = find_node_mut(c, idx) {
            return Some(found);
        }
    }
    None
}

fn find_parent_and_pos_mut(root: &mut DomNode, target_idx: usize) -> Option<(&mut DomNode, usize)> {
    if let Some(pos) = root.children.iter().position(|c| c.id_index == target_idx) {
        return Some((root, pos));
    }
    for child in &mut root.children {
        if let Some(found) = find_parent_and_pos_mut(child, target_idx) {
            return Some(found);
        }
    }
    None
}

/// Inserts a new widget into the selected container (or as a sibling after a selected leaf),
/// re-indexes the tree, and returns the new widget's `id_index`.
pub fn insert_widget(
    root: &mut DomNode,
    selected_idx: Option<usize>,
    widget: WidgetTemplate,
) -> usize {
    let mut new_node = widget.to_dom_node();
    // Sentinel marker to locate the inserted node after re-indexing
    let marker = usize::MAX;
    new_node.id_index = marker;

    let mut inserted = false;
    if let Some(sel) = selected_idx {
        let sel_is_container = find_node(root, sel).map(|n| n.is_container()).unwrap_or(false);
        if sel_is_container {
            if let Some(target) = find_node_mut(root, sel) {
                target.children.push(new_node.clone());
                inserted = true;
            }
        } else if let Some((parent, pos)) = find_parent_and_pos_mut(root, sel) {
            parent.children.insert(pos + 1, new_node.clone());
            inserted = true;
        }
    }
    if !inserted {
        root.children.push(new_node);
    }

    // Find new index while re-indexing
    fn walk_find(n: &mut DomNode, next: &mut usize, found: &mut Option<usize>) {
        if n.id_index == usize::MAX {
            *found = Some(*next);
        }
        n.id_index = *next;
        *next += 1;
        for c in &mut n.children {
            walk_find(c, next, found);
        }
    }
    let mut next = 0usize;
    let mut found = None;
    walk_find(root, &mut next, &mut found);
    found.unwrap_or(0)
}

pub fn move_node(root: &mut DomNode, node_idx: usize, delta: isize) -> Option<usize> {
    if node_idx == root.id_index {
        return None;
    }
    let (parent, pos) = find_parent_and_pos_mut(root, node_idx)?;
    let new_pos = pos as isize + delta;
    if new_pos < 0 || new_pos as usize >= parent.children.len() {
        return None;
    }
    let new_pos = new_pos as usize;
    let mut moved = parent.children.remove(pos);
    moved.id_index = usize::MAX;
    parent.children.insert(new_pos, moved);

    fn walk_find(n: &mut DomNode, next: &mut usize, found: &mut Option<usize>) {
        if n.id_index == usize::MAX {
            *found = Some(*next);
        }
        n.id_index = *next;
        *next += 1;
        for c in &mut n.children {
            walk_find(c, next, found);
        }
    }
    let mut next = 0usize;
    let mut found = None;
    walk_find(root, &mut next, &mut found);
    found
}

pub fn duplicate_node(root: &mut DomNode, node_idx: usize) -> Option<usize> {
    if node_idx == root.id_index {
        return None;
    }
    let (parent, pos) = find_parent_and_pos_mut(root, node_idx)?;
    let mut cloned = parent.children[pos].clone();
    if let Some(old_id) = cloned.id.clone() {
        let new_id = format!("{old_id}-copy");
        cloned.set_attr("id", Some(&new_id));
    }
    cloned.id_index = usize::MAX;
    parent.children.insert(pos + 1, cloned);

    fn walk_find(n: &mut DomNode, next: &mut usize, found: &mut Option<usize>) {
        if n.id_index == usize::MAX {
            *found = Some(*next);
        }
        n.id_index = *next;
        *next += 1;
        for c in &mut n.children {
            walk_find(c, next, found);
        }
    }
    let mut next = 0usize;
    let mut found = None;
    walk_find(root, &mut next, &mut found);
    found
}

pub fn delete_node(root: &mut DomNode, node_idx: usize) -> Option<usize> {
    if node_idx == root.id_index {
        return None;
    }
    let parent_idx = {
        let (parent, pos) = find_parent_and_pos_mut(root, node_idx)?;
        parent.children.remove(pos);
        parent.id_index
    };
    // Mark parent before re-indexing so we return its valid index
    if let Some(p) = find_node_mut(root, parent_idx) {
        p.id_index = usize::MAX;
    }
    fn walk_find(n: &mut DomNode, next: &mut usize, found: &mut Option<usize>) {
        if n.id_index == usize::MAX {
            *found = Some(*next);
        }
        n.id_index = *next;
        *next += 1;
        for c in &mut n.children {
            walk_find(c, next, found);
        }
    }
    let mut next = 0usize;
    let mut found = None;
    walk_find(root, &mut next, &mut found);
    found
}

/// Scans `<project_root>/assets/*.dfpg/atlas.json` (and `<dui_dir>/*.dfpg`) for 1-click FPG picking.
pub fn scan_project_fpg_sprites(
    project_root: Option<&Path>,
    dui_path: &Path,
) -> Vec<FpgSpriteOption> {
    let mut dirs = Vec::new();
    if let Some(root) = project_root {
        dirs.push(root.join("assets"));
        dirs.push(root.to_path_buf());
    }
    if let Some(parent) = dui_path.parent() {
        dirs.push(parent.to_path_buf());
    }

    let mut seen_paths = std::collections::HashSet::new();
    let mut options = Vec::new();

    for base in dirs {
        let Ok(entries) = std::fs::read_dir(&base) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() || p.extension().and_then(|e| e.to_str()) != Some("dfpg") {
                continue;
            }
            let canon = p.canonicalize().unwrap_or_else(|_| p.clone());
            if !seen_paths.insert(canon) {
                continue;
            }
            let Ok(atlas) = FpgAtlas::load(&p) else {
                continue;
            };
            let atlas_name = atlas
                .name
                .clone()
                .or_else(|| p.file_stem().and_then(|s| s.to_str()).map(|s| s.to_string()))
                .unwrap_or_else(|| "sprites".to_string());
            for g in atlas.graphs {
                let key = g.alias.clone().unwrap_or_else(|| g.id.to_string());
                let label = format!("{atlas_name} / {key} (#{})", g.id);
                options.push(FpgSpriteOption {
                    atlas_name: atlas_name.clone(),
                    key,
                    label,
                });
            }
        }
    }

    options.sort_by(|a, b| a.label.cmp(&b.label));
    options
}

/// Left Pane of Visual Builder: Collapsible DOM Hierarchy Tree + Widget Palette.
pub fn render_hierarchy_and_palette(
    ui: &mut Ui,
    doc: &mut ParsedDocument,
    selected_node: &mut Option<usize>,
    dui_path: &Path,
) -> BuilderEditResult {
    let mut res = BuilderEditResult::default();
    let total_h = ui.available_height();
    let palette_h = 152.0_f32.min(total_h * 0.38);
    let tree_h = (total_h - palette_h).max(100.0);

    // Top: Hierarchy Tree
    egui::Frame::none()
        .fill(theme::BG_PANEL)
        .stroke(Stroke::new(1.0_f32, theme::BORDER))
        .show(ui, |ui| {
            ui.set_min_height(tree_h);
            ui.set_max_height(tree_h);
            ui.vertical(|ui| {
                // Header + node manipulation buttons
                egui::Frame::none()
                    .fill(theme::BG_ELEVATED)
                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Hierarchy")
                                    .strong()
                                    .size(12.0)
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let can_mod = selected_node.map(|idx| idx > 0).unwrap_or(false);
                                    if ui
                                        .add_enabled(can_mod, egui::Button::new("Del").small())
                                        .on_hover_text("Delete selected widget")
                                        .clicked()
                                    {
                                        if let (Some(root), Some(sel)) =
                                            (&mut doc.root, *selected_node)
                                        {
                                            if let Some(new_sel) = delete_node(root, sel) {
                                                *selected_node = Some(new_sel);
                                                res.dui_changed = true;
                                                res.new_selection = Some(new_sel);
                                            }
                                        }
                                    }
                                    if ui
                                        .add_enabled(can_mod, egui::Button::new("Dup").small())
                                        .on_hover_text("Duplicate selected widget")
                                        .clicked()
                                    {
                                        if let (Some(root), Some(sel)) =
                                            (&mut doc.root, *selected_node)
                                        {
                                            if let Some(new_sel) = duplicate_node(root, sel) {
                                                *selected_node = Some(new_sel);
                                                res.dui_changed = true;
                                                res.new_selection = Some(new_sel);
                                            }
                                        }
                                    }
                                    if ui
                                        .add_enabled(can_mod, egui::Button::new("Dn").small())
                                        .on_hover_text("Move Down")
                                        .clicked()
                                    {
                                        if let (Some(root), Some(sel)) =
                                            (&mut doc.root, *selected_node)
                                        {
                                            if let Some(new_sel) = move_node(root, sel, 1) {
                                                *selected_node = Some(new_sel);
                                                res.dui_changed = true;
                                                res.new_selection = Some(new_sel);
                                            }
                                        }
                                    }
                                    if ui
                                        .add_enabled(can_mod, egui::Button::new("Up").small())
                                        .on_hover_text("Move Up")
                                        .clicked()
                                    {
                                        if let (Some(root), Some(sel)) =
                                            (&mut doc.root, *selected_node)
                                        {
                                            if let Some(new_sel) = move_node(root, sel, -1) {
                                                *selected_node = Some(new_sel);
                                                res.dui_changed = true;
                                                res.new_selection = Some(new_sel);
                                            }
                                        }
                                    }
                                },
                            );
                        });
                    });

                ScrollArea::vertical()
                    .id_salt(format!("ui_hierarchy_scroll_{}", dui_path.display()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        if let Some(root) = &doc.root {
                            render_tree_node(ui, root, selected_node, dui_path);
                        } else {
                            ui.label(
                                egui::RichText::new("No valid <ui> root")
                                    .color(theme::TEXT_MUTED)
                                    .size(11.5),
                            );
                        }
                    });
            });
        });

    // Bottom: Widget Palette
    egui::Frame::none()
        .fill(theme::BG_PANEL)
        .stroke(Stroke::new(1.0_f32, theme::BORDER))
        .inner_margin(egui::Margin::same(8.0))
        .show(ui, |ui| {
            ui.set_min_height(palette_h);
            ui.label(
                egui::RichText::new("Widget Palette")
                    .strong()
                    .size(12.0)
                    .color(theme::TEXT_PRIMARY),
            );
            ui.label(
                egui::RichText::new("Click to insert into selected container")
                    .size(10.5)
                    .color(theme::TEXT_MUTED),
            );
            ui.add_space(4.0);

            egui::Grid::new(format!("ui_palette_grid_{}", dui_path.display()))
                .num_columns(2)
                .spacing([6.0, 5.0])
                .show(ui, |ui| {
                    for (i, w) in WidgetTemplate::ALL.iter().enumerate() {
                        let btn = egui::Button::new(
                            egui::RichText::new(w.label())
                                .monospace()
                                .size(11.5)
                                .color(theme::TEXT_PRIMARY),
                        )
                        .fill(theme::BG_ELEVATED)
                        .stroke(Stroke::new(1.0_f32, theme::BORDER_STRONG))
                        .rounding(Rounding::same(5.0))
                        .min_size(egui::vec2(92.0, 24.0));
                        if ui.add(btn).clicked() {
                            if let Some(root) = &mut doc.root {
                                let new_idx = insert_widget(root, *selected_node, *w);
                                *selected_node = Some(new_idx);
                                res.dui_changed = true;
                                res.new_selection = Some(new_idx);
                            }
                        }
                        if i % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
        });

    res
}

fn render_tree_node(
    ui: &mut Ui,
    node: &DomNode,
    selected_node: &mut Option<usize>,
    dui_path: &Path,
) {
    let is_selected = *selected_node == Some(node.id_index);
    let mut job = egui::text::LayoutJob::default();
    let mono = egui::FontId::monospace(11.5);
    job.append(
        &node.tag,
        0.0,
        egui::text::TextFormat {
            font_id: mono.clone(),
            color: if is_selected {
                Color32::WHITE
            } else {
                theme::SYN_KEYWORD
            },
            ..Default::default()
        },
    );
    if let Some(id) = &node.id {
        job.append(
            &format!("#{id}"),
            0.0,
            egui::text::TextFormat {
                font_id: mono.clone(),
                color: if is_selected {
                    Color32::WHITE
                } else {
                    theme::SYN_DIVYR
                },
                ..Default::default()
            },
        );
    }
    if !node.classes.is_empty() {
        let cls = node
            .classes
            .iter()
            .take(2)
            .map(|c| format!(".{c}"))
            .collect::<String>();
        job.append(
            &cls,
            0.0,
            egui::text::TextFormat {
                font_id: mono,
                color: if is_selected {
                    Color32::from_rgb(0xE0, 0xE7, 0xFF)
                } else {
                    theme::SYN_DECORATOR
                },
                ..Default::default()
            },
        );
    }

    if node.children.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(14.0);
            if ui.selectable_label(is_selected, job).clicked() {
                *selected_node = Some(node.id_index);
            }
        });
    } else {
        let id_salt = ui.make_persistent_id(format!(
            "ui_tree_{}_{}",
            dui_path.display(),
            node.id_index
        ));
        let state = egui::collapsing_header::CollapsingState::load_with_default_open(
            ui.ctx(),
            id_salt,
            true,
        );
        let header_res = state.show_header(ui, |ui| {
            if ui.selectable_label(is_selected, job).clicked() {
                *selected_node = Some(node.id_index);
            }
        });
        header_res.body(|ui| {
            for child in &node.children {
                render_tree_node(ui, child, selected_node, dui_path);
            }
        });
    }
}

/// Right Pane of Visual Builder: Attributes, Style Target Toggle, Flexbox Layout, Box Model & Appearance.
#[allow(clippy::too_many_arguments)]
pub fn render_property_inspector(
    ui: &mut Ui,
    doc: &mut ParsedDocument,
    dcss_text: &mut String,
    has_dcss: bool,
    selected_node: Option<usize>,
    selected_computed: Option<&ComputedStyle>,
    style_target: &mut StyleTarget,
    fpg_sprites: &[FpgSpriteOption],
    dui_path: &Path,
) -> BuilderEditResult {
    let mut res = BuilderEditResult::default();

    egui::Frame::none()
        .fill(theme::BG_PANEL)
        .stroke(Stroke::new(1.0_f32, theme::BORDER))
        .show(ui, |ui| {
            ui.set_min_height(ui.available_height());
            ui.vertical(|ui| {
                // Header
                egui::Frame::none()
                    .fill(theme::BG_ELEVATED)
                    .inner_margin(egui::Margin::symmetric(8.0, 5.0))
                    .stroke(Stroke::new(1.0_f32, theme::BORDER))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new("Inspector")
                                    .strong()
                                    .size(12.0)
                                    .color(theme::TEXT_PRIMARY),
                            );
                            if let (Some(root), Some(idx)) = (&doc.root, selected_node) {
                                if let Some(n) = find_node(root, idx) {
                                    theme::badge(ui, &format!("<{}>", n.tag), theme::ACCENT_HOVER);
                                }
                            }
                        });
                    });

                let (Some(root), Some(sel_idx)) = (&mut doc.root, selected_node) else {
                    ui.add_space(16.0);
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            egui::RichText::new("Select a widget in Hierarchy or Canvas")
                                .color(theme::TEXT_MUTED)
                                .size(12.0),
                        );
                    });
                    return;
                };

                let Some(node) = find_node_mut(root, sel_idx) else {
                    return;
                };

                let computed = selected_computed.cloned().unwrap_or_default();

                ScrollArea::vertical()
                    .id_salt(format!("ui_inspector_scroll_{}", dui_path.display()))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        let inner_margin = egui::Margin::symmetric(8.0, 4.0);
                        egui::Frame::none().inner_margin(inner_margin).show(ui, |ui| {
                            // 1. ATTRIBUTES SECTION
                            ui.label(
                                egui::RichText::new("Attributes")
                                    .strong()
                                    .size(11.5)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.add_space(2.0);

                            // id
                            let mut id_val = node.id.clone().unwrap_or_default();
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("id").size(11.5).monospace());
                                if ui
                                    .add(egui::TextEdit::singleline(&mut id_val).desired_width(140.0))
                                    .changed()
                                {
                                    node.set_attr("id", Some(id_val.trim()));
                                    res.dui_changed = true;
                                }
                            });

                            // class
                            let mut cls_val = node.classes.join(" ");
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("class").size(11.5).monospace());
                                if ui
                                    .add(egui::TextEdit::singleline(&mut cls_val).desired_width(140.0))
                                    .changed()
                                {
                                    node.set_attr("class", Some(cls_val.trim()));
                                    res.dui_changed = true;
                                }
                            });

                            // text content (for leaf or text-bearing elements)
                            let tag_low = node.tag.to_ascii_lowercase();
                            if matches!(tag_low.as_str(), "label" | "button") || !node.text.is_empty() {
                                let mut txt = node.text.clone();
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new("text").size(11.5).monospace());
                                    if ui
                                        .add(egui::TextEdit::singleline(&mut txt).desired_width(150.0))
                                        .changed()
                                    {
                                        node.text = txt;
                                        res.dui_changed = true;
                                    }
                                });
                            }

                            // Widget-specific attributes
                            match tag_low.as_str() {
                                "image" => {
                                    let mut src_val =
                                        node.attr("src").unwrap_or_default().to_string();
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new("src").size(11.5).monospace());
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut src_val)
                                                    .desired_width(150.0),
                                            )
                                            .changed()
                                        {
                                            node.set_attr("src", Some(src_val.trim()));
                                            res.dui_changed = true;
                                        }
                                    });
                                    if let Some(picked) = render_fpg_picker(
                                        ui,
                                        format!("img_fpg_{}_{}", dui_path.display(), sel_idx),
                                        "Pick FPG Sprite",
                                        fpg_sprites,
                                    ) {
                                        node.set_attr("src", Some(&picked));
                                        res.dui_changed = true;
                                    }
                                }
                                "progress" | "slider" => {
                                    let fields: &[&str] = if tag_low == "slider" {
                                        &["value", "min", "max", "step"]
                                    } else {
                                        &["value", "max"]
                                    };
                                    for &f in fields {
                                        let mut v = node.attr(f).unwrap_or_default().to_string();
                                        ui.horizontal(|ui| {
                                            ui.label(egui::RichText::new(f).size(11.5).monospace());
                                            if ui
                                                .add(
                                                    egui::TextEdit::singleline(&mut v)
                                                        .desired_width(110.0),
                                                )
                                                .changed()
                                            {
                                                node.set_attr(f, Some(v.trim()));
                                                res.dui_changed = true;
                                            }
                                        });
                                    }
                                }
                                "input" => {
                                    for &f in &["value", "placeholder", "maxlength"] {
                                        let mut v = node.attr(f).unwrap_or_default().to_string();
                                        ui.horizontal(|ui| {
                                            ui.label(egui::RichText::new(f).size(11.5).monospace());
                                            if ui
                                                .add(
                                                    egui::TextEdit::singleline(&mut v)
                                                        .desired_width(130.0),
                                                )
                                                .changed()
                                            {
                                                node.set_attr(f, Some(v.trim()));
                                                res.dui_changed = true;
                                            }
                                        });
                                    }
                                }
                                _ => {}
                            }

                            // Focus Navigation attributes (collapsible)
                            egui::CollapsingHeader::new(
                                egui::RichText::new("Focus & Navigation")
                                    .size(11.5)
                                    .color(theme::TEXT_SECONDARY),
                            )
                            .id_salt(format!("nav_hdr_{}", dui_path.display()))
                            .default_open(false)
                            .show(ui, |ui| {
                                for &f in &[
                                    "tabindex",
                                    "nav-up",
                                    "nav-down",
                                    "nav-left",
                                    "nav-right",
                                ] {
                                    let mut v = node.attr(f).unwrap_or_default().to_string();
                                    ui.horizontal(|ui| {
                                        ui.label(egui::RichText::new(f).size(11.0).monospace());
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut v)
                                                    .desired_width(110.0),
                                            )
                                            .changed()
                                        {
                                            node.set_attr(f, Some(v.trim()));
                                            res.dui_changed = true;
                                        }
                                    });
                                }
                            });

                            ui.separator();

                            // 2. STYLE TARGET TOGGLE
                            ui.label(
                                egui::RichText::new("Style Target")
                                    .strong()
                                    .size(11.5)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.horizontal(|ui| {
                                ui.selectable_value(
                                    style_target,
                                    StyleTarget::Inline,
                                    egui::RichText::new("Inline style").size(11.5),
                                );
                                ui.add_enabled_ui(has_dcss, |ui| {
                                    ui.selectable_value(
                                        style_target,
                                        StyleTarget::DcssIdRule,
                                        egui::RichText::new(".dcss #id rule").size(11.5),
                                    );
                                });
                            });

                            if *style_target == StyleTarget::DcssIdRule && node.id.is_none() {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        egui::RichText::new("Node needs an #id:")
                                            .size(11.0)
                                            .color(theme::WARNING),
                                    );
                                    if ui.small_button("Assign #id").clicked() {
                                        let auto_id =
                                            format!("{}-{}", node.tag.to_ascii_lowercase(), sel_idx);
                                        node.set_attr("id", Some(&auto_id));
                                        res.dui_changed = true;
                                    }
                                });
                            }

                            let effective_target = if *style_target == StyleTarget::DcssIdRule
                                && has_dcss
                                && node.id.is_some()
                            {
                                StyleTarget::DcssIdRule
                            } else {
                                StyleTarget::Inline
                            };

                            // Helper closures to read/write the active style target
                            let inline_map = node
                                .inline_style
                                .as_deref()
                                .map(parse_inline_style_map)
                                .unwrap_or_default();

                            let read_prop = |prop: &str,
                                             dcss: &str,
                                             id: Option<&str>|
                             -> String {
                                match effective_target {
                                    StyleTarget::Inline => inline_map
                                        .iter()
                                        .find(|(k, _)| k.eq_ignore_ascii_case(prop))
                                        .map(|(_, v)| v.clone())
                                        .unwrap_or_default(),
                                    StyleTarget::DcssIdRule => id
                                        .and_then(|i| get_id_rule_property(dcss, i, prop))
                                        .unwrap_or_default(),
                                }
                            };

                            let write_prop = |node: &mut DomNode,
                                                  dcss: &mut String,
                                                  res: &mut BuilderEditResult,
                                                  prop: &str,
                                                  val: Option<&str>| {
                                match effective_target {
                                    StyleTarget::Inline => {
                                        let next = set_inline_style_property(
                                            node.inline_style.as_deref(),
                                            prop,
                                            val,
                                        );
                                        node.set_attr("style", next.as_deref());
                                        res.dui_changed = true;
                                    }
                                    StyleTarget::DcssIdRule => {
                                        if let Some(id) = node.id.as_deref() {
                                            *dcss = upsert_dcss_id_rule(dcss, id, prop, val);
                                            res.dcss_changed = true;
                                        }
                                    }
                                }
                            };

                            ui.separator();

                            // 3. VISUAL LAYOUT (Flexbox & Positioning)
                            ui.label(
                                egui::RichText::new("Layout (Flexbox & Position)")
                                    .strong()
                                    .size(11.5)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.add_space(2.0);

                            // display
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("display").size(11.0).monospace());
                                for (lbl, val, is_cur) in [
                                    ("flex", "flex", computed.display == DisplayMode::Flex),
                                    ("none", "none", computed.display == DisplayMode::None),
                                ] {
                                    if seg_btn(ui, lbl, is_cur) {
                                        write_prop(node, dcss_text, &mut res, "display", Some(val));
                                    }
                                }
                            });

                            // flex-direction
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("dir").size(11.0).monospace());
                                for (lbl, val, is_cur) in [
                                    ("row", "row", computed.flex_direction == FlexDir::Row),
                                    ("col", "column", computed.flex_direction == FlexDir::Column),
                                ] {
                                    if seg_btn(ui, lbl, is_cur) {
                                        write_prop(
                                            node,
                                            dcss_text,
                                            &mut res,
                                            "flex-direction",
                                            Some(val),
                                        );
                                    }
                                }
                            });

                            // justify-content
                            ui.horizontal_wrapped(|ui| {
                                ui.label(egui::RichText::new("justify").size(11.0).monospace());
                                for (lbl, val, is_cur) in [
                                    ("start", "flex-start", computed.justify_content == Justify::FlexStart),
                                    ("center", "center", computed.justify_content == Justify::Center),
                                    ("end", "flex-end", computed.justify_content == Justify::FlexEnd),
                                    ("between", "space-between", computed.justify_content == Justify::SpaceBetween),
                                    ("around", "space-around", computed.justify_content == Justify::SpaceAround),
                                ] {
                                    if seg_btn(ui, lbl, is_cur) {
                                        write_prop(
                                            node,
                                            dcss_text,
                                            &mut res,
                                            "justify-content",
                                            Some(val),
                                        );
                                    }
                                }
                            });

                            // align-items
                            ui.horizontal_wrapped(|ui| {
                                ui.label(egui::RichText::new("align").size(11.0).monospace());
                                for (lbl, val, is_cur) in [
                                    ("stretch", "stretch", computed.align_items == Align::Stretch),
                                    ("start", "flex-start", computed.align_items == Align::FlexStart),
                                    ("center", "center", computed.align_items == Align::Center),
                                    ("end", "flex-end", computed.align_items == Align::FlexEnd),
                                ] {
                                    if seg_btn(ui, lbl, is_cur) {
                                        write_prop(
                                            node,
                                            dcss_text,
                                            &mut res,
                                            "align-items",
                                            Some(val),
                                        );
                                    }
                                }
                            });

                            // flex-wrap & position
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("wrap").size(11.0).monospace());
                                for (lbl, val, is_cur) in [
                                    ("nowrap", "nowrap", computed.flex_wrap == FlexWrapMode::NoWrap),
                                    ("wrap", "wrap", computed.flex_wrap == FlexWrapMode::Wrap),
                                ] {
                                    if seg_btn(ui, lbl, is_cur) {
                                        write_prop(node, dcss_text, &mut res, "flex-wrap", Some(val));
                                    }
                                }
                            });

                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("pos").size(11.0).monospace());
                                for (lbl, val, is_cur) in [
                                    ("rel", "relative", computed.position == PositionMode::Relative),
                                    ("abs", "absolute", computed.position == PositionMode::Absolute),
                                ] {
                                    if seg_btn(ui, lbl, is_cur) {
                                        write_prop(node, dcss_text, &mut res, "position", Some(val));
                                    }
                                }
                            });

                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("overflow").size(11.0).monospace());
                                for (lbl, val, is_cur) in [
                                    ("vis", "visible", computed.overflow == Overflow::Visible),
                                    ("hid", "hidden", computed.overflow == Overflow::Hidden),
                                    ("scroll", "scroll", computed.overflow == Overflow::Scroll),
                                ] {
                                    if seg_btn(ui, lbl, is_cur) {
                                        write_prop(node, dcss_text, &mut res, "overflow", Some(val));
                                    }
                                }
                            });

                            // Compact sizing & inset inputs
                            ui.add_space(3.0);
                            for row_props in [
                                [("W", "width"), ("H", "height")],
                                [("Gap", "gap"), ("Z", "z-index")],
                                [("Top", "top"), ("Left", "left")],
                                [("Right", "right"), ("Bot", "bottom")],
                            ] {
                                ui.horizontal(|ui| {
                                    for (lbl, prop) in row_props {
                                        ui.label(egui::RichText::new(lbl).size(11.0).monospace());
                                        let mut cur = read_prop(prop, dcss_text, node.id.as_deref());
                                        if ui
                                            .add(
                                                egui::TextEdit::singleline(&mut cur)
                                                    .desired_width(66.0)
                                                    .hint_text("auto"),
                                            )
                                            .changed()
                                        {
                                            let next_val = if cur.trim().is_empty() {
                                                None
                                            } else {
                                                Some(cur.as_str())
                                            };
                                            write_prop(node, dcss_text, &mut res, prop, next_val);
                                        }
                                    }
                                });
                            }

                            ui.separator();

                            // 4. BOX MODEL & APPEARANCE
                            ui.label(
                                egui::RichText::new("Box Model & Appearance")
                                    .strong()
                                    .size(11.5)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.add_space(2.0);

                            for (lbl, prop, hint) in [
                                ("padding", "padding", "e.g. 6px 12px"),
                                ("margin", "margin", "e.g. 4px"),
                                ("border-w", "border-width", "e.g. 1px"),
                                ("radius", "border-radius", "e.g. 6px"),
                                ("font-sz", "font-size", "e.g. 13px"),
                            ] {
                                let mut cur = read_prop(prop, dcss_text, node.id.as_deref());
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(lbl).size(11.0).monospace());
                                    if ui
                                        .add(
                                            egui::TextEdit::singleline(&mut cur)
                                                .desired_width(120.0)
                                                .hint_text(hint),
                                        )
                                        .changed()
                                    {
                                        let next_val = if cur.trim().is_empty() {
                                            None
                                        } else {
                                            Some(cur.as_str())
                                        };
                                        write_prop(node, dcss_text, &mut res, prop, next_val);
                                    }
                                });
                            }

                            // opacity slider
                            let mut op = computed.opacity;
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("opacity").size(11.0).monospace());
                                if ui
                                    .add(
                                        egui::Slider::new(&mut op, 0.0..=1.0)
                                            .max_decimals(2),
                                    )
                                    .changed()
                                {
                                    let val = format!("{op:.2}");
                                    write_prop(node, dcss_text, &mut res, "opacity", Some(&val));
                                }
                            });

                            // text-align
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("text-align").size(11.0).monospace());
                                for (lbl, val, is_cur) in [
                                    ("L", "left", computed.text_align == TextAlign::Left),
                                    ("C", "center", computed.text_align == TextAlign::Center),
                                    ("R", "right", computed.text_align == TextAlign::Right),
                                ] {
                                    if seg_btn(ui, lbl, is_cur) {
                                        write_prop(node, dcss_text, &mut res, "text-align", Some(val));
                                    }
                                }
                            });

                            // Color pickers
                            for (lbl, prop, cur_col) in [
                                ("bg-color", "background-color", computed.background_color),
                                ("color", "color", computed.color),
                                ("border-col", "border-color", computed.border_color),
                            ] {
                                let mut c = cur_col;
                                ui.horizontal(|ui| {
                                    ui.label(egui::RichText::new(lbl).size(11.0).monospace());
                                    if ui.color_edit_button_srgba(&mut c).changed() {
                                        let hex = color_to_hex(c);
                                        write_prop(node, dcss_text, &mut res, prop, Some(&hex));
                                    }
                                    ui.label(
                                        egui::RichText::new(color_to_hex(c))
                                            .monospace()
                                            .size(10.5)
                                            .color(theme::TEXT_MUTED),
                                    );
                                    if ui.small_button("x").on_hover_text("Clear property").clicked() {
                                        write_prop(node, dcss_text, &mut res, prop, None);
                                    }
                                });
                            }

                            // background-image + FPG sprite picker + 9-slice
                            let mut bg_img =
                                read_prop("background-image", dcss_text, node.id.as_deref());
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("bg-image").size(11.0).monospace());
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut bg_img)
                                            .desired_width(125.0)
                                            .hint_text("fpg(...) or url(...)"),
                                    )
                                    .changed()
                                {
                                    let next_val = if bg_img.trim().is_empty() {
                                        None
                                    } else {
                                        Some(bg_img.as_str())
                                    };
                                    write_prop(
                                        node,
                                        dcss_text,
                                        &mut res,
                                        "background-image",
                                        next_val,
                                    );
                                }
                            });
                            if let Some(picked) = render_fpg_picker(
                                ui,
                                format!("bg_fpg_{}_{}", dui_path.display(), sel_idx),
                                "Pick BG FPG Sprite",
                                fpg_sprites,
                            ) {
                                write_prop(
                                    node,
                                    dcss_text,
                                    &mut res,
                                    "background-image",
                                    Some(&picked),
                                );
                            }

                            let mut bg_slice =
                                read_prop("background-slice", dcss_text, node.id.as_deref());
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("9-slice").size(11.0).monospace());
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut bg_slice)
                                            .desired_width(110.0)
                                            .hint_text("e.g. 8 8 8 8"),
                                    )
                                    .changed()
                                {
                                    let next_val = if bg_slice.trim().is_empty() {
                                        None
                                    } else {
                                        Some(bg_slice.as_str())
                                    };
                                    write_prop(
                                        node,
                                        dcss_text,
                                        &mut res,
                                        "background-slice",
                                        next_val,
                                    );
                                }
                            });

                            // transition
                            let mut trans =
                                read_prop("transition", dcss_text, node.id.as_deref());
                            ui.horizontal(|ui| {
                                ui.label(egui::RichText::new("transition").size(11.0).monospace());
                                if ui
                                    .add(
                                        egui::TextEdit::singleline(&mut trans)
                                            .desired_width(115.0)
                                            .hint_text("all 150ms ease-out"),
                                    )
                                    .changed()
                                {
                                    let next_val = if trans.trim().is_empty() {
                                        None
                                    } else {
                                        Some(trans.as_str())
                                    };
                                    write_prop(node, dcss_text, &mut res, "transition", next_val);
                                }
                                if ui
                                    .small_button("150ms")
                                    .on_hover_text("Apply smooth 150ms ease-out transition")
                                    .clicked()
                                {
                                    write_prop(
                                        node,
                                        dcss_text,
                                        &mut res,
                                        "transition",
                                        Some("all 150ms ease-out"),
                                    );
                                }
                            });
                        });
                    });
            });
        });

    res
}

fn seg_btn(ui: &mut Ui, label: &str, active: bool) -> bool {
    let btn = egui::Button::new(
        egui::RichText::new(label)
            .size(10.5)
            .color(if active {
                Color32::WHITE
            } else {
                theme::TEXT_SECONDARY
            }),
    )
    .fill(if active {
        theme::ACCENT
    } else {
        theme::BG_ELEVATED
    })
    .rounding(Rounding::same(4.0))
    .min_size(egui::vec2(24.0, 18.0));
    ui.add(btn).clicked()
}

fn render_fpg_picker(
    ui: &mut Ui,
    id_salt: String,
    placeholder: &str,
    sprites: &[FpgSpriteOption],
) -> Option<String> {
    if sprites.is_empty() {
        return None;
    }
    let mut picked = None;
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(egui::RichText::new(placeholder).size(11.0).color(theme::INFO))
        .width(180.0)
        .show_ui(ui, |ui| {
            for sp in sprites {
                if ui.selectable_label(false, &sp.label).clicked() {
                    picked = Some(format!("fpg('{}', '{}')", sp.atlas_name, sp.key));
                }
            }
        });
    picked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_visual_builder_xml_roundtrip_and_tree_ops() {
        let xml = r#"<ui>
  <link rel="stylesheet" href="hud.dcss" />
  <box id="bar" class="row">
    <label id="title">Score &amp; Lives</label>
    <button id="btn-go" tabindex="0">Play</button>
  </box>
</ui>
"#;
        let mut doc = parse_dui(xml).expect("parse ok");
        let root = doc.root.as_mut().unwrap();

        // Insert a slider inside #bar (index 1 is #bar)
        let slider_idx = insert_widget(root, Some(1), WidgetTemplate::Slider);
        assert_eq!(find_node(root, slider_idx).unwrap().tag, "slider");

        // Duplicate #btn-go (index 3)
        let dup_idx = duplicate_node(root, 3).expect("dup ok");
        assert_eq!(
            find_node(root, dup_idx).unwrap().id.as_deref(),
            Some("btn-go-copy")
        );

        // Move duplicated button up
        let moved_idx = move_node(root, dup_idx, -1).expect("move up ok");
        assert_eq!(
            find_node(root, moved_idx).unwrap().id.as_deref(),
            Some("btn-go-copy")
        );

        // Serialize and re-parse deterministically
        let serialized = serialize_dui(&doc);
        assert!(serialized.contains("<link rel=\"stylesheet\" href=\"hud.dcss\" />"));
        assert!(serialized.contains("Score &amp; Lives"));
        assert!(serialized.contains("id=\"btn-go-copy\""));
        assert!(serialized.contains("<slider "));

        let reparsed = parse_dui(&serialized).expect("reparse ok");
        assert_eq!(reparsed.linked_stylesheets, vec!["hud.dcss".to_string()]);
        let rbar = &reparsed.root.as_ref().unwrap().children[0];
        assert_eq!(rbar.children.len(), 4);
        assert_eq!(rbar.children[0].text, "Score & Lives");
        assert_eq!(rbar.children[1].id.as_deref(), Some("btn-go-copy"));

        // Delete the duplicated button and verify count drops back to 3
        let mut reparsed_mut = reparsed;
        let del_target = reparsed_mut.root.as_ref().unwrap().children[0].children[1].id_index;
        let fallback_sel = delete_node(reparsed_mut.root.as_mut().unwrap(), del_target);
        assert!(fallback_sel.is_some());
        assert_eq!(reparsed_mut.root.as_ref().unwrap().children[0].children.len(), 3);
    }

    #[test]
    fn test_insert_widget_sibling_when_leaf_selected() {
        let xml = "<ui><box id=\"root-box\"><label id=\"l1\">Hi</label></box></ui>";
        let mut doc = parse_dui(xml).unwrap();
        let root = doc.root.as_mut().unwrap();
        // index 2 is <label id="l1"> (a leaf)
        let new_idx = insert_widget(root, Some(2), WidgetTemplate::Input);
        let box_node = &root.children[0];
        assert_eq!(box_node.children.len(), 2);
        assert_eq!(box_node.children[1].tag, "input");
        assert_eq!(box_node.children[1].id_index, new_idx);
    }
}
