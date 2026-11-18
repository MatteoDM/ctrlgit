//! Exploratory tests of the review 2026-11-18, reviewer `graph`: the history in pages and the
//! commit graph.

use super::*;

/// A root commit, `side` branches of one commit each on it dated after everything else, and
/// `main` commits on it dated in between: while the rows of `main` are drawn, `side` lanes are
/// open, waiting for the root (as the Linux kernel keeps 500-700 open).
fn repo_with_many_open_lanes(area: &Path, side: usize, main: usize) -> PathBuf {
    let repo = area.join("lanes");
    fs::create_dir_all(&repo).expect("create repository");
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .arg("-C")
            .arg(&repo)
            .args(args)
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    };
    git(&["init", "-q", "-b", "main"]);
    git(&["config", "user.name", "E2E"]);
    git(&["config", "user.email", "e2e@example.invalid"]);
    git(&["config", "core.autocrlf", "false"]);
    let mut stream = String::new();
    let mut commit = |stream: &mut String, branch: &str, mark: usize, date: i64, from: usize| {
        let message = format!("c{mark}");
        stream.push_str(&format!(
            "commit refs/heads/{branch}\nmark :{mark}\ncommitter E2E <e2e@example.invalid> {date} +0000\ndata {}\n{message}\n",
            message.len()
        ));
        if from > 0 {
            stream.push_str(&format!("from :{from}\n"));
        }
        stream.push('\n');
    };
    let base = 1_800_000_000;
    commit(&mut stream, "main", 1, base, 0);
    for i in 0..main {
        commit(&mut stream, "main", 2 + i, base + 10 + i as i64, 1 + i);
    }
    for s in 0..side {
        let mark = 2 + main + s;
        commit(
            &mut stream,
            &format!("side{s}"),
            mark,
            base + 100_000 + s as i64,
            1,
        );
    }
    let mut import = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    use std::io::Write;
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
    git(&["reset", "-q", "--hard", "main"]);
    // The driver waits for a working-tree change.
    fs::write(repo.join("untracked.txt"), "x\n").expect("write a change");
    repo
}

/// Shapes of `shape` (nested ones included) that are lines or curves drawn wholly outside `clip`.
fn lines_outside(shape: &Shape, clip: Rect, outside: &mut usize, all: &mut usize) {
    match shape {
        Shape::Vec(shapes) => {
            for shape in shapes {
                lines_outside(shape, clip, outside, all);
            }
        }
        Shape::LineSegment { .. } | Shape::CubicBezier(_) | Shape::Path(_) => {
            *all += 1;
            if !clip.intersects(shape.visual_bounding_rect()) {
                *outside += 1;
            }
        }
        _ => {}
    }
}

// Finding: the graph paints every open lane of every row drawn (`canvas.rs` 3459-3530), also
// the lanes right of the graph column, which the clip rect throws away: O(lanes) shapes per
// row, the frame cost that grows with depth in the Linux kernel (500-700 lanes open).
#[test]
fn e2e_flows_graph_rows_paint_only_the_lanes_inside_the_graph_column() {
    run_isolated!(
        "e2e_flows_graph_rows_paint_only_the_lanes_inside_the_graph_column",
        |area| {
            let repo = repo_with_many_open_lanes(area, 300, 200);
            let mut d = Driver::open(&repo);
            d.settle();
            let rows = d.app.repo_state.as_ref().unwrap().rows.len();
            assert_eq!(rows, 501, "every commit loaded");
            // Rows of `main`, below the side branches: 300 lanes open through them.
            d.app.graph_state.pending_scroll_y = Some(380.0 * crate::graph::ROW_HEIGHT);
            d.step(Vec::new());
            d.settle();
            assert!(
                d.app.graph_state.max_lanes >= 300,
                "{} lanes",
                d.app.graph_state.max_lanes
            );

            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, d.viewport)),
                focused: true,
                time: Some(d.clock),
                ..Default::default()
            };
            let app = &mut d.app;
            let frame = &mut d.frame;
            let output = d.ctx.run_ui(input, |ui| {
                eframe::App::logic(app, ui.ctx(), frame);
                eframe::App::ui(app, ui, frame);
            });
            let (mut outside, mut all) = (0, 0);
            for clipped in &output.shapes {
                lines_outside(&clipped.shape, clipped.clip_rect, &mut outside, &mut all);
            }
            eprintln!("lines and curves painted: {all}, wholly outside their clip rect: {outside}");
            assert!(
                outside < 200,
                "{outside} of {all} lines and curves painted outside the graph column"
            );
        }
    );
}

