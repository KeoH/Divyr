use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use egui::{Color32, Context, Ui};

use crate::theme;

#[derive(Debug, Clone)]
pub enum ExportStatus {
    Idle,
    Building {
        phase: String,
        started_at: Instant,
    },
    Succeeded {
        message: String,
        output_path: Option<PathBuf>,
        elapsed_secs: f32,
    },
    Failed {
        message: String,
        elapsed_secs: f32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportBackend {
    PyInstaller,
    Nuitka,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportTarget {
    Linux,
    Windows,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebBuildSpec {
    pub backend: ExportBackend,
    pub onefile: bool,
    pub windowed: bool,
    pub project_name: String,
    pub display_name: String,
    pub entry_point: String,
    pub output_dir: String,
    pub package_name: String,
    pub version: String,
    pub maintainer: String,
    pub description: String,
    pub icon_path: Option<PathBuf>,
}

pub struct ExportWizard {
    pub open: bool,
    pub backend: ExportBackend,
    pub target: ExportTarget,
    pub onefile: bool,
    pub windowed: bool,
    pub include_assets: bool,
    pub output_dir: String,
    pub generate_deb: bool,
    pub deb_package_name: String,
    pub deb_version: String,
    pub deb_maintainer: String,
    pub deb_description: String,
    pub deb_icon_path: String,
    pub copied_notice: bool,
    pub copied_install_notice: bool,
    pub status: ExportStatus,
    pub recent_logs: Vec<String>,
}

impl Default for ExportWizard {
    fn default() -> Self {
        Self {
            open: false,
            backend: ExportBackend::PyInstaller,
            target: ExportTarget::Linux,
            onefile: true,
            windowed: true,
            include_assets: true,
            output_dir: "dist".to_string(),
            generate_deb: false,
            deb_package_name: String::new(),
            deb_version: String::new(),
            deb_maintainer: "Divyr Game Developer <dev@example.com>".to_string(),
            deb_description: String::new(),
            deb_icon_path: String::new(),
            copied_notice: false,
            copied_install_notice: false,
            status: ExportStatus::Idle,
            recent_logs: Vec::new(),
        }
    }
}

pub enum ExportAction {
    None,
    BrowseOutputDir,
    BrowseDebIcon,
    RunCommand {
        program: String,
        args: Vec<String>,
        deb_spec: Option<DebBuildSpec>,
    },
}

impl ExportWizard {
    pub fn build_command(
        &self,
        entry_point: &str,
        project_name: &str,
        project_dir: Option<&Path>,
        engine_dir: Option<&Path>,
        dependencies: &[String],
    ) -> (String, Vec<String>) {
        let sep = match self.target {
            ExportTarget::Linux => ":",
            ExportTarget::Windows => ";",
        };
        let mut args = vec!["run".to_string()];

        if let Some(eng) = engine_dir {
            args.push("--project".to_string());
            args.push(eng.display().to_string());
            if crate::runner::should_freeze_uv_for_engine(eng) {
                args.push("--frozen".to_string());
            }
        }

        // Inject per-project Python dependencies (`divyr.toml` dependencies + `requirements.txt`)
        args.extend(crate::project::uv_dependency_args(project_dir, dependencies));

        match self.backend {
            ExportBackend::PyInstaller => {
                args.push("--with".to_string());
                args.push("pyinstaller".to_string());
                args.push("pyinstaller".to_string());
                args.push("--noconfirm".to_string());
                args.push("--clean".to_string());
                if self.onefile {
                    args.push("--onefile".to_string());
                }
                if self.windowed {
                    args.push("--windowed".to_string());
                }
                args.push("--name".to_string());
                args.push(project_name.to_string());
                args.push("--distpath".to_string());
                args.push(self.output_dir.clone());
                if let Some(eng) = engine_dir {
                    args.push("--paths".to_string());
                    args.push(eng.display().to_string());
                }
                args.push("--collect-all".to_string());
                args.push("divyr".to_string());
                args.push("--collect-submodules".to_string());
                args.push("divyr".to_string());
                args.push("--collect-all".to_string());
                args.push("raylib".to_string());
                args.push("--collect-all".to_string());
                args.push("pyray".to_string());
                args.push("--hidden-import".to_string());
                args.push("_cffi_backend".to_string());
                args.push("--collect-all".to_string());
                args.push("PIL".to_string());
                for phys_pkg in ["pymunk", "rapier3d"] {
                    if project_has_dependency(project_dir, dependencies, phys_pkg) {
                        args.push("--collect-all".to_string());
                        args.push(phys_pkg.to_string());
                        if phys_pkg == "rapier3d" {
                            args.push("--collect-all".to_string());
                            args.push("numpy".to_string());
                        }
                    }
                }
                if self.include_assets {
                    args.push("--add-data".to_string());
                    args.push(format!("assets{sep}assets"));
                    args.push("--add-data".to_string());
                    args.push(format!("divyr.toml{sep}."));
                    for extra_dir in ["ui", "models", "shaders", "scenes"] {
                        if project_dir.is_some_and(|d| d.join(extra_dir).is_dir()) {
                            args.push("--add-data".to_string());
                            args.push(format!("{extra_dir}{sep}{extra_dir}"));
                        }
                    }
                }
                args.push(entry_point.to_string());
            }
            ExportBackend::Nuitka => {
                args.push("--with".to_string());
                args.push("nuitka".to_string());
                args.push("python".to_string());
                args.push("-m".to_string());
                args.push("nuitka".to_string());
                args.push("--standalone".to_string());
                if self.onefile {
                    args.push("--onefile".to_string());
                }
                if self.windowed && self.target == ExportTarget::Windows {
                    args.push("--windows-console-mode=disable".to_string());
                }
                args.push("--include-package=divyr".to_string());
                args.push("--include-package=raylib".to_string());
                args.push("--include-package-data=raylib".to_string());
                args.push("--include-package=pyray".to_string());
                args.push("--include-package=_cffi_backend".to_string());
                args.push("--include-package=PIL".to_string());
                for phys_pkg in ["pymunk", "rapier3d"] {
                    if project_has_dependency(project_dir, dependencies, phys_pkg) {
                        args.push(format!("--include-package={phys_pkg}"));
                        args.push(format!("--include-package-data={phys_pkg}"));
                        if phys_pkg == "rapier3d" {
                            args.push("--include-package=numpy".to_string());
                            args.push("--include-package-data=numpy".to_string());
                        }
                    }
                }
                args.push(format!("--output-dir={}", self.output_dir));
                let out_filename = match self.target {
                    ExportTarget::Linux => project_name.to_string(),
                    ExportTarget::Windows => format!("{project_name}.exe"),
                };
                args.push(format!("--output-filename={out_filename}"));
                if self.include_assets {
                    args.push("--include-data-dir=assets=assets".to_string());
                    args.push("--include-data-file=divyr.toml=divyr.toml".to_string());
                    for extra_dir in ["ui", "models", "shaders", "scenes"] {
                        if project_dir.is_some_and(|d| d.join(extra_dir).is_dir()) {
                            args.push(format!("--include-data-dir={extra_dir}={extra_dir}"));
                        }
                    }
                }
                args.push(entry_point.to_string());
            }
        }
        ("uv".to_string(), args)
    }

    pub fn build_deb_spec(
        &self,
        project_name: &str,
        project_version: &str,
        window_title: Option<&str>,
        entry_point: &str,
    ) -> Option<DebBuildSpec> {
        if self.target != ExportTarget::Linux || !self.generate_deb {
            return None;
        }
        let raw_pkg = if self.deb_package_name.trim().is_empty() {
            project_name
        } else {
            self.deb_package_name.trim()
        };
        let package_name = sanitize_deb_package_name(raw_pkg);

        let raw_ver = if self.deb_version.trim().is_empty() {
            project_version
        } else {
            self.deb_version.trim()
        };
        let version = sanitize_deb_version(raw_ver);

        let display_name = window_title
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(project_name)
            .to_string();

        let maintainer = if self.deb_maintainer.trim().is_empty() {
            "Divyr Game Developer <dev@example.com>".to_string()
        } else {
            self.deb_maintainer.trim().to_string()
        };

        let description = if self.deb_description.trim().is_empty() {
            format!("{display_name} — 2D/3D game built with Divyr")
        } else {
            self.deb_description.trim().to_string()
        };

        let icon_path = {
            let trimmed = self.deb_icon_path.trim();
            if trimmed.is_empty() {
                None
            } else {
                Some(PathBuf::from(trimmed))
            }
        };

        Some(DebBuildSpec {
            backend: self.backend,
            onefile: self.onefile,
            windowed: self.windowed,
            project_name: project_name.to_string(),
            display_name,
            entry_point: entry_point.to_string(),
            output_dir: self.output_dir.clone(),
            package_name,
            version,
            maintainer,
            description,
            icon_path,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ui(
        &mut self,
        ctx: &Context,
        project_dir: Option<&Path>,
        engine_dir: Option<&Path>,
        project_name: &str,
        project_version: &str,
        window_title: Option<&str>,
        entry_point: &str,
        dependencies: &[String],
    ) -> ExportAction {
        let mut action = ExportAction::None;
        if !self.open {
            return action;
        }

        let mut open = self.open;
        egui::Window::new("Export Standalone Game")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(600.0)
            .default_height(680.0)
            .show(ctx, |ui: &mut Ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(
                                "Package your Divyr game into a standalone executable using PyInstaller or Nuitka.",
                            )
                            .color(theme::TEXT_SECONDARY),
                        );
                        ui.add_space(10.0);

                        theme::card_frame().show(ui, |ui| {
                            egui::Grid::new("export_grid")
                                .num_columns(2)
                                .spacing([14.0, 8.0])
                                .show(ui, |ui| {
                                    ui.label("Bundler:");
                                    ui.horizontal(|ui| {
                                        ui.selectable_value(
                                            &mut self.backend,
                                            ExportBackend::PyInstaller,
                                            "PyInstaller",
                                        );
                                        ui.selectable_value(
                                            &mut self.backend,
                                            ExportBackend::Nuitka,
                                            "Nuitka",
                                        );
                                    });
                                    ui.end_row();

                                    ui.label("Target Platform:");
                                    ui.horizontal(|ui| {
                                        ui.selectable_value(
                                            &mut self.target,
                                            ExportTarget::Linux,
                                            "Linux",
                                        );
                                        ui.selectable_value(
                                            &mut self.target,
                                            ExportTarget::Windows,
                                            "Windows",
                                        );
                                    });
                                    ui.end_row();

                                    ui.label("Output Directory:");
                                    ui.horizontal(|ui| {
                                        ui.text_edit_singleline(&mut self.output_dir);
                                        if ui.button("Browse…").clicked() {
                                            action = ExportAction::BrowseOutputDir;
                                        }
                                    });
                                    ui.end_row();

                                    ui.label("Options:");
                                    ui.vertical(|ui| {
                                        ui.checkbox(
                                            &mut self.onefile,
                                            "Single-file executable (--onefile)",
                                        );
                                        ui.checkbox(
                                            &mut self.windowed,
                                            "Hide terminal window (--windowed)",
                                        );
                                        ui.checkbox(
                                            &mut self.include_assets,
                                            "Bundle assets/, divyr.toml, ui/, models/, shaders/, scenes/",
                                        );
                                        if self.target == ExportTarget::Linux {
                                            ui.checkbox(
                                                &mut self.generate_deb,
                                                "Generate Ubuntu/Debian package (.deb)",
                                            );
                                        }
                                    });
                                    ui.end_row();

                                    let has_req = project_dir
                                        .map(crate::project::has_project_requirements_txt)
                                        .unwrap_or(false);
                                    let active_deps: Vec<&str> = dependencies
                                        .iter()
                                        .map(|d| d.trim())
                                        .filter(|d| !d.is_empty())
                                        .collect();
                                    if !active_deps.is_empty() || has_req {
                                        ui.label("Dependencies:");
                                        let mut parts: Vec<String> =
                                            active_deps.iter().map(|s| (*s).to_string()).collect();
                                        if has_req {
                                            parts.push("requirements.txt".to_string());
                                        }
                                        ui.label(
                                            egui::RichText::new(parts.join(", "))
                                                .size(11.5)
                                                .color(theme::INFO),
                                        );
                                        ui.end_row();
                                    }
                                });
                        });

                        if self.target == ExportTarget::Linux && self.generate_deb {
                            ui.add_space(10.0);
                            let default_pkg = sanitize_deb_package_name(project_name);
                            let default_ver = sanitize_deb_version(project_version);
                            let default_desc = format!(
                                "{} — 2D/3D game built with Divyr",
                                window_title
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or(project_name)
                            );

                            ui.label(
                                egui::RichText::new("Ubuntu Package (.deb)")
                                    .strong()
                                    .color(theme::TEXT_SECONDARY),
                            );
                            theme::card_frame().show(ui, |ui| {
                                egui::Grid::new("export_deb_grid")
                                    .num_columns(2)
                                    .spacing([14.0, 8.0])
                                    .show(ui, |ui| {
                                        ui.label("Package Name:");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.deb_package_name)
                                                .id(egui::Id::new("export_deb_pkg"))
                                                .hint_text(&default_pkg)
                                                .desired_width(300.0),
                                        );
                                        ui.end_row();

                                        ui.label("Version:");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.deb_version)
                                                .id(egui::Id::new("export_deb_ver"))
                                                .hint_text(&default_ver)
                                                .desired_width(140.0),
                                        );
                                        ui.end_row();

                                        ui.label("Maintainer:");
                                        ui.add(
                                            egui::TextEdit::singleline(&mut self.deb_maintainer)
                                                .id(egui::Id::new("export_deb_maintainer"))
                                                .desired_width(300.0),
                                        );
                                        ui.end_row();

                                        ui.label("Icon (.png / .svg):");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::TextEdit::singleline(&mut self.deb_icon_path)
                                                    .id(egui::Id::new("export_deb_icon"))
                                                    .hint_text("Optional (default: applications-games)")
                                                    .desired_width(240.0),
                                            );
                                            if ui.button("Browse…").clicked() {
                                                action = ExportAction::BrowseDebIcon;
                                            }
                                        });
                                        ui.end_row();
                                    });

                                ui.add_space(6.0);
                                ui.label("Description:");
                                ui.add(
                                    egui::TextEdit::multiline(&mut self.deb_description)
                                        .id(egui::Id::new("export_deb_desc"))
                                        .hint_text(&default_desc)
                                        .desired_rows(3)
                                        .desired_width(f32::INFINITY),
                                );

                                if let Some(spec) = self.build_deb_spec(
                                    project_name,
                                    project_version,
                                    window_title,
                                    entry_point,
                                ) {
                                    ui.add_space(6.0);
                                    let preview = format!(
                                        "Package output: {}/{}_{}_<arch>.deb (installs to /usr/bin/{} + desktop entry)",
                                        spec.output_dir,
                                        spec.package_name,
                                        spec.version,
                                        spec.package_name,
                                    );
                                    ui.label(
                                        egui::RichText::new(preview)
                                            .size(11.5)
                                            .color(theme::TEXT_MUTED),
                                    );
                                }
                            });
                        }

                        ui.add_space(10.0);
                        let (prog, args) = self.build_command(
                            entry_point,
                            project_name,
                            project_dir,
                            engine_dir,
                            dependencies,
                        );
                        let full_cmd = format!("{prog} {}", args.join(" "));

                        ui.label(
                            egui::RichText::new("Build Command")
                                .strong()
                                .color(theme::TEXT_SECONDARY),
                        );
                        egui::Frame::none()
                            .fill(theme::BG_BASE)
                            .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
                            .rounding(4.0)
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(&full_cmd)
                                            .monospace()
                                            .size(11.5)
                                            .color(theme::INFO),
                                    )
                                    .wrap(),
                                );
                            });

                        ui.add_space(12.0);
                        let deb_spec = self.build_deb_spec(
                            project_name,
                            project_version,
                            window_title,
                            entry_point,
                        );
                        let build_label = if deb_spec.is_some() {
                            "Build & Package .deb"
                        } else {
                            "Build Now"
                        };

                        let is_building = self.is_building();
                        if is_building {
                            ctx.request_repaint_after(Duration::from_millis(100));
                        }

                        ui.horizontal(|ui| {
                            if ui.button("Copy Command").clicked() {
                                ui.output_mut(|o| o.copied_text = full_cmd.clone());
                                self.copied_notice = true;
                            }
                            if project_dir.is_some() {
                                if is_building {
                                    ui.add_enabled_ui(false, |ui| {
                                        let _ = theme::pill_button(
                                            ui,
                                            "Building…",
                                            theme::BG_ACTIVE,
                                            theme::TEXT_SECONDARY,
                                        );
                                    });
                                } else if theme::pill_button(
                                    ui,
                                    build_label,
                                    theme::ACCENT,
                                    Color32::WHITE,
                                )
                                .clicked()
                                {
                                    action = ExportAction::RunCommand {
                                        program: prog,
                                        args,
                                        deb_spec,
                                    };
                                }
                            }
                            if self.copied_notice {
                                ui.label(
                                    egui::RichText::new("Copied to clipboard")
                                        .color(theme::SUCCESS)
                                        .size(11.5),
                                );
                            }
                        });

                        // Live export progress / completion status inside the modal
                        self.render_status_panel(ui);
                    });
            });

        self.open = open;
        action
    }

    pub fn is_building(&self) -> bool {
        matches!(self.status, ExportStatus::Building { .. })
    }

    pub fn begin_build(&mut self, phase: impl Into<String>) {
        self.recent_logs.clear();
        self.copied_install_notice = false;
        self.status = ExportStatus::Building {
            phase: phase.into(),
            started_at: Instant::now(),
        };
    }

    pub fn set_phase(&mut self, phase: impl Into<String>) {
        if let ExportStatus::Building {
            phase: current, ..
        } = &mut self.status
        {
            *current = phase.into();
        }
    }

    pub fn push_log(&mut self, line: String) {
        self.recent_logs.push(line);
        const MAX_MODAL_LOGS: usize = 120;
        if self.recent_logs.len() > MAX_MODAL_LOGS {
            let drain = self.recent_logs.len() - MAX_MODAL_LOGS;
            self.recent_logs.drain(0..drain);
        }
    }

    pub fn finish_build(&mut self, success: bool, message: String, output_path: Option<PathBuf>) {
        let elapsed_secs = match &self.status {
            ExportStatus::Building { started_at, .. } => started_at.elapsed().as_secs_f32(),
            _ => 0.0,
        };
        self.status = if success {
            ExportStatus::Succeeded {
                message,
                output_path,
                elapsed_secs,
            }
        } else {
            ExportStatus::Failed {
                message,
                elapsed_secs,
            }
        };
    }

    fn render_status_panel(&mut self, ui: &mut Ui) {
        match self.status.clone() {
            ExportStatus::Idle => {}
            ExportStatus::Building { phase, started_at } => {
                ui.add_space(10.0);
                let elapsed = started_at.elapsed().as_secs_f32();
                egui::Frame::none()
                    .fill(theme::BG_PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, theme::INFO))
                    .rounding(6.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label(egui::RichText::new(&phase).strong().color(theme::INFO));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!("{elapsed:.1}s"))
                                            .monospace()
                                            .size(11.5)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                },
                            );
                        });
                        if !self.recent_logs.is_empty() {
                            ui.add_space(6.0);
                            render_log_box(ui, "export_live_log", &self.recent_logs, 110.0);
                        }
                    });
            }
            ExportStatus::Succeeded {
                message,
                output_path,
                elapsed_secs,
            } => {
                ui.add_space(10.0);
                egui::Frame::none()
                    .fill(theme::BG_PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, theme::SUCCESS))
                    .rounding(6.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("✓ {message}"))
                                    .strong()
                                    .color(theme::SUCCESS),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!("{elapsed_secs:.1}s"))
                                            .monospace()
                                            .size(11.5)
                                            .color(theme::TEXT_MUTED),
                                    );
                                },
                            );
                        });

                        if let Some(ref path) = output_path {
                            ui.add_space(4.0);
                            ui.label(
                                egui::RichText::new(path.display().to_string())
                                    .monospace()
                                    .size(11.5)
                                    .color(theme::TEXT_PRIMARY),
                            );
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                let is_deb = path
                                    .extension()
                                    .and_then(|s| s.to_str())
                                    .map(|e| e.eq_ignore_ascii_case("deb"))
                                    .unwrap_or(false);
                                if is_deb && ui.button("Copy apt install").clicked() {
                                    let cmd = format!("sudo apt install \"{}\"", path.display());
                                    ui.output_mut(|o| o.copied_text = cmd);
                                    self.copied_install_notice = true;
                                }
                                if ui.button("Open Folder").clicked() {
                                    let folder = if path.is_dir() {
                                        path.as_path()
                                    } else {
                                        path.parent().unwrap_or(path.as_path())
                                    };
                                    let _ = Command::new("xdg-open").arg(folder).spawn();
                                }
                                if self.copied_install_notice {
                                    ui.label(
                                        egui::RichText::new("Install command copied")
                                            .color(theme::SUCCESS)
                                            .size(11.5),
                                    );
                                }
                            });
                        }

                        if !self.recent_logs.is_empty() {
                            ui.add_space(4.0);
                            egui::CollapsingHeader::new("Build Log")
                                .id_salt("export_success_log_hdr")
                                .default_open(false)
                                .show(ui, |ui| {
                                    render_log_box(
                                        ui,
                                        "export_success_log",
                                        &self.recent_logs,
                                        110.0,
                                    );
                                });
                        }
                    });
            }
            ExportStatus::Failed {
                message,
                elapsed_secs,
            } => {
                ui.add_space(10.0);
                egui::Frame::none()
                    .fill(theme::BG_PANEL)
                    .stroke(egui::Stroke::new(1.0_f32, theme::DANGER))
                    .rounding(6.0)
                    .inner_margin(10.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(
                                egui::RichText::new(format!("✕ {message}"))
                                    .strong()
                                    .color(theme::DANGER),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        egui::RichText::new(format!("{elapsed_secs:.1}s"))
                                            .monospace()
                                            .size(11.5)
                                            .color(theme::TEXT_MUTED),
                                    );
                                },
                            );
                        });
                        if !self.recent_logs.is_empty() {
                            ui.add_space(6.0);
                            render_log_box(ui, "export_fail_log", &self.recent_logs, 120.0);
                        }
                    });
            }
        }
    }
}

