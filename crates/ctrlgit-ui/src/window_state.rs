//! The window's state between launches: its normal size and position, maximized, fullscreen, in
//! `window.ron` beside `config.json` (the executable's `persistence` feature).
//!
//! eframe restores the window from that file, but CtrlGit writes it, not eframe
//! (`persist_window` is off), because eframe's own save gets two things wrong:
//!
//! - The zoom. eframe saves the size in points at egui's zoom (110% at CtrlGit's default) but
//!   restores it before the app sets that zoom, at 100%. Saved here at 100%.
//! - The normal geometry of a maximized window: eframe keeps the one it saw when the window was
//!   created (before `windows_window` centers it, at 100%) or last saved unmaximized, and saves a
//!   window closed while minimized at (-32000, -32000), 0 x 0. Kept here: the one restored, the
//!   centered one of a first launch, then the last one seen unmaximized; a minimized window
//!   changes nothing.
//!
//! What is written changes only when the window does: the file is written again only then
//! (eframe's storage writes only what changed). No call to the system: everything comes from
//! egui's `ViewportInfo`, which egui-winit fills every frame anyway.
//!
//! macOS: egui reads whether the window is maximized (zoomed) only when it is created, so the
//! window's frame is saved as it is, zoomed or not, and it reopens with that frame.

use serde::{Deserialize, Serialize};

/// The key eframe restores the window from (`epi_integration::STORAGE_WINDOW_KEY`).
pub const KEY: &str = "window";

/// egui-winit's `WindowSettings`, as eframe reads it with ron: the same fields, the same names.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub normal_geometry: Geometry,
    pub fullscreen: bool,
    pub maximized: bool,
}

/// egui-winit's `WindowGeometry`: the outer position in physical pixels, the scale factor it was
/// saved at, and the client size in points at a 100% zoom (the zoom eframe restores it at).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    pub outer_position_pixels: Option<Xy>,
    pub scale_factor: f32,
    pub inner_size_points: Xy,
}

/// `egui::Pos2` and `egui::Vec2` as serde writes them.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Xy {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Default)]
pub struct WindowState {
    /// The window's geometry when neither maximized nor fullscreen.
    normal: Option<Geometry>,
    /// Maximized and fullscreen, as last seen while not minimized.
    shown: Option<(bool, bool)>,
    /// The outer corner of the maximized or fullscreen window last seen, in pixels: moved to
    /// another monitor (Win+Shift+Arrow), its normal geometry goes along.
    full_corner: Option<Xy>,
    /// egui's zoom and the scale factor on the last frame.
    zoom: Option<f32>,
    scale_factor: Option<f32>,
    /// The client size in points of a new window, which one maximized from the start and never
    /// seen otherwise restores to.
    new_window_size: Option<egui::Vec2>,
    /// Frames left before asking to maximize the window, once it is shown (`maximize_once_shown`).
    maximize_in: Option<u8>,
}

/// What one frame says of the window.
struct Seen {
    maximized: bool,
    fullscreen: bool,
    native: Option<f32>,
    corner: Option<egui::Pos2>,
    size: egui::Vec2,
}

impl WindowState {
    /// What eframe restored the window from, if it did.
    pub fn restored(storage: Option<&dyn eframe::Storage>) -> Option<Saved> {
        storage?
            .get_string(KEY)
            .and_then(|value| ron::from_str(&value).ok())
    }

    /// Its normal geometry, before the window has been seen unmaximized: the one restored, or the
    /// one `windows_window` centers it at on a first launch.
    pub fn seed(&mut self, normal: Geometry) {
        self.normal = Some(normal);
    }

    /// The client size in points the window was created with.
    pub fn new_window(&mut self, size: egui::Vec2) {
        self.new_window_size = Some(size);
    }

    /// Asks to maximize the window on the frame after the first, once eframe has shown it: X11
    /// window managers ignore a hidden window's request, the one a new window is created with.
    /// Already maximized (Wayland), nothing changes.
    pub fn maximize_once_shown(&mut self) {
        self.maximize_in = Some(1);
    }