/// `main` commits in a line, and `side` commits on its tip dated after all of them (the first
/// rows of the graph), in branch `side`; HEAD on `main`, a change in the working tree.
fn repo_with_a_side_branch_on_top(area: &Path, main: usize, side: usize) -> PathBuf {
    let repo = area.join("first");
    fs::create_dir_all(&repo).expect("create repository");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["config", "user.name", "E2E"]);
    git(&repo, &["config", "user.email", "e2e@example.invalid"]);
    git(&repo, &["config", "core.autocrlf", "false"]);
    let mut stream = String::new();
    let base = 1_800_000_000i64;
    for i in 1..=main + side {
        let (branch, date) = if i <= main {
            ("main", base + i as i64)
        } else {
            ("side", base + 100_000 + i as i64)
        };
        let message = format!("c{i}");
        stream.push_str(&format!(
            "commit refs/heads/{branch}\nmark :{i}\ncommitter E2E <e2e@example.invalid> {date} +0000\ndata {}\n{message}\n",
            message.len()
        ));
        if i > 1 {
            stream.push_str(&format!("from :{}\n", i - 1));
        }
        stream.push('\n');
    }
    let mut import = Command::new("git")
        .arg("-C")
        .arg(&repo)
        .args(["fast-import", "--quiet"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    use std::io::Write;
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
    git(&repo, &["reset", "-q", "--hard", "main"]);
    fs::write(repo.join("untracked.txt"), "x\n").expect("write a change");
    repo
}

// Finding: back on a repository whose commit at the top of the graph is gone (its branch
// deleted, rebased or reset while away), `pending_top` keeps asking for pages
// (`canvas.rs` 2422-2430) until the whole history is loaded: on the Linux kernel 1.5 million
// rows and gigabytes, for a commit that will never come.
#[test]
fn e2e_flows_graph_back_on_a_repository_whose_top_commit_is_gone_does_not_load_all_the_history() {
    run_isolated!(
        "e2e_flows_graph_back_on_a_repository_whose_top_commit_is_gone_does_not_load_all_the_history",
        |area| {
            let first = repo_with_a_side_branch_on_top(area, 4000, 400);
            let second_area = area.join("b");
            fs::create_dir_all(&second_area).unwrap();
            let second = fixture_repo(&second_area);
            let canonical = |path: &Path| {
                ctrlgit_core::git::discover::canonical_path(path)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned()
            };
            let config = CtrlGitConfig {
                initial_load_commits: 100,
                repository_refresh_interval_seconds: 3600,
                ..CtrlGitConfig::default()
            };
            let mut d = Driver::open_with_config(&first, config);
            d.settle();
            let row_h = crate::graph::canvas::ROW_HEIGHT;
            d.step(vec![Event::PointerMoved(pos2(
                VIEWPORT.x / 2.0,
                VIEWPORT.y / 2.0,
            ))]);
            let deadline = std::time::Instant::now() + Duration::from_secs(30);
            while d.app.graph_state.current_scroll_y < 200.0 * row_h {
                assert!(std::time::Instant::now() < deadline, "did not scroll");
                d.step(vec![Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: vec2(0.0, -400.0),
                    phase: egui::TouchPhase::Move,
                    modifiers: Modifiers::NONE,
                    source: egui::MouseWheelSource::Wheel,
                }]);
                std::thread::sleep(Duration::from_millis(5));
            }
            d.settle_until_still();
            let loaded = d.app.repo_state.as_ref().unwrap().rows.len();
            let top = d.app.graph_state.top_row(d.app.repo_state.as_ref().unwrap());
            eprintln!("left with {loaded} rows, {top:?} at the top");

            d.app.open_repository(canonical(&second));
            d.run_until("the second repository", |app| {
                app.repo_root == canonical(&second) && app.repo_state.is_some()
            });
            d.settle_until_still();
            // The commits at the top of the graph go while away.
            git(&first, &["branch", "-D", "-q", "side"]);
            d.app.open_repository(canonical(&first));
            d.run_until("back to the first", |app| {
                app.repo_root == canonical(&first)
                    && app.repo_state.as_ref().is_some_and(|r| r.rows.len() > 1)
                    && !app.is_refreshing
            });
            for _ in 0..400 {
                d.step(Vec::new());
                std::thread::sleep(Duration::from_millis(5));
            }
            let repo = d.app.repo_state.as_ref().unwrap();
            assert!(
                repo.rows.len() <= loaded + 500,
                "{} rows loaded (has_more {}) for a commit at the top that is gone; {loaded} when left",
                repo.rows.len(),
                repo.has_more
            );
        }
    );
}
