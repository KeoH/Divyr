use std::collections::{HashMap, VecDeque};

use egui::{Color32, Pos2, ScrollArea, Sense, Stroke, Ui, Vec2};

use crate::editors::scene_3d::POST_EFFECT_PRESETS;
use crate::ipc::{
    DebugDraw3DState, IpcCommand, ProcessDetail, ProcessSummary, ProcessTransformUpdate,
    Scene3DResult, TelemetryResult, UiDocumentSummary, UiNodeDetail, UiNodeSummary,
};
use crate::theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InspectorTab {
    Processes,
    UiTree,
    Scene3D,
}

pub struct InspectorPanel {
    pub debug_port: u16,
    pub active_tab: InspectorTab,
    pub processes: Vec<ProcessSummary>,
    pub selected_pid: Option<u64>,
    pub selected_detail: Option<ProcessDetail>,
    pub ui_documents: Vec<UiDocumentSummary>,
    pub selected_ui_node: Option<(String, String)>,
    pub selected_ui_detail: Option<UiNodeDetail>,
    pub highlighted_ui_node: Option<(String, String)>,
    pub ui_live_highlight: bool,
    pub ui_style_key: String,
    pub ui_style_val: String,
    pub scene_3d: Option<Scene3DResult>,
    pub debug_draw_3d: DebugDraw3DState,
    pub post_effects: Vec<String>,
    pub telemetry: Option<TelemetryResult>,
    pub paused: bool,
    pub frame_number: u64,
    pub fps_history: VecDeque<f32>,
    pub logic_ms_history: VecDeque<f32>,
    pub render_ms_history: VecDeque<f32>,
    pub last_error: Option<String>,
}

impl Default for InspectorPanel {
    fn default() -> Self {
        Self {
            debug_port: crate::ipc::DEFAULT_DEBUG_PORT,
            active_tab: InspectorTab::Processes,
            processes: Vec::new(),
            selected_pid: None,
            selected_detail: None,
            ui_documents: Vec::new(),
            selected_ui_node: None,
            selected_ui_detail: None,
            highlighted_ui_node: None,
            ui_live_highlight: true,
            ui_style_key: String::new(),
            ui_style_val: String::new(),
            scene_3d: None,
            debug_draw_3d: DebugDraw3DState::default(),
            post_effects: Vec::new(),
            telemetry: None,
            paused: false,
            frame_number: 0,
            fps_history: VecDeque::with_capacity(90),
            logic_ms_history: VecDeque::with_capacity(90),
            render_ms_history: VecDeque::with_capacity(90),
            last_error: None,
        }
    }
}

impl InspectorPanel {
    pub fn clear_live_state(&mut self) {
        self.processes.clear();
        self.selected_detail = None;
        self.selected_pid = None;
        self.ui_documents.clear();
        self.selected_ui_node = None;
        self.selected_ui_detail = None;
        self.highlighted_ui_node = None;
        self.scene_3d = None;
        self.debug_draw_3d = DebugDraw3DState::default();
        self.post_effects.clear();
    }

    pub fn push_telemetry(&mut self, t: TelemetryResult) {
        self.paused = t.paused;
        self.frame_number = t.frame_number;
        if self.fps_history.len() >= 90 {
            self.fps_history.pop_front();
        }
        if self.logic_ms_history.len() >= 90 {
            self.logic_ms_history.pop_front();
        }
        if self.render_ms_history.len() >= 90 {
            self.render_ms_history.pop_front();
        }
        self.fps_history.push_back(t.fps as f32);
        self.logic_ms_history.push_back(t.logic_ms as f32);
        self.render_ms_history.push_back(t.render_ms as f32);
        self.telemetry = Some(t);
    }

