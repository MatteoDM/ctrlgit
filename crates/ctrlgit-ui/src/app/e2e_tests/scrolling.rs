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

/// Scrolled far down, the graph becomes a short list (a branch alone, the commits a search found): it
/// was blank for some frames, as the view slid back to the end of the rows.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_show__a_shorter_list_is_in_view_from_its_first_frame() {
    run_isolated!(
        "graph_show__a_shorter_list_is_in_view_from_its_first_frame",
        |area| {
            let repo = long_history_repo(area);
            git(&repo, &["branch", "short", "main~690"]);
            let short: usize = git_stdout(&repo, &["rev-list", "--count", "short"])
                .trim()
                .parse()
                .expect("a count");
            let mut d = Driver::open(&repo);
            d.run_until("the history", |app| {
                (app.repo_state.as_ref()).is_some_and(|repo| repo.rows.len() > 400)
            });
            // No row of the changes: as it comes and goes it moves the view, which hid this.
            git(&repo, &["reset", "-q", "--hard"]);
            git(&repo, &["clean", "-fdq"]);
            d.app.refresh_state();
            d.run_until("no changes", |app| {
                (app.repo_state.as_ref())
                    .is_some_and(|repo| !crate::graph::full_layout::has_wip(repo))
            });
            // The second time from the graph of a commit: the row that was at the top before it is
            // looked for as the branch comes, and is not in it.
            for from_a_commit in [false, true] {
                let far = Some(300.0 * crate::graph::canvas::ROW_HEIGHT);
                d.app.graph_state.pending_scroll_y = far;
                d.settle();
                if from_a_commit {
                    let from = git_stdout(&repo, &["rev-parse", "main~2"]);
                    d.app.show_graph_from(from.trim().to_string());
                    d.run_until("the graph from the commit", |app| {
                        (app.repo_state.as_ref())
                            .is_some_and(|repo| crate::branch_menu::shown_from(repo).is_some())
                    });
                    d.settle();
                    d.app.graph_state.pending_scroll_y = far;
                    d.settle();
                }
                assert!(d.app.graph_state.current_scroll_y > 5_000.0);
                d.app.set_solo(Some("refs/heads/short".into()));
                // The very frame that has the new rows.
                d.run_until("the branch alone", |app| {
                    (app.repo_state.as_ref()).is_some_and(|repo| repo.rows.len() <= short + 1)
                });
                let first = graph_hashes(&d.app)[0][..7].to_string();
                assert!(
                    d.has(&first),
                    "blank, {from_a_commit}: {:?}",
                    d.visible_labels()
                );
                d.app.set_solo(None);
                d.run_until("the history again", |app| {
                    (app.repo_state.as_ref()).is_some_and(|repo| repo.rows.len() > 400)
                });
            }
        }
    );
}

/// The repositories share one scroll area: back on a tab and at once on one branch alone, the graph
/// was drawn where the other tab had been left, past its own end.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_show__a_tab_is_not_drawn_where_another_was_scrolled() {
    run_isolated!(
        "graph_show__a_tab_is_not_drawn_where_another_was_scrolled",
        |area| {
            let [one, other] = ["one", "other"].map(|name| {
                let area = area.join(name);
                std::fs::create_dir_all(&area).expect("create");
                let repo = long_history_repo(&area);
                git(&repo, &["branch", "short", "main~690"]);
                repo
            });
            let mut d = Driver::open(&one);
            let far = Some(300.0 * crate::graph::canvas::ROW_HEIGHT);
            d.app.graph_state.pending_scroll_y = far;
            d.settle();
            let from = git_stdout(&one, &["rev-parse", "main~2"]);
            d.app.show_graph_from(from.trim().to_string());
            let read = |app: &CtrlGitApp| app.repo_state.is_some() && !app.is_refreshing;
            d.run_until("the graph from the commit", read);
            d.settle();
            d.app.open_repository(other.to_string_lossy().into_owned());
            d.run_until("the other repository", |app| {
                std::path::Path::new(&app.repo_root) == other && read(app)
            });
            d.app.graph_state.pending_scroll_y = far;
            d.settle();
            assert!(d.app.graph_state.current_scroll_y > 5_000.0);
            d.app.open_repository(one.to_string_lossy().into_owned());
            d.app.set_solo(Some("refs/heads/short".into()));
            d.run_until("the branch alone", |app| {
                (app.repo_state.as_ref()).is_some_and(|repo| !repo.rows.is_empty())
            });
            let first = graph_hashes(&d.app)[0][..7].to_string();
            assert!(d.has(&first), "blank: {:?}", d.visible_labels());

            // The same with a list of no rows between the two, which draws nothing.
            d.app.set_solo(None);
            d.run_until("the history", |app| {
                (app.repo_state.as_ref()).is_some_and(|repo| repo.rows.len() > 400)
            });
            d.app.graph_state.pending_scroll_y = far;
            d.settle();
            let first = graph_hashes(&d.app)[0][..7].to_string();
            assert!(!d.has(&first));
            d.app.graph_state.current_scroll_y = 0.0;
            d.step(Vec::new());
            assert!(d.has(&first), "blank: {:?}", d.visible_labels());
        }
    );
}

/// Near the end of the rows, the row of the changes goes as they are committed or discarded: the
/// commits stay where they are on screen.
#[test]
#[allow(non_snake_case)] // R11.1: the card's identifier, then `__`.
fn graph_show__commits_stay_where_they_are_as_the_changes_go_near_the_end() {
    run_isolated!(
        "graph_show__commits_stay_where_they_are_as_the_changes_go_near_the_end",
        |area| {
            let repo = long_history_repo(area);
            git(&repo, &["reset", "-q", "--hard"]);
            git(&repo, &["clean", "-fdq"]);
            let changes = repo.join("changes.txt");
            let has_wip = |app: &CtrlGitApp| {
                let repo = app.repo_state.as_ref()?;
                (!app.is_refreshing).then(|| crate::graph::full_layout::has_wip(repo))
            };
            std::fs::write(&changes, "x\n").expect("write");
            let mut d = Driver::open(&repo);
            d.run_until("the history", |app| {
                (app.repo_state.as_ref()).is_some_and(|repo| repo.rows.len() > 400)
            });
            // From whole rows above the end, too.
            for above in [2.0, 20.0, 40.0] {
                std::fs::write(&changes, "x\n").expect("write");
                d.app.refresh_state();
                d.run_until("the changes", |app| has_wip(app) == Some(true));
                d.settle();
                d.app.graph_state.pending_scroll_y = Some(f32::MAX);
                d.settle();
                let end = d.app.graph_state.scroll_end;
                d.app.graph_state.pending_scroll_y = Some(end - above);
                d.settle();
                let top = |d: &Driver| {
                    let repo = d.app.repo_state.as_ref().expect("a repository");
                    d.app.graph_state.top_row(repo).expect("a row at the top")
                };
                let before = top(&d);
                std::fs::remove_file(&changes).expect("remove");
                d.app.refresh_state();
                d.run_until("no changes", |app| has_wip(app) == Some(false));
                d.settle();
                let after = top(&d);
                assert_eq!(before.0, after.0, "{above} above the end");
                assert!(
                    (before.1 - after.1).abs() < 0.5,
                    "{above}: {before:?} {after:?}"
                );
            }
        }
    );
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
