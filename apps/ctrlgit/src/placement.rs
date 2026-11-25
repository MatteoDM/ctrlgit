//! Where the window opens on Windows: centered on its monitor's work area (the screen without the
//! taskbar), as big as asked if it fits. Windows itself puts a new window at a cascading spot near
//! the top left corner, so the window and the startup animation in it opened off center. macOS
//! (winit centers the window) and Linux (the window manager places it) need nothing.
//!
//! Plain arithmetic on physical pixels, tested on every platform; `windows_window.rs` measures
//! the monitor and the window's frame and moves the window.

/// A rectangle in physical pixels, its right and bottom edges excluded, as Win32's `RECT`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

/// How far the window's outer rectangle reaches past its client area on each side, in pixels.
/// On Windows 10 and 11 the left, right and bottom ones are invisible resize borders; the top one
/// is the title bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// The outer rectangle of a window centered on `work`: its client area `client` (width, height)
/// shrunk to fit `work` with its title bar, never below `min`. What is centered is what the user
/// sees, the title bar and the client area; the invisible borders hang outside. A window bigger
/// than `work` (its minimum size on a tiny screen) keeps its title bar on screen.
pub fn centered(work: Rect, frame: Frame, client: (i32, i32), min: (i32, i32)) -> Rect {
    let width = client.0.min(work.width()).max(min.0);
    let height = client.1.min(work.height() - frame.top).max(min.1);
    let left = (work.left + (work.width() - width) / 2).max(work.left);
    let top = (work.top + (work.height() - frame.top - height) / 2).max(work.top);
    Rect {
        left: left - frame.left,
        top,
        right: left + width + frame.right,
        bottom: top + frame.top + height + frame.bottom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows 11 at 100%: a 31 pixels title bar, 8 pixels invisible borders.
    const FRAME: Frame = Frame {
        left: 8,
        top: 31,
        right: 8,
        bottom: 8,
    };

    fn rect(left: i32, top: i32, width: i32, height: i32) -> Rect {
        Rect {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }

    /// The visible window (title bar and client area) and its margins to the work area:
    /// (left, right, top, bottom).
    fn margins(work: Rect, outer: Rect) -> (i32, i32, i32, i32) {
        let visible = Rect {
            left: outer.left + FRAME.left,
            top: outer.top,
            right: outer.right - FRAME.right,
            bottom: outer.bottom - FRAME.bottom,
        };
        (
            visible.left - work.left,
            work.right - visible.right,
            visible.top - work.top,
            work.bottom - visible.bottom,
        )
    }

    #[test]
    fn a_window_that_fits_is_centered_on_the_work_area_with_its_size() {
        // 1920 x 1080 with a 48 pixels taskbar at the bottom.
        let work = rect(0, 0, 1920, 1032);
        let outer = centered(work, FRAME, (1280, 820), (800, 500));
        assert_eq!(outer.width() - FRAME.left - FRAME.right, 1280);
        assert_eq!(outer.height() - FRAME.top - FRAME.bottom, 820);
        let (left, right, top, bottom) = margins(work, outer);
        assert_eq!(left, right);
        assert!((top - bottom).abs() <= 1, "{top} {bottom}");
    }

    #[test]
    fn the_window_is_centered_on_its_own_monitor() {
        // A second monitor left of the primary one, its taskbar on top.
        let work = rect(-2560, 40, 2560, 1400);
        let outer = centered(work, FRAME, (1280, 820), (800, 500));
        let (left, right, top, bottom) = margins(work, outer);
        assert_eq!(left, right);
        assert!((top - bottom).abs() <= 1, "{top} {bottom}");
        assert!(left > 0 && top > 0);
    }

    #[test]
    fn a_window_too_big_for_the_screen_shrinks_to_fit_it() {
        // 1366 x 768 at 100%, a 48 pixels taskbar: 1280 x 820 does not fit its height.
        let work = rect(0, 0, 1366, 720);
        let outer = centered(work, FRAME, (1600, 1025), (800, 500));
        let (left, right, top, bottom) = margins(work, outer);
        assert_eq!((left, right, top, bottom), (0, 0, 0, 0));
    }

    #[test]
    fn a_screen_smaller_than_the_minimum_keeps_the_title_bar_on_it() {
        let work = rect(100, 50, 700, 400);
        let outer = centered(work, FRAME, (1280, 820), (800, 500));
        assert_eq!(outer.width() - FRAME.left - FRAME.right, 800);
        assert_eq!(outer.height() - FRAME.top - FRAME.bottom, 500);
        assert_eq!(outer.left + FRAME.left, 100);
        assert_eq!(outer.top, 50);
    }
}
