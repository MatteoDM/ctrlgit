//! Reviewer `flowe` (2026-11-18 review): the commit graph over a history loaded in pages, used
//! as a user would (scroll, End, clicks, menus, search) and checked after each step against git.

use super::*;
use crate::graph::canvas::ROW_HEIGHT;
use std::collections::HashMap;
use std::io::Write as _;

const BASE_DATE: i64 = 1_900_000_000;

/// Feeds `stream` to `git fast-import` in `repo`.
fn fast_import(repo: &Path, stream: &str) {
    let mut import = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["fast-import", "--quiet", "--force"])
        .stdin(std::process::Stdio::piped())
        .spawn()
        .expect("start git fast-import");
    import
        .stdin
        .take()
        .unwrap()
        .write_all(stream.as_bytes())
        .expect("write the history");
    assert!(import.wait().expect("git fast-import").success());
}

fn commit_cmd(branch: &str, mark: usize, date: i64, message: &str) -> String {
    format!(
        "commit refs/heads/{branch}\nmark :{mark}\ncommitter E2E <e2e@example.invalid> {date} +0000\ndata {}\n{message}\n",
        message.len()
    )
}

/// The fixture (two commits and an unstaged edit) with `n` more commits on `main`, one a
/// minute, subjects `line <i>`; every commit whose number is in `needles` says `needle` too.
fn line_repo(area: &Path, n: usize, needles: &[usize]) -> PathBuf {
    let repo = fixture_repo(area);
    let mut s = String::new();
    for i in 0..n {
        let msg = if needles.contains(&i) {
            format!("line {i} needle")
        } else {
            format!("line {i}")
        };
        s.push_str(&commit_cmd(
            "main",
            i + 1,
            BASE_DATE + 60 * (i as i64 + 1),
            &msg,
        ));
        if i == 0 {
            s.push_str("from refs/heads/main^0\n");
        }
        s.push('\n');
    }
    fast_import(&repo, &s);
    repo
}

/// `n` commits on `main` with a side commit merged every few commits, and a side branch
/// `topic` forked at the bottom that is never merged, its commits dated among main's.
fn merges_repo(area: &Path, n: usize) -> PathBuf {
    let repo = fixture_repo(area);
    let mut s = String::new();
    let mut mark = 0;
    let mut date = BASE_DATE;
    let mut main_tip: Option<usize> = None;
    let mut topic_tip: Option<usize> = None;
    let mut made = 0;
    while made < n {
        // A side commit off main, then two on main, then the merge.
        mark += 1;
        date += 60;
        let side = mark;
        s.push_str(&commit_cmd("side", side, date, &format!("side {made}")));
        match main_tip {
            Some(m) => s.push_str(&format!("from :{m}\n")),
            None => s.push_str("from refs/heads/main^0\n"),
        }
        s.push('\n');
        for _ in 0..2 {
            mark += 1;
            date += 60;
            s.push_str(&commit_cmd("main", mark, date, &format!("main {made}")));
            match main_tip {
                Some(m) => s.push_str(&format!("from :{m}\n")),
                None => s.push_str("from refs/heads/main^0\n"),
            }
            s.push('\n');
            main_tip = Some(mark);
            made += 1;
        }
        mark += 1;
        date += 60;
        s.push_str(&commit_cmd("main", mark, date, &format!("merge {made}")));
        s.push_str(&format!("from :{}\nmerge :{side}\n\n", main_tip.unwrap()));
        main_tip = Some(mark);
        made += 2;
        // The topic branch: one commit every four rounds, never merged.
        if made % 8 < 4 {
            mark += 1;
            date += 60;
            s.push_str(&commit_cmd("topic", mark, date, &format!("topic {made}")));
            match topic_tip {
                Some(t) => s.push_str(&format!("from :{t}\n")),
                None => s.push_str("from refs/heads/main^0\n"),
            }
            s.push('\n');
            topic_tip = Some(mark);
        }
    }
    fast_import(&repo, &s);
    git(&repo, &["update-ref", "-d", "refs/heads/side"]);
    repo
}

fn rev(repo: &Path, what: &str) -> String {
    git_stdout(repo, &["rev-parse", what]).trim().to_string()
}

/// The commits of the graph's default view, in git's order, as (hash, parents): every branch,
/// remote branch and tag, HEAD and the stashes, without the stashes' index and untracked
/// snapshots. `extra` goes before the tips (`--first-parent`).
fn git_log_rows(repo: &Path, extra: &[&str]) -> Vec<(String, Vec<String>)> {
    let stashes: Vec<String> = git_stdout(repo, &["stash", "list", "--format=%H"])
        .lines()
        .map(str::to_string)
        .collect();
    let mut internal = HashSet::new();
    for stash in &stashes {
        let parents = git_stdout(repo, &["log", "-1", "--format=%P", stash]);
        for p in parents.split_whitespace().skip(1) {
            internal.insert(p.to_string());
        }
    }
    let mut args: Vec<&str> = vec!["log", "--format=%H %P"];
    args.extend_from_slice(extra);
    args.extend([
        "--branches",
        "--remotes",
        "--tags",
        "--ignore-missing",
        "HEAD",
    ]);
    args.extend(stashes.iter().map(String::as_str));
    git_stdout(repo, &args)
        .lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let mut parts = l.split(' ').map(str::to_string);
            let hash = parts.next().unwrap();
            (hash, parts.filter(|p| !p.is_empty()).collect())
        })
        .filter(|(hash, _)| !internal.contains(hash))
        .collect()
}

fn app_rows(d: &Driver) -> Vec<(String, Vec<String>)> {
    d.app
        .repo_state
        .as_ref()
        .map(|r| {
            r.rows
                .iter()
                .map(|row| (row.hash.clone(), row.parents.clone()))
                .collect()
        })
        .unwrap_or_default()
}

fn loaded(d: &Driver) -> usize {
    d.app.repo_state.as_ref().map_or(0, |r| r.rows.len())
}

fn has_more(d: &Driver) -> bool {
    d.app.repo_state.as_ref().is_some_and(|r| r.has_more)
}

/// The rows shown are the first ones of git's list, each once, and "more" is offered exactly
/// while git has more.
fn assert_prefix_of_git(d: &Driver, expected: &[(String, Vec<String>)], what: &str) {
    let rows = app_rows(d);
    let unique: HashSet<&String> = rows.iter().map(|(h, _)| h).collect();
    assert_eq!(unique.len(), rows.len(), "{what}: a commit shown twice");
    assert!(
        rows.len() <= expected.len(),
        "{what}: {} rows, git has {}",
        rows.len(),
        expected.len()
    );
    if let Some(i) = (0..rows.len()).find(|&i| rows[i] != expected[i]) {
        panic!(
            "{what}: row {i} of {} is {:?}, git log has {:?}",
            rows.len(),
            rows[i],
            expected[i]
        );
    }
    assert_eq!(
        has_more(d),
        rows.len() < expected.len(),
        "{what}: has_more with {} of {} rows",
        rows.len(),
        expected.len()
    );
}