    /// Notes what the frame's input says of the window. Every frame: a few fields read.
    pub fn track(&mut self, ctx: &egui::Context) {
        if let Some(frames) = self.maximize_in {
            self.maximize_in = frames.checked_sub(1);
            if frames == 0 {
                ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
            }
        }
        let zoom = ctx.zoom_factor();
        // The frame the zoom changes on measured the window at the old one. The first frame, with
        // no zoom seen before it, is passed over too.
        let steady = self.zoom == Some(zoom);
        self.zoom = Some(zoom);
        let seen = ctx.input(|i| {
            let info = i.viewport();
            // Minimized (egui-winit gives no rectangle then): nothing to learn.
            if info.minimized == Some(true) {
                return None;
            }
            Some(Seen {
                maximized: !cfg!(target_os = "macos") && info.maximized == Some(true),
                fullscreen: info.fullscreen == Some(true),
                native: info.native_pixels_per_point,
                corner: info.outer_rect.map(|rect| rect.min),
                size: info.inner_rect?.size(),
            })
        });
        let Some(seen) = seen else {
            return;
        };
        self.shown = Some((seen.maximized, seen.fullscreen));
        let Some(native) = seen.native.filter(|_| steady) else {
            return;
        };
        self.scale_factor = Some(native);
        let Some(now) = geometry(native, zoom, seen.corner, seen.size) else {
            return;
        };
        if seen.maximized || seen.fullscreen {
            if let (Some(before), Some(after)) = (self.full_corner, now.outer_position_pixels)
                && let Some(normal) = self
                    .normal
                    .as_mut()
                    .and_then(|normal| normal.outer_position_pixels.as_mut())
            {
                normal.x += after.x - before.x;
                normal.y += after.y - before.y;
            }
            self.full_corner = now.outer_position_pixels;
        } else {
            self.full_corner = None;
            self.normal = Some(now);
        }
    }

    /// What to save, once the window has been seen.
    pub fn saved(&self) -> Option<Saved> {
        let (maximized, fullscreen) = self.shown?;
        let new_window = || {
            let size = self.new_window_size?;
            Some(Geometry {
                outer_position_pixels: None,
                scale_factor: self.scale_factor.unwrap_or(1.0),
                inner_size_points: Xy {
                    x: size.x,
                    y: size.y,
                },
            })
        };
        Some(Saved {
            normal_geometry: self.normal.or_else(new_window)?,
            fullscreen,
            maximized,
        })
    }

    /// Writes the window's state in `storage`, where eframe restores it from; eframe's storage
    /// writes its file only when this changed. Not seen yet, what is there stays.
    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        if let Some(value) = self
            .saved()
            .and_then(|saved| ron::ser::to_string(&saved).ok())
        {
            storage.set_string(KEY, value);
        }
    }
}

