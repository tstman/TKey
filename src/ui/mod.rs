//! egui user interface (implemented in `app`).

pub mod app;
pub mod help;
pub mod icons;
pub mod keyboard_view;
pub mod osd;
pub mod tabs;
pub mod theme;
pub mod tray;
pub mod widgets;

pub fn run(dry_run: bool, minimized: bool) -> i32 {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 860.0])
            .with_min_inner_size([1080.0, 700.0])
            .with_visible(!minimized)
            .with_title("TKey — Havit Gamenote KB900L Saf Donanım Kontrol"),
        ..Default::default()
    };
    match eframe::run_native(
        "TKey",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, dry_run, minimized)))),
    ) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("could not start the graphical window: {e}");
            1
        }
    }
}