fn render_log_box(ui: &mut Ui, id: &str, lines: &[String], max_height: f32) {
    egui::Frame::none()
        .fill(theme::BG_BASE)
        .stroke(egui::Stroke::new(1.0_f32, theme::BORDER))
        .rounding(4.0)
        .inner_margin(6.0)
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt(id)
                .max_height(max_height)
                .stick_to_bottom(true)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for line in lines {
                        ui.label(
                            egui::RichText::new(line)
                                .monospace()
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    }
                });
        });
}

/// Checks whether a Python package requirement (e.g. `pymunk`, `rapier3d`) is declared
/// in `divyr.toml` `dependencies` or in the project's `requirements.txt`.
pub fn project_has_dependency(
    project_dir: Option<&Path>,
    dependencies: &[String],
    pkg_name: &str,
) -> bool {
    let matches_spec = |line: &str| -> bool {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return false;
        }
        let name: String = trimmed
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        name.eq_ignore_ascii_case(pkg_name)
    };

    if dependencies.iter().any(|d| matches_spec(d)) {
        return true;
    }
    if let Some(dir) = project_dir {
        if let Ok(raw) = fs::read_to_string(dir.join("requirements.txt")) {
            if raw.lines().any(matches_spec) {
                return true;
            }
        }
    }
    false
}

