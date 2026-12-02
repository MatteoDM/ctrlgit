//! The animation the window opens with: one of five geometric seals, drawn in the branch colors,
//! that closes on CtrlGit's emblem and fades into the interface. The seals take turns, one per
//! start (`ctrlgit.ui.startupAnimationNext`); `ctrlgit.ui.startupAnimation` sets its pace or
//! turns it off (Settings → Appearance). Any key or click skips it.
//!
//! The interface is laid out under it from the first frame and the repository loads meanwhile:
//! the animation covers the start, it does not delay it. It is painted by egui (shapes and
//! meshes on the GPU), asks for frames only while it is shown, and reads nothing.

mod emblem;
mod paint;
mod variants;

use egui::{Event, Id, Order, Sense};

/// How many seals take turns.
pub const VARIANTS: usize = variants::NAMES.len();

/// The emblem holds this long once whole, before the fade.
const HOLD: f32 = 0.55;
/// How long the animation takes to fade into the interface.
const FADE: f32 = 0.45;
/// The fade after a key or a click: quick, the user wants the window.
const SKIP_FADE: f32 = 0.18;
/// The most a frame advances the animation: a frame held up by the start (fonts, the first
/// read) slows it instead of skipping a phase; a slow machine (a VM, remote desktop) at a few
/// frames a second still plays it in its time.
const MAX_STEP: f32 = 0.25;

/// The pace set by `ctrlgit.ui.startupAnimation`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    Off,
    Quick,
    Cinematic,
}

impl Pace {
    /// In the order Settings shows them.
    pub const ALL: [Pace; 3] = [Pace::Off, Pace::Quick, Pace::Cinematic];

    /// The pace of a setting's value; an unknown value is the default.
    pub fn from_setting(value: &str) -> Self {
        match value {
            "off" => Pace::Off,
            "quick" => Pace::Quick,
            _ => Pace::Cinematic,
        }
    }

    pub fn setting(self) -> &'static str {
        match self {
            Pace::Off => "off",
            Pace::Quick => "quick",
            Pace::Cinematic => "cinematic",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Pace::Off => "Off",
            Pace::Quick => "Quick",
            Pace::Cinematic => "Cinematic",
        }
    }

    /// How long the seal takes to become the emblem, without the hold and the fade.
    fn seconds(self) -> Option<f32> {
        match self {
            Pace::Off => None,
            Pace::Quick => Some(1.3),
            Pace::Cinematic => Some(2.4),
        }
    }
}

/// The seal a start shows, from the setting that says which comes next.
pub fn variant_for(next: u32) -> usize {
    next as usize % VARIANTS
}

/// The value of `ctrlgit.ui.startupAnimationNext` once `variant` has been shown.
pub fn next_after(variant: usize) -> u32 {
    ((variant + 1) % VARIANTS) as u32
}

/// The animation while it is shown.
#[derive(Debug)]
pub struct Splash {
    variant: usize,
    duration: f32,
    elapsed: f32,
    last_time: Option<f64>,
    /// Seconds into the fade, and how long it lasts.
    leaving: Option<(f32, f32)>,
}

impl Splash {
    /// The animation of seal `variant` at `pace`; none when it is off.
    pub fn start(pace: Pace, variant: usize) -> Option<Self> {
        Some(Self {
            variant: variant % VARIANTS,
            duration: pace.seconds()?,
            elapsed: 0.0,
            last_time: None,
            leaving: None,
        })
    }

    pub fn variant(&self) -> usize {
        self.variant
    }

    /// Whether it has started fading into the interface.
    pub fn is_leaving(&self) -> bool {
        self.leaving.is_some()
    }

    /// Fades it out now.
    pub fn skip(&mut self) {
        if self.leaving.is_none() {
            self.leaving = Some((0.0, SKIP_FADE));
        }
    }