/// The lanes drawn are those computed from scratch on the rows, and the index of the rows
/// points at each.
fn assert_layout_consistent(d: &Driver, what: &str) {
    let state = d.app.repo_state.as_ref().unwrap();
    let stashes = state.stashes.iter().map(|s| s.hash.clone()).collect();
    let options = crate::graph::lanes::LaneOptions {
        path_filtered: false,
        first_parent: state.first_parent,
    };
    let (_, laid_out) = crate::graph::lanes::GraphLanes::lay_out_with_options(
        &state.rows,
        state.head.as_deref(),
        crate::graph::full_layout::has_wip(state),
        &stashes,
        options,
    );
    let drawn = d.app.graph_state.layouts.to_vec();
    if drawn != laid_out {
        let first = (0..drawn.len().min(laid_out.len()))
            .find(|&i| drawn[i] != laid_out[i])
            .unwrap_or(drawn.len().min(laid_out.len()));
        panic!(
            "{what}: lanes differ from a layout from scratch at row {first} ({} drawn, {} rows)",
            drawn.len(),
            laid_out.len()
        );
    }
    assert_eq!(
        d.app.graph_state.hash_to_idx.len(),
        state.rows.len(),
        "{what}: index"
    );
    for (i, row) in state.rows.iter().enumerate() {
        assert_eq!(
            d.app.graph_state.hash_to_idx.get(&row.hash),
            Some(&i),
            "{what}: index of row {i}"
        );
    }
}

/// The rows drawn on screen sit one row height apart, in the rows' order: each subject (or
/// short hash) is drawn at `index * ROW_HEIGHT` plus one offset shared by all of them.
fn assert_rows_aligned(d: &Driver, what: &str) {
    let state = d.app.repo_state.as_ref().unwrap();
    let by_subject: HashMap<&str, usize> = state
        .rows
        .iter()
        .enumerate()
        .map(|(i, r)| (r.subject.as_str(), i))
        .collect();
    let clip = graph_hit_clip(d);
    let mut offsets = Vec::new();
    for hit in &d.texts {
        if !hit.clip.contains(hit.center) || Some(hit.clip) != clip {
            continue;
        }
        if let Some(&i) = by_subject.get(hit.text.as_str()) {
            offsets.push((i, hit.center.y - i as f32 * ROW_HEIGHT));
        }
    }
    assert!(!offsets.is_empty(), "{what}: no row drawn");
    let first = offsets[0].1;
    for (i, off) in &offsets {
        assert!(
            (off - first).abs() < 1.0,
            "{what}: row {i} drawn {} px off its place",
            off - first
        );
    }
}

fn wheel(d: &mut Driver, dy: f32) {
    d.step(vec![Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, dy),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    }]);
}

static NEXT_DATE: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(0);

