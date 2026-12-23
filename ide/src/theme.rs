use egui::{Color32, Context, FontFamily, FontId, Frame, Margin, Stroke, TextStyle, Visuals};

// Deep obsidian/slate surface hierarchy (Zed / Linear / VS Code Dark Modern)
pub const BG_BASE: Color32 = Color32::from_rgb(0x0D, 0x10, 0x17);
pub const BG_PANEL: Color32 = Color32::from_rgb(0x13, 0x17, 0x22);
pub const BG_ELEVATED: Color32 = Color32::from_rgb(0x1A, 0x20, 0x30);
pub const BG_HOVER: Color32 = Color32::from_rgb(0x24, 0x2C, 0x3D);
pub const BG_ACTIVE: Color32 = Color32::from_rgb(0x2B, 0x35, 0x4A);

// Subtle borders
pub const BORDER: Color32 = Color32::from_rgb(0x23, 0x2A, 0x3B);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x33, 0x3D, 0x54);

// Typography
pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(0xE6, 0xED, 0xF3);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(0x8B, 0x94, 0x9E);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x5B, 0x65, 0x76);

// Semantic accents
pub const ACCENT: Color32 = Color32::from_rgb(0x63, 0x66, 0xF1);
pub const ACCENT_HOVER: Color32 = Color32::from_rgb(0x81, 0x8C, 0xF8);
pub const INFO: Color32 = Color32::from_rgb(0x38, 0xBD, 0xF8);
pub const SUCCESS: Color32 = Color32::from_rgb(0x22, 0xC5, 0x5E);
pub const WARNING: Color32 = Color32::from_rgb(0xF5, 0x9E, 0x0B);
pub const DANGER: Color32 = Color32::from_rgb(0xEF, 0x44, 0x44);
pub const PURPLE: Color32 = Color32::from_rgb(0xA8, 0x55, 0xF7);

// Syntax highlighting palette (Zed / One Dark inspired)
pub const SYN_KEYWORD: Color32 = Color32::from_rgb(0xC6, 0x78, 0xDD);
pub const SYN_STRING: Color32 = Color32::from_rgb(0x98, 0xC3, 0x79);
pub const SYN_COMMENT: Color32 = Color32::from_rgb(0x5C, 0x67, 0x7A);
pub const SYN_NUMBER: Color32 = Color32::from_rgb(0xD1, 0x9A, 0x66);
pub const SYN_DECORATOR: Color32 = Color32::from_rgb(0xE5, 0xC0, 0x7B);
pub const SYN_BUILTIN: Color32 = Color32::from_rgb(0x56, 0xB6, 0xC2);
pub const SYN_DIVYR: Color32 = Color32::from_rgb(0x38, 0xBD, 0xF8);
pub const SYN_FUNC: Color32 = Color32::from_rgb(0x61, 0xAF, 0xEF);

pub fn apply_theme(ctx: &Context) {
    let mut visuals = Visuals::dark();

    visuals.dark_mode = true;
    visuals.override_text_color = Some(TEXT_PRIMARY);
    visuals.panel_fill = BG_PANEL;
    visuals.window_fill = BG_ELEVATED;
    visuals.extreme_bg_color = BG_BASE;
    visuals.faint_bg_color = BG_ELEVATED;
    visuals.code_bg_color = BG_BASE;

    visuals.window_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.window_rounding = egui::Rounding::same(8.0);
    visuals.menu_rounding = egui::Rounding::same(6.0);

    visuals.selection.bg_fill = Color32::from_rgba_unmultiplied(0x63, 0x66, 0xF1, 0x45);
    visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.hyperlink_color = INFO;
    visuals.warn_fg_color = WARNING;
    visuals.error_fg_color = DANGER;

    // Widget states
    let r4 = egui::Rounding::same(4.0);
    visuals.widgets.noninteractive.bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.weak_bg_fill = BG_PANEL;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    visuals.widgets.noninteractive.rounding = r4;

    visuals.widgets.inactive.bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.inactive.rounding = r4;

    visuals.widgets.hovered.bg_fill = BG_HOVER;
    visuals.widgets.hovered.weak_bg_fill = BG_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, BORDER_STRONG);
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.hovered.rounding = r4;

    visuals.widgets.active.bg_fill = BG_ACTIVE;
    visuals.widgets.active.weak_bg_fill = BG_ACTIVE;
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.active.rounding = r4;

    visuals.widgets.open.bg_fill = BG_ELEVATED;
    visuals.widgets.open.weak_bg_fill = BG_ELEVATED;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    visuals.widgets.open.rounding = r4;

    let mut style = (*ctx.style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.window_margin = Margin::same(12.0);
    style.spacing.indent = 16.0;
    style.spacing.scroll.bar_width = 7.0;

    style.text_styles = [
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Body, FontId::new(13.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(12.5, FontFamily::Proportional)),
        (TextStyle::Heading, FontId::new(16.0, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, FontFamily::Monospace)),
    ]
    .into();

    ctx.set_style(style);
}