    pub fn ui(
        &mut self,
        ui: &mut Ui,
        connected: bool,
        engine_version: Option<&str>,
        engine_mode: Option<&str>,
        engine_backend: Option<&str>,
    ) -> Vec<IpcCommand> {
        let mut commands = Vec::new();

        egui::Frame::none()
            .fill(theme::BG_PANEL)
            .inner_margin(egui::Margin::same(8.0))
            .show(ui, |ui| {
                // Connection header
                theme::card_frame().show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if connected {
                            theme::badge(ui, "IPC CONNECTED", theme::SUCCESS);
                            if let Some(ver) = engine_version {
                                ui.label(egui::RichText::new(format!("v{ver}")).color(theme::TEXT_MUTED).size(11.0));
                            }
                            if let Some(mode) = engine_mode {
                                theme::badge(ui, &mode.to_uppercase(), theme::ACCENT_HOVER);
                            }
                            if let Some(be) = engine_backend {
                                theme::badge(ui, be, theme::INFO);
                            }
                        } else {
                            theme::badge(ui, "DISCONNECTED", theme::TEXT_MUTED);
                        }
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Port:").size(12.0).color(theme::TEXT_SECONDARY));
                        ui.add(egui::DragValue::new(&mut self.debug_port).range(1024..=65535));
                        if !connected {
                            if ui.small_button("Connect").clicked() {
                                commands.push(IpcCommand::Connect {
                                    host: crate::ipc::DEFAULT_DEBUG_HOST.to_string(),
                                    port: self.debug_port,
                                });
                            }
                        } else if ui.small_button("Disconnect").clicked() {
                            commands.push(IpcCommand::Disconnect);
                        }
                    });
                    if connected {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if self.paused {
                                if theme::subtle_pill_button(ui, "▶ Resume", theme::SUCCESS).clicked() {
                                    commands.push(IpcCommand::Resume);
                                }
                            } else if theme::subtle_pill_button(ui, "⏸ Pause", theme::WARNING).clicked() {
                                commands.push(IpcCommand::Pause);
                            }
                            if theme::subtle_pill_button(ui, "⏭ Step", theme::INFO).clicked() {
                                commands.push(IpcCommand::StepFrame(1));
                            }
                        });
                    }
                    if let Some(err) = &self.last_error {
                        ui.label(egui::RichText::new(err).color(theme::DANGER).size(11.0));
                    }
                });

                ui.add_space(8.0);

                // Live Telemetry & Sparklines
                theme::card_frame().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(egui::RichText::new("Live Telemetry").strong().color(theme::TEXT_PRIMARY));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                egui::RichText::new(format!("Frame #{}", self.frame_number))
                                    .monospace()
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                    });

                    if let Some(t) = &self.telemetry {
                        ui.horizontal_wrapped(|ui| {
                            theme::badge(ui, &format!("{:.1} FPS", t.fps), theme::SUCCESS);
                            theme::badge(ui, &format!("Logic {:.2}ms", t.logic_ms), theme::INFO);
                            theme::badge(ui, &format!("Render {:.2}ms", t.render_ms), theme::PURPLE);
                            theme::badge(ui, &format!("{} procs", t.process_count), theme::ACCENT_HOVER);
                            if t.ui_node_count > 0 || t.ui_ms > 0.0 {
                                theme::badge(
                                    ui,
                                    &format!("UI {:.2}ms ({})", t.ui_ms, t.ui_node_count),
                                    theme::WARNING,
                                );
                            }
                            if t.draw_calls > 0 || t.triangles > 0 {
                                theme::badge(
                                    ui,
                                    &format!("{} draws · {} tris", t.draw_calls, t.triangles),
                                    Color32::from_rgb(0x2D, 0xD4, 0xBF),
                                );
                            }
                            if t.physics_ms > 0.0 {
                                theme::badge(
                                    ui,
                                    &format!("Phys {:.2}ms", t.physics_ms),
                                    theme::WARNING,
                                );
                            }
                        });
                    } else {
                        ui.label(
                            egui::RichText::new("Launch in Debug mode to stream telemetry.")
                                .color(theme::TEXT_MUTED)
                                .size(11.5),
                        );
                    }

                    ui.add_space(6.0);
                    draw_sparkline(
                        ui,
                        "FPS",
                        &self.fps_history,
                        0.0,
                        120.0,
                        theme::SUCCESS,
                    );
                    ui.add_space(4.0);
                    draw_dual_sparkline(
                        ui,
                        "Logic (sky) vs Render (purple) ms",
                        &self.logic_ms_history,
                        &self.render_ms_history,
                        16.7,
                        theme::INFO,
                        theme::PURPLE,
                    );
                });

                ui.add_space(8.0);

                // Sub-tab switcher: [ Processes | UI Tree | 3D Scene ]
                let prev_tab = self.active_tab;
                ui.horizontal_wrapped(|ui| {
                    let proc_label = format!("Processes ({})", self.processes.len());
                    let ui_label = format!("UI Tree ({})", self.ui_documents.len());
                    ui.selectable_value(&mut self.active_tab, InspectorTab::Processes, proc_label);
                    ui.selectable_value(&mut self.active_tab, InspectorTab::UiTree, ui_label);
                    ui.selectable_value(&mut self.active_tab, InspectorTab::Scene3D, "3D Scene");
                });
                if prev_tab != self.active_tab && connected {
                    match self.active_tab {
                        InspectorTab::UiTree => {
                            commands.push(IpcCommand::GetUiTree { doc_id: None });
                        }
                        InspectorTab::Scene3D => {
                            if self.highlighted_ui_node.is_some() {
                                self.highlighted_ui_node = None;
                                commands.push(IpcCommand::HighlightUiNode {
                                    doc_id: None,
                                    node_id: None,
                                });
                            }
                            commands.push(IpcCommand::GetScene3D);
                        }
                        InspectorTab::Processes => {
                            if self.highlighted_ui_node.is_some() {
                                self.highlighted_ui_node = None;
                                commands.push(IpcCommand::HighlightUiNode {
                                    doc_id: None,
                                    node_id: None,
                                });
                            }
                        }
                    }
                }
                ui.add_space(4.0);

                match self.active_tab {
                    InspectorTab::Processes => {
                        self.render_processes_tab(ui, connected, &mut commands);
                    }
                    InspectorTab::UiTree => {
                        self.render_ui_tree_tab(ui, connected, &mut commands);
                    }
                    InspectorTab::Scene3D => {
                        self.render_scene_3d_tab(ui, connected, &mut commands);
                    }
                }
            });

        commands
    }

    fn render_processes_tab(
        &mut self,
        ui: &mut Ui,
        connected: bool,
        commands: &mut Vec<IpcCommand>,
    ) {
        // Process Tree
        egui::Frame::none()
            .fill(theme::BG_BASE)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .rounding(6.0)
            .inner_margin(6.0)
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("inspector_proc_tree")
                    .max_height(210.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.processes.is_empty() {
                            ui.label(
                                egui::RichText::new("No active processes")
                                    .color(theme::TEXT_MUTED)
                                    .italics(),
                            );
                        } else {
                            let mut children_map: HashMap<Option<u64>, Vec<&ProcessSummary>> =
                                HashMap::new();
                            let ids: std::collections::HashSet<u64> =
                                self.processes.iter().map(|p| p.id).collect();
                            for p in &self.processes {
                                let parent = p.father_id.filter(|fid| ids.contains(fid));
                                children_map.entry(parent).or_default().push(p);
                            }
                            render_process_subtree(
                                ui,
                                None,
                                0,
                                &children_map,
                                &mut self.selected_pid,
                                commands,
                            );
                        }
                    });
            });

        ui.add_space(8.0);

        // Selected Process Inspector + Live Transform + Signals
        if let Some(pid) = self.selected_pid {
            let summary = self
                .selected_detail
                .as_ref()
                .filter(|d| d.summary.id == pid)
                .map(|d| d.summary.clone())
                .or_else(|| self.processes.iter().find(|p| p.id == pid).cloned());

            if let Some(p) = summary {
                theme::card_frame().show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{} #{}", p.proc_type, p.id))
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        theme::badge(ui, &p.state, state_color(&p.state));
                        if p.space != "2d" {
                            let sp_col = if p.space == "billboard" {
                                theme::PURPLE
                            } else {
                                Color32::from_rgb(0x2D, 0xD4, 0xBF)
                            };
                            theme::badge(ui, &p.space.to_uppercase(), sp_col);
                        }
                        if !p.visible {
                            theme::badge(ui, "HIDDEN", theme::TEXT_MUTED);
                        }
                    });
                    ui.add_space(4.0);

                    let is_spatial_3d = p.space == "3d"
                        || p.space == "billboard"
                        || p.rot.is_some()
                        || p.scale3d.is_some()
                        || p.model.is_some()
                        || p.billboard.is_some();

                    let mut upd = ProcessTransformUpdate {
                        process_id: pid,
                        ..Default::default()
                    };
                    let mut tx_changed = false;

                    egui::Grid::new("proc_vars_grid")
                        .num_columns(2)
                        .spacing([12.0, 3.0])
                        .show(ui, |ui| {
                            if is_spatial_3d {
                                let mut x = p.x;
                                let mut y = p.y;
                                let mut z = p.z;
                                ui.label(egui::RichText::new("pos (x,y,z)").color(theme::TEXT_MUTED).size(11.5));
                                ui.add_enabled_ui(connected, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 3.0;
                                        if ui.add(egui::DragValue::new(&mut x).speed(0.1).max_decimals(2)).changed() {
                                            upd.x = Some(x);
                                            tx_changed = true;
                                        }
                                        if ui.add(egui::DragValue::new(&mut y).speed(0.1).max_decimals(2)).changed() {
                                            upd.y = Some(y);
                                            tx_changed = true;
                                        }
                                        if ui.add(egui::DragValue::new(&mut z).speed(0.1).max_decimals(2)).changed() {
                                            upd.z = Some(z);
                                            tx_changed = true;
                                        }
                                    });
                                });
                                ui.end_row();

                                let [mut rx, mut ry, mut rz] = p.rot.unwrap_or([0.0, 0.0, 0.0]);
                                ui.label(egui::RichText::new("rot (deg)").color(theme::TEXT_MUTED).size(11.5));
                                ui.add_enabled_ui(connected, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 3.0;
                                        if ui.add(egui::DragValue::new(&mut rx).speed(1.0).max_decimals(1)).changed() {
                                            upd.rx = Some(rx);
                                            tx_changed = true;
                                        }
                                        if ui.add(egui::DragValue::new(&mut ry).speed(1.0).max_decimals(1)).changed() {
                                            upd.ry = Some(ry);
                                            tx_changed = true;
                                        }
                                        if ui.add(egui::DragValue::new(&mut rz).speed(1.0).max_decimals(1)).changed() {
                                            upd.rz = Some(rz);
                                            tx_changed = true;
                                        }
                                    });
                                });
                                ui.end_row();

                                let [mut sx, mut sy, mut sz] = p.scale3d.unwrap_or([1.0, 1.0, 1.0]);
                                ui.label(egui::RichText::new("scale3d").color(theme::TEXT_MUTED).size(11.5));
                                ui.add_enabled_ui(connected, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 3.0;
                                        let mut s_chg = false;
                                        s_chg |= ui.add(egui::DragValue::new(&mut sx).speed(0.05).range(0.01..=100.0).max_decimals(2)).changed();
                                        s_chg |= ui.add(egui::DragValue::new(&mut sy).speed(0.05).range(0.01..=100.0).max_decimals(2)).changed();
                                        s_chg |= ui.add(egui::DragValue::new(&mut sz).speed(0.05).range(0.01..=100.0).max_decimals(2)).changed();
                                        if s_chg {
                                            upd.scale3d = Some([sx, sy, sz]);
                                            tx_changed = true;
                                        }
                                    });
                                });
                                ui.end_row();

                                let mut vis = p.visible;
                                ui.label(egui::RichText::new("visible").color(theme::TEXT_MUTED).size(11.5));
                                ui.add_enabled_ui(connected, |ui| {
                                    if ui.checkbox(&mut vis, "").changed() {
                                        upd.visible = Some(vis);
                                        tx_changed = true;
                                    }
                                });
                                ui.end_row();

                                if let Some(ref model) = p.model {
                                    kv_row(ui, "model", model);
                                }
                                if let Some(ref bb) = p.billboard {
                                    kv_row(ui, "billboard", bb);
                                }
                                if p.graph > 0 || p.fpg > 0 {
                                    kv_row(ui, "graph / fpg", &format!("{} / {}", p.graph, p.fpg));
                                }
                                kv_row(ui, "priority", &format!("{}", p.priority));
                            } else {
                                let mut x = p.x;
                                let mut y = p.y;
                                let mut z = p.z;
                                ui.label(egui::RichText::new("x / y / z").color(theme::TEXT_MUTED).size(11.5));
                                ui.add_enabled_ui(connected, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 3.0;
                                        if ui.add(egui::DragValue::new(&mut x).speed(1.0).max_decimals(1)).changed() {
                                            upd.x = Some(x);
                                            tx_changed = true;
                                        }
                                        if ui.add(egui::DragValue::new(&mut y).speed(1.0).max_decimals(1)).changed() {
                                            upd.y = Some(y);
                                            tx_changed = true;
                                        }
                                        if ui.add(egui::DragValue::new(&mut z).speed(1.0).max_decimals(0)).changed() {
                                            upd.z = Some(z);
                                            tx_changed = true;
                                        }
                                    });
                                });
                                ui.end_row();

                                let mut size_val = p.size;
                                let mut angle_val = p.angle;
                                ui.label(egui::RichText::new("size / angle").color(theme::TEXT_MUTED).size(11.5));
                                ui.add_enabled_ui(connected, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        if ui.add(egui::DragValue::new(&mut size_val).speed(1.0).range(1.0..=1000.0).suffix("%")).changed() {
                                            upd.size = Some(size_val);
                                            tx_changed = true;
                                        }
                                        if ui.add(egui::DragValue::new(&mut angle_val).speed(1.0).suffix("°")).changed() {
                                            upd.angle = Some(angle_val);
                                            tx_changed = true;
                                        }
                                    });
                                });
                                ui.end_row();

                                let mut vis = p.visible;
                                ui.label(egui::RichText::new("visible").color(theme::TEXT_MUTED).size(11.5));
                                ui.add_enabled_ui(connected, |ui| {
                                    if ui.checkbox(&mut vis, "").changed() {
                                        upd.visible = Some(vis);
                                        tx_changed = true;
                                    }
                                });
                                ui.end_row();

                                kv_row(ui, "graph / fpg", &format!("{} / {}", p.graph, p.fpg));
                                kv_row(ui, "alpha / flags", &format!("{} / {}", p.alpha, p.flags));
                                kv_row(ui, "priority", &format!("{}", p.priority));
                            }
                        });

                    if tx_changed && connected {
                        commands.push(IpcCommand::SetProcessTransform(upd));
                    }

                    if let Some(detail) = self.selected_detail.as_ref().filter(|d| d.summary.id == pid) {
                        if !detail.locals.is_empty() {
                            ui.separator();
                            ui.label(
                                egui::RichText::new("Locals")
                                    .size(11.5)
                                    .strong()
                                    .color(theme::TEXT_SECONDARY),
                            );
                            for (k, v) in detail.locals.iter().take(6) {
                                ui.label(
                                    egui::RichText::new(format!("{k}: {v}"))
                                        .monospace()
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                            }
                        }
                    }

                    ui.add_space(6.0);
                    ui.label(
                        egui::RichText::new("Send Signal")
                            .size(11.5)
                            .strong()
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.horizontal_wrapped(|ui| {
                        for (sig, col) in [
                            ("S_KILL", theme::DANGER),
                            ("S_FREEZE", theme::INFO),
                            ("S_WAKEUP", theme::SUCCESS),
                            ("S_SLEEP", theme::WARNING),
                        ] {
                            if theme::subtle_pill_button(ui, sig, col).clicked() {
                                commands.push(IpcCommand::SendSignal {
                                    process_id: pid,
                                    signal: sig.to_string(),
                                });
                            }
                        }
                    });
                });
            }
        }
    }

    fn render_ui_tree_tab(
        &mut self,
        ui: &mut Ui,
        connected: bool,
        commands: &mut Vec<IpcCommand>,
    ) {
        ui.horizontal(|ui| {
            if connected {
                if ui.small_button("↻ Refresh").clicked() {
                    commands.push(IpcCommand::GetUiTree { doc_id: None });
                }
                if ui.small_button("Reload UI").clicked() {
                    commands.push(IpcCommand::ReloadUi { path: None });
                }
            }
            let prev_hl = self.ui_live_highlight;
            ui.checkbox(&mut self.ui_live_highlight, "Highlight");
            if prev_hl && !self.ui_live_highlight && connected && self.highlighted_ui_node.is_some()
            {
                self.highlighted_ui_node = None;
                commands.push(IpcCommand::HighlightUiNode {
                    doc_id: None,
                    node_id: None,
                });
            }
        });
        ui.add_space(4.0);

        let mut hovered_node: Option<(String, String)> = None;

        egui::Frame::none()
            .fill(theme::BG_BASE)
            .stroke(Stroke::new(1.0_f32, theme::BORDER))
            .rounding(6.0)
            .inner_margin(6.0)
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("inspector_ui_tree")
                    .max_height(210.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.ui_documents.is_empty() {
                            ui.label(
                                egui::RichText::new(if connected {
                                    "No active UI documents"
                                } else {
                                    "Connect Debugger to inspect live UI"
                                })
                                .color(theme::TEXT_MUTED)
                                .italics(),
                            );
                        } else {
                            let docs = self.ui_documents.clone();
                            for doc in &docs {
                                let vis_tag = if doc.visible { "" } else { " [hidden]" };
                                let doc_header = format!(
                                    "📄 {} (z={}){}",
                                    doc.doc_id, doc.z, vis_tag
                                );
                                let cs_color = if doc.coordinate_space == "window" {
                                    theme::PURPLE
                                } else {
                                    theme::INFO
                                };
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(doc_header)
                                            .strong()
                                            .size(11.5)
                                            .color(theme::ACCENT_HOVER),
                                    )
                                    .on_hover_text(&doc.path);
                                    theme::badge(ui, &doc.coordinate_space, cs_color);
                                });
                                if let Some(root) = &doc.root {
                                    render_ui_subtree(
                                        ui,
                                        &doc.doc_id,
                                        root,
                                        0,
                                        &mut self.selected_ui_node,
                                        &mut hovered_node,
                                        commands,
                                    );
                                }
                                ui.add_space(4.0);
                            }
                        }
                    });
            });

        // Sync live highlight on hover or selection
        if connected && self.ui_live_highlight {
            let desired = hovered_node.or_else(|| self.selected_ui_node.clone());
            if desired != self.highlighted_ui_node {
                self.highlighted_ui_node = desired.clone();
                match desired {
                    Some((doc_id, node_id)) => {
                        commands.push(IpcCommand::HighlightUiNode {
                            doc_id: Some(doc_id),
                            node_id: Some(node_id),
                        });
                    }
                    None => {
                        commands.push(IpcCommand::HighlightUiNode {
                            doc_id: None,
                            node_id: None,
                        });
                    }
                }
            }
        }

        ui.add_space(8.0);

        // Selected UI Node Detail + Live Inline Style Editor
        if let Some((sel_doc, sel_node)) = self.selected_ui_node.clone() {
            if let Some(detail) = self
                .selected_ui_detail
                .clone()
                .filter(|d| d.doc_id == sel_doc && d.node_id == sel_node)
            {
                ScrollArea::vertical()
                    .id_salt("inspector_ui_detail_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        theme::card_frame().show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    egui::RichText::new(format_ui_node_label(
                                        &detail.tag,
                                        detail.id.as_deref(),
                                        &detail.classes,
                                    ))
                                    .strong()
                                    .monospace()
                                    .color(theme::TEXT_PRIMARY),
                                );
                                if !detail.visible {
                                    theme::badge(ui, "hidden", theme::TEXT_MUTED);
                                }
                                if detail.interactive {
                                    theme::badge(ui, "interactive", theme::INFO);
                                }
                                for st in &detail.pseudo_states {
                                    theme::badge(ui, &format!(":{st}"), theme::WARNING);
                                }
                            });
                            ui.add_space(4.0);

                            egui::Grid::new("ui_node_geom_grid")
                                .num_columns(2)
                                .spacing([12.0, 3.0])
                                .show(ui, |ui| {
                                    kv_row(
                                        ui,
                                        "rect",
                                        &format!(
                                            "[{:.0}, {:.0}, {:.0}×{:.0}]",
                                            detail.rect[0],
                                            detail.rect[1],
                                            detail.rect[2],
                                            detail.rect[3]
                                        ),
                                    );
                                    kv_row(
                                        ui,
                                        "padding",
                                        &format_trbl(&detail.box_model.padding),
                                    );
                                    kv_row(
                                        ui,
                                        "border",
                                        &format_trbl(&detail.box_model.border),
                                    );
                                    kv_row(
                                        ui,
                                        "margin",
                                        &format_trbl(&detail.box_model.margin),
                                    );
                                    if !detail.text.is_empty() {
                                        kv_row(ui, "text", &detail.text);
                                    }
                                    if let Some(val) = detail.value.as_ref().filter(|v| !v.is_null())
                                    {
                                        let formatted = match val {
                                            serde_json::Value::String(s) => s.clone(),
                                            other => other.to_string(),
                                        };
                                        kv_row(ui, "value", &formatted);
                                    }
                                    if let Some([sx, sy]) = detail.scroll_offset {
                                        if detail.tag == "scroll" || sx != 0.0 || sy != 0.0 {
                                            kv_row(ui, "scroll", &format!("{sx:.1}, {sy:.1}"));
                                        }
                                    }
                                });

                            // Live inline style editor
                            ui.separator();
                            ui.label(
                                egui::RichText::new("Inline Style (live)")
                                    .size(11.5)
                                    .strong()
                                    .color(theme::TEXT_SECONDARY),
                            );
                            let mut inline_keys: Vec<&String> =
                                detail.inline_style.keys().collect();
                            inline_keys.sort();
                            for k in inline_keys {
                                let v = &detail.inline_style[k];
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(format!("{k}: {v}"))
                                            .monospace()
                                            .size(11.0)
                                            .color(theme::INFO),
                                    );
                                    if connected && ui.small_button("×").clicked() {
                                        let mut props = HashMap::new();
                                        props.insert(k.clone(), String::new());
                                        commands.push(IpcCommand::SetUiInlineStyle {
                                            doc_id: sel_doc.clone(),
                                            node_id: sel_node.clone(),
                                            properties: props,
                                        });
                                        commands.push(IpcCommand::GetUiNodeDetail {
                                            doc_id: sel_doc.clone(),
                                            node_id: sel_node.clone(),
                                        });
                                    }
                                });
                            }
                            if connected {
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.ui_style_key)
                                            .desired_width(92.0)
                                            .hint_text("property"),
                                    );
                                    ui.add(
                                        egui::TextEdit::singleline(&mut self.ui_style_val)
                                            .desired_width(92.0)
                                            .hint_text("value"),
                                    );
                                    if ui.small_button("Set").clicked() {
                                        let key = self.ui_style_key.trim().to_string();
                                        let val = self.ui_style_val.trim().to_string();
                                        if !key.is_empty() {
                                            let mut props = HashMap::new();
                                            props.insert(key, val);
                                            commands.push(IpcCommand::SetUiInlineStyle {
                                                doc_id: sel_doc.clone(),
                                                node_id: sel_node.clone(),
                                                properties: props,
                                            });
                                            commands.push(IpcCommand::GetUiNodeDetail {
                                                doc_id: sel_doc.clone(),
                                                node_id: sel_node.clone(),
                                            });
                                            self.ui_style_key.clear();
                                            self.ui_style_val.clear();
                                        }
                                    }
                                });
                            }

                            if !detail.computed_style.is_empty() {
                                ui.add_space(4.0);
                                egui::CollapsingHeader::new(format!(
                                    "Computed Style ({})",
                                    detail.computed_style.len()
                                ))
                                .id_salt("ui_computed_style_hdr")
                                .default_open(false)
                                .show(ui, |ui| {
                                    let mut keys: Vec<&String> =
                                        detail.computed_style.keys().collect();
                                    keys.sort();
                                    for k in keys {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{k}: {}",
                                                detail.computed_style[k]
                                            ))
                                            .monospace()
                                            .size(10.5)
                                            .color(theme::TEXT_SECONDARY),
                                        );
                                    }
                                });
                            }

                            if !detail.attrs.is_empty() {
                                egui::CollapsingHeader::new(format!(
                                    "Attributes ({})",
                                    detail.attrs.len()
                                ))
                                .id_salt("ui_attrs_hdr")
                                .default_open(false)
                                .show(ui, |ui| {
                                    let mut keys: Vec<&String> = detail.attrs.keys().collect();
                                    keys.sort();
                                    for k in keys {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{k}=\"{}\"",
                                                detail.attrs[k]
                                            ))
                                            .monospace()
                                            .size(10.5)
                                            .color(theme::SYN_DECORATOR),
                                        );
                                    }
                                });
                            }

                            if !detail.bindings.is_empty() {
                                egui::CollapsingHeader::new(format!(
                                    "Bindings ({})",
                                    detail.bindings.len()
                                ))
                                .id_salt("ui_bindings_hdr")
                                .default_open(false)
                                .show(ui, |ui| {
                                    let mut keys: Vec<&String> = detail.bindings.keys().collect();
                                    keys.sort();
                                    for k in keys {
                                        ui.label(
                                            egui::RichText::new(format!(
                                                "{k} => {}",
                                                detail.bindings[k]
                                            ))
                                            .monospace()
                                            .size(10.5)
                                            .color(theme::SYN_DIVYR),
                                        );
                                    }
                                });
                            }
                        });
                    });
            }
        }
    }

    fn render_scene_3d_tab(
        &mut self,
        ui: &mut Ui,
        connected: bool,
        commands: &mut Vec<IpcCommand>,
    ) {
        ui.horizontal(|ui| {
            if connected {
                if ui.small_button("↻ Refresh").clicked() {
                    commands.push(IpcCommand::GetScene3D);
                }
                if ui.small_button("Reload Shaders").clicked() {
                    commands.push(IpcCommand::ReloadShader { path: None });
                }
            }
        });
        ui.add_space(4.0);

        ScrollArea::vertical()
            .id_salt("inspector_scene_3d_scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Live Debug Draw 3D toggles
                theme::card_frame().show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("Debug Draw 3D (live)")
                            .strong()
                            .size(12.0)
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(4.0);
                    let mut changed = false;
                    ui.add_enabled_ui(connected, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            changed |= ui.checkbox(&mut self.debug_draw_3d.wireframe, "Wireframe").changed();
                            changed |= ui.checkbox(&mut self.debug_draw_3d.colliders, "Colliders").changed();
                            changed |= ui.checkbox(&mut self.debug_draw_3d.grid, "Grid").changed();
                            changed |= ui.checkbox(&mut self.debug_draw_3d.axes, "Axes").changed();
                            changed |= ui.checkbox(&mut self.debug_draw_3d.raycasts, "Raycasts").changed();
                        });
                    });
                    if changed && connected {
                        commands.push(IpcCommand::SetDebugDraw3D(self.debug_draw_3d.clone()));
                    }
                });

                // Live Post-Processing Effects (v1.3)
                ui.add_space(6.0);
                theme::card_frame().show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("Post-Processing Effects (live)")
                            .strong()
                            .size(12.0)
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(4.0);
                    let mut fx_changed = false;
                    ui.add_enabled_ui(connected, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for &preset in POST_EFFECT_PRESETS {
                                let mut on = self.post_effects.iter().any(|e| e == preset);
                                if ui.checkbox(&mut on, preset).changed() {
                                    if on {
                                        self.post_effects.push(preset.to_string());
                                    } else {
                                        self.post_effects.retain(|e| e != preset);
                                    }
                                    fx_changed = true;
                                }
                            }
                        });
                    });
                    if fx_changed && connected {
                        commands.push(IpcCommand::SetPostEffects {
                            effects: self.post_effects.clone(),
                        });
                    }
                });

                ui.add_space(6.0);

                let Some(scene) = &self.scene_3d else {
                    ui.label(
                        egui::RichText::new(if connected {
                            "No 3D scene data reported yet."
                        } else {
                            "Connect Debugger to inspect 3D camera, lights, physics, and post-FX."
                        })
                        .color(theme::TEXT_MUTED)
                        .italics(),
                    );
                    return;
                };

                // Resources & Physics summary
                theme::card_frame().show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        theme::badge(
                            ui,
                            &format!("{} models", scene.models_loaded),
                            Color32::from_rgb(0x2D, 0xD4, 0xBF),
                        );
                        theme::badge(
                            ui,
                            &format!("{} shaders", scene.shaders_loaded),
                            Color32::from_rgb(0xFB, 0x92, 0x3C),
                        );
                        theme::badge(
                            ui,
                            &format!("{} lights 3D", scene.lights.len()),
                            theme::WARNING,
                        );
                        theme::badge(
                            ui,
                            &format!("{} lights 2D", scene.lights_2d_count),
                            theme::INFO,
                        );
                        theme::badge(
                            ui,
                            &format!("{} phys 2D", scene.physics_2d_bodies),
                            theme::PURPLE,
                        );
                        theme::badge(
                            ui,
                            &format!("{} phys 3D", scene.physics_3d_bodies),
                            theme::ACCENT_HOVER,
                        );
                    });
                });

                ui.add_space(6.0);

                // Active Camera3D
                theme::card_frame().show(ui, |ui| {
                    ui.label(
                        egui::RichText::new("Active Camera3D")
                            .strong()
                            .size(12.0)
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(4.0);
                    if let Some(cam) = &scene.active_camera {
                        egui::Grid::new("scene3d_cam_grid")
                            .num_columns(2)
                            .spacing([12.0, 3.0])
                            .show(ui, |ui| {
                                kv_row(ui, "projection", &cam.projection);
                                kv_row(ui, "fov", &format!("{:.1}°", cam.fov));
                                if let (Some(n), Some(f)) = (cam.near, cam.far) {
                                    kv_row(ui, "near / far", &format!("{n:.2} / {f:.1}"));
                                }
                                kv_row(
                                    ui,
                                    "position",
                                    &format!("{:.2}, {:.2}, {:.2}", cam.position[0], cam.position[1], cam.position[2]),
                                );
                                kv_row(
                                    ui,
                                    "target",
                                    &format!("{:.2}, {:.2}, {:.2}", cam.target[0], cam.target[1], cam.target[2]),
                                );
                                kv_row(
                                    ui,
                                    "up",
                                    &format!("{:.2}, {:.2}, {:.2}", cam.up[0], cam.up[1], cam.up[2]),
                                );
                            });
                    } else {
                        ui.label(
                            egui::RichText::new("No active Camera3D")
                                .color(theme::TEXT_MUTED)
                                .italics(),
                        );
                    }
                });

                ui.add_space(6.0);

                // Lights list
                theme::card_frame().show(ui, |ui| {
                    ui.label(
                        egui::RichText::new(format!("Lights ({})", scene.lights.len()))
                            .strong()
                            .size(12.0)
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.add_space(4.0);
                    if scene.lights.is_empty() {
                        ui.label(
                            egui::RichText::new("No active lights")
                                .color(theme::TEXT_MUTED)
                                .italics(),
                        );
                    } else {
                        for (idx, light) in scene.lights.iter().enumerate() {
                            ui.horizontal_wrapped(|ui| {
                                let swatch = Color32::from_rgb(
                                    light.color[0],
                                    light.color[1],
                                    light.color[2],
                                );
                                let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                                ui.painter().rect_filled(rect, 2.0, swatch);
                                let title = light
                                    .name
                                    .as_deref()
                                    .unwrap_or("light");
                                ui.label(
                                    egui::RichText::new(format!("#{idx} {title}"))
                                        .strong()
                                        .size(11.5)
                                        .color(theme::TEXT_PRIMARY),
                                );
                                theme::badge(ui, &light.kind, theme::INFO);
                                if !light.enabled {
                                    theme::badge(ui, "OFF", theme::TEXT_MUTED);
                                }
                            });
                            ui.label(
                                egui::RichText::new(format!(
                                    "  pos=({:.1},{:.1},{:.1})  int={:.2}",
                                    light.position[0], light.position[1], light.position[2], light.intensity
                                ))
                                .monospace()
                                .size(10.5)
                                .color(theme::TEXT_SECONDARY),
                            );
                        }
                    }
                });

                if let Some(fog) = &scene.fog {
                    ui.add_space(6.0);
                    theme::card_frame().show(ui, |ui| {
                        ui.label(
                            egui::RichText::new("Fog")
                                .strong()
                                .size(12.0)
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.label(
                            egui::RichText::new(fog.to_string())
                                .monospace()
                                .size(10.5)
                                .color(theme::TEXT_SECONDARY),
                        );
                    });
                }
            });
    }
}