/// `git` with author and committer dates after every generated commit, one minute apart: a
/// commit made now would be dated before the history it goes on (generated in the future),
/// and git's order would put it below its parent, which the graph rightly does not.
fn gitd(dir: &Path, args: &[&str]) {
    let n = NEXT_DATE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let date = format!("{} +0000", BASE_DATE + 50_000_000 + 60 * n);
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .env("GIT_AUTHOR_DATE", &date)
        .env("GIT_COMMITTER_DATE", &date)
        .output()
        .expect("run git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn point_at_graph(d: &mut Driver) {
    // Over a row of the graph: the middle of the window is another panel when it is narrow.
    let at = graph_hit_clip(d)
        .map(|clip| pos2(clip.left() + 40.0, clip.center().y))
        .unwrap_or(pos2(d.viewport.x / 2.0, d.viewport.y / 2.0));
    d.step(vec![Event::PointerMoved(at)]);
}

/// The clip of the graph's rows: that of the leftmost row subject drawn (the details panel,
/// on the right, draws the selected commit's subject too).
fn graph_hit_clip(d: &Driver) -> Option<Rect> {
    let r = d.app.repo_state.as_ref()?;
    let subjects: HashSet<&str> = r.rows.iter().map(|row| row.subject.as_str()).collect();
    d.texts
        .iter()
        .filter(|t| subjects.contains(t.text.as_str()) && t.clip.contains(t.center))
        .min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
        .map(|t| t.clip)
}

/// Scrolls down `step` px at a time until git has nothing more, checking the rows against
/// `expected` after each page that arrives.
fn scroll_to_end(d: &mut Driver, step: f32, expected: &[(String, Vec<String>)], what: &str) {
    point_at_graph(d);
    let deadline = std::time::Instant::now() + Duration::from_secs(180);
    let mut seen = loaded(d);
    let mut idle = 0;
    loop {
        assert!(
            std::time::Instant::now() < deadline,
            "{what}: the end was not reached ({} of {} rows)",
            loaded(d),
            expected.len()
        );
        wheel(d, -step);
        std::thread::sleep(Duration::from_millis(2));
        let now = loaded(d);
        if now != seen && !d.app.is_refreshing {
            seen = now;
            d.settle();
            assert_prefix_of_git(d, expected, &format!("{what} at {now} rows"));
            assert_layout_consistent(d, &format!("{what} at {now} rows"));
        }
        if !has_more(d) && !d.app.is_refreshing && d.app.more_commits_epoch.is_none() {
            idle += 1;
            if idle > 5 {
                break;
            }
        } else {
            idle = 0;
        }
    }
    d.settle();
}

fn rev_list_count(repo: &Path, extra: &[&str]) -> usize {
    let mut args = vec!["rev-list", "--count"];
    args.extend_from_slice(extra);
    args.extend(["--branches", "--remotes", "--tags", "HEAD"]);
    git_stdout(repo, &args).trim().parse().unwrap()
}

fn config_with(initial: u32) -> CtrlGitConfig {
    CtrlGitConfig {
        initial_load_commits: initial,
        repository_refresh_interval_seconds: 3600,
        ..CtrlGitConfig::default()
    }
}

fn subject_of(d: &Driver, hash: &str) -> String {
    d.app
        .repo_state
        .as_ref()
        .unwrap()
        .rows
        .iter()
        .find(|r| r.hash == hash)
        .map(|r| r.subject.clone())
        .unwrap_or_else(|| panic!("{hash} not loaded"))
}

/// Scrolls with the wheel until the row of `hash` is drawn, and returns where.
fn scroll_to_row(d: &mut Driver, hash: &str) -> Pos2 {
    point_at_graph(d);
    let deadline = std::time::Instant::now() + Duration::from_secs(60);
    loop {
        assert!(
            std::time::Instant::now() < deadline,
            "row {hash} never drawn"
        );
        let index = d
            .app
            .repo_state
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .position(|r| r.hash == hash);
        if let Some(index) = index {
            let subject = subject_of(d, hash);
            if let Some(pos) = d.commit_row(&hash[..7], &subject)
                && pos.y > 150.0
                && pos.y < d.viewport.y - 80.0
            {
                // The wheel's smooth scrolling goes on for a few frames: where it stops.
                d.settle_until_still();
                if let Some(pos) = d.commit_row(&hash[..7], &subject)
                    && pos.y > 150.0
                    && pos.y < d.viewport.y - 80.0
                {
                    return pos;
                }
            }
            let y = (index as f32 + 1.0) * ROW_HEIGHT - d.viewport.y / 3.0;
            let dy = (d.app.graph_state.current_scroll_y - y).clamp(-600.0, 600.0);
            wheel(d, if dy.abs() < 1.0 { -1.0 } else { dy });
        } else {
            wheel(d, -600.0);
        }
        std::thread::sleep(Duration::from_millis(2));
        d.step(Vec::new());
    }
}

fn detail_hash(d: &Driver) -> Option<String> {
    d.app.commit_detail.as_ref().map(|c| c.hash.clone())
}

fn wait_detail(d: &mut Driver, hash: &str) {
    let hash = hash.to_string();
    d.run_until("the details of the selected commit", move |app| {
        app.commit_detail.as_ref().is_some_and(|c| c.hash == hash)
    });
}

fn settled(app: &CtrlGitApp) -> bool {
    !app.is_refreshing && !app.pending_full_refresh && app.more_commits_epoch.is_none()
}

// ---------------------------------------------------------------------------------------------
// 1. Scrolling to the end.
// ---------------------------------------------------------------------------------------------

/// A line of 5 000 commits scrolled to the end in wheel steps: every commit of `git log` once,
/// in order, the lanes laid out as from scratch at every page, nothing more offered at the end.
#[test]
fn flowe_a_line_of_5000_commits_scrolled_to_the_end_is_git_log() {
    run_isolated!(
        "flowe_a_line_of_5000_commits_scrolled_to_the_end_is_git_log",
        |area| {
            let repo = line_repo(area, 5000, &[]);
            let expected = git_log_rows(&repo, &[]);
            assert_eq!(expected.len(), 5002);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            assert_eq!(loaded(&d), 1000);
            assert_prefix_of_git(&d, &expected, "first load");
            assert_layout_consistent(&d, "first load");
            assert_rows_aligned(&d, "first load");
            scroll_to_end(&mut d, 3000.0, &expected, "wheel");
            assert_eq!(app_rows(&d), expected);
            assert_eq!(loaded(&d), rev_list_count(&repo, &[]));
            assert!(!has_more(&d));
            assert!(!d.has("Load more commits..."));
            assert_layout_consistent(&d, "end");
            assert_rows_aligned(&d, "end");
        }
    );
}

/// Histories exactly as long as the first load, one more, and multiples of the page: the end
/// is reached with every commit and no "more" row left.
#[test]
fn flowe_histories_at_the_page_boundaries_load_to_the_last_commit() {
    run_isolated!(
        "flowe_histories_at_the_page_boundaries_load_to_the_last_commit",
        |area| {
            // Totals (with the fixture's 2): 1000, 1001, 1500, 2000, 2001.
            for total in [1000usize, 1001, 1500, 2000, 2001] {
                let sub = area.join(format!("h{total}"));
                fs::create_dir_all(&sub).unwrap();
                let repo = line_repo(&sub, total - 2, &[]);
                let expected = git_log_rows(&repo, &[]);
                assert_eq!(expected.len(), total);
                let mut d = Driver::open_with_config(&repo, config_with(1000));
                d.run_until("settled", settled);
                assert_prefix_of_git(&d, &expected, &format!("{total}: first load"));
                scroll_to_end(&mut d, 5000.0, &expected, &format!("{total}"));
                assert_eq!(app_rows(&d), expected, "{total}");
                assert!(!has_more(&d), "{total}");
            }
        }
    );
}

/// The End key, pressed again each time a page arrives, reaches the last commit of git log,
/// selects it and shows its details.
/// Finding: a key that lands the view within 12 rows of the end (End, ↓, Page Down) sets
/// `requested_action = SelectCommit` before `show_rows`, whose infinite-scroll check then
/// overwrites it with `LoadMore` (`graph/canvas.rs`): the view moves, the selection does not.
#[test]
fn flowe_the_end_key_reaches_the_last_commit_across_pages() {
    run_isolated!(
        "flowe_the_end_key_reaches_the_last_commit_across_pages",
        |area| {
            let repo = merges_repo(area, 2400);
            let expected = git_log_rows(&repo, &[]);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            let first = expected[0].0.clone();
            let subject = subject_of(&d, &first);
            let at = d.commit_row(&first[..7], &subject).expect("top row drawn");
            d.click(at);
            wait_detail(&mut d, &first);
            let deadline = std::time::Instant::now() + Duration::from_secs(120);
            loop {
                assert!(std::time::Instant::now() < deadline, "End never got there");
                let before = loaded(&d);
                let last = app_rows(&d)[before - 1].0.clone();
                d.key(Key::End, Modifiers::NONE);
                let sel = d.app.selected_hashes.iter().next().cloned().unwrap_or_default();
                assert_eq!(
                    d.app.selected_hashes,
                    HashSet::from([last.clone()]),
                    "End selects the last row loaded ({before} rows); selected row {:?} of {}",
                    app_rows(&d).iter().position(|(h, _)| *h == sel),
                    loaded(&d)
                );
                d.run_until("End's page", settled);
                d.settle();
                assert_prefix_of_git(&d, &expected, "after End");
                assert_layout_consistent(&d, "after End");
                if !has_more(&d) && loaded(&d) == before {
                    break;
                }
            }
            assert_eq!(app_rows(&d), expected);
            let last = expected.last().unwrap().0.clone();
            assert_eq!(d.app.selected_hashes, HashSet::from([last.clone()]));
            wait_detail(&mut d, &last);
            // The selected row is in view.
            let subject = subject_of(&d, &last);
            assert!(
                d.commit_row(&last[..7], &subject).is_some(),
                "the last commit is in view"
            );
        }
    );
}

/// First-parent on from the View menu, then scrolled to the end: `git log --first-parent`.
#[test]
fn flowe_first_parent_scrolled_to_the_end_is_git_log_first_parent() {
    run_isolated!(
        "flowe_first_parent_scrolled_to_the_end_is_git_log_first_parent",
        |area| {
            let repo = merges_repo(area, 3000);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            // Start a page, then turn first-parent on while it loads.
            point_at_graph(&mut d);
            for _ in 0..40 {
                wheel(&mut d, -5000.0);
            }
            d.click_label("View");
            d.click_label("First-Parent History");
            d.run_until("first-parent rows", |app| {
                settled(app) && app.repo_state.as_ref().is_some_and(|r| r.first_parent)
            });
            d.settle();
            let expected = git_log_rows(&repo, &["--first-parent"]);
            assert_prefix_of_git(&d, &expected, "first-parent on");
            assert_layout_consistent(&d, "first-parent on");
            scroll_to_end(&mut d, 4000.0, &expected, "first-parent");
            assert_eq!(app_rows(&d), expected);
            assert_eq!(loaded(&d), rev_list_count(&repo, &["--first-parent"]));

            // Off again, half way: the whole history to its end.
            d.click_label("View");
            d.click_label("First-Parent History");
            d.run_until("whole rows", |app| {
                settled(app) && app.repo_state.as_ref().is_some_and(|r| !r.first_parent)
            });
            d.settle();
            let expected = git_log_rows(&repo, &[]);
            assert_prefix_of_git(&d, &expected, "first-parent off");
            scroll_to_end(&mut d, 4000.0, &expected, "whole");
            assert_eq!(app_rows(&d), expected);
        }
    );
}

/// 300 branches and 300 tags, three roots, stashes on old commits, scrolled to the end.
#[test]
fn flowe_many_refs_roots_and_stashes_scrolled_to_the_end_is_git_log() {
    run_isolated!(
        "flowe_many_refs_roots_and_stashes_scrolled_to_the_end_is_git_log",
        |area| {
            let repo = line_repo(area, 2500, &[]);
            // Two more roots, dated among main's commits.
            let mut s = String::new();
            for (r, branch) in ["root-a", "root-b"].iter().enumerate() {
                for i in 0..400 {
                    let mark = 100_000 * (r + 1) + i;
                    s.push_str(&commit_cmd(
                        branch,
                        mark,
                        BASE_DATE + 60 * (i as i64 * 5) + 7 + r as i64,
                        &format!("{branch} {i}"),
                    ));
                    if i > 0 {
                        s.push_str(&format!("from :{}\n", mark - 1));
                    }
                    s.push('\n');
                }
            }
            fast_import(&repo, &s);
            for i in 0..300 {
                let at = format!("main~{}", i * 8);
                git(&repo, &["branch", &format!("b{i:03}"), &at]);
                git(
                    &repo,
                    &["tag", &format!("t{i:03}"), &format!("main~{}", i * 8 + 3)],
                );
            }
            // Stashes on old commits (the edit of dir/b.txt stays in the working tree).
            for (i, depth) in [1200usize, 2100].iter().enumerate() {
                git(
                    &repo,
                    &["checkout", "-q", "--detach", &format!("main~{depth}")],
                );
                fs::write(repo.join("a.txt"), format!("stash {i}\n")).unwrap();
                let base: i64 = git_stdout(&repo, &["log", "-1", "--format=%ct", "HEAD"])
                    .trim()
                    .parse()
                    .unwrap();
                let at = format!("{} +0000", base + 10);
                let out = Command::new("git")
                    .arg("-C")
                    .arg(&repo)
                    .args(["stash", "push", "-q", "-m", &format!("s{i}"), "--", "a.txt"])
                    .env("GIT_AUTHOR_DATE", &at)
                    .env("GIT_COMMITTER_DATE", &at)
                    .output()
                    .unwrap();
                assert!(out.status.success());
                git(&repo, &["checkout", "-q", "main"]);
            }
            let expected = git_log_rows(&repo, &[]);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            assert_prefix_of_git(&d, &expected, "first load");
            scroll_to_end(&mut d, 4000.0, &expected, "refs");
            assert_eq!(app_rows(&d), expected);
            assert_layout_consistent(&d, "end");
        }
    );
}

/// A shallow clone (read with `git log --skip`, not in process) scrolled to the end.
#[test]
fn flowe_a_shallow_clone_scrolled_to_the_end_is_git_log() {
    run_isolated!(
        "flowe_a_shallow_clone_scrolled_to_the_end_is_git_log",
        |area| {
            let origin_area = area.join("o");
            fs::create_dir_all(&origin_area).unwrap();
            let origin = merges_repo(&origin_area, 2600);
            let clone = area.join("shallow");
            let url = format!("file://{}", origin.display());
            let out = Command::new("git")
                .args(["clone", "-q", "--depth", "1800", "--no-single-branch", &url])
                .arg(&clone)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            git(&clone, &["config", "user.name", "E2E"]);
            git(&clone, &["config", "user.email", "e2e@example.invalid"]);
            fs::write(clone.join("a.txt"), "edit\n").unwrap();
            let clone = canonical_path(&clone).unwrap();
            let expected = git_log_rows(&clone, &[]);
            let mut d = Driver::open_with_config(&clone, config_with(1000));
            d.run_until("settled", settled);
            assert_prefix_of_git(&d, &expected, "first load");
            scroll_to_end(&mut d, 4000.0, &expected, "shallow");
            assert_eq!(app_rows(&d), expected);
            assert_layout_consistent(&d, "end");
        }
    );
}

/// Commits dated before their parents, by up to thousands of commits (past the lookahead),
/// across the page boundaries: at the end every commit git lists, once, each parent below its
/// children, the lanes as from scratch.
#[test]
fn flowe_commits_dated_before_their_parents_across_pages_load_every_commit() {
    run_isolated!(
        "flowe_commits_dated_before_their_parents_across_pages_load_every_commit",
        |area| {
            let repo = fixture_repo(area);
            // main: a line; every 97th commit gets a child on a branch `k<i>` dated `lag`
            // commits earlier, so git lists the child far below its parent.
            let mut s = String::new();
            let n = 4000usize;
            for i in 0..n {
                s.push_str(&commit_cmd(
                    "main",
                    i + 1,
                    BASE_DATE + 60 * (i as i64 + 1),
                    &format!("line {i}"),
                ));
                if i == 0 {
                    s.push_str("from refs/heads/main^0\n");
                }
                s.push('\n');
            }
            let mut k = 0;
            for i in (50..n).step_by(97) {
                let lag = [3usize, 40, 480, 520, 1100, 2600][k % 6];
                k += 1;
                let date = BASE_DATE + 60 * (i as i64 + 1) - 60 * lag as i64 - 30;
                s.push_str(&commit_cmd(
                    &format!("k{i}"),
                    50_000 + i,
                    date,
                    &format!("skew {i}"),
                ));
                s.push_str(&format!("from :{}\n\n", i + 1));
            }
            fast_import(&repo, &s);
            let git_all: HashSet<String> = git_log_rows(&repo, &[])
                .into_iter()
                .map(|(h, _)| h)
                .collect();
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            point_at_graph(&mut d);
            let deadline = std::time::Instant::now() + Duration::from_secs(180);
            while has_more(&d) || !settled(&d.app) {
                assert!(std::time::Instant::now() < deadline, "end not reached");
                wheel(&mut d, -4000.0);
                std::thread::sleep(Duration::from_millis(2));
            }
            d.settle();
            let rows = app_rows(&d);
            let shown: HashSet<String> = rows.iter().map(|(h, _)| h.clone()).collect();
            assert_eq!(shown.len(), rows.len(), "a commit shown twice");
            assert_eq!(shown, git_all, "the commits git lists");
            let at: HashMap<&str, usize> = rows
                .iter()
                .enumerate()
                .map(|(i, (h, _))| (h.as_str(), i))
                .collect();
            for (i, (_, parents)) in rows.iter().enumerate() {
                for p in parents {
                    if let Some(&pi) = at.get(p.as_str()) {
                        assert!(pi > i, "row {i} is below its parent at {pi}");
                    }
                }
            }
            assert_layout_consistent(&d, "end");
        }
    );
}

// ---------------------------------------------------------------------------------------------
// 2. While pages load: changes from outside and inside.
// ---------------------------------------------------------------------------------------------

/// While a page loads, history changes from outside (a commit, an amend, a rebase-like rewrite,
/// a branch deleted, a fetch, a stash and its drop): when loading settles the rows are git log
/// again, and scrolling on reaches its end.
#[test]
fn flowe_history_changed_while_pages_load_settles_on_git_log() {
    run_isolated!(
        "flowe_history_changed_while_pages_load_settles_on_git_log",
        |area| {
            let repo = merges_repo(area, 3000);
            let other = clone_of(area, &repo, "other");
            git(&repo, &["remote", "add", "origin", other.to_str().unwrap()]);
            gitd(
                &other,
                &["commit", "-q", "--allow-empty", "-m", "in the other clone"],
            );
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            point_at_graph(&mut d);
            let changes: Vec<(&str, Box<dyn Fn(&Path)>)> = vec![
                (
                    "commit",
                    Box::new(|r: &Path| {
                        gitd(r, &["commit", "-q", "--allow-empty", "-m", "outside"])
                    }),
                ),
                (
                    "amend",
                    Box::new(|r: &Path| {
                        gitd(
                            r,
                            &[
                                "commit",
                                "-q",
                                "--amend",
                                "--allow-empty",
                                "-m",
                                "outside amended",
                            ],
                        )
                    }),
                ),
                (
                    "rewrite",
                    Box::new(|r: &Path| {
                        git(r, &["reset", "-q", "--soft", "HEAD~3"]);
                        gitd(
                            r,
                            &["commit", "-q", "--allow-empty", "-m", "squashed outside"],
                        );
                    }),
                ),
                (
                    "branch delete",
                    Box::new(|r: &Path| git(r, &["branch", "-q", "-D", "topic"])),
                ),
                (
                    "fetch",
                    Box::new(|r: &Path| git(r, &["fetch", "-q", "origin"])),
                ),
                (
                    "stash",
                    Box::new(|r: &Path| gitd(r, &["stash", "push", "-q", "-m", "outside"])),
                ),
                (
                    "stash drop",
                    Box::new(|r: &Path| git(r, &["stash", "drop", "-q"])),
                ),
            ];
            for (what, change) in &changes {
                // Ask for a page, and change the history before it lands.
                for _ in 0..3 {
                    wheel(&mut d, -20_000.0);
                }
                change(&repo);
                d.app.refresh_incremental();
                d.run_until(what, settled);
                d.settle();
                // The working-tree edit comes back after the stash drop.
                let expected = git_log_rows(&repo, &[]);
                assert_prefix_of_git(&d, &expected, what);
                assert_layout_consistent(&d, what);
            }
            let expected = git_log_rows(&repo, &[]);
            scroll_to_end(&mut d, 4000.0, &expected, "after the changes");
            assert_eq!(app_rows(&d), expected);
        }
    );
}

// ---------------------------------------------------------------------------------------------
// 3. Selection.
// ---------------------------------------------------------------------------------------------

/// A commit selected near the end of the loaded rows stays selected, with its own details,
/// when commits arrive on top of HEAD from outside (a pull, a commit in a terminal): it still
/// exists, only further down. Finding: the full read of `commit_limit` rows leaves it past
/// the rows, HEAD moved, so `follow_vanished_selection` takes it for gone and selects the
/// row now in its place, another commit.
#[test]
fn flowe_a_deep_selection_stays_on_its_commit_when_commits_arrive_on_top() {
    run_isolated!(
        "flowe_a_deep_selection_stays_on_its_commit_when_commits_arrive_on_top",
        |area| {
            let repo = line_repo(area, 3000, &[]);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            let rows = app_rows(&d);
            let target = rows[960].0.clone();
            let at = scroll_to_row(&mut d, &target);
            d.click(at);
            wait_detail(&mut d, &target);
            d.run_until("settled", settled);
            let index = app_rows(&d).iter().position(|(h, _)| *h == target).unwrap();
            let past = loaded(&d) - index;
            // As many commits on HEAD as there are rows below it, and a few more (a pull).
            let mut s = String::new();
            for i in 0..past + 5 {
                s.push_str(&commit_cmd(
                    "main",
                    900_000 + i,
                    BASE_DATE + 10_000_000 + 60 * i as i64,
                    &format!("pulled {i}"),
                ));
                if i == 0 {
                    s.push_str("from refs/heads/main^0\n");
                }
                s.push('\n');
            }
            fast_import(&repo, &s);
            d.app.refresh_incremental();
            d.run_until("the new commits", |app| {
                settled(app)
                    && app.repo_state.as_ref().is_some_and(|r| {
                        r.rows
                            .first()
                            .is_some_and(|row| row.subject.starts_with("pulled"))
                    })
            });
            d.settle();
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([target.clone()]),
                "the commit selected ({}) is still in the history",
                &target[..7]
            );
            assert_eq!(
                detail_hash(&d),
                Some(target.clone()),
                "details of another commit"
            );
        }
    );
}

