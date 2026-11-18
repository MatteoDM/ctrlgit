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
    // Started by `git difftool` to start a `.cmd` or `.bat` diff tool with arguments quoted for
    // cmd.exe (ctrlgit_core::difftool). Checked before the askpass client: that git has the
    // askpass variables, emptied.
    if let Some(code) = ctrlgit_core::difftool::run_as_tool_launcher() {
        std::process::exit(code);
    }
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

    // `args_os`: a folder whose name is not Unicode (*Open With* on Linux) is a folder, not a
    // panic of `args`.
    let first = std::env::args_os().nth(1);
    let repo_arg = match first.as_ref().and_then(|arg| arg.to_str()) {
        Some("--version" | "-V") => {
            let _ = writeln!(std::io::stdout(), "ctrlgit {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        Some("--help" | "-h") => {
            let _ = writeln!(std::io::stdout(), "{HELP}");
            return Ok(());
        }
        _ => first.map(folder_argument),
    };

    env_logger::init();

    // The tokens and keys of Settings live in the system's keychain (ctrlgit_core::secrets),
    // read while the window opens. Only here: tests never reach the real keychain.
    ctrlgit_core::secrets::use_keychain(Box::new(ctrlgit_core::credential_cache::SystemKeychain));
    // Discarded files go to the system's Recycle Bin / Trash. Only here: tests get a folder of
    // their own (ctrlgit_core::trash).
    ctrlgit_core::trash::use_system_trash();

    let mut viewport = ViewportBuilder::default()
        .with_title("CtrlGit")
        // Matches ctrlgit.desktop, so Wayland/X11 docks show the installed icon for the window.
        .with_app_id("ctrlgit")
        .with_inner_size(vec2(1280.0, 820.0))
        .with_min_inner_size(vec2(800.0, 500.0));

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let mut native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    // egui asks the GPU for textures up to 8192 pixels a side, whatever it can do: a window
    // taller or wider than that (a 4K screen at 2x spanning two monitors, a script that sizes
    // it) made `Surface::configure` panic. The surface may be as large as the GPU allows.
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) =
        &mut native_options.wgpu_options.wgpu_setup
    {
        setup.device_descriptor = std::sync::Arc::new(|adapter| {
            let base = if adapter.get_info().backend == eframe::wgpu::Backend::Gl {
                eframe::wgpu::Limits::downlevel_webgl2_defaults()
            } else {
                eframe::wgpu::Limits::default()
            };
            eframe::wgpu::DeviceDescriptor {
                label: Some("ctrlgit wgpu device"),
                required_limits: surface_limits(base, &adapter.limits()),
                ..Default::default()
            }
        });
    }

    eframe::run_native(
        "CtrlGit",
        native_options,
        Box::new(move |cc| Ok(Box::new(CtrlGitApp::new(cc, repo_arg)))),
    )
}

/// The limits asked of the GPU: egui's, with textures as large as the adapter allows (at
/// least the 8192 egui asks, which every desktop GPU has), so the window's surface fits a
/// window of any size the GPU can draw.
fn surface_limits(
    base: eframe::wgpu::Limits,
    adapter: &eframe::wgpu::Limits,
) -> eframe::wgpu::Limits {
    eframe::wgpu::Limits {
        max_texture_dimension_2d: adapter.max_texture_dimension_2d.max(8192),
        ..base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_surface_may_be_as_large_as_the_gpu_draws() {
        let adapter = eframe::wgpu::Limits {
            max_texture_dimension_2d: 16384,
            ..Default::default()
        };
        let limits = surface_limits(eframe::wgpu::Limits::default(), &adapter);
        assert_eq!(limits.max_texture_dimension_2d, 16384);
        let small = eframe::wgpu::Limits {
            max_texture_dimension_2d: 4096,
            ..Default::default()
        };
        assert_eq!(
            surface_limits(eframe::wgpu::Limits::default(), &small).max_texture_dimension_2d,
            8192,
            "never less than egui asked"
        );
    }

    #[test]
    fn embedded_application_icon_decodes() {
        let icon = load_app_icon().expect("embedded application icon is valid");
        assert!(icon.width > 0);
        assert!(icon.height > 0);
        assert!(!icon.rgba.is_empty());
    }
}

/// The folder given on the command line. On Windows a quoted folder that ends with `\`
/// (Explorer's *Open in CtrlGit* on a drive's root gives `"D:\"`) reaches the program as
/// `D:"`: the C runtime's rules read `\"` as a quote. A Windows path has no `"`, so a last `"`
/// was that `\`.
fn folder_argument(arg: std::ffi::OsString) -> PathBuf {
    #[cfg(windows)]
    if let Some(text) = arg.to_str()
        && let Some(folder) = text.strip_suffix('"')
    {
        return PathBuf::from(format!("{folder}\\"));
    }
    PathBuf::from(arg)
}

#[cfg(test)]
mod folder_argument_tests {
    use super::*;

    /// A folder whose name is not Unicode is taken as it is (review 2026-11-16, B7).
    #[cfg(unix)]
    #[test]
    fn a_folder_name_that_is_not_unicode_is_a_folder() {
        use std::os::unix::ffi::OsStringExt;
        let name = std::ffi::OsString::from_vec(b"/tmp/caf\xe9".to_vec());
        assert_eq!(folder_argument(name.clone()), PathBuf::from(name));
    }

    #[test]
    fn a_plain_folder_is_kept() {
        assert_eq!(
            folder_argument("some/folder".into()),
            PathBuf::from("some/folder")
        );
    }
}