    /// Takes the keys, clicks and wheel turns of a frame before egui sees them: any of them
    /// skips the animation and reaches nothing under it (a shortcut typed to get past it does
    /// not also run, Tab moves no focus, a click lands on no button, even on the first frame).
    /// From `eframe::App::raw_input_hook`.
    pub fn take_input(&mut self, input: &mut egui::RawInput) {
        let skips = input.events.iter().any(|event| {
            matches!(
                event,
                Event::Key { pressed: true, .. }
                    | Event::Text(_)
                    | Event::PointerButton { pressed: true, .. }
                    | Event::MouseWheel { .. }
                    | Event::Ime(egui::ImeEvent::Commit(_))
            )
        });
        if skips {
            self.skip();
        }
        input.events.retain(|event| {
            !matches!(
                event,
                Event::Key { .. }
                    | Event::Text(_)
                    | Event::Copy
                    | Event::Cut
                    | Event::Paste(_)
                    | Event::PointerButton { .. }
                    | Event::MouseWheel { .. }
                    | Event::Zoom(_)
                    | Event::Ime(_)
            )
        });
    }

    /// Advances it and paints it over the window. False once it has faded out: the caller
    /// drops it.
    pub fn show(&mut self, ctx: &egui::Context) -> bool {
        let now = ctx.input(|i| i.time);
        let step = self
            .last_time
            .map_or(0.0, |last| ((now - last) as f32).clamp(0.0, MAX_STEP));
        self.last_time = Some(now);
        self.elapsed += step;
        if let Some((fade, _)) = &mut self.leaving {
            *fade += step;
        } else if self.elapsed >= self.duration + HOLD {
            self.leaving = Some((0.0, FADE));
        }
        // The fade in two steps: the drawing fades into its background, opaque all the while,
        // then the empty background fades into the window.
        let (dim, opacity) = match self.leaving {
            Some((fade, length)) if fade >= length => return false,
            Some((fade, length)) => {
                let t = fade / length;
                (
                    paint::ease_in_out_cubic(paint::sub(t, 0.0, 0.55)),
                    1.0 - paint::ease_in_out_cubic(paint::sub(t, 0.55, 1.0)),
                )
            }
            None => (0.0, 1.0),
        };
        let zoom = match self.leaving {
            Some((fade, length)) => 1.0 + 0.06 * paint::ease_out_cubic(fade / length),
            None => 1.0,
        };

        let screen = ctx.content_rect();
        egui::Area::new(Id::unique("ctrlgit_startup_animation"))
            .order(Order::Tooltip)
            // Opaque from its first frame: the interface never shows before it.
            .fade_in(false)
            .fixed_pos(screen.min)
            .constrain(false)
            .show(ctx, |ui| {
                let response = ui.allocate_rect(screen, Sense::click());
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        true,
                        "Skip the startup animation",
                    )
                });
                if response.clicked() {
                    self.skip();
                }
                let p = (self.elapsed / self.duration).min(1.0);
                let after = (self.elapsed - self.duration).max(0.0);
                variants::draw(
                    ui.painter(),
                    screen,
                    self.variant,
                    p,
                    opacity,
                    dim,
                    zoom,
                    after,
                );
            });
        ctx.request_repaint();
        true
    }
}

/// Asks the window to play the animation now (Settings' *Play* button).
pub fn request_play(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(play_request_id(), true));
}

/// Whether the animation was asked for since the last call.
pub fn take_play_request(ctx: &egui::Context) -> bool {
    ctx.data_mut(|d| d.remove_temp::<bool>(play_request_id()))
        .unwrap_or(false)
}