/// A commit selected deep in the loaded rows, then pages loaded, an external commit, a branch
/// delete elsewhere, first-parent on and off: the selection stays on that commit and the details
/// panel shows it.
#[test]
fn flowe_a_deep_selection_survives_pages_and_changes_elsewhere() {
    run_isolated!(
        "flowe_a_deep_selection_survives_pages_and_changes_elsewhere",
        |area| {
            let repo = merges_repo(area, 3000);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            // A main commit at row ~1300: scroll there (pages load on the way).
            let expected = git_log_rows(&repo, &[]);
            let target = expected
                .iter()
                .skip(1300)
                .find(|(h, _)| {
                    git_stdout(&repo, &["log", "-1", "--format=%s", h]).starts_with("main")
                })
                .unwrap()
                .0
                .clone();
            let at = scroll_to_row(&mut d, &target);
            d.click(at);
            wait_detail(&mut d, &target);
            let check = |d: &mut Driver, what: &str| {
                d.run_until(what, settled);
                d.settle();
                assert_eq!(
                    d.app.selected_hashes,
                    HashSet::from([target.clone()]),
                    "{what}"
                );
                assert_eq!(detail_hash(d), Some(target.clone()), "{what}: details");
            };
            for _ in 0..10 {
                wheel(&mut d, -3000.0);
            }
            check(&mut d, "pages loaded");
            gitd(&repo, &["commit", "-q", "--allow-empty", "-m", "outside"]);
            d.app.refresh_incremental();
            check(&mut d, "an external commit");
            git(&repo, &["branch", "-q", "-D", "topic"]);
            d.app.refresh_incremental();
            check(&mut d, "a branch deleted elsewhere");
            d.click_label("View");
            d.click_label("First-Parent History");
            check(&mut d, "first-parent on");
            d.click_label("View");
            d.click_label("First-Parent History");
            check(&mut d, "first-parent off");
            // The F5 refresh.
            d.key(Key::F5, Modifiers::NONE);
            check(&mut d, "refresh");
        }
    );
}

