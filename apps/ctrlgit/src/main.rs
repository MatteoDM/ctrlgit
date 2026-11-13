// Release builds are GUI applications on Windows: no console window next to the app.
// Debug builds keep the console so `[git]` traces and logs stay visible.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use ctrlgit_ui::CtrlGitApp;
use eframe::egui::{ViewportBuilder, vec2};
use std::io::Write;
use std::path::PathBuf;

const HELP: &str = concat!(
    "ctrlgit ",
    env!("CARGO_PKG_VERSION"),
    "\n\nUsage: ctrlgit [REPOSITORY]\n\n",
    "Opens REPOSITORY, or the last opened repository when omitted.\n\n",
    "Options:\n  -h, --help     Print this help\n  -V, --version  Print the version"
);

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn load_app_icon() -> Option<egui::IconData> {
    let png_bytes = include_bytes!("../assets/icon.png");
    eframe::icon_data::from_png_bytes(png_bytes).ok()
}

fn main() -> eframe::Result {
    // Started by git as its credential helper (ctrlgit_core::askpass): read or store the
    // credentials of the CtrlGit window that started git. Checked first: that git also has the
    // askpass socket.
    if let Some(code) = ctrlgit_core::askpass::run_as_credential_helper() {
        std::process::exit(code);
    }
    // Started by git or ssh to ask the user something (ctrlgit_core::askpass): pass the question
    // to the CtrlGit window that started git, print the answer, and open no window.
    if let Some(code) = ctrlgit_core::askpass::run_as_askpass() {
        std::process::exit(code);
    }
    // Opened from the Dock or the Finder, the app has the system's minimum PATH and no LANG:
    // completed before any thread starts (ctrlgit_core::launch_env).
    #[cfg(target_os = "macos")]
    ctrlgit_core::launch_env::complete_for_an_app_opened_from_the_dock();
    // Git for Windows' home may be a network share, not the profile: CtrlGit reads the same one
    // (ctrlgit_core::launch_env::git_home_to_set).
    #[cfg(windows)]
    ctrlgit_core::launch_env::use_git_s_home_folder();

    std::panic::set_hook(Box::new(|info| {
        let backtrace = std::backtrace::Backtrace::capture();
        let msg = format!("PANIC: {}\nBacktrace:\n{:?}", info, backtrace);
        // Crash log first, and never eprintln!: a failed write inside the hook panics again
        // and Rust aborts the process (SIGABRT) before anything is recorded.
        let _ = std::fs::write(std::env::temp_dir().join("ctrlgit_crash.log"), &msg);
        let _ = writeln!(std::io::stderr(), "{}", msg);
    }));

    let repo_arg = match std::env::args().nth(1).as_deref() {
        Some("--version" | "-V") => {
            let _ = writeln!(std::io::stdout(), "ctrlgit {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--help" | "-h") => {
            let _ = writeln!(std::io::stdout(), "{HELP}");
            return Ok(());
        }
        other => other.map(PathBuf::from),
    };

    env_logger::init();

    // The tokens and keys of Settings live in the system's keychain (ctrlgit_core::secrets),
    // read while the window opens. Only here: tests never reach the real keychain.
    ctrlgit_core::secrets::use_keychain(Box::new(ctrlgit_core::credential_cache::SystemKeychain));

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