fn play_request_id() -> Id {
    Id::unique("ctrlgit_play_startup_animation")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One frame, its textures dropped as the window would have uploaded them.
    fn run(
        ctx: &egui::Context,
        input: egui::RawInput,
        ui: impl FnMut(&mut egui::Ui),
    ) -> egui::FullOutput {
        let mut output = ctx.run_ui(input, ui);
        output.textures_delta.clear();
        output
    }

    #[test]
    fn the_seals_take_turns_and_wrap() {
        let mut next = 0;
        let mut shown = Vec::new();
        for _ in 0..(VARIANTS + 1) {
            let variant = variant_for(next);
            shown.push(variant);
            next = next_after(variant);
        }
        assert_eq!(shown, vec![0, 1, 2, 3, 4, 0]);
        // A value edited by hand past the last seal still names one.
        assert_eq!(variant_for(41), 1);
    }

    #[test]
    fn the_setting_names_a_pace_and_off_starts_nothing() {
        for pace in Pace::ALL {
            assert_eq!(Pace::from_setting(pace.setting()), pace);
        }
        assert_eq!(Pace::from_setting("unknown"), Pace::Cinematic);
        assert!(Splash::start(Pace::Off, 0).is_none());
        assert!(Splash::start(Pace::Quick, 0).is_some());
    }

    /// Every seal paints at every moment and at any window size, the smallest included, with
    /// nothing that is not a number.
    #[test]
    fn every_seal_paints_finite_shapes_through_its_whole_time() {
        let ctx = egui::Context::default();
        for size in [
            egui::vec2(320.0, 200.0),
            egui::vec2(1440.0, 900.0),
            egui::vec2(3840.0, 2160.0),
        ] {
            for variant in 0..VARIANTS {
                for frame in 0..=60 {
                    let p = frame as f32 / 60.0;
                    let output = run(
                        &ctx,
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                            ..Default::default()
                        },
                        |ui| {
                            let rect = ui.ctx().content_rect();
                            // Drawn, then half faded into the background.
                            for dim in [0.0, 0.5] {
                                variants::draw(ui.painter(), rect, variant, p, 1.0, dim, 1.0, 0.3);
                            }
                        },
                    );
                    let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
                    for primitive in primitives {
                        if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                            assert!(
                                mesh.vertices
                                    .iter()
                                    .all(|v| v.pos.x.is_finite() && v.pos.y.is_finite()),
                                "seal {variant} at {p} painted a point that is not a number"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_key_or_a_click_skips_it_and_never_reaches_the_window() {
        let key = Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        let click = Event::PointerButton {
            pos: egui::pos2(10.0, 10.0),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        };
        for event in [key, click, Event::Ime(egui::ImeEvent::Commit("é".into()))] {
            let mut splash = Splash::start(Pace::Cinematic, 0).expect("on");
            let mut input = egui::RawInput {
                events: vec![event.clone(), Event::PointerMoved(egui::pos2(5.0, 5.0))],
                ..Default::default()
            };
            splash.take_input(&mut input);
            assert!(splash.is_leaving(), "{event:?} skips it");
            assert_eq!(
                input.events,
                vec![Event::PointerMoved(egui::pos2(5.0, 5.0))],
                "{event:?} reaches nothing"
            );
        }
        // Moving the pointer alone does not skip it.
        let mut splash = Splash::start(Pace::Cinematic, 0).expect("on");
        let mut input = egui::RawInput {
            events: vec![Event::PointerMoved(egui::pos2(5.0, 5.0))],
            ..Default::default()
        };
        splash.take_input(&mut input);
        assert!(!splash.is_leaving());
    }

    #[test]
    fn it_fades_out_after_its_time_and_the_hold() {
        let ctx = egui::Context::default();
        let mut splash = Splash::start(Pace::Quick, 2).expect("on");
        let mut time = 0.0;
        let mut frames = 0;
        loop {
            let mut shown = true;
            run(
                &ctx,
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ui| shown = splash.show(ui.ctx()),
            );
            if !shown {
                break;
            }
            time += 1.0 / 60.0;
            frames += 1;
            assert!(frames < 600, "the animation never ended");
        }
        let seconds = frames as f32 / 60.0;
        let expected = 1.3 + HOLD + FADE;
        assert!(
            (seconds - expected).abs() < 0.1,
            "lasted {seconds} s, not {expected} s"
        );
    }
}