fn format_trbl(v: &[f64; 4]) -> String {
    format!("{:.0} {:.0} {:.0} {:.0}", v[0], v[1], v[2], v[3])
}

fn format_ui_node_label(tag: &str, id: Option<&str>, classes: &[String]) -> String {
    let mut s = format!("<{tag}>");
    if let Some(id_val) = id {
        if !id_val.is_empty() {
            s.push('#');
            s.push_str(id_val);
        }
    }
    for cls in classes {
        s.push('.');
        s.push_str(cls);
    }
    s
}

fn render_ui_subtree(
    ui: &mut Ui,
    doc_id: &str,
    node: &UiNodeSummary,
    depth: usize,
    selected_ui_node: &mut Option<(String, String)>,
    hovered_node: &mut Option<(String, String)>,
    commands: &mut Vec<IpcCommand>,
) {
    let indent = "  ".repeat(depth);
    let prefix = if depth == 0 { "●" } else { "└─" };
    let tag_lbl = format_ui_node_label(&node.tag, node.id.as_deref(), &node.classes);
    let rect_lbl = format!(
        "[{:.0},{:.0} {:.0}×{:.0}]",
        node.rect[0], node.rect[1], node.rect[2], node.rect[3]
    );
    let label = format!("{indent}{prefix} {tag_lbl}  {rect_lbl}");
    let key = (doc_id.to_string(), node.node_id.clone());
    let is_sel = selected_ui_node.as_ref() == Some(&key);
    let color = if is_sel {
        theme::TEXT_PRIMARY
    } else if !node.visible {
        theme::TEXT_MUTED
    } else if !node.pseudo_states.is_empty() {
        theme::WARNING
    } else if node.interactive {
        theme::INFO
    } else {
        theme::TEXT_SECONDARY
    };

    let resp = ui.selectable_label(
        is_sel,
        egui::RichText::new(label)
            .monospace()
            .size(11.0)
            .color(color),
    );
    if resp.hovered() {
        *hovered_node = Some(key.clone());
    }
    if resp.clicked() {
        *selected_ui_node = Some(key);
        commands.push(IpcCommand::GetUiNodeDetail {
            doc_id: doc_id.to_string(),
            node_id: node.node_id.clone(),
        });
    }
    for child in &node.children {
        render_ui_subtree(
            ui,
            doc_id,
            child,
            depth + 1,
            selected_ui_node,
            hovered_node,
            commands,
        );
    }
}

