use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogPurpose {
    OpenProject,
    PickNewProjectParent,
    PickExportOutputDir,
    PickExportIcon,
    ImportFpgImages { editor_id: u64 },
    ImportFpgSpritesheet { editor_id: u64 },
    ReplaceFpgGraphImage { editor_id: u64, graph_idx: usize },
    SavePixelArtAs { editor_id: u64 },
    ImportModel3D,
    PickShader,
}

#[derive(Debug, Clone)]
pub struct DialogResult {
    pub purpose: DialogPurpose,
    pub path: Option<PathBuf>,
    pub paths: Vec<PathBuf>,
}

/// Non-blocking native system file/folder dialog manager.
/// Spawns dialogs on a background thread so egui's render loop never stalls.
pub struct DialogManager {
    tx: Sender<DialogResult>,
    rx: Receiver<DialogResult>,
    pub in_flight: bool,
}

impl DialogManager {
    pub fn new() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            tx,
            rx,
            in_flight: false,
        }
    }

    pub fn pick_folder(
        &mut self,
        purpose: DialogPurpose,
        title: impl Into<String>,
        start_dir: Option<PathBuf>,
        ctx: egui::Context,
    ) {
        if self.in_flight {
            return;
        }
        self.in_flight = true;
        let tx = self.tx.clone();
        let title = title.into();

        thread::spawn(move || {
            let picked = pick_folder_blocking(&title, start_dir.as_deref());
            let _ = tx.send(DialogResult {
                purpose,
                paths: picked.clone().into_iter().collect(),
                path: picked,
            });
            ctx.request_repaint();
        });
    }

    pub fn pick_file(
        &mut self,
        purpose: DialogPurpose,
        title: impl Into<String>,
        start_dir: Option<PathBuf>,
        filter_name: &'static str,
        extensions: &'static [&'static str],
        ctx: egui::Context,
    ) {
        if self.in_flight {
            return;
        }
        self.in_flight = true;
        let tx = self.tx.clone();
        let title = title.into();

        thread::spawn(move || {
            let picked = pick_file_blocking(&title, start_dir.as_deref(), filter_name, extensions);
            let _ = tx.send(DialogResult {
                purpose,
                paths: picked.clone().into_iter().collect(),
                path: picked,
            });
            ctx.request_repaint();
        });
    }

    pub fn pick_files(
        &mut self,
        purpose: DialogPurpose,
        title: impl Into<String>,
        start_dir: Option<PathBuf>,
        filter_name: &'static str,
        extensions: &'static [&'static str],
        ctx: egui::Context,
    ) {
        if self.in_flight {
            return;
        }
        self.in_flight = true;
        let tx = self.tx.clone();
        let title = title.into();

        thread::spawn(move || {
            let picked = pick_files_blocking(&title, start_dir.as_deref(), filter_name, extensions);
            let first = picked.first().cloned();
            let _ = tx.send(DialogResult {
                purpose,
                path: first,
                paths: picked,
            });
            ctx.request_repaint();
        });
    }

    pub fn save_file(
        &mut self,
        purpose: DialogPurpose,
        title: impl Into<String>,
        start_dir: Option<PathBuf>,
        default_name: Option<String>,
        filter_name: &'static str,
        extensions: &'static [&'static str],
        ctx: egui::Context,
    ) {
        if self.in_flight {
            return;
        }
        self.in_flight = true;
        let tx = self.tx.clone();
        let title = title.into();

        thread::spawn(move || {
            let picked = save_file_blocking(
                &title,
                start_dir.as_deref(),
                default_name.as_deref(),
                filter_name,
                extensions,
            );
            let _ = tx.send(DialogResult {
                purpose,
                paths: picked.clone().into_iter().collect(),
                path: picked,
            });
            ctx.request_repaint();
        });
    }

    pub fn poll(&mut self) -> Vec<DialogResult> {
        let mut results = Vec::new();
        while let Ok(res) = self.rx.try_recv() {
            self.in_flight = false;
            results.push(res);
        }
        results
    }
}

fn pick_folder_blocking(title: &str, start_dir: Option<&Path>) -> Option<PathBuf> {
    // Primary path: native XDG Desktop Portal via rfd (Ubuntu GNOME / KDE / Wayland / X11)
    let has_dbus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some();
    if has_dbus {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
            dialog = dialog.set_directory(dir);
        }
        let result = std::panic::catch_unwind(move || dialog.pick_folder());
        if let Ok(path_opt) = result {
            return path_opt;
        }
    }

    // Fallback: zenity or kdialog when portal/DBus is unavailable
    fallback_cli_pick_folder(title, start_dir)
}