/// The selected commit's branch deleted, deep in the history, the commit left with no ref:
/// the row in its place is selected and shown, the graph is git log.
/// Finding: with more history to load and HEAD unchanged, `follow_vanished_selection` takes a
/// commit missing from the new rows for "past the rows loaded", even one that was well inside
/// them: the deleted commit stays selected and shown in the details.
#[test]
fn flowe_deleting_the_branch_of_a_deep_selected_commit_selects_the_row_in_its_place() {
    run_isolated!(
        "flowe_deleting_the_branch_of_a_deep_selected_commit_selects_the_row_in_its_place",
        |area| {
            let repo = merges_repo(area, 3000);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            let expected = git_log_rows(&repo, &[]);
            let topic: Vec<String> = git_stdout(&repo, &["rev-list", "topic", "^main"])
                .lines()
                .map(str::to_string)
                .collect();
            // A topic commit past the first page.
            let target = expected
                .iter()
                .skip(1100)
                .find(|(h, _)| topic.contains(h))
                .unwrap()
                .0
                .clone();
            let at = scroll_to_row(&mut d, &target);
            d.click(at);
            wait_detail(&mut d, &target);
            d.run_until("settled", settled);
            let index = app_rows(&d).iter().position(|(h, _)| *h == target).unwrap();
            git(&repo, &["branch", "-q", "-D", "topic"]);
            d.app.refresh_incremental();
            d.run_until("topic gone", |app| {
                settled(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows.iter().all(|row| row.hash != target))
            });
            d.settle();
            let expected = git_log_rows(&repo, &[]);
            assert_prefix_of_git(&d, &expected, "after the delete");
            let rows = app_rows(&d);
            let sel = d.app.selected_hashes.iter().next().cloned().unwrap_or_default();
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([rows[index].0.clone()]),
                "the row in its place ({index}); selected row {:?}, subject {:?}, target subject {:?}",
                rows.iter().position(|(h, _)| *h == sel),
                git_stdout(&repo, &["log", "-1", "--format=%s %ct", &sel]),
                git_stdout(&repo, &["log", "-1", "--format=%s %ct", &target]),
            );
            wait_detail(&mut d, &rows[index].0);
        }
    );
}