/// Sanitize a string into a valid Debian package name (`[a-z0-9][a-z0-9+.-]+`).
pub fn sanitize_deb_package_name(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for ch in raw.trim().chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_lowercase() || lower.is_ascii_digit() || lower == '+' || lower == '.' {
            out.push(lower);
            prev_dash = false;
        } else if (lower == '-' || lower == '_' || lower.is_ascii_whitespace()) && !prev_dash {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches(|c: char| !c.is_ascii_alphanumeric());
    if trimmed.len() < 2 {
        "divyr-game".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Sanitize a version string for Debian `Version:` control field (must start with an ASCII digit).
pub fn sanitize_deb_version(raw: &str) -> String {
    let filtered: String = raw
        .trim()
        .chars()
        .filter(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-' | '~' | ':')
        })
        .collect();
    if filtered.starts_with(|c: char| c.is_ascii_digit()) {
        filtered
    } else {
        "0.1.0".to_string()
    }
}

/// Format a potentially multi-line description into Debian `Description:` synopsis + indented body lines.
pub fn format_deb_description(raw: &str, display_name: &str) -> (String, Vec<String>) {
    let mut lines = raw.lines().map(str::trim_end).peekable();
    // Skip leading blank lines
    while lines.peek().is_some_and(|l| l.trim().is_empty()) {
        lines.next();
    }

    let synopsis = match lines.next() {
        Some(first) if !first.trim().is_empty() => first.trim().to_string(),
        _ => format!("{display_name} — 2D/3D game built with Divyr"),
    };

    let mut body: Vec<String> = Vec::new();
    for line in lines {
        if line.trim().is_empty() {
            body.push(" .".to_string());
        } else {
            body.push(format!(" {line}"));
        }
    }
    while body.last().is_some_and(|l| l == " .") {
        body.pop();
    }
    if body.is_empty() {
        body.push(format!(
            " {display_name} packaged as an Ubuntu/Debian desktop application using Divyr Studio."
        ));
    }
    (synopsis, body)
}

fn escape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(ch),
        }
    }
    out
}

