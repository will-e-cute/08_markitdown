#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod markdown_viewer;
mod progress_modal;
mod settings;

use app::MarkItDownApp;
use eframe::egui;
use settings::AppSettings;

fn main() -> eframe::Result<()> {
    let settings = AppSettings::load();
    let initial_size = settings.window_size;

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("markitdown-gui")
            .with_title("MarkItDown GUI - Convertisseur de documents")
            .with_inner_size(initial_size)
            .with_min_inner_size([700.0, 600.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };

    eframe::run_native(
        "MarkItDown GUI",
        options,
        Box::new(move |cc| Ok(Box::new(MarkItDownApp::new(cc, settings)))),
    )
}
