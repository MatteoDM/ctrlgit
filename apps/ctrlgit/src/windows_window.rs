//! The window's position and icons on Windows, set while eframe still keeps it hidden (it shows
//! the window after its first frame): the window never jumps or changes icon on screen.
//!
//! - Size: fitted to the primary monitor's work area before the window exists (`fitted_size`):
//!   resizing it once created would paint its first frame at the old size (eframe paints it
//!   before winit passes on the resize).
//! - Position: Windows puts a new window at a cascading spot near the top left corner; it opens
//!   centered on the work area of the monitor Windows chose for it instead (`placement`). Only
//!   moved, unless it opened on another monitor too small for it.
//! - First launch: centered, then maximized while still hidden (`maximize_hidden`), so that
//!   restoring it down gives that centered window. Later launches: eframe has already put the
//!   window back where it was closed (the `persistence` feature), left as it is.
//! - Icons: eframe would scale `icon.png` (256 pixels) down to the title bar's and the taskbar's
//!   sizes; Windows loads instead the size it asks from the `.ico` that `build.rs` embeds, drawn
//!   for that size (the 16-32 pixels ones are `icon-small.svg`).

use crate::placement::{self, Frame, Rect};
use ctrlgit_ui::window_state::{Geometry, Xy};
use eframe::egui::Vec2;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY,
    MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    AdjustWindowRectExForDpi, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor,
    GetDpiForWindow, GetSystemMetricsForDpi, MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetWindowRect, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_DEFAULTCOLOR, LoadImageW,
    SM_CXICON, SM_CXSMICON, SW_HIDE, SW_MAXIMIZE, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOSIZE,
    SWP_NOZORDER, SendMessageW, SetWindowPos, ShowWindow, WM_SETICON, WS_OVERLAPPEDWINDOW,
};

/// The id `build.rs` gives the application icon (winresource's default, `1 ICON "icon.ico"`).
const APP_ICON_ID: usize = 1;

/// The window's client size in points: `preferred`, shrunk to fit the primary monitor's work area
/// with its title bar (Windows opens a new window there), never below `min_size`. Called before
/// the window exists; `preferred` if Windows refuses a measure.
///
/// A launch from a taskbar on another monitor may open the window there: fitted to the primary
/// one all the same, and shrunk again by `prepare` if that monitor is smaller. These calls need
/// Windows 10 1607 (as Rust's own minimum, Windows 10, in practice).
pub fn fitted_size(preferred: Vec2, min_size: Vec2) -> Vec2 {
    // SAFETY: plain Win32 queries with locals as out parameters. The thread is made per-monitor
    // DPI aware for them (winit makes the whole process so when it starts) and set back.
    unsafe {
        let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        if previous.is_null() {
            return preferred;
        }
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let (mut dpi, mut _dpi_y) = (0, 0);
        // winit's style for a window with decorations is WS_OVERLAPPEDWINDOW's, with no menu.
        let mut outer = RECT::default();
        let measured = GetMonitorInfoW(monitor, &mut info) != 0
            && GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut _dpi_y) == 0
            && AdjustWindowRectExForDpi(&mut outer, WS_OVERLAPPEDWINDOW, 0, 0, dpi) != 0;
        SetThreadDpiAwarenessContext(previous);
        if !measured || dpi == 0 {
            return preferred;
        }
        let frame = Frame {
            left: -outer.left,
            top: -outer.top,
            right: outer.right,
            bottom: outer.bottom,
        };
        let scale = dpi as f32 / 96.0;
        let asked = pixels(preferred, scale);
        let target = placement::centered(rect(info.rcWork), frame, asked, pixels(min_size, scale));
        let fitted = (
            target.width() - frame.left - frame.right,
            target.height() - frame.top - frame.bottom,
        );
        if fitted == asked {
            return preferred;
        }
        // Rounded down: winit's rounding back to pixels never makes it bigger than it fits.
        Vec2::new(
            (fitted.0 as f32 / scale).floor(),
            (fitted.1 as f32 / scale).floor(),
        )
        .max(min_size)
    }
}

fn pixels(points: Vec2, scale: f32) -> (i32, i32) {
    (
        (points.x * scale).round() as i32,
        (points.y * scale).round() as i32,
    )
}

