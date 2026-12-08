//! How far the mouse wheel and the trackpad scroll, in every view.
//!
//! winit hands egui two kinds of wheel events:
//! - **lines** (`MouseWheelUnit::Line`): a wheel's notches on Windows (there also a precision
//!   touchpad and a high-resolution wheel, as fractions of a notch), on X11, and on Wayland for a
//!   wheel that clicks. egui multiplies them by `line_scroll_speed` (100 points, `theme.rs`).
//! - **pixels** (`MouseWheelUnit::Point`): a trackpad and a Magic Mouse on macOS, a trackpad on
//!   Wayland, and the part of a notch a high-resolution wheel sends there. egui-winit divides
//!   them by the window's scale *and the interface zoom*, and egui multiplies them by nothing.
//!
//! [`WheelScaling::apply`] runs on the raw input before egui reads it
//! (`eframe::App::raw_input_hook`), so every scroll area, the graph's own scrolling, the editor
//! and the terminal get the same distances. It is a few multiplications per wheel event, and
//! nothing on a frame without one; the system's lines per notch (Windows) are read when the
//! window starts or comes back to the front, never per frame.

use egui::{Event, Modifiers, MouseWheelUnit, TouchPhase, Vec2};

/// How far one mouse-wheel notch scrolls at the default speed, in points: as in Chromium and the
/// apps built on it (100 pixels at 100%), three rows and a half of the graph.
pub const WHEEL_NOTCH_POINTS: f32 = 100.0;

/// How far one pixel of a trackpad (or of a high-resolution wheel) scrolls at the default speed,
/// in points as they are at 100% interface zoom.
///
/// macOS reports the distance its own apps scroll, its acceleration and the speed of System
/// Settings included: Safari and Finder move one point per point, and so does CtrlGit. On
/// Wayland the apps disagree: GTK 4 scrolls one pixel per pixel, Chromium ten times what a
/// notch is worth for every 10 pixels (Wayland's convention), about twelve pixels per pixel.
/// Three sits between them, and *Scroll speed* in Settings goes from half of it to three times.
pub const PIXEL_POINTS: f32 = if cfg!(target_os = "macos") { 1.0 } else { 3.0 };

/// The lines one notch scrolls in the system's mouse settings, against the 3 that
/// [`WHEEL_NOTCH_POINTS`] stands for. Only Windows has one that its apps follow (*Mouse →
/// Roll the mouse wheel to scroll*): Chromium scrolls `lines × 100 / 3` pixels a notch and
/// Explorer `lines` rows, while winit reports notches whatever it says.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SystemWheel {
    /// Vertical notches; `None`: one screen a notch (*One screen at a time*).
    pub lines: Option<f32>,
    /// Horizontal notches of a tilting wheel, from the characters setting (`Shift` with the
    /// wheel arrives as vertical notches, which egui turns sideways: it follows `lines`).
    pub chars: Option<f32>,
}

impl Default for SystemWheel {
    fn default() -> Self {
        Self {
            lines: Some(3.0),
            chars: Some(3.0),
        }
    }
}

impl SystemWheel {
    /// The system's setting now: a system call on Windows (no file, no process), the default
    /// elsewhere and in the tests, which must not depend on the machine's mouse settings.
    pub fn read() -> Self {
        #[cfg(all(windows, not(test)))]
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SPI_GETWHEELSCROLLCHARS, SPI_GETWHEELSCROLLLINES, SystemParametersInfoW,
            };
            /// *One screen at a time* (`winuser.h`; windows-sys does not define it).
            const WHEEL_PAGESCROLL: u32 = u32::MAX;
            let get = |action| {
                let mut value: u32 = 3;
                // SAFETY: the call writes one u32 to the pointer, which outlives it.
                let ok =
                    unsafe { SystemParametersInfoW(action, 0, (&mut value as *mut u32).cast(), 0) };
                match value {
                    _ if ok == 0 => Some(3.0),
                    WHEEL_PAGESCROLL => None,
                    // 0 turns the wheel off in Windows' own apps; a wheel that does nothing in
                    // CtrlGit alone would look broken, so it scrolls one line.
                    lines => Some(lines.clamp(1, 100) as f32),
                }
            };
            Self {
                lines: get(SPI_GETWHEELSCROLLLINES),
                chars: get(SPI_GETWHEELSCROLLCHARS),
            }
        }
        #[cfg(any(not(windows), test))]
        Self::default()
    }
}

/// What the wheel events of a frame are multiplied by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelScaling {
    /// `ctrlgit.ui.scrollSpeed`, 1.0 by default.
    pub speed: f32,
    /// egui's zoom factor (the interface zoom included), which egui-winit divided pixels by.
    pub zoom_factor: f32,
    pub system: SystemWheel,
}

