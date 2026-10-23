// Release builds are GUI applications on Windows: no console window next to the app.
// Debug builds keep the console so `[git]` traces and logs stay visible.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use eframe::egui::{ViewportBuilder, vec2};
use ctrlgit_ui::CtrlGitApp;
use std::path::PathBuf;

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn load_app_icon() -> Option<egui::IconData> {
    let png_bytes = include_bytes!("../assets/icon.png");
    eframe::icon_data::from_png_bytes(png_bytes).ok()
}

fn main() -> eframe::Result {
    std::panic::set_hook(Box::new(|info| {
        let backtrace = std::backtrace::Backtrace::capture();
        let msg = format!("PANIC: {}\nBacktrace:\n{:?}", info, backtrace);
        eprintln!("{}", msg);
        let _ = std::fs::write(std::env::temp_dir().join("ctrlgit_crash.log"), msg);
    }));

    env_logger::init();

    let repo_arg = std::env::args().nth(1).map(PathBuf::from);

    let mut viewport = ViewportBuilder::default()
        .with_title("CtrlGit")
        // Matches ctrlgit.desktop, so Wayland/X11 docks show the installed icon for the window.
        .with_app_id("ctrlgit")
        .with_inner_size(vec2(1280.0, 820.0))
        .with_min_inner_size(vec2(800.0, 500.0));

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "CtrlGit",
        native_options,
        Box::new(move |cc| Ok(Box::new(CtrlGitApp::new(cc, repo_arg)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_application_icon_decodes() {
        let icon = load_app_icon().expect("embedded application icon is valid");
        assert!(icon.width > 0);
        assert!(icon.height > 0);
        assert!(!icon.rgba.is_empty());
    }
}
