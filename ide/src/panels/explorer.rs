use std::path::PathBuf;

use egui::{Color32, Pos2, Rect, ScrollArea, Sense, Shape, Stroke, Ui, Vec2};

use crate::project::{FileKind, FileNode};
use crate::theme;

pub enum ExplorerAction {
    None,
    OpenFile(PathBuf, FileKind),
    OpenExternal(PathBuf),
    DeletePath(PathBuf),
    OpenNewProjectModal,
    OpenProjectModal,
    NewFile,
    NewFpg,
    NewPixelArt,
    OpenSfxSynth,
    Refresh,
}

pub struct ExplorerPanel;

impl ExplorerPanel {
    pub fn ui(
        ui: &mut Ui,
        project_name: Option<&str>,
        tree: &[FileNode],
        active_file: Option<&PathBuf>,
    ) -> ExplorerAction {
        let mut action = ExplorerAction::None;

        // Compact single-row VS Code / Antigravity-style Explorer header
        egui::Frame::none()
            .fill(theme::BG_ELEVATED)
            .inner_margin(egui::Margin::symmetric(10.0, 5.0))
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let title = project_name
                        .map(|n| n.to_uppercase())
                        .unwrap_or_else(|| "NO PROJECT".to_string());
                    ui.label(
                        egui::RichText::new(title)
                            .strong()
                            .size(11.5)
                            .color(if project_name.is_some() {
                                theme::TEXT_SECONDARY
                            } else {
                                theme::TEXT_MUTED
                            }),
                    );

                    if project_name.is_some() {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;

                            if icon_button(ui, ExplorerIcon::Refresh, theme::TEXT_SECONDARY)
                                .on_hover_text("Refresh File Tree (Ctrl+R)")
                                .clicked()
                            {
                                action = ExplorerAction::Refresh;
                            }
                            if icon_button(ui, ExplorerIcon::NewFpg, theme::PURPLE)
                                .on_hover_text("New FPG Sprite Library")
                                .clicked()
                            {
                                action = ExplorerAction::NewFpg;
                            }
                            if icon_button(ui, ExplorerIcon::NewFile, theme::INFO)
                                .on_hover_text("New File (Ctrl+N)")
                                .clicked()
                            {
                                action = ExplorerAction::NewFile;
                            }
                        });
                    }
                });
            });

        egui::Frame::none()
            .fill(theme::BG_PANEL)
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                if project_name.is_none() {
                    ui.add_space(10.0);
                    ui.label(
                        egui::RichText::new("No project open")
                            .color(theme::TEXT_MUTED)
                            .italics(),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if theme::subtle_pill_button(ui, "Open Project…", theme::INFO).clicked() {
                            action = ExplorerAction::OpenProjectModal;
                        }
                        if theme::subtle_pill_button(ui, "+ New Project", theme::ACCENT).clicked() {
                            action = ExplorerAction::OpenNewProjectModal;
                        }
                    });
                    return;
                }

                ScrollArea::vertical()
                    .id_salt("explorer_tree_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for node in tree {
                            render_node(ui, node, active_file, &mut action);
                        }
                    });
            });

        action
    }
}

#[derive(Clone, Copy)]
enum ExplorerIcon {
    NewFile,
    NewFpg,
    Refresh,
}

