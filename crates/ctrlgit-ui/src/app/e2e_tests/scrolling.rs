//! How far the wheel and the trackpad scroll (`crate::scroll`): the graph, with a scrolling of
//! its own, and a list of the sidebar, at more than one interface zoom and scroll speed.

use super::*;
use crate::scroll::{PIXEL_POINTS, WHEEL_NOTCH_POINTS};

/// A wheel notch, as winit reports it on Windows, X11 and for a clicking wheel on Wayland.
fn notch(d: &mut Driver, at: Pos2) {
    d.step(vec![Event::PointerMoved(at)]);
    d.step(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: vec2(0.0, -1.0),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    }]);
    settle_scroll(d);
}

/// A two-finger swipe of `pixels` screen pixels up (the content goes up), as egui-winit reports
/// a trackpad on macOS and Wayland: in points, divided by the window's scale (1 here) and the
/// zoom, over three frames that start and end the gesture.
fn swipe(d: &mut Driver, at: Pos2, pixels: f32) {
    d.step(vec![Event::PointerMoved(at)]);
    let points = pixels / d.ctx.zoom_factor();
    let event = |phase, delta: f32| Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -delta),
        phase,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Trackpad,
    };
    d.step(vec![
        event(egui::TouchPhase::Start, 0.0),
        event(egui::TouchPhase::Move, points / 2.0),
    ]);
    d.step(vec![event(egui::TouchPhase::Move, points / 2.0)]);
    d.step(vec![event(egui::TouchPhase::End, 0.0)]);
    settle_scroll(d);
}

/// The same swipe as winit sends it on Wayland right after a wheel notch: no `Start`, steps of
/// several points, then the `End`.
fn swipe_without_a_start(d: &mut Driver, at: Pos2, pixels: f32) {
    d.step(vec![Event::PointerMoved(at)]);
    let step = pixels / 4.0 / d.ctx.zoom_factor();
    let event = |phase, delta: f32| Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -delta),
        phase,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Unknown,
    };
    for _ in 0..4 {
        d.step(vec![event(egui::TouchPhase::Move, step)]);
    }
    d.step(vec![event(egui::TouchPhase::End, 0.0)]);
    settle_scroll(d);
}

/// egui spreads a notch over a few frames.
fn settle_scroll(d: &mut Driver) {
    for _ in 0..40 {
        d.step(Vec::new());
    }
}

/// Where the branch `name` is drawn in the sidebar.
fn branch_y(d: &Driver, name: &str) -> f32 {
    d.texts
        .iter()
        .rev()
        .find(|hit| hit.text == name)
        .map(|hit| hit.rect.top())
        .unwrap_or_else(|| panic!("{name} is not drawn: {:?}", d.visible_labels()))
}

/// The branch in the middle of the sidebar's list, which a notch keeps on screen.
fn branch_in_the_middle(d: &Driver) -> String {
    let middle = d.viewport.y / 2.0;
    d.texts
        .iter()
        .filter(|hit| hit.text.starts_with("topic-") && hit.rect.left() < 300.0)
        .min_by(|a, b| {
            (a.rect.top() - middle)
                .abs()
                .total_cmp(&(b.rect.top() - middle).abs())
        })
        .map(|hit| hit.text.clone())
        .expect("branches in the sidebar")
}