/// Page Down from a row near the end of the loaded rows: the selection moves down by a screen
/// (or to the last row loaded), stays in view, and once the next page is in, Page Down goes on
/// into it, the details following.
/// Finding: same as the End key (the `LoadMore` of `show_rows` overwrites the key's selection).
#[test]
fn flowe_page_down_moves_across_the_page_boundary() {
    run_isolated!("flowe_page_down_moves_across_the_page_boundary", |area| {
        let repo = line_repo(area, 3000, &[]);
        let mut d = Driver::open_with_config(&repo, config_with(1000));
        d.run_until("settled", settled);
        let target = app_rows(&d)[950].0.clone();
        let at = scroll_to_row(&mut d, &target);
        d.click(at);
        wait_detail(&mut d, &target);
        let mut last_index = app_rows(&d).iter().position(|(h, _)| *h == target).unwrap();
        for step in 0..8 {
            d.key(Key::PageDown, Modifiers::NONE);
            d.run_until("settled", settled);
            d.settle();
            let rows = app_rows(&d);
            let sel = d.app.selected_hashes.iter().next().unwrap().clone();
            let index = rows.iter().position(|(h, _)| *h == sel).unwrap();
            assert!(
                index > last_index,
                "step {step}: Page Down moved from {last_index} to {index}"
            );
            wait_detail(&mut d, &sel);
            let subject = subject_of(&d, &sel);
            assert!(
                d.commit_row(&sel[..7], &subject).is_some(),
                "step {step}: the selected row {index} is in view"
            );
            assert_rows_aligned(&d, &format!("step {step}"));
            last_index = index;
        }
        assert!(
            last_index > 1000,
            "Page Down got into the next page: {last_index}"
        );
    });
}

