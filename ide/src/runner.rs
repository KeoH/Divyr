use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;

use crate::editors::code::LintDiagnostic;
use crate::export::DebBuildSpec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Stopped,
    Running,
    Debugging,
}

#[derive(Debug, Clone)]
pub enum RunnerEvent {
    Stdout(String),
    Stderr(String),
    System(String),
    Exited(Option<i32>),
    ExportPhase(String),
    ExportLog(String),
    ExportFinished {
        success: bool,
        message: String,
        output_path: Option<PathBuf>,
    },
    LintResult {
        path: PathBuf,
        diagnostics: Vec<LintDiagnostic>,
    },
}

pub struct ProjectRunner {
    child: Option<Child>,
    pub state: RunState,
    pub debug_port: u16,
    tx: Sender<RunnerEvent>,
    rx: Receiver<RunnerEvent>,
    active_jobs: Arc<AtomicUsize>,
    pub uv_available: bool,
    pub ruff_available: bool,
    ruff_bin: Option<PathBuf>,
}

impl ProjectRunner {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        let uv_available = Command::new("uv")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        let ruff_bin = find_ruff_binary();
        let ruff_available = ruff_bin.is_some();

        Self {
            child: None,
            state: RunState::Stopped,
            debug_port: crate::ipc::DEFAULT_DEBUG_PORT,
            tx,
            rx,
            active_jobs: Arc::new(AtomicUsize::new(0)),
            uv_available,
            ruff_available,
            ruff_bin,
        }
    }

    pub fn has_active_jobs(&self) -> bool {
        self.active_jobs.load(Ordering::Relaxed) > 0
    }

    pub fn start(
        &mut self,
        project_dir: &Path,
        engine_dir: Option<&Path>,
        dependencies: &[String],
        debug: bool,
        debug_port: u16,
    ) -> Result<(), String> {
        self.stop();
        self.debug_port = debug_port;

        let (program, args) = build_run_command(
            self.uv_available,
            project_dir,
            engine_dir,
            dependencies,
            debug,
            debug_port,
        );

        let mut cmd = Command::new(&program);
        cmd.args(&args);
        if self.uv_available {
            if let Some(eng) = engine_dir {
                if eng.join("pyproject.toml").is_file() {
                    if let Some(venv_dir) = uv_project_env_for_engine(eng) {
                        cmd.env("UV_PROJECT_ENVIRONMENT", venv_dir);
                    }
                    if should_freeze_uv_for_engine(eng) {
                        cmd.env("UV_FROZEN", "1");
                    }
                }
            }
        }

        cmd.current_dir(project_dir)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        let mode = if debug {
            format!("DEBUG (IPC port {debug_port})")
        } else {
            "PLAY".to_string()
        };
        let _ = self.tx.send(RunnerEvent::System(format!(
            "Launching {} in {mode} mode...",
            project_dir.display()
        )));

        let has_req_txt = crate::project::has_project_requirements_txt(project_dir);
        let active_deps: Vec<&str> = dependencies
            .iter()
            .map(|d| d.trim())
            .filter(|d| !d.is_empty())
            .collect();
        if !active_deps.is_empty() || has_req_txt {
            let mut summary: Vec<String> = active_deps.iter().map(|s| (*s).to_string()).collect();
            if has_req_txt {
                summary.push("requirements.txt".to_string());
            }
            if self.uv_available {
                let _ = self.tx.send(RunnerEvent::System(format!(
                    "Project dependencies (uv): {}",
                    summary.join(", ")
                )));
            } else {
                let _ = self.tx.send(RunnerEvent::System(format!(
                    "Warning: uv is not installed — project dependencies ({}) require uv or manual installation in python3.",
                    summary.join(", ")
                )));
            }
        }

        let mut child = cmd.spawn().map_err(|e| format!("Failed to spawn engine: {e}"))?;

        if let Some(stdout) = child.stdout.take() {
            let tx = self.tx.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stdout);
                for line in reader.lines().map_while(Result::ok) {
                    let _ = tx.send(RunnerEvent::Stdout(line));
                }
            });
        }

        if let Some(stderr) = child.stderr.take() {
            let tx = self.tx.clone();
            thread::spawn(move || {
                let reader = BufReader::new(stderr);
                for line in reader.lines().map_while(Result::ok) {
                    let _ = tx.send(RunnerEvent::Stderr(line));
                }
            });
        }

        self.child = Some(child);
        self.state = if debug {
            RunState::Debugging
        } else {
            RunState::Running
        };
        Ok(())
    }

    pub fn run_shell_command(
        &mut self,
        cwd: &Path,
        program: &str,
        args: &[String],
        engine_dir: Option<&Path>,
        output_dir: &str,
        deb_spec: Option<DebBuildSpec>,
    ) -> Result<(), String> {
        let tx = self.tx.clone();
        let cwd = cwd.to_path_buf();
        let program = program.to_string();
        let args = args.to_vec();
        let output_dir = output_dir.to_string();
        let uv_env = engine_dir.and_then(uv_project_env_for_engine);
        let uv_frozen = engine_dir.is_some_and(should_freeze_uv_for_engine);

        let active_jobs = Arc::clone(&self.active_jobs);
        active_jobs.fetch_add(1, Ordering::Relaxed);

        let cmd_line = format!("$ {} {}", program, args.join(" "));
        let _ = tx.send(RunnerEvent::System(cmd_line.clone()));
        let _ = tx.send(RunnerEvent::ExportLog(cmd_line));

        thread::spawn(move || {
            struct JobGuard(Arc<AtomicUsize>);
            impl Drop for JobGuard {
                fn drop(&mut self) {
                    self.0.fetch_sub(1, Ordering::Relaxed);
                }
            }
            let _job_guard = JobGuard(active_jobs);

            let mut cmd = Command::new(&program);
            cmd.args(&args)
                .current_dir(&cwd)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            if let Some(venv_dir) = uv_env {
                cmd.env("UV_PROJECT_ENVIRONMENT", venv_dir);
            }
            if uv_frozen {
                cmd.env("UV_FROZEN", "1");
            }
            match cmd.spawn() {
                Ok(mut child) => {
                    let out_handle = child.stdout.take().map(|stdout| {
                        let tx_out = tx.clone();
                        thread::spawn(move || {
                            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                                let _ = tx_out.send(RunnerEvent::ExportLog(line.clone()));
                                let _ = tx_out.send(RunnerEvent::Stdout(line));
                            }
                        })
                    });
                    let err_handle = child.stderr.take().map(|stderr| {
                        let tx_err = tx.clone();
                        thread::spawn(move || {
                            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                                let _ = tx_err.send(RunnerEvent::ExportLog(line.clone()));
                                let _ = tx_err.send(RunnerEvent::Stderr(line));
                            }
                        })
                    });
                    let code = child.wait().ok().and_then(|s| s.code());
                    if let Some(h) = out_handle {
                        let _ = h.join();
                    }
                    if let Some(h) = err_handle {
                        let _ = h.join();
                    }
                    let _ = tx.send(RunnerEvent::System(format!(
                        "Command finished (exit code: {:?})",
                        code
                    )));

                    if let Some(spec) = deb_spec {
                        if code == Some(0) {
                            let phase = format!(
                                "Packaging Ubuntu .deb ({}_{})...",
                                spec.package_name, spec.version
                            );
                            let _ = tx.send(RunnerEvent::ExportPhase(phase.clone()));
                            let _ = tx.send(RunnerEvent::ExportLog(phase.clone()));
                            let _ = tx.send(RunnerEvent::System(phase));

                            match crate::export::build_deb_package(&cwd, &spec) {
                                Ok(deb_path) => {
                                    let created_msg = format!(
                                        "Ubuntu .deb package created: {}",
                                        deb_path.display()
                                    );
                                    let _ = tx.send(RunnerEvent::ExportLog(created_msg.clone()));
                                    let _ = tx.send(RunnerEvent::System(created_msg));
                                    let _ = tx.send(RunnerEvent::System(format!(
                                        "Install with: sudo apt install \"{}\"",
                                        deb_path.display()
                                    )));
                                    let _ = tx.send(RunnerEvent::ExportFinished {
                                        success: true,
                                        message: "Ubuntu .deb package built successfully"
                                            .to_string(),
                                        output_path: Some(deb_path),
                                    });
                                }
                                Err(err) => {
                                    let msg = format!("Failed to build .deb package: {err}");
                                    let _ = tx.send(RunnerEvent::ExportLog(msg.clone()));
                                    let _ = tx.send(RunnerEvent::Stderr(msg.clone()));
                                    let _ = tx.send(RunnerEvent::ExportFinished {
                                        success: false,
                                        message: msg,
                                        output_path: None,
                                    });
                                }
                            }
                        } else {
                            let msg = format!(
                                "Build failed (exit code: {:?}); skipped .deb packaging.",
                                code
                            );
                            let _ = tx.send(RunnerEvent::Stderr(msg.clone()));
                            let _ = tx.send(RunnerEvent::ExportFinished {
                                success: false,
                                message: msg,
                                output_path: None,
                            });
                        }
                    } else if code == Some(0) {
                        let resolved_out = {
                            let p = Path::new(&output_dir);
                            if p.is_absolute() {
                                p.to_path_buf()
                            } else {
                                cwd.join(p)
                            }
                        };
                        let _ = tx.send(RunnerEvent::ExportFinished {
                            success: true,
                            message: "Standalone build completed successfully".to_string(),
                            output_path: Some(resolved_out),
                        });
                    } else {
                        let _ = tx.send(RunnerEvent::ExportFinished {
                            success: false,
                            message: format!("Build failed (exit code: {:?})", code),
                            output_path: None,
                        });
                    }
                }
                Err(e) => {
                    let msg = format!("Failed to run {program}: {e}");
                    let _ = tx.send(RunnerEvent::ExportLog(msg.clone()));
                    let _ = tx.send(RunnerEvent::Stderr(msg.clone()));
                    let _ = tx.send(RunnerEvent::ExportFinished {
                        success: false,
                        message: msg,
                        output_path: None,
                    });
                }
            }
        });
        Ok(())
    }

    pub fn lint_file_async(&self, path: PathBuf, project_dir: Option<&Path>, explicit: bool) {
        let ruff_bin = self
            .ruff_bin
            .clone()
            .or_else(|| project_dir.and_then(find_project_ruff_binary));
        let Some(ruff_bin) = ruff_bin else {
            if explicit {
                let _ = self.tx.send(RunnerEvent::System(
                    "ruff not found in PATH — install it (e.g. `uv tool install ruff` or `pip install ruff`) to enable Python linting.".to_string(),
                ));
            }
            return;
        };
        let tx = self.tx.clone();
        thread::spawn(move || {
            let output = Command::new(&ruff_bin)
                .args(["check", "--output-format", "concise"])
                .arg(&path)
                .output();
            if let Ok(out) = output {
                let stdout = String::from_utf8_lossy(&out.stdout);
                let mut diags = Vec::new();
                for line in stdout.lines() {
                    if let Some(d) = parse_ruff_concise_line(line) {
                        diags.push(d);
                    }
                }
                let _ = tx.send(RunnerEvent::LintResult {
                    path,
                    diagnostics: diags,
                });
            }
        });
    }

    pub fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
            let _ = self
                .tx
                .send(RunnerEvent::System("Process stopped by IDE.".to_string()));
        }
        self.state = RunState::Stopped;
    }

    pub fn poll(&mut self) -> Vec<RunnerEvent> {
        if let Some(child) = self.child.as_mut() {
            if let Ok(Some(status)) = child.try_wait() {
                self.child = None;
                self.state = RunState::Stopped;
                let _ = self.tx.send(RunnerEvent::Exited(status.code()));
            }
        }
        let mut events = Vec::new();
        while let Ok(evt) = self.rx.try_recv() {
            events.push(evt);
        }
        events
    }
}

