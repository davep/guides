//! Binary entry point for `guides` — cross-platform GUI Norton Guide reader.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

use egui::ViewportBuilder;
use guides::app::GuidesApp;
use guides::icon::{APP_ID, viewport_icon};

fn main() -> eframe::Result {
    #[cfg(target_os = "macos")]
    {
        guides::ui::macos_menu::disable_automatic_window_tabbing();
        guides::ui::macos_open_files::install_open_file_handler();
    }

    let initial_files: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .filter(|arg| {
            !cfg!(target_os = "macos") || !arg.to_str().is_some_and(|s| s.starts_with("-psn_"))
        })
        .map(PathBuf::from)
        .collect();

    let native_options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_app_id(APP_ID)
            .with_title("Guides")
            .with_icon(viewport_icon())
            .with_inner_size([1180.0, 780.0])
            .with_min_inner_size([640.0, 440.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "Guides",
        native_options,
        Box::new(move |cc| Ok(Box::new(GuidesApp::new(cc, initial_files)))),
    )
}