/// Switching to another repository and back, scrolled past the first 1 000 rows with a commit
/// selected: the same commit at the top, the rows git log.
/// Finding (design gap): `open_repository_here` clears the selection; `RepoView` does not keep it.
#[test]
fn flowe_back_on_a_repository_deep_in_its_history_shows_the_same_place() {
    run_isolated!(
        "flowe_back_on_a_repository_deep_in_its_history_shows_the_same_place",
        |area| {
            let repo = line_repo(area, 4000, &[]);
            let other_area = area.join("b");
            fs::create_dir_all(&other_area).unwrap();
            let other = fixture_repo(&other_area);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            let expected = git_log_rows(&repo, &[]);
            let target = expected[1700].0.clone();
            let at = scroll_to_row(&mut d, &target);
            d.click(at);
            wait_detail(&mut d, &target);
            d.run_until("settled", settled);
            d.settle_until_still();
            let top = d.app.graph_state.current_scroll_y;
            let canonical = |p: &Path| canonical_path(p).unwrap().to_string_lossy().into_owned();
            d.app.open_repository(canonical(&other));
            d.run_until("other", |app| {
                app.repo_root == canonical(&other) && app.repo_state.is_some()
            });
            d.settle_until_still();
            d.app.open_repository(canonical(&repo));
            d.run_until("back", |app| {
                app.repo_root == canonical(&repo) && settled(app)
            });
            d.settle_until_still();
            assert_prefix_of_git(&d, &expected, "back");
            assert_eq!(d.app.graph_state.current_scroll_y, top, "the same place");
            assert!(
                d.commit_row(&target[..7], &subject_of(&d, &target))
                    .is_some(),
                "the commit selected is in view again"
            );
            assert_layout_consistent(&d, "back");
            // What a tab in other GUIs keeps too: the selection and its details.
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([target.clone()]),
                "the selection left there"
            );
        }
    );
}

// ---------------------------------------------------------------------------------------------
// 4. Search.
// ---------------------------------------------------------------------------------------------

/// The graph search over a history with hits beyond the loaded rows: once every row is loaded,
/// the hits are those of `git log --grep`, and Enter steps through all of them.
#[test]
fn flowe_graph_search_hits_across_pages_match_git_log_grep() {
    run_isolated!(
        "flowe_graph_search_hits_across_pages_match_git_log_grep",
        |area| {
            let needles = [10usize, 600, 1500, 2200, 2900];
            let repo = line_repo(area, 3000, &needles);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            d.key(Key::F, Modifiers::COMMAND);
            d.type_text("needle");
            d.settle();
            let git_hits: Vec<String> = git_stdout(
                &repo,
                &[
                    "log",
                    "--format=%H",
                    "--fixed-strings",
                    "-i",
                    "--grep=needle",
                    "--branches",
                    "--tags",
                    "HEAD",
                ],
            )
            .lines()
            .map(str::to_string)
            .collect();
            assert_eq!(git_hits.len(), 5);
            let loaded_hits: Vec<String> = git_hits
                .iter()
                .filter(|h| app_rows(&d).iter().any(|(r, _)| r == *h))
                .cloned()
                .collect();
            assert_eq!(
                d.app.graph_search_hits, loaded_hits,
                "the hits among the loaded rows"
            );
            // The search field keeps the keyboard: scroll with the wheel to load everything.
            let expected = git_log_rows(&repo, &[]);
            scroll_to_end(&mut d, 4000.0, &expected, "searching");
            assert_eq!(
                d.app.graph_search_hits, git_hits,
                "hits at the end against git log --grep"
            );
            assert!(
                d.has(&format!("1 of {}", git_hits.len()))
                    || d.has_text_starting_with("1 of 5")
                    || d.app.graph_search_current.is_some(),
                "{:?}",
                d.visible_labels()
            );
            // Enter through every hit, wrapping around.
            let mut seen = Vec::new();
            for _ in 0..git_hits.len() {
                d.key(Key::Enter, Modifiers::NONE);
                d.run_until("settled", settled);
                let sel = d.app.selected_hashes.iter().next().cloned().unwrap();
                wait_detail(&mut d, &sel);
                seen.push(sel);
            }
            let mut sorted = seen.clone();
            sorted.sort();
            let mut want = git_hits.clone();
            want.sort();
            assert_eq!(sorted, want, "Enter visits every hit once");
        }
    );
}

/// A hit selected deep in the rows, then the history changes on top: the hits are those of git
/// again and the current one stays on its commit.
#[test]
fn flowe_graph_search_follows_a_history_changed_under_it() {
    run_isolated!(
        "flowe_graph_search_follows_a_history_changed_under_it",
        |area| {
            let needles = [800usize, 2300];
            let repo = line_repo(area, 2500, &needles);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            let expected = git_log_rows(&repo, &[]);
            // Scroll far enough for both hits, then search.
            point_at_graph(&mut d);
            while loaded(&d) < 1900 {
                wheel(&mut d, -4000.0);
                std::thread::sleep(Duration::from_millis(2));
            }
            d.run_until("settled", settled);
            d.key(Key::F, Modifiers::COMMAND);
            d.type_text("needle");
            d.settle();
            assert_eq!(d.app.graph_search_hits.len(), 2);
            d.key(Key::Enter, Modifiers::NONE);
            d.run_until("settled", settled);
            let current = d.app.selected_hashes.iter().next().cloned().unwrap();
            assert_eq!(current, d.app.graph_search_hits[1], "the second hit, deep");
            let _ = expected;
            // A commit on top, from outside, with the word too.
            gitd(
                &repo,
                &["commit", "-q", "--allow-empty", "-m", "outside needle"],
            );
            d.app.refresh_incremental();
            d.run_until("the new commit", |app| {
                settled(app)
                    && app
                        .repo_state
                        .as_ref()
                        .is_some_and(|r| r.rows[0].subject == "outside needle")
            });
            d.settle();
            let rows = app_rows(&d);
            let want: Vec<String> = git_stdout(
                &repo,
                &["log", "--format=%H", "-i", "--grep=needle", "HEAD"],
            )
            .lines()
            .map(str::to_string)
            .filter(|h| rows.iter().any(|(r, _)| r == h))
            .collect();
            assert_eq!(d.app.graph_search_hits, want);
            assert_eq!(
                d.app.selected_hashes,
                HashSet::from([current.clone()]),
                "the hit stays selected"
            );
            assert_eq!(
                d.app
                    .graph_search_current
                    .map(|i| d.app.graph_search_hits[i].clone()),
                Some(current),
                "the current hit is the selected commit"
            );
        }
    );
}

// ---------------------------------------------------------------------------------------------
// 5. Context menus on rows far down.
// ---------------------------------------------------------------------------------------------