fn build_metainfo_xml(
    pkg_name: &str,
    display_name: &str,
    short_desc: &str,
    extended_lines: &[String],
) -> String {
    let mut paragraphs: Vec<String> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in extended_lines {
        let trimmed = line.trim();
        if trimmed == "." || trimmed.is_empty() {
            if !current.is_empty() {
                paragraphs.push(current.join(" "));
                current.clear();
            }
        } else {
            current.push(trimmed);
        }
    }
    if !current.is_empty() {
        paragraphs.push(current.join(" "));
    }
    if paragraphs.is_empty() {
        paragraphs.push(short_desc.to_string());
    }

    let desc_xml = paragraphs
        .iter()
        .map(|p| format!("    <p>{}</p>", escape_xml(p)))
        .collect::<Vec<_>>()
        .join("\n");

    let app_id = format!("dev.divyr.{pkg_name}");
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <component type=\"desktop-application\">\n\
           <id>{app_id}</id>\n\
           <metadata_license>CC0-1.0</metadata_license>\n\
           <project_license>LicenseRef-proprietary</project_license>\n\
           <name>{}</name>\n\
           <summary>{}</summary>\n\
           <description>\n\
         {desc_xml}\n\
           </description>\n\
           <launchable type=\"desktop-id\">{pkg_name}.desktop</launchable>\n\
           <categories>\n\
             <category>Game</category>\n\
           </categories>\n\
         </component>\n",
        escape_xml(display_name),
        escape_xml(short_desc),
    )
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum BuiltArtifact {
    SingleFile(PathBuf),
    Directory {
        dir: PathBuf,
        executable_rel: PathBuf,
    },
}