pub fn dock_style(ctx: &Context) -> egui_dock::Style {
    let mut style = egui_dock::Style::from_egui(ctx.style().as_ref());
    style.dock_area_padding = Some(Margin::same(4.0));
    style.main_surface_border_stroke = Stroke::new(1.0_f32, BORDER);
    style.separator.width = 2.0;
    style.separator.color_idle = BG_BASE;
    style.separator.color_hovered = ACCENT;
    style.separator.color_dragged = ACCENT_HOVER;

    style.tab_bar.bg_fill = BG_BASE;
    style.tab_bar.height = 30.0;
    style.tab_bar.hline_color = BORDER;

    style.tab.tab_body.bg_fill = BG_PANEL;
    style.tab.tab_body.stroke = Stroke::new(1.0_f32, BORDER);
    style.tab.tab_body.inner_margin = Margin::same(0.0);

    style.tab.active.bg_fill = BG_PANEL;
    style.tab.active.text_color = TEXT_PRIMARY;
    style.tab.active.outline_color = BORDER;

    style.tab.focused.bg_fill = BG_ELEVATED;
    style.tab.focused.text_color = TEXT_PRIMARY;
    style.tab.focused.outline_color = ACCENT;

    style.tab.inactive.bg_fill = BG_BASE;
    style.tab.inactive.text_color = TEXT_SECONDARY;
    style.tab.inactive.outline_color = Color32::TRANSPARENT;

    style.tab.hovered.bg_fill = BG_HOVER;
    style.tab.hovered.text_color = TEXT_PRIMARY;
    style.tab.hovered.outline_color = BORDER;

    style
}

pub fn card_frame() -> Frame {
    Frame::none()
        .fill(BG_ELEVATED)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(egui::Rounding::same(6.0))
        .inner_margin(Margin::same(10.0))
}

pub fn pill_button(ui: &mut egui::Ui, label: &str, fill: Color32, text_color: Color32) -> egui::Response {
    let btn = egui::Button::new(egui::RichText::new(label).color(text_color).strong().size(12.0))
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, fill.gamma_multiply(1.25)))
        .rounding(egui::Rounding::same(14.0));
    ui.add(btn)
}

pub fn subtle_pill_button(ui: &mut egui::Ui, label: &str, accent: Color32) -> egui::Response {
    let bg = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 28);
    let stroke = Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 95);
    let btn = egui::Button::new(egui::RichText::new(label).color(accent).strong().size(12.0))
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, stroke))
        .rounding(egui::Rounding::same(14.0));
    ui.add(btn)
}

pub fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    let bg = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 32);
    let stroke = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 90);
    Frame::none()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, stroke))
        .rounding(egui::Rounding::same(10.0))
        .inner_margin(Margin::symmetric(7.0, 2.0))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).color(color).size(11.0).strong());
        });
}

