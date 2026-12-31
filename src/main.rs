#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use exceptional_folder_merger::app::MergerApp;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([760.0, 680.0])
            .with_min_inner_size([620.0, 560.0])
            .with_drag_and_drop(false),
        ..Default::default()
    };
    eframe::run_native(
        "Exceptional Folder Merger",
        options,
        Box::new(|cc| Ok(Box::new(MergerApp::new(cc)))),
    )
}