fn locate_built_artifact(out_dir: &Path, spec: &DebBuildSpec) -> Result<BuiltArtifact, String> {
    let entry_stem = Path::new(&spec.entry_point)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("main");

    if spec.onefile {
        let candidates = [
            out_dir.join(&spec.project_name),
            out_dir.join(format!("{entry_stem}.bin")),
            out_dir.join(entry_stem),
        ];
        for cand in candidates {
            if cand.is_file() {
                return Ok(BuiltArtifact::SingleFile(cand));
            }
        }
        return Err(format!(
            "Could not find compiled single-file executable for '{}' in {}",
            spec.project_name,
            out_dir.display()
        ));
    }

    // Onedir / standalone directory output
    let dir_candidates = match spec.backend {
        ExportBackend::PyInstaller => vec![
            out_dir.join(&spec.project_name),
            out_dir.join(entry_stem),
        ],
        ExportBackend::Nuitka => vec![
            out_dir.join(format!("{entry_stem}.dist")),
            out_dir.join(&spec.project_name),
        ],
    };

    for dir in dir_candidates {
        if !dir.is_dir() {
            continue;
        }
        let exe_candidates = [
            spec.project_name.clone(),
            format!("{entry_stem}.bin"),
            entry_stem.to_string(),
        ];
        for exe in exe_candidates {
            if dir.join(&exe).is_file() {
                return Ok(BuiltArtifact::Directory {
                    dir,
                    executable_rel: PathBuf::from(exe),
                });
            }
        }
    }

    Err(format!(
        "Could not find compiled standalone directory for '{}' in {}",
        spec.project_name,
        out_dir.display()
    ))
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Package a previously built Linux standalone game into an installable Ubuntu `.deb` archive.
pub fn build_deb_package(project_dir: &Path, spec: &DebBuildSpec) -> Result<PathBuf, String> {
    let out_dir = {
        let p = Path::new(&spec.output_dir);
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            project_dir.join(p)
        }
    };

    // Detect architecture via dpkg
    let arch_out = Command::new("dpkg")
        .arg("--print-architecture")
        .output()
        .map_err(|e| {
            format!(
                "Failed to run 'dpkg --print-architecture': {e}. Install 'dpkg' to generate .deb packages."
            )
        })?;
    if !arch_out.status.success() {
        return Err(format!(
            "'dpkg --print-architecture' failed: {}",
            String::from_utf8_lossy(&arch_out.stderr).trim()
        ));
    }
    let arch = String::from_utf8_lossy(&arch_out.stdout).trim().to_string();
    if arch.is_empty() {
        return Err("Could not determine Debian target architecture".to_string());
    }

    let artifact = locate_built_artifact(&out_dir, spec)?;

    let pkg_name = sanitize_deb_package_name(&spec.package_name);
    let version = sanitize_deb_version(&spec.version);

    let stage_root = std::env::temp_dir().join(format!(
        "divyr_deb_{}_{}_{}",
        pkg_name,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0)
    ));
    let _guard = TempDirGuard(stage_root.clone());

    let debian_dir = stage_root.join("DEBIAN");
    let usr_bin = stage_root.join("usr/bin");
    let apps_dir = stage_root.join("usr/share/applications");

    for dir in [&stage_root, &debian_dir, &usr_bin, &apps_dir] {
        fs::create_dir_all(dir)
            .map_err(|e| format!("Failed to create staging dir {}: {e}", dir.display()))?;
    }

    // Install binary or directory + launcher wrapper
    match artifact {
        BuiltArtifact::SingleFile(src_bin) => {
            let dst_bin = usr_bin.join(&pkg_name);
            fs::copy(&src_bin, &dst_bin).map_err(|e| {
                format!(
                    "Failed to copy executable {} to {}: {e}",
                    src_bin.display(),
                    dst_bin.display()
                )
            })?;
            set_mode(&dst_bin, 0o755)?;
        }
        BuiltArtifact::Directory {
            dir: src_dir,
            executable_rel,
        } => {
            let dst_lib = stage_root.join("usr/lib").join(&pkg_name);
            copy_dir_recursive(&src_dir, &dst_lib)?;
            let installed_exe = dst_lib.join(&executable_rel);
            set_mode(&installed_exe, 0o755)?;

            let wrapper = usr_bin.join(&pkg_name);
            let script = format!(
                "#!/bin/sh\nexec \"/usr/lib/{}/{}\" \"$@\"\n",
                pkg_name,
                executable_rel.display()
            );
            fs::write(&wrapper, script)
                .map_err(|e| format!("Failed to write launcher {}: {e}", wrapper.display()))?;
            set_mode(&wrapper, 0o755)?;
        }
    }

    // Optional icon
    let mut desktop_icon = "applications-games".to_string();
    if let Some(ref raw_icon) = spec.icon_path {
        let resolved_icon = if raw_icon.is_absolute() {
            raw_icon.clone()
        } else {
            project_dir.join(raw_icon)
        };
        if !resolved_icon.is_file() {
            return Err(format!(
                "Icon file not found: {}",
                resolved_icon.display()
            ));
        }
        let ext = resolved_icon
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let (icon_dir, icon_filename) = match ext.as_str() {
            "svg" => (
                stage_root.join("usr/share/icons/hicolor/scalable/apps"),
                format!("{pkg_name}.svg"),
            ),
            "png" => (
                stage_root.join("usr/share/icons/hicolor/256x256/apps"),
                format!("{pkg_name}.png"),
            ),
            other => {
                return Err(format!(
                    "Unsupported icon format '.{other}'. Use a .png or .svg icon."
                ));
            }
        };
        fs::create_dir_all(&icon_dir)
            .map_err(|e| format!("Failed to create icon directory {}: {e}", icon_dir.display()))?;
        let dst_icon = icon_dir.join(&icon_filename);
        fs::copy(&resolved_icon, &dst_icon)
            .map_err(|e| format!("Failed to copy icon {}: {e}", resolved_icon.display()))?;
        set_mode(&dst_icon, 0o644)?;
        desktop_icon = pkg_name.clone();
    }

    // .desktop entry
    let desktop_path = apps_dir.join(format!("{pkg_name}.desktop"));
    let clean_display = spec.display_name.replace(['\r', '\n'], " ");
    let (short_desc, extended_desc_lines) =
        format_deb_description(&spec.description, &clean_display);
    let terminal_flag = if spec.windowed { "false" } else { "true" };
    let desktop_content = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={clean_display}\n\
         Comment={short_desc}\n\
         Exec=/usr/bin/{pkg_name}\n\
         Icon={desktop_icon}\n\
         Terminal={terminal_flag}\n\
         Categories=Game;\n\
         Keywords=game;divyr;\n\
         StartupWMClass={pkg_name}\n"
    );
    fs::write(&desktop_path, desktop_content)
        .map_err(|e| format!("Failed to write desktop file {}: {e}", desktop_path.display()))?;
    set_mode(&desktop_path, 0o644)?;

    // AppStream MetaInfo so Software Centers (GNOME Software / Discover / AppStream)
    // recognize the installed package as a desktop application.
    let metainfo_dir = stage_root.join("usr/share/metainfo");
    fs::create_dir_all(&metainfo_dir).map_err(|e| {
        format!(
            "Failed to create metainfo directory {}: {e}",
            metainfo_dir.display()
        )
    })?;
    let metainfo_path = metainfo_dir.join(format!("{pkg_name}.metainfo.xml"));
    let metainfo_xml = build_metainfo_xml(
        &pkg_name,
        &clean_display,
        &short_desc,
        &extended_desc_lines,
    );
    fs::write(&metainfo_path, metainfo_xml).map_err(|e| {
        format!(
            "Failed to write AppStream metainfo {}: {e}",
            metainfo_path.display()
        )
    })?;
    set_mode(&metainfo_path, 0o644)?;

    // Ensure standard 0755 permissions on all staging directories
    set_dir_permissions_recursive(&stage_root, 0o755)?;

    // Compute Installed-Size in KiB
    let total_bytes = dir_size_bytes(&stage_root.join("usr"))?;
    let installed_size_kb = (total_bytes / 1024).max(1);

    // DEBIAN/control
    let clean_maintainer = spec.maintainer.replace(['\r', '\n'], " ");
    let mut control_lines = vec![
        format!("Package: {pkg_name}"),
        format!("Version: {version}"),
        "Section: games".to_string(),
        "Priority: optional".to_string(),
        format!("Architecture: {arch}"),
        format!("Installed-Size: {installed_size_kb}"),
        format!("Maintainer: {clean_maintainer}"),
        "Depends: libc6, libgl1, libx11-6, libxrandr2, libxi6, libxcursor1, libxinerama1, libasound2 | libasound2t64".to_string(),
        format!("Description: {short_desc}"),
    ];
    control_lines.extend(extended_desc_lines);
    let control_content = control_lines.join("\n") + "\n";
    let control_path = debian_dir.join("control");
    fs::write(&control_path, control_content)
        .map_err(|e| format!("Failed to write DEBIAN/control: {e}"))?;
    set_mode(&control_path, 0o644)?;

    // DEBIAN/postinst & DEBIAN/postrm to refresh desktop/icon/appstream caches
    let maintainer_script = "#!/bin/sh\n\
set -e\n\
if command -v update-desktop-database >/dev/null 2>&1; then\n\
    update-desktop-database -q /usr/share/applications || true\n\
fi\n\
if command -v gtk-update-icon-cache >/dev/null 2>&1; then\n\
    gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true\n\
fi\n\
if command -v appstreamcli >/dev/null 2>&1; then\n\
    appstreamcli refresh-cache --force >/dev/null 2>&1 || true\n\
fi\n";
    for script_name in ["postinst", "postrm"] {
        let script_path = debian_dir.join(script_name);
        fs::write(&script_path, maintainer_script)
            .map_err(|e| format!("Failed to write DEBIAN/{script_name}: {e}"))?;
        set_mode(&script_path, 0o755)?;
    }

    // Build .deb via dpkg-deb
    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("Failed to create output directory {}: {e}", out_dir.display()))?;
    let deb_path = out_dir.join(format!("{pkg_name}_{version}_{arch}.deb"));

    let supports_root_owner = Command::new("dpkg-deb")
        .arg("--help")
        .output()
        .map(|o| {
            String::from_utf8_lossy(&o.stdout).contains("--root-owner-group")
                || String::from_utf8_lossy(&o.stderr).contains("--root-owner-group")
        })
        .unwrap_or(false);

    let mut dpkg_cmd = Command::new("dpkg-deb");
    dpkg_cmd.arg("--build");
    if supports_root_owner {
        dpkg_cmd.arg("--root-owner-group");
    }
    dpkg_cmd.arg(&stage_root).arg(&deb_path);

    let output = dpkg_cmd.output().map_err(|e| {
        format!("Failed to execute dpkg-deb: {e}. Install 'dpkg' to build .deb packages.")
    })?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "dpkg-deb failed (status {:?}): {} {}",
            output.status.code(),
            stderr.trim(),
            stdout.trim()
        ));
    }

    Ok(deb_path)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst)
        .map_err(|e| format!("Failed to create directory {}: {e}", dst.display()))?;
    let entries = fs::read_dir(src)
        .map_err(|e| format!("Failed to read directory {}: {e}", src.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Directory entry error: {e}"))?;
        let src_path = entry.path();
        let dst_path = dst.join(entry.file_name());
        let meta = fs::symlink_metadata(&src_path)
            .map_err(|e| format!("Failed to inspect {}: {e}", src_path.display()))?;
        if meta.file_type().is_symlink() {
            #[cfg(unix)]
            {
                let target = fs::read_link(&src_path)
                    .map_err(|e| format!("Failed to read symlink {}: {e}", src_path.display()))?;
                std::os::unix::fs::symlink(&target, &dst_path).map_err(|e| {
                    format!("Failed to create symlink {}: {e}", dst_path.display())
                })?;
            }
            #[cfg(not(unix))]
            {
                fs::copy(&src_path, &dst_path)
                    .map_err(|e| format!("Failed to copy {}: {e}", src_path.display()))?;
            }
        } else if meta.is_dir() {
            copy_dir_recursive(&src_path, &dst_path)?;
        } else {
            fs::copy(&src_path, &dst_path)
                .map_err(|e| format!("Failed to copy {}: {e}", src_path.display()))?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = meta.permissions().mode() & 0o777;
                set_mode(&dst_path, mode)?;
            }
        }
    }
    Ok(())
}