/// Renders a 3-pane horizontal studio workspace (Left | Center | Right) with
/// strictly user-controlled resizable vertical splitters.
#[allow(clippy::too_many_arguments)]
pub fn show_resizable_3pane<S>(
    ui: &mut egui::Ui,
    id_salt: &str,
    left_width: &mut f32,
    left_range: std::ops::RangeInclusive<f32>,
    right_width: &mut f32,
    right_range: std::ops::RangeInclusive<f32>,
    min_center_width: f32,
    state: &mut S,
    add_left: impl FnOnce(&mut S, &mut egui::Ui),
    add_center: impl FnOnce(&mut S, &mut egui::Ui),
    add_right: impl FnOnce(&mut S, &mut egui::Ui),
) {
    let full_rect = ui.available_rect_before_wrap();
    if full_rect.width() <= 1.0 || full_rect.height() <= 1.0 {
        return;
    }

    const DIVIDER_W: f32 = 5.0;
    let total_w = full_rect.width();
    let left_id = ui.id().with(id_salt).with("__left_split");
    let right_id = ui.id().with(id_salt).with("__right_split");

    let left_min = *left_range.start();
    let left_max = *left_range.end();
    let right_min = *right_range.start();
    let right_max = *right_range.end();

    if let Some(resp) = ui.ctx().read_response(left_id) {
        if resp.dragged() {
            if let Some(pointer) = resp.interact_pointer_pos() {
                let max_allowed = left_max.min(
                    (total_w - *right_width - 2.0 * DIVIDER_W - min_center_width).max(left_min),
                );
                *left_width = (pointer.x - full_rect.min.x).clamp(left_min, max_allowed);
            }
        }
    }
    if let Some(resp) = ui.ctx().read_response(right_id) {
        if resp.dragged() {
            if let Some(pointer) = resp.interact_pointer_pos() {
                let max_allowed = right_max.min(
                    (total_w - *left_width - 2.0 * DIVIDER_W - min_center_width).max(right_min),
                );
                *right_width = (full_rect.max.x - pointer.x).clamp(right_min, max_allowed);
            }
        }
    }

    let mut lw = left_width.clamp(left_min, left_max);
    let mut rw = right_width.clamp(right_min, right_max);
    let avail_for_sides = (total_w - 2.0 * DIVIDER_W - min_center_width).max(0.0);
    if lw + rw > avail_for_sides && lw + rw > 0.0 {
        let scale = avail_for_sides / (lw + rw);
        lw = (lw * scale).floor();
        rw = (rw * scale).floor();
    }

    let left_rect = egui::Rect::from_min_max(
        full_rect.min,
        egui::Pos2::new(full_rect.min.x + lw, full_rect.max.y),
    );
    let left_sep_rect = egui::Rect::from_min_max(
        egui::Pos2::new(left_rect.max.x, full_rect.min.y),
        egui::Pos2::new(left_rect.max.x + DIVIDER_W, full_rect.max.y),
    );
    let right_rect = egui::Rect::from_min_max(
        egui::Pos2::new(full_rect.max.x - rw, full_rect.min.y),
        full_rect.max,
    );
    let right_sep_rect = egui::Rect::from_min_max(
        egui::Pos2::new(right_rect.min.x - DIVIDER_W, full_rect.min.y),
        egui::Pos2::new(right_rect.min.x, full_rect.max.y),
    );
    let center_rect = egui::Rect::from_min_max(
        egui::Pos2::new(left_sep_rect.max.x, full_rect.min.y),
        egui::Pos2::new(
            right_sep_rect.min.x.max(left_sep_rect.max.x),
            full_rect.max.y,
        ),
    );

    let outer_clip = ui.clip_rect();

    if left_rect.width() > 2.0 {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(ui.id().with(id_salt).with("__left_pane"))
                .max_rect(left_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(left_rect.intersect(outer_clip));
        Frame::none()
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .inner_margin(Margin::same(8.0))
            .show(&mut child, |ui| {
                let inner_w = (left_rect.width() - 16.0).max(0.0);
                let inner_h = (left_rect.height() - 16.0).max(0.0);
                ui.set_min_size(egui::Vec2::new(inner_w, inner_h));
                ui.set_max_width(inner_w);
                add_left(state, ui);
            });
    }

    if center_rect.width() > 2.0 {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(ui.id().with(id_salt).with("__center_pane"))
                .max_rect(center_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(center_rect.intersect(outer_clip));
        Frame::none()
            .fill(BG_BASE)
            .inner_margin(Margin::same(10.0))
            .show(&mut child, |ui| {
                let inner_w = (center_rect.width() - 20.0).max(0.0);
                let inner_h = (center_rect.height() - 20.0).max(0.0);
                ui.set_min_size(egui::Vec2::new(inner_w, inner_h));
                ui.set_max_width(inner_w);
                add_center(state, ui);
            });
    }

    if right_rect.width() > 2.0 {
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .id_salt(ui.id().with(id_salt).with("__right_pane"))
                .max_rect(right_rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(right_rect.intersect(outer_clip));
        Frame::none()
            .fill(BG_PANEL)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .inner_margin(Margin::same(8.0))
            .show(&mut child, |ui| {
                let inner_w = (right_rect.width() - 16.0).max(0.0);
                let inner_h = (right_rect.height() - 16.0).max(0.0);
                ui.set_min_size(egui::Vec2::new(inner_w, inner_h));
                ui.set_max_width(inner_w);
                add_right(state, ui);
            });
    }

    let left_grab = left_sep_rect.expand2(egui::vec2(2.0, 0.0));
    let left_resp = ui.interact(left_grab, left_id, egui::Sense::drag());
    if left_resp.dragged() {
        if let Some(pointer) = left_resp.interact_pointer_pos() {
            let max_allowed = left_max.min(
                (total_w - *right_width - 2.0 * DIVIDER_W - min_center_width).max(left_min),
            );
            *left_width = (pointer.x - full_rect.min.x).clamp(left_min, max_allowed);
        }
    }
    let right_grab = right_sep_rect.expand2(egui::vec2(2.0, 0.0));
    let right_resp = ui.interact(right_grab, right_id, egui::Sense::drag());
    if right_resp.dragged() {
        if let Some(pointer) = right_resp.interact_pointer_pos() {
            let max_allowed = right_max.min(
                (total_w - *left_width - 2.0 * DIVIDER_W - min_center_width).max(right_min),
            );
            *right_width = (full_rect.max.x - pointer.x).clamp(right_min, max_allowed);
        }
    }

    for (sep_rect, resp) in [(left_sep_rect, &left_resp), (right_sep_rect, &right_resp)] {
        let active = resp.dragged();
        let hovered = resp.hovered();
        if active || hovered {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        }
        let line_color = if active {
            ACCENT_HOVER
        } else if hovered {
            ACCENT
        } else {
            BORDER
        };
        let line_w = if active || hovered { 2.0_f32 } else { 1.0_f32 };
        let cx = ui.painter().round_to_pixel_center(sep_rect.center().x);
        ui.painter()
            .vline(cx, sep_rect.y_range(), Stroke::new(line_w, line_color));
    }

    ui.advance_cursor_after_rect(full_rect);
}

/// Draws an O(1) GPU-tiled transparency checkerboard clipped to the visible viewport.
/// Uses a cached 2×2 repeating NEAREST texture so zooming large canvases stays 60 FPS.
pub fn draw_checkerboard(
    ctx: &Context,
    painter: &egui::Painter,
    rect: egui::Rect,
    cell_size: f32,
) {
    let visible = rect.intersect(painter.clip_rect());
    if !visible.is_positive() {
        return;
    }

    let tex_id = egui::Id::new("divyr_checkerboard_tex_v1");
    let tex: egui::TextureHandle = match ctx.data(|d| d.get_temp::<egui::TextureHandle>(tex_id)) {
        Some(existing) => existing,
        None => {
            let c1 = Color32::from_rgb(0x1B, 0x20, 0x2D);
            let c2 = Color32::from_rgb(0x26, 0x2D, 0x3E);
            let img = egui::ColorImage {
                size: [2, 2],
                pixels: vec![c1, c2, c2, c1],
            };
            let handle = ctx.load_texture(
                "divyr_checkerboard_2x2",
                img,
                egui::TextureOptions::NEAREST_REPEAT,
            );
            ctx.data_mut(|d| d.insert_temp(tex_id, handle.clone()));
            handle
        }
    };

    let step = cell_size.max(4.0);
    let tile = step * 2.0;
    let u0 = (visible.left() - rect.left()) / tile;
    let v0 = (visible.top() - rect.top()) / tile;
    let u1 = (visible.right() - rect.left()) / tile;
    let v1 = (visible.bottom() - rect.top()) / tile;

    painter.image(
        tex.id(),
        visible,
        egui::Rect::from_min_max(egui::pos2(u0, v0), egui::pos2(u1, v1)),
        Color32::WHITE,
    );
}

/// Renders a numeric input (`add_value`) paired with stacked up/down spinner arrows.
/// Returns `+1` if Up was clicked, `-1` if Down was clicked, or `0`.
pub fn spinner_with_arrows(
    ui: &mut egui::Ui,
    can_up: bool,
    can_down: bool,
    up_tooltip: &str,
    down_tooltip: &str,
    add_value: impl FnOnce(&mut egui::Ui),
) -> i32 {
    let mut delta = 0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 2.0;
        add_value(ui);

        let arrow_w = 15.0;
        let arrow_h = 10.0;
        let (stack_rect, _) =
            ui.allocate_exact_size(egui::vec2(arrow_w, arrow_h * 2.0 + 1.0), egui::Sense::hover());

        let up_rect = egui::Rect::from_min_size(stack_rect.min, egui::vec2(arrow_w, arrow_h));
        let down_rect = egui::Rect::from_min_size(
            egui::pos2(stack_rect.min.x, stack_rect.min.y + arrow_h + 1.0),
            egui::vec2(arrow_w, arrow_h),
        );

        let up_id = ui.id().with(("spin_up", stack_rect.min.x as i32, stack_rect.min.y as i32));
        let down_id = ui
            .id()
            .with(("spin_dn", stack_rect.min.x as i32, stack_rect.min.y as i32));

        let up_resp = ui
            .interact(
                up_rect,
                up_id,
                if can_up {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            )
            .on_hover_text(up_tooltip);
        let down_resp = ui
            .interact(
                down_rect,
                down_id,
                if can_down {
                    egui::Sense::click()
                } else {
                    egui::Sense::hover()
                },
            )
            .on_hover_text(down_tooltip);

        if can_up && up_resp.clicked() {
            delta += 1;
        }
        if can_down && down_resp.clicked() {
            delta -= 1;
        }

        let painter = ui.painter();
        let draw_btn = |rect: egui::Rect, enabled: bool, hovered: bool, up: bool| {
            let fill = if !enabled {
                BG_PANEL
            } else if hovered {
                BG_HOVER
            } else {
                BG_ELEVATED
            };
            let stroke_col = if hovered && enabled {
                ACCENT
            } else {
                BORDER_STRONG
            };
            let arrow_col = if !enabled {
                TEXT_MUTED
            } else if hovered {
                Color32::WHITE
            } else {
                TEXT_PRIMARY
            };
            painter.rect(rect, 2.0, fill, Stroke::new(1.0_f32, stroke_col));
            let c = rect.center();
            let pts = if up {
                vec![
                    egui::pos2(c.x, c.y - 2.3),
                    egui::pos2(c.x - 3.3, c.y + 2.0),
                    egui::pos2(c.x + 3.3, c.y + 2.0),
                ]
            } else {
                vec![
                    egui::pos2(c.x, c.y + 2.3),
                    egui::pos2(c.x - 3.3, c.y - 2.0),
                    egui::pos2(c.x + 3.3, c.y - 2.0),
                ]
            };
            painter.add(egui::Shape::convex_polygon(pts, arrow_col, Stroke::NONE));
        };

        draw_btn(up_rect, can_up, up_resp.hovered(), true);
        draw_btn(down_rect, can_down, down_resp.hovered(), false);
    });
    delta
}

