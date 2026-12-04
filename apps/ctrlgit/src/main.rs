// Release builds are GUI applications on Windows: no console window next to the app.
// Debug builds keep the console so `[git]` traces and logs stay visible.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use ctrlgit_ui::CtrlGitApp;
use eframe::egui::{ViewportBuilder, vec2};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const HELP: &str = concat!(
    "ctrlgit ",
    env!("CARGO_PKG_VERSION"),
    "\n\nUsage: ctrlgit [REPOSITORY]\n\n",
    "Opens REPOSITORY, or the last opened repository when omitted (else the repository\n",
    "the current directory is in, else the first screen).\n\n",
    "Options:\n  -h, --help     Print this help\n  -V, --version  Print the version"
);

#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

#[cfg(any(windows, test))]
mod placement;
#[cfg(windows)]
mod windows_window;

/// The window's client size when it opens, and its smallest, in points.
const INITIAL_SIZE: egui::Vec2 = vec2(1280.0, 820.0);
const MIN_SIZE: egui::Vec2 = vec2(800.0, 500.0);

/// The icon eframe gives the window: the title bar's and the taskbar's on Linux, the Dock's
/// while CtrlGit runs on macOS (the `.icns`' geometry). On Windows an empty one, which eframe and
/// winit skip: `windows_window` sets the `.exe`'s icons, at the sizes Windows asks.
fn app_icon() -> egui::IconData {
    #[cfg(target_os = "macos")]
    let png: &[u8] = include_bytes!("../assets/icon-macos.png");
    #[cfg(not(any(windows, target_os = "macos")))]
    let png: &[u8] = include_bytes!("../assets/icon.png");
    #[cfg(windows)]
    let png: &[u8] = &[];
    eframe::icon_data::from_png_bytes(png).unwrap_or_default()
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
    // A `GIT_DIR` or `GIT_WORK_TREE` inherited from whatever started the app would send every git
    // it starts to that repository, not the one shown (ctrlgit_core::launch_env). After the modes
    // above: git starts those, and they run nothing of a repository's.
    ctrlgit_core::launch_env::forget_the_repository_of_the_environment();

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

    // On Windows shrunk to fit the screen before the window exists (windows_window).
    #[cfg(windows)]
    let initial_size = windows_window::fitted_size(INITIAL_SIZE, MIN_SIZE);
    #[cfg(not(windows))]
    let initial_size = INITIAL_SIZE;
    let viewport = ViewportBuilder::default()
        .with_title("CtrlGit")
        // Matches ctrlgit.desktop, so Wayland/X11 docks show the installed icon for the window.
        .with_app_id("ctrlgit")
        .with_inner_size(initial_size)
        .with_min_inner_size(MIN_SIZE)
        .with_icon(app_icon());
    // The first time, maximized: a git client wants the whole screen. Afterwards the window as it
    // was closed, which eframe restores over this. On Windows `windows_window::prepare` maximizes
    // it once centered, so that restoring it down gives a centered window; on X11 the app asks
    // again once it is shown (`WindowState::maximize_once_shown`).
    #[cfg(not(windows))]
    let viewport = viewport.with_maximized(true);

    let mut native_options = eframe::NativeOptions {
        viewport,
        // Where the window was, its size and whether it was maximized: restored by eframe from
        // this file, written by the app (`ctrlgit_ui::window_state`) on exit and every 30 seconds
        // when it changed. eframe's own save of it saves the size at the wrong zoom.
        persistence_path: Some(window_state_path()),
        persist_window: false,
        ..Default::default()
    };
    // Whether eframe restored the window from that file, for `windows_window::prepare`.
    let restored = Arc::new(AtomicBool::new(false));
    native_options.window_builder = Some(Box::new({
        let restored = Arc::clone(&restored);
        move |builder| {
            restored.store(was_restored(&builder), Ordering::Relaxed);
            builder
        }
    }));
    // egui asks the GPU for textures up to 8192 pixels a side, whatever it can do: a window
    // taller or wider than that (a 4K screen at 2x spanning two monitors, a script that sizes
    // it) made `Surface::configure` panic. The surface may be as large as the GPU allows.
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) =
        &mut native_options.wgpu_options.wgpu_setup
    {
        #[cfg(windows)]
        {
            setup.instance_descriptor.backends =
                windows_backends(eframe::wgpu::Backends::from_env());
        }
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
        Box::new(move |cc| {
            let restored = restored.load(Ordering::Relaxed);
            // Before the first frame, while the window is still hidden.
            #[cfg(windows)]
            let centered = windows_window::prepare(cc, MIN_SIZE, restored);
            let mut app = CtrlGitApp::new(cc, repo_arg);
            let window = app.window_state();
            window.new_window(initial_size);
            #[cfg(windows)]
            if let Some(normal) = centered {
                window.seed(normal);
            }
            #[cfg(target_os = "linux")]
            if !restored {
                window.maximize_once_shown();
            }
            #[cfg(not(any(windows, target_os = "linux")))]
            let _ = restored;
            Ok(Box::new(app))
        }),
    )
}