/// Matteo, 08/12/2026: scrolling was short with the wheel and with the trackpad, in every view.
/// A notch scrolls 100 points (a browser's), a trackpad's pixel `PIXEL_POINTS` points as at 100%
/// zoom, at every interface zoom, in the graph and in a list of the sidebar; *Scroll Speed*
/// multiplies both.
#[test]
fn e2e_a_notch_and_a_swipe_scroll_the_graph_and_a_list_as_far_at_any_zoom() {
    run_isolated!(
        "e2e_a_notch_and_a_swipe_scroll_the_graph_and_a_list_as_far_at_any_zoom",
        |area| {
            let repo = long_history_repo(area);
            for i in 0..200 {
                git(&repo, &["branch", &format!("topic-{i:03}")]);
            }
            let config = CtrlGitConfig {
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&repo, config);
            d.settle();
            let mut problems = Vec::new();

            for (zoom, speed) in [(1.0, 1.0), (1.5, 1.0), (1.0, 2.0)] {
                let ctx = d.ctx.clone();
                d.app.set_zoom_factor(&ctx, zoom);
                d.app.config.scroll_speed = speed;
                d.viewport = VIEWPORT / zoom;
                d.settle();
                let step = format!("zoom {zoom}, speed {speed}");
                let graph_at = pos2(d.viewport.x * 0.45, d.viewport.y * 0.6);

                // The graph, a notch then a swipe of 40 pixels, from a little way down so the
                // view moves freely both ways.
                let start = d.app.graph_state.current_scroll_y;
                notch(&mut d, graph_at);
                let by_notch = d.app.graph_state.current_scroll_y - start;
                let want = WHEEL_NOTCH_POINTS * speed;
                if (by_notch - want).abs() > 1.0 {
                    problems.push(format!(
                        "{step}: a notch scrolled the graph {by_notch}, not {want}"
                    ));
                }
                let start = d.app.graph_state.current_scroll_y;
                swipe(&mut d, graph_at, 40.0);
                let by_swipe = d.app.graph_state.current_scroll_y - start;
                let want = 40.0 * PIXEL_POINTS * speed;
                if (by_swipe - want).abs() > 1.0 {
                    problems.push(format!(
                        "{step}: a 40-pixel swipe scrolled the graph {by_swipe}, not {want}"
                    ));
                }

                // Right after a notch, a swipe that comes without a start goes as far.
                notch(&mut d, graph_at);
                let start = d.app.graph_state.current_scroll_y;
                swipe_without_a_start(&mut d, graph_at, 40.0);
                let by_swipe = d.app.graph_state.current_scroll_y - start;
                let want = 40.0 * PIXEL_POINTS * speed;
                if (by_swipe - want).abs() > 1.0 {
                    problems.push(format!(
                        "{step}: a 40-pixel swipe after a notch scrolled the graph {by_swipe}, not {want}"
                    ));
                }

                // A list of the sidebar: its rows move as far.
                let name = branch_in_the_middle(&d);
                let list_at = pos2(100.0, branch_y(&d, &name) + 4.0);
                let before = branch_y(&d, &name);
                notch(&mut d, list_at);
                let by_notch = before - branch_y(&d, &name);
                let want = WHEEL_NOTCH_POINTS * speed;
                if (by_notch - want).abs() > 1.0 {
                    problems.push(format!(
                        "{step}: a notch scrolled the branches {by_notch}, not {want}"
                    ));
                }
                let name = branch_in_the_middle(&d);
                let before = branch_y(&d, &name);
                swipe(&mut d, list_at, 30.0);
                let by_swipe = before - branch_y(&d, &name);
                let want = 30.0 * PIXEL_POINTS * speed;
                if (by_swipe - want).abs() > 1.0 {
                    problems.push(format!(
                        "{step}: a 30-pixel swipe scrolled the branches {by_swipe}, not {want}"
                    ));
                }
            }
            assert!(problems.is_empty(), "{problems:#?}");
        }
    );
}

/// *Scroll Speed* is on the Appearance page, which the palette opens by that name too; its
/// slider sets the speed, at once and in the saved settings.
#[test]
fn e2e_the_scroll_speed_is_set_in_appearance_and_saved() {
    run_isolated!(
        "e2e_the_scroll_speed_is_set_in_appearance_and_saved",
        |area| {
            let repo = fixture_repo(area);
            let mut d = Driver::open(&repo);
            assert_eq!(d.app.config.scroll_speed, 1.0, "the default speed");

            super::palette::palette_with(&mut d, "scroll speed");
            assert!(
                d.has("Preferences: Color Theme and Appearance (Zoom, Scroll Speed)"),
                "{:?}",
                d.visible_labels()
            );
            d.key(Key::Enter, Modifiers::NONE);
            d.settle();
            assert_eq!(d.app.active_tab, AppTab::Settings);
            // Far down the page: the search of Settings finds it by what a user would type.
            d.app.settings_state.search_query = "trackpad".into();
            d.settle();
            assert!(d.has("Scroll Speed"), "the row is found by `trackpad`");

            let slider = d
                .widgets
                .iter()
                .find(|w| w.label == "Scroll Speed" && w.role == Role::Slider)
                .map(|w| w.rect)
                .unwrap_or_else(|| panic!("no Scroll Speed slider: {:?}", d.visible_labels()));
            // Near the right end of its rail.
            d.click(pos2(
                slider.left() + slider.width() * 0.9,
                slider.center().y,
            ));
            d.settle();
            let speed = d.app.config.scroll_speed;
            assert!(
                speed > 2.0 && speed <= *ctrlgit_core::config::SCROLL_SPEED_RANGE.end(),
                "a click near the end of the rail sets a fast speed: {speed}"
            );
            assert_eq!(speed, (speed * 10.0).round() / 10.0, "in steps of 10%");
            let saved = ctrlgit_core::config::load_config();
            assert_eq!(saved.scroll_speed, speed, "saved to config.json");
        }
    );
}