impl Drop for ProjectRunner {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Builds the command and arguments used to launch a Divyr project.
pub fn build_run_command(
    uv_available: bool,
    project_dir: &Path,
    engine_dir: Option<&Path>,
    dependencies: &[String],
    debug: bool,
    debug_port: u16,
) -> (String, Vec<String>) {
    if uv_available {
        let mut args = vec!["run".to_string()];
        if let Some(eng) = engine_dir {
            if eng.join("pyproject.toml").is_file() {
                args.push("--project".to_string());
                args.push(eng.display().to_string());
                if should_freeze_uv_for_engine(eng) {
                    args.push("--frozen".to_string());
                }
            }
        }
        args.extend(crate::project::uv_dependency_args(
            Some(project_dir),
            dependencies,
        ));
        args.push("divyr".to_string());
        args.push("run".to_string());
        args.push(project_dir.display().to_string());
        if debug {
            args.push("--debug-port".to_string());
            args.push(debug_port.to_string());
        }
        ("uv".to_string(), args)
    } else {
        let mut args = vec![
            "-m".to_string(),
            "divyr.cli".to_string(),
            "run".to_string(),
            project_dir.display().to_string(),
        ];
        if debug {
            args.push("--debug-port".to_string());
            args.push(debug_port.to_string());
        }
        ("python3".to_string(), args)
    }
}

fn probe_ruff_binary(candidate: &Path) -> bool {
    Command::new(candidate)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn find_project_ruff_binary(project_dir: &Path) -> Option<PathBuf> {
    for candidate in [
        project_dir.join(".venv").join("bin").join("ruff"),
        project_dir.join("venv").join("bin").join("ruff"),
    ] {
        if candidate.is_file() && probe_ruff_binary(&candidate) {
            return Some(candidate);
        }
    }
    None
}

fn find_ruff_binary() -> Option<PathBuf> {
    let bare = PathBuf::from("ruff");
    if probe_ruff_binary(&bare) {
        return Some(bare);
    }

    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        for candidate in [
            home.join(".local").join("bin").join("ruff"),
            home.join(".cargo").join("bin").join("ruff"),
        ] {
            if candidate.is_file() && probe_ruff_binary(&candidate) {
                return Some(candidate);
            }
        }
    }

    None
}

fn parse_ruff_concise_line(line: &str) -> Option<LintDiagnostic> {
    // Format: path/to/file.py:12:5: F401 `os` imported but unused
    let parts: Vec<&str> = line.splitn(4, ':').collect();
    if parts.len() < 4 {
        return None;
    }
    let line_no = parts[1].trim().parse::<usize>().ok()?;
    let col_no = parts[2].trim().parse::<usize>().ok()?;
    let rest = parts[3].trim();
    let mut split = rest.splitn(2, ' ');
    let code = split.next()?.to_string();
    let message = split.next().unwrap_or("").trim().to_string();
    Some(LintDiagnostic {
        line: line_no,
        col: col_no,
        code,
        message,
    })
}

/// Returns a user-writable `UV_PROJECT_ENVIRONMENT` cache path when `engine_dir`
/// is not writable (for example, when installed via `.deb` in `/usr/share/divyr-studio/engine`).
pub fn uv_project_env_for_engine(engine_dir: &Path) -> Option<PathBuf> {
    if is_dir_writable(engine_dir) {
        return None;
    }
    let cache_base = std::env::var_os("XDG_CACHE_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    let venv_dir = cache_base.join("divyr-studio").join("venv");
    if let Some(parent) = venv_dir.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    Some(venv_dir)
}

/// Returns `true` when `uv` should run in `--frozen` mode against `engine_dir`:
/// specifically when `engine_dir` is not writable (e.g. AppImage FUSE mount or
/// `/usr/share/divyr-studio/engine`) and contains a bundled `uv.lock`.
/// Without `--frozen` / `UV_FROZEN=1`, `uv run --project <engine_dir>` tries to
/// rewrite `uv.lock` in place and fails on read-only filesystems.
pub fn should_freeze_uv_for_engine(engine_dir: &Path) -> bool {
    !is_dir_writable(engine_dir) && engine_dir.join("uv.lock").is_file()
}

fn is_dir_writable(dir: &Path) -> bool {
    let probe = dir.join(format!(".divyr_write_probe_{}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_uv_project_env_for_non_writable_engine_dir() {
        // A path inside /usr/share (or non-existent root path) is not writable for non-root users
        let ro_path = Path::new("/nonexistent_divyr_readonly_engine_dir");
        let venv = uv_project_env_for_engine(ro_path)
            .expect("non-writable engine_dir should return a cache venv path");
        assert!(venv.ends_with(Path::new("divyr-studio").join("venv")));
    }

    #[test]
    fn test_uv_project_env_for_writable_dir_is_none() {
        let tmp = std::env::temp_dir();
        assert_eq!(uv_project_env_for_engine(&tmp), None);
    }

    #[test]
    fn test_missing_ruff_is_silent_on_auto_lint_and_notifies_on_explicit_lint() {
        let mut runner = ProjectRunner::new();
        runner.ruff_available = false;
        runner.ruff_bin = None;

        // Automatic lint (e.g. on save) should not spam the console
        runner.lint_file_async(PathBuf::from("main.py"), None, false);
        assert!(runner.poll().is_empty());

        // Explicit lint request should inform the user once
        runner.lint_file_async(PathBuf::from("main.py"), None, true);
        let events = runner.poll();
        assert_eq!(events.len(), 1);
        match &events[0] {
            RunnerEvent::System(msg) => assert!(msg.contains("ruff not found")),
            other => panic!("expected RunnerEvent::System, got {other:?}"),
        }
    }

    #[test]
    fn test_build_run_command_includes_project_dependencies_and_requirements() {
        let base = std::env::temp_dir().join(format!("divyr_run_cmd_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let proj = base.join("game");
        let eng = base.join("engine");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::create_dir_all(&eng).unwrap();
        std::fs::write(eng.join("pyproject.toml"), "[project]\nname = 'divyr'\n").unwrap();
        std::fs::write(proj.join("requirements.txt"), "peewee>=3.17\n").unwrap();

        let deps = vec!["sqlalchemy>=2.0".to_string(), "requests".to_string()];
        let (prog, args) = build_run_command(true, &proj, Some(&eng), &deps, true, 19890);

        assert_eq!(prog, "uv");
        assert!(args.windows(2).any(|w| w == ["--with", "sqlalchemy>=2.0"]));
        assert!(args.windows(2).any(|w| w == ["--with", "requests"]));
        assert!(args
            .windows(2)
            .any(|w| w == ["--with-requirements", "requirements.txt"]));
        assert!(args.windows(2).any(|w| w == ["--debug-port", "19890"]));

        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn test_should_freeze_uv_for_readonly_engine_with_lockfile() {
        use std::os::unix::fs::PermissionsExt;

        struct RoGuard(PathBuf);
        impl Drop for RoGuard {
            fn drop(&mut self) {
                let eng = self.0.join("engine");
                if eng.exists() {
                    let _ = std::fs::set_permissions(&eng, std::fs::Permissions::from_mode(0o755));
                }
                let _ = std::fs::remove_dir_all(&self.0);
            }
        }

        let base = std::env::temp_dir().join(format!(
            "divyr_uv_frozen_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        let proj = base.join("game");
        let eng = base.join("engine");
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::create_dir_all(&eng).unwrap();
        let _guard = RoGuard(base.clone());

        std::fs::write(eng.join("pyproject.toml"), "[project]\nname = 'divyr'\n").unwrap();
        std::fs::write(eng.join("uv.lock"), "version = 1\n").unwrap();

        assert!(!should_freeze_uv_for_engine(&eng));

        std::fs::set_permissions(&eng, std::fs::Permissions::from_mode(0o555)).unwrap();
        if !is_dir_writable(&eng) {
            assert!(should_freeze_uv_for_engine(&eng));
            let (_prog, args) = build_run_command(true, &proj, Some(&eng), &[], false, 19890);
            assert!(args.iter().any(|a| a == "--frozen"));

            std::fs::set_permissions(&eng, std::fs::Permissions::from_mode(0o755)).unwrap();
            std::fs::remove_file(eng.join("uv.lock")).unwrap();
            std::fs::set_permissions(&eng, std::fs::Permissions::from_mode(0o555)).unwrap();
            assert!(!should_freeze_uv_for_engine(&eng));
        }
    }
}