/// The file eframe keeps the window's state in: next to `config.json`, so `CTRLGIT_CONFIG_DIR`
/// moves it too (a run on a scratch folder never moves the real window).
fn window_state_path() -> PathBuf {
    ctrlgit_core::config::get_config_path().with_file_name("window.ron")
}

/// Whether eframe made `builder` from the state it saved (`window_state_path`): it sets the
/// fullscreen flag only then (`WindowSettings::initialize_viewport_builder`), never ours.
fn was_restored(builder: &ViewportBuilder) -> bool {
    builder.fullscreen.is_some()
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

/// The graphics APIs wgpu may draw with on Windows: the ones `WGPU_BACKEND` names, else DirectX 12
/// with OpenGL as the fallback, never Vulkan. Left to choose, wgpu took Vulkan, and Intel's Vulkan
/// driver (seen with UHD 630, driver 31.0.101.2141) crashed the app before its window appeared.
/// Leaving Vulkan out keeps that driver from even being loaded. DirectX 12 runs on nearly every
/// GPU; OpenGL draws where it has no DirectX 12 driver, or where wgpu refuses it (Intel Haswell),
/// since a GPU's OpenGL adapter ranks above DirectX 12's software one. A `WGPU_BACKEND` that names
/// nothing wgpu knows (`dx11`) is ignored rather than leaving the app without a GPU.
#[cfg(windows)]
fn windows_backends(from_env: Option<eframe::wgpu::Backends>) -> eframe::wgpu::Backends {
    from_env
        .filter(|backends| !backends.is_empty())
        .unwrap_or(eframe::wgpu::Backends::DX12 | eframe::wgpu::Backends::GL)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn windows_draws_with_directx_12_unless_told_otherwise() {
        use eframe::wgpu::Backends;
        assert_eq!(
            windows_backends(None),
            Backends::DX12 | Backends::GL,
            "DirectX 12, OpenGL where it has no driver, never Intel's crashing Vulkan"
        );
        assert_eq!(
            windows_backends(Some(Backends::VULKAN)),
            Backends::VULKAN,
            "WGPU_BACKEND still decides"
        );
        assert_eq!(
            windows_backends(Some(Backends::from_comma_list("dx11"))),
            Backends::DX12 | Backends::GL,
            "a name wgpu does not know is ignored"
        );
    }

    /// A window eframe restores is told apart from a new one, maximized or not.
    #[test]
    fn a_restored_window_is_told_apart_from_a_new_one() {
        let ours = ViewportBuilder::default()
            .with_inner_size(INITIAL_SIZE)
            .with_maximized(true);
        assert!(!was_restored(&ours));
        for maximized in [false, true] {
            let saved: egui_winit::WindowSettings = ron::from_str(&format!(
                "(normal_geometry:(outer_position_pixels:Some((x:3600.0,y:400.0)),{}{maximized})",
                "scale_factor:1.0,inner_size_points:(x:1084.0,y:861.0)),fullscreen:false,maximized:"
            ))
            .expect("eframe's format");
            assert!(was_restored(
                &saved.initialize_viewport_builder(1.0, ours.clone())
            ));
        }
    }

    #[test]
    fn the_window_state_is_kept_next_to_the_config() {
        let path = window_state_path();
        assert_eq!(path.file_name(), Some(std::ffi::OsStr::new("window.ron")));
        assert_eq!(
            path.parent(),
            ctrlgit_core::config::get_config_path().parent(),
            "CTRLGIT_CONFIG_DIR must move it with config.json"
        );
    }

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
        let icon = app_icon();
        if cfg!(windows) {
            assert!(
                icon.is_empty(),
                "eframe must not set its own icon on Windows"
            );
            return;
        }
        assert!(icon.width > 0);
        assert!(icon.height > 0);
        assert!(!icon.rgba.is_empty());
    }

    #[test]
    fn both_window_icons_decode() {
        for png in [
            &include_bytes!("../assets/icon.png")[..],
            &include_bytes!("../assets/icon-macos.png")[..],
        ] {
            let icon = eframe::icon_data::from_png_bytes(png).expect("a valid PNG");
            assert_eq!((icon.width, icon.height), (256, 256));
        }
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