fn dir_size_bytes(path: &Path) -> Result<u64, String> {
    let mut total = 0u64;
    if !path.exists() {
        return Ok(0);
    }
    let entries = fs::read_dir(path)
        .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Dir walk error: {e}"))?;
        let p = entry.path();
        let meta = fs::symlink_metadata(&p)
            .map_err(|e| format!("Metadata error for {}: {e}", p.display()))?;
        if meta.is_dir() {
            total = total.saturating_add(dir_size_bytes(&p)?);
        } else {
            total = total.saturating_add(meta.len());
        }
    }
    Ok(total)
}

fn set_dir_permissions_recursive(path: &Path, mode: u32) -> Result<(), String> {
    set_mode(path, mode)?;
    let entries = fs::read_dir(path)
        .map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("Dir walk error: {e}"))?;
        let p = entry.path();
        let meta = fs::symlink_metadata(&p)
            .map_err(|e| format!("Metadata error for {}: {e}", p.display()))?;
        if meta.is_dir() {
            set_dir_permissions_recursive(&p, mode)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode))
        .map_err(|e| format!("Failed to chmod {:o} {}: {e}", mode, path.display()))
}

#[cfg(not(unix))]
fn set_mode(_path: &Path, _mode: u32) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pyinstaller_linux_command_includes_engine_and_divyr() {
        let wizard = ExportWizard::default();
        let eng = Path::new("/workspace/divyr/engine");
        let (prog, args) = wizard.build_command("main.py", "shmup_demo", None, Some(eng), &[]);

        assert_eq!(prog, "uv");
        assert!(args
            .windows(2)
            .any(|w| w == ["--project", "/workspace/divyr/engine"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["--paths", "/workspace/divyr/engine"]));
        assert!(args.windows(2).any(|w| w == ["--collect-all", "divyr"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["--collect-submodules", "divyr"]));
        assert!(args.windows(2).any(|w| w == ["--collect-all", "raylib"]));
        assert!(args.windows(2).any(|w| w == ["--collect-all", "pyray"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["--hidden-import", "_cffi_backend"]));
        assert!(args.windows(2).any(|w| w == ["--collect-all", "PIL"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["--add-data", "assets:assets"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["--add-data", "divyr.toml:."]));
        assert_eq!(args.last().map(String::as_str), Some("main.py"));
    }

    #[test]
    fn test_pyinstaller_windows_separator() {
        let mut wizard = ExportWizard::default();
        wizard.target = ExportTarget::Windows;
        let (_prog, args) = wizard.build_command("main.py", "shmup_demo", None, None, &[]);

        assert!(args
            .windows(2)
            .any(|w| w == ["--add-data", "assets;assets"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["--add-data", "divyr.toml;."]));
    }

    #[test]
    fn test_nuitka_command_includes_engine_divyr_and_data() {
        let mut wizard = ExportWizard::default();
        wizard.backend = ExportBackend::Nuitka;
        let eng = Path::new("/tmp/divyr/engine");
        let (prog, args) = wizard.build_command("main.py", "shmup_demo", None, Some(eng), &[]);

        assert_eq!(prog, "uv");
        assert!(args
            .windows(2)
            .any(|w| w == ["--project", "/tmp/divyr/engine"]));
        assert!(args.iter().any(|a| a == "--include-package=divyr"));
        assert!(args.iter().any(|a| a == "--include-package=raylib"));
        assert!(args.iter().any(|a| a == "--include-package-data=raylib"));
        assert!(args.iter().any(|a| a == "--include-package=pyray"));
        assert!(args.iter().any(|a| a == "--include-package=PIL"));
        assert!(args
            .iter()
            .any(|a| a == "--include-data-dir=assets=assets"));
        assert!(args
            .iter()
            .any(|a| a == "--include-data-file=divyr.toml=divyr.toml"));
        assert!(args
            .iter()
            .any(|a| a == "--output-filename=shmup_demo"));
    }

    #[test]
    fn test_export_commands_include_project_dependencies_and_requirements() {
        let tmp = std::env::temp_dir().join(format!("divyr_export_deps_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("requirements.txt"), "peewee>=3.17\n").unwrap();

        let deps = vec!["sqlalchemy>=2.0".to_string(), "requests".to_string()];

        // PyInstaller
        let py_wiz = ExportWizard::default();
        let (_prog, py_args) =
            py_wiz.build_command("main.py", "orm_game", Some(&tmp), None, &deps);
        assert!(py_args.windows(2).any(|w| w == ["--with", "sqlalchemy>=2.0"]));
        assert!(py_args.windows(2).any(|w| w == ["--with", "requests"]));
        assert!(py_args
            .windows(2)
            .any(|w| w == ["--with-requirements", "requirements.txt"]));

        // Nuitka
        let mut nk_wiz = ExportWizard::default();
        nk_wiz.backend = ExportBackend::Nuitka;
        let (_prog, nk_args) =
            nk_wiz.build_command("main.py", "orm_game", Some(&tmp), None, &deps);
        assert!(nk_args.windows(2).any(|w| w == ["--with", "sqlalchemy>=2.0"]));
        assert!(nk_args.windows(2).any(|w| w == ["--with", "requests"]));
        assert!(nk_args
            .windows(2)
            .any(|w| w == ["--with-requirements", "requirements.txt"]));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_export_includes_root_ui_and_3d_dirs_when_present() {
        let tmp = std::env::temp_dir().join(format!("divyr_export_ui_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(tmp.join("ui")).unwrap();
        std::fs::create_dir_all(tmp.join("models")).unwrap();
        std::fs::create_dir_all(tmp.join("shaders")).unwrap();
        std::fs::create_dir_all(tmp.join("scenes")).unwrap();

        let py_wiz = ExportWizard::default();
        let (_prog, py_args) = py_wiz.build_command("main.py", "ui_game", Some(&tmp), None, &[]);
        assert!(py_args.windows(2).any(|w| w == ["--add-data", "assets:assets"]));
        assert!(py_args.windows(2).any(|w| w == ["--add-data", "ui:ui"]));
        assert!(py_args.windows(2).any(|w| w == ["--add-data", "models:models"]));
        assert!(py_args.windows(2).any(|w| w == ["--add-data", "shaders:shaders"]));
        assert!(py_args.windows(2).any(|w| w == ["--add-data", "scenes:scenes"]));

        let mut nk_wiz = ExportWizard::default();
        nk_wiz.backend = ExportBackend::Nuitka;
        let (_prog, nk_args) = nk_wiz.build_command("main.py", "ui_game", Some(&tmp), None, &[]);
        assert!(nk_args.iter().any(|a| a == "--include-data-dir=assets=assets"));
        assert!(nk_args.iter().any(|a| a == "--include-data-dir=ui=ui"));
        assert!(nk_args.iter().any(|a| a == "--include-data-dir=models=models"));
        assert!(nk_args.iter().any(|a| a == "--include-data-dir=shaders=shaders"));
        assert!(nk_args.iter().any(|a| a == "--include-data-dir=scenes=scenes"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_export_bundles_optional_physics_packages() {
        let tmp = std::env::temp_dir().join(format!("divyr_export_phys_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        std::fs::write(tmp.join("requirements.txt"), "rapier3d>=0.30.0\n").unwrap();

        let deps = vec!["pymunk>=6.9.0".to_string()];

        let py_wiz = ExportWizard::default();
        let (_prog, py_args) =
            py_wiz.build_command("main.py", "phys_game", Some(&tmp), None, &deps);
        assert!(py_args.windows(2).any(|w| w == ["--collect-all", "pymunk"]));
        assert!(py_args.windows(2).any(|w| w == ["--collect-all", "rapier3d"]));
        assert!(py_args.windows(2).any(|w| w == ["--collect-all", "numpy"]));

        // Without physics deps, neither should be collected
        let (_prog, py_plain) = py_wiz.build_command("main.py", "plain_game", None, None, &[]);
        assert!(!py_plain
            .iter()
            .any(|a| a == "pymunk" || a == "rapier3d" || a == "numpy"));

        let mut nk_wiz = ExportWizard::default();
        nk_wiz.backend = ExportBackend::Nuitka;
        let (_prog, nk_args) =
            nk_wiz.build_command("main.py", "phys_game", Some(&tmp), None, &deps);
        assert!(nk_args.iter().any(|a| a == "--include-package=pymunk"));
        assert!(nk_args.iter().any(|a| a == "--include-package-data=pymunk"));
        assert!(nk_args.iter().any(|a| a == "--include-package=rapier3d"));
        assert!(nk_args.iter().any(|a| a == "--include-package-data=rapier3d"));
        assert!(nk_args.iter().any(|a| a == "--include-package=numpy"));
        assert!(nk_args.iter().any(|a| a == "--include-package-data=numpy"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn test_sanitize_deb_package_name() {
        assert_eq!(sanitize_deb_package_name("shmup_demo"), "shmup-demo");
        assert_eq!(sanitize_deb_package_name("My Awesome Game!"), "my-awesome-game");
        assert_eq!(sanitize_deb_package_name("  ___Space__Invaders 2  "), "space-invaders-2");
        assert_eq!(sanitize_deb_package_name("a"), "divyr-game");
        assert_eq!(sanitize_deb_package_name(""), "divyr-game");
    }

    #[test]
    fn test_sanitize_deb_version() {
        assert_eq!(sanitize_deb_version("0.2.0"), "0.2.0");
        assert_eq!(sanitize_deb_version("1.0.0-rc1+ubuntu1"), "1.0.0-rc1+ubuntu1");
        assert_eq!(sanitize_deb_version("v1.0"), "0.1.0");
        assert_eq!(sanitize_deb_version(""), "0.1.0");
    }

    #[test]
    fn test_format_deb_description_multiline() {
        let (synopsis, body) = format_deb_description(
            "Retro arcade shooter\n\nFight waves of enemies.\nCollect power-ups.\n\n",
            "Shmup Demo",
        );
        assert_eq!(synopsis, "Retro arcade shooter");
        assert_eq!(
            body,
            vec![
                " .".to_string(),
                " Fight waves of enemies.".to_string(),
                " Collect power-ups.".to_string(),
            ]
        );
    }

    #[test]
    fn test_build_deb_spec_only_for_linux_when_enabled() {
        let mut wizard = ExportWizard::default();
        assert!(wizard
            .build_deb_spec("shmup_demo", "0.2.0", Some("Shmup Demo"), "main.py")
            .is_none());

        wizard.generate_deb = true;
        let spec = wizard
            .build_deb_spec("shmup_demo", "0.2.0", Some("Shmup Demo"), "main.py")
            .expect("should produce deb spec on Linux");
        assert_eq!(spec.package_name, "shmup-demo");
        assert_eq!(spec.version, "0.2.0");
        assert_eq!(spec.display_name, "Shmup Demo");

        wizard.target = ExportTarget::Windows;
        assert!(wizard
            .build_deb_spec("shmup_demo", "0.2.0", Some("Shmup Demo"), "main.py")
            .is_none());
    }

    #[test]
    fn test_build_deb_package_onefile_and_onedir() {
        if Command::new("dpkg-deb").arg("--version").output().is_err() {
            return;
        }

        let base = std::env::temp_dir().join(format!("divyr_deb_test_{}", std::process::id()));
        let _guard = TempDirGuard(base.clone());
        let dist = base.join("dist");
        fs::create_dir_all(&dist).unwrap();

        // 1) Onefile test
        let fake_bin = dist.join("shmup_demo");
        fs::write(&fake_bin, "#!/bin/sh\necho hello\n").unwrap();
        set_mode(&fake_bin, 0o755).unwrap();

        let spec = DebBuildSpec {
            backend: ExportBackend::PyInstaller,
            onefile: true,
            windowed: true,
            project_name: "shmup_demo".to_string(),
            display_name: "Shmup Demo".to_string(),
            entry_point: "main.py".to_string(),
            output_dir: "dist".to_string(),
            package_name: "shmup-demo".to_string(),
            version: "1.2.3".to_string(),
            maintainer: "Test Dev <test@example.com>".to_string(),
            description: "Retro shmup game".to_string(),
            icon_path: None,
        };

        let deb_path = build_deb_package(&base, &spec).expect("onefile deb build should succeed");
        assert!(deb_path.is_file());

        let contents = Command::new("dpkg-deb")
            .args(["--contents"])
            .arg(&deb_path)
            .output()
            .expect("dpkg-deb --contents");
        assert!(contents.status.success());
        let listing = String::from_utf8_lossy(&contents.stdout);
        assert!(listing.contains("./usr/bin/shmup-demo"));
        assert!(listing.contains("./usr/share/applications/shmup-demo.desktop"));
        assert!(listing.contains("./usr/share/metainfo/shmup-demo.metainfo.xml"));

        // 2) Onedir test
        fs::remove_file(&fake_bin).unwrap();
        let onedir = dist.join("shmup_demo");
        fs::create_dir_all(onedir.join("_internal")).unwrap();
        fs::write(onedir.join("shmup_demo"), "#!/bin/sh\necho onedir\n").unwrap();
        fs::write(onedir.join("_internal/data.txt"), "payload").unwrap();

        let mut onedir_spec = spec;
        onedir_spec.onefile = false;
        onedir_spec.version = "1.2.4".to_string();

        let deb_onedir =
            build_deb_package(&base, &onedir_spec).expect("onedir deb build should succeed");
        assert!(deb_onedir.is_file());

        let contents2 = Command::new("dpkg-deb")
            .args(["--contents"])
            .arg(&deb_onedir)
            .output()
            .expect("dpkg-deb --contents");
        assert!(contents2.status.success());
        let listing2 = String::from_utf8_lossy(&contents2.stdout);
        assert!(listing2.contains("./usr/bin/shmup-demo"));
        assert!(listing2.contains("./usr/lib/shmup-demo/shmup_demo"));
        assert!(listing2.contains("./usr/lib/shmup-demo/_internal/data.txt"));
        assert!(listing2.contains("./usr/share/applications/shmup-demo.desktop"));
    }

    #[cfg(unix)]
    #[test]
    fn test_export_commands_add_frozen_for_readonly_engine_with_lockfile() {
        use std::os::unix::fs::PermissionsExt;

        struct RoGuard(PathBuf);
        impl Drop for RoGuard {
            fn drop(&mut self) {
                let eng = self.0.join("engine");
                if eng.exists() {
                    let _ = fs::set_permissions(&eng, fs::Permissions::from_mode(0o755));
                }
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        let base = std::env::temp_dir().join(format!(
            "divyr_export_frozen_test_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        let eng = base.join("engine");
        fs::create_dir_all(&eng).unwrap();
        let _guard = RoGuard(base.clone());

        fs::write(eng.join("pyproject.toml"), "[project]\nname = 'divyr'\n").unwrap();
        fs::write(eng.join("uv.lock"), "version = 1\n").unwrap();
        fs::set_permissions(&eng, fs::Permissions::from_mode(0o555)).unwrap();

        if crate::runner::should_freeze_uv_for_engine(&eng) {
            let py_wiz = ExportWizard::default();
            let (_prog, py_args) =
                py_wiz.build_command("main.py", "shmup_demo", None, Some(&eng), &[]);
            assert!(py_args.iter().any(|a| a == "--frozen"));

            let mut nk_wiz = ExportWizard::default();
            nk_wiz.backend = ExportBackend::Nuitka;
            let (_prog, nk_args) =
                nk_wiz.build_command("main.py", "shmup_demo", None, Some(&eng), &[]);
            assert!(nk_args.iter().any(|a| a == "--frozen"));
        }
    }
}
