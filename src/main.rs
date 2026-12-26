// No console window behind the app in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use quicklingo::app::{QuickLingo, SIZE};
use quicklingo::store::Store;
use quicklingo::{screen, system, theme, tools};

fn main() -> eframe::Result {
    screen::use_real_dots();
    // A second start only opens the window of the first one.
    if system::open_running() {
        return Ok(());
    }
    let store = Store::default_folder().map(Store::new);
    let folder = tools::default_folder().unwrap_or_default();
    let kits = move |model| tools::kit(folder.clone(), model);
    let mut app = match QuickLingo::new(store, kits, true) {
        Ok(app) => app,
        Err(error) => {
            system::complain(&error);
            return Ok(());
        }
    };
    let is_hidden = std::env::args().any(|argument| argument == system::HIDDEN);
    if is_hidden && !app.wait() {
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("QuickLingo")
            .with_inner_size(SIZE)
            .with_resizable(false)
            .with_maximize_button(false)
            .with_icon(theme::icon(64)),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "QuickLingo",
        options,
        Box::new(|cc| {
            app.attach(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}