fn icon_button(ui: &mut Ui, icon: ExplorerIcon, hover_accent: Color32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    let painter = ui.painter();

    if resp.hovered() {
        painter.rect_filled(rect, 4.0, theme::BG_HOVER);
    }

    let fg = if resp.hovered() {
        hover_accent
    } else {
        theme::TEXT_SECONDARY
    };
    let c = rect.center();
    let stroke = Stroke::new(1.3_f32, fg);

    match icon {
        ExplorerIcon::NewFile => {
            // Document outline + small plus
            let doc = Rect::from_center_size(Pos2::new(c.x - 1.0, c.y), Vec2::new(9.5, 12.0));
            painter.rect_stroke(doc, 1.5, stroke);
            let px = c.x + 4.5;
            let py = c.y + 4.0;
            painter.line_segment([Pos2::new(px - 2.5, py), Pos2::new(px + 2.5, py)], stroke);
            painter.line_segment([Pos2::new(px, py - 2.5), Pos2::new(px, py + 2.5)], stroke);
        }
        ExplorerIcon::NewFpg => {
            // 2x2 sprite atlas grid
            let s = 4.2;
            let g = 1.6;
            for ry in 0..2 {
                for rx in 0..2 {
                    let x = c.x - s - g * 0.5 + rx as f32 * (s + g);
                    let y = c.y - s - g * 0.5 + ry as f32 * (s + g);
                    let cell = Rect::from_min_size(Pos2::new(x, y), Vec2::splat(s));
                    painter.rect_stroke(cell, 1.0, stroke);
                }
            }
        }
        ExplorerIcon::Refresh => {
            // Crisp refresh glyph
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                "↻",
                egui::FontId::proportional(14.0),
                fg,
            );
        }
    }

    resp
}

fn triangle_toggle_button(ui: &mut Ui, is_open: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::click());
    let painter = ui.painter();
    if resp.hovered() {
        painter.rect_filled(rect, 3.0, theme::BG_HOVER);
    }
    let c = rect.center();
    let col = if resp.hovered() {
        theme::TEXT_PRIMARY
    } else {
        theme::TEXT_SECONDARY
    };
    let pts = if is_open {
        vec![
            Pos2::new(c.x - 3.5, c.y - 2.0),
            Pos2::new(c.x + 3.5, c.y - 2.0),
            Pos2::new(c.x, c.y + 3.0),
        ]
    } else {
        vec![
            Pos2::new(c.x - 2.0, c.y - 3.5),
            Pos2::new(c.x + 3.0, c.y),
            Pos2::new(c.x - 2.0, c.y + 3.5),
        ]
    };
    painter.add(Shape::convex_polygon(pts, col, Stroke::NONE));
    resp
}

fn file_badge(kind: FileKind) -> (&'static str, Color32) {
    match kind {
        FileKind::Directory => ("DIR", theme::TEXT_MUTED),
        FileKind::FpgDir => ("FPG", theme::PURPLE),
        FileKind::Python => ("PY", theme::INFO),
        FileKind::Manifest => ("CFG", theme::ACCENT_HOVER),
        FileKind::FpgAtlas => ("FPG", theme::PURPLE),
        FileKind::Tilemap => ("MAP", theme::SUCCESS),
        FileKind::Scene3D => ("SCN", theme::SUCCESS),
        FileKind::Model3D => ("3D", Color32::from_rgb(0x2D, 0xD4, 0xBF)),
        FileKind::Material => ("MTL", theme::TEXT_SECONDARY),
        FileKind::Shader => ("SHD", Color32::from_rgb(0xFB, 0x92, 0x3C)),
        FileKind::BlenderSource => ("BLD", theme::WARNING),
        FileKind::UiLayout => ("UI", theme::ACCENT_HOVER),
        FileKind::UiStyle => ("CSS", theme::INFO),
        FileKind::Image => ("PNG", theme::WARNING),
        FileKind::Audio => ("AUD", Color32::from_rgb(0xEC, 0x48, 0x99)),
        FileKind::Json => ("JSN", theme::TEXT_SECONDARY),
        FileKind::Other => ("TXT", theme::TEXT_MUTED),
    }
}