fn kv_row(ui: &mut Ui, key: &str, val: &str) {
    ui.label(egui::RichText::new(key).color(theme::TEXT_MUTED).size(11.5));
    ui.label(egui::RichText::new(val).monospace().color(theme::TEXT_PRIMARY).size(11.5));
    ui.end_row();
}

fn state_color(state: &str) -> Color32 {
    match state {
        "ALIVE" => theme::SUCCESS,
        "FROZEN" => theme::INFO,
        "SLEEPING" => theme::WARNING,
        "DEAD" => theme::DANGER,
        _ => theme::TEXT_SECONDARY,
    }
}

fn render_process_subtree(
    ui: &mut Ui,
    parent: Option<u64>,
    depth: usize,
    map: &HashMap<Option<u64>, Vec<&ProcessSummary>>,
    selected_pid: &mut Option<u64>,
    commands: &mut Vec<IpcCommand>,
) {
    let Some(list) = map.get(&parent) else {
        return;
    };
    for p in list {
        let indent = "  ".repeat(depth);
        let prefix = if depth == 0 { "●" } else { "└─" };
        let label = format!("{indent}{prefix} {} #{}  [{}]", p.proc_type, p.id, p.state);
        let is_sel = *selected_pid == Some(p.id);
        let resp = ui.selectable_label(
            is_sel,
            egui::RichText::new(label)
                .monospace()
                .size(11.5)
                .color(if is_sel { theme::TEXT_PRIMARY } else { state_color(&p.state) }),
        );
        if resp.clicked() {
            *selected_pid = Some(p.id);
            commands.push(IpcCommand::GetProcessDetail(p.id));
        }
        render_process_subtree(ui, Some(p.id), depth + 1, map, selected_pid, commands);
    }
}