/// The commit menu of a row far down offers "Edit commit message..." exactly when git says the
/// commit is in HEAD's history (`git merge-base --is-ancestor`): a topic commit in a later page
/// is not.
/// Finding: `is_ancestor` answers `None` for a row whose HEAD walk reaches past the loaded rows,
/// and the menu shows the rewrite entries on `!= Some(false)`.
#[test]
fn flowe_the_menu_of_a_deep_row_knows_whether_it_is_on_head() {
    run_isolated!(
        "flowe_the_menu_of_a_deep_row_knows_whether_it_is_on_head",
        |area| {
            let repo = merges_repo(area, 3000);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            let expected = git_log_rows(&repo, &[]);
            let topic: Vec<String> = git_stdout(&repo, &["rev-list", "topic", "^main"])
                .lines()
                .map(str::to_string)
                .collect();
            let deep_topic = expected
                .iter()
                .skip(1400)
                .find(|(h, _)| topic.contains(h))
                .unwrap()
                .0
                .clone();
            let deep_main = expected
                .iter()
                .skip(1400)
                .find(|(h, _)| !topic.contains(h))
                .unwrap()
                .0
                .clone();
            for target in [deep_topic, deep_main] {
                let at = scroll_to_row(&mut d, &target);
                d.run_until("settled", settled);
                d.settle();
                let at = d
                    .commit_row(&target[..7], &subject_of(&d, &target))
                    .unwrap_or(at);
                d.click_with(at, PointerButton::Secondary);
                d.settle();
                let on_head =
                    git_output_ok(&repo, &["merge-base", "--is-ancestor", &target, "HEAD"]);
                assert_eq!(
                    d.has("\u{E3B4} Edit commit message..."),
                    on_head,
                    "{}: on HEAD's branch per git: {on_head}",
                    &target[..7]
                );
                d.key(Key::Escape, Modifiers::NONE);
            }
        }
    );
}

/// Right-clicks the row `index` rows down, optionally has a commit arrive on top from outside
/// while the menu is open, then clicks "Create Branch Here...": the commit the prompt is for.
fn create_branch_from_menu(area: &Path, index: usize, arrive: bool) -> (String, String, Vec<String>) {
    let repo = line_repo(area, 2500, &[]);
    let mut d = Driver::open_with_config(&repo, config_with(1000));
    d.run_until("settled", settled);
    let target = app_rows(&d)[index].0.clone();
    let at = scroll_to_row(&mut d, &target);
    d.run_until("settled", settled);
    d.settle_until_still();
    let at = d
        .commit_row(&target[..7], &subject_of(&d, &target))
        .unwrap_or(at);
    let before = loaded(&d);
    d.click_with(at, PointerButton::Secondary);
    d.settle();
    assert!(d.has("\u{E3D4} Create Branch Here..."), "{:?}", d.visible_labels());
    if arrive {
        // A commit made in a terminal, picked up by the watcher, while the menu is open.
        gitd(&repo, &["commit", "-q", "--allow-empty", "-m", "outside"]);
        d.app.refresh_incremental();
        d.run_until("the new commit", |app| {
            settled(app)
                && app
                    .repo_state
                    .as_ref()
                    .is_some_and(|r| r.rows[0].subject == "outside")
        });
    } else {
        d.run_until("settled", settled);
    }
    d.settle();
    println!("rows {before} -> {}", loaded(&d));
    assert!(
        d.has("\u{E3D4} Create Branch Here..."),
        "the menu is still open: {:?}",
        d.visible_labels()
    );
    d.click_label("\u{E3D4} Create Branch Here...");
    d.settle();
    let at_hash = match &d.app.prompt_modal {
        Some(PromptModal::CreateBranch { at, .. }) => at.clone(),
        _ => panic!("no Create Branch prompt"),
    };
    let order = app_rows(&d).into_iter().map(|(h, _)| h).collect();
    (target, at_hash, order)
}

/// Control: right-click, then the entry, nothing in between: the commit right-clicked.
#[test]
fn flowe_a_menu_entry_acts_on_the_row_clicked() {
    run_isolated!("flowe_a_menu_entry_acts_on_the_row_clicked", |area| {
        let (target, at, _) = create_branch_from_menu(area, 600, false);
        assert_eq!(at, target);
    });
}

/// The menu opened near the end of the loaded rows: a page arrives (appended below) before
/// the entry is clicked; the entry still acts on the commit right-clicked.
#[test]
fn flowe_a_menu_entry_acts_on_the_row_clicked_when_a_page_arrives() {
    run_isolated!(
        "flowe_a_menu_entry_acts_on_the_row_clicked_when_a_page_arrives",
        |area| {
            let (target, at, _) = create_branch_from_menu(area, 985, false);
            assert_eq!(at, target);
        }
    );
}

/// Finding: the commit menu belongs to the row's position (`allocate_exact_size` gives the
/// row an auto id), not to its commit. A commit arriving on top while the menu is open moves
/// every row down one, and "Create Branch Here..." then acts on the commit now in that slot.
#[test]
fn flowe_a_menu_entry_acts_on_the_row_clicked_after_the_rows_move() {
    run_isolated!(
        "flowe_a_menu_entry_acts_on_the_row_clicked_after_the_rows_move",
        |area| {
            let (target, at, order) = create_branch_from_menu(area, 600, true);
            let pos = |h: &str| order.iter().position(|x| x == h);
            assert_eq!(
                at,
                target,
                "the branch goes on the commit right-clicked (row {:?}), not on row {:?}",
                pos(&target),
                pos(&at)
            );
        }
    );
}

// ---------------------------------------------------------------------------------------------
// 6. Window sizes.
// ---------------------------------------------------------------------------------------------

/// At 1280x820 and 800x500, pages appended keep the rows one height apart and the
/// lanes as from scratch; resizing in the middle of the history keeps them so.
#[test]
fn flowe_rows_and_lanes_stay_aligned_at_three_window_sizes() {
    run_isolated!(
        "flowe_rows_and_lanes_stay_aligned_at_three_window_sizes",
        |area| {
            let repo = merges_repo(area, 3000);
            let expected = git_log_rows(&repo, &[]);
            let mut d = Driver::open_with_config(&repo, config_with(1000));
            d.run_until("settled", settled);
            // 640x420 is below the window's minimum (800x500, `apps/ctrlgit/src/main.rs`).
            for (w, h) in [(1280.0, 820.0), (800.0, 500.0)] {
                d.viewport = vec2(w, h);
                d.settle();
                point_at_graph(&mut d);
                let goal = (loaded(&d) + 400).min(expected.len());
                let deadline = std::time::Instant::now() + Duration::from_secs(60);
                while loaded(&d) < goal && has_more(&d) {
                    assert!(
                        std::time::Instant::now() < deadline,
                        "{w}x{h}: {} rows, scroll {}, graph clip {:?}, refreshing {}, page {:?}",
                        loaded(&d),
                        d.app.graph_state.current_scroll_y,
                        graph_hit_clip(&d),
                        d.app.is_refreshing,
                        d.app.more_commits_epoch
                    );
                    wheel(&mut d, -2000.0);
                    std::thread::sleep(Duration::from_millis(2));
                }
                d.run_until("settled", settled);
                d.settle();
                wheel(&mut d, 600.0);
                d.settle();
                let what = format!("{w}x{h}");
                assert_prefix_of_git(&d, &expected, &what);
                assert_layout_consistent(&d, &what);
                assert_rows_aligned(&d, &what);
            }
        }
    );
}

