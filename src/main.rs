//! Binary entry point for `guides` — cross-platform GUI Norton Guide reader.

use std::path::PathBuf;

use egui::ViewportBuilder;
use guides::app::GuidesApp;

fn main() -> eframe::Result {
    let initial_files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();

    let native_options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id("org.davep.guides")
            .with_title("guides — Norton Guide Reader")
            .with_inner_size([1180.0, 780.0])
            .with_min_inner_size([640.0, 440.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "guides",
        native_options,
        Box::new(move |cc| Ok(Box::new(GuidesApp::new(cc, initial_files)))),
    )
}