fn rect(rect: RECT) -> Rect {
    Rect {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

/// Gives the new, still hidden window the `.exe`'s icons; unless eframe `restored` it where it was
/// closed, centers and maximizes it, and returns where it was centered (the window's normal
/// geometry, which `WindowState` saves while it stays maximized). `min_size` is the window's
/// minimum client size in points. Anything Windows refuses leaves the window as it was.
pub fn prepare(
    cc: &eframe::CreationContext<'_>,
    min_size: Vec2,
    restored: bool,
) -> Option<Geometry> {
    let Ok(handle) = cc.window_handle() else {
        return None;
    };
    let RawWindowHandle::Win32(handle) = handle.as_raw() else {
        return None;
    };
    let hwnd = handle.hwnd.get() as HWND;
    // SAFETY: `hwnd` is eframe's window, alive while the app is created; the calls only read it,
    // or set its icons and its rectangle.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 {
        return None;
    }
    set_icons(hwnd, dpi);
    if restored {
        return None;
    }
    let centered = center(hwnd, dpi, min_size)?;
    maximize_hidden(hwnd);
    Some(centered)
}

/// Maximizes the hidden window without showing it. `ShowWindow(SW_MAXIMIZE)` also shows it, so it
/// is hidden again at once, cloaked meanwhile so the compositor never draws it (as egui-winit
/// does for a window eframe restores maximized). Windows sends `WM_SIZE`: winit learns the window
/// is maximized and its size, and maximizes it again when eframe shows it after the first frame,
/// painted at that size.
fn maximize_hidden(hwnd: HWND) {
    let cloak = |cloaked: i32| {
        // SAFETY: our own window; DWMWA_CLOAK takes a BOOL, a local here.
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_CLOAK as u32,
                (&raw const cloaked).cast(),
                size_of::<i32>() as u32,
            )
        }
    };
    let cloaked = cloak(1) >= 0;
    // SAFETY: our own window, hidden before and after.
    unsafe {
        ShowWindow(hwnd, SW_MAXIMIZE);
        ShowWindow(hwnd, SW_HIDE);
    }
    if cloaked {
        cloak(0);
    }
}

fn set_icons(hwnd: HWND, dpi: u32) {
    for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
        // SAFETY: plain Win32 calls on our own module and window. The icons are not shared
        // (no LR_SHARED) and stay the window's for the whole process: never destroyed.
        unsafe {
            let size = GetSystemMetricsForDpi(metric, dpi);
            let icon = LoadImageW(
                GetModuleHandleW(std::ptr::null()),
                // MAKEINTRESOURCEW(APP_ICON_ID): a resource id in place of a name.
                std::ptr::without_provenance(APP_ICON_ID),
                IMAGE_ICON,
                size,
                size,
                LR_DEFAULTCOLOR,
            );
            if !icon.is_null() {
                SendMessageW(hwnd, WM_SETICON, kind as usize, icon as isize);
            }
        }
    }
}

/// Centers the window on its monitor's work area; returns where, as `WindowState` saves it.
fn center(hwnd: HWND, dpi: u32, min_size: Vec2) -> Option<Geometry> {
    let mut outer = RECT::default();
    let mut client = RECT::default();
    let mut origin = POINT::default();
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: the window is ours and alive; each out parameter is a local of the type asked.
    let measured = unsafe {
        GetWindowRect(hwnd, &mut outer) != 0
            && GetClientRect(hwnd, &mut client) != 0
            && ClientToScreen(hwnd, &mut origin) != 0
            && GetMonitorInfoW(
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            ) != 0
    };
    if !measured {
        return None;
    }
    // The frame as this window has it (its style, this DPI, this Windows version), not a guess.
    let frame = Frame {
        left: origin.x - outer.left,
        top: origin.y - outer.top,
        right: outer.right - (origin.x + client.right),
        bottom: outer.bottom - (origin.y + client.bottom),
    };
    let scale = dpi as f32 / 96.0;
    let min = pixels(min_size, scale);
    let target = placement::centered(
        rect(monitor.rcWork),
        frame,
        (client.right, client.bottom),
        min,
    );
    // Only moved when it fits (fitted_size): a resize here would paint the first frame at the old
    // size.
    let same_size =
        target.width() == outer.right - outer.left && target.height() == outer.bottom - outer.top;
    let flags = SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    let flags = if same_size { flags | SWP_NOSIZE } else { flags };
    // SAFETY: moves and sizes our own hidden window; nothing else is touched.
    unsafe {
        SetWindowPos(
            hwnd,
            std::ptr::null_mut(),
            target.left,
            target.top,
            target.width(),
            target.height(),
            flags,
        );
    }
    Some(Geometry {
        outer_position_pixels: Some(Xy {
            x: target.left as f32,
            y: target.top as f32,
        }),
        scale_factor: scale,
        inner_size_points: Xy {
            x: (target.width() - frame.left - frame.right) as f32 / scale,
            y: (target.height() - frame.top - frame.bottom) as f32 / scale,
        },
    })
}