impl WheelScaling {
    /// Scales the wheel events of one frame's input, in place. Pixels are counted at 100% zoom:
    /// the zoom makes everything larger, it must not make the scrolling shorter (lines are
    /// counted in points already, which the zoom leaves alone). With the zoom key down (`Ctrl`,
    /// `⌘`) the wheel zooms instead of scrolling, and its events are left as they came.
    pub fn apply(&self, events: &mut [Event]) {
        let speed = sane(self.speed).clamp(
            *ctrlgit_core::config::SCROLL_SPEED_RANGE.start(),
            *ctrlgit_core::config::SCROLL_SPEED_RANGE.end(),
        );
        let zoom = sane(self.zoom_factor);
        for event in events {
            let Event::MouseWheel {
                unit,
                delta,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            if modifiers.matches_any(Modifiers::COMMAND) {
                continue;
            }
            match unit {
                MouseWheelUnit::Point => *delta *= PIXEL_POINTS * speed * zoom,
                MouseWheelUnit::Line => {
                    let page = (delta.y != 0.0 && self.system.lines.is_none())
                        || (delta.x != 0.0 && self.system.chars.is_none());
                    if page {
                        // One screen a notch, as Windows' own apps do with that setting: egui's
                        // page is the window's height, not the height of the list under the
                        // pointer.
                        *unit = MouseWheelUnit::Page;
                    } else {
                        let per = |n: Option<f32>| n.unwrap_or(3.0) / 3.0;
                        let (x, y) = (per(self.system.chars), per(self.system.lines));
                        *delta = Vec2::new(delta.x * x, delta.y * y) * speed;
                    }
                }
                // A page is the window's height, whatever the speed.
                MouseWheelUnit::Page => {}
            }
        }
    }
}

/// egui's `SCROLL_ACTION_TIMEOUT`: after this long without a wheel event its scroll action is
/// over, and so is a gesture here.
const GESTURE_TIMEOUT: f64 = 0.150;

/// Whether a gesture of pixel events is going on, to start the ones that come without a start.
///
/// egui adds the pixels of a gesture at once only between its `Start` and its `End`; outside
/// one, a step of 8 points or more is smoothed over a few frames, and the `End` that closes the
/// gesture throws away what is left to scroll. On Wayland winit sends no `Start` for the first
/// trackpad gesture after a wheel notch, so that gesture lost part of its distance, the more
/// the larger its steps (which [`WheelScaling`] makes three times larger).
#[derive(Clone, Copy, Debug, Default)]
pub struct PixelGesture {
    open: bool,
    last: f64,
}

impl PixelGesture {
    /// Puts a `Start` before a pixel event that moves outside a gesture. `time` is the frame's.
    pub fn start_where_missing(&mut self, events: &mut Vec<Event>, time: f64) {
        let mut i = 0;
        while i < events.len() {
            if let Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                phase,
                modifiers,
                source,
                ..
            } = events[i]
            {
                if time - self.last > GESTURE_TIMEOUT {
                    self.open = false;
                }
                self.last = time;
                match phase {
                    TouchPhase::Start => self.open = true,
                    TouchPhase::End | TouchPhase::Cancel => self.open = false,
                    TouchPhase::Move if !self.open => {
                        events.insert(
                            i,
                            Event::MouseWheel {
                                unit: MouseWheelUnit::Point,
                                delta: Vec2::ZERO,
                                phase: TouchPhase::Start,
                                modifiers,
                                source,
                            },
                        );
                        self.open = true;
                        i += 1;
                    }
                    TouchPhase::Move => {}
                }
            }
            i += 1;
        }
    }
}