fn pick_file_blocking(
    title: &str,
    start_dir: Option<&Path>,
    filter_name: &str,
    extensions: &[&str],
) -> Option<PathBuf> {
    let has_dbus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some();
    if has_dbus {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if !extensions.is_empty() {
            dialog = dialog.add_filter(filter_name, extensions);
        }
        if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
            dialog = dialog.set_directory(dir);
        }
        let result = std::panic::catch_unwind(move || dialog.pick_file());
        if let Ok(path_opt) = result {
            return path_opt;
        }
    }

    fallback_cli_pick_file(title, start_dir, filter_name, extensions)
}

fn pick_files_blocking(
    title: &str,
    start_dir: Option<&Path>,
    filter_name: &str,
    extensions: &[&str],
) -> Vec<PathBuf> {
    let has_dbus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some();
    if has_dbus {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if !extensions.is_empty() {
            dialog = dialog.add_filter(filter_name, extensions);
        }
        if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
            dialog = dialog.set_directory(dir);
        }
        let result = std::panic::catch_unwind(move || dialog.pick_files());
        if let Ok(paths_opt) = result {
            return paths_opt.unwrap_or_default();
        }
    }

    fallback_cli_pick_files(title, start_dir, filter_name, extensions)
}

fn save_file_blocking(
    title: &str,
    start_dir: Option<&Path>,
    default_name: Option<&str>,
    filter_name: &str,
    extensions: &[&str],
) -> Option<PathBuf> {
    let has_dbus = std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some();
    if has_dbus {
        let mut dialog = rfd::FileDialog::new().set_title(title);
        if !extensions.is_empty() {
            dialog = dialog.add_filter(filter_name, extensions);
        }
        if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
            dialog = dialog.set_directory(dir);
        }
        if let Some(name) = default_name.filter(|s| !s.is_empty()) {
            dialog = dialog.set_file_name(name);
        }
        let result = std::panic::catch_unwind(move || dialog.save_file());
        if let Ok(path_opt) = result {
            return path_opt;
        }
    }

    fallback_cli_save_file(title, start_dir, default_name, filter_name, extensions)
}

fn fallback_cli_save_file(
    title: &str,
    start_dir: Option<&Path>,
    default_name: Option<&str>,
    filter_name: &str,
    extensions: &[&str],
) -> Option<PathBuf> {
    let mut zenity = Command::new("zenity");
    zenity
        .arg("--file-selection")
        .arg("--save")
        .arg("--confirm-overwrite")
        .arg(format!("--title={title}"));
    if !extensions.is_empty() {
        let globs = extensions
            .iter()
            .map(|e| format!("*.{e}"))
            .collect::<Vec<_>>()
            .join(" ");
        zenity.arg(format!("--file-filter={filter_name} | {globs}"));
    }
    if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
        let target = match default_name.filter(|s| !s.is_empty()) {
            Some(name) => dir.join(name).display().to_string(),
            None => {
                let mut s = dir.display().to_string();
                if !s.ends_with('/') {
                    s.push('/');
                }
                s
            }
        };
        zenity.arg(format!("--filename={target}"));
    }
    if let Ok(out) = zenity.output() {
        if out.status.success() {
            return parse_dialog_stdout(&out.stdout);
        }
        return None;
    }

    let mut kdialog = Command::new("kdialog");
    kdialog.arg("--getsavefilename");
    if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
        match default_name.filter(|s| !s.is_empty()) {
            Some(name) => kdialog.arg(dir.join(name)),
            None => kdialog.arg(dir),
        };
    } else {
        kdialog.arg(default_name.unwrap_or("sprite.png"));
    }
    if !extensions.is_empty() {
        let globs = extensions
            .iter()
            .map(|e| format!("*.{e}"))
            .collect::<Vec<_>>()
            .join(" ");
        kdialog.arg(format!("{globs}|{filter_name}"));
    }
    kdialog.arg("--title").arg(title);
    if let Ok(out) = kdialog.output() {
        if out.status.success() {
            return parse_dialog_stdout(&out.stdout);
        }
    }

    None
}