/// The geometry of a window drawn at `native` pixels per point and egui's `zoom`, from its outer
/// corner and its client size in egui's points.
fn geometry(
    native: f32,
    zoom: f32,
    outer_min: Option<egui::Pos2>,
    inner_size: egui::Vec2,
) -> Option<Geometry> {
    if native <= 0.0 || zoom <= 0.0 || inner_size.x < 1.0 || inner_size.y < 1.0 {
        return None;
    }
    let pixels_per_point = native * zoom;
    Some(Geometry {
        outer_position_pixels: outer_min.map(|min| Xy {
            x: (min.x * pixels_per_point).round(),
            y: (min.y * pixels_per_point).round(),
        }),
        scale_factor: native,
        // Whole pixels, so the same window always gives the same value (and no write).
        inner_size_points: Xy {
            x: (inner_size.x * pixels_per_point).round() / native,
            y: (inner_size.y * pixels_per_point).round() / native,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::Storage as _;
    use std::collections::HashMap;

    /// eframe's file storage: a value set equal to the one there changes nothing.
    #[derive(Default)]
    struct Memory {
        values: HashMap<String, String>,
        changes: usize,
    }

    impl eframe::Storage for Memory {
        fn get_string(&self, key: &str) -> Option<String> {
            self.values.get(key).cloned()
        }
        fn set_string(&mut self, key: &str, value: String) {
            if self.values.get(key) != Some(&value) {
                self.values.insert(key.to_owned(), value);
                self.changes += 1;
            }
        }
        fn remove_string(&mut self, key: &str) {
            self.values.remove(key);
        }
        fn flush(&mut self) {}
    }

    /// One frame with `info`, egui at `zoom`.
    fn frame(state: &mut WindowState, ctx: &egui::Context, zoom: f32, info: egui::ViewportInfo) {
        let mut input = egui::RawInput::default();
        input.viewports.insert(egui::ViewportId::ROOT, info);
        ctx.set_zoom_factor(zoom);
        let mut output = ctx.run_ui(input, |ui| state.track(ui.ctx()));
        // A frame's textures are a painter's to take: epaint asserts they were.
        output.textures_delta.clear();
    }

    /// A window at 100% scale measured at egui's `zoom`: its client 1084 x 861 pixels at
    /// (3608, 431), or maximized on a 3440 x 1392 work area.
    fn window(zoom: f32, maximized: bool, minimized: bool) -> egui::ViewportInfo {
        let (corner, size) = if maximized {
            (egui::pos2(-8.0, -8.0), egui::vec2(3440.0, 1392.0))
        } else {
            (egui::pos2(3600.0, 400.0), egui::vec2(1084.0, 861.0))
        };
        let outer = egui::Rect::from_min_size(corner / zoom, size / zoom);
        let inner = egui::Rect::from_min_size((corner + egui::vec2(8.0, 31.0)) / zoom, size / zoom);
        egui::ViewportInfo {
            native_pixels_per_point: Some(1.0),
            maximized: Some(maximized),
            minimized: Some(minimized),
            fullscreen: Some(false),
            outer_rect: (!minimized).then_some(outer),
            inner_rect: (!minimized).then_some(inner),
            ..Default::default()
        }
    }

    fn read(storage: &Memory) -> Saved {
        WindowState::restored(Some(storage)).expect("saved")
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    #[test]
    fn a_window_is_saved_in_pixels_and_points_at_100_percent() {
        let ctx = egui::Context::default();
        let mut state = WindowState::default();
        for _ in 0..2 {
            frame(&mut state, &ctx, 1.1, window(1.1, false, false));
        }
        let mut storage = Memory::default();
        state.save(&mut storage);
        let saved = read(&storage);
        assert!(!saved.maximized && !saved.fullscreen);
        let geometry = saved.normal_geometry;
        assert_eq!(
            geometry.outer_position_pixels,
            Some(Xy {
                x: 3600.0,
                y: 400.0
            })
        );
        assert!(close(geometry.inner_size_points.x, 1084.0));
        assert!(close(geometry.inner_size_points.y, 861.0));
    }

    /// An idle window writes nothing: eframe saves every 30 seconds, the file would be written
    /// each time (and scanned by an antivirus).
    #[test]
    fn an_unchanged_window_is_not_written_again() {
        let ctx = egui::Context::default();
        let mut state = WindowState::default();
        let mut storage = Memory::default();
        for _ in 0..5 {
            frame(&mut state, &ctx, 1.1, window(1.1, false, false));
            state.save(&mut storage);
        }
        assert_eq!(storage.changes, 1);
    }

    /// The frame a zoom changes on measured the window at the old zoom: not taken.
    #[test]
    fn the_frame_the_zoom_changes_on_is_not_taken() {
        let ctx = egui::Context::default();
        let mut state = WindowState::default();
        frame(&mut state, &ctx, 1.1, window(1.1, false, false));
        frame(&mut state, &ctx, 1.1, window(1.1, false, false));
        // Measured at 1.1, the zoom now 1.5.
        frame(&mut state, &ctx, 1.5, window(1.1, false, false));
        let saved = state.saved().expect("seen");
        assert!(close(saved.normal_geometry.inner_size_points.x, 1084.0));
    }

    /// A maximized window keeps the normal geometry it had, whatever the zoom; minimized and
    /// closed, it is still saved maximized with it (eframe saved 0 x 0 at -32000).
    #[test]
    fn a_maximized_then_minimized_window_keeps_its_normal_geometry() {
        let ctx = egui::Context::default();
        let mut state = WindowState::default();
        frame(&mut state, &ctx, 1.1, window(1.1, false, false));
        frame(&mut state, &ctx, 1.1, window(1.1, false, false));
        let normal = state.saved().expect("seen").normal_geometry;
        frame(&mut state, &ctx, 1.1, window(1.1, true, false));
        frame(&mut state, &ctx, 1.8, window(1.8, true, false));
        frame(&mut state, &ctx, 1.8, window(1.8, true, false));
        frame(&mut state, &ctx, 1.8, window(1.8, false, true));
        if cfg!(target_os = "macos") {
            return;
        }
        let saved = state.saved().expect("seen");
        assert!(saved.maximized);
        assert_eq!(saved.normal_geometry, normal);
    }

    /// Maximized from the start: restored down to the new window's size, or to the centered
    /// geometry of a first launch on Windows.
    #[test]
    fn a_window_maximized_from_the_start_restores_to_its_seed_or_the_new_window_size() {
        let ctx = egui::Context::default();
        let mut state = WindowState::default();
        state.new_window(egui::vec2(1280.0, 820.0));
        frame(&mut state, &ctx, 1.1, window(1.1, true, false));
        frame(&mut state, &ctx, 1.1, window(1.1, true, false));
        if cfg!(target_os = "macos") {
            return;
        }
        let geometry = state.saved().expect("seen").normal_geometry;
        assert_eq!(geometry.outer_position_pixels, None);
        assert_eq!(
            geometry.inner_size_points,
            Xy {
                x: 1280.0,
                y: 820.0
            }
        );

        let centered = Geometry {
            outer_position_pixels: Some(Xy {
                x: 1072.0,
                y: 270.0,
            }),
            scale_factor: 1.0,
            inner_size_points: Xy {
                x: 1280.0,
                y: 820.0,
            },
        };
        state.seed(centered);
        assert_eq!(state.saved().expect("seen").normal_geometry, centered);
    }

    /// Moved maximized to another monitor (Win+Shift+Arrow), it restores down on that one.
    #[test]
    fn a_maximized_window_moved_takes_its_normal_geometry_along() {
        let ctx = egui::Context::default();
        let mut state = WindowState::default();
        state.seed(Geometry {
            outer_position_pixels: Some(Xy {
                x: 1072.0,
                y: 270.0,
            }),
            scale_factor: 1.0,
            inner_size_points: Xy {
                x: 1280.0,
                y: 820.0,
            },
        });
        frame(&mut state, &ctx, 1.0, window(1.0, true, false));
        frame(&mut state, &ctx, 1.0, window(1.0, true, false));
        let mut moved = window(1.0, true, false);
        let shift = egui::vec2(3440.0, 13.0);
        moved.outer_rect = moved.outer_rect.map(|rect| rect.translate(shift));
        moved.inner_rect = moved.inner_rect.map(|rect| rect.translate(shift));
        frame(&mut state, &ctx, 1.0, moved);
        if cfg!(target_os = "macos") {
            return;
        }
        let normal = state.saved().expect("seen").normal_geometry;
        assert_eq!(
            normal.outer_position_pixels,
            Some(Xy {
                x: 4512.0,
                y: 283.0
            })
        );
    }

    #[test]
    fn nothing_is_written_before_the_window_is_seen() {
        let mut storage = Memory::default();
        storage.set_string(KEY, "kept".to_owned());
        WindowState::default().save(&mut storage);
        assert_eq!(storage.get_string(KEY).as_deref(), Some("kept"));
    }

    /// What is written here, egui-winit reads, and restores at a 100% zoom as large as it was;
    /// and egui-winit's own value reads as ours.
    #[test]
    fn egui_winit_restores_what_is_saved_here() {
        let ctx = egui::Context::default();
        let mut state = WindowState::default();
        for _ in 0..2 {
            frame(&mut state, &ctx, 1.1, window(1.1, false, false));
        }
        let mut storage = Memory::default();
        state.save(&mut storage);
        let value = storage.get_string(KEY).expect("saved");
        let settings: egui_winit::WindowSettings =
            ron::from_str(&value).expect("egui-winit's format");
        let builder = settings.initialize_viewport_builder(1.0, egui::ViewportBuilder::default());
        let size = builder.inner_size.expect("a size");
        assert!(close(size.x, 1084.0) && close(size.y, 861.0));
        let eframe = ron::to_string(&settings).expect("egui-winit's value");
        assert_eq!(ron::from_str::<Saved>(&eframe).ok(), Some(read(&storage)));
    }
}