fn sane(value: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        1.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{MouseWheelSource, vec2};

    fn wheel(unit: MouseWheelUnit, delta: Vec2, modifiers: Modifiers) -> Event {
        Event::MouseWheel {
            unit,
            delta,
            phase: TouchPhase::Move,
            modifiers,
            source: MouseWheelSource::Unknown,
        }
    }

    fn unit_and_delta(event: &Event) -> (MouseWheelUnit, Vec2) {
        match event {
            Event::MouseWheel { unit, delta, .. } => (*unit, *delta),
            _ => unreachable!(),
        }
    }

    fn scaling(speed: f32, zoom_factor: f32) -> WheelScaling {
        WheelScaling {
            speed,
            zoom_factor,
            system: SystemWheel::default(),
        }
    }

    #[test]
    fn pixels_are_counted_before_the_zoom_and_lines_keep_their_points() {
        let mut events = vec![
            wheel(MouseWheelUnit::Point, vec2(3.0, -10.0), Modifiers::NONE),
            wheel(MouseWheelUnit::Line, vec2(0.0, -1.0), Modifiers::NONE),
            wheel(MouseWheelUnit::Page, vec2(0.0, -1.0), Modifiers::NONE),
        ];
        scaling(1.0, 1.5).apply(&mut events);
        let pixels = unit_and_delta(&events[0]).1;
        assert!((pixels - vec2(3.0, -10.0) * PIXEL_POINTS * 1.5).length() < 1e-4);
        assert_eq!(unit_and_delta(&events[1]).1, vec2(0.0, -1.0));
        assert_eq!(unit_and_delta(&events[2]).1, vec2(0.0, -1.0));
    }

    #[test]
    fn the_speed_multiplies_lines_and_pixels_in_both_directions() {
        let mut events = vec![
            wheel(MouseWheelUnit::Point, vec2(4.0, -2.0), Modifiers::NONE),
            wheel(MouseWheelUnit::Line, vec2(1.0, -1.0), Modifiers::SHIFT),
        ];
        scaling(2.0, 1.0).apply(&mut events);
        let pixels = unit_and_delta(&events[0]).1;
        assert!((pixels - vec2(4.0, -2.0) * PIXEL_POINTS * 2.0).length() < 1e-4);
        assert_eq!(unit_and_delta(&events[1]).1, vec2(2.0, -2.0));
    }

    #[test]
    fn the_zoom_key_leaves_the_wheel_to_zoom() {
        let mut events = vec![
            wheel(MouseWheelUnit::Point, vec2(0.0, -10.0), Modifiers::COMMAND),
            wheel(MouseWheelUnit::Line, vec2(0.0, -1.0), Modifiers::CTRL),
        ];
        scaling(2.0, 1.5).apply(&mut events);
        assert_eq!(unit_and_delta(&events[0]).1, vec2(0.0, -10.0));
        assert_eq!(unit_and_delta(&events[1]).1, vec2(0.0, -1.0));
    }

    #[test]
    fn a_speed_edited_out_of_range_is_held_to_its_bounds() {
        let mut events = vec![wheel(MouseWheelUnit::Line, vec2(0.0, 1.0), Modifiers::NONE)];
        scaling(50.0, 1.0).apply(&mut events);
        assert_eq!(
            unit_and_delta(&events[0]).1,
            vec2(0.0, *ctrlgit_core::config::SCROLL_SPEED_RANGE.end())
        );
        let mut events = vec![wheel(MouseWheelUnit::Line, vec2(0.0, 1.0), Modifiers::NONE)];
        scaling(f32::NAN, f32::NAN).apply(&mut events);
        assert_eq!(unit_and_delta(&events[0]).1, vec2(0.0, 1.0));
    }

    #[test]
    fn the_system_lines_per_notch_scale_the_notches_as_chromium_does() {
        let mut events = vec![
            wheel(MouseWheelUnit::Line, vec2(0.0, -1.0), Modifiers::NONE),
            wheel(MouseWheelUnit::Line, vec2(1.0, 0.0), Modifiers::NONE),
            wheel(MouseWheelUnit::Point, vec2(0.0, -1.0), Modifiers::NONE),
        ];
        WheelScaling {
            speed: 1.0,
            zoom_factor: 1.0,
            system: SystemWheel {
                lines: Some(6.0),
                chars: Some(1.5),
            },
        }
        .apply(&mut events);
        assert_eq!(unit_and_delta(&events[0]).1, vec2(0.0, -2.0));
        assert_eq!(unit_and_delta(&events[1]).1, vec2(0.5, 0.0));
        assert_eq!(
            unit_and_delta(&events[2]).1,
            vec2(0.0, -PIXEL_POINTS),
            "a trackpad's pixels are not notches"
        );
    }

    #[test]
    fn one_screen_a_notch_turns_the_notches_into_pages() {
        let mut events = vec![wheel(
            MouseWheelUnit::Line,
            vec2(0.0, -1.0),
            Modifiers::NONE,
        )];
        WheelScaling {
            speed: 1.0,
            zoom_factor: 1.0,
            system: SystemWheel {
                lines: None,
                chars: Some(3.0),
            },
        }
        .apply(&mut events);
        assert_eq!(
            unit_and_delta(&events[0]),
            (MouseWheelUnit::Page, vec2(0.0, -1.0))
        );
    }

    fn phases(events: &[Event]) -> Vec<TouchPhase> {
        events
            .iter()
            .map(|event| match event {
                Event::MouseWheel { phase, .. } => *phase,
                _ => unreachable!(),
            })
            .collect()
    }

    fn pixels(phase: TouchPhase) -> Event {
        Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -5.0),
            phase,
            modifiers: Modifiers::NONE,
            source: MouseWheelSource::Unknown,
        }
    }

    #[test]
    fn a_gesture_that_comes_without_a_start_gets_one() {
        use TouchPhase::*;
        let mut gesture = PixelGesture::default();
        let mut frame = vec![pixels(Move), pixels(Move)];
        gesture.start_where_missing(&mut frame, 1.0);
        assert_eq!(phases(&frame), [Start, Move, Move]);
        let mut frame = vec![pixels(Move), pixels(End)];
        gesture.start_where_missing(&mut frame, 1.05);
        assert_eq!(phases(&frame), [Move, End], "the same gesture");
        let mut frame = vec![pixels(Start), pixels(Move)];
        gesture.start_where_missing(&mut frame, 2.0);
        assert_eq!(phases(&frame), [Start, Move], "a gesture with its start");
        let mut frame = vec![pixels(Move)];
        gesture.start_where_missing(&mut frame, 3.0);
        assert_eq!(
            phases(&frame),
            [Start, Move],
            "one that never ended is over after egui's timeout"
        );
        let mut frame = vec![wheel(
            MouseWheelUnit::Line,
            vec2(0.0, -1.0),
            Modifiers::NONE,
        )];
        gesture.start_where_missing(&mut frame, 9.0);
        assert_eq!(frame.len(), 1, "a notch is no gesture");
    }
}
