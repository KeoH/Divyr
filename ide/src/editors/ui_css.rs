use std::collections::HashMap;

use egui::Color32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CssDiagnostic {
    pub line: usize,
    pub col: usize,
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LengthVal {
    Auto,
    Px(f32),
    /// Percentage in `0.0..=100.0` (e.g., `50%` -> `Percent(50.0)`).
    Percent(f32),
    /// Viewport width percentage in `0.0..=100.0`.
    Vw(f32),
    /// Viewport height percentage in `0.0..=100.0`.
    Vh(f32),
}

impl Default for LengthVal {
    fn default() -> Self {
        Self::Auto
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DisplayMode {
    #[default]
    Flex,
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PositionMode {
    #[default]
    Relative,
    Absolute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexDir {
    Row,
    RowReverse,
    #[default]
    Column,
    ColumnReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Justify {
    #[default]
    FlexStart,
    Center,
    FlexEnd,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Stretch,
    FlexStart,
    Center,
    FlexEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AlignSelf {
    #[default]
    Auto,
    Stretch,
    FlexStart,
    Center,
    FlexEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FlexWrapMode {
    #[default]
    NoWrap,
    Wrap,
    WrapReverse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Visibility {
    #[default]
    Visible,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Overflow {
    #[default]
    Visible,
    Hidden,
    Scroll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PointerEvents {
    #[default]
    Auto,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum BgImage {
    #[default]
    None,
    Url(String),
    Fpg { atlas: String, key: String },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edges<T> {
    pub top: T,
    pub right: T,
    pub bottom: T,
    pub left: T,
}

impl<T: Copy> Edges<T> {
    pub fn all(v: T) -> Self {
        Self {
            top: v,
            right: v,
            bottom: v,
            left: v,
        }
    }
}

impl Default for Edges<LengthVal> {
    fn default() -> Self {
        Self::all(LengthVal::Px(0.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BorderRadius {
    pub nw: f32,
    pub ne: f32,
    pub se: f32,
    pub sw: f32,
}

impl BorderRadius {
    pub fn same(r: f32) -> Self {
        Self {
            nw: r,
            ne: r,
            se: r,
            sw: r,
        }
    }

    pub fn to_egui_rounding(self, scale: f32) -> egui::Rounding {
        egui::Rounding {
            nw: (self.nw * scale).max(0.0),
            ne: (self.ne * scale).max(0.0),
            se: (self.se * scale).max(0.0),
            sw: (self.sw * scale).max(0.0),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComputedStyle {
    pub display: DisplayMode,
    pub position: PositionMode,
    pub top: LengthVal,
    pub right: LengthVal,
    pub bottom: LengthVal,
    pub left: LengthVal,
    pub width: LengthVal,
    pub height: LengthVal,
    pub min_width: LengthVal,
    pub max_width: LengthVal,
    pub min_height: LengthVal,
    pub max_height: LengthVal,

    pub flex_direction: FlexDir,
    pub justify_content: Justify,
    pub align_items: Align,
    pub align_self: AlignSelf,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: LengthVal,
    pub flex_wrap: FlexWrapMode,
    pub row_gap: LengthVal,
    pub column_gap: LengthVal,

    pub margin: Edges<LengthVal>,
    pub padding: Edges<LengthVal>,

    pub border_width: f32,
    pub border_color: Color32,
    pub border_radius: BorderRadius,

    pub background_color: Color32,
    pub background_image: BgImage,
    /// `[top, right, bottom, left]` 9-slice insets in source pixels.
    pub background_slice: Option<[u32; 4]>,

    pub color: Color32,
    pub font_size: f32,
    pub font_family: Option<String>,
    pub text_align: TextAlign,

    pub opacity: f32,
    pub visibility: Visibility,
    pub overflow: Overflow,
    pub pointer_events: PointerEvents,
    pub z_index: i32,
    pub transition: Option<String>,
}

impl Default for ComputedStyle {
    fn default() -> Self {
        Self {
            display: DisplayMode::Flex,
            position: PositionMode::Relative,
            top: LengthVal::Auto,
            right: LengthVal::Auto,
            bottom: LengthVal::Auto,
            left: LengthVal::Auto,
            width: LengthVal::Auto,
            height: LengthVal::Auto,
            min_width: LengthVal::Auto,
            max_width: LengthVal::Auto,
            min_height: LengthVal::Auto,
            max_height: LengthVal::Auto,
            flex_direction: FlexDir::Column,
            justify_content: Justify::FlexStart,
            align_items: Align::Stretch,
            align_self: AlignSelf::Auto,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: LengthVal::Auto,
            flex_wrap: FlexWrapMode::NoWrap,
            row_gap: LengthVal::Px(0.0),
            column_gap: LengthVal::Px(0.0),
            margin: Edges::all(LengthVal::Px(0.0)),
            padding: Edges::all(LengthVal::Px(0.0)),
            border_width: 0.0,
            border_color: Color32::TRANSPARENT,
            border_radius: BorderRadius::default(),
            background_color: Color32::TRANSPARENT,
            background_image: BgImage::None,
            background_slice: None,
            color: Color32::from_rgb(0xF8, 0xFA, 0xFC),
            font_size: 14.0,
            font_family: None,
            text_align: TextAlign::Left,
            opacity: 1.0,
            visibility: Visibility::Visible,
            overflow: Overflow::Visible,
            pointer_events: PointerEvents::Auto,
            z_index: 0,
            transition: None,
        }
    }
}

impl ComputedStyle {
    /// Creates an initial style inheriting inheritable properties from `parent`
    /// and applying minimal UA defaults for the element's `tag`.
    pub fn initial_for_tag(tag: &str, parent: Option<&ComputedStyle>) -> Self {
        let mut s = Self::default();
        if let Some(p) = parent {
            s.color = p.color;
            s.font_size = p.font_size;
            s.font_family = p.font_family.clone();
            s.text_align = p.text_align;
            s.visibility = p.visibility;
            s.pointer_events = p.pointer_events;
        }
        match tag.to_ascii_lowercase().as_str() {
            "ui" => {
                s.width = LengthVal::Percent(100.0);
                s.height = LengthVal::Percent(100.0);
                s.flex_direction = FlexDir::Column;
            }
            "button" => {
                s.flex_direction = FlexDir::Row;
                s.justify_content = Justify::Center;
                s.align_items = Align::Center;
                s.text_align = TextAlign::Center;
                s.padding = Edges {
                    top: LengthVal::Px(4.0),
                    right: LengthVal::Px(10.0),
                    bottom: LengthVal::Px(4.0),
                    left: LengthVal::Px(10.0),
                };
                s.background_color = Color32::from_rgb(0x2B, 0x35, 0x4A);
                s.border_width = 1.0;
                s.border_color = Color32::from_rgb(0x47, 0x55, 0x69);
                s.border_radius = BorderRadius::same(4.0);
            }
            "progress" => {
                s.height = LengthVal::Px(10.0);
                s.min_width = LengthVal::Px(40.0);
                s.background_color = Color32::from_rgb(0x1E, 0x29, 0x3B);
                s.border_radius = BorderRadius::same(3.0);
                s.overflow = Overflow::Hidden;
            }
            "input" => {
                s.min_width = LengthVal::Px(80.0);
                s.padding = Edges {
                    top: LengthVal::Px(4.0),
                    right: LengthVal::Px(8.0),
                    bottom: LengthVal::Px(4.0),
                    left: LengthVal::Px(8.0),
                };
                s.background_color = Color32::from_rgb(0x0F, 0x17, 0x2A);
                s.border_width = 1.0;
                s.border_color = Color32::from_rgb(0x33, 0x41, 0x55);
                s.border_radius = BorderRadius::same(4.0);
                s.overflow = Overflow::Hidden;
            }
            "slider" => {
                s.height = LengthVal::Px(14.0);
                s.min_width = LengthVal::Px(80.0);
                s.background_color = Color32::from_rgb(0x1E, 0x29, 0x3B);
                s.border_radius = BorderRadius::same(4.0);
            }
            "scroll" => {
                s.flex_direction = FlexDir::Column;
                s.overflow = Overflow::Scroll;
                s.min_height = LengthVal::Px(40.0);
            }
            _ => {}
        }
        s
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Combinator {
    Descendant,
    Child,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SimpleSelector {
    pub tag: Option<String>,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub pseudo_classes: Vec<String>,
    pub pseudo_element: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComplexSelector {
    pub parts: Vec<SimpleSelector>,
    pub combinators: Vec<Combinator>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Specificity(pub u32, pub u32, pub u32);

impl ComplexSelector {
    pub fn specificity(&self) -> Specificity {
        let mut ids = 0u32;
        let mut classes = 0u32;
        let mut tags = 0u32;
        for part in &self.parts {
            if part.id.is_some() {
                ids += 1;
            }
            classes += part.classes.len() as u32;
            classes += part.pseudo_classes.len() as u32;
            if let Some(t) = &part.tag {
                if t != "*" {
                    tags += 1;
                }
            }
            if part.pseudo_element.is_some() {
                tags += 1;
            }
        }
        Specificity(ids, classes, tags)
    }

    pub fn pseudo_element(&self) -> Option<&str> {
        self.parts.last().and_then(|p| p.pseudo_element.as_deref())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    pub property: String,
    pub value: String,
    pub line: usize,
    pub col: usize,
}

#[derive(Debug, Clone)]
pub struct CssRule {
    pub selectors: Vec<ComplexSelector>,
    pub declarations: Vec<Declaration>,
    pub order: usize,
}

#[derive(Debug, Clone, Default)]
pub struct Stylesheet {
    pub rules: Vec<CssRule>,
    pub root_vars: HashMap<String, String>,
    pub diagnostics: Vec<CssDiagnostic>,
}

#[derive(Debug, Clone)]
pub struct ElementMatchInfo<'a> {
    pub tag: &'a str,
    pub id: Option<&'a str>,
    pub classes: &'a [String],
    pub hovered: bool,
    pub active: bool,
    pub focused: bool,
    pub disabled: bool,
    pub is_root: bool,
}

impl Stylesheet {
    pub fn parse(source: &str) -> Self {
        let mut sheet = Stylesheet::default();
        let cleaned = strip_comments_preserving_newlines(source);
        let bytes = cleaned.as_bytes();
        let len = bytes.len();
        let mut i = 0usize;
        let mut order = 0usize;

        while i < len {
            skip_ws(bytes, &mut i);
            if i >= len {
                break;
            }

            // Skip at-rules gracefully (e.g., @charset, @import, @media)
            if bytes[i] == b'@' {
                let start = i;
                while i < len && bytes[i] != b';' && bytes[i] != b'{' {
                    i += 1;
                }
                if i < len && bytes[i] == b'{' {
                    let mut depth = 1usize;
                    i += 1;
                    while i < len && depth > 0 {
                        if bytes[i] == b'{' {
                            depth += 1;
                        } else if bytes[i] == b'}' {
                            depth -= 1;
                        }
                        i += 1;
                    }
                } else if i < len && bytes[i] == b';' {
                    i += 1;
                } else {
                    let (line, col) = byte_to_line_col(&cleaned, start);
                    sheet.diagnostics.push(CssDiagnostic {
                        line,
                        col,
                        message: "Unterminated @-rule".to_string(),
                    });
                }
                continue;
            }

            let sel_start = i;
            while i < len && bytes[i] != b'{' && bytes[i] != b'}' {
                i += 1;
            }
            if i >= len {
                let tail = cleaned[sel_start..].trim();
                if !tail.is_empty() {
                    let (line, col) = byte_to_line_col(&cleaned, sel_start);
                    sheet.diagnostics.push(CssDiagnostic {
                        line,
                        col,
                        message: format!("Expected '{{' after selector '{tail}'"),
                    });
                }
                break;
            }
            if bytes[i] == b'}' {
                let (line, col) = byte_to_line_col(&cleaned, i);
                sheet.diagnostics.push(CssDiagnostic {
                    line,
                    col,
                    message: "Unexpected '}'".to_string(),
                });
                i += 1;
                continue;
            }

            let raw_selector = cleaned[sel_start..i].trim();
            i += 1; // consume '{'
            let body_start = i;
            let mut depth = 1usize;
            while i < len && depth > 0 {
                match bytes[i] {
                    b'"' | b'\'' => {
                        let q = bytes[i];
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
                    }
                    b'{' => {
                        depth += 1;
                        i += 1;
                    }
                    b'}' => {
                        depth -= 1;
                        if depth > 0 {
                            i += 1;
                        }
                    }
                    _ => i += 1,
                }
            }
            let body_end = i;
            if i < len && bytes[i] == b'}' {
                i += 1;
            } else {
                let (line, col) = byte_to_line_col(&cleaned, body_start.saturating_sub(1));
                sheet.diagnostics.push(CssDiagnostic {
                    line,
                    col,
                    message: "Unclosed '{' block".to_string(),
                });
            }

            let mut selectors = Vec::new();
            for part in raw_selector.split(',') {
                let trimmed = part.trim();
                if trimmed.is_empty() {
                    continue;
                }
                match parse_complex_selector(trimmed) {
                    Ok(sel) => selectors.push(sel),
                    Err(msg) => {
                        let (line, col) = byte_to_line_col(&cleaned, sel_start);
                        sheet.diagnostics.push(CssDiagnostic { line, col, message: msg });
                    }
                }
            }

            let declarations = parse_declarations(
                &cleaned[body_start..body_end],
                &cleaned,
                body_start,
                &mut sheet.diagnostics,
            );

            // Extract :root custom properties into root_vars
            let is_root_rule = selectors.iter().any(|s| {
                s.parts.len() == 1
                    && s.parts[0]
                        .pseudo_classes
                        .iter()
                        .any(|pc| pc.eq_ignore_ascii_case("root"))
            });
            if is_root_rule {
                for decl in &declarations {
                    if decl.property.starts_with("--") {
                        sheet
                            .root_vars
                            .insert(decl.property.clone(), decl.value.clone());
                    }
                }
            }

            if !selectors.is_empty() {
                sheet.rules.push(CssRule {
                    selectors,
                    declarations,
                    order,
                });
                order += 1;
            }
        }

        sheet
    }

    pub fn resolve_style(
        &self,
        chain: &[ElementMatchInfo<'_>],
        inline_style: Option<&str>,
        parent_style: Option<&ComputedStyle>,
        pseudo_element: Option<&str>,
    ) -> ComputedStyle {
        let Some(target) = chain.last() else {
            return ComputedStyle::default();
        };
        let mut style = if pseudo_element.is_some() {
            let mut ps = ComputedStyle::default();
            if let Some(p) = parent_style {
                ps.color = p.color;
                ps.font_size = p.font_size;
            }
            ps
        } else {
            ComputedStyle::initial_for_tag(target.tag, parent_style)
        };

        // Collect all matching rules with their highest matching selector specificity
        let mut matched: Vec<(Specificity, usize, &[Declaration])> = Vec::new();
        for rule in &self.rules {
            let mut best: Option<Specificity> = None;
            for sel in &rule.selectors {
                if sel.pseudo_element() != pseudo_element {
                    continue;
                }
                if selector_matches_chain(sel, chain) {
                    let spec = sel.specificity();
                    if best.map(|b| spec > b).unwrap_or(true) {
                        best = Some(spec);
                    }
                }
            }
            if let Some(spec) = best {
                matched.push((spec, rule.order, &rule.declarations));
            }
        }

        matched.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        // Build effective variable table (:root + matching rules + inline)
        let mut vars = self.root_vars.clone();
        for (_, _, decls) in &matched {
            for d in *decls {
                if d.property.starts_with("--") {
                    vars.insert(d.property.clone(), d.value.clone());
                }
            }
        }

        let inline_decls = inline_style
            .filter(|_| pseudo_element.is_none())
            .map(|raw| {
                let mut ignored = Vec::new();
                parse_declarations(raw, raw, 0, &mut ignored)
            })
            .unwrap_or_default();

        for d in &inline_decls {
            if d.property.starts_with("--") {
                vars.insert(d.property.clone(), d.value.clone());
            }
        }

        // Apply declarations in cascade order
        for (_, _, decls) in &matched {
            for d in *decls {
                if !d.property.starts_with("--") {
                    let resolved = resolve_css_vars(&d.value, &vars, 0);
                    apply_declaration(&mut style, &d.property, &resolved);
                }
            }
        }

        for d in &inline_decls {
            if !d.property.starts_with("--") {
                let resolved = resolve_css_vars(&d.value, &vars, 0);
                apply_declaration(&mut style, &d.property, &resolved);
            }
        }

        style
    }
}

/// Parses an inline `style="..."` string into ordered `(property, value)` pairs.
pub fn parse_inline_style_map(raw: &str) -> Vec<(String, String)> {
    let mut ignored = Vec::new();
    let decls = parse_declarations(raw, raw, 0, &mut ignored);
    let mut out: Vec<(String, String)> = Vec::new();
    for d in decls {
        if let Some(existing) = out
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(&d.property))
        {
            existing.1 = d.value;
        } else {
            out.push((d.property, d.value));
        }
    }
    out
}

/// Formats ordered `(property, value)` pairs back into a clean inline `style="..."` string.
pub fn format_inline_style_map(entries: &[(String, String)]) -> String {
    entries
        .iter()
        .filter(|(k, v)| !k.trim().is_empty() && !v.trim().is_empty())
        .map(|(k, v)| format!("{}: {};", k.trim(), v.trim()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Sets, updates, or removes a CSS property on an inline `style` attribute string.
pub fn set_inline_style_property(
    raw: Option<&str>,
    property: &str,
    value: Option<&str>,
) -> Option<String> {
    let prop_norm = if property.starts_with("--") {
        property.trim().to_string()
    } else {
        property.trim().to_ascii_lowercase()
    };
    let mut entries = raw.map(parse_inline_style_map).unwrap_or_default();
    let val_clean = value.map(|v| v.trim()).filter(|v| !v.is_empty());

    if let Some(v) = val_clean {
        if let Some(existing) = entries
            .iter_mut()
            .find(|(k, _)| k.eq_ignore_ascii_case(&prop_norm))
        {
            existing.1 = v.to_string();
        } else {
            entries.push((prop_norm, v.to_string()));
        }
    } else {
        entries.retain(|(k, _)| !k.eq_ignore_ascii_case(&prop_norm));
    }

    if entries.is_empty() {
        None
    } else {
        Some(format_inline_style_map(&entries))
    }
}

/// Reads the raw declared value for `property` in an exact `#<id> { ... }` rule.
pub fn get_id_rule_property(dcss: &str, id: &str, property: &str) -> Option<String> {
    let sheet = Stylesheet::parse(dcss);
    let mut found = None;
    for rule in &sheet.rules {
        let exact = rule.selectors.len() == 1
            && rule.selectors[0].parts.len() == 1
            && rule.selectors[0].parts[0].tag.is_none()
            && rule.selectors[0].parts[0].classes.is_empty()
            && rule.selectors[0].parts[0].pseudo_classes.is_empty()
            && rule.selectors[0].parts[0].pseudo_element.is_none()
            && rule.selectors[0].parts[0].id.as_deref() == Some(id);
        if exact {
            for d in &rule.declarations {
                if d.property.eq_ignore_ascii_case(property) {
                    found = Some(d.value.clone());
                }
            }
        }
    }
    found
}

/// Creates or updates a declaration inside an exact `#<id> { ... }` rule in `.dcss` source,
/// preserving surrounding comments and unrelated rules.
pub fn upsert_dcss_id_rule(dcss: &str, id: &str, property: &str, value: Option<&str>) -> String {
    let target_selector = format!("#{id}");
    let prop_norm = if property.starts_with("--") {
        property.trim().to_string()
    } else {
        property.trim().to_ascii_lowercase()
    };
    let val_clean = value.map(|v| v.trim()).filter(|v| !v.is_empty());

    // Locate the last exact `#id { ... }` rule block in the raw source (preserving comments)
    let bytes = dcss.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut match_body_span: Option<(usize, usize)> = None;

    while i < len {
        // Skip comments and whitespace
        while i < len {
            if bytes[i].is_ascii_whitespace() {
                i += 1;
            } else if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(len);
            } else {
                break;
            }
        }
        if i >= len {
            break;
        }
        let sel_start = i;
        while i < len && bytes[i] != b'{' && bytes[i] != b'}' {
            if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                i += 2;
                while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(len);
            } else {
                i += 1;
            }
        }
        if i >= len || bytes[i] != b'{' {
            if i < len {
                i += 1;
            }
            continue;
        }
        let sel_text = strip_comments_preserving_newlines(&dcss[sel_start..i]);
        let sel_trimmed = sel_text.trim();
        i += 1; // consume '{'
        let body_start = i;
        let mut depth = 1usize;
        while i < len && depth > 0 {
            match bytes[i] {
                b'"' | b'\'' => {
                    let q = bytes[i];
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
                }
                b'/' if i + 1 < len && bytes[i + 1] == b'*' => {
                    i += 2;
                    while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                        i += 1;
                    }
                    i = (i + 2).min(len);
                }
                b'{' => {
                    depth += 1;
                    i += 1;
                }
                b'}' => {
                    depth -= 1;
                    if depth > 0 {
                        i += 1;
                    }
                }
                _ => i += 1,
            }
        }
        let body_end = i;
        if i < len && bytes[i] == b'}' {
            i += 1;
        }
        if sel_trimmed == target_selector {
            match_body_span = Some((body_start, body_end));
        }
    }

    if let Some((body_start, body_end)) = match_body_span {
        let body = &dcss[body_start..body_end];
        let mut entries = parse_inline_style_map(body);
        if let Some(v) = val_clean {
            if let Some(existing) = entries
                .iter_mut()
                .find(|(k, _)| k.eq_ignore_ascii_case(&prop_norm))
            {
                existing.1 = v.to_string();
            } else {
                entries.push((prop_norm, v.to_string()));
            }
        } else {
            entries.retain(|(k, _)| !k.eq_ignore_ascii_case(&prop_norm));
        }

        let mut new_body = String::new();
        if !entries.is_empty() {
            new_body.push('\n');
            for (k, v) in &entries {
                new_body.push_str(&format!("  {k}: {v};\n"));
            }
        }
        let mut out = String::with_capacity(dcss.len() + new_body.len());
        out.push_str(&dcss[..body_start]);
        out.push_str(&new_body);
        out.push_str(&dcss[body_end..]);
        return out;
    }

    // Rule did not exist: append new `#id` rule if setting a non-empty value
    let Some(v) = val_clean else {
        return dcss.to_string();
    };
    let mut out = dcss.to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    if !out.is_empty() && !out.ends_with("\n\n") {
        out.push('\n');
    }
    out.push_str(&format!("{target_selector} {{\n  {prop_norm}: {v};\n}}\n"));
    out
}

/// Formats an `egui::Color32` into `#rrggbb` (opaque) or `#rrggbbaa` (translucent).
pub fn color_to_hex(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    }
}

fn strip_comments_preserving_newlines(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        if bytes[i] == b'"' || bytes[i] == b'\'' {
            let q = bytes[i];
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
            out.push_str(&src[start..i]);
        } else if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                if bytes[i] == b'\n' {
                    out.push('\n');
                }
                i += 1;
            }
            if i + 1 < len {
                i += 2;
            } else {
                i = len;
            }
        } else {
            let ch = src[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn skip_ws(bytes: &[u8], i: &mut usize) {
    while *i < bytes.len() && bytes[*i].is_ascii_whitespace() {
        *i += 1;
    }
}

fn byte_to_line_col(src: &str, byte_idx: usize) -> (usize, usize) {
    let clamped = byte_idx.min(src.len());
    let mut line = 1usize;
    let mut col = 1usize;
    for (idx, ch) in src.char_indices() {
        if idx >= clamped {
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

fn parse_declarations(
    body: &str,
    full_src: &str,
    body_offset: usize,
    diagnostics: &mut Vec<CssDiagnostic>,
) -> Vec<Declaration> {
    let mut decls = Vec::new();
    let bytes = body.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        // Split on ';' respecting quotes & parens
        let start = i;
        let mut paren_depth = 0usize;
        while i < len {
            match bytes[i] {
                b'"' | b'\'' => {
                    let q = bytes[i];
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
                }
                b'(' => {
                    paren_depth += 1;
                    i += 1;
                }
                b')' => {
                    paren_depth = paren_depth.saturating_sub(1);
                    i += 1;
                }
                b';' if paren_depth == 0 => break,
                _ => i += 1,
            }
        }

        let slice = &body[start..i];
        let trimmed = slice.trim();
        if !trimmed.is_empty() {
            let lead_ws = slice.len() - slice.trim_start().len();
            let abs_pos = body_offset + start + lead_ws;
            let (line, col) = byte_to_line_col(full_src, abs_pos);
            if let Some(colon) = trimmed.find(':') {
                let prop = trimmed[..colon].trim();
                let val = trimmed[colon + 1..].trim();
                if prop.is_empty() || val.is_empty() {
                    diagnostics.push(CssDiagnostic {
                        line,
                        col,
                        message: format!("Incomplete declaration '{trimmed}'"),
                    });
                } else {
                    let prop_norm = if prop.starts_with("--") {
                        prop.to_string()
                    } else {
                        prop.to_ascii_lowercase()
                    };
                    decls.push(Declaration {
                        property: prop_norm,
                        value: val.to_string(),
                        line,
                        col,
                    });
                }
            } else {
                diagnostics.push(CssDiagnostic {
                    line,
                    col,
                    message: format!("Expected ':' in declaration '{trimmed}'"),
                });
            }
        }

        if i < len && bytes[i] == b';' {
            i += 1;
        }
    }

    decls
}

fn parse_complex_selector(raw: &str) -> Result<ComplexSelector, String> {
    let mut parts = Vec::new();
    let mut combinators = Vec::new();

    let bytes = raw.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    skip_ws(bytes, &mut i);

    while i < len {
        let start = i;
        while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
            i += 1;
        }
        if start == i {
            return Err(format!("Invalid selector '{raw}'"));
        }
        let simple = parse_simple_selector(&raw[start..i])?;
        parts.push(simple);

        let ws_start = i;
        skip_ws(bytes, &mut i);
        if i >= len {
            break;
        }
        if bytes[i] == b'>' {
            combinators.push(Combinator::Child);
            i += 1;
            skip_ws(bytes, &mut i);
            if i >= len {
                return Err(format!("Trailing '>' in selector '{raw}'"));
            }
        } else if i > ws_start {
            combinators.push(Combinator::Descendant);
        }
    }

    if parts.is_empty() {
        return Err(format!("Empty selector '{raw}'"));
    }
    Ok(ComplexSelector { parts, combinators })
}

fn parse_simple_selector(token: &str) -> Result<SimpleSelector, String> {
    let mut sel = SimpleSelector::default();
    let bytes = token.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    // Optional leading tag or '*'
    if i < len && (bytes[i].is_ascii_alphabetic() || bytes[i] == b'*' || bytes[i] == b'_') {
        let start = i;
        i += 1;
        while i < len
            && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'-' || bytes[i] == b'_')
        {
            i += 1;
        }
        sel.tag = Some(token[start..i].to_ascii_lowercase());
    }

    while i < len {
        match bytes[i] {
            b'#' => {
                i += 1;
                let start = i;
                while i < len && is_ident_char(bytes[i]) {
                    i += 1;
                }
                if start == i {
                    return Err(format!("Empty id selector in '{token}'"));
                }
                sel.id = Some(token[start..i].to_string());
            }
            b'.' => {
                i += 1;
                let start = i;
                while i < len && is_ident_char(bytes[i]) {
                    i += 1;
                }
                if start == i {
                    return Err(format!("Empty class selector in '{token}'"));
                }
                sel.classes.push(token[start..i].to_string());
            }
            b':' => {
                if i + 1 < len && bytes[i + 1] == b':' {
                    i += 2;
                    let start = i;
                    while i < len && is_ident_char(bytes[i]) {
                        i += 1;
                    }
                    if start == i {
                        return Err(format!("Empty pseudo-element in '{token}'"));
                    }
                    sel.pseudo_element = Some(token[start..i].to_ascii_lowercase());
                } else {
                    i += 1;
                    let start = i;
                    while i < len && is_ident_char(bytes[i]) {
                        i += 1;
                    }
                    if start == i {
                        return Err(format!("Empty pseudo-class in '{token}'"));
                    }
                    sel.pseudo_classes
                        .push(token[start..i].to_ascii_lowercase());
                }
            }
            _ => {
                return Err(format!("Unexpected token in selector '{token}'"));
            }
        }
    }

    Ok(sel)
}

fn is_ident_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'-' || b == b'_'
}

fn simple_matches(sel: &SimpleSelector, el: &ElementMatchInfo<'_>) -> bool {
    if let Some(tag) = &sel.tag {
        if tag != "*" && !tag.eq_ignore_ascii_case(el.tag) {
            return false;
        }
    }
    if let Some(id) = &sel.id {
        if el.id != Some(id.as_str()) {
            return false;
        }
    }
    for cls in &sel.classes {
        if !el.classes.iter().any(|c| c == cls) {
            return false;
        }
    }
    for pc in &sel.pseudo_classes {
        let ok = match pc.as_str() {
            "hover" => el.hovered,
            "active" => el.active,
            "focus" => el.focused,
            "disabled" => el.disabled,
            "root" => el.is_root,
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}

fn selector_matches_chain(sel: &ComplexSelector, chain: &[ElementMatchInfo<'_>]) -> bool {
    if sel.parts.is_empty() || chain.is_empty() {
        return false;
    }
    let last_part = sel.parts.len() - 1;
    let last_el = chain.len() - 1;
    if !simple_matches(&sel.parts[last_part], &chain[last_el]) {
        return false;
    }
    match_recursive(sel, last_part, chain, last_el)
}

fn match_recursive(
    sel: &ComplexSelector,
    part_idx: usize,
    chain: &[ElementMatchInfo<'_>],
    el_idx: usize,
) -> bool {
    if part_idx == 0 {
        return true;
    }
    if el_idx == 0 {
        return false;
    }
    let comb = sel.combinators[part_idx - 1];
    let prev_part = part_idx - 1;
    match comb {
        Combinator::Child => {
            let parent_idx = el_idx - 1;
            simple_matches(&sel.parts[prev_part], &chain[parent_idx])
                && match_recursive(sel, prev_part, chain, parent_idx)
        }
        Combinator::Descendant => {
            let mut anc = el_idx;
            while anc > 0 {
                anc -= 1;
                if simple_matches(&sel.parts[prev_part], &chain[anc])
                    && match_recursive(sel, prev_part, chain, anc)
                {
                    return true;
                }
            }
            false
        }
    }
}

pub fn resolve_css_vars(value: &str, vars: &HashMap<String, String>, depth: usize) -> String {
    if depth >= 8 || !value.contains("var(") {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(pos) = rest.find("var(") {
        out.push_str(&rest[..pos]);
        let after = &rest[pos + 4..];
        let mut p_depth = 1usize;
        let mut end_idx = None;
        for (idx, ch) in after.char_indices() {
            match ch {
                '(' => p_depth += 1,
                ')' => {
                    p_depth -= 1;
                    if p_depth == 0 {
                        end_idx = Some(idx);
                        break;
                    }
                }
                _ => {}
            }
        }
        let Some(end) = end_idx else {
            out.push_str(&rest[pos..]);
            return out;
        };
        let inner = &after[..end];
        let (var_name, fallback) = split_first_top_level_comma(inner);
        let var_name = var_name.trim();
        if let Some(raw_val) = vars.get(var_name) {
            out.push_str(&resolve_css_vars(raw_val, vars, depth + 1));
        } else if let Some(fb) = fallback {
            out.push_str(&resolve_css_vars(fb.trim(), vars, depth + 1));
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn split_first_top_level_comma(s: &str) -> (&str, Option<&str>) {
    let mut depth = 0usize;
    for (idx, ch) in s.char_indices() {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => return (&s[..idx], Some(&s[idx + 1..])),
            _ => {}
        }
    }
    (s, None)
}

fn split_css_tokens(val: &str) -> Vec<&str> {
    let mut tokens = Vec::new();
    let bytes = val.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    while i < len {
        skip_ws(bytes, &mut i);
        if i >= len {
            break;
        }
        let start = i;
        let mut paren = 0usize;
        while i < len {
            match bytes[i] {
                b'"' | b'\'' => {
                    let q = bytes[i];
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
                }
                b'(' => {
                    paren += 1;
                    i += 1;
                }
                b')' => {
                    paren = paren.saturating_sub(1);
                    i += 1;
                }
                b if b.is_ascii_whitespace() && paren == 0 => break,
                _ => i += 1,
            }
        }
        tokens.push(&val[start..i]);
    }
    tokens
}

pub fn parse_length(raw: &str) -> Option<LengthVal> {
    let t = raw.trim().to_ascii_lowercase();
    if t == "auto" {
        return Some(LengthVal::Auto);
    }
    if let Some(num) = t.strip_suffix("px") {
        return num.trim().parse::<f32>().ok().map(LengthVal::Px);
    }
    if let Some(num) = t.strip_suffix("vw") {
        return num.trim().parse::<f32>().ok().map(LengthVal::Vw);
    }
    if let Some(num) = t.strip_suffix("vh") {
        return num.trim().parse::<f32>().ok().map(LengthVal::Vh);
    }
    if let Some(num) = t.strip_suffix('%') {
        return num.trim().parse::<f32>().ok().map(LengthVal::Percent);
    }
    t.parse::<f32>().ok().map(LengthVal::Px)
}

fn parse_edges(val: &str) -> Option<Edges<LengthVal>> {
    let toks = split_css_tokens(val);
    let mut vals = Vec::with_capacity(toks.len());
    for t in toks {
        vals.push(parse_length(t)?);
    }
    match vals.len() {
        1 => Some(Edges::all(vals[0])),
        2 => Some(Edges {
            top: vals[0],
            right: vals[1],
            bottom: vals[0],
            left: vals[1],
        }),
        3 => Some(Edges {
            top: vals[0],
            right: vals[1],
            bottom: vals[2],
            left: vals[1],
        }),
        4 => Some(Edges {
            top: vals[0],
            right: vals[1],
            bottom: vals[2],
            left: vals[3],
        }),
        _ => None,
    }
}

pub fn parse_color(raw: &str) -> Option<Color32> {
    let t = raw.trim().to_ascii_lowercase();
    if t == "transparent" {
        return Some(Color32::TRANSPARENT);
    }
    if let Some(hex) = t.strip_prefix('#') {
        return match hex.len() {
            3 => {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
                Some(Color32::from_rgb(r, g, b))
            }
            4 => {
                let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
                let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
                let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
                let a = u8::from_str_radix(&hex[3..4], 16).ok()? * 17;
                Some(Color32::from_rgba_unmultiplied(r, g, b, a))
            }
            6 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                Some(Color32::from_rgb(r, g, b))
            }
            8 => {
                let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
                let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
                let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
                let a = u8::from_str_radix(&hex[6..8], 16).ok()?;
                Some(Color32::from_rgba_unmultiplied(r, g, b, a))
            }
            _ => None,
        };
    }

    if let Some(inner) = t
        .strip_prefix("rgba(")
        .or_else(|| t.strip_prefix("rgb("))
        .and_then(|s| s.strip_suffix(')'))
    {
        let parts: Vec<&str> = inner.split(',').map(|p| p.trim()).collect();
        if parts.len() == 3 || parts.len() == 4 {
            let r = parts[0].parse::<f32>().ok()?.clamp(0.0, 255.0) as u8;
            let g = parts[1].parse::<f32>().ok()?.clamp(0.0, 255.0) as u8;
            let b = parts[2].parse::<f32>().ok()?.clamp(0.0, 255.0) as u8;
            let a = if parts.len() == 4 {
                let af = parts[3].parse::<f32>().ok()?;
                if af <= 1.0 {
                    (af.clamp(0.0, 1.0) * 255.0).round() as u8
                } else {
                    af.clamp(0.0, 255.0) as u8
                }
            } else {
                255
            };
            return Some(Color32::from_rgba_unmultiplied(r, g, b, a));
        }
    }

    match t.as_str() {
        "white" => Some(Color32::WHITE),
        "black" => Some(Color32::BLACK),
        "red" => Some(Color32::from_rgb(0xEF, 0x44, 0x44)),
        "green" => Some(Color32::from_rgb(0x22, 0xC5, 0x5E)),
        "blue" => Some(Color32::from_rgb(0x3B, 0x82, 0xF6)),
        "yellow" => Some(Color32::from_rgb(0xEA, 0xB3, 0x08)),
        "cyan" | "aqua" => Some(Color32::from_rgb(0x06, 0xB6, 0xD4)),
        "magenta" | "fuchsia" => Some(Color32::from_rgb(0xD9, 0x46, 0xEF)),
        "orange" => Some(Color32::from_rgb(0xF9, 0x73, 0x16)),
        "purple" => Some(Color32::from_rgb(0xA8, 0x55, 0xF7)),
        "pink" => Some(Color32::from_rgb(0xEC, 0x48, 0x99)),
        "indigo" => Some(Color32::from_rgb(0x63, 0x66, 0xF1)),
        "gray" | "grey" => Some(Color32::from_rgb(0x80, 0x80, 0x80)),
        "silver" => Some(Color32::from_rgb(0xC0, 0xC0, 0xC0)),
        "gold" => Some(Color32::from_rgb(0xFF, 0xD7, 0x00)),
        "lime" => Some(Color32::from_rgb(0x84, 0xCC, 0x16)),
        "teal" => Some(Color32::from_rgb(0x14, 0xB8, 0xA6)),
        "navy" => Some(Color32::from_rgb(0x1E, 0x3A, 0x8A)),
        "maroon" => Some(Color32::from_rgb(0x80, 0x00, 0x00)),
        "olive" => Some(Color32::from_rgb(0x80, 0x80, 0x00)),
        "slate" => Some(Color32::from_rgb(0x64, 0x74, 0x8B)),
        _ => None,
    }
}

pub fn parse_image_source(raw: &str) -> BgImage {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("none") {
        return BgImage::None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("url(") && trimmed.ends_with(')') {
        let inner = trimmed[4..trimmed.len() - 1].trim();
        let unquoted = strip_quotes(inner);
        if unquoted.is_empty() {
            return BgImage::None;
        }
        return BgImage::Url(unquoted.to_string());
    }
    if lower.starts_with("fpg(") && trimmed.ends_with(')') {
        let inner = trimmed[4..trimmed.len() - 1].trim();
        let (a, b) = split_first_top_level_comma(inner);
        if let Some(key_raw) = b {
            let atlas = strip_quotes(a.trim()).to_string();
            let key = strip_quotes(key_raw.trim()).to_string();
            if !atlas.is_empty() && !key.is_empty() {
                return BgImage::Fpg { atlas, key };
            }
        }
        return BgImage::None;
    }
    // Plain path (used by `<image src="assets/foo.png" />`)
    BgImage::Url(strip_quotes(trimmed).to_string())
}

fn strip_quotes(s: &str) -> &str {
    let t = s.trim();
    if t.len() >= 2
        && ((t.starts_with('"') && t.ends_with('"')) || (t.starts_with('\'') && t.ends_with('\'')))
    {
        &t[1..t.len() - 1]
    } else {
        t
    }
}

fn parse_slice(val: &str) -> Option<[u32; 4]> {
    let mut nums = Vec::new();
    for tok in split_css_tokens(val) {
        let cleaned = tok.trim().trim_end_matches("px");
        nums.push(cleaned.parse::<u32>().ok()?);
    }
    match nums.len() {
        1 => Some([nums[0], nums[0], nums[0], nums[0]]),
        2 => Some([nums[0], nums[1], nums[0], nums[1]]),
        3 => Some([nums[0], nums[1], nums[2], nums[1]]),
        4 => Some([nums[0], nums[1], nums[2], nums[3]]),
        _ => None,
    }
}

fn parse_px_f32(tok: &str) -> Option<f32> {
    let t = tok.trim().to_ascii_lowercase();
    t.strip_suffix("px").unwrap_or(&t).trim().parse::<f32>().ok()
}

fn apply_declaration(style: &mut ComputedStyle, prop: &str, val: &str) {
    let val_trim = val.trim();
    let val_low = val_trim.to_ascii_lowercase();

    match prop {
        "display" => match val_low.as_str() {
            "none" => style.display = DisplayMode::None,
            "flex" | "block" => style.display = DisplayMode::Flex,
            _ => {}
        },
        "position" => match val_low.as_str() {
            "relative" => style.position = PositionMode::Relative,
            "absolute" => style.position = PositionMode::Absolute,
            _ => {}
        },
        "top" => {
            if let Some(v) = parse_length(val_trim) {
                style.top = v;
            }
        }
        "right" => {
            if let Some(v) = parse_length(val_trim) {
                style.right = v;
            }
        }
        "bottom" => {
            if let Some(v) = parse_length(val_trim) {
                style.bottom = v;
            }
        }
        "left" => {
            if let Some(v) = parse_length(val_trim) {
                style.left = v;
            }
        }
        "width" => {
            if let Some(v) = parse_length(val_trim) {
                style.width = v;
            }
        }
        "height" => {
            if let Some(v) = parse_length(val_trim) {
                style.height = v;
            }
        }
        "min-width" => {
            if let Some(v) = parse_length(val_trim) {
                style.min_width = v;
            }
        }
        "max-width" => {
            if let Some(v) = parse_length(val_trim) {
                style.max_width = v;
            }
        }
        "min-height" => {
            if let Some(v) = parse_length(val_trim) {
                style.min_height = v;
            }
        }
        "max-height" => {
            if let Some(v) = parse_length(val_trim) {
                style.max_height = v;
            }
        }
        "flex-direction" => match val_low.as_str() {
            "row" => style.flex_direction = FlexDir::Row,
            "row-reverse" => style.flex_direction = FlexDir::RowReverse,
            "column" => style.flex_direction = FlexDir::Column,
            "column-reverse" => style.flex_direction = FlexDir::ColumnReverse,
            _ => {}
        },
        "justify-content" => match val_low.as_str() {
            "flex-start" | "start" => style.justify_content = Justify::FlexStart,
            "center" => style.justify_content = Justify::Center,
            "flex-end" | "end" => style.justify_content = Justify::FlexEnd,
            "space-between" => style.justify_content = Justify::SpaceBetween,
            "space-around" => style.justify_content = Justify::SpaceAround,
            "space-evenly" => style.justify_content = Justify::SpaceEvenly,
            _ => {}
        },
        "align-items" => match val_low.as_str() {
            "stretch" => style.align_items = Align::Stretch,
            "flex-start" | "start" => style.align_items = Align::FlexStart,
            "center" => style.align_items = Align::Center,
            "flex-end" | "end" => style.align_items = Align::FlexEnd,
            _ => {}
        },
        "align-self" => match val_low.as_str() {
            "auto" => style.align_self = AlignSelf::Auto,
            "stretch" => style.align_self = AlignSelf::Stretch,
            "flex-start" | "start" => style.align_self = AlignSelf::FlexStart,
            "center" => style.align_self = AlignSelf::Center,
            "flex-end" | "end" => style.align_self = AlignSelf::FlexEnd,
            _ => {}
        },
        "flex-grow" => {
            if let Ok(v) = val_trim.parse::<f32>() {
                style.flex_grow = v.max(0.0);
            }
        }
        "flex-shrink" => {
            if let Ok(v) = val_trim.parse::<f32>() {
                style.flex_shrink = v.max(0.0);
            }
        }
        "flex-basis" => {
            if let Some(v) = parse_length(val_trim) {
                style.flex_basis = v;
            }
        }
        "flex" => {
            if val_low == "none" {
                style.flex_grow = 0.0;
                style.flex_shrink = 0.0;
                style.flex_basis = LengthVal::Auto;
            } else if val_low == "auto" {
                style.flex_grow = 1.0;
                style.flex_shrink = 1.0;
                style.flex_basis = LengthVal::Auto;
            } else {
                let toks = split_css_tokens(val_trim);
                if toks.len() == 1 {
                    if let Ok(g) = toks[0].parse::<f32>() {
                        style.flex_grow = g.max(0.0);
                        style.flex_shrink = 1.0;
                        style.flex_basis = LengthVal::Px(0.0);
                    } else if let Some(b) = parse_length(toks[0]) {
                        style.flex_basis = b;
                    }
                } else if toks.len() == 2 {
                    if let Ok(g) = toks[0].parse::<f32>() {
                        style.flex_grow = g.max(0.0);
                    }
                    if let Ok(sh) = toks[1].parse::<f32>() {
                        style.flex_shrink = sh.max(0.0);
                    } else if let Some(b) = parse_length(toks[1]) {
                        style.flex_basis = b;
                    }
                } else if toks.len() >= 3 {
                    if let Ok(g) = toks[0].parse::<f32>() {
                        style.flex_grow = g.max(0.0);
                    }
                    if let Ok(sh) = toks[1].parse::<f32>() {
                        style.flex_shrink = sh.max(0.0);
                    }
                    if let Some(b) = parse_length(toks[2]) {
                        style.flex_basis = b;
                    }
                }
            }
        }
        "flex-wrap" => match val_low.as_str() {
            "nowrap" => style.flex_wrap = FlexWrapMode::NoWrap,
            "wrap" => style.flex_wrap = FlexWrapMode::Wrap,
            "wrap-reverse" => style.flex_wrap = FlexWrapMode::WrapReverse,
            _ => {}
        },
        "gap" => {
            let toks = split_css_tokens(val_trim);
            if toks.len() == 1 {
                if let Some(v) = parse_length(toks[0]) {
                    style.row_gap = v;
                    style.column_gap = v;
                }
            } else if toks.len() >= 2 {
                if let Some(r) = parse_length(toks[0]) {
                    style.row_gap = r;
                }
                if let Some(c) = parse_length(toks[1]) {
                    style.column_gap = c;
                }
            }
        }
        "row-gap" => {
            if let Some(v) = parse_length(val_trim) {
                style.row_gap = v;
            }
        }
        "column-gap" => {
            if let Some(v) = parse_length(val_trim) {
                style.column_gap = v;
            }
        }
        "margin" => {
            if let Some(e) = parse_edges(val_trim) {
                style.margin = e;
            }
        }
        "margin-top" => {
            if let Some(v) = parse_length(val_trim) {
                style.margin.top = v;
            }
        }
        "margin-right" => {
            if let Some(v) = parse_length(val_trim) {
                style.margin.right = v;
            }
        }
        "margin-bottom" => {
            if let Some(v) = parse_length(val_trim) {
                style.margin.bottom = v;
            }
        }
        "margin-left" => {
            if let Some(v) = parse_length(val_trim) {
                style.margin.left = v;
            }
        }
        "padding" => {
            if let Some(e) = parse_edges(val_trim) {
                style.padding = e;
            }
        }
        "padding-top" => {
            if let Some(v) = parse_length(val_trim) {
                style.padding.top = v;
            }
        }
        "padding-right" => {
            if let Some(v) = parse_length(val_trim) {
                style.padding.right = v;
            }
        }
        "padding-bottom" => {
            if let Some(v) = parse_length(val_trim) {
                style.padding.bottom = v;
            }
        }
        "padding-left" => {
            if let Some(v) = parse_length(val_trim) {
                style.padding.left = v;
            }
        }
        "border" => {
            if val_low == "none" || val_low == "0" {
                style.border_width = 0.0;
                style.border_color = Color32::TRANSPARENT;
            } else {
                for tok in split_css_tokens(val_trim) {
                    let tl = tok.to_ascii_lowercase();
                    if tl == "solid" || tl == "dashed" || tl == "dotted" {
                        continue;
                    }
                    if let Some(c) = parse_color(tok) {
                        style.border_color = c;
                    } else if let Some(w) = parse_px_f32(tok) {
                        style.border_width = w.max(0.0);
                    }
                }
            }
        }
        "border-width" => {
            if let Some(w) = parse_px_f32(val_trim) {
                style.border_width = w.max(0.0);
            }
        }
        "border-color" => {
            if let Some(c) = parse_color(val_trim) {
                style.border_color = c;
            }
        }
        "border-radius" => {
            let toks: Vec<f32> = split_css_tokens(val_trim)
                .into_iter()
                .filter_map(parse_px_f32)
                .collect();
            match toks.len() {
                1 => style.border_radius = BorderRadius::same(toks[0]),
                2 => {
                    style.border_radius = BorderRadius {
                        nw: toks[0],
                        ne: toks[1],
                        se: toks[0],
                        sw: toks[1],
                    }
                }
                3 => {
                    style.border_radius = BorderRadius {
                        nw: toks[0],
                        ne: toks[1],
                        se: toks[2],
                        sw: toks[1],
                    }
                }
                4 => {
                    style.border_radius = BorderRadius {
                        nw: toks[0],
                        ne: toks[1],
                        se: toks[2],
                        sw: toks[3],
                    }
                }
                _ => {}
            }
        }
        "background" => {
            if val_low == "none" || val_low == "transparent" {
                style.background_color = Color32::TRANSPARENT;
                style.background_image = BgImage::None;
            } else {
                for tok in split_css_tokens(val_trim) {
                    let tl = tok.to_ascii_lowercase();
                    if tl.starts_with("url(") || tl.starts_with("fpg(") {
                        style.background_image = parse_image_source(tok);
                    } else if let Some(c) = parse_color(tok) {
                        style.background_color = c;
                    }
                }
            }
        }
        "background-color" => {
            if let Some(c) = parse_color(val_trim) {
                style.background_color = c;
            }
        }
        "background-image" => {
            style.background_image = parse_image_source(val_trim);
        }
        "background-slice" | "border-image-slice" => {
            if val_low == "none" {
                style.background_slice = None;
            } else if let Some(s) = parse_slice(val_trim) {
                style.background_slice = Some(s);
            }
        }
        "color" => {
            if let Some(c) = parse_color(val_trim) {
                style.color = c;
            }
        }
        "font-size" => {
            if let Some(sz) = parse_px_f32(val_trim) {
                style.font_size = sz.clamp(4.0, 256.0);
            }
        }
        "font-family" => {
            let fam = strip_quotes(val_trim);
            if !fam.is_empty() {
                style.font_family = Some(fam.to_string());
            }
        }
        "text-align" => match val_low.as_str() {
            "left" => style.text_align = TextAlign::Left,
            "center" => style.text_align = TextAlign::Center,
            "right" => style.text_align = TextAlign::Right,
            _ => {}
        },
        "opacity" => {
            if let Ok(v) = val_trim.parse::<f32>() {
                style.opacity = v.clamp(0.0, 1.0);
            }
        }
        "visibility" => match val_low.as_str() {
            "visible" => style.visibility = Visibility::Visible,
            "hidden" => style.visibility = Visibility::Hidden,
            _ => {}
        },
        "overflow" | "overflow-y" => match val_low.as_str() {
            "visible" => style.overflow = Overflow::Visible,
            "hidden" | "clip" => style.overflow = Overflow::Hidden,
            "scroll" | "auto" => style.overflow = Overflow::Scroll,
            _ => {}
        },
        "pointer-events" => match val_low.as_str() {
            "auto" => style.pointer_events = PointerEvents::Auto,
            "none" => style.pointer_events = PointerEvents::None,
            _ => {}
        },
        "z-index" => {
            if let Ok(v) = val_trim.parse::<i32>() {
                style.z_index = v;
            }
        }
        "transition" => {
            if val_low == "none" || val_trim.is_empty() {
                style.transition = None;
            } else {
                style.transition = Some(val_trim.to_string());
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_el<'a>(
        tag: &'a str,
        id: Option<&'a str>,
        classes: &'a [String],
    ) -> ElementMatchInfo<'a> {
        ElementMatchInfo {
            tag,
            id,
            classes,
            hovered: false,
            active: false,
            focused: false,
            disabled: false,
            is_root: false,
        }
    }

    #[test]
    fn test_css_variables_and_fallback() {
        let css = r#"
            :root {
                --accent: #6366f1;
                --panel-bg: rgba(19, 23, 34, 0.9);
                --pad: 8px;
            }
            .card {
                background-color: var(--panel-bg);
                border: 2px solid var(--accent);
                padding: var(--pad) var(--pad-x, 12px);
            }
        "#;
        let sheet = Stylesheet::parse(css);
        assert!(sheet.diagnostics.is_empty(), "diagnostics: {:?}", sheet.diagnostics);

        let cls = vec!["card".to_string()];
        let chain = [mk_el("box", None, &cls)];
        let style = sheet.resolve_style(&chain, None, None, None);

        assert_eq!(
            style.background_color,
            Color32::from_rgba_unmultiplied(19, 23, 34, 230)
        );
        assert_eq!(style.border_width, 2.0);
        assert_eq!(style.border_color, Color32::from_rgb(0x63, 0x66, 0xF1));
        assert_eq!(style.padding.top, LengthVal::Px(8.0));
        assert_eq!(style.padding.right, LengthVal::Px(12.0));
        assert_eq!(style.padding.bottom, LengthVal::Px(8.0));
        assert_eq!(style.padding.left, LengthVal::Px(12.0));
    }

    #[test]
    fn test_specificity_combinators_and_inline_override() {
        let css = r#"
            button { color: #111111; background-color: #222222; }
            .panel button { color: #333333; }
            .panel > button.primary { color: #444444; background-color: #555555; }
            #btn-ok { color: #666666; }
            #btn-ok:hover { background-color: #ff00aa; }
        "#;
        let sheet = Stylesheet::parse(css);
        assert!(sheet.diagnostics.is_empty());

        let panel_cls = vec!["panel".to_string()];
        let btn_cls = vec!["primary".to_string()];
        let mut btn = mk_el("button", Some("btn-ok"), &btn_cls);
        btn.hovered = true;
        let chain = [mk_el("box", None, &panel_cls), btn];

        let style = sheet.resolve_style(&chain, Some("background-color: #00ff00"), None, None);
        // #btn-ok beats .panel > button.primary
        assert_eq!(style.color, Color32::from_rgb(0x66, 0x66, 0x66));
        // Inline style beats #btn-ok:hover
        assert_eq!(style.background_color, Color32::from_rgb(0x00, 0xFF, 0x00));

        // Without inline, #btn-ok:hover wins
        let style_hover = sheet.resolve_style(&chain, None, None, None);
        assert_eq!(
            style_hover.background_color,
            Color32::from_rgb(0xFF, 0x00, 0xAA)
        );
    }

    #[test]
    fn test_shorthands_fpg_and_pseudo_element() {
        let css = r#"
            /* Panel with 9-slice FPG background */
            #hud {
                position: absolute;
                top: 4px; left: 5vw; right: 5vw;
                margin: 2px 4px 6px 8px;
                padding: 6px;
                flex: 1 0 50%;
                gap: 4px 10px;
                border-radius: 4px 8px;
                background-image: fpg("sprites", "panel_bg");
                background-slice: 6 8;
            }
            #hp::fill {
                background-color: #22c55e;
            }
        "#;
        let sheet = Stylesheet::parse(css);
        assert!(sheet.diagnostics.is_empty());

        let chain = [mk_el("box", Some("hud"), &[])];
        let s = sheet.resolve_style(&chain, None, None, None);
        assert_eq!(s.position, PositionMode::Absolute);
        assert_eq!(s.top, LengthVal::Px(4.0));
        assert_eq!(s.left, LengthVal::Vw(5.0));
        assert_eq!(s.margin.top, LengthVal::Px(2.0));
        assert_eq!(s.margin.right, LengthVal::Px(4.0));
        assert_eq!(s.margin.bottom, LengthVal::Px(6.0));
        assert_eq!(s.margin.left, LengthVal::Px(8.0));
        assert_eq!(s.flex_grow, 1.0);
        assert_eq!(s.flex_shrink, 0.0);
        assert_eq!(s.flex_basis, LengthVal::Percent(50.0));
        assert_eq!(s.row_gap, LengthVal::Px(4.0));
        assert_eq!(s.column_gap, LengthVal::Px(10.0));
        assert_eq!(
            s.border_radius,
            BorderRadius {
                nw: 4.0,
                ne: 8.0,
                se: 4.0,
                sw: 8.0,
            }
        );
        assert_eq!(
            s.background_image,
            BgImage::Fpg {
                atlas: "sprites".to_string(),
                key: "panel_bg".to_string()
            }
        );
        assert_eq!(s.background_slice, Some([6, 8, 6, 8]));

        let hp_chain = [mk_el("progress", Some("hp"), &[])];
        let fill = sheet.resolve_style(&hp_chain, None, None, Some("fill"));
        assert_eq!(fill.background_color, Color32::from_rgb(0x22, 0xC5, 0x5E));
    }

    #[test]
    fn test_phase3_transition_overflow_scroll_and_thumb() {
        let css = r#"
            #log {
                overflow: scroll;
                transition: background-color 150ms ease-out, opacity 0.2s linear;
            }
            #speed::thumb {
                background-color: #f8fafc;
                border-color: #6366f1;
                width: 14px;
            }
        "#;
        let sheet = Stylesheet::parse(css);
        assert!(sheet.diagnostics.is_empty());

        let log_chain = [mk_el("scroll", Some("log"), &[])];
        let log_style = sheet.resolve_style(&log_chain, None, None, None);
        assert_eq!(log_style.overflow, Overflow::Scroll);
        assert_eq!(
            log_style.transition.as_deref(),
            Some("background-color 150ms ease-out, opacity 0.2s linear")
        );

        let slider_chain = [mk_el("slider", Some("speed"), &[])];
        let thumb = sheet.resolve_style(&slider_chain, None, None, Some("thumb"));
        assert_eq!(thumb.background_color, Color32::from_rgb(0xF8, 0xFA, 0xFC));
        assert_eq!(thumb.border_color, Color32::from_rgb(0x63, 0x66, 0xF1));
        assert_eq!(thumb.width, LengthVal::Px(14.0));
    }

    #[test]
    fn test_dcss_id_rule_upsert_and_inline_style_helpers() {
        // Inline style helpers
        let s1 = set_inline_style_property(None, "width", Some("120px"));
        assert_eq!(s1.as_deref(), Some("width: 120px;"));
        let s2 = set_inline_style_property(s1.as_deref(), "background-color", Some("#6366f1"));
        assert_eq!(s2.as_deref(), Some("width: 120px; background-color: #6366f1;"));
        let s3 = set_inline_style_property(s2.as_deref(), "width", Some("200px"));
        assert_eq!(s3.as_deref(), Some("width: 200px; background-color: #6366f1;"));
        let s4 = set_inline_style_property(s3.as_deref(), "width", None);
        assert_eq!(s4.as_deref(), Some("background-color: #6366f1;"));

        // .dcss #id rule upsert preserves comments and other rules
        let base = "/* header */\n:root {\n  --accent: #6366f1;\n}\n\n#btn-play {\n  color: #ffffff;\n}\n";
        let updated = upsert_dcss_id_rule(base, "btn-play", "background-color", Some("#6366f1"));
        assert!(updated.contains("/* header */"));
        assert_eq!(
            get_id_rule_property(&updated, "btn-play", "color").as_deref(),
            Some("#ffffff")
        );
        assert_eq!(
            get_id_rule_property(&updated, "btn-play", "background-color").as_deref(),
            Some("#6366f1")
        );

        // Update existing property
        let updated2 = upsert_dcss_id_rule(&updated, "btn-play", "color", Some("#22c55e"));
        assert_eq!(
            get_id_rule_property(&updated2, "btn-play", "color").as_deref(),
            Some("#22c55e")
        );

        // Create brand new #id rule
        let created = upsert_dcss_id_rule(&updated2, "new-panel", "padding", Some("12px"));
        assert_eq!(
            get_id_rule_property(&created, "new-panel", "padding").as_deref(),
            Some("12px")
        );

        // Remove property cleanly
        let removed = upsert_dcss_id_rule(&created, "btn-play", "background-color", None);
        assert_eq!(get_id_rule_property(&removed, "btn-play", "background-color"), None);
        assert_eq!(
            get_id_rule_property(&removed, "btn-play", "color").as_deref(),
            Some("#22c55e")
        );
    }

    #[test]
    fn test_malformed_css_collects_diagnostics_without_panicking() {
        let css = r#"
            .broken {
                missing-colon
                color: #fff;
        "#;
        let sheet = Stylesheet::parse(css);
        assert!(!sheet.diagnostics.is_empty());
    }
}
