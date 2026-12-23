mod app;
mod dialogs;
mod editors;
mod export;
mod ipc;
mod lsp;
mod panels;
mod project;
mod runner;
mod theme;

use std::sync::Arc;

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon-256.png");

fn load_app_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(APP_ICON_PNG).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn main() -> eframe::Result<()> {
    let launch_opts = app::LaunchOptions::from_args(std::env::args().skip(1));

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Divyr Studio")
        .with_app_id("divyr-studio")
        .with_decorations(false)
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([960.0, 600.0]);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Divyr Studio",
        options,
        Box::new(move |cc| Ok(Box::new(app::DivyrStudioApp::new_with_options(cc, launch_opts)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_embedded_app_icon_loads_256_rgba() {
        let icon = load_app_icon().expect("embedded icon-256.png must decode");
        assert_eq!(icon.width, 256);
        assert_eq!(icon.height, 256);
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);
    }
}