fn draw_sparkline(
    ui: &mut Ui,
    label: &str,
    values: &VecDeque<f32>,
    min_v: f32,
    max_v: f32,
    color: Color32,
) {
    ui.label(egui::RichText::new(label).size(11.0).color(theme::TEXT_MUTED));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(120.0), 40.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect(rect, 4.0, theme::BG_BASE, Stroke::new(1.0_f32, theme::BORDER));
    if values.len() < 2 {
        return;
    }
    let span = (max_v - min_v).max(1.0);
    let step = rect.width() / (values.len() - 1) as f32;
    let pts: Vec<Pos2> = values
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let norm = ((v - min_v) / span).clamp(0.0, 1.0);
            Pos2::new(
                rect.left() + i as f32 * step,
                rect.bottom() - 3.0 - norm * (rect.height() - 6.0),
            )
        })
        .collect();
    painter.add(egui::Shape::line(pts, Stroke::new(1.8_f32, color)));
}

fn draw_dual_sparkline(
    ui: &mut Ui,
    label: &str,
    series_a: &VecDeque<f32>,
    series_b: &VecDeque<f32>,
    max_v: f32,
    color_a: Color32,
    color_b: Color32,
) {
    ui.label(egui::RichText::new(label).size(11.0).color(theme::TEXT_MUTED));
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width().max(120.0), 40.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect(rect, 4.0, theme::BG_BASE, Stroke::new(1.0_f32, theme::BORDER));
    let max_val = series_a
        .iter()
        .chain(series_b.iter())
        .copied()
        .fold(max_v, f32::max)
        .max(1.0);

    for (series, color) in [(series_a, color_a), (series_b, color_b)] {
        if series.len() < 2 {
            continue;
        }
        let step = rect.width() / (series.len() - 1) as f32;
        let pts: Vec<Pos2> = series
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let norm = (v / max_val).clamp(0.0, 1.0);
                Pos2::new(
                    rect.left() + i as f32 * step,
                    rect.bottom() - 3.0 - norm * (rect.height() - 6.0),
                )
            })
            .collect();
        painter.add(egui::Shape::line(pts, Stroke::new(1.6_f32, color)));
    }
}