fn render_node(
    ui: &mut Ui,
    node: &FileNode,
    active_file: Option<&PathBuf>,
    action: &mut ExplorerAction,
) {
    let (tag, color) = file_badge(node.kind);

    match node.kind {
        FileKind::Directory => {
            let header = egui::CollapsingHeader::new(
                egui::RichText::new(&node.name)
                    .color(theme::TEXT_PRIMARY)
                    .size(12.5),
            )
            .id_salt(&node.path)
            .default_open(matches!(
                node.name.as_str(),
                "assets" | "maps" | "ui" | "models" | "shaders" | "scenes" | "textures"
            ))
            .show(ui, |ui| {
                for child in &node.children {
                    render_node(ui, child, active_file, action);
                }
            });
            header.header_response.context_menu(|ui| {
                if ui
                    .button(egui::RichText::new("Delete Folder…").color(theme::DANGER))
                    .clicked()
                {
                    *action = ExplorerAction::DeletePath(node.path.clone());
                    ui.close_menu();
                }
            });
        }
        FileKind::FpgDir => {
            let state_id = ui.make_persistent_id(format!("fpg_tree_{}", node.path.display()));
            let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                state_id,
                false,
            );
            let header_resp = ui
                .horizontal(|ui| {
                    if triangle_toggle_button(ui, state.is_open())
                        .on_hover_text("Expand/collapse .dfpg files")
                        .clicked()
                    {
                        state.toggle(ui);
                    }
                    ui.label(
                        egui::RichText::new(format!("[{tag}]"))
                            .monospace()
                            .size(10.5)
                            .color(color),
                    );
                    let is_active = active_file == Some(&node.path);
                    let label_resp = ui
                        .selectable_label(
                            is_active,
                            egui::RichText::new(&node.name)
                                .color(theme::TEXT_PRIMARY)
                                .size(12.5),
                        )
                        .on_hover_text("Open in FPG Sprite Library Editor (right-click for options)");
                    if label_resp.clicked() {
                        *action = ExplorerAction::OpenFile(node.path.clone(), FileKind::FpgDir);
                    }
                    label_resp.context_menu(|ui| {
                        if ui.button("Open in FPG Editor").clicked() {
                            *action = ExplorerAction::OpenFile(node.path.clone(), FileKind::FpgDir);
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui
                            .button(
                                egui::RichText::new("Delete FPG Library…").color(theme::DANGER),
                            )
                            .clicked()
                        {
                            *action = ExplorerAction::DeletePath(node.path.clone());
                            ui.close_menu();
                        }
                    });

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button(
                                egui::RichText::new("×")
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                            )
                            .on_hover_text(format!("Delete {}", node.name))
                            .clicked()
                        {
                            *action = ExplorerAction::DeletePath(node.path.clone());
                        }
                    });
                })
                .response;
            state.show_body_indented(&header_resp, ui, |ui| {
                for child in &node.children {
                    render_node(ui, child, active_file, action);
                }
            });
        }
        _ => {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("[{tag}]"))
                        .monospace()
                        .size(10.5)
                        .color(color),
                );
                let is_active = active_file == Some(&node.path);
                let label_resp = ui
                    .selectable_label(
                        is_active,
                        egui::RichText::new(&node.name)
                            .color(theme::TEXT_PRIMARY)
                            .size(12.5),
                    )
                    .on_hover_text("Click to open (right-click to delete)");
                if label_resp.clicked() {
                    if node.kind == FileKind::BlenderSource {
                        *action = ExplorerAction::OpenExternal(node.path.clone());
                    } else {
                        *action = ExplorerAction::OpenFile(node.path.clone(), node.kind);
                    }
                }
                label_resp.context_menu(|ui| {
                    if node.kind != FileKind::BlenderSource && ui.button("Open").clicked() {
                        *action = ExplorerAction::OpenFile(node.path.clone(), node.kind);
                        ui.close_menu();
                    }
                    if ui.button("Open in External Editor").clicked() {
                        *action = ExplorerAction::OpenExternal(node.path.clone());
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui
                        .button(egui::RichText::new("Delete File…").color(theme::DANGER))
                        .clicked()
                    {
                        *action = ExplorerAction::DeletePath(node.path.clone());
                        ui.close_menu();
                    }
                });

                if node.kind != FileKind::Manifest {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .small_button(
                                egui::RichText::new("×")
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                            )
                            .on_hover_text(format!("Delete {}", node.name))
                            .clicked()
                        {
                            *action = ExplorerAction::DeletePath(node.path.clone());
                        }
                    });
                }
            });
        }
    }
}