fn fallback_cli_pick_files(
    title: &str,
    start_dir: Option<&Path>,
    filter_name: &str,
    extensions: &[&str],
) -> Vec<PathBuf> {
    let mut zenity = Command::new("zenity");
    zenity
        .arg("--file-selection")
        .arg("--multiple")
        .arg("--separator=\n")
        .arg(format!("--title={title}"));
    if !extensions.is_empty() {
        let globs = extensions
            .iter()
            .map(|e| format!("*.{e}"))
            .collect::<Vec<_>>()
            .join(" ");
        zenity.arg(format!("--file-filter={filter_name} | {globs}"));
    }
    if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
        let mut s = dir.display().to_string();
        if !s.ends_with('/') {
            s.push('/');
        }
        zenity.arg(format!("--filename={s}"));
    }
    if let Ok(out) = zenity.output() {
        if out.status.success() {
            return parse_dialog_stdout_multi(&out.stdout);
        }
        return Vec::new();
    }

    let mut kdialog = Command::new("kdialog");
    kdialog
        .arg("--getopenfilename")
        .arg("--multiple")
        .arg("--separate-output");
    if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
        kdialog.arg(dir);
    } else {
        kdialog.arg(".");
    }
    if !extensions.is_empty() {
        let globs = extensions
            .iter()
            .map(|e| format!("*.{e}"))
            .collect::<Vec<_>>()
            .join(" ");
        kdialog.arg(format!("{globs}|{filter_name}"));
    }
    kdialog.arg("--title").arg(title);
    if let Ok(out) = kdialog.output() {
        if out.status.success() {
            return parse_dialog_stdout_multi(&out.stdout);
        }
    }

    Vec::new()
}

fn fallback_cli_pick_file(
    title: &str,
    start_dir: Option<&Path>,
    filter_name: &str,
    extensions: &[&str],
) -> Option<PathBuf> {
    let mut zenity = Command::new("zenity");
    zenity
        .arg("--file-selection")
        .arg(format!("--title={title}"));
    if !extensions.is_empty() {
        let globs = extensions
            .iter()
            .map(|e| format!("*.{e}"))
            .collect::<Vec<_>>()
            .join(" ");
        zenity.arg(format!("--file-filter={filter_name} | {globs}"));
    }
    if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
        let mut s = dir.display().to_string();
        if !s.ends_with('/') {
            s.push('/');
        }
        zenity.arg(format!("--filename={s}"));
    }
    if let Ok(out) = zenity.output() {
        if out.status.success() {
            return parse_dialog_stdout(&out.stdout);
        }
        return None;
    }

    let mut kdialog = Command::new("kdialog");
    kdialog.arg("--getopenfilename");
    if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
        kdialog.arg(dir);
    } else {
        kdialog.arg(".");
    }
    if !extensions.is_empty() {
        let globs = extensions
            .iter()
            .map(|e| format!("*.{e}"))
            .collect::<Vec<_>>()
            .join(" ");
        kdialog.arg(format!("{globs}|{filter_name}"));
    }
    kdialog.arg("--title").arg(title);
    if let Ok(out) = kdialog.output() {
        if out.status.success() {
            return parse_dialog_stdout(&out.stdout);
        }
    }

    None
}

fn fallback_cli_pick_folder(title: &str, start_dir: Option<&Path>) -> Option<PathBuf> {
    // Try zenity
    let mut zenity = Command::new("zenity");
    zenity
        .arg("--file-selection")
        .arg("--directory")
        .arg(format!("--title={title}"));
    if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
        let mut s = dir.display().to_string();
        if !s.ends_with('/') {
            s.push('/');
        }
        zenity.arg(format!("--filename={s}"));
    }
    if let Ok(out) = zenity.output() {
        if out.status.success() {
            return parse_dialog_stdout(&out.stdout);
        }
        return None;
    }

    // Try kdialog
    let mut kdialog = Command::new("kdialog");
    kdialog.arg("--getexistingdirectory");
    if let Some(dir) = start_dir.filter(|d| d.is_dir()) {
        kdialog.arg(dir);
    } else {
        kdialog.arg(".");
    }
    kdialog.arg("--title").arg(title);
    if let Ok(out) = kdialog.output() {
        if out.status.success() {
            return parse_dialog_stdout(&out.stdout);
        }
    }

    None
}

pub fn parse_dialog_stdout(stdout: &[u8]) -> Option<PathBuf> {
    let text = String::from_utf8_lossy(stdout);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(PathBuf::from(trimmed))
    }
}

pub fn parse_dialog_stdout_multi(stdout: &[u8]) -> Vec<PathBuf> {
    String::from_utf8_lossy(stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(PathBuf::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_dialog_stdout() {
        assert_eq!(
            parse_dialog_stdout(b"/workspace/divyr/examples/shmup_demo\n"),
            Some(PathBuf::from("/workspace/divyr/examples/shmup_demo"))
        );
        assert_eq!(parse_dialog_stdout(b"   \n"), None);
        assert_eq!(parse_dialog_stdout(b""), None);
    }

    #[test]
    fn test_parse_dialog_stdout_multi() {
        let raw = b"/tmp/a.png\n/tmp/b.png\n  \n/tmp/c.png\n";
        assert_eq!(
            parse_dialog_stdout_multi(raw),
            vec![
                PathBuf::from("/tmp/a.png"),
                PathBuf::from("/tmp/b.png"),
                PathBuf::from("/tmp/c.png"),
            ]
        );
        assert!(parse_dialog_stdout_multi(b"  \n").is_empty());
    }
}
